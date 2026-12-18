//! Construction d'un plan de reparation minimal a partir des anomalies.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::{
    ActionTool, Issue, ObjectClass, RepairAction, ResultState, RiskLevel, RollbackCapability,
    SystemInfo,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepairPlan {
    pub id: String,
    pub created_at_utc: String,
    pub system: SystemInfo,
    pub issues: Vec<Issue>,
    pub actions: Vec<RepairAction>,
    pub notes: Vec<String>,
}

/// Construit un plan minimal : une action par outil necessaire, dans l'ordre
/// recommande DISM puis SFC (section 7.1).
pub fn build_plan(
    system: &SystemInfo,
    issues: &[Issue],
    repairable_source: Option<String>,
) -> RepairPlan {
    let mut actions: Vec<RepairAction> = Vec::new();
    let mut notes: Vec<String> = Vec::new();

    let component_issues: Vec<&Issue> = issues
        .iter()
        .filter(|i| i.object_class == ObjectClass::ComponentStore && i.state.is_anomaly())
        .collect();
    let file_issues: Vec<&Issue> = issues
        .iter()
        .filter(|i| i.object_class == ObjectClass::ProtectedSystemFile && i.state.is_anomaly())
        .collect();
    let registry_issues: Vec<&Issue> = issues
        .iter()
        .filter(|i| i.object_class == ObjectClass::Registry && i.state.is_anomaly())
        .collect();
    let driver_issues: Vec<&Issue> = issues
        .iter()
        .filter(|i| i.object_class == ObjectClass::Driver && i.state.is_anomaly())
        .collect();

    if !component_issues.is_empty() {
        let needs_restore = component_issues
            .iter()
            .any(|i| i.state == ResultState::Corrupted || i.state == ResultState::Missing);
        let risk = if repairable_source.is_some() {
            RiskLevel::Moderate
        } else {
            RiskLevel::High
        };
        if repairable_source.is_none() {
            notes.push(
                "Aucune source de reparation compatible n'a ete fournie. DISM RestoreHealth "
                    .to_string()
                    + "utilisera Windows Update ou echouera proprement ; aucune source non validee ne sera forcee.",
            );
        }
        let mut action = RepairAction {
            id: Uuid::new_v4().to_string(),
            title: if needs_restore {
                "Reparer le magasin de composants (DISM RestoreHealth)".to_string()
            } else {
                "Verifier le magasin de composants (DISM ScanHealth)".to_string()
            },
            description:
                "Lance DISM avec les arguments officiels. Aucune ecriture directe dans WinSxS."
                    .to_string(),
            target: system.windows_dir.clone(),
            source: repairable_source.clone(),
            tool: if needs_restore {
                ActionTool::DismRestoreHealth {
                    source: repairable_source.clone(),
                }
            } else {
                ActionTool::DismScanHealth
            },
            risk,
            requires_admin: true,
            requires_reboot: needs_restore,
            requires_explicit_consent: risk != RiskLevel::Low,
            requires_backup: false,
            rollback: RollbackCapability::NotGuaranteed,
            related_issue_ids: component_issues.iter().map(|i| i.id.clone()).collect(),
        };
        if !needs_restore {
            action.requires_explicit_consent = false;
        }
        actions.push(action);
    } else {
        // Controle de sante non destructif systematique.
        actions.push(RepairAction {
            id: Uuid::new_v4().to_string(),
            title: "Controle de sante du magasin de composants (DISM CheckHealth)".to_string(),
            description: "Verifie si le magasin de composants est marque corrompu. Lecture seule."
                .to_string(),
            target: system.windows_dir.clone(),
            source: None,
            tool: ActionTool::DismCheckHealth,
            risk: RiskLevel::Low,
            requires_admin: true,
            requires_reboot: false,
            requires_explicit_consent: false,
            requires_backup: false,
            rollback: RollbackCapability::Available,
            related_issue_ids: Vec::new(),
        });
    }

    if !file_issues.is_empty() || !component_issues.is_empty() {
        if actions
            .iter()
            .any(|a| a.tool == ActionTool::DismCheckHealth)
        {
            // CheckHealth seul ne repare pas : on enchaîne SFC uniquement si un probleme est detecte.
        }
        actions.push(RepairAction {
            id: Uuid::new_v4().to_string(),
            title: "Verifier les fichiers systeme proteges (SFC)".to_string(),
            description: "Execute sfc /scannow apres la sante du magasin de composants."
                .to_string(),
            target: system.windows_dir.clone(),
            source: None,
            tool: ActionTool::SfcScannow,
            risk: RiskLevel::Moderate,
            requires_admin: true,
            requires_reboot: false,
            requires_explicit_consent: false,
            requires_backup: false,
            rollback: RollbackCapability::ManualRestorePossible,
            related_issue_ids: file_issues.iter().map(|i| i.id.clone()).collect(),
        });
    }

    if !registry_issues.is_empty() {
        let keys: Vec<String> = registry_issues
            .iter()
            .filter_map(|i| i.evidence.first().cloned())
            .filter(|k| k.starts_with("HK"))
            .collect();
        for key in keys {
            actions.push(RepairAction {
                id: Uuid::new_v4().to_string(),
                title: format!("Sauvegarder la cle de registre {key}"),
                description: "Export de la cle avant toute modification ulterieure. Aucune correction automatique sans regle testee."

                    .to_string(),
                target: key.clone(),
                source: None,
                tool: ActionTool::RegistryExport { key: key.clone() },
                risk: RiskLevel::Low,
                requires_admin: true,
                requires_reboot: false,
                requires_explicit_consent: false,
                requires_backup: false,
                rollback: RollbackCapability::Available,
                related_issue_ids: registry_issues.iter().map(|i| i.id.clone()).collect(),
            });
        }
        notes.push(
            "Les corrections de registre restent manuelles tant qu'une regle testee n'est pas disponible ; seule la sauvegarde est planifiee."
                .to_string(),
        );
    }

    if !driver_issues.is_empty() {
        actions.push(RepairAction {
            id: Uuid::new_v4().to_string(),
            title: "Exporter les packages de pilotes avant toute action".to_string(),
            description: "Utilise PnPUtil /export-driver vers un dossier de sauvegarde verifie."
                .to_string(),
            target: "Driver Store".to_string(),
            source: None,
            tool: ActionTool::PnpUtilExport,
            risk: RiskLevel::Low,
            requires_admin: true,
            requires_reboot: false,
            requires_explicit_consent: false,
            requires_backup: true,
            rollback: RollbackCapability::Available,
            related_issue_ids: driver_issues.iter().map(|i| i.id.clone()).collect(),
        });
        notes.push(
            "Aucune suppression automatique de pilote n'est effectuee, en particulier pour le stockage, le boot ou le chiffrement."
                .to_string(),
        );
    }

    RepairPlan {
        id: Uuid::new_v4().to_string(),
        created_at_utc: Utc::now().to_rfc3339(),
        system: system.clone(),
        issues: issues.to_vec(),
        actions,
        notes,
    }
}

