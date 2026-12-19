use serde::{Deserialize, Serialize};

/// Identite du systeme Windows ciblee. Collectee en lecture seule.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemInfo {
    pub product_name: String,
    pub edition: String,
    pub display_version: String,
    pub build: u32,
    pub ubr: u32,
    pub architecture: String,
    pub language: String,
    pub windows_dir: String,
    pub system_drive: String,
    pub free_bytes: u64,
    pub total_bytes: u64,
    pub ram_bytes: u64,
    pub is_admin: bool,
    pub reboot_pending: bool,
    pub bitlocker_status: Option<String>,
    pub captured_at_utc: String,
}

impl SystemInfo {
    pub fn build_full(&self) -> String {
        format!("{}.{}", self.build, self.ubr)
    }

    pub fn free_gb(&self) -> f64 {
        self.free_bytes as f64 / 1024.0 / 1024.0 / 1024.0
    }
}

/// Classe d'objet examinee (section 6.3 du cahier des charges).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectClass {
    ProtectedSystemFile,
    ComponentStore,
    UnprotectedSystemFile,
    ThirdPartyApplication,
    UserData,
    Registry,
    Driver,
    Service,
    Other,
}

/// Etat de resultat d'un controle (section 6.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultState {
    Intact,
    ValidModified,
    Corrupted,
    Missing,
    Unknown,
    NotApplicable,
}

impl ResultState {
    pub fn is_anomaly(self) -> bool {
        matches!(
            self,
            ResultState::Corrupted | ResultState::Missing | ResultState::Unknown
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            ResultState::Intact => "Intact",
            ResultState::ValidModified => "Modifie valide",
            ResultState::Corrupted => "Corrompu",
            ResultState::Missing => "Manquant",
            ResultState::Unknown => "Inconnu",
            ResultState::NotApplicable => "Non applicable",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Low,
    Medium,
    High,
    Critical,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Info => "information",
            Severity::Low => "faible",
            Severity::Medium => "modere",
            Severity::High => "eleve",
            Severity::Critical => "critique",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Issue {
    pub id: String,
    pub category: String,
    pub object_class: ObjectClass,
    pub state: ResultState,
    pub severity: Severity,
    pub confidence: Confidence,
    pub title: String,
    /// Pourquoi l'element est considere comme anormal.
    pub reason: String,
    /// Preuves collectees (sortie d'outil, chemin, valeur).
    pub evidence: Vec<String>,
    pub repairable: bool,
}

impl Issue {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: &str,
        category: &str,
        object_class: ObjectClass,
        state: ResultState,
        severity: Severity,
        confidence: Confidence,
        title: &str,
        reason: &str,
    ) -> Self {
        Self {
            id: id.to_string(),
            category: category.to_string(),
            object_class,
            state,
            severity,
            confidence,
            title: title.to_string(),
            reason: reason.to_string(),
            evidence: Vec::new(),
            repairable: false,
        }
    }

    pub fn with_evidence(mut self, evidence: Vec<String>) -> Self {
        self.evidence = evidence;
        self
    }

    pub fn repairable(mut self, value: bool) -> Self {
        self.repairable = value;
        self
    }
}

/// Niveau de risque affiche en langage clair (section 12.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    Moderate,
    High,
    Critical,
}

impl RiskLevel {
    pub fn label(self) -> &'static str {
        match self {
            RiskLevel::Low => "faible",
            RiskLevel::Moderate => "modere",
            RiskLevel::High => "eleve",
            RiskLevel::Critical => "critique",
        }
    }
}

/// Possibilite reelle de retour arriere (section 11.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RollbackCapability {
    Available,
    ManualRestorePossible,
    NotGuaranteed,
}

impl RollbackCapability {
    pub fn label(self) -> &'static str {
        match self {
            RollbackCapability::Available => "rollback disponible",
            RollbackCapability::ManualRestorePossible => "restauration manuelle possible",
            RollbackCapability::NotGuaranteed => "rollback non garanti",
        }
    }
}

/// Outil ou mecanisme utilise pour une action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionTool {
    DismCheckHealth,
    DismScanHealth,
    DismRestoreHealth { source: Option<String> },
    SfcScannow,
    PnpUtilExport,
    PnpUtilEnum,
    RegistryExport { key: String },
    RegistryFix,
    Informational,
}

impl ActionTool {
    /// Les outils de servicing, de sauvegarde et de pilotes exigent l'elevation,
    /// quel que soit le drapeau declaratif porte par une action.
    pub fn requires_admin(&self) -> bool {
        !matches!(self, ActionTool::Informational)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepairAction {
    pub id: String,
    pub title: String,
    pub description: String,
    pub target: String,
    pub source: Option<String>,
    pub tool: ActionTool,
    pub risk: RiskLevel,
    pub requires_admin: bool,
    pub requires_reboot: bool,
    pub requires_explicit_consent: bool,
    pub requires_backup: bool,
    pub rollback: RollbackCapability,
    pub related_issue_ids: Vec<String>,
}

impl RepairAction {
    pub fn needs_confirmation(&self) -> bool {
        self.requires_explicit_consent || matches!(self.risk, RiskLevel::High | RiskLevel::Critical)
    }

    /// L'elevation est exigee des que l'outil lui-meme en a besoin, meme si un
    /// plan fourni en JSON a mis `requires_admin` a faux.
    pub fn requires_elevation(&self) -> bool {
        self.requires_admin || self.tool.requires_admin()
    }
}
