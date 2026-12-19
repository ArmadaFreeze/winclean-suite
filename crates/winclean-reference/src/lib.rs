//! Reference Manager : empreinte de compatibilite obligatoire (section 6.2).
//!
//! Une source n'est utilisee pour remplacer des fichiers que si edition,
//! architecture, build, langue et niveau de mise a jour sont compatibles.
//! Sinon elle peut servir au diagnostic, jamais au remplacement.

use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use winclean_core::error::CoreError;
use winclean_core::models::SystemInfo;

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateArtifact {
    pub name: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateManifest {
    pub schema_version: u32,
    pub version: String,
    pub published_at_utc: String,
    pub artifact: UpdateArtifact,
    pub publisher_thumbprint: String,
}

impl UpdateManifest {
    pub fn load(path: &Path) -> Result<Self, CoreError> {
        let data = std::fs::read_to_string(path)?;
        let mut manifest: UpdateManifest = serde_json::from_str(&data)?;
        if manifest.schema_version != 1 {
            return Err(CoreError::InvalidArgument(format!(
                "schema de manifeste de mise a jour non pris en charge : {}",
                manifest.schema_version
            )));
        }
        if manifest.version.trim().is_empty()
            || manifest.version.trim() != manifest.version
            || !valid_artifact_name(&manifest.artifact.name)
            || !valid_sha256(&manifest.artifact.sha256)
            || !valid_published_at(&manifest.published_at_utc)
        {
            return Err(CoreError::InvalidArgument(
                "manifeste de mise a jour incomplet ou invalide".into(),
            ));
        }
        manifest.publisher_thumbprint = normalized_thumbprint(&manifest.publisher_thumbprint)
            .map_err(|_| {
                CoreError::InvalidArgument(
                    "empreinte d'editeur invalide dans le manifeste : 40 caracteres hexadecimaux attendus"
                        .into(),
                )
            })?;
        Ok(manifest)
    }
}

fn valid_published_at(value: &str) -> bool {
    chrono::DateTime::parse_from_rfc3339(value).is_ok()
}

fn valid_artifact_name(name: &str) -> bool {
    if name.is_empty()
        || name.len() > 255
        || name.trim() != name
        || name == "."
        || name == ".."
        || name.ends_with('.')
        || name.chars().any(|c| {
            c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        })
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CLOCK$" | "CONIN$" | "CONOUT$"
    ) || (stem.len() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && matches!(stem.as_bytes()[3], b'1'..=b'9'));
    !reserved
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateVerification {
    pub compatible: bool,
    pub version: String,
    pub artifact_name: String,
    pub sha256: String,
    pub authenticode_status: String,
    pub signer_thumbprint: Option<String>,
    pub publisher_thumbprint: String,
}

/// Refuse les URL non HTTPS et les formes ambigues pour le telechargement des mises a jour.
pub fn validate_https_url(url: &str) -> Result<(), CoreError> {
    let invalid = || CoreError::InvalidArgument("URL de mise a jour HTTPS requise".into());
    if url.trim() != url
        || url.len() <= "https://".len()
        || url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\' || c == '#')
        || !url.as_bytes()[.."https://".len()].eq_ignore_ascii_case(b"https://")
    {
        return Err(invalid());
    }

    let after_scheme = &url["https://".len()..];
    let authority = after_scheme.split(['/', '?']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return Err(invalid());
    }

    if let Some(rest) = authority.strip_prefix('[') {
        let Some((ipv6, suffix)) = rest.split_once(']') else {
            return Err(invalid());
        };
        if ipv6.is_empty()
            || !ipv6
                .chars()
                .all(|c| c.is_ascii_hexdigit() || matches!(c, ':' | '.'))
        {
            return Err(invalid());
        }
        if !suffix.is_empty() {
            let Some(port) = suffix.strip_prefix(':') else {
                return Err(invalid());
            };
            if !valid_url_port(port) {
                return Err(invalid());
            }
        }
    } else {
        let host = match authority.rsplit_once(':') {
            Some((host, port)) => {
                if !valid_url_port(port) {
                    return Err(invalid());
                }
                host
            }
            None => authority,
        };
        if host.is_empty()
            || host.len() > 253
            || host.ends_with('.')
            || host.split('.').any(|label| {
                label.is_empty()
                    || label.len() > 63
                    || label.starts_with('-')
                    || label.ends_with('-')
                    || !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            })
        {
            return Err(invalid());
        }
    }
    Ok(())
}

fn valid_url_port(port: &str) -> bool {
    !port.is_empty()
        && port.len() <= 5
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().map(|value| value != 0).unwrap_or(false)
}

/// Telecharge un fichier via PowerShell sur Windows, avec redirections HTTPS controlees.
pub fn download_https_file(url: &str, destination: &Path) -> Result<(), CoreError> {
    validate_https_url(url)?;
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    #[cfg(target_os = "windows")]
    {
        use std::process::Command;

        let script = r#"
$ErrorActionPreference = 'Stop'
$current = New-Object System.Uri($env:WINCLEAN_UPDATE_URL)
if ($current.Scheme -ine 'https') { throw 'URL initiale non HTTPS' }
$redirects = 0
while ($true) {
  $request = [System.Net.HttpWebRequest]::Create($current)
  $request.Method = 'GET'
  $request.AllowAutoRedirect = $false
  $request.UserAgent = 'winclean-update'
  try {
    $response = [System.Net.HttpWebResponse]$request.GetResponse()
    $status = [int]$response.StatusCode
    if ($status -ge 300 -and $status -le 399) {
      $location = $response.Headers['Location']
      $response.Close()
      if ([string]::IsNullOrWhiteSpace($location)) { throw 'Redirection HTTPS sans destination' }
      $redirects++
      if ($redirects -gt 10) { throw 'Trop de redirections HTTPS' }
      $next = New-Object System.Uri($current, $location)
      if ($next.Scheme -ine 'https') { throw 'Redirection non HTTPS refusee' }
      if (-not [string]::IsNullOrEmpty($next.UserInfo)) { throw 'Redirection avec identifiants refusee' }
      if (-not [string]::IsNullOrEmpty($next.Fragment)) { throw 'Redirection avec fragment refusee' }
      $absoluteRedirect = $next.AbsoluteUri
      if ($absoluteRedirect.IndexOf('\') -ge 0) { throw 'Redirection avec antislash refusee' }
      if ($absoluteRedirect.IndexOf('#') -ge 0) { throw 'Redirection avec fragment refusee' }
      if ($absoluteRedirect -match '[\s\p{C}]') { throw 'Redirection avec caractere ambigu refusee' }
      $current = $next
      continue
    }
    if ($status -ne 200) { throw ('Reponse HTTP inattendue: ' + $status) }
    $inputStream = $response.GetResponseStream()
    $outputStream = [System.IO.File]::Create($env:WINCLEAN_UPDATE_DEST)
    try {
      $buffer = New-Object byte[] 65536
      while (($read = $inputStream.Read($buffer, 0, $buffer.Length)) -gt 0) {
        $outputStream.Write($buffer, 0, $read)
      }
    } finally {
      $outputStream.Dispose()
      $inputStream.Dispose()
      $response.Close()
    }
    break
  } catch {
    throw
  }
}
"#;
        let output = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("WINCLEAN_UPDATE_URL", url)
            .env("WINCLEAN_UPDATE_DEST", destination)
            .output()
            .map_err(|e| {
                CoreError::InvalidArgument(format!(
                    "impossible de telecharger la mise a jour : {e}"
                ))
            })?;
        if !output.status.success() {
            let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(CoreError::InvalidArgument(if detail.is_empty() {
                "telechargement HTTPS de la mise a jour echoue".into()
            } else {
                format!("telechargement HTTPS de la mise a jour echoue : {detail}")
            }));
        }
        if !destination.is_file() {
            return Err(CoreError::InvalidArgument(
                "telechargement termine sans fichier destine".into(),
            ));
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (url, destination);
        Err(CoreError::InvalidArgument(
            "le telechargement de mise a jour est disponible uniquement sur Windows".into(),
        ))
    }
}

/// Lance l'installation MSI uniquement apres verification externe du manifeste et de la signature.
pub fn install_msi(msi: &Path) -> Result<(), CoreError> {
    if !msi
        .extension()
        .and_then(|v| v.to_str())
        .is_some_and(|v| v.eq_ignore_ascii_case("msi"))
    {
        return Err(CoreError::InvalidArgument(
            "installation autorisee uniquement pour un fichier MSI".into(),
        ));
    }
    #[cfg(target_os = "windows")]
    {
        use std::process::Command;

        let output = Command::new("msiexec.exe")
            .arg("/i")
            .arg(msi)
            .arg("/norestart")
            .output()
            .map_err(|e| CoreError::InvalidArgument(format!("impossible de lancer MSI: {e}")))?;
        match output.status.code() {
            Some(0) => Ok(()),
            Some(3010) => Ok(()),
            Some(code) => Err(CoreError::InvalidArgument(format!(
                "installation MSI echouee avec le code {code}"
            ))),
            None => Err(CoreError::InvalidArgument(
                "installation MSI interrompue".into(),
            )),
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = msi;
        Err(CoreError::InvalidArgument(
            "l'installation MSI est disponible uniquement sur Windows".into(),
        ))
    }
}

fn normalized_thumbprint(value: &str) -> Result<String, CoreError> {
    let thumbprint: String = value.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    if thumbprint.len() != 40
        || !thumbprint
            .chars()
            .all(|c| c.is_ascii_digit() || c.is_ascii_hexdigit())
    {
        return Err(CoreError::InvalidArgument(
            "empreinte d'editeur invalide : attendre 40 caracteres hexadecimaux SHA-1".into(),
        ));
    }
    Ok(thumbprint.to_ascii_uppercase())
}

/// Verifie un artefact de mise a jour par son SHA-256 et sa signature Authenticode.
pub fn verify_update_artifact(
    manifest: &UpdateManifest,
    artifact: &Path,
    publisher_thumbprint: &str,
) -> Result<UpdateVerification, CoreError> {
    let expected_thumbprint = normalized_thumbprint(publisher_thumbprint)?;
    let manifest_thumbprint = normalized_thumbprint(&manifest.publisher_thumbprint)?;
    if expected_thumbprint != manifest_thumbprint {
        return Err(CoreError::InvalidSource(
            "l'empreinte du manifeste ne correspond pas a l'editeur accepte".into(),
        ));
    }

    let actual_sha256 = sha256_file(artifact)?;
    if !manifest
        .artifact
        .sha256
        .eq_ignore_ascii_case(&actual_sha256)
    {
        return Err(CoreError::InvalidSource(format!(
            "empreinte de l'artefact invalide : attendu {}, obtenu {}",
            manifest.artifact.sha256, actual_sha256
        )));
    }

    #[cfg(target_os = "windows")]
    {
        use std::process::Command;

        let script = r#"
$signature = Get-AuthenticodeSignature -FilePath $env:WINCLEAN_UPDATE_ARTIFACT
[ordered]@{
  status = $signature.Status.ToString()
  thumbprint = if ($signature.SignerCertificate) { $signature.SignerCertificate.Thumbprint } else { $null }
} | ConvertTo-Json -Compress
"#;
        let output = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("WINCLEAN_UPDATE_ARTIFACT", artifact)
            .env("WINCLEAN_UPDATE_THUMBPRINT", &expected_thumbprint)
            .output()
            .map_err(|e| {
                CoreError::InvalidArgument(format!(
                    "impossible de lancer la verification Authenticode : {e}"
                ))
            })?;
        if !output.status.success() {
            return Err(CoreError::InvalidArgument(
                "verification Authenticode echouee".into(),
            ));
        }
        let signature: serde_json::Value = serde_json::from_slice(output.stdout.as_slice())
            .map_err(|e| {
                CoreError::InvalidArgument(format!("sortie Authenticode invalide : {e}"))
            })?;
        let status = signature
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown")
            .to_string();
        let signer_thumbprint = signature
            .get("thumbprint")
            .and_then(|v| v.as_str())
            .and_then(|v| normalized_thumbprint(v).ok());

        if status != "Valid" {
            return Err(CoreError::InvalidSource(format!(
                "signature Authenticode invalide : {status}"
            )));
        }
        if signer_thumbprint.as_deref() != Some(expected_thumbprint.as_str()) {
            return Err(CoreError::InvalidSource(
                "l'empreinte du signataire ne correspond pas a l'editeur accepte".into(),
            ));
        }

        Ok(UpdateVerification {
            compatible: true,
            version: manifest.version.clone(),
            artifact_name: manifest.artifact.name.clone(),
            sha256: actual_sha256,
            authenticode_status: status,
            signer_thumbprint,
            publisher_thumbprint: expected_thumbprint,
        })
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (&manifest, publisher_thumbprint);
        Err(CoreError::InvalidArgument(
            "la verification Authenticode est disponible uniquement sur Windows".into(),
        ))
    }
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

fn norm_architecture(s: &str) -> String {
    match norm(s).as_str() {
        "x64" | "x86_64" | "x86-64" | "amd64" => "x64".to_string(),
        "arm64" | "aarch64" => "arm64".to_string(),
        "x86" | "i386" | "i686" => "x86".to_string(),
        other => other.to_string(),
    }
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
    let source_path = Path::new(&source.path);
    let path_is_local = winclean_core::exec::validate_local_path(source_path).is_ok();
    if !path_is_local {
        reject.push(format!(
            "chemin de source non local ou invalide : {}",
            source.path
        ));
    }
    if let Some(expected) = source.sha256.as_deref() {
        if !valid_sha256(expected) {
            reject.push(
                "empreinte SHA-256 de source invalide : 64 caracteres hexadecimaux attendus"
                    .to_string(),
            );
        } else if path_is_local {
            match sha256_file(source_path) {
                Ok(actual) if actual.eq_ignore_ascii_case(expected) => {}
                Ok(actual) => reject.push(format!(
                    "empreinte SHA-256 de la source differente : attendu {expected}, obtenu {actual}"
                )),
                Err(e) => reject.push(format!(
                    "impossible de verifier l'empreinte de la source {} : {e}",
                    source.path
                )),
            }
        }
    }
    if norm_architecture(&source.architecture) != norm_architecture(&target.architecture) {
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

fn valid_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Verifie qu'un manifeste de source declare un chemin local absolu et,
/// lorsqu'une empreinte SHA-256 est fournie, qu'elle est bien formee.
pub fn load_source_manifest(path: &Path) -> Result<SourceFingerprint, CoreError> {
    let data = std::fs::read_to_string(path)?;
    let manifest: SourceFingerprint = serde_json::from_str(&data)?;
    winclean_core::exec::validate_local_path(Path::new(&manifest.path)).map_err(|e| {
        CoreError::InvalidSource(format!("chemin de source invalide dans le manifeste : {e}"))
    })?;
    if let Some(hash) = manifest.sha256.as_deref() {
        if !valid_sha256(hash) {
            return Err(CoreError::InvalidSource(
                "empreinte SHA-256 de source invalide : 64 caracteres hexadecimaux attendus".into(),
            ));
        }
    }
    Ok(manifest)
}

/// Divergence bloquante pour toute reparation.
pub fn ensure_repair_source(
    target: &SystemInfo,
    source: &SourceFingerprint,
) -> Result<(), CoreError> {
    if !Path::new(&source.path).is_file() {
        return Err(CoreError::InvalidSource(format!(
            "fichier source introuvable ou invalide : {}",
            source.path
        )));
    }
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
    fn architecture_aliases_are_compatible() {
        let mut amd64_source = source();
        amd64_source.architecture = "x86_64".into();
        assert_eq!(
            validate_source(&system(), &amd64_source),
            SourceCompatibility::Compatible
        );

        let mut arm_target = system();
        arm_target.architecture = "ARM64".into();
        let mut arm_source = source();
        arm_source.architecture = "aarch64".into();
        assert_eq!(
            validate_source(&arm_target, &arm_source),
            SourceCompatibility::Compatible
        );

        let mut x86_target = system();
        x86_target.architecture = "x86".into();
        assert!(matches!(
            validate_source(&x86_target, &source()),
            SourceCompatibility::Rejected { .. }
        ));
    }

    #[test]
    fn unsigned_source_is_rejected() {
        let mut s = source();
        s.signature_verified = false;
        assert!(ensure_repair_source(&system(), &s).is_err());
    }

    #[test]
    fn missing_repair_source_is_rejected_without_sha256() {
        let mut s = source();
        s.sha256 = None;
        s.path = std::env::temp_dir()
            .join(format!(
                "winclean-missing-source-{}.wim",
                std::process::id()
            ))
            .to_string_lossy()
            .to_string();
        let _ = std::fs::remove_file(&s.path);
        assert!(ensure_repair_source(&system(), &s).is_err());
    }

    #[test]
    fn existing_repair_source_without_sha256_is_accepted() {
        let root =
            std::env::temp_dir().join(format!("winclean-existing-source-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("install.wim");
        std::fs::write(&file, b"source test").unwrap();

        let mut s = source();
        s.sha256 = None;
        s.path = file.to_string_lossy().to_string();
        assert!(ensure_repair_source(&system(), &s).is_ok());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn update_thumbprint_requires_valid_sha1_format() {
        assert!(normalized_thumbprint("0123456789abcdef0123456789abcdef01234567").is_ok());
        assert!(normalized_thumbprint("short").is_err());
    }

    #[test]
    fn update_download_requires_https() {
        for valid in [
            "https://example.com/update.msi",
            "https://example.com/update.msi?token=abc",
            "HTTPS://EXAMPLE.COM/update.msi",
            "https://example.com:8443/update.msi",
            "https://[::1]:8443/update.msi",
            "https://example.com/update?email=a@b",
        ] {
            assert!(validate_https_url(valid).is_ok(), "URL refusee : {valid}");
        }
        for invalid in [
            "http://example.com/update.msi",
            "https://",
            "https://user@example.com/update.msi",
            "https://example.com@evil.com/update.msi",
            "https://example.com/update.msi#fragment",
            "https://example.com/a b",
            "https://example.com\\evil.com/update.msi",
            "https://example.com/\\evil.com/update.msi",
            "https://example.com\\@evil.com/update.msi",
            "https://example.com:0/update.msi",
            "https://example.com:65536/update.msi",
            "https://example.com:abc/update.msi",
            "https://example.com:/update.msi",
            "https://-example.com/update.msi",
            "https://example..com/update.msi",
            "https://example.com./update.msi",
            "https://[::1/update.msi",
            "https://[gg::1]/update.msi",
            "https://example.com/update\0.msi",
            "https://example.com/update\n.msi",
            "https:///update.msi",
        ] {
            assert!(
                validate_https_url(invalid).is_err(),
                "URL acceptee a tort : {invalid:?}"
            );
        }
    }

    #[test]
    fn source_manifest_rejects_invalid_paths_and_hashes() {
        for (name, path_value, sha256) in [
            ("unc", r"\\server\share\install.wim", None),
            ("traversal", r"C:\sources\..\Windows\winre.wim", None),
            ("relative", r"sources\install.wim", None),
            ("bad-hash", r"C:\sources\install.wim", Some("pas-un-sha256")),
            (
                "short-hash",
                r"C:\sources\install.wim",
                Some("0123456789abcdef"),
            ),
        ] {
            let manifest = serde_json::json!({
                "path": path_value,
                "edition": "Pro",
                "architecture": "x64",
                "build": 22631,
                "ubr": 3000,
                "language": "fr-FR",
                "sha256": sha256,
                "signature_verified": true,
                "official_microsoft": true
            });
            let root = std::env::temp_dir().join(format!(
                "winclean-source-manifest-{name}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
            ));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            let manifest_path = root.join("winclean-source.json");
            std::fs::write(&manifest_path, manifest.to_string()).unwrap();
            assert!(
                load_source_manifest(&manifest_path).is_err(),
                "manifeste accepte a tort : {name}"
            );
            let _ = std::fs::remove_dir_all(&root);
        }
    }

    #[test]
    fn source_manifest_hash_mismatch_is_rejected() {
        let root = std::env::temp_dir().join(format!(
            "winclean-source-hash-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let image = root.join("install.wim");
        std::fs::write(&image, b"image de test").unwrap();
        let actual = sha256_file(&image).unwrap();

        let mut source_with_hash = source();
        source_with_hash.path = image.to_string_lossy().to_string();
        source_with_hash.sha256 = Some(actual.clone());
        assert_eq!(
            validate_source(&system(), &source_with_hash),
            SourceCompatibility::Compatible
        );

        let mut wrong_hash = source_with_hash.clone();
        wrong_hash.sha256 = Some("0".repeat(64));
        assert!(matches!(
            validate_source(&system(), &wrong_hash),
            SourceCompatibility::Rejected { .. }
        ));
        assert!(ensure_repair_source(&system(), &wrong_hash).is_err());

        let manifest = serde_json::json!({
            "path": image.to_string_lossy(),
            "edition": "Pro",
            "architecture": "x64",
            "build": 22631,
            "ubr": 3000,
            "language": "fr-FR",
            "sha256": actual,
            "signature_verified": true,
            "official_microsoft": true
        });
        let manifest_path = root.join("winclean-source.json");
        std::fs::write(&manifest_path, manifest.to_string()).unwrap();
        assert!(load_source_manifest(&manifest_path).is_ok());

        let mut missing = source_with_hash.clone();
        missing.path = root.join("absent.wim").to_string_lossy().to_string();
        assert!(matches!(
            validate_source(&system(), &missing),
            SourceCompatibility::Rejected { .. }
        ));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn source_manifest_without_hash_stays_optional() {
        let root = std::env::temp_dir().join(format!(
            "winclean-source-nohash-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let manifest = serde_json::json!({
            "path": r"E:\sources\install.wim",
            "edition": "Pro",
            "architecture": "x64",
            "build": 22631,
            "ubr": 3000,
            "language": "fr-FR",
            "sha256": null,
            "signature_verified": true,
            "official_microsoft": true
        });
        let manifest_path = root.join("winclean-source.json");
        std::fs::write(&manifest_path, manifest.to_string()).unwrap();
        let loaded = load_source_manifest(&manifest_path).unwrap();
        assert!(loaded.sha256.is_none());
        assert_eq!(
            validate_source(&system(), &loaded),
            SourceCompatibility::Compatible
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn update_manifest_load_rejects_unknown_schema() {
        let root =
            std::env::temp_dir().join(format!("winclean-update-manifest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("update-manifest.json");
        std::fs::write(
            &path,
            r#"{"schema_version":2,"version":"0.2.0","published_at_utc":"2026-12-18T00:00:00Z","artifact":{"name":"winclean-0.2.0-x64.msi","sha256":"0000000000000000000000000000000000000000000000000000000000000000"},"publisher_thumbprint":"0123456789abcdef0123456789abcdef01234567"}"#,
        )
        .unwrap();
        assert!(UpdateManifest::load(&path).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    fn write_manifest(name: &str, content: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "winclean-update-manifest-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("update-manifest.json");
        std::fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn update_manifest_load_accepts_valid_manifest() {
        let path = write_manifest(
            "valid",
            r#"{"schema_version":1,"version":"0.2.0","published_at_utc":"2026-12-18T00:00:00Z","artifact":{"name":"winclean-0.2.0-x64.msi","sha256":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"},"publisher_thumbprint":"0123456789abcdef0123456789abcdef01234567"}"#,
        );
        let manifest = UpdateManifest::load(&path).expect("manifeste valide");
        assert_eq!(manifest.schema_version, 1);
        assert_eq!(manifest.version, "0.2.0");
        assert_eq!(manifest.artifact.name, "winclean-0.2.0-x64.msi");
        assert_eq!(
            manifest.publisher_thumbprint,
            "0123456789ABCDEF0123456789ABCDEF01234567"
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn update_manifest_rejects_unsafe_names_and_metadata() {
        for (label, artifact_name) in [
            ("empty", ""),
            ("parent", ".."),
            ("path", "../evil.msi"),
            ("separator", "sub/evil.msi"),
            ("backslash", r"sub\evil.msi"),
            ("colon", "C:evil.msi"),
            ("reserved", "CON.msi"),
            ("reserved-com", "COM1.msi"),
            ("trailing-dot", "evil.msi."),
            ("leading-space", " evil.msi"),
            ("control", "evil\u{7}.msi"),
        ] {
            let manifest = serde_json::json!({
                "schema_version": 1,
                "version": "0.2.0",
                "published_at_utc": "2026-12-18T00:00:00Z",
                "artifact": {
                    "name": artifact_name,
                    "sha256": "0".repeat(64)
                },
                "publisher_thumbprint": "0123456789abcdef0123456789abcdef01234567"
            });
            let path = write_manifest(label, &manifest.to_string());
            assert!(
                UpdateManifest::load(&path).is_err(),
                "nom d'artefact accepte a tort : {artifact_name:?}"
            );
            let _ = std::fs::remove_dir_all(path.parent().unwrap());
        }

        for (label, published_at, thumbprint) in [
            (
                "bad-date",
                "pas-une-date",
                "0123456789abcdef0123456789abcdef01234567",
            ),
            (
                "bad-thumbprint",
                "2026-12-18T00:00:00Z",
                "pas-une-empreinte",
            ),
        ] {
            let manifest = serde_json::json!({
                "schema_version": 1,
                "version": "0.2.0",
                "published_at_utc": published_at,
                "artifact": {
                    "name": "winclean-0.2.0-x64.msi",
                    "sha256": "0".repeat(64)
                },
                "publisher_thumbprint": thumbprint
            });
            let path = write_manifest(label, &manifest.to_string());
            assert!(
                UpdateManifest::load(&path).is_err(),
                "cas accepte : {label}"
            );
            let _ = std::fs::remove_dir_all(path.parent().unwrap());
        }
    }

    #[test]
    fn update_manifest_load_rejects_bad_sha256() {
        let short = write_manifest(
            "short-sha",
            r#"{"schema_version":1,"version":"0.2.0","published_at_utc":"2026-12-18T00:00:00Z","artifact":{"name":"winclean-0.2.0-x64.msi","sha256":"abcd"},"publisher_thumbprint":"0123456789abcdef0123456789abcdef01234567"}"#,
        );
        assert!(UpdateManifest::load(&short).is_err());
        let _ = std::fs::remove_dir_all(short.parent().unwrap());

        let non_hex = write_manifest(
            "non-hex-sha",
            r#"{"schema_version":1,"version":"0.2.0","published_at_utc":"2026-12-18T00:00:00Z","artifact":{"name":"winclean-0.2.0-x64.msi","sha256":"zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"},"publisher_thumbprint":"0123456789abcdef0123456789abcdef01234567"}"#,
        );
        assert!(UpdateManifest::load(&non_hex).is_err());
        let _ = std::fs::remove_dir_all(non_hex.parent().unwrap());
    }

    #[test]
    fn update_verify_rejects_thumbprint_mismatch_before_reading_artifact() {
        let manifest = UpdateManifest {
            schema_version: 1,
            version: "0.2.0".into(),
            published_at_utc: "2026-12-18T00:00:00Z".into(),
            artifact: UpdateArtifact {
                name: "winclean-0.2.0-x64.msi".into(),
                sha256: "0".repeat(64),
            },
            publisher_thumbprint: "0123456789abcdef0123456789abcdef01234567".into(),
        };
        let missing = std::path::Path::new("artifact-absent.msi");
        let error = verify_update_artifact(
            &manifest,
            missing,
            "ffffffffffffffffffffffffffffffffffffffff",
        )
        .expect_err("empreinte differente refusee");
        assert!(matches!(error, CoreError::InvalidSource(_)));
    }
}
