# ADR 0004 - Journal transactionnel durable en JSONL

## Statut

Accepte (v0.1.0)

## Contexte

Les operations longues (DISM, SFC, export de pilotes) doivent survivre a la fermeture
de l'interface et permettre de savoir ce qui a ete fait apres un crash ou un redemarrage.
SQLite est facultatif selon le cahier des charges et ne doit pas etre obligatoire pour reparer.

## Decision

- Chaque execution cree une transaction dans `journal/transactions/<uuid>/`.
- `transaction.json` est ecrit de facon atomique (fichier temporaire + renommage).
- `events.jsonl` est un journal append-only (creation, changements de statut, etapes).
- La sortie complete de chaque etape est stockee dans `logs/step-NNN.log`.
- Les statuts incluent `Running`, `Completed`, `Failed`, `Interrupted`, `AwaitingReboot`.
- `recover_interrupted` (commande `winclean recover`) marque les transactions restees
  `Running` comme `Interrupted` et liste les etapes deja effectuees.
- La possibilite de rollback est declaree avant execution :
  `Available`, `ManualRestorePossible`, `NotGuaranteed`.

## Consequences

- Aucune base de donnees requise pour reparer ; SQLite et `rusqlite` ont ete retires des dependances.
- L'historique est lisible par un humain et exploitable par outil.
- Le rollback generique des operations servicing n'est pas promis.
