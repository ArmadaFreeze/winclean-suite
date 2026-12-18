# Releases et signature

Les releases Windows sont construites sur `windows-latest` depuis un tag
`vMAJOR.MINOR.PATCH`. Elles contiennent les quatre executables, un installeur MSI
x64 WiX, `sbom.cargo-metadata.json` issu de `cargo metadata` et les empreintes
SHA-256 de tous les artefacts.

## Secrets de signature requis

Le workflow de release refuse de publier si les deux secrets suivants ne sont
pas configures dans les parametres Actions du depot :

- `WINCLEAN_SIGNING_CERT_BASE64` : certificat Authenticode PFX encode en Base64 ;
- `WINCLEAN_SIGNING_CERT_PASSWORD` : mot de passe du PFX.

Le certificat doit etre autorise pour la signature de code et inclure sa cle
privee. Le runner importe le certificat dans son magasin temporaire, signe les
executables et le MSI avec SHA-256 et horodatage RFC 3161, puis supprime le PFX.
Ne jamais committer le certificat, son mot de passe, ni le PFX encode.

Les mises a jour automatiques ne sont pas activees par cette signature seule :
elles necessitent aussi un format de manifeste et une ancre de confiance
integree au client. Voir le cahier des charges avant d'activer une commande de
mise a jour.
