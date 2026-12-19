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

/// Verifie qu'un chemin est absolu, local et ne contient ni traversee, ni
/// caractere ou nom de peripherique interdit par Windows.
pub fn validate_local_path(path: &Path) -> Result<(), CoreError> {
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
    let windows_absolute = text.len() >= 3
        && text.as_bytes()[0].is_ascii_alphabetic()
        && text.as_bytes()[1] == b':'
        && matches!(text.as_bytes()[2], b'\\' | b'/');
    if !path.is_absolute() && !windows_absolute {
        return Err(CoreError::InvalidArgument(format!(
            "le chemin doit etre absolu : {}",
            path.display()
        )));
    }
    if text.chars().any(char::is_control) {
        return Err(CoreError::PolicyViolation(format!(
            "caractere de controle interdit dans le chemin : {text}"
        )));
    }

    // Retire le prefixe de lecteur (`C:`) avant de controler chaque segment.
    let body = if text.len() >= 2
        && text.as_bytes()[0].is_ascii_alphabetic()
        && text.as_bytes()[1] == b':'
    {
        &text[2..]
    } else {
        &text[..]
    };
    for segment in body.split(['\\', '/']) {
        if segment == "." || segment == ".." {
            return Err(CoreError::PolicyViolation(format!(
                "traversee de repertoire interdite : {text}"
            )));
        }
        if segment.is_empty() {
            continue;
        }
        validate_path_segment(segment, &text)?;
    }
    Ok(())
}

fn validate_path_segment(segment: &str, full_path: &str) -> Result<(), CoreError> {
    if segment
        .chars()
        .any(|c| matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return Err(CoreError::PolicyViolation(format!(
            "caractere interdit dans un segment de chemin : {full_path}"
        )));
    }
    if segment.ends_with([' ', '.']) {
        return Err(CoreError::PolicyViolation(format!(
            "segment de chemin termine par un espace ou un point : {full_path}"
        )));
    }
    if is_reserved_device_segment(segment) {
        return Err(CoreError::PolicyViolation(format!(
            "nom de peripherique Windows interdit dans le chemin : {full_path}"
        )));
    }
    Ok(())
}

/// Windows nomme les peripheriques d'apres le segment avant la premiere
/// extension (`CON`, `NUL.txt`, `COM1.log`, `LPT9`, `CLOCK$`...).
fn is_reserved_device_segment(segment: &str) -> bool {
    let upper = segment
        .split('.')
        .next()
        .unwrap_or(segment)
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CLOCK$" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    upper.len() == 4
        && (upper.starts_with("COM") || upper.starts_with("LPT"))
        && matches!(upper.as_bytes()[3], b'1'..=b'9')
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
        assert!(validate_local_path(Path::new(r"C:\Program Files\WinClean 2.0\plan.json")).is_ok());
        assert!(validate_local_path(Path::new(r"C:\backup..old\drivers")).is_ok());
        assert!(validate_local_path(Path::new("backups\\drivers")).is_err());
        assert!(validate_local_path(Path::new("C:drivers")).is_err());
        assert!(validate_local_path(Path::new(r"\\server\share\backups")).is_err());
        assert!(validate_local_path(Path::new("//server/share/backups")).is_err());
        assert!(validate_local_path(Path::new(r"\\.\PhysicalDrive0")).is_err());
        assert!(validate_local_path(Path::new(r"\\?\C:\Windows")).is_err());
        assert!(validate_local_path(Path::new(r"C:\backups\..\Windows")).is_err());
        assert!(validate_local_path(Path::new(r"C:\backups\.\drivers")).is_err());
        assert!(validate_local_path(Path::new("C:\\backups\\bad\0name")).is_err());
        assert!(validate_local_path(Path::new("C:\\backups\\bad\nname")).is_err());
    }

    #[test]
    fn local_path_validation_rejects_alternate_streams_and_invalid_segments() {
        for path in [
            r"C:\backups\file:stream",
            r"C:\backups\file::$DATA",
            r"C:\backups\trailing.",
            r"C:\backups\trailing ",
            r"C:\backups\bad<name",
            r"C:\backups\bad>name",
            "C:\\backups\\bad\"name",
            r"C:\backups\bad|name",
            r"C:\backups\bad?name",
            r"C:\backups\bad*name",
        ] {
            assert!(
                validate_local_path(Path::new(path)).is_err(),
                "path: {path}"
            );
        }
    }

    #[test]
    fn local_path_validation_rejects_windows_device_names() {
        for path in [
            r"C:\backups\CON",
            r"C:\backups\con.txt",
            r"C:\backups\PRN",
            r"C:\backups\AUX.log",
            r"C:\backups\NUL ",
            r"C:\backups\NUL.tar.gz",
            r"C:\backups\CLOCK$",
            r"C:\backups\CONIN$",
            r"C:\backups\CONOUT$",
            r"C:\backups\COM1",
            r"C:\backups\com9.log",
            r"C:\backups\LPT1",
            r"C:\backups\LPT9 .txt",
        ] {
            assert!(
                validate_local_path(Path::new(path)).is_err(),
                "path: {path}"
            );
        }
        assert!(validate_local_path(Path::new(r"C:\backups\CONSOLE\file.txt")).is_ok());
        assert!(validate_local_path(Path::new(r"C:\backups\COM0\file.txt")).is_ok());
        assert!(validate_local_path(Path::new(r"C:\backups\.hidden\file.txt")).is_ok());
    }
}
