//! Manifeste de mise a jour signe (Phase 2).
//!
//! Regles :
//! - le manifeste est signe en Ed25519 (cle publique hors depot ou fournie par
//!   l'operateur) ; une signature absente ou invalide est refusee ;
//! - l'URL de telechargement doit etre en HTTPS ;
//! - l'empreinte SHA-256 de l'artefact est verifiee avant toute installation ;
//! - winclean ne remplace jamais ses binaires tout seul : il signale la mise a
//!   jour et l'operateur telecharge puis installe l'artefact verifie.

use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::error::CoreError;

/// Version du schema du manifeste de mise a jour.
pub const UPDATE_SCHEMA: u32 = 1;

/// Cle publique Ed25519 par defaut, injectee au build via
/// `WINCLEAN_UPDATE_PUBLIC_KEY` (base64). Aucune cle privee dans le depot.
pub const DEFAULT_PUBLIC_KEY: Option<&str> = option_env!("WINCLEAN_UPDATE_PUBLIC_KEY");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateManifest {
    pub schema: u32,
    pub version: String,
    pub channel: String,
    pub published_at_utc: String,
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub notes: String,
    /// Signature Ed25519 (base64) du contenu canonique du manifeste.
    pub signature: String,
}

impl UpdateManifest {
    /// Representation canonique signee. Le champ `signature` n'en fait pas partie.
    pub fn canonical_payload(&self) -> String {
        format!(
            "winclean-update-v1\nschema={}\nversion={}\nchannel={}\npublished_at_utc={}\nurl={}\nsha256={}\nnotes={}\n",
            self.schema,
            self.version,
            self.channel,
            self.published_at_utc,
            self.url,
            self.sha256,
            self.notes
        )
    }

    /// Verifie la signature Ed25519 (cle publique base64) et la coherence des champs.
    pub fn verify(&self, public_key_b64: &str) -> Result<(), CoreError> {
        if self.schema != UPDATE_SCHEMA {
            return Err(CoreError::InvalidUpdate(format!(
                "schema de manifeste non pris en charge : {}",
                self.schema
            )));
        }
        if !self.url.starts_with("https://") {
            return Err(CoreError::InvalidUpdate(
                "URL de mise a jour non HTTPS refusee".into(),
            ));
        }
        if !is_sha256_hex(&self.sha256) {
            return Err(CoreError::InvalidUpdate(
                "empreinte SHA-256 du manifeste invalide".into(),
            ));
        }
        if self.signature.trim().is_empty() {
            return Err(CoreError::InvalidUpdate(
                "signature de mise a jour absente".into(),
            ));
        }
        let key_bytes = base64::engine::general_purpose::STANDARD
            .decode(public_key_b64.trim())
            .map_err(|_| CoreError::InvalidUpdate("cle publique base64 invalide".into()))?;
        let key_array: [u8; 32] = key_bytes.try_into().map_err(|_| {
            CoreError::InvalidUpdate("cle publique Ed25519 invalide (32 octets attendus)".into())
        })?;
        let key = VerifyingKey::from_bytes(&key_array)
            .map_err(|_| CoreError::InvalidUpdate("cle publique Ed25519 invalide".into()))?;
        let sig_bytes = base64::engine::general_purpose::STANDARD
            .decode(self.signature.trim())
            .map_err(|_| CoreError::InvalidUpdate("signature base64 invalide".into()))?;
        let sig_array: [u8; 64] = sig_bytes.try_into().map_err(|_| {
            CoreError::InvalidUpdate("signature Ed25519 invalide (64 octets attendus)".into())
        })?;
        let signature = Signature::from_bytes(&sig_array);
        key.verify(self.canonical_payload().as_bytes(), &signature)
            .map_err(|_| CoreError::InvalidUpdate("signature de mise a jour invalide".into()))
    }
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.chars().all(|c| c.is_ascii_hexdigit())
}

/// Compare deux versions `x.y.z` (prefixe `v` tolere) et indique si
/// `candidate` est strictement plus recente que `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    fn parts(v: &str) -> Vec<u64> {
        v.trim()
            .trim_start_matches(['v', 'V'])
            .split('.')
            .map(|p| {
                p.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<u64>()
                    .unwrap_or(0)
            })
            .collect()
    }
    let a = parts(candidate);
    let b = parts(current);
    let len = a.len().max(b.len());
    for i in 0..len {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn manifest(version: &str) -> UpdateManifest {
        UpdateManifest {
            schema: UPDATE_SCHEMA,
            version: version.into(),
            channel: "stable".into(),
            published_at_utc: "2026-12-18T00:00:00Z".into(),
            url: "https://github.com/ArmadaFreeze/winrepair-suite/releases/download/v0.2.0/winclean.msi".into(),
            sha256: "a".repeat(64),
            notes: "correctifs".into(),
            signature: String::new(),
        }
    }

    fn signed(mut m: UpdateManifest, key: &SigningKey) -> (UpdateManifest, String) {
        let sig = key.sign(m.canonical_payload().as_bytes());
        m.signature = base64::engine::general_purpose::STANDARD.encode(sig.to_bytes());
        let pubkey =
            base64::engine::general_purpose::STANDARD.encode(key.verifying_key().to_bytes());
        (m, pubkey)
    }

    #[test]
    fn valid_signed_manifest_is_accepted() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let (m, pubkey) = signed(manifest("0.2.0"), &key);
        assert!(m.verify(&pubkey).is_ok());
    }

    #[test]
    fn tampered_manifest_is_rejected() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let (mut m, pubkey) = signed(manifest("0.2.0"), &key);
        m.version = "9.9.9".into();
        assert!(m.verify(&pubkey).is_err());
    }

    #[test]
    fn wrong_key_and_empty_signature_are_rejected() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let (m, _pubkey) = signed(manifest("0.2.0"), &key);
        let other = SigningKey::from_bytes(&[9u8; 32]);
        let other_pub =
            base64::engine::general_purpose::STANDARD.encode(other.verifying_key().to_bytes());
        assert!(m.verify(&other_pub).is_err());

        let mut unsigned = m.clone();
        unsigned.signature.clear();
        assert!(unsigned.verify(&other_pub).is_err());
    }

    #[test]
    fn non_https_or_bad_hash_is_rejected() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let (mut m, pubkey) = signed(manifest("0.2.0"), &key);
        m.url = "http://example.invalid/a.msi".into();
        assert!(m.verify(&pubkey).is_err());
        let (mut m2, pubkey) = signed(manifest("0.2.0"), &key);
        m2.sha256 = "zz".into();
        assert!(m2.verify(&pubkey).is_err());
    }

    #[test]
    fn version_comparison_works() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("v0.10.0", "0.9.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
        assert!(is_newer("1.0", "0.9.9"));
    }
}
