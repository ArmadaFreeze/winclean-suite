//! Interface graphique native winclean Suite (egui/eframe, sans WebView2).
//!
//! Parcours : Accueil -> Analyse (lecture seule) -> Resultats -> Plan -> Execution -> Rapport.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use eframe::egui;
use winclean_cli as orch;
use winclean_core::models::{Severity, SystemInfo};
use winclean_core::{RepairPlan, ScanReport};
use winclean_report::ReportBundle;
use winclean_windows::collect_system_info;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Accueil,
    Analyse,
    Resultats,
    Plan,
    Rapport,
}

struct ExecutionOutcome {
    bundle: ReportBundle,
    log: Vec<String>,
}

#[allow(non_camel_case_types)]
struct wincleanApp {
    screen: Screen,
    system: SystemInfo,
    report: Option<ScanReport>,
    plan: Option<RepairPlan>,
    bundle: Option<ReportBundle>,
    consent: bool,
    deep_scan: bool,
    include_drivers: bool,
    busy: bool,
    status: String,
    log: Vec<String>,
    scan_rx: Option<std::sync::mpsc::Receiver<Result<ScanReport, winclean_core::CoreError>>>,
    exec_rx: Option<std::sync::mpsc::Receiver<Result<ExecutionOutcome, winclean_core::CoreError>>>,
}

