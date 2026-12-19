//! Report Engine : rapport structure avant/apres (JSON et HTML).
//!
//! Le rapport separe les elements repares, non repares, inconnus, non applicables
//! et ceux necessitant une intervention humaine (section 17.2).

use chrono::Utc;
use serde::{Deserialize, Serialize};
use winclean_core::error::CoreError;
use winclean_core::models::{Issue, ResultState};
use winclean_core::{RepairPlan, ScanReport};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionOutcome {
    pub action_id: String,
    pub title: String,
    pub success: bool,
    pub exit_code: Option<i32>,
    pub summary: String,
    pub log_lines: Vec<String>,
    pub started_at_utc: String,
    pub finished_at_utc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportBundle {
    pub schema_version: u32,
    pub generated_at_utc: String,
    pub before: ScanReport,
    pub plan: Option<RepairPlan>,
    pub outcomes: Vec<ActionOutcome>,
    pub after: Option<ScanReport>,
}

impl ReportBundle {
    pub fn new(before: ScanReport) -> Self {
        Self {
            schema_version: 1,
            generated_at_utc: Utc::now().to_rfc3339(),
            before,
            plan: None,
            outcomes: Vec::new(),
            after: None,
        }
    }

    /// Bilan des anomalies : corrigees, restantes, inconnues, a traiter manuellement.
    pub fn summarize(&self) -> ReportSummary {
        let before_anomalies = self.before.anomalies().len();
        let after_issues: Vec<&Issue> = self
            .after
            .as_ref()
            .map(|a| a.anomalies())
            .unwrap_or_else(|| self.before.anomalies());
        let after_anomalies = after_issues.len();
        let repaired = before_anomalies.saturating_sub(after_anomalies);
        let remaining = after_anomalies;
        let unknown = after_issues
            .iter()
            .filter(|i| i.state == ResultState::Unknown)
            .count();
        let manual = after_issues.iter().filter(|i| !i.repairable).count();
        // Taux fonde uniquement sur les anomalies reellement levees, jamais marketing.
        let rate = if before_anomalies == 0 {
            0.0
        } else {
            (repaired as f64 / before_anomalies as f64) * 100.0
        };
        ReportSummary {
            before_anomalies,
            after_anomalies,
            repaired,
            remaining,
            unknown,
            manual_needed: manual,
            repair_rate_percent: rate,
            actions_succeeded: self.outcomes.iter().filter(|o| o.success).count(),
            actions_failed: self.outcomes.iter().filter(|o| !o.success).count(),
        }
    }

    pub fn to_json(&self) -> Result<String, CoreError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn write_json(&self, path: &std::path::Path) -> Result<(), CoreError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, self.to_json()?)?;
        Ok(())
    }

    pub fn write_html(&self, path: &std::path::Path) -> Result<(), CoreError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, self.to_html())?;
        Ok(())
    }

    pub fn to_html(&self) -> String {
        let s = &self.before.system;
        let summary = self.summarize();
        let after_anomalies = summary.after_anomalies.to_string();
        let repaired = summary.repaired.to_string();
        let repair_rate = format!("{:.1} %", summary.repair_rate_percent);
        let mut html = String::new();
        html.push_str("<!doctype html><html lang=\"fr\"><head><meta charset=\"utf-8\">");
        html.push_str("<title>winclean Suite - Rapport</title><style>");
        html.push_str(
            "body{font-family:Segoe UI,Arial,sans-serif;margin:2rem;color:#1b1f24;background:#f6f8fa}\
             h1,h2,h3{color:#0b3d91}.card{background:#fff;border:1px solid #d0d7de;border-radius:8px;padding:1rem;margin:1rem 0}\
             table{border-collapse:collapse;width:100%}th,td{border:1px solid #d0d7de;padding:.45rem;text-align:left;vertical-align:top}\
             th{background:#eef2f7}.bad{color:#b42318;font-weight:600}.ok{color:#067647;font-weight:600}\
             .muted{color:#57606a}details{margin:.4rem 0}code{background:#eef2f7;padding:.1rem .3rem;border-radius:4px}",
        );
        html.push_str("</style></head><body>");
        html.push_str("<h1>winclean Suite - Rapport de diagnostic et de reparation</h1>");
        html.push_str(&format!(
            "<p class=\"muted\">Genere le {} (UTC) - schema v{} - scan en lecture seule</p>",
            esc(&self.generated_at_utc),
            self.schema_version
        ));

        html.push_str("<div class=\"card\"><h2>Systeme</h2><table>");
        row(&mut html, "Produit", &s.product_name);
        row(&mut html, "Edition", &s.edition);
        row(
            &mut html,
            "Version",
            &format!("{} (build {})", s.display_version, s.build_full()),
        );
        row(&mut html, "Architecture", &s.architecture);
        row(&mut html, "Langue", &s.language);
        row(&mut html, "Dossier Windows", &s.windows_dir);
        row(
            &mut html,
            "Espace libre",
            &format!(
                "{:.2} Gio libres sur {:.2} Gio",
                s.free_bytes as f64 / 1e9,
                s.total_bytes as f64 / 1e9
            ),
        );
        row(
            &mut html,
            "Redemarrage en attente",
            if s.reboot_pending { "oui" } else { "non" },
        );
        row(
            &mut html,
            "Administrateur",
            if s.is_admin { "oui" } else { "non" },
        );
        html.push_str("</table></div>");

        html.push_str("<div class=\"card\"><h2>Resume avant / apres</h2><table>");
        row(
            &mut html,
            "Anomalies avant",
            &summary.before_anomalies.to_string(),
        );
        row(
            &mut html,
            "Anomalies apres",
            if self.after.is_some() {
                &after_anomalies
            } else {
                "indisponible"
            },
        );
        row(
            &mut html,
            "Anomalies levees",
            if self.after.is_some() {
                &repaired
            } else {
                "indisponible"
            },
        );
        row(
            &mut html,
            "Taux de reparation constate",
            if self.after.is_some() {
                &repair_rate
            } else {
                "indisponible"
            },
        );
        row(
            &mut html,
            "Non corrigees / restantes",
            &summary.remaining.to_string(),
        );
        row(&mut html, "Inconnues", &summary.unknown.to_string());
        row(
            &mut html,
            "Intervention humaine requise",
            &summary.manual_needed.to_string(),
        );
        row(
            &mut html,
            "Actions reussies",
            &summary.actions_succeeded.to_string(),
        );
        row(
            &mut html,
            "Actions echouees",
            &summary.actions_failed.to_string(),
        );
        html.push_str("</table><p class=\"muted\">Un taux de 100 % n'est jamais affiche s'il reste des elements inconnus ou non pris en charge. ");
        if self.after.is_none() {
            html.push_str(
                "Controle apres reparation indisponible : aucune correction n'est extrapolee.",
            );
        }

        html.push_str("</div>");

        html.push_str(&format!(
            "<div class=\"card\"><h2>Anomalies detectees ({})</h2>",
            self.before.anomalies().len()
        ));
        if self.before.issues.is_empty() {
            html.push_str("<p class=\"ok\">Aucun element controle n'a ete classe en anomalie.</p>");
        }
        for issue in &self.before.issues {
            let cls = if issue.state.is_anomaly() {
                "bad"
            } else {
                "ok"
            };
            html.push_str(&format!(
                "<details><summary><span class=\"{}\">[{}]</span> {} <span class=\"muted\">({})</span></summary>",
                cls,
                esc(issue.state.label()),
                esc(&issue.title),
                esc(&issue.category)
            ));
            html.push_str(&format!("<p>{}</p>", esc(&issue.reason)));
            html.push_str(&format!(
                "<p class=\"muted\">Classe: {:?} - gravite: {} - confiance: {:?} - reparable: {}</p>",
                issue.object_class,
                issue.severity.label(),
                issue.confidence,
                if issue.repairable { "oui" } else { "non / manuel" }
            ));
            if !issue.evidence.is_empty() {
                html.push_str("<ul>");
                for ev in &issue.evidence {
                    html.push_str(&format!("<li><code>{}</code></li>", esc(ev)));
                }
                html.push_str("</ul>");
            }
            html.push_str("</details>");
        }
        html.push_str("</div>");

        if let Some(plan) = &self.plan {
            html.push_str("<div class=\"card\"><h2>Plan de reparation</h2><table><tr><th>Risque</th><th>Action</th><th>Cible</th><th>Rollback</th></tr>");
            for action in &plan.actions {
                html.push_str(&format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    esc(action.risk.label()),
                    esc(&action.title),
                    esc(&action.target),
                    esc(action.rollback.label())
                ));
            }
            html.push_str("</table>");
            for note in &plan.notes {
                html.push_str(&format!("<p class=\"muted\">{}</p>", esc(note)));
            }
            html.push_str("</div>");
        }

        if !self.outcomes.is_empty() {
            html.push_str("<div class=\"card\"><h2>Actions executees</h2><table><tr><th>Statut</th><th>Action</th><th>Code</th><th>Duree / resume</th></tr>");
            for o in &self.outcomes {
                html.push_str(&format!(
                    "<tr><td class=\"{}\">{}</td><td>{}</td><td>{:?}</td><td>{}</td></tr>",
                    if o.success { "ok" } else { "bad" },
                    if o.success { "OK" } else { "ECHEC" },
                    esc(&o.title),
                    o.exit_code,
                    esc(&o.summary)
                ));
            }
            html.push_str("</table></div>");
        }

        if let Some(after) = &self.after {
            html.push_str(&format!(
                "<div class=\"card\"><h2>Controle apres reparation</h2><p>{}</p></div>",
                esc(&after.summary_text())
            ));
        }

        html.push_str("<p class=\"muted\">winclean Suite ne remplace pas une sauvegarde de donnees personnelles. Les operations DISM/CBS ne disposent pas d'un rollback generique.</p>");
        html.push_str("</body></html>");
        html
    }
}

