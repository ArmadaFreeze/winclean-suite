//! winclean Core: modeles systeme, politique de risques, moteur de planification.
//!
//! Regle fondamentale : un scan est en lecture seule. Toute action de reparation
//! est decrite dans un plan explicite, avec risque, source et possibilite de rollback.

pub mod error;
pub mod exec;
pub mod models;
pub mod plan;
pub mod policy;
pub mod scan;
pub mod update;

pub use error::CoreError;
pub use models::*;
pub use plan::{build_plan, RepairPlan};
pub use scan::ScanReport;
pub use update::{is_newer as update_is_newer, UpdateManifest};
