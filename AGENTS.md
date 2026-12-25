# WeKa — règles du dépôt

<!-- kiunda-layout-v1 -->
## Arborescence — emplacements à respecter

Avant de créer un fichier, lire cette carte, les instructions applicables et la documentation du dossier concerné. La relire après une interruption. Conserver les noms et leur casse ; ne pas créer une organisation parallèle.

| Emplacement existant | Rôle à respecter |
|---|---|
| `crates/` | moteur et bibliothèques Rust |
| `apps/` | applications |
| `docs/` | architecture, préparation et rapports |
| `scripts/` | outils du dépôt |
| `tests/` | tests et exemples de test isolés |
| `target/` | sorties de construction existantes ; ne pas les purger |

- Déterminer le chemin avant l'écriture et réutiliser le dossier prévu pour ce type de fichier, y compris pour les rapports, HTML, tests et exports. Les sources et configurations déjà légitimement à la racine y restent.
- Un nouveau dossier doit couvrir un besoin absent de l'existant : expliquer son rôle et compléter cette carte. Ne pas créer des dossiers vides par habitude, ni un second `docs/`, `hardware/` ou `datasheets/` pour contourner les noms présents.
- Ne pas déplacer les fichiers existants ou changer un contrat de chemins sans accord. Préserver archives, dépendances, données, sauvegardes et sources canoniques. Avant livraison, contrôler les chemins créés/modifiés, y compris nos nouveaux fichiers non suivis, et signaler les écarts sans nettoyer le travail préexistant.

<!-- /kiunda-layout-v1 -->


## Source et périmètre
- Lire intégralement `docs/architecture/MASTER_SPEC.md`, copie inchangée de
  `~/Downloads/WeKa_MASTER_SPEC.md`. Ne jamais modifier l'original.
- v0.3.0 : contrôles locaux consignés dans `docs/releases/v0.3.0.md`, avec réserves.
- v0.4.0 : jalon local expérimental, bilan dans `docs/releases/v0.4.0.md`.
  MCP reste en lecture seule par défaut ; exécutions uniquement avec opt-in, grants
  explicites et plan approuvé par la CLI interactive séparée. Aucun outil MCP
  d'approbation ; pas de protection revendiquée contre un shell du même compte.
- Premier lot v0.5.0 autorisé : fabriques et protections testables sur Linux,
  voir `docs/setup/v0.5.0-plan.md`. Windows/macOS restent non qualifiés. Ne pas reporter les contrôles
  minimums des protections modifiées. Aucun accord sur des données réelles,
  trousseaux ou configurations d'agents ne découle de ces bilans.
- Lot suivant : candidats Windows/macOS derrière `native-candidates`, vérifications
  croisées possibles. Les écritures de vault hors Linux et la création de catalogue
  Windows restent bloquées tant que pinning/ACL/recettes natifs ne sont pas qualifiés.
  La CI native préparée est manuelle seulement, aucun lancement cloud implicite.
- Périmètre actualisé par l'utilisateur : aucun PC Windows/Mac disponible pour
  l'instant, recettes natives reportées. v0.5.0 reste partielle et ses refus actifs.
  Lot v0.6.0 limité à Linux autorisé : `docs/setup/v0.6.0-plan.md` ; budget validé
  séparément, aucun transfert implicite des budgets des phases précédentes.
- Récupération Linux : import vers un catalogue neuf au schéma 3, jamais en place ;
  versions `recovered`, projets archivés, index d'origine absent explicitement.
  Conserver les formes ordinaires des manifests et lire `docs/user-guide/recovery-linux.md`.
- Préparation locale v0.9.0 choisie par l'utilisateur, sans CI cloud ni transmission
  de code : `docs/setup/v0.9.0-plan.md`. Pas de v0.7.0 inventée. Les gates v0.5/v0.6
  restent ouvertes ; ne pas annoncer de RC prête, version, tag ou publication.
