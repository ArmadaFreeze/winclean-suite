//! winclean Recovery : mode hors ligne (WinPE).
//!
//! Principes :
//! - ne jamais supposer que Windows est sur C: ;
//! - detecter les volumes et les installations Windows ;
//! - detecter BitLocker et demander la cle de recuperation a l'utilisateur
//!   (aucune tentative de contournement) ;
//! - utiliser DISM /Image pour les operations hors ligne ;
//! - aucune ecriture dans une partition verrouillee.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use winclean_core::error::CoreError;
use winclean_dism as dism;
use winclean_windows::logical_drives;

#[derive(Parser)]
#[command(
    name = "winclean-recovery",
    version,
    about = "winclean Recovery (WinPE) - reparation hors ligne"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Decouvre les volumes et installations Windows hors ligne
    Discover {
        #[arg(long)]
        json: bool,
    },
    /// Verifie l'etat BitLocker d'un volume (lecture seule)
    Bitlocker {
        #[arg(long)]
        drive: String,
    },
    /// Repare une installation hors ligne (DISM /Image, consentement requis)
    Repair {
        #[arg(long)]
        drive: String,
        #[arg(long)]
        source: Option<PathBuf>,
        #[arg(long)]
        approve: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Installation {
    drive: String,
    windows_dir: PathBuf,
    accessible: bool,
    bitlocker: Option<String>,
    version: Option<String>,
}

fn normalize_drive(input: &str) -> Result<String, CoreError> {
    let trimmed = input.trim().trim_end_matches('\\');
    let bytes = trimmed.as_bytes();
    if bytes.len() != 2 || bytes[1] != b':' || !bytes[0].is_ascii_alphabetic() {
        return Err(CoreError::InvalidArgument(format!(
            "lettre de lecteur attendue (ex. D:) : {input}"
        )));
    }
    Ok(trimmed.to_uppercase())
}

fn validate_recovery_source(source: &Path) -> Result<(), CoreError> {
    winclean_core::exec::validate_local_path(source)?;
    if !source.is_file() {
        return Err(CoreError::InvalidArgument(format!(
            "fichier source introuvable ou invalide : {}",
            source.display()
        )));
    }
    Ok(())
}

fn require_repair_approval(approve: bool) -> Result<(), CoreError> {
    if approve {
        Ok(())
    } else {
        Err(CoreError::PolicyViolation(
            "consentement requis : relancer avec --approve apres revue de la cible".into(),
        ))
    }
}

fn validate_repair_target(
    drive: &str,
    windows_dir: &Path,
    bitlocker: Option<&str>,
) -> Result<(), CoreError> {
    if !windows_dir.exists() {
        return Err(CoreError::InvalidArgument(format!(
            "installation Windows introuvable sur {drive}"
        )));
    }

    let mounted = windows_dir
        .join("System32")
        .join("config")
        .join("SYSTEM")
        .is_file()
        || windows_dir.join("explorer.exe").is_file();
    if !mounted {
        return Err(CoreError::PolicyViolation(format!(
            "volume {drive} verrouille ou non monte : fournir la cle de recuperation via manage-bde -unlock puis verifier le montage"
        )));
    }

    // Politique fail-closed : seul un etat BitLocker confirme (non chiffre ou
    // chiffre mais deverrouille) autorise l'ecriture hors ligne.
    match bitlocker {
        Some("non chiffre") | Some("chiffre (deverrouille dans WinPE)") => Ok(()),
        Some("verrouille") => Err(CoreError::PolicyViolation(format!(
            "volume {drive} BitLocker verrouille : deverrouillage manuel requis"
        ))),
        Some(state) => Err(CoreError::PolicyViolation(format!(
            "etat BitLocker de {drive} non confirme ({state}) : reparation refusee par prudence"
        ))),
        None => Err(CoreError::PolicyViolation(format!(
            "etat BitLocker de {drive} indetermine (manage-bde indisponible ou en echec) : reparation refusee par prudence"
        ))),
    }
}

/// Interroge manage-bde en lecture seule et classe l'etat.
fn bitlocker_state(drive: &str) -> Option<String> {
    let args = vec!["-status".to_string(), drive.to_string()];
    let outcome = winclean_core::exec::run_tool("manage-bde.exe", &args).ok()?;
    classify_bitlocker_status(&outcome.stdout, &outcome.stderr, outcome.success())
}

fn fold_text(input: &str) -> String {
    input
        .chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            'ß' => 's',
            other => other,
        })
        .collect()
}

