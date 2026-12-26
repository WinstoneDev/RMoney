# Architecture de RMoney

## Contrat

Transaction {id, account_id, booked_on, amount_minor, currency, label, external_id?, transfer_id?}, complétée par value_on, refund_of et category_id. Budget mensuel = somme des écritures éligibles. La CLI reçoit des centimes signés. L'interface envoie les montants saisis en texte et reçoit des décimaux exacts en texte.

## Découpage

| Dossier | Rôle | Dépendances |
|---|---|---|
| `src/` | Domaine : montants, dates, CSV, doublons, budget, récurrences, trésorerie, scénarios. Ni disque, ni réseau, ni horloge. | aucune |
| `crates/app/` | Cas d'usage, SQLite, migrations, coffre, commandes JSON typées (`api.rs`). | rusqlite, serde, age |
| `crates/desktop/` | Fenêtre, boîtes de dialogue, interface embarquée (`ui/`). | wry, tao, rfd, muda (macOS) |

L'interface appelle `POST /api` avec `{cmd, today, …}` par le protocole interne `rmoney:`. Il n'y a ni port réseau ni commande shell venue de l'interface. La date du jour vient de l'interface ; `Files` abstrait les boîtes de dialogue et les tests le remplacent. Un seul fil touche aux données, ce qui garde la fenêtre fluide.

`cargo test` à la racine couvre le domaine et l'application ; le bureau se compile avec `-p rmoney-desktop`, car il demande une vue web.

## Règles métier

- **Montants** : entiers en unité mineure, 10¹² au plus par écriture, sommes vérifiées. Une écriture ambiguë (`12.50` en mode virgule) est refusée.
- **Doublons** : empreinte date, montant et libellé d'origine. Si le compte contient déjà n écritures identiques, les n premières du fichier sont des doublons et les suivantes sont nouvelles. Deux achats identiques restent donc distincts et un réimport n'ajoute rien. L'empreinte survit à une correction manuelle. Un identifiant bancaire est prioritaire, mais une colonne « référence », souvent répétée, n'est jamais choisie d'office.
- **Budget** : un virement interne est exclu. Sinon la nature de la catégorie décide, puis le lien de remboursement, puis le signe.
- **Virements reconnus** (`src/transfer.rs`) : même devise, montants opposés, deux comptes, trois jours d'écart au plus, deux libellés de virement partageant un mot parlant. Si deux comptes conviennent aussi bien, rien n'est relié. L'import ne relie que les paires touchant son lot ; « Relier les virements » examine tout. Une opération déjà classée dans une autre catégorie n'est pas touchée.
- **Catégorie hors budget** : « Virement entre comptes » sert quand l'autre compte n'est pas suivi.
- **Solde** : le solde initial vaut au début de sa journée ; les écritures antérieures n'y sont pas ajoutées.
- **Mois incomplet** : en cours, suivi commencé après le 1er, ou aucune donnée dans les trois derniers jours. Saisir un solde bancaire de fin de mois lève ce dernier cas.
- **Récurrences** : jamais prévues avant confirmation. Une résiliation retire toute échéance dès sa date.

## Données

`rmoney.db` est une base SQLite. Avec une phrase secrète, elle est remplacée par `rmoney.age`, chiffrée par une clé aléatoire elle-même scellée dans `cle.age`. La base vit alors en mémoire et chaque écriture remplace le fichier de façon atomique ; en cas d'échec, la mémoire revient à l'état du disque.

Les migrations sont numérotées dans `crates/app/src/sql/` et suivies par `user_version`. Avant une migration, une copie est migrée et contrôlée en mémoire, puis le fichier d'origine est conservé sous `rmoney-avant-vN`. Une version plus récente est refusée. Une fois publiée, une migration ne se modifie plus : en ajouter une nouvelle.

Retour arrière : remettre `rmoney-avant-vN.db` ou `rmoney-avant-restauration.db` à la place de `rmoney.db`, application fermée.

## Dépendances

Toutes sont permissives (MIT, Apache-2.0, BSD, Zlib, Unicode).

| Bibliothèque | Fonction | Licence | Coût |
|---|---|---|---|
| rusqlite | SQLite compilé avec l'application | MIT | compilation C |
| serde, serde_json | Commandes typées | MIT ou Apache-2.0 | faible |
| age | Chiffrement au format age, relisible avec l'outil `age` | MIT ou Apache-2.0 | principale source de dépendances indirectes |
| wry, tao | Vue web du système et fenêtre | Apache-2.0, MIT | WebView2 ou WebKitGTK requis |
| rfd | Boîtes de dialogue natives | MIT | faible |
| sha2 | Contrôle des mises à jour | MIT ou Apache-2.0 | nul : déjà présent par age |
| muda | Menu macOS : copier-coller au clavier et ⌘Q | MIT ou Apache-2.0 | macOS seulement |
| winresource | Icône et version de l'exécutable Windows | MIT | compilation seulement |
| tempfile | Tests seulement | MIT ou Apache-2.0 | nul à l'exécution |

## Distribution

`packaging/` contient un script `build.sh` et un script de contrôle par système. Le flux `package.yml` construit les sept fichiers, les installe et les contrôle avec `--check` sur le système visé ; `release.yml` l'appelle pour chaque étiquette `v*`, puis signe la provenance et publie. Sous Windows, le runtime C est lié à l'exécutable (`.cargo/config.toml`).

L'installateur Windows utilise Inno Setup. Celui de Linux est un script `sh` suivi d'une archive, avec zenity si présent. Les données restent hors du dossier d'installation et survivent à la désinstallation.

### Mises à jour

`crates/desktop/src/update.rs` lit `SHA256SUMS` de la dernière version : ce fichier donne à la fois le numéro et la somme du fichier du système. L'installateur est téléchargé dans `maj/`, sous le dossier de données, puis lancé une fois la base fermée.

- **Windows** : installateur silencieux (`/MAJ=1`), qui attend la fin de l'application et la relance si demandé.
- **macOS** : copie depuis l'image disque à côté du paquet, contrôle de signature, puis deux renommages.
- **Linux** : `install.sh --update`, par renommage.

Seule une copie posée par un installateur se met à jour. `maj/essai` retient la version tentée : si elle n'est pas en place au démarrage suivant, l'interface le signale au lieu de recommencer sans fin. `maj/` peut être supprimé sans risque. `--update DOSSIER` installe depuis un dossier local et sert aux contrôles.

Le téléchargement passe par `curl` (présent dans Windows 10 et macOS) ou `wget` : pas de pile TLS embarquée, proxy et certificats du système. La somme vient du même compte que le fichier ; une clé de signature séparée protégerait mieux, au prix d'un secret à conserver sans jamais le perdre.

## Choix et limites

- **Vue web du système plutôt qu'une boîte à outils native** : accessibilité et rendu du texte acquis, exécutable de moins de 5 Mio. Contrepartie : la mémoire du moteur web. Marche arrière : `crates/app` ignore tout de l'interface.
- **age plutôt que SQLCipher** : pas d'OpenSSL à compiler, format documenté. Contrepartie : la base entière est réécrite à chaque modification, soit environ 50 ms pour 50 000 opérations.
- **Interface sans framework ni étape de construction** : modules JavaScript embarqués tels quels.
- **Liste des opérations affichée en entier**, sans pagination : 0,1 s pour 800 lignes, 0,6 s pour 5 800, 2,5 s pour 25 000. Au-delà, filtrer par mois ou par compte, ou passer à un affichage par fenêtre glissante.
