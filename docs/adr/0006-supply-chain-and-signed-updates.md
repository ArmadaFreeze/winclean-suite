# ADR 0006 : Chaine d'approvisionnement et mises a jour signees (Phase 2)

## Statut

Acceptee.

## Contexte

Le cahier des charges v2 exige en Phase 2 :

- un SBOM genere via `cargo metadata` ;
- une configuration `cargo-deny` ;
- la signature de code dans le workflow de release ;
- un installateur WiX ;
- une commande de mises a jour signees.

## Decision

- **SBOM** : le workflow de release execute
  `cargo metadata --format-version 1 --locked` et publie le resultat
  (`dist/sbom.cargo-metadata.json`) avec les artefacts. La resolution est verrouillee
  par `Cargo.lock`.
- **cargo-deny** : `deny.toml` liste blanche les licences autorisees, refuse les
  vulnerabilites et les paquets retires (yanked), et traite les versions multiples
  comme un avertissement. La CI execute `cargo-deny-action` dans un job dedie
  (`dependency-audit`).
- **Signature de code** : le workflow de release construit x64 et ARM64, verifie la
  presence des 8 executables (4 x64 + 4 ARM64), construit le MSI WiX, puis signe
  les executables et l'installateur avec `signtool.exe` (SHA-256, horodatage).
  Les secrets requis sont `WINCLEAN_SIGNING_CERT_BASE64`,
  `WINCLEAN_SIGNING_CERT_PASSWORD` et `WINCLEAN_PUBLISHER_THUMBPRINT`. Aucun
  certificat ni cle n'est stocke dans le depot.
- **Installateur WiX** : `installer/winclean.wxs` est compile par WiX 3.14
  (`candle.exe` puis `light.exe`) en MSI x64 portant le numero de version du tag.
- **Mises a jour signees** : `winclean update verify`, `winclean update download`
  et `winclean update install --approve` verifient un manifeste JSON schema 1
  (`version`, `artifact.name`, `artifact.sha256`, `publisher_thumbprint`). Le
  SHA-256 de l'artefact doit correspondre au manifeste. Sur Windows, la signature
  Authenticode doit etre valide et l'empreinte du signataire doit correspondre a
  l'empreinte d'editeur acceptee (`--publisher-thumbprint` ou ancre compilee
  `WINCLEAN_PUBLISHER_THUMBPRINT`). Les URL de telechargement doivent etre HTTPS.
  L'installation n'accepte qu'un MSI et exige `--approve`. Aucune mise a jour
  automatique n'est lancee.

## Consequences

- Pas de mise a jour automatique silencieuse.
- Une cle privee compromise impose de changer l'empreinte d'editeur publiee et
  l'ancre compilee dans les binaires.
- L'installateur et la signature ne sont verifiables qu'en release sur Windows.
