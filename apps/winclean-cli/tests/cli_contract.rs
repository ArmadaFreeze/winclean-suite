//! Tests d'integration du contrat CLI : scan en lecture seule, plan, refus sans consentement.

use std::path::Path;

use winclean_cli as orch;
use winclean_core::ScanReport;

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("fixtures")
        .join(name)
}

fn load_sample() -> ScanReport {
    let data = std::fs::read_to_string(fixture("sample-scan.json")).expect("fixture lisible");
    serde_json::from_str(&data).expect("fixture valide")
}

#[test]
fn scan_fixture_is_read_only_and_plan_is_minimal() {
    let report = load_sample();
    assert!(report.read_only);
    let plan = orch::make_plan(&report, None).expect("plan");
    // Aucune anomalie de composant : controle non destructif + sauvegarde de la cle de registre.
    assert_eq!(plan.actions.len(), 2);
    assert_eq!(
        plan.actions[0].tool,
        winclean_core::models::ActionTool::DismCheckHealth
    );
    assert!(matches!(
        plan.actions[1].tool,
        winclean_core::models::ActionTool::RegistryExport { .. }
    ));
    assert!(plan.actions.iter().all(|a| !a.needs_confirmation()));
}

#[test]
fn plan_rejects_incompatible_source_manifest() {
    let report = load_sample();
    let dir = std::env::temp_dir().join(format!("winclean-src-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        fixture("source-manifest-incompatible.json"),
        dir.join("winclean-source.json"),
    )
    .unwrap();
    let result = orch::make_plan(&report, Some(&dir));
    assert!(result.is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn repair_without_consent_is_refused() {
    let report = load_sample();
    let plan = orch::make_plan(&report, None).unwrap();
    let dir = std::env::temp_dir().join(format!("winclean-noconsent-{}", std::process::id()));
    let result = orch::execute_plan(&plan, false, &dir.join("backups"), &dir.join("journal"));
    assert!(result.is_err());
    assert!(!dir.join("journal").exists());
}
// Test for CLI Update command

#[test]
fn test_update_command_exists() {
    // Test that the Update command exists and can be parsed
    let cli = winclean_cli::Cli::parse_from(["winclean", "Update", "--manifest", "test.json"]);
    assert!(matches!(cli.command, winclean_cli::Commands::Update { .. }));
}
