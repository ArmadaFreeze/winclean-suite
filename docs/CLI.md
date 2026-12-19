# Guide de la CLI `winclean`

Toutes les operations de diagnostic sont en lecture seule. L'execution d'un plan
exige le drapeau `--approve` et une console administrateur.

## Commandes

### `winclean info [--json]`

Affiche produit, edition, version/build/UBR, architecture, langue, dossier Windows,
espace libre, memoire, privileges et etat de redemarrage.

### `winclean scan [--deep] [--drivers] [--out <dossier>]`

Scan en lecture seule. Produit `winclean-scan-<horodatage>.json` et `.html`
dans le dossier de sortie (defaut : `reports`).

- `--deep` : ajoute `DISM /ScanHealth` (plus long).
- `--drivers` : ajoute l'inventaire `pnputil /enum-drivers`.

Controles effectues :
1. espace libre (< 2 Gio = anomalie haute) ;
2. redemarrage en attente ;
3. privileges administrateur ;
4. sante du magasin de composants (`DISM /CheckHealth`) ;
5. audit registre R0 (regles documentees) ;
6. inventaire pilotes (si `--drivers`), sans aucune suppression.

### `winclean plan --input <rapport.json> [--source <dossier>] [--out <plan.json>]`

Construit un plan minimal a partir du rapport. `--source` exige un manifeste
`winclean-source.json` valide contre le systeme courant (edition, architecture,
build, langue, signature) sinon le plan est refuse.

Exemple de manifeste de source :

```json
{
  "path": "E:\\sources\\install.wim",
  "edition": "Pro",
  "architecture": "x64",
  "build": 22631,
  "ubr": 3000,
  "language": "fr-FR",
  "sha256": "facultatif",
  "signature_verified": true,
  "official_microsoft": true
}
```

### `winclean repair --plan <plan.json> --approve [--dry-run]`

Execute le plan approuve :
- cree une transaction dans `journal/` (defaut) ;
- exporte pilotes et/ou cles de registre dans `backups/` (defaut) ;
- execute DISM/SFC/PnPUtil/reg avec arguments separes ;
- enregistre chaque etape et sa sortie complete ;
- relance un scan de verification et ecrit un rapport avant/apres dans `reports/`.

Sans `--approve`, la commande s'arrete avec un message explicite. `--dry-run`
affiche le plan sans rien executer.

Refus automatiques : redemarrage en attente, espace libre < 2 Gio, privileges
insuffisants, action de suppression, correction automatique de registre non validee.

### `winclean export-html --input <scan.json|rapport.json> --out <fichier.html>`

Convertit un rapport JSON en HTML lisible.

### `winclean history [--journal-dir <dossier>]`

Liste les transactions : id, statut, date, nombre d'etapes, capacite de rollback.

### `winclean recover [--journal-dir <dossier>]`

Marque les transactions restees `Running` comme `Interrupted` et indique les etapes
deja effectuees avant reprise manuelle.

### `winclean sources verify --manifest <fichier.json>`

Compare un manifeste de source au systeme courant et affiche `compatible`,
`diagnostic_only` ou `rejected` avec les raisons.

### `winclean sources hash --file <image.iso|wim>`

Calcule le SHA-256 d'une image (lecture seule, par blocs de 1 Mio).

### `winclean drivers list` / `winclean drivers export --dest <dossier absolu>`

Liste les packages de pilotes avec leur categorie de protection, ou les exporte
vers un dossier absolu verifie.

### `winclean registry audit` / `winclean registry export --key <cle> --out <fichier.reg>`

Audit des regles documentees + inventaire des ruches ; export/sauvegarde d'une cle.

### `winclean update verify --manifest <update.json> --signature <signature.hex> --public-key <key.hex>`

Verifie une mise a jour avant installation. Les trois fichiers doivent etre locaux.
Le manifeste JSON doit contenir `version` et `sha256`. La signature et la cle
publique sont encodees en hexadecimal (64 et 32 octets). Aucune mise a jour n'est
telechargee ou installee automatiquement.

## Codes de sortie

- `0` : succes.
- `1` : erreur, refus de politique ou consentement manquant.
