# Contribuer a WinRepair Suite

Merci de contribuer. Le projet suit les regles du cahier des charges (`docs/Cahier_des_charges_WinRepair_Suite_Rust.docx`).

## Regles non negociables

1. Le langage principal est Rust. Pas de C/C++ dans le moteur.
2. Un scan est toujours en lecture seule.
3. Aucune suppression automatique de pilote, cle de registre inconnue ou donnee utilisateur.
4. Aucune commande shell construite a partir de saisies. Les outils Microsoft sont lances
   comme processus enfants avec des arguments separes.
5. Toute reparation est decrite dans un plan : cible, source, risque, sauvegarde, rollback.
6. Toute source de reparation est validee (edition, architecture, build, langue, signature).
7. Pas de PowerShell comme moteur de reparation. Les scripts servent au build et aux medias.
8. Les tests unitaires couvrent les regles de decision et les cas de refus.

## Developpement

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p winrepair-cli -- info
cargo run -p winrepair-cli -- scan
```

## Pull requests

- Une PR par sujet, basee sur `main`.
- Remplir le modele de PR (.github/pull_request_template.md).
- Les changements sensibles (servicing, registre, pilotes, transaction) exigent une revue.
- Ajouter une ADR dans `docs/adr/` pour tout choix technique majeur.
- Ne jamais committer de secrets, cles privees ou donnees utilisateur.

## Style

- Commentaires et messages utilisateur en francais clair.
- Identifiants techniques en anglais.
- Erreurs typees (`thiserror`) dans les bibliotheques, contexte (`anyhow` si besoin) aux frontieres.
- Versions des dependances epinglees dans le workspace.
