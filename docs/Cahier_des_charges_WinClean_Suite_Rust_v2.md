# Cahier des charges WinClean Suite Rust v2

## Objectif
- Build the WinClean Suite Rust workspace from the v2 spec (complete Windows cleanup/reset)
- Push to GitHub under ArmadaFreeze as a public repo
- Phase 2 features: SBOM, code signing, WiX installer, signed updates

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

## État actuel
- Workspace avec 8 crates (winclean-core, winclean-windows, winclean-dism, winclean-drivers, winclean-reference, winclean-registry, winclean-report, winclean-transaction) + 4 apps (winclean-agent, winclean-cli, winclean-recovery, winclean-ui)
- Phase 2 ajoutée : SBOM CycloneDX via `cargo metadata` (`scripts/sbom.ps1`), `deny.toml` (cargo-deny), signature de code `signtool` dans la release, installateur WiX (`installer/winclean.wxs`), commandes `winclean update check` / `verify` (manifeste signé Ed25519)
- Documentation Phase 2 : `docs/UPDATES.md`, ADR 0006
- GitHub repo: https://github.com/ArmadaFreeze/winrepair-suite (main, public)

## Prochaine étape
- Configurer les secrets `WINDOWS_CERTIFICATE` et `WINDOWS_CERTIFICATE_PASSWORD` sur GitHub pour activer la signature de code en release.
- Configurer la clé publique de mise à jour (`WINCLEAN_UPDATE_PUBLIC_KEY`) au build et lors de la vérification.
- Lancer les tests VM complets.