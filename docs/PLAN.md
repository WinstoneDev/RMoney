# RMoney · Feuille de route

Importer des relevés français, comprendre les dépenses et comparer des scénarios de vie. Utiliser uniquement des montants fictifs dans le dépôt. Les projections dépendent des hypothèses saisies.

Les cinq lots sont réalisés et vérifiés sous Windows 11. Les limites restantes figurent dans le README.

## P1 · Import

Lire un CSV UTF-8 ou BOM avec séparateur configurable et champs cités. Mapper date, libellé et montant en centimes. Prévisualiser les erreurs avant transaction SQLite.

**Validation** — Tester virgule décimale, espace insécable, date impossible et réimport. Deux achats identiques légitimes restent distincts.

- [x] Métier et cas d’erreur testés
- [x] Parcours intégré et accessible au clavier
- [x] Documentation et limites mises à jour

## P2 · Comptes

Créer comptes, opérations, catégories, transferts liés et rapprochement avec solde bancaire.

**Validation** — Un virement interne a deux écritures et zéro impact sur le budget global. Gérer remboursements et dates de valeur.

- [x] Métier et cas d’erreur testés
- [x] Parcours intégré et accessible au clavier
- [x] Documentation et limites mises à jour

## P3 · Budget

Détecter les récurrences à confirmer. Proposer enveloppes, réserves, dépenses annuelles et calendrier de trésorerie.

**Validation** — Un abonnement résilié quitte les prévisions. Un mois incomplet porte une mention explicite.

- [x] Métier et cas d’erreur testés
- [x] Parcours intégré et accessible au clavier
- [x] Documentation et limites mises à jour

## P4 · Scénarios

Comparer carrière publique et mobilité internationale avec salaires manuels, devise, taux datés, logement et épargne automobile.

**Validation** — Aucun taux implicite. Montrer hypothèses, date et sensibilité à une variation de change. Séparer réalisé et projeté.

- [x] Métier et cas d’erreur testés
- [x] Parcours intégré et accessible au clavier
- [x] Documentation et limites mises à jour

## P5 · Confidentialité

Prévoir verrouillage, sauvegarde chiffrée via bibliothèque maintenue, restauration et export CSV neutralisant les formules.

**Validation** — Tester mauvaise clé, sauvegarde interrompue, export et restauration sur profil vide. Aucune télémétrie financière.

- [x] Métier et cas d’erreur testés
- [x] Parcours intégré et accessible au clavier
- [x] Documentation et limites mises à jour