impl wincleanApp {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        Self {
            screen: Screen::Accueil,
            system: collect_system_info(),
            report: None,
            plan: None,
            bundle: None,
            consent: false,
            deep_scan: false,
            include_drivers: true,
            busy: false,
            status: "Pret. Le scan est en lecture seule et ne modifie rien.".into(),
            log: Vec::new(),
            scan_rx: None,
            exec_rx: None,
        }
    }

    fn run_scan(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status = "Analyse en lecture seule en cours...".into();
        self.log.clear();
        let deep = self.deep_scan;
        let include_drivers = self.include_drivers;
        let (sender, receiver) = std::sync::mpsc::channel();
        self.scan_rx = Some(receiver);
        std::thread::spawn(move || {
            let _ = sender.send(orch::scan_system(deep, include_drivers));
        });
    }

    fn poll_scan(&mut self, ctx: &egui::Context) {
        let Some(receiver) = self.scan_rx.as_ref() else {
            return;
        };
        match receiver.try_recv() {
            Ok(Ok(report)) => {
                self.scan_rx = None;
                self.busy = false;
                self.system = report.system.clone();
                self.status = format!("Scan termine : {}", report.summary_text());
                self.plan = orch::make_plan(&report, None).ok();
                self.report = Some(report);
                self.bundle = None;
                self.consent = false;
                self.screen = Screen::Resultats;
            }
            Ok(Err(error)) => {
                self.scan_rx = None;
                self.busy = false;
                self.status = format!("Echec du scan : {error}");
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.scan_rx = None;
                self.busy = false;
                self.status = "Le scan en arriere-plan s'est arrete sans resultat.".into();
            }
        }
    }

    fn start_execution(&mut self) {
        if self.busy {
            return;
        }
        let Some(plan) = self.plan.clone() else {
            return;
        };
        if !self.consent {
            self.status = "Consentement explicite requis avant execution.".into();
            return;
        }
        self.busy = true;
        self.status = "Execution du plan approuve en arriere-plan...".into();
        self.log.clear();
        let (sender, receiver) = std::sync::mpsc::channel();
        self.exec_rx = Some(receiver);
        std::thread::spawn(move || {
            let result = (|| -> Result<ExecutionOutcome, winclean_core::CoreError> {
                let backup = PathBuf::from("backups");
                let journal = PathBuf::from("journal");
                let bundle = orch::execute_plan(&plan, true, &backup, &journal)?;
                let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
                let json = PathBuf::from(format!("reports/winclean-rapport-{stamp}.json"));
                let html = PathBuf::from(format!("reports/winclean-rapport-{stamp}.html"));
                let mut log = vec![
                    format!("Rapport JSON : {}", json.display()),
                    format!("Rapport HTML : {}", html.display()),
                ];
                if bundle.after.is_none() {
                    log.push(
                        "Avertissement : controle apres reparation indisponible ; aucun taux de correction n'est extrapole."
                            .into(),
                    );
                }
                if let Err(error) = bundle.write_json(&json) {
                    log.push(format!("Avertissement : rapport JSON non ecrit : {error}"));
                }
                if let Err(error) = bundle.write_html(&html) {
                    log.push(format!("Avertissement : rapport HTML non ecrit : {error}"));
                }
                Ok(ExecutionOutcome { bundle, log })
            })();
            let _ = sender.send(result);
        });
    }

    fn poll_execution(&mut self, ctx: &egui::Context) {
        let Some(receiver) = self.exec_rx.as_ref() else {
            return;
        };
        match receiver.try_recv() {
            Ok(Ok(outcome)) => {
                self.exec_rx = None;
                self.busy = false;
                let s = outcome.bundle.summarize();
                self.status = format!(
                    "Execution terminee : {} reussie(s), {} echec(s). Taux constate : {:.1} %.",
                    s.actions_succeeded, s.actions_failed, s.repair_rate_percent
                );
                self.log = outcome.log;
                self.bundle = Some(outcome.bundle);
                self.screen = Screen::Rapport;
            }
            Ok(Err(error)) => {
                self.exec_rx = None;
                self.busy = false;
                self.status = format!("Execution refusee ou echouee : {error}");
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.exec_rx = None;
                self.busy = false;
                self.status = "L'execution en arriere-plan s'est arretee sans resultat.".into();
            }
        }
    }

    fn nav(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.screen, Screen::Accueil, "Accueil");
            ui.selectable_value(&mut self.screen, Screen::Analyse, "Analyse");
            ui.selectable_value(&mut self.screen, Screen::Resultats, "Resultats");
            ui.selectable_value(&mut self.screen, Screen::Plan, "Plan de reparation");
            ui.selectable_value(&mut self.screen, Screen::Rapport, "Rapport");
        });
    }

    fn home(&mut self, ui: &mut egui::Ui) {
        ui.heading("winclean Suite");
        ui.label("Diagnostic et reparation prudente de Windows. Les donnees personnelles sont preservees.");
        ui.add_space(8.0);
        egui::Grid::new("system-grid")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                ui.label("Produit");
                ui.label(&self.system.product_name);
                ui.end_row();
                ui.label("Edition");
                ui.label(&self.system.edition);
                ui.end_row();
                ui.label("Version");
                ui.label(format!(
                    "{} (build {})",
                    self.system.display_version,
                    self.system.build_full()
                ));
                ui.end_row();
                ui.label("Architecture / langue");
                ui.label(format!(
                    "{} / {}",
                    self.system.architecture, self.system.language
                ));
                ui.end_row();
                ui.label("Espace libre");
                ui.label(format!("{:.2} Gio", self.system.free_gb()));
                ui.end_row();
                ui.label("Administrateur");
                ui.label(if self.system.is_admin {
                    "oui"
                } else {
                    "non - relancer en administrateur pour reparer"
                });
                ui.end_row();
                ui.label("Redemarrage en attente");
                ui.label(if self.system.reboot_pending {
                    "oui - terminer avant reparation"
                } else {
                    "non"
                });
                ui.end_row();
            });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(!self.busy, egui::Button::new("Analyser (lecture seule)")).clicked() {
                self.screen = Screen::Analyse;
            }
            if ui.button("Mode recuperation (WinPE)").clicked() {
                self.status = "Le mode hors ligne est fourni par le binaire winclean-recovery dans WinPE. Voir docs/WINPE.md.".into();
            }
            if ui.button("Rafraichir le systeme").clicked() {
                self.system = collect_system_info();
            }
        });
        ui.add_space(8.0);
        ui.label(format!("Etat : {}", self.status));
    }

    fn analyse(&mut self, ui: &mut egui::Ui) {
        ui.heading("Analyse en lecture seule");
        ui.label("Le scan ne modifie aucun fichier, pilote, service ni parametre. Les actions viennent toujours d'un plan approuve.");
        ui.add_space(8.0);
        ui.checkbox(
            &mut self.deep_scan,
            "Analyse approfondie du magasin de composants (DISM ScanHealth, plus long)",
        );
        ui.checkbox(
            &mut self.include_drivers,
            "Inclure l'inventaire des pilotes (PnPUtil, lecture seule)",
        );
        ui.add_space(8.0);
        if ui
            .add_enabled(!self.busy, egui::Button::new("Lancer le scan"))
            .clicked()
        {
            self.run_scan();
        }
        if self.busy {
            ui.label("Analyse en cours...");
        }
        ui.add_space(8.0);
        ui.label(format!("Etat : {}", self.status));
    }

    fn results(&mut self, ui: &mut egui::Ui) {
        ui.heading("Resultats");
        let Some(report) = &self.report else {
            ui.label("Aucun scan effectue. Lancer une analyse en lecture seule.");
            return;
        };
        ui.label(format!(
            "Scan du {} - {}",
            report.generated_at_utc,
            report.summary_text()
        ));
        ui.add_space(6.0);
        egui::ScrollArea::vertical().show(ui, |ui| {
            for issue in &report.issues {
                let color = match issue.severity {
                    Severity::Critical | Severity::High => egui::Color32::from_rgb(180, 35, 24),
                    Severity::Medium => egui::Color32::from_rgb(181, 71, 8),
                    Severity::Low => egui::Color32::from_rgb(87, 96, 106),
                    Severity::Info => egui::Color32::from_rgb(6, 118, 71),
                };
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(color, format!("[{}]", issue.state.label()));
                    ui.strong(&issue.title);
                    ui.label(format!("({})", issue.category));
                });
                ui.label(&issue.reason);
                ui.label(format!(
                    "Gravite : {} | Confiance : {:?} | Action : {}",
                    issue.severity.label(),
                    issue.confidence,
                    if issue.repairable {
                        "reparation possible"
                    } else {
                        "information / manuel"
                    }
                ));
                for ev in &issue.evidence {
                    ui.monospace(ev);
                }
                ui.separator();
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Voir le plan de reparation").clicked() {
                if self.plan.is_none() {
                    if let Some(report) = &self.report {
                        self.plan = orch::make_plan(report, None).ok();
                    }
                }
                self.screen = Screen::Plan;
            }
            if ui.button("Exporter le rapport HTML").clicked() {
                let _ = std::fs::create_dir_all("reports");
                let path = PathBuf::from("reports/winclean-scan.html");
                match orch::export_scan_html(report, &path) {
                    Ok(()) => self.status = format!("Rapport ecrit : {}", path.display()),
                    Err(e) => self.status = format!("Export impossible : {e}"),
                }
            }
        });
        ui.label(format!("Etat : {}", self.status));
    }

    fn plan_screen(&mut self, ui: &mut egui::Ui) {
        ui.heading("Plan de reparation");
        let Some(plan) = self.plan.clone() else {
            ui.label("Aucun plan disponible. Lancer d'abord une analyse.");
            return;
        };
        ui.label("Chaque action indique son risque, sa cible et la possibilite de rollback. Aucune suppression automatique.");
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .max_height(360.0)
            .show(ui, |ui| {
                for action in &plan.actions {
                    ui.strong(&action.title);
                    ui.label(&action.description);
                    ui.label(format!(
                        "Cible : {} | Risque : {} | Redemarrage : {} | Rollback : {}",
                        action.target,
                        action.risk.label(),
                        if action.requires_reboot { "oui" } else { "non" },
                        action.rollback.label()
                    ));
                    ui.separator();
                }
                for note in &plan.notes {
                    ui.colored_label(egui::Color32::from_rgb(181, 71, 8), note);
                }
            });
        ui.add_space(8.0);
        let needs_consent = plan.actions.iter().any(|a| a.needs_confirmation());
        if needs_consent {
            ui.checkbox(
                &mut self.consent,
                "Je comprends les risques et j'approuve explicitement ce plan de reparation.",
            );
        } else {
            ui.checkbox(&mut self.consent, "J'approuve ce plan de reparation.");
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !self.busy && self.consent && self.system.is_admin,
                    egui::Button::new("Executer le plan approuve"),
                )
                .clicked()
            {
                self.start_execution();
            }
            if ui.button("Retour aux resultats").clicked() {
                self.screen = Screen::Resultats;
            }
        });
        if !self.system.is_admin {
            ui.colored_label(
                egui::Color32::from_rgb(180, 35, 24),
                "Execution impossible : relancer l'application en administrateur.",
            );
        }
        ui.label(format!("Etat : {}", self.status));
        for line in &self.log {
            ui.monospace(line);
        }
    }

    fn report_screen(&mut self, ui: &mut egui::Ui) {
        ui.heading("Rapport avant / apres");
        let Some(bundle) = &self.bundle else {
            ui.label("Aucune execution. Le rapport sera cree apres un plan approuve.");
            return;
        };
        let s = bundle.summarize();
        egui::Grid::new("summary-grid")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                ui.label("Anomalies avant");
                ui.label(s.before_anomalies.to_string());
                ui.end_row();
                ui.label("Anomalies apres");
                ui.label(if bundle.after.is_some() {
                    s.after_anomalies.to_string()
                } else {
                    "indisponible".into()
                });
                ui.end_row();
                ui.label("Anomalies levees");
                ui.label(if bundle.after.is_some() {
                    s.repaired.to_string()
                } else {
                    "indisponible".into()
                });
                ui.end_row();
                ui.label("Taux de reparation constate");
                ui.label(if bundle.after.is_some() {
                    format!("{:.1} %", s.repair_rate_percent)
                } else {
                    "indisponible".into()
                });
                ui.end_row();
                ui.label("Intervention humaine requise");
                ui.label(s.manual_needed.to_string());
                ui.end_row();
                ui.label("Actions reussies / echouees");
                ui.label(format!("{} / {}", s.actions_succeeded, s.actions_failed));
                ui.end_row();
            });
        ui.add_space(8.0);
        for o in &bundle.outcomes {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    if o.success {
                        egui::Color32::from_rgb(6, 118, 71)
                    } else {
                        egui::Color32::from_rgb(180, 35, 24)
                    },
                    if o.success { "OK" } else { "ECHEC" },
                );
                ui.label(&o.title);
                ui.label(format!("code {:?}", o.exit_code));
            });
            ui.label(&o.summary);
        }
        ui.separator();
        for line in &self.log {
            ui.monospace(line);
        }
        ui.label(format!("Etat : {}", self.status));
    }
}

impl eframe::App for wincleanApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_scan(ctx);
        self.poll_execution(ctx);
        egui::TopBottomPanel::top("nav").show(ctx, |ui| {
            ui.add_space(4.0);
            self.nav(ui);
            ui.add_space(4.0);
        });
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.label(format!(
                "{} | Etat : {}",
                self.system.product_name, self.status
            ));
        });
        egui::CentralPanel::default().show(ctx, |ui| match self.screen {
            Screen::Accueil => self.home(ui),
            Screen::Analyse => self.analyse(ui),
            Screen::Resultats => self.results(ui),
            Screen::Plan => self.plan_screen(ui),
            Screen::Rapport => self.report_screen(ui),
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 740.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "winclean Suite",
        options,
        Box::new(|cc| Ok(Box::new(wincleanApp::new(cc)))),
    )
}