fn row(html: &mut String, key: &str, value: &str) {
    html.push_str(&format!(
        "<tr><th>{}</th><td>{}</td></tr>",
        esc(key),
        esc(value)
    ));
}

fn esc(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportSummary {
    pub before_anomalies: usize,
    pub after_anomalies: usize,
    pub repaired: usize,
    pub remaining: usize,
    pub unknown: usize,
    pub manual_needed: usize,
    pub repair_rate_percent: f64,
    pub actions_succeeded: usize,
    pub actions_failed: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use winclean_core::models::{Confidence, ObjectClass, Severity, SystemInfo};

    fn system() -> SystemInfo {
        SystemInfo {
            product_name: "Windows 11 <script>".into(),
            edition: "Pro".into(),
            display_version: "23H2".into(),
            build: 22631,
            ubr: 1,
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

    #[test]
    fn html_escapes_content_and_no_marketing_rate() {
        let issue = Issue::new(
            "ISS-1",
            "servicing",
            ObjectClass::ComponentStore,
            ResultState::Corrupted,
            Severity::High,
            Confidence::High,
            "Test",
            "raison",
        );
        let report = ScanReport::new(system(), vec![issue], vec!["servicing".into()]);
        let bundle = ReportBundle::new(report);
        let html = bundle.to_html();
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("Resume avant / apres"));
    }

    #[test]
    fn missing_after_scan_is_not_extrapolated() {
        let issue = Issue::new(
            "ISS-1",
            "c",
            ObjectClass::ComponentStore,
            ResultState::Corrupted,
            Severity::High,
            Confidence::High,
            "T",
            "r",
        );
        let bundle = ReportBundle::new(ScanReport::new(system(), vec![issue], vec![]));
        let html = bundle.to_html();
        assert!(html.contains("indisponible"));
        assert!(html.contains("aucune correction n'est extrapolee"));
    }

    #[test]
    fn summary_counts_repaired() {
        let issue = Issue::new(
            "ISS-1",
            "c",
            ObjectClass::ComponentStore,
            ResultState::Corrupted,
            Severity::High,
            Confidence::High,
            "T",
            "r",
        );
        let before = ScanReport::new(system(), vec![issue], vec![]);
        let after = ScanReport::new(system(), vec![], vec![]);
        let mut bundle = ReportBundle::new(before);
        bundle.after = Some(after);
        let s = bundle.summarize();
        assert_eq!(s.repaired, 1);
        assert_eq!(s.remaining, 0);
    }
}
