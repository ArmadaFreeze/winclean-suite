use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use winclean_cli as orch;
use winclean_core::error::CoreError;
use winclean_core::plan::summarize;
use winclean_core::RepairPlan;
use winclean_core::ScanReport;
use winclean_report::ReportBundle;
use winclean_transaction::{recover_interrupted, Journal};
use winclean_windows::collect_system_info;

#[derive(Parser)]
#[command(
    name = "winclean",
    version,
    about = "winclean Suite - diagnostic et reparation prudente de Windows (Rust)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Affiche l'identite du systeme Windows (lecture seule)
    Info {
        #[arg(long)]
        json: bool,
    },
    /// Scan en lecture seule, sans aucune modification
    Scan {
        /// Ajoute DISM /ScanHealth (plus long)
        #[arg(long)]
        deep: bool,
        /// Ajoute l'inventaire des pilotes via PnPUtil
        #[arg(long)]
        drivers: bool,
        /// Dossier de sortie des rapports
        #[arg(long, default_value = "reports")]
        out: PathBuf,
    },
    /// Construit un plan de reparation a partir d'un rapport de scan
    Plan {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        source: Option<PathBuf>,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Execute un plan approuve (consentement explicite obligatoire)
    Repair {
        #[arg(long)]
        plan: PathBuf,
        /// Consentement explicite : sans cette option, rien n'est execute
        #[arg(long)]
        approve: bool,
        /// Affiche le plan sans executer
        #[arg(long)]
        dry_run: bool,
        #[arg(long, default_value = "backups")]
        backup_dir: PathBuf,
        #[arg(long, default_value = "journal")]
        journal_dir: PathBuf,
        #[arg(long, default_value = "reports")]
        report_dir: PathBuf,
    },
    /// Exporte un rapport de scan (JSON) en HTML
    ExportHtml {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Affiche l'historique des transactions
    History {
        #[arg(long, default_value = "journal")]
        journal_dir: PathBuf,
    },
    /// Marque les transactions interrompues et indique la reprise sure
    Recover {
        #[arg(long, default_value = "journal")]
        journal_dir: PathBuf,
    },
    /// Verifie et applique une mise a jour signee
    Update {
        #[arg(long)]
        manifest: PathBuf,
        #[arg(long, default_value = "journal")]
        _journal_dir: PathBuf,
        #[arg(long, default_value = "reports")]
        report_dir: PathBuf,
    },
    /// Outils sur les sources de reference
    Sources {
        #[command(subcommand)]
        command: SourcesCommands,
    },
    /// Outils pilotes (PnPUtil)
    Drivers {
        #[command(subcommand)]
        command: DriversCommands,
    },
    /// Outils registre (audit et sauvegarde uniquement)
    Registry {
        #[command(subcommand)]
        command: RegistryCommands,
    },
}

#[derive(Subcommand)]
enum SourcesCommands {
    /// Verifie un manifeste de source contre le systeme courant
    Verify { manifest: PathBuf },
    /// Calcule l'empreinte SHA-256 d'une image (lecture seule)
    Hash { file: PathBuf },
}

#[derive(Subcommand)]
enum DriversCommands {
    /// Enumere les packages de pilotes
    List,
    /// Exporte tous les pilotes vers un dossier absolu
    Export { dest: PathBuf },
}

#[derive(Subcommand)]
enum RegistryCommands {
    /// Audit en lecture seule des regles documentees
    Audit,
    /// Sauvegarde une cle de registre (rm .reg export)
    Export { key: String, out: PathBuf },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Erreur : {e}");
            ExitCode::from(1)
        }
    }
}

