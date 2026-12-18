//! Journal de transaction durable.
//!
//! Chaque operation possede un identifiant unique, une date UTC, l'utilisateur,
//! la machine, la cible, la source, la commande, le code de resultat, les logs,
//! les checkpoints et le statut du rollback (section 11.2).
//!
//! Le journal est ecrit sur disque a chaque etape pour permettre la reprise
//! apres crash ou redemarrage.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use winrepair_core::models::RollbackCapability;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransactionStatus {
    Planned,
    Running,
    Completed,
    Failed,
    RolledBack,
    Interrupted,
    AwaitingReboot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    pub name: String,
    pub at_utc: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepRecord {
    pub step_index: usize,
    pub action_id: String,
    pub title: String,
    pub target: String,
    pub source: Option<String>,
    pub command: String,
    pub exit_code: Option<i32>,
    pub success: bool,
    pub summary: String,
    pub log_file: Option<String>,
    pub started_at_utc: String,
    pub finished_at_utc: String,
    pub checkpoint: Option<Checkpoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackRecord {
    pub capability: RollbackCapability,
    pub performed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    pub id: String,
    pub title: String,
    pub status: TransactionStatus,
    pub user: String,
    pub machine: String,
    pub created_at_utc: String,
    pub finished_at_utc: Option<String>,
    pub plan_id: Option<String>,
    pub steps: Vec<StepRecord>,
    pub rollback: RollbackRecord,
}

pub struct Journal {
    root: PathBuf,
}

impl Journal {
    /// Ouvre (ou cree) un dossier de journal.
    pub fn open(root: impl AsRef<Path>) -> std::io::Result<Self> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(root.join("transactions"))?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn dir_for(&self, id: &str) -> Result<PathBuf, std::io::Error> {
        if id.is_empty() || id.contains("..") || id.contains(['/', '\\']) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "identifiant de transaction invalide",
            ));
        }
        Ok(self.root.join("transactions").join(id))
    }

    /// Cree une transaction planifiee et l'ecrit sur disque.
    pub fn create(
        &self,
        title: &str,
        plan_id: Option<String>,
        rollback: RollbackCapability,
    ) -> std::io::Result<Transaction> {
        let id = Uuid::new_v4().to_string();
        let tx = Transaction {
            id: id.clone(),
            title: title.to_string(),
            status: TransactionStatus::Planned,
            user: std::env::var("USERNAME").unwrap_or_else(|_| "inconnu".into()),
            machine: std::env::var("COMPUTERNAME").unwrap_or_else(|_| "inconnu".into()),
            created_at_utc: Utc::now().to_rfc3339(),
            finished_at_utc: None,
            plan_id,
            steps: Vec::new(),
            rollback: RollbackRecord {
                capability: rollback,
                performed: false,
                detail: "aucun rollback effectue".into(),
            },
        };
        let dir = self.dir_for(&id)?;
        fs::create_dir_all(dir.join("logs"))?;
        self.save(&tx)?;
        self.append_event(&tx.id, "created", &format!("transaction creee : {title}"))?;
        Ok(tx)
    }

    fn save(&self, tx: &Transaction) -> std::io::Result<()> {
        let dir = self.dir_for(&tx.id)?;
        fs::create_dir_all(&dir)?;
        let tmp = dir.join("transaction.json.tmp");
        let final_path = dir.join("transaction.json");
        fs::write(
            &tmp,
            serde_json::to_vec_pretty(tx).map_err(std::io::Error::other)?,
        )?;
        fs::rename(tmp, final_path)?;
        Ok(())
    }

    /// Ajoute une ligne d'evenement (journal append-only).
    pub fn append_event(&self, id: &str, kind: &str, message: &str) -> std::io::Result<()> {
        let dir = self.dir_for(id)?;
        fs::create_dir_all(&dir)?;
        let line = serde_json::json!({
            "at_utc": Utc::now().to_rfc3339(),
            "kind": kind,
            "message": message,
        });
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("events.jsonl"))?;
        writeln!(file, "{}", line)?;
        file.flush()
    }

    pub fn set_status(
        &self,
        tx: &mut Transaction,
        status: TransactionStatus,
    ) -> std::io::Result<()> {
        tx.status = status;
        if matches!(
            status,
            TransactionStatus::Completed
                | TransactionStatus::Failed
                | TransactionStatus::RolledBack
                | TransactionStatus::Interrupted
        ) {
            tx.finished_at_utc = Some(Utc::now().to_rfc3339());
        }
        self.save(tx)?;
        self.append_event(&tx.id, "status", &format!("{status:?}"))
    }

    pub fn record_step(
        &self,
        tx: &mut Transaction,
        step: StepRecord,
        output: &str,
    ) -> std::io::Result<()> {
        let dir = self.dir_for(&tx.id)?;
        let log_name = format!("logs/step-{:03}.log", step.step_index);
        let log_path = dir.join(&log_name);
        fs::write(&log_path, output)?;
        let mut step = step;
        step.log_file = Some(log_name);
        tx.steps.push(step);
        self.save(tx)?;
        self.append_event(
            &tx.id,
            "step",
            &format!("etape {} enregistree", tx.steps.len()),
        )
    }

    pub fn list(&self) -> std::io::Result<Vec<Transaction>> {
        let mut result = Vec::new();
        let dir = self.root.join("transactions");
        if !dir.exists() {
            return Ok(result);
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let file = entry.path().join("transaction.json");
            if let Ok(data) = fs::read(&file) {
                if let Ok(tx) = serde_json::from_slice::<Transaction>(&data) {
                    result.push(tx);
                }
            }
        }
        result.sort_by(|a, b| b.created_at_utc.cmp(&a.created_at_utc));
        Ok(result)
    }

    pub fn load(&self, id: &str) -> std::io::Result<Transaction> {
        let dir = self.dir_for(id)?;
        let data = fs::read(dir.join("transaction.json"))?;
        serde_json::from_slice(&data).map_err(std::io::Error::other)
    }

    /// Detecte les transactions interrompues (statut Running apres un crash).
    pub fn pending_recovery(&self) -> std::io::Result<Vec<Transaction>> {
        Ok(self
            .list()?
            .into_iter()
            .filter(|t| t.status == TransactionStatus::Running)
            .collect())
    }
}

