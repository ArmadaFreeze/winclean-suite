# Agent local `winclean-agent`

`winclean-agent` traite une file locale de taches JSON. Il execute uniquement une
liste blanche d'operations. Il ne lance aucune commande shell et aucune commande
choisie par la tache elle-meme.

## Commandes

```text
winclean-agent run [--state-dir <dossier>] [--once] [--poll-seconds <n>]
winclean-agent status [--state-dir <dossier>]
```

`--state-dir` vaut par defaut `C:\ProgramData\winclean\Agent`. Il est resolu en
chemin local absolu ; les chemins UNC, appareils et traversees sont refuses.

- `run` : traite la file, puis surveille le dossier. `--once` fait une seule passe.
- `status` : affiche le nombre de taches en attente, de resultats, de taches terminees
  et de taches en quarantaine (`rejected/`).

Les erreurs de lecture des dossiers, d'ecriture du journal et de deplacement vers
`done/` ou `rejected/` sont remontees et arretent la passe au lieu d'etre traitees
comme une file vide ou ignorees. Si un resultat a deja ete ecrit, l'agent refuse de
reexecuter la tache au prochain lancement et la met en quarantaine (`rejected/`)
pour examen manuel.

## Dossiers

| Dossier | Contenu |
|---|---|
| `queue/` | Taches JSON en attente |
| `results/` | Resultats `*.result.json` |
| `done/` | Taches traitees, deplacees apres succes |
| `rejected/` | Taches refusees (JSON invalide ou identifiant interdit) |
| `agent.log` | Journal texte append-only |

## Format d'une tache

```json
{
  "id": "job-2026-0001",
  "kind": "system_info",
  "requester": "operateur",
  "created_at_utc": "2026-01-15T10:00:00Z",
  "params": {}
}
```

Regles de validation :

- `id` : 1 a 64 caracteres ASCII alphanumeriques, `-` ou `_`, hors noms de
  peripheriques Windows reserves (`CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`,
  `LPT1`-`LPT9`) ; cet identifiant sert de nom de fichier dans `results/` et
  `done/` ;
- `requester` : non vide ;
- `kind` : une valeur de la liste blanche ci-dessous ;
- un JSON invalide ou un identifiant interdit est deplace dans `rejected/`.

## Types de taches autorises

| `kind` | Effet | Parametres |
|---|---|---|
| `system_info` | Lecture seule de l'identite Windows | aucun |
| `dism_check_health` | `DISM /Online /CheckHealth` | aucun |
| `registry_audit` | Audit des regles registre documentees | aucun |
| `drivers_enumerate` | `pnputil /enum-drivers` | aucun |
| `drivers_export` | `pnputil /export-driver * <dossier>` | `params.destination` |

Pour `drivers_export`, `params.destination` doit etre un chemin local absolu.
Les chemins UNC, relatifs ou avec traversee (`..`) sont refuses.

```json
{
  "id": "export-pilotes",
  "kind": "drivers_export",
  "requester": "operateur",
  "created_at_utc": "2026-01-15T10:05:00Z",
  "params": { "destination": "C:\\winclean\\backups\\drivers" }
}
```

## Format d'un resultat

```json
{
  "id": "job-2026-0001",
  "kind": "system_info",
  "success": true,
  "finished_at_utc": "2026-01-15T10:00:02Z",
  "summary": "identite systeme collectee",
  "data": {}
}
```

`success` a `false` indique que la tache a ete refusee par la politique ou que
l'outil Microsoft a echoue. Aucune suppression ni mise a jour automatique n'est
executee par l'agent.
