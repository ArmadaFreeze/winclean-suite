# Politique de securite

## Signaler une vulnérabilité / Report a vulnerability

Merci de ne pas ouvrir d'issue publique pour une faille de securite.
Envoyer un rapport prive via GitHub Security Advisories :
https://github.com/ArmadaFreeze/winrepair-suite/security/advisories/new

Inclure si possible : version, etapes de reproduction, impact, correctif propose.
Ne jamais joindre de cle BitLocker, mot de passe, jeton ou donnee personnelle.

## Principes de securite du projet

- Lecture seule par defaut : un scan ne modifie aucun fichier, pilote, service ni parametre.
- Consentement explicite : aucune reparation ne demarre sans approbation du plan.
- Sauvegarde avant modification : export des pilotes et cles de registre cibles.
- Aucune suppression automatique de pilote, cle de registre inconnue ou donnee utilisateur.
- Execution des outils Microsoft (DISM, SFC, PnPUtil, reg, manage-bde) avec des arguments
  separes, sans shell ni concatenation.
- Validation stricte de la source de reparation : edition, architecture, build, langue, signature.
- Journal durable et possibilite de rollback declaree avant execution.
- Pas de telemetrie. Les rapports restent locaux, sauf partage volontaire de l'utilisateur.

## Versions supportees

| Version | Support de securite |
|---------|--------------------|
| 0.1.x   | oui (prototype de developpement) |

## Signaler un bug fonctionnel

Utiliser le modele de rapport de bug dans `.github/ISSUE_TEMPLATE/bug_report.yml`.
