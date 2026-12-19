//! Gestion prudente des pilotes via PnPUtil.
//!
//! Politique (section 9.2) :
//! - stockage / controleur disque / NVMe / RAID / VMD : critique, jamais de suppression ;
//! - boot-start / filtre / chiffrement : audit seulement ;
//! - aucune suppression automatique, meme pour un peripherique deconnecte ;
//! - export avant toute modification, avec verification de lisibilite.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use winclean_core::error::CoreError;
use winclean_core::exec::{run_tool, validate_local_path};
use winclean_core::models::{Confidence, Issue, ObjectClass, ResultState, Severity};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverPackage {
    pub published_name: String,
    pub original_name: Option<String>,
    pub provider: Option<String>,
    pub class_name: Option<String>,
    pub version: Option<String>,
    pub date: Option<String>,
    pub signer: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DriverCategory {
    StorageCritical,
    BootFilterEncryption,
    SystemBus,
    GpuAudioNetwork,
    DeviceSpecific,
}

impl DriverCategory {
    pub fn label(self) -> &'static str {
        match self {
            DriverCategory::StorageCritical => "stockage critique",
            DriverCategory::BootFilterEncryption => "demarrage / filtre / chiffrement",
            DriverCategory::SystemBus => "chipset / bus / USB / reseau systeme",
            DriverCategory::GpuAudioNetwork => "GPU / audio / Bluetooth / Wi-Fi",
            DriverCategory::DeviceSpecific => "peripherique",
        }
    }

    /// Aucune categorie n'autorise la suppression automatique en V1.
    pub fn auto_delete_allowed(self) -> bool {
        false
    }

    /// Les categories critiques sont en audit seul.
    pub fn audit_only(self) -> bool {
        matches!(
            self,
            DriverCategory::StorageCritical | DriverCategory::BootFilterEncryption
        )
    }
}

/// Classe un package a partir de sa classe et de son nom.
pub fn classify(class_name: Option<&str>, name: &str) -> DriverCategory {
    let text = format!(
        "{} {}",
        class_name.unwrap_or("").to_lowercase(),
        name.to_lowercase()
    );
    let storage = [
        "diskdrive",
        "scsiadapter",
        "hdc",
        "nvme",
        "raid",
        "vmd",
        "storport",
        "stornvme",
        "iastor",
        "disk",
    ];
    if storage.iter().any(|k| text.contains(k)) {
        return DriverCategory::StorageCritical;
    }
    let boot = ["boot", "filter", "bitlocker", "fve", "crashdump", "volume"];
    if boot.iter().any(|k| text.contains(k)) {
        return DriverCategory::BootFilterEncryption;
    }
    let bus = ["system", "chipset", "acpi", "usb", "pci", "bus", "network"];
    if bus.iter().any(|k| text.contains(k)) {
        return DriverCategory::SystemBus;
    }
    let device = [
        "display",
        "gpu",
        "audio",
        "media",
        "bluetooth",
        "net",
        "wifi",
        "monitor",
    ];
    if device.iter().any(|k| text.contains(k)) {
        return DriverCategory::GpuAudioNetwork;
    }
    DriverCategory::DeviceSpecific
}

/// Enumere les packages de pilotes (lecture seule).
pub fn enumerate_packages() -> Result<Vec<DriverPackage>, CoreError> {
    let args = vec!["/enum-drivers".to_string()];
    let outcome = run_tool("pnputil.exe", &args)?;
    if !outcome.success() {
        return Err(CoreError::PolicyViolation(format!(
            "pnputil /enum-drivers a echoue : code {:?}",
            outcome.exit_code
        )));
    }
    Ok(parse_enum_output(&outcome.stdout))
}

