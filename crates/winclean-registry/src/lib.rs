//! Inspection et sauvegarde du registre.
//!
//! Principe capital : il n'existe pas de registre vierge universel.
//! - Audit en lecture seule par defaut (R0).
//! - Sauvegarde avant toute modification (R1).
//! - Aucune suppression de cle inconnue ou orpheline.
//! - Aucune reecriture en masse des ruches SECURITY/SAM/SYSTEM/SOFTWARE.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use winclean_core::error::CoreError;
use winclean_core::exec::{run_tool, validate_local_path};
use winclean_core::models::{Confidence, Issue, ObjectClass, ResultState, Severity};
use winclean_core::policy::validate_hive_key;
use winclean_windows::{
    read_reg_dword, read_reg_multi_string, read_reg_string, reg_key_exists, Hive,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HiveFile {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub accessible: bool,
    pub protected_system: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistryRule {
    pub id: String,
    pub description: String,
    pub key: String,
    pub value_name: String,
    pub expected: RuleExpectation,
    pub severity: Severity,
    /// Correction automatique autorisee uniquement si la regle est validee et testee.
    pub safe_correction: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RuleExpectation {
    EqualsDword(u32),
    Present,
    NonEmpty,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistryFinding {
    pub rule_id: String,
    pub key: String,
    pub value_name: String,
    pub actual: Option<String>,
    pub expected: String,
    pub state: ResultState,
    pub safe_correction: bool,
}

/// Inventorie les ruches systeme sur disque (lecture seule).
pub fn list_hive_files(windows_dir: &Path) -> Vec<HiveFile> {
    let config = windows_dir.join("System32\\config");
    let names = ["SYSTEM", "SOFTWARE", "SAM", "SECURITY", "DEFAULT", "BCD"];
    let mut files = Vec::new();
    for name in names {
        let path: PathBuf = config.join(name);
        let protected_system = matches!(name, "SAM" | "SECURITY" | "SYSTEM" | "SOFTWARE");
        let meta = std::fs::metadata(&path);
        files.push(HiveFile {
            name: name.to_string(),
            path: path.to_string_lossy().to_string(),
            size_bytes: meta.as_ref().map(|m| m.len()).unwrap_or(0),
            accessible: meta.is_ok(),
            protected_system,
        });
    }
    // Ruches utilisateur : profils sous Users.
    let users = windows_dir.parent().map(|p| p.join("Users"));
    if let Some(users_dir) = users {
        if let Ok(entries) = std::fs::read_dir(&users_dir) {
            for entry in entries.flatten() {
                let hive = entry.path().join("NTUSER.DAT");
                if hive.exists() {
                    files.push(HiveFile {
                        name: format!("NTUSER.DAT ({})", entry.file_name().to_string_lossy()),
                        path: hive.to_string_lossy().to_string(),
                        size_bytes: std::fs::metadata(&hive).map(|m| m.len()).unwrap_or(0),
                        accessible: true,
                        protected_system: false,
                    });
                }
            }
        }
    }
    files
}

/// Regles de reference documentees, non destructives.
pub fn default_rules() -> Vec<RegistryRule> {
    vec![
        RegistryRule {
            id: "REG-LSASSP".into(),
            description: "LSA protection (RunAsPPL) : valeur documentee par Microsoft".into(),
            key: "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Lsa".into(),
            value_name: "RunAsPPL".into(),
            expected: RuleExpectation::EqualsDword(1),
            severity: Severity::Low,
            safe_correction: false,
        },
        RegistryRule {
            id: "REG-NETBIOS".into(),
            description: "Niveau de restriction SMB (RequireSecuritySignature)".into(),
            key: "HKLM\\SYSTEM\\CurrentControlSet\\Services\\LanmanServer\\Parameters".into(),
            value_name: "RequireSecuritySignature".into(),
            expected: RuleExpectation::EqualsDword(1),
            severity: Severity::Low,
            safe_correction: false,
        },
        RegistryRule {
            id: "REG-MEMORY".into(),
            description: "Gestionnaire de demarrage Windows present".into(),
            key: "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager".into(),
            value_name: "BootExecute".into(),
            expected: RuleExpectation::Present,
            severity: Severity::Medium,
            safe_correction: false,
        },
    ]
}

fn split_key(key: &str) -> Option<(Hive, String)> {
    let upper = key.to_uppercase();
    if let Some(rest) = upper.strip_prefix("HKLM\\").map(|_| &key[5..]) {
        return Some((Hive::LocalMachine, rest.to_string()));
    }
    if let Some(rest) = upper.strip_prefix("HKCU\\").map(|_| &key[5..]) {
        return Some((Hive::CurrentUser, rest.to_string()));
    }
    None
}

/// Execute l'audit des regles en lecture seule.
pub fn audit_rules(rules: &[RegistryRule]) -> Result<Vec<RegistryFinding>, CoreError> {
    let mut findings = Vec::new();
    for rule in rules {
        validate_hive_key(&rule.key)?;
        let Some((hive, sub)) = split_key(&rule.key) else {
            findings.push(RegistryFinding {
                rule_id: rule.id.clone(),
                key: rule.key.clone(),
                value_name: rule.value_name.clone(),
                actual: None,
                expected: format!("{:?}", rule.expected),
                state: ResultState::Unknown,
                safe_correction: false,
            });
            continue;
        };
        let (state, actual, expected) = match &rule.expected {
            RuleExpectation::EqualsDword(expected) => {
                let actual = read_reg_dword(hive, &sub, &rule.value_name);
                let state = match actual {
                    Some(v) if v == *expected => ResultState::Intact,
                    Some(_) => ResultState::ValidModified,
                    None => ResultState::NotApplicable,
                };
                (state, actual.map(|v| v.to_string()), expected.to_string())
            }
            RuleExpectation::Present => {
                let actual = read_reg_string(hive, &sub, &rule.value_name)
                    .or_else(|| read_reg_multi_string(hive, &sub, &rule.value_name));
                let state = if actual.is_some() {
                    ResultState::Intact
                } else if reg_key_exists(hive, &sub) {
                    ResultState::Missing
                } else {
                    ResultState::Unknown
                };
                (state, actual, "present".to_string())
            }
            RuleExpectation::NonEmpty => {
                let actual = read_reg_string(hive, &sub, &rule.value_name);
                let state = match &actual {
                    Some(v) if !v.trim().is_empty() => ResultState::Intact,
                    Some(_) => ResultState::Corrupted,
                    None => ResultState::Unknown,
                };
                (state, actual, "valeur non vide".to_string())
            }
        };
        findings.push(RegistryFinding {
            rule_id: rule.id.clone(),
            key: rule.key.clone(),
            value_name: rule.value_name.clone(),
            actual,
            expected,
            state,
            safe_correction: rule.safe_correction,
        });
    }
    Ok(findings)
}

/// Convertit les anomalies de registre en constats. Aucune correction automatique.
pub fn findings_to_issues(findings: &[RegistryFinding]) -> Vec<Issue> {
    findings
        .iter()
        .filter(|f| matches!(f.state, ResultState::Corrupted | ResultState::Missing))
        .map(|f| {
            Issue::new(
                &format!("ISS-{}", f.rule_id),
                "registry",
                ObjectClass::Registry,
                f.state,
                Severity::Medium,
                Confidence::Medium,
                &format!(
                    "Valeur de registre a verifier : {}\\{}",
                    f.key, f.value_name
                ),
                &format!(
                    "Valeur attendue : {} ; valeur observee : {:?}. Correction manuelle requise.",
                    f.expected, f.actual
                ),
            )
            .with_evidence(vec![f.key.clone()])
            .repairable(false)
        })
        .collect()
}

/// Exporte une cle via reg.exe export (sauvegarde R1). Arguments separes.
pub fn export_key(key: &str, destination: &Path) -> Result<PathBuf, CoreError> {
    validate_hive_key(key)?;
    validate_local_path(destination)?;
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let args = vec![
        "export".to_string(),
        key.to_string(),
        destination.to_string_lossy().to_string(),
        "/y".to_string(),
    ];
    let outcome = run_tool("reg.exe", &args)?;
    if !outcome.success() {
        return Err(CoreError::PolicyViolation(format!(
            "echec de l'export de la cle {key} : code {:?} {}",
            outcome.exit_code, outcome.stderr
        )));
    }
    if !destination.exists() {
        return Err(CoreError::PolicyViolation(format!(
            "le fichier de sauvegarde n'a pas ete cree : {}",
            destination.display()
        )));
    }
    Ok(destination.to_path_buf())
}

/// Sauvegarde toutes les ruches selectionnees dans un dossier horodate.
pub fn backup_hives(windows_dir: &Path, backup_dir: &Path) -> Result<Vec<PathBuf>, CoreError> {
    validate_local_path(backup_dir)?;
    let mut saved = Vec::new();
    for hive in list_hive_files(windows_dir) {
        if !hive.accessible || hive.protected_system {
            // Les ruches systeme protegees sont copiees uniquement a froid (WinPE)
            // ou via une procedure VSS dediee non incluse dans cette phase.
            continue;
        }
        let dest = backup_dir.join(format!("{}.hiv", hive.name.replace([' ', '(', ')'], "_")));
        std::fs::create_dir_all(backup_dir)?;
        std::fs::copy(&hive.path, &dest).map_err(|e| {
            CoreError::PolicyViolation(format!("copie de ruche impossible {} : {e}", hive.path))
        })?;
        saved.push(dest);
    }
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_rules_never_autocorrect() {
        for rule in default_rules() {
            assert!(!rule.safe_correction);
        }
    }

    #[test]
    fn rejects_bad_key_on_export() {
        let result = export_key("INVALID\\KEY", Path::new("C:\\temp\\x.reg"));
        assert!(result.is_err());
    }

    #[test]
    fn rejects_unsafe_backup_destinations_before_calling_reg() {
        let key = "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Lsa";
        assert!(export_key(key, Path::new("x.reg")).is_err());
        assert!(export_key(key, Path::new(r"\\server\share\x.reg")).is_err());
        assert!(export_key(key, Path::new("//server/share/x.reg")).is_err());
        assert!(export_key(key, Path::new(r"C:\temp\..\x.reg")).is_err());

        assert!(backup_hives(
            Path::new(r"C:\Windows"),
            Path::new(r"\\server\share\backups")
        )
        .is_err());
        assert!(backup_hives(Path::new(r"C:\Windows"), Path::new("backups")).is_err());
    }
}
