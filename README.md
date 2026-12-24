# RMoney

**Budget personnel local, privé et open source.**

Importer des relevés français, comprendre les dépenses et comparer des scénarios de vie. Application de bureau locale : aucun compte, aucun serveur, aucune télémétrie. Les projections dépendent des hypothèses saisies.

![Vue d'ensemble de RMoney avec des données fictives](docs/images/apercu.png)

> Version 0.1, jeune et sans audit de sécurité externe. Garder une sauvegarde de ses données.

## Installer

Télécharger l'archive Windows depuis les [versions publiées](https://github.com/WinstoneDev/RMoney/releases), la décompresser et lancer `RMoney.exe`. L'exécutable n'a pas de certificat Windows : SmartScreen peut afficher un avertissement. La provenance de l'archive se vérifie avec `gh attestation verify FICHIER --repo WinstoneDev/RMoney`.

## Compiler

Avec Rust stable récent et les outils de compilation de la plateforme :

~~~sh
cargo run --release --locked -p rmoney-desktop -- --demo
~~~

`--demo` ouvre un jeu fictif gardé en mémoire. Sans cette option, les données vont dans `%LOCALAPPDATA%\RMoney` (Windows) ou `~/.local/share/rmoney` (Linux). `--data-dir DOSSIER` choisit un autre emplacement.

Windows 11 fournit déjà WebView2. Sous Linux, installer `libwebkit2gtk-4.1-dev` ; cette plateforme n'a pas encore été essayée.

## Fonctions

- **Import** CSV UTF-8, avec ou sans BOM, ou Windows-1252 signalé. Séparateur, colonnes, dates et signe décimal ajustables. Aperçu des erreurs et des doublons avant tout enregistrement ; import annulable en bloc.
- **Comptes** en plusieurs devises, virements entre comptes reconnus à l'import et reliés sans effet sur le budget, remboursements liés à leur achat, dates de valeur, catégories, règles de classement, rapprochement avec le solde bancaire.
- **Budget** mensuel par enveloppes. Un mois incomplet est toujours signalé, avec la raison.
- **Prévisions** : récurrences détectées puis confirmées, réserves, dépenses annuelles, calendrier de trésorerie.
- **Scénarios** comparés sur un horizon commun. Un taux de change est saisi avec sa date ou le calcul est refusé.
- **Confidentialité** : chiffrement par phrase secrète, verrouillage, sauvegarde chiffrée, restauration, export CSV neutralisant les formules.

![Comparaison de deux scénarios fictifs, thème sombre](docs/images/scenarios.png)

## Outils de diagnostic

La CLI historique reçoit des centimes signés :

~~~sh
cargo run --locked -- 240000 -72000 -1250
cargo run --locked -- --help
~~~

`demo/index.html` reste le premier prototype, autonome et sans lien avec l'application.

## Développer

~~~sh
cargo fmt --all --check
cargo test --locked
cargo test --locked -p rmoney-desktop
cargo clippy --workspace --all-targets --locked -- -D warnings
node --check demo/app.js
node --test "crates/desktop/ui/tests/*.test.mjs"
~~~

`docs/ARCHITECTURE.md` décrit le code et `docs/PLAN.md` suit les lots.

## Limites connues

- Essayé sous Windows 11 seulement ; macOS n'a jamais été compilé.
- Détection des colonnes éprouvée sur des relevés fictifs, pas sur de vrais exports bancaires.
- Lecteur d'écran, contraste élevé et verrouillage après inactivité pas encore vérifiés.
- Une opération supprimée est proposée de nouveau si le même relevé est réimporté.
- La sauvegarde est manuelle.

Voir aussi [CONTRIBUTING.md](CONTRIBUTING.md) et [SECURITY.md](SECURITY.md).

## Licence

[MIT](LICENSE)
