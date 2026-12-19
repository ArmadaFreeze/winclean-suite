# Scenarios de test VM (Windows)

Environnements obligatoires (section 17 du cahier des charges) :

| Environnement | Scenario | Critere d'acceptation |
|---|---|---|
| VM Windows neuve | Scan seul | Aucun fichier, pilote ou parametre modifie ; pas de faux positif destructeur |
| VM Windows a jour | Differences de servicing | Les references compatibles sont reconnues, les autres refusees |
| VM avec logiciels tiers | Scan + plan | Aucune suppression de service, runtime ou pilote tiers |
| VM avec pilotes multiples | `winclean drivers list/export` | Export lisible et verifie ; aucune suppression |
| VM avec corruption simulee | DISM/SFC sur snapshot | Parcours DISM puis SFC, rapport avant/apres |
| VM BitLocker | WinPE verrouille | Volume signale verrouille ; deverrouillage par cle utilisateur uniquement |
| VM non amorcable controlee | DISM /Image sur snapshot | Aucune ecriture sur le mauvais volume |
| Materiel physique | NVMe, VMD/RAID, GPU, Wi-Fi, UEFI, Secure Boot | Decouverte et diagnostics corrects |

Chaque campagne doit conserver : edition, langue, build, UBR, hash SHA-256 de l'ISO,
et les rapports JSON anonymises. Ne jamais fournir de cle produit, de cle BitLocker
ou de donnees personnelles dans le depot.

## Automatisation reproductible

Sur une VM Windows avec `winclean.exe` compile dans `target\release`, lancer :

```powershell
powershell -ExecutionPolicy Bypass -File tests\vm-scenarios\run.ps1 -IsoPath E:\Windows.iso
```

`-IsoPath` est obligatoire, doit designer un fichier existant avec l'extension
`.iso`, et son empreinte SHA-256 est toujours enregistree dans les metadonnees de
la campagne. Le runner execute `info`, `scan --drivers`, `plan` et, si fourni,
`sources verify`. Il ne cree, ne restaure ni n'execute aucune reparation. Les sorties
brutes sont traitees dans un repertoire temporaire unique puis supprimees ; seuls les
JSON UTF-8 sans BOM anonymises, le rapport HTML regenere et les metadonnees de
campagne restent dans `tests\vm-scenarios\reports`. Le runner masque les chemins du
dossier Windows, les profils utilisateurs et les identifiants locaux connus.
Inspecter les rapports avant partage : l'anonymisation automatisee ne remplace pas
une verification humaine.

Les campagnes DISM/SFC, WinPE, BitLocker et materiel restent des campagnes controlees
et manuelles, avec snapshot ou backup avant reprise.
