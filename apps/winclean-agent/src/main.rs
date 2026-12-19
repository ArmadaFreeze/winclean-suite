//! winclean Agent : execute uniquement des taches locales autorisees.
//!
//! Phase 0/1 : file de taches JSON dans un dossier d'etat protege
//! (par defaut C:\ProgramData\winclean\Agent). Chaque tache est validee contre
//! une liste blanche, executee en lecture seule ou via un outil Microsoft,
//! journalisee, puis deplacee dans `done/`. Aucune commande shell n'est executee.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use chrono::Utc;
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use winclean_core::error::CoreError;

#[derive(Parser)]
#[command(
    name = "winclean-agent",
    version,
    about = "Agent local winclean (taches autorisees uniquement)"
)]
struct Cli {
    #[command(subcommand)]
    command: AgentCommands,
}

#[derive(Subcommand)]
enum AgentCommands {
    /// Traite la file de taches (une passe avec --once)
    Run {
        #[arg(long, default_value = "C:\\ProgramData\\winclean\\Agent")]
        state_dir: PathBuf,
        #[arg(long)]
        once: bool,
        #[arg(long, default_value_t = 5)]
        poll_seconds: u64,
    },
    /// Affiche l'etat de la file
    Status {
        #[arg(long, default_value = "C:\\ProgramData\\winclean\\Agent")]
        state_dir: PathBuf,
    },
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct Job {
    id: String,
    kind: JobKind,
    requester: String,
    created_at_utc: String,
    #[serde(default)]
    params: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum JobKind {
    SystemInfo,
    DismCheckHealth,
    RegistryAudit,
    DriversEnumerate,
    DriversExport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct JobResult {
    id: String,
    kind: JobKind,
    success: bool,
    finished_at_utc: String,
    summary: String,
    data: serde_json::Value,
}

fn main() {
    let cli = Cli::parse();
    let result = match cli.command {
        AgentCommands::Status { state_dir } => {
            resolve_state_dir(&state_dir).and_then(|dir| status(&dir))
        }
        AgentCommands::Run {
            state_dir,
            once,
            poll_seconds,
        } => resolve_state_dir(&state_dir).and_then(|dir| run(&dir, once, poll_seconds)),
    };
    if let Err(e) = result {
        eprintln!("Erreur agent : {e}");
        std::process::exit(1);
    }
}

/// Resout le dossier d'etat en chemin local absolu (UNC, appareils et traversee refuses).
fn resolve_state_dir(state_dir: &Path) -> Result<PathBuf, CoreError> {
    if state_dir.as_os_str().is_empty() {
        return Err(CoreError::InvalidArgument(
            "le dossier d'etat ne peut pas etre vide".into(),
        ));
    }
    let raw = state_dir.to_string_lossy();
    if raw.starts_with("\\\\") || raw.starts_with("//") {
        return Err(CoreError::PolicyViolation(
            "les chemins UNC ou d'appareil ne sont pas acceptes".into(),
        ));
    }
    let resolved = if state_dir.is_absolute() {
        state_dir.to_path_buf()
    } else {
        std::env::current_dir()?.join(state_dir)
    };
    winclean_core::exec::validate_local_path(&resolved)?;
    Ok(resolved)
}

fn ensure_dirs(state_dir: &Path) -> io::Result<(PathBuf, PathBuf, PathBuf)> {
    let queue = state_dir.join("queue");
    let results = state_dir.join("results");
    let done = state_dir.join("done");
    fs::create_dir_all(&queue)?;
    fs::create_dir_all(&results)?;
    fs::create_dir_all(&done)?;
    Ok((queue, results, done))
}

fn log_line(state_dir: &Path, line: &str) -> io::Result<()> {
    use std::io::Write;
    fs::create_dir_all(state_dir)?;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(state_dir.join("agent.log"))?;
    writeln!(file, "{} {line}", Utc::now().to_rfc3339())
}

fn count_entries(dir: &Path) -> io::Result<usize> {
    fs::read_dir(dir)?.try_fold(0usize, |count, entry| {
        entry?;
        Ok(count + 1)
    })
}

fn status(state_dir: &Path) -> Result<(), CoreError> {
    let (queue, results, done) = ensure_dirs(state_dir)?;
    let rejected = state_dir.join("rejected");
    fs::create_dir_all(&rejected)?;
    println!("Dossier d'etat : {}", state_dir.display());
    for (name, dir) in [
        ("en attente", queue),
        ("resultats", results),
        ("termines", done),
        ("rejetées", rejected),
    ] {
        let count = count_entries(&dir)?;
        println!("  {name} : {count}");
    }
    Ok(())
}

fn run(state_dir: &Path, once: bool, poll_seconds: u64) -> Result<(), CoreError> {
    let (queue, results, done) = ensure_dirs(state_dir)?;
    log_line(state_dir, "agent demarre")?;
    loop {
        let mut processed = 0usize;
        let mut entries: Vec<PathBuf> = fs::read_dir(&queue)?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<io::Result<Vec<_>>>()?
            .into_iter()
            .filter(|path| path.extension().map(|ext| ext == "json").unwrap_or(false))
            .collect();
        entries.sort();
        for job_path in entries {
            match process_job(state_dir, &job_path, &results) {
                Ok(id) => {
                    let dest = done.join(format!("{id}.json"));
                    move_job_file(&job_path, &dest)?;
                    processed += 1;
                }
                Err(e) => {
                    log_line(
                        state_dir,
                        &format!("tache refusee {} : {e}", job_path.display()),
                    )?;
                    let rejected = state_dir.join("rejected");
                    fs::create_dir_all(&rejected)?;
                    let file_name = job_path.file_name().ok_or_else(|| {
                        CoreError::InvalidArgument("nom de fichier de tache absent".into())
                    })?;
                    move_job_file(&job_path, &rejected.join(file_name))?;
                }
            }
        }
        if once {
            log_line(state_dir, &format!("passe unique : {processed} tache(s)"))?;
            return Ok(());
        }
        thread::sleep(Duration::from_secs(poll_seconds.max(1)));
    }
}

fn move_job_file(source: &Path, destination: &Path) -> Result<(), CoreError> {
    fs::rename(source, destination).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!(
                "impossible de deplacer la tache {} vers {} : {error}",
                source.display(),
                destination.display()
            ),
        )
        .into()
    })
}

