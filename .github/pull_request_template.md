## Resume

Decrire brievement le changement et pourquoi il est necessaire.

## Verification

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`

## Securite et donnees

- [ ] Aucune suppression automatique de pilote, cle de registre ou donnee utilisateur n'a ete ajoutee
- [ ] Aucune commande shell construite par concatenation
- [ ] Les sources de reparation sont validees avant usage
- [ ] Rollback ou limitation documentee pour toute nouvelle action
- [ ] Aucun secret ni cle BitLocker dans le code ou les journaux
