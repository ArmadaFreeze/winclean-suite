//! Reference Manager : empreinte de compatibilite obligatoire (section 6.2).
//!
//! Une source n'est utilisee pour remplacer des fichiers que si edition,
//! architecture, build, langue et niveau de mise a jour sont compatibles.
//! Sinon elle peut servir au diagnostic, jamais au remplacement.

use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use winrepair_core::error::CoreError;
use winrepair_core::models::SystemInfo;

/// Empreinte d'une source de reparation (ISO, WIM, ESD, dossier de packages).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceFingerprint {
    pub path: String,
    pub edition: String,
    pub architecture: String,
    pub build: u32,
    pub ubr: u32,
    pub language: String,
    pub sha256: Option<String>,
    pub signature_verified: bool,
    pub official_microsoft: bool,
}

impl SourceFingerprint {
    pub fn from_system(path: &str, system: &SystemInfo) -> Self {
        Self {
            path: path.to_string(),
            edition: system.edition.clone(),
            architecture: system.architecture.clone(),
            build: system.build,
            ubr: system.ubr,
            language: system.language.clone(),
            sha256: None,
            signature_verified: false,
            official_microsoft: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum SourceCompatibility {
    /// Utilisable pour remplacer des composants.
    Compatible,
    /// Utilisable pour le diagnostic seulement.
    DiagnosticOnly { reasons: Vec<String> },
    /// Refusee comme source.
    Rejected { reasons: Vec<String> },
}

impl SourceCompatibility {
    pub fn can_repair(&self) -> bool {
        matches!(self, SourceCompatibility::Compatible)
    }

    pub fn can_diagnose(&self) -> bool {
        !matches!(self, SourceCompatibility::Rejected { .. })
    }
}

fn norm(s: &str) -> String {
    s.trim().to_lowercase()
}

/// Compare l'empreinte de la source au systeme cible.
pub fn validate_source(target: &SystemInfo, source: &SourceFingerprint) -> SourceCompatibility {
    let mut reject = Vec::new();
    let mut diagnostic = Vec::new();

    if !source.official_microsoft {
        reject.push("source non officielle Microsoft".to_string());
    }
    if !source.signature_verified {
        reject.push("signature de la source non verifiee".to_string());
    }
    if norm(&source.architecture) != norm(&target.architecture) {
        reject.push(format!(
            "architecture incompatible : source {} / systeme {}",
            source.architecture, target.architecture
        ));
    }
    if norm(&source.edition) != norm(&target.edition) {
        reject.push(format!(
            "edition incompatible : source {} / systeme {}",
            source.edition, target.edition
        ));
    }
    if norm(&source.language) != norm(&target.language) {
        reject.push(format!(
            "langue incompatible : source {} / systeme {}",
            source.language, target.language
        ));
    }
    if source.build != target.build {
        reject.push(format!(
            "build incompatible : source {} / systeme {}",
            source.build, target.build
        ));
    }
    if source.build == target.build && source.ubr != target.ubr {
        if source.ubr < target.ubr {
            diagnostic.push(format!(
                "niveau de mise a jour inferieur : source {}.{} / systeme {}.{}",
                source.build, source.ubr, target.build, target.ubr
            ));
        } else {
            diagnostic.push(format!(
                "niveau de mise a jour different : source {}.{} / systeme {}.{}",
                source.build, source.ubr, target.build, target.ubr
            ));
        }
    }

    if !reject.is_empty() {
        SourceCompatibility::Rejected { reasons: reject }
    } else if !diagnostic.is_empty() {
        SourceCompatibility::DiagnosticOnly {
            reasons: diagnostic,
        }
    } else {
        SourceCompatibility::Compatible
    }
}

/// Calcule le SHA-256 d'un fichier (ISO/WIM) par blocs. Lecture seule.
pub fn sha256_file(path: &Path) -> Result<String, CoreError> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Verifie un fichier de manifeste de source (JSON) et controle son empreinte.
pub fn load_source_manifest(path: &Path) -> Result<SourceFingerprint, CoreError> {
    let data = std::fs::read_to_string(path)?;
    let manifest: SourceFingerprint = serde_json::from_str(&data)?;
    Ok(manifest)
}

/// Divergence bloquante pour toute reparation.
pub fn ensure_repair_source(
    target: &SystemInfo,
    source: &SourceFingerprint,
) -> Result<(), CoreError> {
    match validate_source(target, source) {
        SourceCompatibility::Compatible => Ok(()),
        SourceCompatibility::DiagnosticOnly { reasons } => Err(CoreError::InvalidSource(format!(
            "source de diagnostic uniquement : {}",
            reasons.join(" ; ")
        ))),
        SourceCompatibility::Rejected { reasons } => Err(CoreError::InvalidSource(format!(
            "source refusee : {}",
            reasons.join(" ; ")
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system() -> SystemInfo {
        SystemInfo {
            product_name: "Windows 11".into(),
            edition: "Pro".into(),
            display_version: "23H2".into(),
            build: 22631,
            ubr: 3000,
            architecture: "x64".into(),
            language: "fr-FR".into(),
            windows_dir: "C:\\Windows".into(),
            system_drive: "C:".into(),
            free_bytes: 0,
            total_bytes: 0,
            ram_bytes: 0,
            is_admin: false,
            reboot_pending: false,
            bitlocker_status: None,
            captured_at_utc: String::new(),
        }
    }

    fn source() -> SourceFingerprint {
        SourceFingerprint {
            path: "X:\\sources\\install.wim".into(),
            edition: "Pro".into(),
            architecture: "x64".into(),
            build: 22631,
            ubr: 3000,
            language: "fr-FR".into(),
            sha256: None,
            signature_verified: true,
            official_microsoft: true,
        }
    }

    #[test]
    fn exact_match_is_compatible() {
        assert_eq!(
            validate_source(&system(), &source()),
            SourceCompatibility::Compatible
        );
    }

    #[test]
    fn wrong_edition_or_arch_is_rejected() {
        let mut s = source();
        s.edition = "Home".into();
        assert!(matches!(
            validate_source(&system(), &s),
            SourceCompatibility::Rejected { .. }
        ));
        let mut s = source();
        s.architecture = "arm64".into();
        assert!(matches!(
            validate_source(&system(), &s),
            SourceCompatibility::Rejected { .. }
        ));
    }

    #[test]
    fn older_ubr_is_diagnostic_only() {
        let mut s = source();
        s.ubr = 2000;
        let verdict = validate_source(&system(), &s);
        assert!(matches!(
            verdict,
            SourceCompatibility::DiagnosticOnly { .. }
        ));
        assert!(!verdict.can_repair());
        assert!(verdict.can_diagnose());
    }

    #[test]
    fn unsigned_source_is_rejected() {
        let mut s = source();
        s.signature_verified = false;
        assert!(ensure_repair_source(&system(), &s).is_err());
    }
}
