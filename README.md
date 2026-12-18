# WinRepair Suite

[Français](#francais) | [English](#english)

---

## Francais

**Outil avance de diagnostic, de reparation et de restauration de Windows sans reinstallation lorsque cela est techniquement possible.**

WinRepair Suite identifie les corruptions et incoherences d'une installation Windows existante, propose un plan de reparation cible et execute uniquement les operations compatibles avec la conservation des donnees, des applications, des comptes et des parametres. Le langage principal est **Rust**, avec une interface native (egui/eframe), une CLI, un agent local et un binaire de recuperation hors ligne pour WinPE.

> Statut : **prototype Phase 0/1 (v0.1.0)**. Le scan en lecture seule, la validation des sources, le plan de reparation, le journal transactionnel, les rapports JSON/HTML, l'audit registre, l'inventaire/export des pilotes, la CLI, l'agent local, le mode WinPE (decouverte + DISM hors ligne) et l'interface graphique sont implementes. L'installateur signe, la signature de code, les mises a jour signees, le SBOM et les tests VM completes relevent des phases suivantes (voir la feuille de route).

### Promesse produit

Maximiser les reparations realisables sans reinstallation, en preservant les logiciels installes, les profils, les fichiers et les reglages. Le logiciel annonce clairement les cas qu'il ne peut pas reparer sans risque. Il n'affiche jamais un indicateur marketing « 100 % clean ».

### Principes non negociables

- **Lecture seule par defaut** : le scan ne modifie aucun fichier, pilote, service ni parametre.
- **Plan visible** : chaque action indique sa cible, sa source, son risque et son besoin de redemarrage.
- **Consentement explicite** : aucune reparation ne demarre sans approbation (`--approve` en CLI, case a cocher en UI).
- **Sauvegarde avant modification** : export des pilotes cibles et des cles de registre avant ecriture.
- **Pas de comparaison naive** : « different de l'image de reference » ne signifie pas « corrompu ».
- **Pas de reparation aveugle** : registre et pilotes exigent une regle deterministe, une preuve et un rollback.
- **Mecanismes Windows prioritaires** : DISM/CBS/SFC et API documentees, jamais d'ecriture directe dans WinSxS.
- **Arret sur incertitude** : le moteur conclut « reparation non sure / non prise en charge » et demande une action humaine.

### Modules

| Crate / app | Role |
|---|---|
| `crates/winrepair-core` | Modeles, politique de risques, moteur de planification, execution sure |
| `crates/winrepair-windows` | Wrappers Win32 (registre lecture seule, volumes, memoire, privileges) |
| `crates/winrepair-dism` | Adaptateur DISM / SFC / CBS (arguments separes, codes de redemarrage) |
| `crates/winrepair-registry` | Audit R0, export/sauvegarde R1, aucune suppression automatique |
| `crates/winrepair-drivers` | Inventaire PnPUtil, classification critique, export verifie |
| `crates/winrepair-reference` | Empreinte de compatibilite des sources (edition, build, langue, signature) |
| `crates/winrepair-transaction` | Journal durable, checkpoints, reprise apres interruption |
| `crates/winrepair-report` | Rapports avant/apres JSON et HTML |
| `apps/winrepair-cli` | Commandes operateur `winrepair` |
| `apps/winrepair-ui` | Interface graphique native egui/eframe |
| `apps/winrepair-agent` | Agent local a liste blanche de taches |
| `apps/winrepair-recovery` | Binaire autonome WinPE (hors ligne, sans WebView2) |

### Demarrage rapide

Prerequis : Windows 10/11 x64, Rust stable (toolchain MSVC), Visual Studio Build Tools.

```powershell
cargo build --workspace --release
cargo test --workspace

# Identite du systeme (lecture seule)
cargo run -p winrepair-cli -- info

# Scan en lecture seule + rapports JSON/HTML dans reports/
cargo run -p winrepair-cli -- scan --drivers

# Plan de reparation a partir du rapport
cargo run -p winrepair-cli -- plan --input reports\winrepair-scan-XXXX.json

# Execution : d'abord simulation, puis approbation explicite (console administrateur)
cargo run -p winrepair-cli -- repair --plan winrepair-plan-XXXX.json --dry-run
cargo run -p winrepair-cli -- repair --plan winrepair-plan-XXXX.json --approve

# Historique et reprise apres interruption
cargo run -p winrepair-cli -- history
cargo run -p winrepair-cli -- recover

# Interface graphique
cargo run -p winrepair-ui --release
```

### Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Guide CLI](docs/CLI.md)
- [Mode WinPE / recuperation](docs/WINPE.md)
- [Securite](SECURITY.md)
- [Decisions d'architecture (ADR)](docs/adr/)
- [Cahier des charges](docs/Cahier_des_charges_WinRepair_Suite_Rust.docx)

### Limites connues de la v0.1.0

- Disques defaillants, pannes materiel, infections actives et sources absentes/incompatibles : hors perimetre.
- Aucune suppression ni mise a jour automatique de pilote ; aucune correction automatique de registre.
- Les operations DISM/CBS n'ont pas de rollback generique : le plan le declare (`rollback non garanti`).
- Installateur signe, mises a jour signees et SBOM : phases ulterieures.
- L'interface graphique execute le scan dans le thread principal (prototype) ; la version finale utilisera des taches en arriere-plan.

### Licence

MIT - voir [LICENSE](LICENSE).

---

## English

**Advanced Windows diagnostic, repair and recovery tool that avoids reinstallation whenever technically possible.**

WinRepair Suite detects corruption and inconsistencies in an existing Windows installation, proposes a targeted repair plan and runs only operations that preserve data, applications, accounts and settings. Main language: **Rust**, with a native UI (egui/eframe), a CLI, a local agent and an offline recovery binary for WinPE.

> Status: **Phase 0/1 prototype (v0.1.0)**. Read-only scan, source validation, repair plan, durable transaction journal, JSON/HTML reports, registry audit, driver inventory/export, CLI, local agent, WinPE mode (discovery + offline DISM) and the GUI are implemented. Signed installer, code signing, signed updates, SBOM and full VM test campaigns belong to later phases.

### Product promise

Repair as much as safely possible without reinstalling, while preserving installed software, profiles, files and settings. The tool clearly states what it cannot repair safely. It never displays a marketing "100% clean" score.

### Non-negotiable safety rules

- **Read-only by default**: a scan changes no file, driver, service or setting.
- **Visible plan**: every action lists its target, source, risk and reboot requirement.
- **Explicit consent**: no repair starts without an approved plan (`--approve` in CLI, checkbox in UI).
- **Backup before change**: target drivers and registry keys are exported first.
- **No naive comparison**: "different from reference image" does not mean "corrupted".
- **No blind registry or driver repair**: deterministic rule, evidence and rollback are required.
- **Windows servicing first**: DISM/CBS/SFC and documented APIs; never write directly into WinSxS.
- **Stop on uncertainty**: the engine returns "unsafe / unsupported repair" and asks for human action.

### Repository layout

```text
crates/   winrepair-core, -windows, -dism, -registry, -drivers,
          -reference, -transaction, -report
apps/     winrepair-ui, winrepair-agent, winrepair-cli, winrepair-recovery
assets/   branding and screenshots
docs/     user, technical, security, WinPE documentation and ADRs
scripts/  build and WinPE media scripts (never the repair engine)
tests/    fixtures, integration, VM scenarios
.github/  CI, release workflow, issue and PR templates
```

### Quick start

```powershell
cargo build --workspace --release
cargo test --workspace
cargo run -p winrepair-cli -- info
cargo run -p winrepair-cli -- scan --drivers
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/CLI.md](docs/CLI.md) and [docs/WINPE.md](docs/WINPE.md).

### License

MIT - see [LICENSE](LICENSE).
