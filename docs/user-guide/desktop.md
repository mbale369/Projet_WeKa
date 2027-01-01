# WeKa Desktop v0.4.0 — lancement et précautions

Version expérimentale testée localement sur Ubuntu 26.10 x86_64. Pas une sauvegarde
unique, pas une publication stable. Git, Snapshot et Hybride sont disponibles ;
voir le [guide Smart Storage](smart-storage.md) pour les modes Kopia et les secrets.
MCP (Model Context Protocol : liaison des agents au service) est documenté dans le
[guide MCP](../mcp/README.md) : lecture seule par défaut, plans persistants et approbation
CLI séparée. L'écran MCP explique les capacités, sans configurer ou surveiller de client.
Les instructions/clefs/configurations d'agents ne sont pas modifiées.
L'IPC (Inter-Process Communication) désigne ici les échanges locaux entre la fenêtre
et Rust ; le backend est la partie Rust responsable des données et des validations.

## Lancement du binaire déjà construit
Depuis la racine du dépôt :
```sh
bash scripts/run_desktop.sh
```
Pour démarrer avec un catalogue neuf isolé :
```sh
bash scripts/run_desktop.sh --data-dir "$PWD/.weka-test-runs/manual-desktop"
```
Le lanceur ne télécharge, n'installe et ne construit rien. L'option data-dir doit
être absolue ; les chemins avec liens symboliques sont refusés. Sans cette option :
XDG_DATA_HOME/weka ou HOME/.local/share/weka, comme la CLI. Catalogue SQLite et
profil WebView sont dans ce dossier. Aucun service/tray caché ou mode automatique.

## Reconstruire avec les outils existants
```sh
export PATH="$HOME/.cargo/bin:$PATH"
npm --prefix apps/desktop ci --ignore-scripts --offline --no-audit --no-fund
python3 -B scripts/desktop_notices.py
npm --prefix apps/desktop run build
CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 \
  cargo build -p weka-desktop --features native,custom-protocol --locked --offline
```
Offline suppose les dépendances déjà en cache. Sinon ne pas changer les versions
ou installer un SDK global : lire l'audit et valider les seuls téléchargements
nécessaires. Le build natif utilise GTK/WebKit système. Pas d'installateur signé,
AppImage, .deb, Windows ou macOS livré par cette phase.

## L'essentiel en trois étapes
1. **Branchez le disque** : WeKa le détecte seul (il doit être monté ; aucun formatage).
   « Utiliser ce disque » crée un dossier de sauvegarde et le signe.
2. **Ajoutez un projet** : n'importe quel dossier. S'il n'a pas encore de version,
   WeKa montre ce qu'il va enregistrer, puis crée un dépôt Git local.
3. **Enregistrer une version** : décrivez le changement. WeKa l'enregistre sur
   l'ordinateur, puis le copie sur le disque s'il est branché.

### Signature du disque
Une clé secrète reste sur l'ordinateur, dans `disk.key` (dossier de données WeKa,
lisible par vous seul). Elle sert à calculer la signature posée sur le disque.
- **Valide** : c'est le disque préparé ici ; il est suivi même monté ailleurs.
- **Pas encore signé** : il le sera à la prochaine sauvegarde.
- **Autre ordinateur** ou **incorrecte** : pas de nouvelle sauvegarde avant une
  nouvelle signature confirmée. La restauration reste possible.

La signature ne chiffre rien. Une copie intégrale du disque, avec le même
identifiant de volume, n'est pas distinguée de l'original. La commande `weka vault
sync` ne contrôle pas la signature.

### Versions locales
Toutes les modifications non ignorées par `.gitignore` sont enregistrées. Pour un
nouveau dépôt, `node_modules`, `.venv`, `venv`, `__pycache__` et `.pio` sont laissés
de côté. Les noms évoquant un secret (`.env`, `*.pem`…) demandent un accord ; le
contenu n'est pas analysé. Sans identité Git propre au dépôt, l'auteur est
« WeKa (local) ». Seule la branche courante est copiée sur le disque.

Avant chaque création, version ou copie Git, l'aperçu liste ce que `.gitignore` écarte,
avec le nombre et la taille : ces fichiers ne sont **pas** sauvegardés. En mode Snapshot,
il liste les liens symboliques et propose de les laisser de côté en un clic.

### Langue et mode
Par défaut, WeKa suit le PC : langue de la session et mode sombre ou clair. Une langue
autre que le français donne l'anglais. **Réglages** permet de fixer un autre choix.

## Parcours réel
1. **Projets → Ajouter** : choisir le mode Git, Snapshot ou Hybride. En Git/Hybride,
   WeKa propose de créer le dépôt s'il manque (mode Git) ; Snapshot accepte un dossier
   source existant sans Git. Configurer Kopia pour les deux modes avec snapshots.
   Voir le [guide Smart Storage](smart-storage.md). Le chemin
   est enregistré, pas déplacé. Un projet archivé au même chemin est réactivé avec
   son identifiant/historique. Renommer ne change pas sa source.
2. **Disques** : lire les volumes déjà montés. Créer un vault — dossier identifié
   contenant les versions — uniquement sur volume externe ou deuxième disque, accessible en écriture, et après
   aperçu/confirmation. Le nom doit être nouveau. Pas de formatage/montage/éjection.
3. **Vérifier** : changements de travail et HEAD courants ; les scans affichés sont
   des résultats datés, pas une surveillance continue. États inconnus conservateurs.
