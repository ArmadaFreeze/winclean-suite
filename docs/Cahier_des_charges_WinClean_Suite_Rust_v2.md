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

## État actuel (mis a jour)
- Workspace entièrement rewritten avec 8 crates (winclean-core, winclean-dism, winclean-drivers, winclean-reference, winclean-registry, winclean-report, winclean-transaction) + 4 apps (winclean-agent, winclean-cli, winclean-recovery, winclean-ui)
- `cargo test --workspace`: all 46 tests pass (unit tests + CLI contract tests)
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0
- `cargo fmt --all -- --check`: OK
- CI green on GitHub (latest run success: Build Windows x64 + Qualite)
- Phase 0/1 implemented; Phase 2 in progress: cargo-deny, Cargo metadata SBOM, Authenticode-signed release binaries/MSI (requires repository secrets), and WiX MSI are configured.
- Signed update verification, HTTPS download, explicit approved MSI installation, and the VM read-only campaign runner are implemented. Hardware/VM execution and acceptance remain.
- GitHub repo: https://github.com/ArmadaFreeze/winrepair-suite (main, public)

## Prochaine étape
- Continue with the signed update end-to-end: keep an explicit publisher thumbprint trust anchor in the client and add explicit download/installer approval. Do not treat SHA-256 checksums as a signature.