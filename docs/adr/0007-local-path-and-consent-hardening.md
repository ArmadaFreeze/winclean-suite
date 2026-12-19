# ADR 0007 : Chemins locaux, consentement reseau et etat fail-closed

## Statut

Acceptee.

## Contexte

Le projet ecrit et lit des fichiers choisis par l'operateur : sauvegardes,
journal de transactions, rapports, manifestes de source, artefacts de mise a jour,
dossier d'etat de l'agent et source de reparation WinPE. Un chemin distant (UNC),
un chemin d'appareil, une traversee de repertoire, un flux alternatif NTFS ou un
nom de peripherique Windows (`CON`, `NUL`, `COM1`...) peut detourner une ecriture
hors du dossier prevu.

De plus, `update download` ouvre une connexion reseau et `winclean-recovery repair`
ecrit sur un volume hors ligne. Ces deux operations doivent echouer par prudence
quand une condition de securite n'est pas confirmee.

## Decision

- **Validation commune des chemins locaux** (`winclean_core::exec::validate_local_path`) :
  tout chemin doit etre absolu, local et sans traversee. Les segments interdits
  sont refuses : caracteres `< > : " | ? *`, controle, espace ou point final,
  noms de peripheriques reserves et flux alternatifs.
- **Tous les arguments fichier de la CLI** sont resolus puis valides avant tout
  acces : `scan --out`, `plan --input/--out`, `repair --plan/--report-dir`,
  `export-html`, `history`, `recover`, `sources verify/hash`, `update
  verify/download/install`.
- **Sauvegarde et journal** : `execute_plan` valide le dossier de sauvegarde et le
  dossier journal avant toute creation. `Journal::open` revalide la racine et
  n'accepte que des identifiants de transaction ASCII `[A-Za-z0-9_-]`.
- **Agent local** : `--state-dir` est resolu en chemin local absolu. Les
  identifiants de tache suivent une liste blanche ASCII stricte (ils servent de
  nom de fichier dans `results/` et `done/`).
- **Sources WinPE** : la source de `repair` doit etre un fichier absolu existant.
  Un volume non monte, verrouille BitLocker ou d'etat BitLocker indetermine est
  refuse. Seuls `non chiffre` et `chiffre (deverrouille dans WinPE)` sont acceptes.
- **Mises a jour** : `--approve` est obligatoire pour `update download` et
  `update install`. L'ancre d'empreinte integree au binaire ne peut pas etre
  remplacee par `--publisher-thumbprint`. Les URL doivent etre HTTPS, sans
  identifiants ni fragment, et les redirections sont controlees (HTTPS uniquement,
  10 maximum).
- **Manifeste de source** : le chemin est local absolu ; si `sha256` est fourni,
  il doit contenir 64 caracteres hexadecimaux et correspondre au fichier.

## Consequences

- Les chemins UNC ou exotiques sont refuses, y compris quand ils etaient acceptes
  auparavant.
- Un volume BitLocker non verifiable ne peut pas etre repare hors ligne sans
  deverrouillage manuel prealable et verification de l'etat par `manage-bde`.
- Toute nouvelle commande qui lit ou ecrit un chemin doit passer par
  `resolve_local_path` / `validate_local_path`.
