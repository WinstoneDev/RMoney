# Recette de RMoney

## Référence CLI

Entrée 240000 -72000 -1250. Résultat attendu dans fixtures/expected.txt sur une extraction propre. Sans arguments, attendre le code 2. Pour la démo, vérifier les libellés, la navigation au clavier, le zoom 200 %, les valeurs vides et la réinitialisation après rechargement.

## Scénarios automatisés

Dans `tests/` et `crates/app/tests/app.rs`.

- [x] Import — Tester virgule décimale, espace insécable, date impossible et réimport. Deux achats identiques légitimes restent distincts.
- [x] Comptes — Un virement interne a deux écritures et zéro impact sur le budget global. Gérer remboursements et dates de valeur.
- [x] Budget — Un abonnement résilié quitte les prévisions. Un mois incomplet porte une mention explicite.
- [x] Scénarios — Aucun taux implicite. Montrer hypothèses, date et sensibilité à une variation de change. Séparer réalisé et projeté.
- [x] Confidentialité — Tester mauvaise clé, sauvegarde interrompue, export et restauration sur profil vide. Aucune télémétrie financière.

## Mesures

Compiler en release. Noter OS, CPU, mémoire et taille du jeu de données. Séparer démarrage à froid et 30 répétitions à chaud. Rapporter médiane, p95, mémoire maximale et erreurs.

Commande : `cargo run --release --locked -p rmoney-app --example mesures`.

Relevé du 25 décembre 2026, Windows 11, Intel Core Ultra 7 258V, 32 Gio, 50 000 opérations synthétiques, 30 répétitions, sans erreur :

| Action | Premier appel | Médiane | p95 |
|---|---|---|---|
| Aperçu d'import | 59 ms | 66 ms | 84 ms |
| État et soldes | 8 ms | 7 ms | 8 ms |
| Liste d'un mois | 2 ms | 1 ms | 2 ms |
| Recherche complète | 12 ms | 12 ms | 14 ms |
| Budget et douze mois | 4 ms | 4 ms | 6 ms |
| Récurrences | 13 ms | 12 ms | 14 ms |
| Trésorerie douze mois | 31 ms | 32 ms | 37 ms |
| Écriture, fichier clair | 3 ms | 3 ms | 4 ms |
| Écriture, coffre chiffré | 37 ms | 50 ms | 57 ms |

Enregistrement de l'import : 0,3 s. Déverrouillage : 0,4 s. Mémoire privée de la fenêtre avec le jeu fictif, six secondes après l'ouverture : environ 180 Mio, dont 4 Mio pour RMoney et le reste pour WebView2. Le démarrage à froid de la fenêtre et le pic mémoire à 50 000 opérations ne sont pas mesurés.

## Recette de la fenêtre

À refaire après toute modification de l'interface, avec `--demo` puis sur un dossier vide :

1. Créer un compte, importer un CSV contenant une date impossible, accepter de l'ignorer, réimporter le même fichier.
2. Lier un virement et un remboursement, vérifier le budget.
3. Confirmer une récurrence, la résilier, vérifier l'échéancier.
4. Créer un scénario dans une autre devise sans taux, puis avec.
5. Chiffrer, verrouiller, essayer une mauvaise phrase, déverrouiller.
6. Sauvegarder, exporter, restaurer avec les vraies boîtes de dialogue.
7. Refaire un parcours au clavier seul, en sombre, puis à 200 %.
