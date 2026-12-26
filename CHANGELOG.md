# Journal des versions

## 0.1.4

- Mises à jour automatiques. RMoney cherche une nouvelle version sur GitHub au démarrage puis chaque jour, la télécharge, vérifie sa somme SHA-256 et l'installe à la fermeture, ou tout de suite avec « Redémarrer ». Réglage dans Confidentialité pour les désactiver.
- Seule la 0.1.4 et les suivantes se mettent à jour seules : installer celle-ci à la main, par-dessus l'ancienne.

## 0.1.3

- Installateur Windows en trois versions : x64, x86 et ARM64. Licence, choix du dossier, raccourci facultatif sur le bureau, désinstallation qui conserve les données. L'archive zip disparaît.
- Première version macOS, pour Apple Silicon et Intel : image disque à glisser dans Applications.
- Première version Linux, x64 et ARM64 : installateur autonome avec licence, choix du dossier et raccourci facultatif.
- L'exécutable Windows ne dépend plus du runtime Visual C++, absent d'un Windows neuf.
- RMoney a une icône.

## 0.1.2

- La page Opérations affiche d'emblée toutes les opérations, tous mois confondus. Le bouton « Afficher la suite » disparaît et la position dans la liste est conservée après chaque modification. Décocher « Tous les mois » pour n'en voir qu'un.

## 0.1.1

- Modifier ou classer une opération ne replie plus la liste ouverte avec « Afficher la suite ».

## 0.1.0

Première version publique, essayée sous Windows 11 seulement.

- Import CSV avec aperçu des erreurs et des doublons.
- Comptes multidevises, remboursements, rapprochement.
- Virements entre comptes reconnus à l'import, reliés et exclus du budget.
- Budget par enveloppes, récurrences, réserves et trésorerie prévisionnelle.
- Comparaison de scénarios avec taux de change daté.
- Chiffrement, sauvegarde, restauration et export CSV.
