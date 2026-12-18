# ADR 0002 - Scan en lecture seule et plan explicite

## Statut

Accepte (v0.1.0)

## Contexte

La regle non negociable du cahier des charges impose qu'un scan ne modifie aucun
fichier, pilote, service ou parametre, et que toute reparation soit presentee dans
un plan avec cible, source, risque et besoin de redemarrage.

## Decision

- `ScanReport` porte toujours `read_only: true`.
- Les actions sont construites par `build_plan` dans `winrepair-core` a partir des
  anomalies, dans l'ordre DISM puis SFC.
- `execute_plan` refuse sans consentement explicite (`--approve` en CLI, case a cocher
  en UI). `--dry-run` affiche le plan sans execution.
- Les actions a risque eleve ou critique sont marquees `requires_explicit_consent`.
- Les corrections de registre et suppressions de pilotes ne sont jamais planifiees
  automatiquement (`RegistryFix` non active, `auto_delete_allowed` toujours faux).

## Consequences

- L'utilisateur peut auditer chaque action avant execution.
- Un systeme sain ne recoit que des controles non destructures (DISM CheckHealth).
- Le rapport separe les anomalies levees, restantes, inconnues et manuelles.
