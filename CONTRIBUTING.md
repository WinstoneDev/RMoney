# Contribuer

Les contributions sont bienvenues, en français ou en anglais. Pour un changement important, ouvrir d'abord un ticket.

- **Aucune donnée réelle** dans un ticket, un test, une capture ou un commit : ni montant, ni libellé, ni nom de banque ou de personne. Reproduire avec des exemples inventés.
- Une correction commence par un test qui échoue.
- Les montants restent des entiers en unité mineure ; deux devises ne s'additionnent jamais.
- Une migration publiée ne se modifie plus : en ajouter une nouvelle dans `crates/app/src/sql/`.
- Une nouvelle dépendance se justifie dans `docs/ARCHITECTURE.md` par sa fonction, sa licence et son coût.

Lancer avant une demande de fusion les commandes de la section « Développer » du [README](README.md). Pour l'interface, suivre aussi la recette de [docs/RECETTE.md](docs/RECETTE.md).