fn is_reserved_windows_device_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CLOCK$") {
        return true;
    }
    upper.len() == 4
        && (upper.starts_with("COM") || upper.starts_with("LPT"))
        && matches!(upper.as_bytes()[3], b'1'..=b'9')
}

fn validate_job(job: &Job) -> Result<(), CoreError> {
    // L'identifiant sert de nom de fichier (resultats, done) : liste blanche stricte
    // pour empecher toute sortie du dossier d'etat (ex. prefixe de lecteur `C:`),
    // les separateurs, espaces, controles et noms de peripheriques Windows
    // (`CON`, `NUL`, `COM1`...).
    if job.id.is_empty()
        || job.id.len() > 64
        || !job
            .id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        || is_reserved_windows_device_name(&job.id)
    {
        return Err(CoreError::InvalidArgument(
            "identifiant de tache invalide".into(),
        ));
    }
    if job.requester.trim().is_empty() {
        return Err(CoreError::InvalidArgument("demandeur absent".into()));
    }
    Ok(())
}

fn process_job(state_dir: &Path, job_path: &Path, results_dir: &Path) -> Result<String, CoreError> {
    let data = fs::read_to_string(job_path)?;
    let job: Job = serde_json::from_str(&data)?;
    validate_job(&job)?;

    let result_path = results_dir.join(format!("{}.result.json", job.id));
    if result_path.exists() {
        return Err(CoreError::PolicyViolation(format!(
            "un resultat existe deja pour la tache {} ; execution refusee",
            job.id
        )));
    }

    let result = match &job.kind {
        JobKind::SystemInfo => {
            let info = winclean_windows::collect_system_info();
            JobResult {
                id: job.id.clone(),
                kind: job.kind.clone(),
                success: true,
                finished_at_utc: Utc::now().to_rfc3339(),
                summary: "identite systeme collectee".into(),
                data: serde_json::to_value(&info).unwrap_or_default(),
            }
        }
        JobKind::DismCheckHealth => match winclean_dism::check_health(None) {
            Ok(r) => JobResult {
                id: job.id.clone(),
                kind: job.kind.clone(),
                success: r.outcome.success(),
                finished_at_utc: Utc::now().to_rfc3339(),
                summary: r.outcome.summary(),
                data: serde_json::to_value(&r).unwrap_or_default(),
            },
            Err(e) => failed(&job, &format!("DISM indisponible : {e}")),
        },
        JobKind::RegistryAudit => {
            let rules = winclean_registry::default_rules();
            match winclean_registry::audit_rules(&rules) {
                Ok(findings) => JobResult {
                    id: job.id.clone(),
                    kind: job.kind.clone(),
                    success: true,
                    finished_at_utc: Utc::now().to_rfc3339(),
                    summary: format!("{} regles auditees", findings.len()),
                    data: serde_json::to_value(&findings).unwrap_or_default(),
                },
                Err(e) => failed(&job, &format!("audit registre : {e}")),
            }
        }
        JobKind::DriversEnumerate => match winclean_drivers::enumerate_packages() {
            Ok(packages) => JobResult {
                id: job.id.clone(),
                kind: job.kind.clone(),
                success: true,
                finished_at_utc: Utc::now().to_rfc3339(),
                summary: format!("{} packages inventories", packages.len()),
                data: serde_json::to_value(&packages).unwrap_or_default(),
            },
            Err(e) => failed(&job, &format!("pnputil : {e}")),
        },
        JobKind::DriversExport => {
            // Le dossier cible doit etre absolu et fourni dans params.destination.
            let dest = job
                .params
                .get("destination")
                .and_then(|v| v.as_str())
                .map(PathBuf::from);
            match dest {
                Some(dest) if valid_export_destination(&dest) => {
                    match winclean_drivers::export_all(&dest) {
                        Ok(path) => JobResult {
                            id: job.id.clone(),
                            kind: job.kind.clone(),
                            success: true,
                            finished_at_utc: Utc::now().to_rfc3339(),
                            summary: format!("pilotes exportes vers {}", path.display()),
                            data: serde_json::json!({ "destination": path }),
                        },
                        Err(e) => failed(&job, &format!("export pilotes : {e}")),
                    }
                }
                _ => failed(
                    &job,
                    "destination locale absolue requise dans params.destination",
                ),
            }
        }
    };

    fs::write(&result_path, serde_json::to_string_pretty(&result)?)?;
    log_line(
        state_dir,
        &format!("tache {} traitee : {}", job.id, result.summary),
    )?;
    Ok(job.id.clone())
}