4. **Détail en mode Git** : diff des commits depuis la dernière version, changements de travail,
   fichiers suivis. Diff texte demandé au clic ; binaire/non UTF-8 ou trop grand
   signalé, pas de fusion automatique. Une comparaison impossible n'est pas un
   résultat vide supposé.
5. **Sauvegarder en mode Git** : commit existant seulement. Les fichiers modifiés/non suivis
   ne partent pas sur le disque : passer d'abord par « Enregistrer une version ». L'aperçu montre
   projets, SHA et cible, puis requiert confirmation. Le plan vaut deux minutes,
   n'est consommable qu'une fois et est revalidé côté Rust.
6. **Sauvegardes → Restaurer** : dossier neuf, parent existant, hors sources/vaults,
   avec aperçu et confirmation ; jamais un écrasement du workspace.
7. **Retirer de la liste** : archivage seulement, aucun fichier/version/
   manifest supprimé. Historique consultable et source réactivable par Ajouter.

Le choix du vault détermine les badges de correspondance du dashboard. Une
version vérifiée est une preuve enregistrée, pas une surveillance instantanée de
l'intégrité ou une garantie de présence future du disque. Les erreurs/états
partiels ne sont pas annoncés comme sauvegarde complète.

Pour un catalogue reconstruit au schéma 3, consulter le
[guide de récupération Linux](recovery-linux.md) : projets archivés, sources non
liées possibles et index d'origine absent. La récupération reste une commande CLI,
pas un assistant graphique. Le badge de version historique n'explique pas à lui
seul toutes ces limites ; l'interface ne distingue pas encore le marqueur `recovered`.

## Accessibilité vérifiée et limites

Le premier lien au clavier permet d'aller au contenu principal, en FR/EN. Les
dialogues de création rendent le focus au bouton d'ouverture après Échap. La
recette Chrome contrôle six écrans en deux langues à 480/683 px, ainsi que dix
cas taille/thème et les contrastes des principaux tokens. Ces contrôles ne sont
pas une certification : lecteur d'écran, zoom navigateur/natif 200 %, tous les
états de panne et tous les contrastes restent à vérifier. 683 px est un modèle
de réagencement à demi-largeur, pas une mesure de zoom natif.

## Traitements, arrêt et limites
- Une tâche lourde par fenêtre, hors thread de rendu ; verrous du vault conservés
  entre CLI et desktop. La fermeture est refusée tant qu'une requête native est
  en cours. Un arrêt de lot prend effet **entre projets**, pas instantanément au
  milieu d'un processus Git. La fermeture forcée/coupure n'est pas qualifiée.
- Annulation d'aperçu sans backup testée. L'arrêt réel d'un lot en plein transfert,
  toute interruption d'écriture/USB et la reprise après crash restent à qualifier.
- Seuil de départ 16 Mio, pas prédiction du transfert ; les lectures Git rapides
  sont bornées à 20 s. Copie, vérification et restauration : 2 minutes, plus le temps
  qu'il faut à 512 Kio/s. Kopia : 70 minutes au plus. Au-delà, WeKa arrête Git et tous
  les programmes qu'il a lancés (Linux) ; un test vérifie qu'aucun ne reste actif.
- 1000 projets/vaults maximum, lots jusqu'à 100. UI : 100 premiers éléments par
  liste ; aperçu backend : 1000 chemins, scans conservés en mémoire pour 64 projets,
  jusqu'à 500 changements et poids de chemins borné par scan. Totaux séparés de
  l'échantillon, jamais utilisés pour autoriser une écriture.
- Les modifications sont réconciliées au prochain scan explicite. Toute décision
  d'écriture utilise une lecture fraîche, pas le cache de vue.
- Pas de réglage de rétention/prune, d'agent actif, de commit sans confirmation, de
  notification OS/tray ou de sauvegarde des fichiers ignorés/non suivis par Git.
- Git LFS, gitlinks/submodules et filtres exécutables non qualifiés sont refusés.
  Le chiffrement Kopia ne chiffre pas les dépôts Git ou tous les manifests.
- Un texte de licence transitive manque dans son paquet/source disponible ; revue
  nécessaire avant redistribution. Notices accessibles dans Paramètres.

## Preuves locales reproductibles (fixtures seulement)
```sh
npm --prefix apps/desktop run lint
npm --prefix apps/desktop test
cargo test --workspace --locked --offline
cargo build -p weka-desktop --features fixture-harness --bin weka-desktop-fixture --locked --offline
python3 -B scripts/test_desktop.py
python3 -B scripts/smoke_desktop_native.py
python3 -B scripts/check_desktop_security.py
```
La recette navigateur réutilise Chrome et Playwright déjà présents sur ce poste,
en contexte isolé, sandbox demandée, sans profil personnel. Son transport HTTP
127.0.0.1 authentifié est injecté uniquement par le test vers le vrai service Rust ;
il n'est pas dans le bundle de production. Les processus sont arrêtés en finally.
La sonde native lance uniquement WeKa avec HOME/XDG/catalogue/WebView isolés,
observe la vraie commande snapshot puis quitte ; pas un E2E natif de tous les écrans.

Les étapes Git ci-dessus restent valables ; Snapshot/Hybride suivent le guide dédié.
Voir [bilan actuel](../releases/v0.4.0.md), [bilan Smart Storage](../releases/v0.3.0.md), [rapport Desktop initial](../releases/v0.2.0.md), [captures v0.2.0](../design-system/v0.2.0.md) et
[explication visuelle](../architecture/foundation.html). Pas d'accord pour des
sauvegardes de projets/disques réels déduit de ces recettes.
