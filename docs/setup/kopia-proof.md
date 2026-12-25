# Preuve Kopia — réussie sur fixtures Linux x64

Au premier audit du 2026-12-02, Kopia n'était pas trouvé. Après accord explicite
« oui fais le », v0.23.1 a été installée en portable et la gate locale est passée.
Cela ne qualifie pas encore un adaptateur de sauvegarde WeKa.

## Plan appliqué
1. Vérifier source officielle, version, SHA-256 publié et licence de cette version.
2. Lire `kopia --help` et aides create/connect/snapshot create/list/restore/verify.
3. Répertoire synthétique unique, configuration/cache/logs isolés. Secret de test
   éphémère via mécanisme officiellement supporté, jamais argument ou journal.
4. Comprendre/désactiver pour la preuve toute maintenance destructive automatique ;
   rétention conserve tout. Ne pas réutiliser une configuration utilisateur.
5. Créer dépôt filesystem, deux snapshots de petits textes/binaires ; conserver
   IDs depuis sortie structurée documentée, pas parsing de logs libres.
6. Reconnecter avec config isolée, lister et restaurer les deux versions vers deux
   dossiers neufs ; comparer noms/contenus SHA-256 et vérifier originaux inchangés.
7. Tester mauvais secret sur copie/config isolée, noter type et portée du contrôle
   d'intégrité. Ne pas appeler une vérification de métadonnées « exhaustive ».
8. Rapporter commandes expurgées, résultats, version et limites ; aucun test de
   déconnexion physique ou volume externe sans accord spécifique.

Sources consultées : https://kopia.io/docs/getting-started/ (modifiée 2026-11-15),
https://github.com/kopia/kopia, licence au tag v0.23.1 et aides du binaire installé.
Les flags ci-dessous ont été vérifiés avec cette version, pas supposés universels.

## Installation approuvée et effectuée

API officielle interrogée le 2026-12-02 : `releases/latest` retourne **v0.23.1**,
publiée le 2026-06-16, non prerelease. Ce résultat observé ne constitue pas une
garantie universelle de fraîcheur de l'API. Licence au tag v0.23.1 consultée :
Apache-2.0, copyright Jaroslaw Kowalski.

- Source : https://github.com/kopia/kopia/releases/tag/v0.23.1
- Archive : `kopia-0.23.1-linux-x64.tar.gz`, **17 002 767 octets** (environ 17 Mo).
- SHA-256 annoncé par l'API pour cet asset :
  `416d0f84a3dbb321a8b2d8f0997b1a0a6e915babe79ee76fa6e4d2bd1e1c5178`.
- Manifeste `checksums.txt` téléchargé : même SHA-256 que l'archive locale et
  l'asset API. Pas de signature PGP vérifiée ; pas de preuve indépendante du dépôt.
- Installation portable réalisée : `~/.local/share/weka-tools/kopia/0.23.1`,
  sans sudo, service, lien global ou modification du PATH. Appel par chemin exact.
- Budget approuvé : téléchargement <=20 Mo, espace total <=150 Mio, 5 minutes,
  fixtures <=1 Mio, aucun projet réel ni disque externe. Arrêter si dépassé.
- Coût logiciel : aucun abonnement/clé API. Exécution Linux x64 vérifiée sur
  Ubuntu 26.10 ; pas de promesse pour les autres distributions ou architectures.

L'accord reçu porte uniquement sur cette installation et cette preuve locale,
pas sur v0.1.0, les sauvegardes réelles ou une modification des configurations IA.

## Commandes et méthode reproductible

Archive téléchargée avec `curl --fail --location --proto '=https' --tlsv1.2`,
délais connexion/total 10/60 s et taille maximale 20 000 000 octets ; SHA-256
contrôlé et `tar -tvzf` inspecté avant extraction. Trois fichiers réguliers,
aucun lien/path traversal. `tar -xzf --no-same-owner --no-same-permissions`.
Binaire extrait : `kopia-0.23.1-linux-x64/kopia`, version/build
`0.23.1 / 72ec08fd8edb86c67ed27099bf1b955e1f308ffa`.

```sh
python3 -B scripts/prove_kopia.py
```

