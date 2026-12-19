# Cahier des charges WinClean Suite Rust v2

## Objectif
- Build the WinClean Suite Rust workspace from the v2 spec (complete Windows cleanup/reset)
- Push to GitHub under ArmadaFreeze as a public repo
- Phase 2 features: SBOM, code signing, WiX installer, signed updates

## Périmètre fonctionnel : réparer sans perdre, puis nettoyer les résidus
- Objectif principal : restaurer un Windows sain **sans perte de données**. On garde les logiciels installés, les profils, les fichiers personnels et les réglages.
- Traiter les anomalies par les mécanismes Microsoft (DISM/CBS/SFC, API documentées). Ne jamais écrire directement dans WinSxS.
- Nettoyage des résidus, en complément de la réparation : pilotes inutilisés, restes de pilotes, fichiers temporaires, caches, restes d'anciennes installations. Aucune suppression automatique en V1 : le projet liste et documente, il ne supprime pas.
- Toute future suppression de résidu doit suivre ces règles :
  - détection et liste claire de chaque élément, avec sa catégorie et son risque ;
  - sauvegarde ou point de restauration avant toute action ;
  - validation explicite de l'utilisateur, élément par élément ou par catégorie ;
  - jamais de suppression pour le stockage, le boot, le chiffrement (BitLocker), les pilotes signés critiques, les clés de registre inconnues ou orphelines ;
  - action tracée dans le journal et réversible autant que possible.
- Ne jamais afficher un indicateur marketing « 100 % clean ».

## Exigences
- Rust workspace with exactly 8 crates + 4 apps per spec section 5.1
- Safe-by-default rules, README FR/EN, LICENSE, CONTRIBUTING, CODE_OF_CONDUCT, SECURITY, bug report template, CI, ADRs
- Phase 2: SBOM via cargo metadata, cargo-deny config, code signing in release workflow, WiX installer, signed updates command
- Project rename from WinRepair to WinClean per v2 spec

## Décisions prises
- Renamed all identifiers from winrepair to winclean per user request
- Updated Cargo.toml workspace members and dependencies to match new crate/app names
- Updated all source files, docs, and configs with new names
- Kept same GitHub repo (winrepair-suite) since it was already created and configured

## État actuel (mis a jour)
- Workspace Rust avec 8 crates (winclean-core, winclean-dism, winclean-drivers, winclean-reference, winclean-registry, winclean-report, winclean-transaction) + 4 apps (winclean-agent, winclean-cli, winclean-recovery, winclean-ui)
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` et `cargo test --workspace` passent en CI
- CI de `main` verte : audit cargo-deny, qualite, build Windows x64, build Windows ARM64
- Phase 0/1 et Phase 2 configurees : SBOM via `cargo metadata`, `cargo-deny`, signature Authenticode dans le workflow de release, MSI WiX, mises a jour signees
- Mises a jour signees : ancre d'empreinte d'editeur integree au binaire (non remplacable par `--publisher-thumbprint`), `--approve` obligatoire pour `update download` et `update install`, telechargement HTTPS avec redirections controlees, chemins locaux valides
- Chemins locaux et sources verifies : sauvegarde, journal, sources WinPE, manifeste de source avec SHA-256 optionnel
- Agent local documente (`docs/AGENT.md`) avec liste blanche de taches
- Campagnes VM/materiel controlees et signature release avec un vrai certificat restent a executer
- GitHub repo: https://github.com/ArmadaFreeze/winrepair-suite (main, public)

## Prochaine étape
- Executer les campagnes VM/materiel controlees (`tests/vm-scenarios`) et verifier une release signee avec un certificat reel. Ne jamais traiter un SHA-256 comme une signature.