/// Classe la sortie de `manage-bde -status` sans confondre `Unlocked` avec `Locked`
/// ni `Deverrouille` avec `Verrouille`.
fn classify_bitlocker_status(stdout: &str, stderr: &str, success: bool) -> Option<String> {
    let folded = fold_text(&format!("{stdout}\n{stderr}"));
    let words: Vec<&str> = folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let has_word = |candidates: &[&str]| words.iter().any(|word| candidates.contains(word));

    if [
        "fully decrypted",
        "entierement dechiffre",
        "vollstandig entschlusselt",
        "completamente descifrado",
        "totalmente descifrado",
        "completamente decrittografato",
        "totalmente descriptografado",
        "totalmente desencriptado",
        "volledig ontsleuteld",
    ]
    .iter()
    .any(|phrase| folded.contains(phrase))
    {
        return Some("non chiffre".into());
    }

    if has_word(&[
        "locked",
        "verrouille",
        "verrouillee",
        "gesperrt",
        "bloqueado",
        "bloqueada",
        "bloccato",
        "bloccata",
        "vergrendeld",
    ]) {
        return Some("verrouille".into());
    }

    if [
        "protection on",
        "protection active",
        "proteccion activada",
        "protezione attivata",
        "protecao ativada",
        "schutz aktiviert",
        "beveiliging ingeschakeld",
    ]
    .iter()
    .any(|phrase| folded.contains(phrase))
    {
        return Some("chiffre (deverrouille dans WinPE)".into());
    }

    if success {
        Some("etat indetermine".into())
    } else {
        None
    }
}

fn discover() -> Vec<Installation> {
    let mut installs = Vec::new();
    for volume in logical_drives() {
        if !volume.has_windows {
            continue;
        }
        let drive = volume.label.trim_end_matches('\\').to_string();
        let windows_dir = PathBuf::from(&volume.mount_point).join("Windows");
        let build = winclean_windows::read_reg_string(
            winclean_windows::Hive::LocalMachine,
            "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion",
            "CurrentBuildNumber",
        );
        let accessible = windows_dir.join("System32\\config\\SYSTEM").exists()
            || windows_dir.join("explorer.exe").exists();
        let bitlocker = bitlocker_state(&drive);
        installs.push(Installation {
            drive,
            windows_dir,
            accessible,
            bitlocker,
            version: build,
        });
    }
    installs
}

fn print_installs(installs: &[Installation]) {
    if installs.is_empty() {
        println!("Aucune installation Windows detectee.");
        return;
    }
    for i in installs {
        println!(
            "- {} | Windows: {} | accessible: {} | BitLocker: {} | build: {}",
            i.drive,
            i.windows_dir.display(),
            if i.accessible { "oui" } else { "non" },
            i.bitlocker.as_deref().unwrap_or("inconnu"),
            i.version.as_deref().unwrap_or("inconnu")
        );
        if !i.accessible {
            println!(
                "  -> Volume non accessible : fournir la cle de recuperation BitLocker via manage-bde -unlock {} -RecoveryPassword <cle> (saisie utilisateur).",
                i.drive
            );
        }
    }
}

