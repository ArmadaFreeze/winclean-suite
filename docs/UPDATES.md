# Mises a jour signees

winclean ne se met jamais a jour tout seul. La mise a jour est un acte manuel,
verifie cryptographiquement.

## Format du manifeste

```json
{
  "schema_version": 1,
  "version": "0.2.0",
  "published_at_utc": "2026-12-18T00:00:00Z",
  "artifact": {
    "name": "winclean-0.2.0-x64.msi",
    "sha256": "<64 caracteres hexadecimaux>"
  },
  "publisher_thumbprint": "<40 caracteres hexadecimaux SHA-1 du certificat>"
}
```

Champs refuses : schema different de 1, version vide, nom d'artefact vide,
SHA-256 qui n'est pas exactement 64 caracteres hexadecimaux.

## Verification

```powershell
# Verifier le manifeste, le SHA-256 et la signature Authenticode de l'artefact
winclean update verify --manifest update.json --artifact winclean-0.2.0-x64.msi --publisher-thumbprint <SHA1>

# Ou via l'ancre compilee dans le binaire de release
winclean update verify --manifest update.json --artifact winclean-0.2.0-x64.msi
```

Controles effectues :

- l'empreinte du manifeste doit etre identique a l'empreinte d'editeur acceptee ;
- le SHA-256 de l'artefact doit correspondre a `artifact.sha256` ;
- sur Windows, `Get-AuthenticodeSignature` doit retourner `Valid` et l'empreinte
  du signataire doit correspondre a l'empreinte d'editeur acceptee.

## Telechargement explicite

```powershell
winclean update download --manifest-url https://exemple/update.json \
  --artifact-url https://exemple/winclean-0.2.0-x64.msi --out telechargements --approve
```

Les deux URL doivent utiliser HTTPS. `--approve` est obligatoire avant toute
connexion ou creation de dossier. Le manifeste est telecharge et valide avant
l'artefact ; le nom d'artefact ne peut pas contenir de separateur de dossier.
Cette commande ne lance aucune installation.

## Installation approuvee

```powershell
winclean update install --manifest telechargements/update-manifest.json \
  --artifact telechargements/winclean-0.2.0-x64.msi --approve
```

L'installation re-verifie le manifeste, le SHA-256 et la signature Authenticode,
refuse toute extension autre que `.msi`, puis lance `msiexec /i <msi> /norestart`.
Sans `--approve`, l'installation est refusee.

## Ancre d'editeur

L'option `--publisher-thumbprint` peut etre omise si le binaire a ete compile avec
la variable `WINCLEAN_PUBLISHER_THUMBPRINT` (fournie par le workflow de release).
Cette ancre est integree dans les binaires signes et ne peut pas etre remplacee
par une empreinte differente fournie en ligne de commande. Si aucune ancre n'est
integree (par exemple dans un build local), la commande exige une empreinte
explicite de 40 caracteres hexadecimaux.
