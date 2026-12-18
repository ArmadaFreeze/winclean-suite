use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::models::{Issue, ResultState, SystemInfo};

/// Rapport de scan. `read_only` est toujours vrai pour un scan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanReport {
    pub schema_version: u32,
    pub read_only: bool,
    pub generated_at_utc: String,
    pub system: SystemInfo,
    pub issues: Vec<Issue>,
    pub checked_categories: Vec<String>,
}

impl ScanReport {
    pub fn new(system: SystemInfo, issues: Vec<Issue>, checked_categories: Vec<String>) -> Self {
        Self {
            schema_version: 1,
            read_only: true,
            generated_at_utc: Utc::now().to_rfc3339(),
            system,
            issues,
            checked_categories,
        }
    }

    pub fn anomalies(&self) -> Vec<&Issue> {
        self.issues
            .iter()
            .filter(|i| i.state.is_anomaly())
            .collect()
    }

    pub fn count_by_state(&self, state: ResultState) -> usize {
        self.issues.iter().filter(|i| i.state == state).count()
    }

    pub fn summary_text(&self) -> String {
        format!(
            "{} elements controles, {} anomalies, {} inconnus",
            self.issues.len(),
            self.anomalies().len(),
            self.count_by_state(ResultState::Unknown)
        )
    }
}