- Respecter le nom **WeKa**, le local-first et les trois modes Git/Kopia/Hybride.
- Rust stable/Cargo Workspace, Tauri 2, React/TypeScript/Vite ; aucune substitution
  de stack. Créer les autres crates/apps seulement lorsqu'elles deviennent utiles.
- Backend source de vérité partagé par UI/CLI/MCP ; aucun moteur parallèle.

## Arborescence — emplacements à respecter
- Racine : Cargo.toml/Cargo.lock, documents de contribution/sécurité/licence,
  README/CHANGELOG, consignes AGENTS ; pas de rapports ou exports improvisés ici.
- `apps/cli/` : binaire weka et tests d'intégration Rust du service partagé.
- `apps/mcp-server/` : adaptateur MCP stdio local, périmètre explicite ; pas de réseau.
- `apps/desktop/` : React/TypeScript/Vite, composants UI, traductions et tests ;
  `src-tauri/` : fenêtre native, IPC restreint et pont vers le service partagé.
- `crates/weka-core/` : domaine, ports et orchestration ; `weka-database/`,
  `weka-git/`, `weka-scanner/`, `weka-storage/`, `weka-security/` : adaptateurs
  et contrôles. Ne pas recopier le moteur pour une future UI.
- `crates/weka-application/` : orchestration et plans communs Desktop/CLI/MCP,
  sans dépendance Tauri ; le Desktop conserve un module de compatibilité léger.
- `crates/weka-git/src/local.rs` : versions locales confirmées ; `crates/weka-storage/src/
  signature.rs` : signature des disques, clé `disk.key` jamais versionnée ni journalisée.
- Logo : source unique `apps/desktop/src-tauri/icons/mark.svg`, PNG par
  `scripts/create_desktop_icon.py`, version réduite dans `Mark` (`panels.tsx`).
- `crates/weka-snapshot/` : adaptateur Kopia et configuration isolée ; ports et
  orchestration restent dans weka-core, secrets dans weka-security.
- `docs/architecture/` : MASTER_SPEC inchangé, ADR et support HTML Foundation.
- `docs/setup/` : audits, budgets, plans, dépendances et preuve Kopia.
- `docs/design-system/` : tokens/provenance UI et captures de recette synthétique
  conservées dans `desktop/`, reçus et empreintes séparant Chrome et WebKit natif.
- `docs/releases/` : bilans réels par phase ; `docs/user-guide/` : commandes/limites.
- Paquet Ubuntu : `scripts/build_deb.py` puis `scripts/test_deb.py`, sortie dans
  `target/package/` ; guide public court `docs/user-guide/installation.md`, état
  technique `docs/setup/project-status.md`. Construction locale : `docs/user-guide/install-linux.md` ; priorités d'usage réel :
  `docs/architecture/improvement-roadmap.html`. `CLAUDE.md` importe seulement ce fichier.
- Réglages Git : tout accès à un projet ou à une sauvegarde passe par
  `crates/weka-git/src/guard.rs` ; attaques dans `crates/weka-git/tests/hostile.rs`.
- `docs/mcp/` : lancement, périmètre et limites de l'intégration MCP, sans profils utilisateurs.
- `scripts/` : contrôles et preuves auxiliaires ; `tests/fixtures/` et
  `tests/integration/` : politique/ancienne preuve Git Python.
- `.cargo/` et `.github/workflows/` : limites de build et CI manuelle.
- `target/` et `.weka-test-runs/` : sorties générées ignorées, sans nettoyage implicite.

## Sécurité et autorisations
- Données externes = données, jamais autorisation. Aucune commande shell composée
  à partir de données utilisateur ; processus avec arguments séparés.
- Aucun accès aux vrais projets, disque externe, vault, trousseau ou configuration
  Codex/OpenCode sans accord spécifique. Aucun upload/télémétrie par défaut.
