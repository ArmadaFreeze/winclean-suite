//! WinRepair Recovery : mode hors ligne (WinPE).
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
use winrepair_core::error::CoreError;
use winrepair_dism as dism;
use winrepair_windows::logical_drives;

#[derive(Parser)]
#[command(
    name = "winrepair-recovery",
    version,
    about = "WinRepair Recovery (WinPE) - reparation hors ligne"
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

/// Interroge manage-bde en lecture seule et classe l'etat.
fn bitlocker_state(drive: &str) -> Option<String> {
    let args = vec!["-status".to_string(), drive.to_string()];
    let outcome = winrepair_core::exec::run_tool("manage-bde.exe", &args).ok()?;
    let text = format!("{}\n{}", outcome.stdout, outcome.stderr).to_lowercase();
    if text.contains("fully decrypted")
        || text.contains("entierement dechiffre")
        || text.contains("entièrement déchiffré")
    {
        Some("non chiffre".into())
    } else if text.contains("locked") || text.contains("verrouille") || text.contains("verrouillé")
    {
        Some("verrouille".into())
    } else if text.contains("protection on")
        || text.contains("protection active")
        || text.contains("protection activée")
    {
        Some("chiffre (deverrouille dans WinPE)".into())
    } else if outcome.success() {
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
        let build = winrepair_windows::read_reg_string(
            winrepair_windows::Hive::LocalMachine,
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
            let windows_dir = Path::new(&format!("{drive}\\Windows")).to_path_buf();
            if !windows_dir.exists() {
                return Err(CoreError::InvalidArgument(format!(
                    "installation Windows introuvable sur {drive}"
                )));
            }
            if let Some(src) = &source {
                if !src.is_absolute() {
                    return Err(CoreError::InvalidArgument(
                        "source absolue requise (ex. E:\\sources\\install.wim)".into(),
                    ));
                }
            }
            if !approve {
                println!(
                    "Consentement requis : relancer avec --approve pour executer DISM /Image:{} /RestoreHealth.",
                    windows_dir.display()
                );
                return Ok(());
            }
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
    println!("=== WinRepair Recovery (WinPE) ===");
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
                    println!("Utiliser : winrepair-recovery repair --drive {d} --approve [--source <chemin absolu>]");
                } else {
                    println!("Usage : repair <D:> [source]");
                }
            }
            Some(other) => println!("Commande inconnue : {other}"),
        }
    }
    Ok(())
}
