//! Orchestration DISM / SFC / CBS.
//!
//! Regles (section 7 du cahier des charges) :
//! - jamais deux operations DISM/CBS concurrentes sur la meme installation ;
//! - arguments separes, jamais de shell ;
//! - aucun remplacement direct de fichiers dans WinSxS ou System32 ;
//! - redemarrage requis signale et jamais ignore.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use winclean_core::error::CoreError;
use winclean_core::exec::{grep_lines, run_tool, validate_local_path, CommandOutcome};
use winclean_core::models::{Confidence, Issue, ObjectClass, ResultState, Severity};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServicingResult {
    pub operation: String,
    pub outcome: CommandOutcome,
    pub healthy: Option<bool>,
    pub reboot_required: bool,
    pub issues: Vec<Issue>,
}

fn dism_image_args(image: Option<&Path>) -> Vec<String> {
    match image {
        Some(path) => vec![
            "/Image:".to_string() + &path.to_string_lossy(),
            "/Cleanup-Image".to_string(),
        ],
        None => vec!["/Online".to_string(), "/Cleanup-Image".to_string()],
    }
}

fn validate_image_path(image: Option<&Path>) -> Result<(), CoreError> {
    if let Some(path) = image {
        validate_local_path(path)?;
    }
    Ok(())
}

/// DISM /CheckHealth : rapide, signale si une corruption est deja marquee.
pub fn check_health(image: Option<&Path>) -> Result<ServicingResult, CoreError> {
    validate_image_path(image)?;
    let mut args = dism_image_args(image);
    args.push("/CheckHealth".to_string());
    let outcome = run_tool("dism.exe", &args)?;
    Ok(interpret("DISM /CheckHealth", outcome))
}

/// DISM /ScanHealth : analyse complete, plus longue.
pub fn scan_health(image: Option<&Path>) -> Result<ServicingResult, CoreError> {
    validate_image_path(image)?;
    let mut args = dism_image_args(image);
    args.push("/ScanHealth".to_string());
    let outcome = run_tool("dism.exe", &args)?;
    Ok(interpret("DISM /ScanHealth", outcome))
}

/// DISM /RestoreHealth avec source optionnelle validee.
pub fn restore_health(
    image: Option<&Path>,
    source: Option<&Path>,
) -> Result<ServicingResult, CoreError> {
    validate_image_path(image)?;
    if let Some(src) = source {
        validate_local_path(src)?;
    }
    let mut args = dism_image_args(image);
    args.push("/RestoreHealth".to_string());
    if let Some(src) = source {
        args.push(format!("/Source:{}", src.display()));
        args.push("/LimitAccess".to_string());
    }
    let outcome = run_tool("dism.exe", &args)?;
    Ok(interpret("DISM /RestoreHealth", outcome))
}

/// SFC /scannow (en ligne uniquement).
pub fn sfc_scannow() -> Result<ServicingResult, CoreError> {
    let outcome = run_tool("sfc.exe", &["/scannow".to_string()])?;
    let mut result = interpret("SFC /scannow", outcome);
    if result.healthy.is_none() && result.outcome.success() {
        result.healthy = Some(result.outcome.stdout.to_lowercase().contains("100%"));
    }
    Ok(result)
}

/// Interprete la sortie d'un outil de servicing.
fn interpret(operation: &str, outcome: CommandOutcome) -> ServicingResult {
    let mut issues = Vec::new();
    let reboot_required = outcome.reboot_required();
    let mut healthy: Option<bool> = None;

    if outcome.success() {
        healthy = Some(true);
    } else if outcome.exit_code == Some(0x800f081f_u32 as i32) {
        healthy = Some(false);
        issues.push(
            Issue::new(
                "SERVICING-SOURCE-MISSING",
                "servicing",
                ObjectClass::ComponentStore,
                ResultState::Corrupted,
                Severity::High,
                Confidence::High,
                "Source de reparation introuvable",
                "DISM signale qu'aucune source compatible n'a ete trouvee (0x800F081F).",
            )
            .with_evidence(grep_lines(&outcome.stdout, "error"))
            .repairable(true),
        );
    } else if !outcome.success() && !reboot_required {
        issues.push(
            Issue::new(
                &format!("SERVICING-FAILED-{:?}", outcome.exit_code),
                "servicing",
                ObjectClass::ComponentStore,
                ResultState::Unknown,
                Severity::Medium,
                Confidence::Medium,
                &format!("{operation} a echoue"),
                "L'outil de servicing a retourne un code d'erreur non nul.",
            )
            .with_evidence(vec![outcome.summary()]),
        );
    }

    if reboot_required {
        issues.push(
            Issue::new(
                "SERVICING-REBOOT-REQUIRED",
                "servicing",
                ObjectClass::ComponentStore,
                ResultState::Unknown,
                Severity::Medium,
                Confidence::High,
                "Redemarrage requis pour terminer la reparation",
                "L'outil a retourne 3010/1641 : les operations reprennent apres redemarrage.",
            )
            .with_evidence(vec![outcome.summary()]),
        );
    }

    ServicingResult {
        operation: operation.to_string(),
        outcome,
        healthy,
        reboot_required,
        issues,
    }
}

/// Localise les journaux CBS/DISM utiles (lecture seule).
pub fn collect_log_tails(windows_dir: &Path) -> Vec<(String, String)> {
    let candidates = [
        windows_dir.join("Logs\\CBS\\CBS.log"),
        windows_dir.join("Logs\\DISM\\dism.log"),
    ];
    let mut result = Vec::new();
    for path in candidates {
        if let Ok(content) = std::fs::read_to_string(&path) {
            let lines: Vec<&str> = content.lines().rev().take(50).collect();
            let mut tail: Vec<&str> = lines;
            tail.reverse();
            result.push((path.to_string_lossy().to_string(), tail.join("\n")));
        }
    }
    result
}

/// Chemin du magasin de composants, uniquement pour diagnostic (jamais modifie directement).
pub fn component_store_path(windows_dir: &Path) -> PathBuf {
    windows_dir.join("WinSxS")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_args_use_explicit_image_switch() {
        let args = dism_image_args(Some(Path::new("D:\\Windows")));
        assert_eq!(args[0], "/Image:D:\\Windows");
        assert_eq!(args[1], "/Cleanup-Image");
    }

    #[test]
    fn online_args_default() {
        let args = dism_image_args(None);
        assert_eq!(
            args,
            vec!["/Online".to_string(), "/Cleanup-Image".to_string()]
        );
    }

    #[test]
    fn rejects_relative_unc_and_traversal_paths() {
        assert!(check_health(Some(Path::new("Windows"))).is_err());
        assert!(scan_health(Some(Path::new("\\\\server\\share\\Windows"))).is_err());
        assert!(restore_health(None, Some(Path::new("\\\\server\\share\\install.wim"))).is_err());
        assert!(restore_health(None, Some(Path::new("D:\\sources\\..\\Windows"))).is_err());
        assert!(restore_health(Some(Path::new("D:\\sources\\..\\Windows")), None).is_err());
    }

    #[test]
    fn detects_reboot_codes() {
        let mut out = CommandOutcome {
            program: "dism.exe".into(),
            args: vec![],
            exit_code: Some(3010),
            stdout: String::new(),
            stderr: String::new(),
            duration_ms: 1,
            timed_out: false,
        };
        assert!(out.reboot_required());
        let result = interpret("DISM", out.clone());
        assert!(result.reboot_required);
        out.exit_code = Some(0);
        assert!(interpret("DISM", out).healthy == Some(true));
    }
}