/// Parse la sortie de `pnputil /enum-drivers`, y compris les libelles localises.
pub fn parse_enum_output(output: &str) -> Vec<DriverPackage> {
    let mut packages: Vec<DriverPackage> = Vec::new();
    let mut current: Option<DriverPackage> = None;
    for raw in output.lines() {
        let line = raw.trim();
        if line.is_empty() {
            if let Some(pkg) = current.take() {
                if !pkg.published_name.is_empty() {
                    packages.push(pkg);
                }
            }
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key_norm = key.trim().to_lowercase();
        let value = value.trim().to_string();
        let is_published = key_norm.contains("published name")
            || key_norm.contains("nom publie")
            || key_norm.contains("nom publié");
        if is_published {
            if let Some(pkg) = current.take() {
                packages.push(pkg);
            }
            current = Some(DriverPackage {
                published_name: value,
                original_name: None,
                provider: None,
                class_name: None,
                version: None,
                date: None,
                signer: None,
            });
            continue;
        }
        let Some(pkg) = current.as_mut() else {
            continue;
        };
        if key_norm.contains("original name") || key_norm.contains("nom d'origine") {
            pkg.original_name = Some(value);
        } else if key_norm.contains("provider") || key_norm.contains("fournisseur") {
            pkg.provider = Some(value);
        } else if key_norm.contains("class") || key_norm.contains("classe") {
            pkg.class_name = Some(value);
        } else if key_norm.contains("version") {
            pkg.version = Some(value);
        } else if key_norm.contains("date") {
            pkg.date = Some(value);
        } else if key_norm.contains("signer") || key_norm.contains("signataire") {
            pkg.signer = Some(value);
        }
    }
    if let Some(pkg) = current {
        if !pkg.published_name.is_empty() {
            packages.push(pkg);
        }
    }
    packages
}

/// Exporte tous les pilotes tiers vers un dossier de sauvegarde.
/// `pnputil /export-driver * <dir>` : arguments separes, chemin absolu exige.
pub fn export_all(destination: &Path) -> Result<PathBuf, CoreError> {
    validate_export_destination(destination)?;
    std::fs::create_dir_all(destination)?;
    let args = vec![
        "/export-driver".to_string(),
        "*".to_string(),
        destination.to_string_lossy().to_string(),
    ];
    let outcome = run_tool("pnputil.exe", &args)?;
    if !outcome.success() {
        return Err(CoreError::PolicyViolation(format!(
            "pnputil /export-driver a echoue : code {:?} {}",
            outcome.exit_code, outcome.stderr
        )));
    }
    // Verification de lisibilite : un fichier .inf doit avoir ete cree (un dossier vide ne suffit pas).
    if !has_exported_inf(destination) {
        return Err(CoreError::PolicyViolation(
            "export de pilotes vide ou illisible".into(),
        ));
    }
    Ok(destination.to_path_buf())
}

fn validate_export_destination(destination: &Path) -> Result<(), CoreError> {
    validate_local_path(destination)?;
    match std::fs::metadata(destination) {
        Ok(meta) if !meta.is_dir() => Err(CoreError::InvalidArgument(format!(
            "la destination d'export n'est pas un dossier : {}",
            destination.display()
        ))),
        Ok(_) => {
            let mut entries = std::fs::read_dir(destination)?;
            if entries.next().is_some() {
                return Err(CoreError::PolicyViolation(format!(
                    "le dossier d'export doit etre vide : {}",
                    destination.display()
                )));
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

fn has_exported_inf(destination: &Path) -> bool {
    std::fs::read_dir(destination)
        .map(|entries| {
            entries.flatten().any(|entry| {
                let path = entry.path();
                path.is_file()
                    && path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("inf"))
            })
        })
        .unwrap_or(false)
}

/// Les packages suspects restent en audit : aucun n'est supprime.
pub fn packages_to_issues(packages: &[DriverPackage]) -> Vec<Issue> {
    let mut issues = Vec::new();
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for pkg in packages {
        if let Some(orig) = &pkg.original_name {
            *seen.entry(orig.to_lowercase()).or_insert(0) += 1;
        }
    }
    for pkg in packages {
        let category = classify(pkg.class_name.as_deref(), &pkg.published_name);
        let unsigned = pkg
            .signer
            .as_deref()
            .map(|s| s.trim().is_empty() || s.to_lowercase().contains("unsigned"))
            .unwrap_or(false);
        if unsigned {
            issues.push(
                Issue::new(
                    &format!("ISS-DRV-UNSIGNED-{}", pkg.published_name),
                    "drivers",
                    ObjectClass::Driver,
                    ResultState::Unknown,
                    Severity::Medium,
                    Confidence::Medium,
                    &format!("Pilote sans signature lisible : {}", pkg.published_name),
                    "Le signataire n'est pas identifiable. Aucune suppression automatique ; verification humaine requise.",
                )
                .with_evidence(vec![pkg.published_name.clone()])
                .repairable(false),
            );
        }
        let duplicate = pkg
            .original_name
            .as_deref()
            .map(|o| seen.get(&o.to_lowercase()).copied().unwrap_or(0) > 1)
            .unwrap_or(false);
        if duplicate && !category.audit_only() {
            issues.push(
                Issue::new(
                    &format!("ISS-DRV-DUP-{}", pkg.published_name),
                    "drivers",
                    ObjectClass::Driver,
                    ResultState::ValidModified,
                    Severity::Low,
                    Confidence::Medium,
                    &format!("Package de pilote present en plusieurs versions : {}", pkg.published_name),
                    "Doublon potentiel. Un package n'est pas un dechet : archivage uniquement apres confirmation.",
                )
                .with_evidence(vec![pkg.published_name.clone()])
                .repairable(false),
            );
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_drivers_are_critical() {
        assert_eq!(
            classify(Some("DiskDrive"), "oem1.inf"),
            DriverCategory::StorageCritical
        );
        assert_eq!(
            classify(Some("SCSIAdapter"), "oem2.inf"),
            DriverCategory::StorageCritical
        );
        assert!(classify(Some("DiskDrive"), "x").audit_only());
        assert!(!DriverCategory::GpuAudioNetwork.auto_delete_allowed());
    }

    #[test]
    fn parses_localized_enum_output() {
        let sample = "Nom publie : oem12.inf\nNom d'origine : nvme.inf\nFournisseur : Microsoft\nClasse : DiskDrive\nVersion : 10.0.1\n\n";
        let pkgs = parse_enum_output(sample);
        assert_eq!(pkgs.len(), 1);
        assert_eq!(pkgs[0].published_name, "oem12.inf");
        assert_eq!(pkgs[0].class_name.as_deref(), Some("DiskDrive"));
    }

    #[test]
    fn export_destination_must_be_empty_local_absolute_directory() {
        let root = std::env::temp_dir().join(format!(
            "winclean-drivers-export-dest-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let dest = root.join("export");

        assert!(validate_export_destination(&dest).is_ok());
        std::fs::create_dir_all(&dest).unwrap();
        assert!(validate_export_destination(&dest).is_ok());

        std::fs::write(dest.join("existant.txt"), "x").unwrap();
        assert!(validate_export_destination(&dest).is_err());

        let file_dest = root.join("fichier");
        std::fs::write(&file_dest, "x").unwrap();
        assert!(validate_export_destination(&file_dest).is_err());
        assert!(validate_export_destination(Path::new(r"\\server\share\drivers")).is_err());
        assert!(validate_export_destination(Path::new(r"C:\backups\..\Windows")).is_err());
        assert!(validate_export_destination(Path::new("drivers")).is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn export_verification_requires_an_inf_file() {
        let dir = std::env::temp_dir().join(format!(
            "winclean-drivers-export-check-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sous-dossier")).unwrap();

        assert!(
            !has_exported_inf(&dir),
            "un dossier ne prouve pas un export"
        );
        std::fs::write(dir.join("lisezmoi.txt"), "x").unwrap();
        assert!(!has_exported_inf(&dir), "un fichier non .inf ne suffit pas");

        std::fs::write(dir.join("oem1.INF"), "[Version]").unwrap();
        assert!(has_exported_inf(&dir));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
