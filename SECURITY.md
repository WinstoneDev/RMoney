# Sécurité · RMoney

Doublons, erreurs de signe et arrondis. Ne jamais additionner des devises différentes. Aucune donnée bancaire réelle dans les tickets. Éviter les flottants pour les écritures.

Aucun audit de sécurité externe n'a eu lieu. Ne pas présenter RMoney comme audité.

## Ce que RMoney protège

- **Au repos**, seulement si une phrase secrète est définie : données chiffrées au format age, phrase dérivée par scrypt (N = 2¹⁷). Sans phrase, la base est lisible par toute personne ayant accès à la session.
- **Sauvegardes** : toujours chiffrées, avec leur propre phrase. Un fichier tronqué ou altéré est refusé avant de toucher aux données en place.
- **Interface** : contenu embarqué, politique CSP sans origine externe, navigation externe bloquée, libellés insérés comme du texte.
- **Mises à jour** : HTTPS vers le dépôt GitHub seulement, somme SHA-256 contrôlée après téléchargement et de nouveau avant l'installation. Aucune donnée n'est envoyée ; GitHub voit l'adresse IP. Désactivable.
- **Export CSV** : les champs texte qu'un tableur lirait comme une formule sont préfixés d'une apostrophe. Le fichier exporté est en clair.

## Ce que RMoney ne protège pas

- Un logiciel malveillant actif dans la session, une capture d'écran, la mémoire vive ou le fichier d'échange. Les phrases secrètes ne sont pas toutes effacées de la mémoire.
- Les traces d'un ancien fichier en clair : l'activation du chiffrement le supprime, mais un SSD ou une sauvegarde système peut en garder une copie.
- Un compte GitHub compromis : la somme est publiée au même endroit que le fichier. Elle détecte une altération, pas une version malveillante publiée par le vrai compte.
- Une phrase oubliée : aucune récupération n'existe.
- Le comportement propre de WebView2, composant de Microsoft : RMoney l'utilise en mode privé et ne lui fait charger que son contenu, mais ne contrôle pas ses mises à jour ni ses diagnostics.

## Signaler

Ne pas ouvrir de ticket public. Sur GitHub, utiliser l'onglet Security puis « Report a vulnerability ». Fournir version, environnement, reproduction synthétique et impact, sans joindre de données privées.
