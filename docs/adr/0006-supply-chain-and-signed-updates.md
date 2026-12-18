# ADR 0006 : Chaine d'approvisionnement et mises a jour signees (Phase 2)

## Statut

Acceptee.

## Contexte

Le cahier des charges v2 exige en Phase 2 :

- un SBOM genere via `cargo metadata` ;
- une configuration `cargo-deny` ;
- la signature de code dans le workflow de release ;
- un installateur WiX ;
- une commande de mises a jour signees.

## Decision

- **SBOM** : `scripts/sbom.ps1` transforme `cargo metadata --format-version 1 --locked`
  en SBOM CycloneDX 1.5 (`sbom.cdx.json`), publie en artefact CI et en release.
  Le script lit les metadonnees avec `--locked` : aucune resolution nouvelle.
- **cargo-deny** : `deny.toml` refuse les sources inconnues, les dependances git
  et les wildcards ; les licences autorisees sont liste blanchees ; le controle
  tourne en CI (`EmbarkStudios/cargo-deny-action`).
- **Signature de code** : le workflow de release signe les binaires et le MSI
  avec `signtool.exe` (SHA-256, horodatage) uniquement si les secrets
  `WINDOWS_CERTIFICATE` (base64 du `.pfx`) et `WINDOWS_CERTIFICATE_PASSWORD`
  sont definis. Aucune cle ni certificat n'est stocke dans le depot.
- **Installateur WiX** : `installer/winclean.wxs` construit un MSI per-machine
  (WiX v5) installant les 4 binaires dans `Program Files\winclean Suite`.
- **Mises a jour signees** : `winclean update check` et `winclean update verify`
  verifient un manifeste JSON signe en Ed25519. La signature couvre le contenu
  canonique (version, canal, date, URL HTTPS, SHA-256, notes). winclean ne
  telecharge ni ne remplace jamais ses binaires automatiquement : l'operateur
  telecharge l'artefact, le verifie par SHA-256, puis l'installe. Sans cle
  publique configuree (`--public-key`, `WINCLEAN_UPDATE_PUBLIC_KEY` ou
  compilation avec cette variable), la verification echoue.

## Consequences

- Pas de mise a jour automatique silencieuse.
- Une cle privee compromise impose de changer la cle publique injectee au build.
- L'installateur et la signature ne sont verifiables qu'en release sur Windows.
