# ADR 0001 - Workspace Rust modulaire

## Statut

Accepte (v0.1.0)

## Contexte

Le cahier des charges impose Rust comme langage principal, une separation stricte
entre interface, orchestration, adaptateurs Windows, moteur de decision et execution,
et une cible Windows x64 puis ARM64.

## Decision

Organiser le code en workspace Cargo : 8 bibliotheques (`winclean-core`, `-windows`,
`-dism`, `-registry`, `-drivers`, `-reference`, `-transaction`, `-report`) et 4 applications
(`winclean-ui`, `-agent`, `-cli`, `-recovery`). Les dependances sont declarees une seule
fois dans `[workspace.dependencies]` et epinglees.

## Consequences

- Compilation et tests par crate ; la CI construit tout le workspace sur `windows-latest`.
- Aucune dependance circulaire : `winclean-core` ne depend d'aucun outil Windows.
- Les applications partagent l'orchestration via la bibliotheque `winclean_cli`.
- Limite connue : edition Rust 2021 retenue pour compatibilite, migration 2024 a evaluer.
- La CI publie un build Windows ARM64 en plus du binaire x64.