Script stdlib sans téléchargement, version/archive/binaire épinglés, 100 s au
total et 20 s/processus maximum, GOMAXPROCS=2. Répertoires uniques 0700 sous
`.weka-test-runs/kopia-*`, HOME/XDG/config/cache/logs isolés, stdin fermé.
Secret aléatoire seulement en mémoire et dans l'environnement des enfants via
`KOPIA_PASSWORD` (mécanisme annoncé par l'aide du binaire). Pas d'argument de mot
de passe, ni d'enregistrement dans rapport/log ou trousseau. Une variable enfant
n'est pas une frontière de sécurité contre un processus du même utilisateur/root.

Flags communs : `--no-persist-credentials --no-use-keyring --no-auto-maintenance
--disable-file-logging --disable-content-log --no-progress`, config explicite.
Création/connexion : `--no-check-for-updates --no-enable-actions`. Aucun serveur,
profil de notification, métriques push ou ordonnanceur lancé ; pas de sandbox
réseau, donc absence absolue de trafic non démontrée par capture.

Deux créations `snapshot create --json --parallel=2 --force-hash=100
--pin=weka-bootstrap --no-send-snapshot-report`. Les snapshots épinglés ne sont
pas expirés automatiquement. Aucune commande expire/delete/prune/maintenance
run exécutée. La politique générale « conserver toutes les futures versions »
de l'adaptateur WeKa reste à implémenter ; ici toutes les versions créées sont
explicitement épinglées et la maintenance automatique est désactivée.

Reconnexion avec configuration et cache neufs en `--readonly`, liste JSON des
deux IDs attendus, puis `snapshot restore` dans deux cibles inexistantes avec
`--no-overwrite-files --no-overwrite-directories --no-overwrite-symlinks`.
Vérification : `snapshot verify --verify-files-percent=100 --parallel=2
--file-parallelism=2 <id1> <id2>`, code 0. Ce contrôle concerne tous les fichiers
de ces deux petits snapshots, pas l'ensemble des cas de corruption possibles.

## Résultats réels et essai refusé

- Premier essai `.weka-test-runs/kopia-soe0z2p6` : repository create réussi,
  puis `policy set --global --manual --max-parallel-file-reads=2` refusé car
  `manual cannot be combined with other scheduling policies`. Aucun snapshot.
  Pas masqué en succès ; fixture conservée, secret éphémère non enregistré.
- Correction : retirer `--manual` inutile ici (aucun service n'est lancé).
- Exécution réussie `.weka-test-runs/kopia-ufqgmw29`, **4,501 s** : deux snapshots
  distincts, 4 puis 5 fichiers, deux restaurations exactes par noms et SHA-256,
  source inchangée. Texte UTF-8, nom Unicode/espace/saut de ligne, vide, binaire
  de 64 Kio modifié et nouveau fichier.
- Mauvais secret : connexion readonly séparée refusée avec code 1 et erreur
  `invalid repository password` ; empreintes de tous les fichiers du dépôt
  inchangées. Puis reconnexion avec bon secret et cache neuf réussie.
- `snapshot verify` avec 100 % : code 0. Aucun succès déduit de simples fichiers
  existants ; les deux restaurations ont aussi été comparées SHA-256.
- Preuve détaillée locale : `result.json` dans la fixture réussie (sans secret).
- Installation 67 896 Kio + essai refusé 184 Kio + preuve 1 028 Kio alloués,
  soit environ **67,5 Mio**, sous le plafond. Installation et première preuve
  réussie terminées en 4 min 08 s depuis le premier relevé, avant cinq minutes.

Contrôle final après ajout du garde d'intégrité du binaire et du plafond disque
cumulé : relance réussie en **4,745 s**, fixture `.weka-test-runs/kopia-5h8dokij`.
Mêmes assertions (deux snapshots/restaurations, refus mauvais secret, vérification
100 %). Résultat détaillé dans son `result.json`. Installation + toutes les
fixtures Git/Kopia conservées : **71 628 Kio (~69,9 Mio)** au contrôle final.

## Conservation et limites

Le secret est volontairement perdu en fin de preuve : les dépôts chiffrés de
test ne pourront pas être rouverts. Les sources, restaurations et résultats
restent inspectables ; relancer le script crée une preuve neuve sans effacement.
Ce choix de fixture est strictement interdit pour les sauvegardes réelles.

Non testés : trousseau/récupération du secret utilisateur, interruption/corruption,
disque externe/plein/remplacé, concurrence de clients, symlinks, compatibilité
Windows/macOS, sauvegarde hybride et intégration UI/CLI/MCP. Pas de mesure de gain
de compression, de déduplication ou de performance. Pas de lancement sur vrai projet.