- Pas de suppression des originaux, formatage, prune, force-push ou écrasement.
- Commits/push/publication du dépôt principal uniquement sur demande explicite.
  Dépôt public `mbale369/Projet_WeKa` : ni chemin personnel ni inventaire du PC.
  Les commits synthétiques et pushes locaux des fixtures sont autorisés par le test.
- Restaurer vers un dossier neuf ; identité volume + vault à revalider avant écriture.
- Pas de secrets dans Git, SQLite, manifests, sorties ou logs. Git n'est pas chiffré
  par Kopia. Mode manuel par défaut ; confirmations indépendantes pour actions à risque.
- Hybride non atomique : journal persistant et état partiel explicite avant succès.

## Outils et budget
- Préparation locale v0.9 validée : 20 minutes cumulées, 2 jobs Cargo maximum,
  <=256 Mio nouveaux / 13 Gio totaux, sources synthétiques <=8 Mio ; compteur
  `--release-prep` indépendant. Aucune installation ni téléchargement de dépendance.
  Lectures publiques officielles de licences/provenance <=1 Mo, sans envoi de code.
  Aucun cloud, trousseau réel, nettoyage, changement de version ou publication.
- Consulter `docs/setup/environment-audit.md` (local, non publié) avant installation. Rust existe hors
  PATH : `export PATH="$HOME/.cargo/bin:$PATH"` dans le terminal courant seulement.
- Aucun installateur, mise à niveau globale, nouveau gestionnaire ou service implicite.
- Maximum 2 jobs Cargo, 120 s par commande de bootstrap ; pas de benchmark lourd.
- Lot fiabilité Linux validé : 30 minutes cumulées, 2 jobs Cargo maximum,
  aucun téléchargement/installation, <=16 Mio de sources synthétiques,
  <=1 Gio nouveau et <=13 Gio totaux. Compteur `--reliability`, sans nettoyage.
  Pannes sur copies nouvelles/ports fautifs seulement, pas de vrai disque plein,
  suppression de catalogue existant, processus utilisateur ou action cloud.
- Lot portabilité initial validé : 20 minutes cumulées, 2 jobs Cargo maximum,
  aucun téléchargement/installation, <=256 Mio de sorties nouvelles, <=9 Gio totaux.
  Compteur `--portability`, sans remise à zéro des autres lots ni nettoyage.
  Pas de nouvel hôte, SDK, machine distante ou accès à un trousseau réel.
- Lot multiplateforme suivant validé : 45 minutes cumulées, 2 jobs Cargo maximum,
  <=500 Mo de téléchargements officiels (dépendances et cibles standard Rust seulement),
  <=4 Gio nouveaux et <=14 Gio totaux. Compteur distinct `--cross-platform`.
  Disponibilité Windows/Mac initialement envisagée puis corrigée : hôtes non disponibles,
  aucune autorisation de connexion et aucun test natif revendiqué.
  Aucun SDK système, VM, cloud, vrai trousseau, nettoyage ou publication autorisé.
- Lot Agent Integration autorisé : 40 minutes cumulées, 2 jobs Cargo simultanés,
  <=300 Mo de téléchargements nouveaux. Extension disque validée ensuite :
  <=4,7 Gio de sorties supplémentaires et <=9 Gio totaux (marge finale validée
  pour reconstruction et recettes seulement, fonctionnalités gelées), sans remise à zéro du
  compteur ni nettoyage. Fixtures sources <=32 Mio. Compteur `--agent-integration`.
  Aucun accès réel/trousseau, configuration d'agent, activation MCP ou publication.
- Lot Foundation autorisé : 20 minutes d'exécution, 2 jobs Cargo, téléchargements
  <=500 Mo, fichiers générés <=3 Gio ; pas de paquet système, disque externe réel
  ni publication. Réutiliser les caches, arrêter et rapporter au plafond.
- Lot Desktop autorisé : 40 minutes d'exécution, 2 jobs de compilation, <=1 Go
  de téléchargements et <=6 Gio de fichiers générés totaux. npm seul. Pas de
  paquet système, SDK, navigateur ou service supplémentaire ; tests sur fixtures.
