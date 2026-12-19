# Mode recuperation WinPE

Le binaire `winclean-recovery` est autonome (Rust, sans WebView2, sans Internet)
et fonctionne dans une image Microsoft Windows PE creee avec le Windows ADK.

## Ce que fait le mode WinPE

- Decouvre les disques, partitions et installations Windows **sans supposer la lettre C:**.
- Detecte BitLocker via `manage-bde -status` (lecture seule). Le deverrouillage se fait
  uniquement par l'utilisateur avec sa cle de recuperation :
  `manage-bde -unlock D: -RecoveryPassword <cle>` (saisie manuelle).
- Repare hors ligne avec `DISM /Image:<lecteur>:\Windows /Cleanup-Image /RestoreHealth`
  et une source optionnelle absolue (`/Source:... /LimitAccess`).
- Ne tente jamais de contourner le chiffrement, ne supprime aucun fichier utilisateur.
- Ne doit pas etre lance sur un volume verrouille ou non monte.

## Commandes

```text
winclean-recovery discover [--json]
winclean-recovery bitlocker --drive D:
winclean-recovery repair --drive D: [--source E:\sources\install.wim] --approve
winclean-recovery            (menu interactif)
```

La reparation hors ligne refuse tout volume sans dossier Windows accessible,
tout volume verrouille par BitLocker, tout etat BitLocker indetermine
(`manage-bde` indisponible, en echec ou sortie non reconnue) et toute commande
sans `--approve`. Seuls un volume non chiffre ou un volume chiffre confirme
deverrouille dans WinPE sont acceptes. Le deverrouillage reste une operation
utilisateur manuelle via `manage-bde` ; aucune cle ou mot de passe n'est accepte
par le binaire.

Lorsqu'une source est fournie, elle doit etre un fichier absolu existant
(`E:\sources\install.wim`). Une source relative, un dossier ou un chemin absent
est refuse avant l'invocation de DISM.

## Creation du media (Windows ADK)

1. Installer le **Windows ADK** et le module **Windows PE add-on** sur un poste admin.
2. Ouvrir **Deployment and Imaging Tools Environment** en administrateur.
3. Construire l'image et le binaire :

```powershell
cargo build --release -p winclean-recovery
powershell -ExecutionPolicy Bypass -File scripts\make-winpe.ps1 -RecoveryExe target\release\winclean-recovery.exe
```

Le script `scripts/make-winpe.ps1` :
- copie les fichiers WinPE dans un dossier de travail (`copype amd64`);
- ajoute les composants optionnels `WinPE-WMI` et `WinPE-Scripting` ;
- copie `winclean-recovery.exe` dans `\Windows\System32` de l'image ;
- ajoute un `startnet.cmd` qui lance `winclean-recovery` ;
- produit `out\winclean-recovery.iso`.

4. Graver l'ISO sur une cle USB ou l'utiliser dans une VM UEFI.

## Matrice de test WinPE (a valider en Phase 4)

| Scenario | Resultat attendu |
|---|---|
| UEFI/GPT, Secure Boot | Demarrage et decouverte des volumes |
| NVMe / SATA AHCI | Disque visible ; pilote manquant signale sinon |
| Intel VMD/RAID | Chargement du pilote de stockage depuis une source controlee |
| BitLocker verrouille | Volume signale verrouille ; deverrouillage par cle utilisateur |
| Plusieurs installations Windows | Chaque installation listee avec son lecteur reel |
| Windows non amorcable | DISM /Image sur snapshot, aucune ecriture sur le mauvais volume |
| Coupure pendant l'operation | Journal/rapport conserves sur support externe |

## Limites actuelles

- Interface textuelle uniquement (l'interface graphique WinPE sera etudiee apres validation).
- L'ajout de pilotes depuis un dossier approuve se fait via `drvload`/`pnputil` dans WinPE
  (procedure documentee, non automatisee dans la v0.1.0).
- Les rapports sont ecrits par l'utilisateur vers un support externe choisi.
