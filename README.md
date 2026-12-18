# winclean Suite

[Français](#francais) | [English](#english)

---

## Francais

**Outil avance de diagnostic, de reparation et de restauration de Windows sans reinstallation lorsque cela est techniquement possible.**

winclean Suite identifie les corruptions et incoherences d'une installation Windows existante, propose un plan de reparation cible et execute uniquement les operations compatibles avec la conservation des donnees, des applications, des comptes et des parametres. Le langage principal est **Rust**, avec une interface native (egui/eframe), une CLI, un agent local et un binaire de recuperation hors ligne pour WinPE.

> Statut : **v0.1.0 (Phases 0/1 et 2)**. Le scan en lecture seule, la validation des sources, le plan de reparation, le journal transactionnel, les rapports JSON/HTML, l'audit registre, l'inventaire/export des pilotes, la CLI, l'agent local, le mode WinPE (decouverte + DISM hors ligne) et l'interface graphique sont implementes. Phase 2 : SBOM CycloneDX via `cargo metadata`, configuration `cargo-deny`, signature de code dans le workflow de release, installateur WiX et commande `update` de verification des mises a jour signees (Ed25519). Les tests VM completes restent a mener.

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
| `crates/winclean-core` | Modeles, politique de risques, moteur de planification, execution sure |
| `crates/winclean-windows` | Wrappers Win32 (registre lecture seule, volumes, memoire, privileges) |
| `crates/winclean-dism` | Adaptateur DISM / SFC / CBS (arguments separes, codes de redemarrage) |
| `crates/winclean-registry` | Audit R0, export/sauvegarde R1, aucune suppression automatique |
| `crates/winclean-drivers` | Inventaire PnPUtil, classification critique, export verifie |
| `crates/winclean-reference` | Empreinte de compatibilite des sources (edition, build, langue, signature) |
| `crates/winclean-transaction` | Journal durable, checkpoints, reprise apres interruption |
| `crates/winclean-report` | Rapports avant/apres JSON et HTML |
| `apps/winclean-cli` | Commandes operateur `winclean` |
| `apps/winclean-ui` | Interface graphique native egui/eframe |
| `apps/winclean-agent` | Agent local a liste blanche de taches |
| `apps/winclean-recovery` | Binaire autonome WinPE (hors ligne, sans WebView2) |

### Demarrage rapide

Prerequis : Windows 10/11 x64, Rust stable (toolchain MSVC), Visual Studio Build Tools.

```powershell
cargo build --workspace --release
cargo test --workspace

# Identite du systeme (lecture seule)
cargo run -p winclean-cli -- info

# Scan en lecture seule + rapports JSON/HTML dans reports/
cargo run -p winclean-cli -- scan --drivers

# Plan de reparation a partir du rapport
cargo run -p winclean-cli -- plan --input reports\winclean-scan-XXXX.json

# Execution : d'abord simulation, puis approbation explicite (console administrateur)
cargo run -p winclean-cli -- repair --plan winclean-plan-XXXX.json --dry-run
cargo run -p winclean-cli -- repair --plan winclean-plan-XXXX.json --approve

# Historique et reprise apres interruption
cargo run -p winclean-cli -- history
cargo run -p winclean-cli -- recover

# Interface graphique
cargo run -p winclean-ui --release
```

### Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Guide CLI](docs/CLI.md)
- [Mode WinPE / recuperation](docs/WINPE.md)
- [Securite](SECURITY.md)
- [Decisions d'architecture (ADR)](docs/adr/)
- [Cahier des charges](docs/Cahier_des_charges_WinClean_Suite_Rust_v2.md)
- [Mises a jour signees](docs/UPDATES.md)

### Limites connues de la v0.1.0

- Disques defaillants, pannes materiel, infections actives et sources absentes/incompatibles : hors perimetre.
- Aucune suppression ni mise a jour automatique de pilote ; aucune correction automatique de registre.
- Les operations DISM/CBS n'ont pas de rollback generique : le plan le declare (`rollback non garanti`).
- La signature de code et l'installateur WiX sont construits en release ; ils dependent des secrets de signature du depot et n'ont pas ete testes localement. Les mises a jour signees sont verifiees manuellement (`winclean update check` / `verify`), sans installation automatique.
- L'interface graphique execute le scan dans le thread principal (prototype) ; la version finale utilisera des taches en arriere-plan.

### Licence

MIT - voir [LICENSE](LICENSE).

---

## English

**Advanced Windows diagnostic, repair and recovery tool that avoids reinstallation whenever technically possible.**

winclean Suite detects corruption and inconsistencies in an existing Windows installation, proposes a targeted repair plan and runs only operations that preserve data, applications, accounts and settings. Main language: **Rust**, with a native UI (egui/eframe), a CLI, a local agent and an offline recovery binary for WinPE.

> Status: **v0.1.0 (Phases 0/1 and 2)**. Read-only scan, source validation, repair plan, durable transaction journal, JSON/HTML reports, registry audit, driver inventory/export, CLI, local agent, WinPE mode (discovery + offline DISM) and the GUI are implemented. Phase 2: CycloneDX SBOM via `cargo metadata`, `cargo-deny` config, code signing in the release workflow, WiX installer and signed update verification (`update` CLI command, Ed25519). Full VM test campaigns remain to be run.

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
crates/   winclean-core, -windows, -dism, -registry, -drivers,
          -reference, -transaction, -report
apps/     winclean-ui, winclean-agent, winclean-cli, winclean-recovery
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
cargo run -p winclean-cli -- info
cargo run -p winclean-cli -- scan --drivers
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/CLI.md](docs/CLI.md) and [docs/WINPE.md](docs/WINPE.md).

### License

MIT - see [LICENSE](LICENSE).
