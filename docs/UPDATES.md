# Mises a jour signees

winclean ne se met jamais a jour tout seul. La mise a jour est un acte manuel,
verifie cryptographiquement.

## Format du manifeste

```json
{
  "schema": 1,
  "version": "0.2.0",
  "channel": "stable",
  "published_at_utc": "2026-12-18T00:00:00Z",
  "url": "https://github.com/ArmadaFreeze/winrepair-suite/releases/download/v0.2.0/winclean-0.2.0-x64.msi",
  "sha256": "<64 caracteres hexadecimaux>",
  "notes": "correctifs",
  "signature": "<signature Ed25519 base64>"
}
```

La signature Ed25519 couvre exactement la chaine canonique suivante (UTF-8) :

```text
winclean-update-v1
schema=<schema>
version=<version>
channel=<channel>
published_at_utc=<published_at_utc>
url=<url>
sha256=<sha256>
notes=<notes>
```

Champs refuses : schema inconnu, URL non HTTPS, SHA-256 non hexadecimal, signature
absente ou invalide.

## Verification

```powershell
# Comparer le manifeste signe a la version installee
winclean update check --manifest update.json --public-key <base64>

# Verifier l'artefact telecharge (SHA-256) contre le manifeste signe
winclean update verify --manifest update.json --file winclean-0.2.0-x64.msi --public-key <base64>

# Ou via variable d'environnement
$env:WINCLEAN_UPDATE_PUBLIC_KEY = "<base64>"
winclean update check --manifest update.json
```

La cle publique peut aussi etre injectee au build
(`$env:WINCLEAN_UPDATE_PUBLIC_KEY = "<base64>"; cargo build --release`).

## Signature d'un manifeste (mainteneur)

La cle privee reste hors depot (HSM ou poste mainteneur). Signer la chaine
canonique en Ed25519 puis coller la signature base64 dans le champ `signature`.
Une signature invalide fait echouer `winclean update check` avec le code de
sortie 1.