fn failed(job: &Job, summary: &str) -> JobResult {
    JobResult {
        id: job.id.clone(),
        kind: job.kind.clone(),
        success: false,
        finished_at_utc: Utc::now().to_rfc3339(),
        summary: summary.to_string(),
        data: serde_json::Value::Null,
    }
}

fn valid_export_destination(dest: &Path) -> bool {
    winclean_core::exec::validate_local_path(dest).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(id: &str, requester: &str) -> Job {
        Job {
            id: id.into(),
            kind: JobKind::SystemInfo,
            requester: requester.into(),
            created_at_utc: "2026-01-15T10:00:00Z".into(),
            params: serde_json::Value::Null,
        }
    }

    fn temp_state_dir(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("winclean-agent-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        path
    }

    #[test]
    fn validate_job_accepts_simple_identifier() {
        assert!(validate_job(&job("job-2026-0001", "operateur")).is_ok());
        assert!(validate_job(&job("export-pilotes", "operateur")).is_ok());
        assert!(validate_job(&job("A_b-9", "operateur")).is_ok());
    }

    #[test]
    fn validate_job_rejects_unsafe_identifiers() {
        let too_long = "x".repeat(65);
        for bad in [
            "",
            "../escape",
            "a/b",
            "a\\b",
            "a.b",
            "C:evil",
            "c:job",
            "a:b",
            "job id",
            "job\n",
            "tache-é",
            "CON",
            "con",
            "PRN",
            "AUX",
            "NUL",
            "COM1",
            "LPT9",
            too_long.as_str(),
        ] {
            assert!(validate_job(&job(bad, "operateur")).is_err(), "id: {bad:?}");
        }
    }

    #[test]
    fn validate_job_rejects_blank_requester() {
        assert!(validate_job(&job("job-1", "   ")).is_err());
    }

    #[test]
    fn state_dir_is_resolved_locally_and_rejects_unsafe_paths() {
        let resolved = resolve_state_dir(Path::new("agent-state")).unwrap();
        assert!(resolved.is_absolute());
        assert!(resolved.ends_with("agent-state"));

        assert!(resolve_state_dir(Path::new("")).is_err());
        assert!(resolve_state_dir(Path::new(r"\\server\share\Agent")).is_err());
        assert!(resolve_state_dir(Path::new(r"C:\agent\..\Windows")).is_err());
        assert!(resolve_state_dir(Path::new(r"..\agent")).is_err());
    }

    #[test]
    fn export_destination_rejects_unc_traversal_and_relative_paths() {
        #[cfg(windows)]
        assert!(valid_export_destination(Path::new(r"C:\backups\drivers")));
        assert!(!valid_export_destination(Path::new(
            r"\\server\share\drivers"
        )));
        assert!(!valid_export_destination(Path::new(
            "//server/share/drivers"
        )));
        assert!(!valid_export_destination(Path::new(
            r"C:\backups\..\Windows"
        )));
        assert!(!valid_export_destination(Path::new("drivers")));
    }

    #[test]
    fn failed_move_of_completed_job_is_reported_without_reexecution() {
        let state_dir = temp_state_dir("completed-move");
        let (queue, results, done) = ensure_dirs(&state_dir).unwrap();
        let job_path = queue.join("task.json");
        fs::write(
            &job_path,
            serde_json::to_string(&job("task-1", "operator")).unwrap(),
        )
        .unwrap();
        fs::create_dir(done.join("task-1.json")).unwrap();

        let first_run = run(&state_dir, true, 0);
        assert!(first_run.is_err());
        assert!(job_path.exists());
        let result_path = results.join("task-1.result.json");
        let original_result = fs::read_to_string(&result_path).unwrap();

        fs::remove_dir_all(done.join("task-1.json")).unwrap();
        assert!(run(&state_dir, true, 0).is_ok());
        assert_eq!(fs::read_to_string(&result_path).unwrap(), original_result);
        assert!(state_dir.join("rejected").join("task.json").exists());
        fs::remove_dir_all(&state_dir).unwrap();
    }

    #[test]
    fn failed_move_of_rejected_job_is_reported() {
        let state_dir = temp_state_dir("rejected-move");
        let (queue, _, _) = ensure_dirs(&state_dir).unwrap();
        let job_path = queue.join("invalid.json");
        fs::write(&job_path, "not valid JSON").unwrap();
        let rejected_path = state_dir.join("rejected").join("invalid.json");
        fs::create_dir_all(&rejected_path).unwrap();

        assert!(run(&state_dir, true, 0).is_err());
        assert!(job_path.exists());
        fs::remove_dir_all(&state_dir).unwrap();
    }

    #[test]
    fn status_counts_propagate_directory_read_errors() {
        let state_dir = temp_state_dir("status-read-error");
        fs::create_dir_all(&state_dir).unwrap();
        let not_a_directory = state_dir.join("not-a-directory");
        fs::write(&not_a_directory, "file").unwrap();

        assert!(count_entries(&not_a_directory).is_err());
        fs::remove_dir_all(&state_dir).unwrap();
    }

    #[test]
    fn status_creates_rejected_quarantine_directory() {
        let state_dir = temp_state_dir("status-rejected");
        status(&state_dir).unwrap();

        assert!(state_dir.join("rejected").is_dir());
        fs::write(state_dir.join("rejected").join("invalid.json"), "bad").unwrap();
        assert_eq!(count_entries(&state_dir.join("rejected")).unwrap(), 1);

        fs::remove_dir_all(&state_dir).unwrap();
    }

    #[test]
    fn run_propagates_log_write_errors() {
        let state_dir = temp_state_dir("log-write-error");
        ensure_dirs(&state_dir).unwrap();
        fs::create_dir(state_dir.join("agent.log")).unwrap();

        assert!(run(&state_dir, true, 0).is_err());
        fs::remove_dir_all(&state_dir).unwrap();
    }
}
