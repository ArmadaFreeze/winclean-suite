//! Execution sure de processus enfants.
//!
//! Les outils Microsoft (DISM, SFC, PnPUtil, reg, manage-bde) sont lances avec
//! des arguments separes. Aucune commande shell n'est construite par concatenation.

use std::path::Path;
use std::process::Command;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::error::CoreError;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandOutcome {
    pub program: String,
    pub args: Vec<String>,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u64,
    pub timed_out: bool,
}

impl CommandOutcome {
    pub fn success(&self) -> bool {
        self.exit_code == Some(0)
    }

    /// Codes Windows signalant qu'un redemarrage est requis.
    pub fn reboot_required(&self) -> bool {
        matches!(self.exit_code, Some(3010) | Some(1641))
    }

    /// Resume court pour les journaux.
    pub fn summary(&self) -> String {
        format!(
            "{} {} -> code {:?} ({} ms)",
            self.program,
            self.args.join(" "),
            self.exit_code,
            self.duration_ms
        )
    }
}

/// Lance un outil avec des arguments separes et capture la sortie.
pub fn run_tool(program: &str, args: &[String]) -> Result<CommandOutcome, CoreError> {
    let start = Instant::now();
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd.output().map_err(|source| CoreError::CommandFailed {
        program: program.to_string(),
        source,
    })?;
    let duration_ms = start.elapsed().as_millis() as u64;
    Ok(CommandOutcome {
        program: program.to_string(),
        args: args.to_vec(),
        exit_code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        duration_ms,
        timed_out: false,
    })
}

/// Verifie qu'un chemin est absolu, local et ne contient pas de traversee manifeste.
pub fn validate_local_path(path: &Path) -> Result<(), CoreError> {
    if !path.is_absolute() {
        return Err(CoreError::InvalidArgument(format!(
            "le chemin doit etre absolu : {}",
            path.display()
        )));
    }
    let text = path.to_string_lossy();
    let mut chars = text.chars();
    if matches!(
        (chars.next(), chars.next()),
        (Some('\\' | '/'), Some('\\' | '/'))
    ) {
        return Err(CoreError::PolicyViolation(format!(
            "les chemins UNC ou d'appareil ne sont pas acceptes : {text}"
        )));
    }
    if text.contains("..") {
        return Err(CoreError::PolicyViolation(format!(
            "traversee de repertoire interdite : {text}"
        )));
    }
    if text.contains('\0') {
        return Err(CoreError::PolicyViolation(format!(
            "caractere nul interdit dans le chemin : {text}"
        )));
    }
    Ok(())
}

/// Extrait les lignes contenant un motif (insensible a la casse) pour les journaux.
pub fn grep_lines(text: &str, needle: &str) -> Vec<String> {
    let needle = needle.to_lowercase();
    text.lines()
        .filter(|l| l.to_lowercase().contains(&needle))
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_path_validation_rejects_unc_traversal_and_relative_paths() {
        assert!(validate_local_path(Path::new(r"C:\backups\drivers")).is_ok());
        assert!(validate_local_path(Path::new("backups\\drivers")).is_err());
        assert!(validate_local_path(Path::new(r"\\server\share\backups")).is_err());
        assert!(validate_local_path(Path::new("//server/share/backups")).is_err());
        assert!(validate_local_path(Path::new(r"C:\backups\..\Windows")).is_err());
        assert!(validate_local_path(Path::new("C:\\backups\\bad\0name")).is_err());
    }
}