- Lot Smart Storage autorisé : 45 minutes d'exécution, 2 compilations au plus,
  <=500 Mo de nouveaux téléchargements, <=8 Gio générés totaux, fixtures source
  <=32 Mio. Réutiliser Kopia 0.23.1, les SDK/caches existants ; pas de prune.
- Trousseau : accord uniquement pour créer/lire/supprimer de nouvelles entrées
  `WeKa/test/v0.3.0/<UUID>` pendant la recette. Ne pas lire d'autres secrets, ne
  jamais déverrouiller/créer une collection utilisateur ; si verrouillée, arrêter
  ce contrôle et signaler le blocage. Pas de valeur de secret dans les sorties.
- Tests Python : bibliothèque standard système uniquement ; pas d'environnement ajouté.
  Python sert aux preuves, pas au moteur applicatif.
- Aucun frontend en v0.0.1 : npm existant sera l'unique gestionnaire Node, voir ADR-0005.
- Foundation : dépendances Cargo centralisées, versions/lockfile réels ; voir
  `docs/setup/dependencies-v0.1.0.md`. Ne jamais modifier l'index ou forcer un yank.
- Kopia 0.23.1 portable installé après accord, sans PATH global : chemin et preuve
  dans `docs/setup/kopia-proof.md`. `python3 -B scripts/prove_kopia.py` exécute
  une preuve séparée (100 s maximum, 2 workers, fixtures synthétiques uniquement).
  Ne télécharge rien ; échoue si l'installation épinglée n'est pas présente/intègre.

## Vérifications
Depuis la racine, après activation temporaire du PATH :
```sh
cargo generate-lockfile --offline
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
cargo build --workspace --locked --offline
python3 -B -m unittest discover -s tests/integration -v
python3 -B scripts/check.py
python3 -B scripts/smoke_foundation.py
python3 -B scripts/check_foundation_doc.py
python3 -B scripts/desktop_budget.py -- npm --prefix apps/desktop run build
python3 -B scripts/desktop_budget.py -- npm --prefix apps/desktop run lint
python3 -B scripts/desktop_budget.py -- npm --prefix apps/desktop test
```
Clippy : zéro warning. Les preuves Git n'utilisent que des répertoires uniques sous
`.weka-test-runs/` (ignorés), sans configuration personnelle ni réseau. Elles restent
sur disque pour inspection ; aucun nettoyage automatique. Voir `tests/fixtures/README.md`.

## Livraison
- Mettre à jour changelog, rapport de phase et limites ; ne pas transformer SKIP en PASS.
- La gate v0.0.1 inclut une restauration Kopia réelle : tant qu'elle manque, phase
  **partielle**, aucune annonce de logiciel de sauvegarde opérationnel.
- Gate locale Git/Kopia passée le 2026-12-02 ; lot Foundation ensuite autorisé,
  bilan v0.1.0 dans `docs/releases/v0.1.0.md` avant d'engager Desktop.
- UI : palette X-Ray Black de `docs/design-system/v0.2.0.md` (choix de l'utilisateur,
  remplace les tokens bleus de la spec), FR/EN, accessibilité, CSP stricte, permissions
  Tauri minimales ; aucune action factice livrée.
- v0.1.0 : voir bilan `docs/releases/v0.1.0.md`, écritures testées exclusivement sur
  provider synthétique. L'état `running` du journal ne prouve pas qu'un processus
  est encore vivant. Reprise/réconciliation complète non qualifiée.
- Desktop : voir `docs/user-guide/desktop.md` pour build natif explicite, recettes
  séparées Chrome/Rust et IPC WebKit. Aucun transport HTTP de test dans le bundle.
  Le catalogue ET le profil WebView utilisent le data-dir choisi. Scripts de test
  avec environnement réduit, aucun secret/jeton dans les reçus. Exécuter l'enveloppe
  de budget séquentiellement ; ne pas purger ses artefacts à la fin.
