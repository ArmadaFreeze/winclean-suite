# ADR 0003 - Servicing Microsoft et validation stricte des sources

## Statut

Accepte (v0.1.0)

## Contexte

Remplacer des fichiers systeme depuis une image Windows vierge est dangereux.
Les mecanismes supportes sont DISM/CBS/SFC. La source de reparation doit correspondre
a l'edition, l'architecture, la build, la langue et le niveau de mise a jour.

## Decision

- `winrepair-dism` lance `dism.exe` et `sfc.exe` avec des arguments separes, jamais via un shell.
- Une source n'est proposee dans le plan que si un manifeste `winrepair-source.json`
  est present, verifie (signature, source officielle) et compatible (`winrepair-reference`).
- Architecture, edition, langue ou build differents -> `Rejected`.
- UBR different -> `DiagnosticOnly` : utilisable pour le diagnostic, jamais pour remplacer.
- `0x800F081F` (source introuvable) est signale comme anomalie reparable, sans forcer
  de source non validee. Les codes 3010/1641 declenchent l'etat `AwaitingReboot`.
- Aucune ecriture directe dans `WinSxS`, `ManifestCache`, `CatRoot` ou `System32`.

## Consequences

- Les reparations DISM/CBS sont declarees `rollback non garanti` dans le plan.
- Une source inadaptee est refusee avec explication avant toute execution.
