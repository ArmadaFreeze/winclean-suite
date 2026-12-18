# Scenarios de test VM (Windows)

Environnements obligatoires (section 17 du cahier des charges) :

| Environnement | Scenario | Critere d'acceptation |
|---|---|---|
| VM Windows neuve | Scan seul | Aucun fichier, pilote ou parametre modifie ; pas de faux positif destructeur |
| VM Windows a jour | Differences de servicing | Les references compatibles sont reconnues, les autres refusees |
| VM avec logiciels tiers | Scan + plan | Aucune suppression de service, runtime ou pilote tiers |
| VM avec pilotes multiples | `winrepair drivers list/export` | Export lisible et verifie ; aucune suppression |
| VM avec corruption simulee | DISM/SFC sur snapshot | Parcours DISM puis SFC, rapport avant/apres |
| VM BitLocker | WinPE verrouille | Volume signale verrouille ; deverrouillage par cle utilisateur uniquement |
| VM non amorcable controlee | DISM /Image sur snapshot | Aucune ecriture sur le mauvais volume |
| Materiel physique | NVMe, VMD/RAID, GPU, Wi-Fi, UEFI, Secure Boot | Decouverte et diagnostics corrects |

Chaque campagne doit conserver : edition, langue, build, UBR, hash SHA-256 de l'ISO,
et les rapports JSON anonymises. Ne jamais fournir de cle produit, de cle BitLocker
ou de donnees personnelles dans le depot.
