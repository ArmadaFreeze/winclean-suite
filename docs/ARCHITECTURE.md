# Architecture technique

Ce document decrit l'architecture de WinRepair Suite v0.1.0 et son alignement avec
le cahier des charges (`docs/Cahier_des_charges_WinRepair_Suite_Rust.docx`).

## Vue d'ensemble

```text
+---------------------------+       +---------------------------+
|  winrepair-ui (egui)      |       |  winrepair (CLI)          |
|  Accueil/Analyse/Plan     |       |  info/scan/plan/repair    |
+-------------+-------------+       +-------------+-------------+
              |                                   |
              +---------------+-------------------+
                              v
                 +--------------------------+
                 |  winrepair-cli (lib)     |  orchestration : scan, plan, execution
                 +--------------------------+
                   |      |        |        |
      +------------+  +---+--+  +--+----+  +------------------+
      | winrepair- |  |win-  |  |win-   |  | winrepair-       |
      | cli policy |  |dism  |  |registry| | drivers          |
      +------------+  +---+--+  +---+----+ +--------+---------+
                         |         |               |
                 +-------+---------+---------------+
                 v
        +-------------------+
        | winrepair-core    |  modeles, politique de risques, plan, exec sure
        +---------+---------+
                  |
        +---------v---------+     +---------------------+
        | winrepair-windows |     | winrepair-reference |
        +-------------------+     +---------------------+
        | winrepair-transaction | | winrepair-report    |
        +-----------------------+ +---------------------+
```

## Flux de traitement (section 5.2)

1. **Collecte** : identite Windows (registre lecture seule, volumes, memoire, privileges, redemarrage).
2. **Inventaire non destructif** : espace libre, DISM CheckHealth, audit registre R0, PnPUtil enum.
3. **Classement** : `Intact`, `Modifie valide`, `Corrompu`, `Manquant`, `Inconnu`, `Non applicable`.
4. **Plan minimal** : DISM RestoreHealth (si necessaire) -> SFC -> sauvegardes registre -> export pilotes.
5. **Approbation** : consentement explicite obligatoire.
6. **Sauvegardes + journal** : transaction durable, evenements append-only.
7. **Execution** : outils Microsoft avec arguments separes, codes de retour capturables.
8. **Verification + rapport** : scan apres reparation, rapport avant/apres JSON et HTML.

## Idees cles par crate

### winrepair-core

- `models.rs` : `SystemInfo`, `Issue`, `ObjectClass`, `ResultState`, `Severity`,
  `Confidence`, `RiskLevel`, `RollbackCapability`, `ActionTool`, `RepairAction`.
- `policy.rs` : espace libre minimal (2 Gio), redemarrage en attente, privileges,
  interdiction de suppression automatique, validation des cles de registre et des sources.
- `plan.rs` : construction d'un plan minimal, ordre DISM puis SFC, une action de sauvegarde
  par cle de registre, export pilotes avant toute action sur les pilotes.
- `exec.rs` : execution d'outils sans shell, validation de chemins locaux.

### winrepair-windows

Wrappers Win32 via `windows-sys` cibles Windows uniquement (fallback vide hors Windows) :
lecture de valeurs de registre, existence de cle, espace disque, memoire physique,
privileges (`IsUserAnAdmin`), enumeration des lecteurs, collecte `SystemInfo`.

### winrepair-dism

Orchestre `dism.exe` (`/Online` ou `/Image:<chemin>`) et `sfc.exe /scannow`.
Arguments toujours separes. Codes 3010 et 1641 -> redemarrage requis.
`0x800F081F` -> source introuvable, signale comme anomalie. Aucune ecriture directe
dans `WinSxS`, `ManifestCache` ou `CatRoot`.

### winrepair-registry

- R0 : audit en lecture seule de regles documentees.
- R1 : export via `reg.exe export <cle> <fichier> /y`, chemin absolu obligatoire.
- Aucune correction automatique (R2) tant qu'une regle n'est pas testee et marquee
  `safe_correction = true` ; aucune operation R3/R4.
- Ruches protegees (`SAM`, `SECURITY`, `SYSTEM`, `SOFTWARE`) uniquement listees.

### winrepair-drivers

`pnputil.exe /enum-drivers` (analyse des libelles traduits ou anglais) et
`/export-driver * <dossier absolu>`. Classification : stockage critique, boot/filtre/
chiffrement, bus systeme, GPU/audio/reseau, peripherique. `auto_delete_allowed` est
toujours faux. Les doublons sont audit seulement.

### winrepair-reference

Valide l'empreinte d'une source : source officielle Microsoft, signature verifiee,
edition, architecture, langue et build identiques. Un UBR different donne
`DiagnosticOnly`. Toute divergence majeure donne `Rejected`.
Calcule le SHA-256 d'une image par blocs (lecture seule).

### winrepair-transaction

Dossier `journal/transactions/<id>/` :
- `transaction.json` (ecriture atomique via fichier temporaire + renommage),
- `events.jsonl` (journal append-only),
- `logs/step-NNN.log` (sortie complete de chaque etape).

Statuts : `Planned`, `Running`, `Completed`, `Failed`, `RolledBack`, `Interrupted`,
`AwaitingReboot`. `recover_interrupted` marque les transactions restees `Running`.

### winrepair-report

`ReportBundle` : scan avant, plan, resultats d'actions, scan apres. Resume separe
reussites, echecs, inconnus et intervention humaine. Taux de reparation calcule
uniquement sur les anomalies reellement levees. HTML echappe (protection XSS).

### Applications

- **winrepair-cli** : binaire `winrepair` + bibliotheque `winrepair_cli` partagee avec l'UI.
- **winrepair-ui** : egui/eframe, 5 ecrans, sans WebView2, compatible WinPE si l'image
  contient les bibliotheques graphiques requises (le mode texte reste la reference WinPE).
- **winrepair-agent** : liste blanche de taches (`system_info`, `dism_check_health`,
  `registry_audit`, `drivers_enumerate`, `drivers_export`), file JSON locale,
  resultats et journal. Aucune commande arbitraire.
- **winrepair-recovery** : decouverte des volumes sans supposer `C:`, etat BitLocker via
  `manage-bde -status` (lecture seule, aucun contournement), reparation hors ligne
  DISM `/Image`, menu interactif ou sous-commandes.

## Choix technologiques

| Element | Choix |
|---|---|
| Langage | Rust stable, edition 2021 |
| API Windows | `windows-sys` 0.59 |
| GUI | `eframe` / `egui` 0.29.1 |
| CLI | `clap` 4 |
| Serialisation | `serde` + `serde_json` |
| Erreurs | `thiserror` (libs) |
| Journalisation | `tracing` (workspace), journal transactionnel JSONL |
| Base locale | `rusqlite` en dependance optionnelle (feature `sqlite`, non activee par defaut) |

## Securite de la chaine d'approvisionnement

- Dependances epinglees dans `Cargo.toml`, `Cargo.lock` versionne.
- CI : `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --workspace`,
  build release x64, empreintes SHA-256.
- Release : artefacts + `SHA256SUMS.txt` + notes generees.
- Aucune cle de signature ni secret dans le depot.
