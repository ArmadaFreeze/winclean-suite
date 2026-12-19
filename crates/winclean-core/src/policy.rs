//! Politique de securite non negociable (section 3 du cahier des charges).

use crate::error::CoreError;
use crate::models::{ObjectClass, RepairAction, RiskLevel, SystemInfo};

/// Espace libre minimal recommande avant toute reparation (2 Gio).
pub const MIN_FREE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Taille maximale d'un chemin de cle de registre exporte.
const MAX_KEY_LEN: usize = 512;

pub fn check_reboot_pending(system: &SystemInfo) -> Result<(), CoreError> {
    if system.reboot_pending {
        return Err(CoreError::PolicyViolation(
            "un redemarrage est en attente : terminer les operations de servicing avant de reparer"
                .to_string(),
        ));
    }
    Ok(())
}

pub fn check_free_space(system: &SystemInfo) -> Result<(), CoreError> {
    if system.free_bytes < MIN_FREE_BYTES {
        return Err(CoreError::PolicyViolation(format!(
            "espace libre insuffisant sur {} : {:.2} Gio libres, 2 Gio requis",
            system.system_drive,
            system.free_gb()
        )));
    }
    Ok(())
}

pub fn check_admin(action: &RepairAction, is_admin: bool) -> Result<(), CoreError> {
    if action.requires_elevation() && !is_admin {
        return Err(CoreError::PolicyViolation(format!(
            "l'action '{}' exige des privileges administrateur",
            action.title
        )));
    }
    Ok(())
}

/// Aucune suppression automatique de pilote ou de cle de registre n'est permise.
pub fn ensure_no_automatic_deletion(action: &RepairAction) -> Result<(), CoreError> {
    let title = action.title.to_lowercase();
    if title.contains("suppression") || title.contains("delete") {
        return Err(CoreError::PolicyViolation(format!(
            "suppression automatique interdite : {}",
            action.title
        )));
    }
    Ok(())
}

/// Valide une cle de registre avant export : ruche connue, pas d'UNC, longueur limitee.
pub fn validate_hive_key(key: &str) -> Result<(), CoreError> {
    let upper = key.to_uppercase();
    let allowed_roots = [
        "HKLM\\",
        "HKEY_LOCAL_MACHINE\\",
        "HKCU\\",
        "HKEY_CURRENT_USER\\",
        "HKU\\",
        "HKEY_USERS\\",
        "HKCR\\",
        "HKEY_CLASSES_ROOT\\",
    ];
    if !allowed_roots.iter().any(|r| upper.starts_with(r)) {
        return Err(CoreError::PolicyViolation(format!(
            "racine de registre non reconnue : {key}"
        )));
    }
    if key.contains("\\\\") || key.contains("..") || key.len() > MAX_KEY_LEN {
        return Err(CoreError::PolicyViolation(format!(
            "cle de registre refusee : {key}"
        )));
    }
    Ok(())
}

/// Les objets utilisateur et tiers ne sont jamais remplaces par defaut.
pub fn may_modify_class(class: ObjectClass) -> bool {
    matches!(
        class,
        ObjectClass::ProtectedSystemFile
            | ObjectClass::ComponentStore
            | ObjectClass::Registry
            | ObjectClass::Driver
            | ObjectClass::Service
    )
}

/// Toute source de remplacement doit etre explicitement fournie et non vide.
pub fn validate_source_argument(source: &str) -> Result<(), CoreError> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Err(CoreError::InvalidSource("source vide".to_string()));
    }
    if trimmed.starts_with("\\\\") {
        return Err(CoreError::InvalidSource(
            "source UNC non approuvee".to_string(),
        ));
    }
    Ok(())
}

/// Verifie qu'un plan ne contient aucune action critique sans confirmation.
pub fn actions_requiring_confirmation(actions: &[RepairAction]) -> Vec<&RepairAction> {
    actions.iter().filter(|a| a.needs_confirmation()).collect()
}

pub fn risk_allows_automatic(risk: RiskLevel) -> bool {
    matches!(risk, RiskLevel::Low)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unc_and_unknown_hive() {
        assert!(validate_hive_key("HKLM\\SOFTWARE\\Microsoft").is_ok());
        assert!(validate_hive_key("HKLM\\\\SOFTWARE").is_err());
        assert!(validate_hive_key("UNKNOWN\\ROOT").is_err());
        assert!(validate_hive_key("HKLM\\SOFTWARE\\..\\System").is_err());
    }

    #[test]
    fn user_data_is_never_modified() {
        assert!(!may_modify_class(ObjectClass::UserData));
        assert!(!may_modify_class(ObjectClass::ThirdPartyApplication));
        assert!(may_modify_class(ObjectClass::ComponentStore));
    }

    #[test]
    fn deletion_actions_are_refused() {
        let action: RepairAction = serde_json::from_str(
            r#"{
                "id":"a1","title":"Suppression du pilote","description":"x",
                "target":"oem1.inf","source":null,"tool":"informational",
                "risk":"high","requires_admin":true,"requires_reboot":true,
                "requires_explicit_consent":true,"requires_backup":true,
                "rollback":"not_guaranteed","related_issue_ids":[]
            }"#,
        )
        .unwrap();
        assert!(ensure_no_automatic_deletion(&action).is_err());
    }

    #[test]
    fn elevation_cannot_be_disabled_by_plan_metadata() {
        let dism: RepairAction = serde_json::from_str(
            r#"{
                "id":"a1","title":"Controle DISM","description":"x",
                "target":"C:\\Windows","source":null,"tool":"dism_check_health",
                "risk":"low","requires_admin":false,"requires_reboot":false,
                "requires_explicit_consent":false,"requires_backup":false,
                "rollback":"available","related_issue_ids":[]
            }"#,
        )
        .unwrap();
        assert!(!dism.requires_admin);
        assert!(dism.requires_elevation());
        assert!(check_admin(&dism, false).is_err());

        let info: RepairAction = serde_json::from_str(
            r#"{
                "id":"a2","title":"Information","description":"x",
                "target":"","source":null,"tool":"informational",
                "risk":"low","requires_admin":false,"requires_reboot":false,
                "requires_explicit_consent":false,"requires_backup":false,
                "rollback":"available","related_issue_ids":[]
            }"#,
        )
        .unwrap();
        assert!(!info.requires_elevation());
        assert!(check_admin(&info, false).is_ok());
    }
}
