# Releases et signature

Les releases Windows sont construites sur `windows-latest` depuis un tag
`vMAJOR.MINOR.PATCH`. Elles contiennent les quatre executables, un installeur MSI
x64 WiX, `sbom.cargo-metadata.json` issu de `cargo metadata` et les empreintes
SHA-256 de tous les artefacts.

Le workflow produit aussi les quatre executables ARM64 avec le suffixe `-arm64`
afin d'alimenter les tests et publications Windows sur ARM64.

## Secrets de signature requis

Le workflow de release refuse de publier si les deux secrets suivants ne sont
pas configures dans les parametres Actions du depot :

- `WINCLEAN_SIGNING_CERT_BASE64` : certificat Authenticode PFX encode en Base64 ;
- `WINCLEAN_SIGNING_CERT_PASSWORD` : mot de passe du PFX.
- `WINCLEAN_PUBLISHER_THUMBPRINT` : empreinte SHA-1 du certificat publie, identique
  a celle emballee dans les binaires pendant la compilation release.

Le certificat doit etre autorise pour la signature de code et inclure sa cle
privee. Le runner importe le certificat dans son magasin temporaire, signe les
executables et le MSI avec SHA-256 et horodatage RFC 3161, puis supprime le PFX.
Ne jamais committer le certificat, son mot de passe, ni le PFX encode.

Les mises a jour automatiques ne sont pas activees par cette signature seule.
La commande `winclean update verify` accepte un manifeste local, compare son
SHA-256 a l'artefact telecharge hors ligne et exige sur Windows une signature
Authenticode valide correspondant a l'empreinte d'editeur fournie. Elle ne lance
aucune installation et ne telecharge aucun fichier automatiquement.
`winclean update download --approve` exige un consentement explicite avant de
telecharger deux URL HTTPS, puis verifie l'artefact avant toute installation. `winclean update install --approve` re-verifie
le manifeste et la signature avant de lancer `msiexec /i` avec `/norestart`.