fn main() {
    let cli = Cli::parse();
    let result = match cli.command {
        Some(Commands::Discover { json }) => {
            let installs = discover();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&installs).unwrap_or_default()
                );
            } else {
                print_installs(&installs);
            }
            Ok(())
        }
        Some(Commands::Bitlocker { drive }) => match normalize_drive(&drive) {
            Ok(d) => {
                println!(
                    "BitLocker {} : {}",
                    d,
                    bitlocker_state(&d).unwrap_or_else(|| "etat inconnu".into())
                );
                Ok(())
            }
            Err(e) => Err(e),
        },
        Some(Commands::Repair {
            drive,
            source,
            approve,
        }) => (|| -> Result<(), CoreError> {
            let drive = normalize_drive(&drive)?;
            require_repair_approval(approve)?;
            let windows_dir = Path::new(&format!("{drive}\\Windows")).to_path_buf();
            if let Some(src) = &source {
                validate_recovery_source(src)?;
            }
            let bitlocker = bitlocker_state(&drive);
            validate_repair_target(&drive, &windows_dir, bitlocker.as_deref())?;
            println!(
                "DISM /Image:{} /RestoreHealth en cours...",
                windows_dir.display()
            );
            let result = dism::restore_health(Some(&windows_dir), source.as_deref())?;
            println!("{}", result.outcome.summary());
            if result.reboot_required {
                println!("Redemarrage requis pour terminer la reparation.");
            }
            for issue in &result.issues {
                println!("- {}", issue.title);
            }
            Ok(())
        })(),
        None => interactive(),
    };
    if let Err(e) = result {
        eprintln!("Erreur : {e}");
        std::process::exit(1);
    }
}