/// Une action non critique de lecture seule peut s'executer sans confirmation.
pub fn action_is_read_only(risk: RiskLevel) -> bool {
    risk == RiskLevel::Low
}

/// Resume lisible du plan.
pub fn summarize(plan: &RepairPlan) -> String {
    let mut out = String::new();
    out.push_str(&format!("Plan {}\n", plan.id));
    for a in &plan.actions {
        out.push_str(&format!(
            "- [{}] {} (rollback: {})\n",
            a.risk.label(),
            a.title,
            a.rollback.label()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Confidence, ObjectClass, Severity};

    fn fake_system() -> SystemInfo {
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
            free_bytes: 50 * 1024 * 1024 * 1024,
            total_bytes: 200 * 1024 * 1024 * 1024,
            ram_bytes: 16 * 1024 * 1024 * 1024,
            is_admin: true,
            reboot_pending: false,
            bitlocker_status: None,
            captured_at_utc: "2026-12-18T00:00:00Z".into(),
        }
    }

    #[test]
    fn healthy_system_gets_only_checkhealth() {
        let plan = build_plan(&fake_system(), &[], None);
        assert_eq!(plan.actions.len(), 1);
        assert_eq!(plan.actions[0].tool, ActionTool::DismCheckHealth);
        assert!(!plan.actions[0].needs_confirmation());
    }

    #[test]
    fn corrupted_store_gets_dism_then_sfc() {
        let issue = Issue::new(
            "ISS-1",
            "servicing",
            ObjectClass::ComponentStore,
            ResultState::Corrupted,
            Severity::High,
            Confidence::High,
            "Magasin de composants corrompu",
            "DISM CheckHealth signale une corruption",
        )
        .repairable(true);
        let plan = build_plan(&fake_system(), &[issue], None);
        assert_eq!(plan.actions.len(), 2);
        assert!(matches!(
            plan.actions[0].tool,
            ActionTool::DismRestoreHealth { .. }
        ));
        assert_eq!(plan.actions[0].risk, RiskLevel::High);
        assert_eq!(plan.actions[1].tool, ActionTool::SfcScannow);
    }
}