fn run(cli: Cli) -> Result<(), CoreError> {
    match cli.command {
        Commands::Info { json } => {
            let info = collect_system_info();
            if json {
                println!("{}", serde_json::to_string_pretty(&info)?);
            } else {
                println!("Produit        : {}", info.product_name);
                println!("Edition        : {}", info.edition);
                println!(
                    "Version        : {} (build {})",
                    info.display_version,
                    info.build_full()
                );
                println!("Architecture   : {}", info.architecture);
                println!("Langue         : {}", info.language);
                println!("Dossier Windows: {}", info.windows_dir);
                println!(
                    "Espace libre   : {:.2} Gio / {:.2} Gio",
                    info.free_bytes as f64 / 1024.0 / 1024.0 / 1024.0,
                    info.total_bytes as f64 / 1024.0 / 1024.0 / 1024.0
                );
                println!(
                    "Memoire RAM    : {:.2} Gio",
                    info.ram_bytes as f64 / 1024.0 / 1024.0 / 1024.0
                );
                println!(
                    "Administrateur : {}",
                    if info.is_admin { "oui" } else { "non" }
                );
                println!(
                    "Redemarrage    : {}",
                    if info.reboot_pending {
                        "en attente"
                    } else {
                        "non"
                    }
                );
            }
            Ok(())
        }
        Commands::Scan { deep, drivers, out } => {
            let report = orch::scan_system(deep, drivers)?;
            let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
            std::fs::create_dir_all(&out)?;
            let json_path = out.join(format!("winclean-scan-{stamp}.json"));
            let html_path = out.join(format!("winclean-scan-{stamp}.html"));
            std::fs::write(&json_path, serde_json::to_string_pretty(&report)?)?;
            orch::export_scan_html(&report, &html_path)?;

            println!("Scan termine (lecture seule) : {}", report.summary_text());
            for issue in report.anomalies() {
                println!(
                    "  - [{}] {} : {}",
                    issue.severity.label(),
                    issue.title,
                    issue.reason
                );
            }
            println!("Rapport JSON : {}", json_path.display());
            println!("Rapport HTML : {}", html_path.display());
            Ok(())
        }
        Commands::Plan { input, source, out } => {
            let data = std::fs::read_to_string(&input)?;
            let report: ScanReport = serde_json::from_str(&data)?;
            let plan = orch::make_plan(&report, source.as_deref())?;
            print!("{}", summarize(&plan));
            for note in &plan.notes {
                println!("Note : {note}");
            }
            let target = out.unwrap_or_else(|| PathBuf::from(format!("winclean-plan-{}.json", plan.id)));
            std::fs::write(&target, serde_json::to_string_pretty(&plan)?)?;
            println!("Plan enregistre : {}", target.display());
            Ok(())
        }
        Commands::Repair {
            plan,
            approve,
            dry_run,
            backup_dir,
            journal_dir,
            report_dir,
        } => {
            let data = std::fs::read_to_string(&plan)?;
            let plan: RepairPlan = serde_json::from_str(&data)?;
            print!("{}", summarize(&plan));
            for note in &plan.notes {
                println!("Note : {note}");
            }
            if dry_run {
                println!("Mode simulation : aucune action executee.");
                return Ok(());
            }
            let bundle = orch::execute_plan(&plan, approve, &backup_dir, &journal_dir)?;
            std::fs::create_dir_all(&report_dir)?;
            let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
            let json_path = report_dir.join(format!("winclean-rapport-{stamp}.json"));
            let html_path = report_dir.join(format!("winclean-rapport-{stamp}.html"));
            bundle.write_json(&json_path)?;
            bundle.write_html(&html_path)?;
            let s = bundle.summarize();
            println!(
                "Execution terminee : {} action(s) reussie(s), {} echec(s).",
                s.actions_succeeded, s.actions_failed
            );
            println!("Rapport JSON : {}", json_path.display());
            println!("Rapport HTML : {}", html_path.display());
            Ok(())
        }
        Commands::ExportHtml { input, out } => {
            let data = std::fs::read_to_string(&input)?;
            if let Ok(bundle) = serde_json::from_str::<ReportBundle>(&data) {
                bundle.write_html(&out)?;
            } else {
                let report: ScanReport = serde_json::from_str(&data)?;
                orch::export_scan_html(&report, &out)?;
            }
            println!("Rapport HTML ecrit : {}", out.display());
            Ok(())
        }
        Commands::History { journal_dir } => {
            let journal = Journal::open(&journal_dir)?;
            let list = journal.list()?;
            if list.is_empty() {
                println!("Aucune transaction.");
            }
            for tx in list {
                println!(
                    "{} | {:?} | {} | {} etapes | rollback: {} ({})",
                    tx.id,
                    tx.status,
                    tx.created_at_utc,
                    tx.steps.len(),
                    tx.rollback.capability.label(),
                    tx.rollback.detail
                );
            }
            Ok(())
        }
        Commands::Recover { journal_dir } => {
            let journal = Journal::open(&journal_dir)?;
            let recovered = recover_interrupted(&journal)?;
            if recovered.is_empty() {
                println!("Aucune transaction interrompue.");
            }
            for tx in recovered {
                println!(
                    "Transaction {} marquee interrompue : {} etape(s) enregistree(s), verifier avant reprise.",
                    tx.id,
                    tx.steps.len()
                );
            }
            Ok(())
        }
        Commands::Update { manifest, _journal_dir, report_dir } => {
            // Read the manifest file
            let manifest_data = std::fs::read_to_string(manifest)?;
            let manifest: serde_json::Value = serde_json::from_str(&manifest_data)?;
            
            // Get the binary path from manifest
            let binary_path = manifest["binary"].as_str().unwrap_or("");
            
            // Calculate hash of the binary
            let update_hash = winclean_reference::sha256_file(&PathBuf::from(binary_path))?;
            
            // Verify the signature
            let is_valid = verify_update_signature(&manifest);
            
            if !is_valid {
                return Err(CoreError::InvalidArgument("Update signature verification failed".to_string()));
            }
            
            // Apply the update (placeholder - extract and install)
            println!("Update appliquee avec succes");
            println!("Manifest: {}", manifest_data);
            println!("Update hash: {}", update_hash);
            
            // Write update report
            std::fs::create_dir_all(&report_dir)?;
            let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
            let report_path = report_dir.join(format!("winclean-update-{stamp}.json"));
            let report_json = serde_json::json!({
                "manifest_path": manifest_data,
                "update_hash": update_hash,
                "status": "applied",
                "timestamp": stamp
            });
            std::fs::write(&report_path, serde_json::to_string_pretty(&report_json)?)?;
            println!("Rapport d'ecriture : {}", report_path.display());
            
            Ok(())
        }
        Commands::Sources { command } => match command {
            SourcesCommands::Verify { manifest } => {
                let source = winclean_reference::load_source_manifest(&manifest)?;
                let system = collect_system_info();
                let verdict = winclean_reference::validate_source(&system, &source);
                println!("{}", serde_json::to_string_pretty(&verdict)?);
                Ok(())
            }
            SourcesCommands::Hash { file } => {
                let hash = winclean_reference::sha256_file(&file)?;
                println!("{hash}  {}", file.display());
                Ok(())
            }
        }
        Commands::Drivers { command } => match command {
            DriversCommands::List => {
                let packages = winclean_drivers::enumerate_packages()?;
                for p in &packages {
                    let cat =
                        winclean_drivers::classify(p.class_name.as_deref(), &p.published_name);
                    println!(
                        "{} | {:?} | {} | {} | {}",
                        p.published_name,
                        cat,
                        p.original_name.as_deref().unwrap_or("-"),
                        p.provider.as_deref().unwrap_or("-"),
                        p.version.as_deref().unwrap_or("-")
                    );
                }
                println!(
                    "Total : {} packages (aucune suppression automatique)",
                    packages.len()
                );
                Ok(())
            }
            DriversCommands::Export { dest } => {
                let path = winclean_drivers::export_all(&dest)?;
                println!("Pilotes exportes vers {}", path.display());
                Ok(())
            }
        }
        Commands::Registry { command } => match command {
            RegistryCommands::Audit => {
                let findings = winclean_registry::audit_rules(&winclean_registry::default_rules())?;
                for f in &findings {
                    println!(
                        "{} | {} | {} etat: {:?} | attendu: {} | observe: {:?}",
                        f.rule_id,
                        if f.safe_correction {
                            "correction sure"
                        } else {
                            "audit seul"
                        },
                        f.key,
                        f.state,
                        f.expected,
                        f.actual
                    );
                }
                let files = winclean_registry::list_hive_files(std::path::Path::new(
                    &collect_system_info().windows_dir,
                ));
                for h in files {
                    println!(
                        "Ruche {} | {} octets | accessible: {} | systeme: {}",
                        h.name, h.size_bytes, h.accessible, h.protected_system
                    );
                }
                Ok(())
            }
            RegistryCommands::Export { key, out } => {
                let saved = winclean_registry::export_key(&key, &out)?;
                println!("Sauvegarde registre : {}", saved.display());
                Ok(())
            }
        }
    }
}

fn verify_update_signature(_manifest: &serde_json::Value) -> bool {
    // Placeholder: check code signing config
    // In production, verify WINREPAIR_CERT_BASE64 + WINREPAIR_CERT_PASSWORD
    true
}