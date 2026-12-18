# ADR 0005 - Politique pilotes et registre : audit et sauvegarde d'abord

## Statut

Accepte (v0.1.0)

## Contexte

Une suppression de pilote critique (stockage, boot, chiffrement) ou une reecriture
de ruche peut rendre Windows inutilisable. Il n'existe pas de registre vierge universel.

## Decision

Pilotes (`winrepair-drivers`) :
- inventaire via `pnputil /enum-drivers`, export via `pnputil /export-driver * <dossier>`
  avec verification que l'export est lisible ;
- classification : `StorageCritical`, `BootFilterEncryption`, `SystemBus`,
  `GpuAudioNetwork`, `DeviceSpecific` ;
- aucune suppression automatique, toutes categories confondues ;
- doublons et pilotes sans signataire lisible : constats en audit, reparation manuelle.

Registre (`winrepair-registry`) :
- audit R0 en lecture seule sur des regles documentees ;
- sauvegarde R1 par `reg.exe export` avec cle validee (racine connue, pas d'UNC, pas de `..`) ;
- aucune suppression de cle inconnue ou orpheline ;
- aucune correction automatique R2 tant qu'une regle n'est pas marquee `safe_correction`
  apres test ; aucune operation R3/R4 automatisee ;
- ruches `SAM`, `SECURITY`, `SYSTEM`, `SOFTWARE` listees mais non modifiees.

## Consequences

- Le logiciel peut conclure « intervention humaine requise ».
- Toute evolution vers une correction ciblee exigera une regle testee, une preuve et un rollback.