fn interactive() -> Result<(), CoreError> {
    println!("=== winclean Recovery (WinPE) ===");
    let installs = discover();
    print_installs(&installs);
    println!();
    println!("Commandes disponibles : discover | bitlocker <D:> | repair <D:> [source] | quit");
    loop {
        print!("recovery> ");
        let _ = io::stdout().flush();
        let mut line = String::new();
        if io::stdin().read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.first().copied() {
            None => continue,
            Some("quit") | Some("exit") => break,
            Some("discover") => print_installs(&discover()),
            Some("bitlocker") => {
                if let Some(d) = parts.get(1) {
                    match normalize_drive(d) {
                        Ok(d) => println!(
                            "BitLocker {} : {}",
                            d,
                            bitlocker_state(&d).unwrap_or_else(|| "etat inconnu".into())
                        ),
                        Err(e) => println!("{e}"),
                    }
                } else {
                    println!("Usage : bitlocker <D:>");
                }
            }
            Some("repair") => {
                if let Some(d) = parts.get(1) {
                    println!("Utiliser : winclean-recovery repair --drive {d} --approve [--source <chemin absolu>]");
                } else {
                    println!("Usage : repair <D:> [source]");
                }
            }
            Some(other) => println!("Commande inconnue : {other}"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_drive_accepts_uppercase_and_lowercase() {
        assert_eq!(normalize_drive("d:").unwrap(), "D:");
        assert_eq!(normalize_drive("D:\\").unwrap(), "D:");
    }

    #[test]
    fn normalize_drive_rejects_paths() {
        assert!(normalize_drive("D:\\Windows").is_err());
        assert!(normalize_drive("C").is_err());
        assert!(normalize_drive("1:").is_err());
    }

    #[test]
    fn repair_requires_explicit_approval() {
        assert!(require_repair_approval(false).is_err());
        assert!(require_repair_approval(true).is_ok());
    }

    #[test]
    fn repair_rejects_missing_or_unmounted_windows_directory() {
        let dir = std::env::temp_dir().join(format!("winclean-recovery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        assert!(validate_repair_target("D:", &dir, None).is_err());
        std::fs::create_dir_all(dir.join("Windows")).unwrap();
        assert!(validate_repair_target("D:", &dir.join("Windows"), None).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recovery_source_requires_absolute_path() {
        assert!(validate_recovery_source(Path::new("sources\\install.wim")).is_err());
        assert!(validate_recovery_source(Path::new(r"\\server\share\install.wim")).is_err());
        assert!(validate_recovery_source(Path::new("//server/share/install.wim")).is_err());
        assert!(validate_recovery_source(Path::new(r"C:\sources\..\Windows\winre.wim")).is_err());
    }

    #[test]
    fn recovery_source_requires_regular_file() {
        let dir =
            std::env::temp_dir().join(format!("winclean-recovery-source-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        assert!(validate_recovery_source(&dir).is_err());
        let source = dir.join("install.wim");
        std::fs::write(&source, b"test").unwrap();
        assert!(validate_recovery_source(&source).is_ok());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bitlocker_status_distinguishes_unlocked_from_locked() {
        let english_unlocked = "\
Conversion Status:    Fully Encrypted
Percentage Encrypted: 100.0%
Protection Status:    Protection On
Lock Status:          Unlocked
";
        assert_eq!(
            classify_bitlocker_status(english_unlocked, "", true).as_deref(),
            Some("chiffre (deverrouille dans WinPE)")
        );

        let french_unlocked = "\
État de la conversion : Entièrement chiffré
État de la protection : Protection activée
État du verrouillage : Déverrouillé
";
        assert_eq!(
            classify_bitlocker_status(french_unlocked, "", true).as_deref(),
            Some("chiffre (deverrouille dans WinPE)")
        );

        let english_locked = "Protection Status: Protection On\nLock Status: Locked\n";
        assert_eq!(
            classify_bitlocker_status(english_locked, "", true).as_deref(),
            Some("verrouille")
        );

        let french_locked =
            "État de la protection : Protection activée\nÉtat du verrouillage : Verrouillé\n";
        assert_eq!(
            classify_bitlocker_status(french_locked, "", true).as_deref(),
            Some("verrouille")
        );

        let german_unlocked = "Schutzstatus: Schutz aktiviert\nSperrstatus: Entsperrt\n";
        assert_eq!(
            classify_bitlocker_status(german_unlocked, "", true).as_deref(),
            Some("chiffre (deverrouille dans WinPE)")
        );
    }

    #[test]
    fn bitlocker_status_detects_decrypted_and_unknown_states() {
        let english_plain = "\
Conversion Status:    Fully Decrypted
Percentage Encrypted: 0.0%
Protection Status:    Protection Off
Lock Status:          Unlocked
";
        assert_eq!(
            classify_bitlocker_status(english_plain, "", true).as_deref(),
            Some("non chiffre")
        );

        let french_plain = "État de la conversion : Entièrement déchiffré\n";
        assert_eq!(
            classify_bitlocker_status(french_plain, "", true).as_deref(),
            Some("non chiffre")
        );

        let german_plain = "Konvertierungsstatus: Vollständig entschlüsselt\n";
        assert_eq!(
            classify_bitlocker_status(german_plain, "", true).as_deref(),
            Some("non chiffre")
        );

        assert_eq!(
            classify_bitlocker_status("Sortie inhabituelle", "", true).as_deref(),
            Some("etat indetermine")
        );
        assert_eq!(classify_bitlocker_status("", "outil absent", false), None);
    }

    #[test]
    fn repair_rejects_locked_bitlocker_volume() {
        let dir = std::env::temp_dir().join(format!(
            "winclean-recovery-bitlocker-{}",
            std::process::id()
        ));
        let windows = dir.join("Windows");
        let system32 = windows.join("System32").join("config");
        std::fs::create_dir_all(&system32).unwrap();
        std::fs::write(system32.join("SYSTEM"), b"test").unwrap();

        assert!(validate_repair_target("D:", &windows, Some("verrouille")).is_err());
        assert!(validate_repair_target("D:", &windows, None).is_err());
        assert!(validate_repair_target("D:", &windows, Some("etat indetermine")).is_err());
        assert!(validate_repair_target("D:", &windows, Some("inconnu")).is_err());
        assert!(validate_repair_target("D:", &windows, Some("non chiffre")).is_ok());
        assert!(
            validate_repair_target("D:", &windows, Some("chiffre (deverrouille dans WinPE)"))
                .is_ok()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