/// Marque les transactions restees "Running" comme interrompues et l'indique.
pub fn recover_interrupted(journal: &Journal) -> std::io::Result<Vec<Transaction>> {
    let pending = journal.pending_recovery()?;
    let mut interrupted = Vec::new();
    for mut tx in pending {
        tx.rollback.detail =
            "transaction interrompue : verifier les etapes enregistrees avant reprise".into();
        journal.set_status(&mut tx, TransactionStatus::Interrupted)?;
        interrupted.push(tx);
    }
    Ok(interrupted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("winrepair-test-{name}-{}", Uuid::new_v4()))
    }

    #[test]
    fn journal_roundtrip_and_recovery() {
        let root = temp_dir("journal");
        let journal = Journal::open(&root).unwrap();
        let mut tx = journal
            .create("Test", None, RollbackCapability::Available)
            .unwrap();
        journal
            .set_status(&mut tx, TransactionStatus::Running)
            .unwrap();
        let step = StepRecord {
            step_index: 1,
            action_id: "a1".into(),
            title: "Etape".into(),
            target: "C:\\Windows".into(),
            source: None,
            command: "dism /Online".into(),
            exit_code: Some(0),
            success: true,
            summary: "ok".into(),
            log_file: None,
            started_at_utc: Utc::now().to_rfc3339(),
            finished_at_utc: Utc::now().to_rfc3339(),
            checkpoint: None,
        };
        journal
            .record_step(&mut tx, step, "sortie complete")
            .unwrap();
        let loaded = journal.load(&tx.id).unwrap();
        assert_eq!(loaded.steps.len(), 1);
        let recovered = recover_interrupted(&journal).unwrap();
        assert_eq!(recovered.len(), 1);
        assert_eq!(recovered[0].status, TransactionStatus::Interrupted);
        assert!(root
            .join("transactions")
            .join(&tx.id)
            .join("events.jsonl")
            .exists());
        let _ = fs::remove_dir_all(root);
    }
}
