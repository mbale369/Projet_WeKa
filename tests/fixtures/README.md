# Fixtures synthétiques seulement

`tests/integration/test_git_bare.py` génère texte UTF-8, espace et Unicode dans
les noms, nom contenant un saut de ligne (Linux), fichier vide et 64 Kio binaires.
Deux versions sont créées et restaurées dans deux dossiers neufs depuis un bare.
Les SHA-256 et l'ensemble exact des fichiers sont comparés ; la source est
revérifiée après restauration et le dépôt bare contrôlé par `git fsck --strict`.

Aucune entrée ne permet de cibler un projet ou un vault réel. Git utilise un
HOME/config/hooks isolés et une identité synthétique via `git -c`, sans changer
la config utilisateur. Aucun réseau : seul le protocole fichier est autorisé.
Les répertoires `.weka-test-runs/git-*` restent disponibles pour inspection,
sans suppression automatique. Ils ne contiennent aucune donnée utilisateur.

Kopia : `python3 -B scripts/prove_kopia.py`, exécution explicite séparée et sans
installation automatique. Nécessite le binaire portable 0.23.1 épinglé ; archive
et binaire vérifiés avant usage. Deux snapshots épinglés, JSON pour les IDs,
reconnexion cache/config neufs, restauration SHA-256 des deux versions, refus d'un
mauvais mot de passe sans changement du dépôt, `verify-files-percent=100`.
HOME/config/cache/logs isolés, maintenance automatique/actions/mises à jour
désactivées, aucun serveur ni ordonnanceur. Secret synthétique aléatoire en mémoire
seulement, via environnement enfant `KOPIA_PASSWORD`, jamais argument ni rapport.
Le dépôt conservé ne peut plus être rouvert avec son secret après fin du script :
les sources/restaurations et `result.json` expurgé restent inspectables. Pour
reproduire, recréer une fixture avec le script. Aucun projet réel n'est accepté.
Voir `docs/setup/kopia-proof.md` pour limites et échec initial conservé.

## Foundation v0.1.0
`apps/cli/tests/foundation.rs` injecte un provider de volumes synthétique au même
service Rust que la CLI, avec vrai Git, vrai SQLite et vrai verrou OS. Les dossiers
uniques foundation-* restent sous `.weka-test-runs/` ; le test les crée aussi sur
un checkout neuf sans dépendre d'une preuve Python antérieure.

Deux versions et restauration byte-for-byte, persistance, idempotence, refus de
source sale/confirmation absente, UUID remplacé/volume absent, readonly, espace
simulé, liens/traversal, échec de transaction SQLite, source changée en cours de
sauvegarde et LFS/gitlinks sont couverts. Un test helper `lock_child` ignoré en
exécution directe est lancé explicitement par le parent : il vérifie un refus
interprocessus réel, pas un test sauté considéré à tort comme réussi.

`scripts/smoke_foundation.py` teste la CLI et une sonde UDisks2 réelle en lecture
seule. Aucun mount/format/eject, aucun vault réel créé. Rapports JSON de fixture
expurgés : pas d'UUID ou chemin de volume natif exportés.

## Desktop v0.2.0
`apps/desktop/src-tauri/src/bridge/tests.rs` couvre le même pont que Tauri sans
ouvrir de fenêtre : plans/TTL/réutilisation, diff/restore réels, préférences,
archivage/réactivation et cache borné. Mode JSON ancien sans archived aussi testé.

L'exécutable `weka-desktop-fixture` requiert la feature explicite fixture-harness,
racine autorisée sous .weka-test-runs et provider synthétique. Aucun switch de
faux volume dans le binaire de production. `scripts/test_desktop.py` seede de
petits dépôts, sert les assets locaux, injecte via Playwright un transport de
recette authentifié vers ce vrai processus Rust, puis arrête tous ses processus.
Le bundle ne contient pas cette passerelle. Pas de profil navigateur personnel.

`scripts/smoke_desktop_native.py` est distinct : vraie fenêtre WebKit/Tauri sur
catalogue vide, HOME/XDG/WebView isolés, vrai snapshot IPC puis sortie. Il ne
qualifie pas toutes les écritures/tailles natives. Captures et reçus sélectionnés
dans docs/design-system/desktop, avec SHA-256 ; tous les cas restent synthétiques.
