# WeKa — Master specification & implementation roadmap

**Statut :** spécification initiale, à versionner • **Licence proposée :** Apache-2.0 • **Cibles :** Ubuntu Linux, Windows, macOS • **Approche :** local-first, open source, hors ligne pour toutes les fonctions essentielles.

> Instructions destinées à Codex et OpenCode. Ce document est la source de vérité initiale. Ne pas prétendre qu'une fonctionnalité est opérationnelle avant de l'avoir testée. WeKa est le nom retenu, avec W et K majuscules, e et a minuscules. Le mot swahili *weka* évoque l'action de mettre, placer ou garder. Slogan proposé : **Every version matters.**

## 1. Mission et périmètre

Créer un logiciel desktop de gestion de versions et de sauvegarde locale pour les projets d'ingénierie, de programmation, de CAO, de PCB, de modélisation 3D, de vidéo et de simulation. Le disque externe est un support de stockage, pas un simple miroir. L'utilisateur garde ses fichiers de travail sur son ordinateur, sélectionne ses projets, branche un disque reconnu, visualise les différences, puis sauvegarde en un clic. Les anciennes versions restent restaurables. Aucun serveur, compte GitHub, abonnement ou API payante obligatoire. L'utilisation d'un agent IA externe peut toutefois nécessiter Internet et un abonnement distinct.

Trois modes par projet : **Git** (code et fichiers textuels), **Snapshot** (Kopia), **Hybride** (commit Git et snapshot Kopia liés dans une version WeKa). Les snapshots ne sont pas des branches Git : ne jamais promettre un diff textuel ou une fusion automatique des fichiers binaires.

## 2. Instructions impératives à l'agent avant toute installation

1. Identifier OS, architecture, distribution, shell, gestionnaires de paquets, RAM, espace disponible, répertoire courant et permissions. Travailler dans le dossier choisi par l'utilisateur ; ne pas modifier d'autres projets.
2. Inventorier les outils **avant toute installation** : PATH (`command -v`, `type -a`, `Get-Command -All`, `where.exe`), gestionnaires système (apt/dpkg, snap, flatpak, winget, choco, scoop, brew selon OS), rustup/cargo, nvm/fnm/volta, gestionnaires Node, environnements Python et répertoires usuels (`~/.cargo/bin`, `~/.local/bin`, `/usr/local/bin`, `/opt`, Program Files, AppData, Homebrew). Examiner aussi les configurations de développement pertinentes, sans lire ni exposer des secrets. Rechercher au-delà du PATH dans les emplacements d'installation accessibles et raisonnables, sans scanner aveuglément tout le disque, les espaces privés ou les montages externes. Signaler les zones non accessibles : une recherche absolue de toute la machine n'est pas garantie.
3. Vérifier les versions réelles et compatibilités : rustc/cargo/rustup, git, node, npm/pnpm, Python si nécessaire, Kopia, compilateurs et dépendances natives Tauri. Réutiliser les installations valides ; si l'outil est présent hors PATH, proposer une configuration non destructive. Ne pas réinstaller un outil simplement parce qu'il n'est pas sur le PATH.
4. Écrire `docs/setup/environment-audit.md` avec outil, chemin, version, provenance, état (réutilisé/manquant/incompatible), action proposée. Ne pas y inclure de jetons, mots de passe ou chemins sensibles inutiles. Avant toute installation privilégiée, mise à niveau globale ou modification du PATH global, présenter la commande et obtenir l'autorisation appropriée. N'installer que les dépendances manquantes, via sources officielles, avec versions compatibles vérifiées. Aucun script distant exécuté aveuglément. Ne pas désinstaller les versions existantes.
5. Consulter les documentations officielles actuelles, vérifier les licences et versions minimales ; créer les lockfiles Cargo et pnpm. Préférer le gestionnaire Node déjà présent s'il est compatible ; documenter un seul gestionnaire pour le dépôt. Ne pas multiplier les environnements Python ; Python reste facultatif.
6. Si un dépôt existe, inspecter `git status`, fichiers et conventions avant modification. Ne pas écraser du travail existant. Créer `AGENTS.md`, plan de phase, critères d'acceptation, puis développer par petites unités testées. Ne jamais lancer de sauvegarde sur les vrais projets sans accord ; utiliser des fixtures et un dépôt de test.

## 3. Stack technique retenue

| Couche | Technologie | Justification |
|---|---|---|
| Backend | Rust stable, Cargo Workspace | Performance, sécurité mémoire, code partagé |
| Desktop | Tauri 2 | WebView système, commandes Rust, distribution native |
| Frontend | React, TypeScript, Vite | UI typée, composants et compilation rapide |
| Design | Tailwind CSS, shadcn/ui, Lucide | Système visuel cohérent, accessible, responsive |
| État UI | Zustand | État local léger ; backend source de vérité |
| Base locale | SQLite, rusqlite | Catalogue, historique, transactions, migrations |
| Async | Tokio | Orchestration des tâches et processus |
| Sérialisation | Serde / serde_json | Contrats structurés CLI/MCP/UI |
| Logs | tracing / tracing-subscriber | Diagnostic structuré, redaction de secrets |
| Versioning | Git CLI | Interopérabilité standard, dépôts bare externes |
| Snapshots | **Kopia CLI** | Déduplication par blocs, compression, chiffrement, restauration |
| Abstraction | SnapshotEngine / GitEngine / DriveProvider | Éviter le couplage, futurs adaptateurs facultatifs |
| Scanner | notify + métadonnées + BLAKE3 si nécessaire | Surveillance et vérification ciblée |
| MCP | rmcp SDK Rust, stdio | Codex et OpenCode locaux |
| CLI | clap | Interface scriptable et testable |
| Linux | UDisks2 + zbus | Événements de montage D-Bus |
| Windows | API Windows via crate windows, notifications de volumes | Identité et montage natifs |
| macOS | Disk Arbitration via bindings maintenus | Événements de volumes et identité native |
| Secrets | Trousseau système (Secret Service / Credential Manager / Keychain), adaptateur Rust | Ne pas enregistrer les secrets en clair |
| Extensions | Python facultatif, processus isolés | Analyse avancée et outils scientifiques ultérieurs |
| Tests | cargo test, Vitest, Testing Library, tests E2E selon plateforme | Fiabilité et régression |

Kopia est le moteur retenu, pas Restic ni Rustic pour le MVP. Kopia est un projet open source Apache-2.0 ; vérifier la licence de la version distribuée. Restic, Borg ou Rustic peuvent devenir des adaptateurs ultérieurs, sans promesse de compatibilité de formats. Ne pas réimplémenter la cryptographie ou le format de dépôt Kopia. Utiliser les commandes et formats de sortie documentés de la version installée ; vérifier leurs capacités avant implémentation. Les bibliothèques listées sont des choix d'architecture, pas des versions déjà validées sur la machine.

## 4. Architecture

```mermaid
flowchart TD
    UI[Tauri Desktop / React] --> CORE[WeKa Core Rust]
    CLI[WeKa CLI] --> CORE
    MCP[WeKa MCP stdio] --> CORE
    CORE --> JOB[Job scheduler / locks / recovery]
    CORE --> DB[SQLite catalog]
    CORE --> SCAN[Scanner / DriveProvider]
    JOB --> GIT[Git CLI adapter]
    JOB --> KOPIA[Kopia CLI adapter]
    GIT --> DRIVE[External vault]
    KOPIA --> DRIVE
    DB --> MANIFEST[Recoverable version manifests]
    MANIFEST --> DRIVE
```

L'UI, la CLI et le MCP partagent les mêmes contrats métier. Pour le MVP, une bibliothèque Rust commune et un verrou interprocessus fiable par vault suffisent ; ne pas créer trois moteurs. Si des tâches en arrière-plan multi-clients deviennent nécessaires, introduire un service local unique avec IPC authentifié (socket Unix / named pipe), sans port réseau public. Les tâches lourdes n'exécutent jamais sur le thread UI. Annulation coopérative, progression en octets/fichiers si disponible, états explicites et reprise contrôlée. SQLite ne résout pas à lui seul les verrous sur le dépôt externe.

### 4.1 Structure du monorepo

```text
WeKa/
  apps/
    desktop/                 # React + src-tauri
    cli/                     # weka
    mcp-server/              # weka-mcp
  crates/
    weka-core/               # domaine, use cases, orchestration
    weka-git/                # adapter Git
    weka-snapshot/           # trait SnapshotEngine et adapter Kopia
    weka-scanner/            # scan, exclusions, fingerprints
    weka-storage/            # DriveProvider, vault, verrouillage
    weka-database/           # SQLite, migrations
    weka-security/           # secrets, permissions, safe paths
  plugins/                   # réservé, Python optionnel
  tests/fixtures/
  tests/integration/
  tests/benchmarks/
  docs/architecture/
  docs/setup/
  docs/design-system/
  docs/mcp/
  docs/user-guide/
  docs/releases/
  scripts/
  assets/
  .github/workflows/
  Cargo.toml
  Cargo.lock
  README.md
  AGENTS.md
  LICENSE
  NOTICE                     # si requis
  CHANGELOG.md
  CONTRIBUTING.md
  SECURITY.md
  .gitignore
  .editorconfig
```

Créer uniquement les modules utiles à la phase en cours ; pas de dizaines de fichiers vides ni de dépendances fictives. Séparer domaine, ports, adaptateurs, UI et tests. Utiliser des noms clairs et des commentaires expliquant les décisions non évidentes. Documenter les choix structurants par ADR.

## 5. Stockage et modèles de données

Disposition illustrative du disque, à créer uniquement après validation de son identité et de l'accord de l'utilisateur :

```text
WeKaVault/
  vault.json                 # version de format + identifiant aléatoire
  git/<project-id>.git/      # dépôts bare standard
  kopia/                     # dépôt Kopia filesystem, géré par Kopia
  manifests/<project-id>/    # métadonnées de versions récupérables
```

Catalogue SQLite interne : `projects`, `vaults`, `versions`, `jobs`, `settings`, `schema_migrations`. Identifiants UUID, timestamps UTC, chemins relatifs lorsque possible, `git_commit_id`, `kopia_snapshot_id`, état de validation et message de version. Migrations transactionnelles et sauvegarde avant migration. Manifests externes écrits atomiquement lorsque le filesystem le permet ; inclure schéma, identifiants, provenance et pointeurs nécessaires à la reconstruction du catalogue sur un autre PC. Ne pas stocker les secrets dans SQLite ou manifests. Les noms de chemins dans les manifests et dépôts Git ne sont pas forcément chiffrés : le chiffrement Kopia ne couvre pas automatiquement les dépôts Git. Documenter cette limite et proposer le chiffrement du volume par l'utilisateur si nécessaire.

### 5.1 Portabilité du disque

Ne jamais se fier seulement au nom du disque ou à une lettre de lecteur. Combiner UUID / identifiant de volume natif avec identifiant `vault.json`, chemin de montage et vérification d'accès. Détecter disque absent, changé, en lecture seule, espace insuffisant et montage remplacé. Ne jamais créer par erreur le vault sur le disque interne si le montage disparaît.

Tester ext4, NTFS et exFAT selon disponibilité et limitations. APFS pour macOS. Pour un disque partagé entre les trois OS, exFAT peut être pratique mais n'offre pas les mêmes garanties de permissions, liens, journalisation ou sensibilité à la casse. Ne pas imposer de reformatage. Valider les capacités réelles du système de fichiers, et bloquer les opérations non sûres. Ne pas promettre la restauration identique de toutes les métadonnées entre OS ; documenter les collisions de casse, noms réservés Windows, Unicode, longs chemins, symlinks et permissions. Éviter les écritures simultanées depuis plusieurs machines.

## 6. Git Engine

- Détecter dépôts existants, branche courante, état dirty, fichiers non suivis, remotes et submodules. Ne pas modifier le remote origin ; ajouter un remote `weka` uniquement après accord et contrôler sa cible à chaque push.
- Utiliser `git status --porcelain=v2 -z`, `git diff` et `git log` avec parsing fiable, arguments séparés sans shell. Gérer noms Unicode, espaces et nouvelles lignes. Respecter `.gitignore` et fichiers explicitement choisis.
- Initialiser un dépôt bare externe uniquement après validation ; pousser les branches sélectionnées et les tags selon politique explicite. Ne jamais force-push ni reset --hard automatiquement. Les commits locaux non poussés sont des états distincts de sauvegarde.
- Commit créé sur action explicite ou opt-in clairement documenté ; ne jamais stage automatiquement des secrets. Détecter conflits, detached HEAD, opérations Git en cours, Git LFS et submodules ; avertir si leurs objets ou dépôts ne sont pas inclus. Ne pas prétendre qu'un simple push sauvegarde les fichiers non suivis ou l'intégralité d'un projet.
- Restauration par clone/checkout dans un dossier de destination neuf par défaut ; ne pas écraser le workspace existant.

### Test isolé initial

Créer un dépôt fixture et un dépôt bare dans un répertoire temporaire. Configurer une identité Git locale de test, committer deux versions, pousser vers le bare, cloner, comparer le contenu. Exécuter uniquement sur les fixtures. Répéter sur un volume externe de test autorisé. Si Git manque, suivre l'audit préalable.

## 7. Kopia Engine

Créer l'adaptateur `SnapshotEngine` : `initialize`, `connect`, `probe`, `create_snapshot`, `list_versions`, `diff`, `restore_to`, `verify_integrity`, `storage_stats`, `cancel`. Les signatures réelles sont typées avec `Result`, IDs, contexte et erreurs structurées ; les capacités optionnelles sont annoncées explicitement.

Kopia CLI utilise un dépôt local filesystem, une configuration isolée par vault et une authentification sûre. Vérifier la syntaxe avec la documentation et `kopia --help` de la version installée, notamment création/connexion, snapshot create/list, comparaison si disponible, restauration et vérification. Ne jamais supposer que toutes les commandes offrent du JSON ; utiliser les interfaces structurées documentées quand disponibles, sinon un adaptateur testé ou une capacité non prise en charge. Les logs libres ne sont pas une API stable. Ne pas transmettre le mot de passe dans les arguments visibles des processus ; utiliser un mécanisme officiellement pris en charge et limiter sa portée. Prévoir export/récupération du secret par l'utilisateur, avec avertissement qu'un mot de passe perdu peut rendre les données irrécupérables.

Politique d'exclusion distincte de Git et configurable. Exemples à proposer, jamais imposer sans visibilité : `node_modules`, `target`, caches, fichiers temporaires. Les fichiers source et livrables volumineux utiles doivent rester inclus. En mode Snapshot, préciser la politique `.git` ; en mode Hybride, éviter les doubles copies inutiles, sauf choix explicite. Compression et déduplication gérées par Kopia. Mesurer le gain réel, sans promesse de ratio fixe.

La rétention initiale conserve toutes les versions. Pas de suppression, prune, maintenance destructive ou garbage collection manuelle via WeKa sans aperçu et autorisation explicite ; comprendre et documenter la maintenance native Kopia. Afficher stockage physique et logique séparément si mesurables. Prévoir contrôles périodiques et restauration d'échantillons ; un contrôle de métadonnées n'est pas une vérification exhaustive des données.

## 8. Mode hybride et cohérence

Une version WeKa associe commit Git, snapshot Kopia, manifest et résultat de vérification. Git et Kopia ne forment pas une transaction atomique. Utiliser un journal de tâches persistant et des états `planned`, `running`, `partial`, `verified`, `failed`, `cancelled`. Une opération partielle ne doit jamais apparaître comme sauvegarde complète. Sur reprise, identifier les artefacts déjà créés, vérifier puis reprendre sans dupliquer inutilement. Publier le manifest final après succès des opérations nécessaires.

Avant/après sauvegarde, vérifier que les fichiers n'ont pas changé ; si incohérence détectée, signaler et relancer après stabilisation. Pour les applications générant des fichiers en cours d'écriture, demander de les enregistrer/fermer ou documenter les limites ; ne pas garantir un snapshot atomique de tout le filesystem. Éviter que le dépôt cible, les logs ou les caches WeKa soient récursivement inclus dans la source.

## 9. Détection et workflow utilisateur

1. Enregistrer un projet et son mode, ses exclusions, son vault et sa politique de sauvegarde.
2. Détecter branchement/montage via `DriveProvider`, avec polling de secours borné et sans privilèges élevés.
3. Vérifier identité, disponibilité et espace. Scanner les différences vs dernière version vérifiée.
4. Présenter ajoutés/modifiés/supprimés, tailles estimées et avertissements ; les suppressions détectées ne suppriment jamais les originaux ni les versions anciennes.
5. Sauvegarder projet ou ensemble de projets, avec progression, annulation et verrouillage. Limiter la concurrence et la consommation CPU/RAM/I/O ; profil adapté aux anciens PC.
6. Vérifier les résultats, écrire le manifest et mettre à jour le catalogue ; notification seulement après succès réel.
7. Éjection sûre via système si possible, interdite pendant les écritures ; informer si l'OS ne permet pas l'action.

Mode manuel par défaut. Mode automatique opt-in par vault/projet, avec notification, conditions d'espace, délai de stabilisation et possibilité de désactiver. `notify` est une optimisation ; réconcilier avec un scan complet lors de reconnexion. Empreintes BLAKE3 uniquement si nécessaire ; ne pas lire intégralement des centaines de Go à chaque affichage. Diff binaire = changement de fichier, pas diff ligne par ligne.

## 10. Interface graphique — design system WeKa

Reprendre l'esprit exact des maquettes approuvées : bleu nuit, cartes sobres, typographie claire, icônes Lucide, densité maîtrisée, aucune surcharge visuelle. Wordmark **WeKa**, W et K majuscules ; ne pas écrire WEKA ou WKC dans l'identité graphique. Proposition de symbole : trois couches superposées représentant les versions, à dessiner en SVG original (pas de logo emprunté). Prévoir SVG, icônes d'application et variantes clair/sombre. Le logo final devra être validé par l'utilisateur.

| Token | Couleur | Usage |
|---|---|---|
| background | `#0b1220` | Fond principal |
| sidebar | `#111827` | Navigation |
| surface | `#1e293b` | Cartes et panneaux |
| surface-alt | `#162033` | Cartes statistiques |
| border | `#334155` | Séparateurs |
| accent | `#60a5fa` | Action principale |
| text-primary | `#f1f5f9` | Texte principal |
| text-muted | `#94a3b8` | Métadonnées |
| success | `#4ade80` | Version vérifiée |
| warning | `#fbbf24` | Modifications / attention |
| danger | `#f87171` | Erreurs |

Utiliser des variables CSS, un thème sombre par défaut, thème clair facultatif, respect du zoom et du DPI système. Contrastes WCAG AA, focus clavier visible, labels accessibles, ne jamais dépendre uniquement de la couleur. Animations discrètes et option reduced-motion. Typographie système ou police libre embarquée après vérification de licence. Pas de CDN obligatoire.

Fenêtre normale proposée 1100 × 750, mode compact 480 × 640 (pixels logiques, à adapter à l'écran), fenêtre redimensionnable, sidebar rétractable et transformée en navigation compacte sur petites largeurs. Tester 480, 768, 1024, 1366 px et hauts DPI ; aucune action essentielle ne doit être masquée. Barre système et notifications selon capacités natives ; ne pas maintenir un service caché sans consentement. Préférences de langue FR/EN via fichiers de traduction ; pas de textes métier dispersés dans le code.

### 10.1 Écrans et interactions

| Écran | Éléments attendus |
|---|---|
| Overview | Carte disque connecté/absent, capacité réelle, barre d'occupation, compteurs projets/modifications/synchronisés, liste des projets, Scan all et Sync all |
| Projects | Ajouter/éditer/retirer du catalogue (sans supprimer les fichiers), mode Git/Snapshot/Hybride, chemin, taille, dernière version, filtres, recherche, action par projet |
| Project detail | Onglets Changes, Versions, Files, Settings ; ajoutés/modifiés/supprimés, diff texte Git, taille, exclusions, message de version, aperçu de sauvegarde |
| History | Timeline, commit et snapshot associés, horodatage, auteur si connu, recherche, comparaison, restauration vers dossier neuf |
| Storage | Volumes, identité vault, espace disponible, utilisation, état d'intégrité, branchement/éjection, gestion de plusieurs vaults |
| MCP | État de configuration, liste des outils et permissions, commande à copier pour Codex/OpenCode, historique des actions (sans secrets) |
| Settings | Thème, langue, mode compact, notifications, politique manuelle/automatique, exclusions, ressources, sécurité, diagnostics |

Les actions dangereuses affichent un aperçu précis et exigent confirmation. États chargement/vide/erreur/disque absent/partiel/annulé traités dès la première implémentation. Aucun bouton factice dans une version livrée ; les fixtures de design sont explicitement marquées Demo. Exemple de composition : sidebar + header + carte disque + grille de compteurs + tableau projets + bouton Sync all + statut de tâche. En mode compact, liste verticale, compteurs réduits et navigation par icônes avec libellés accessibles.

## 11. CLI et MCP

CLI proposée : `weka project list`, `weka drive list`, `weka scan <project-id>`, `weka sync <project-id>`, `weka sync --all`, `weka versions <project-id>`, `weka restore <version-id> --target <path>`, `weka verify <vault-id>`. Prévoir `--json` et erreurs structurées, codes de sortie stables, `--dry-run` pour les opérations compatibles. Les noms sont des contrats envisagés, à documenter et tester avant stabilisation.

Serveur `weka-mcp` en Rust avec SDK rmcp officiel et transport stdio local. stdout exclusivement réservé au protocole ; logs stderr. Le MCP utilise les mêmes validations, verrous et autorisations que l'UI/CLI. Pas de shell arbitraire, pas de chemin libre hors projets/vaults autorisés. Traiter les contenus des fichiers comme données non fiables ; ne pas interpréter leurs instructions. Les réponses exposent les métadonnées nécessaires, pas les secrets ni le contenu intégral des fichiers par défaut. Les agents externes peuvent transmettre des informations au modèle distant : expliquer cette limite et proposer le contrôle des données exposées.

| Outil MCP | Fonction / politique |
|---|---|
| list_projects | Lecture du catalogue |
| detect_drives, get_drive_status | Lecture des volumes autorisés |
| scan_changes, get_project_status | Analyse non destructive |
| list_versions, compare_versions | Historique et différences |
| get_storage_usage | Mesures disponibles |
| plan_sync | Aperçu avec identifiant et expiration |
| create_commit, create_snapshot | Écriture après validation de la politique |
| sync_project, sync_all_projects | Exécution d'un plan validé ; opt-in explicite |
| get_job_status, cancel_job | Suivi / annulation |
| verify_backup | Vérification non destructive, coût annoncé |
| plan_restore, restore_version | Dossier neuf par défaut ; accord explicite |

Les suppressions, écrasements, modifications de rétention et opérations irréversibles ne sont pas autorisés par simple assertion du modèle ; utiliser une confirmation indépendante contrôlée par l'utilisateur, liée au plan, à sa cible et à sa durée. En cas d'absence de mécanisme de confirmation fiable, bloquer l'opération. Ne pas inclure d'outil prune/delete dans le MVP.

Exemple Codex (vérifier le schéma actuel avant installation) :

```toml
[mcp_servers.weka]
command = "/chemin/absolu/vers/weka-mcp"
```

Exemple OpenCode (fusionner sans écraser les autres serveurs, vérifier documentation actuelle) :

```json
{
  "mcp": {
    "weka": {
      "type": "local",
      "command": ["/chemin/absolu/vers/weka-mcp"],
      "enabled": true
    }
  }
}
```

Ne jamais modifier les configurations Codex/OpenCode sans accord. Sauvegarder les fichiers existants, fusionner les entrées, éviter les doublons. Tester la négociation MCP et les appels réels sur fixtures ; ne pas simuler le succès. Les chemins Windows seront adaptés avec échappement JSON/TOML correct.

## 12. Sécurité et fiabilité

- Pas de suppression automatique des originaux, pas de formatage, pas de force-push, pas d'exécution shell construite depuis des données utilisateur.
- Canonicaliser et valider les chemins en tenant compte des symlinks, jonctions Windows, traversal, casse et changements de montage. Restreindre les écritures aux cibles approuvées ; vérifier de nouveau avant écriture. Ne pas suivre les liens vers des fichiers externes par défaut sans politique explicite.
- Tauri : permissions/capabilities minimales, CSP stricte, aucun accès shell générique depuis le frontend, aucun chargement de code distant. Backend seul responsable des accès disque.
- Secrets dans trousseaux ; redaction dans logs, rapports et sorties MCP. Pas de télémétrie ni d'upload par défaut. Pas de clé privée embarquée.
- Déconnexion USB, manque d'espace, corruption et interruption : enregistrer l'échec, préserver les anciennes versions, vérifier à la reconnexion, éviter toute réparation destructive automatique.
- Contrôler permissions et identité des binaires exécutés, provenance, version et compatibilité ; utiliser des arguments séparés. Ne pas enregistrer de variables sensibles dans les traces.
- Prévoir export de catalogue/manifests, procédure de récupération sans WeKa grâce à Git/Kopia, guide de récupération du secret et test sur un second ordinateur.
- Un seul disque externe ne constitue pas une garantie de pérennité : recommander une seconde copie indépendante et des tests réguliers de restauration. Ne pas effacer les originaux après une sauvegarde.

## 13. Roadmap et critères de sortie

Chaque phase commence par un plan court, des tests d'acceptation, puis implémentation. À la fin : code formaté, lint, tests, documentation, changelog, rapport des résultats réels et limites. Ne pas sauter les gates. Les versions sont indicatives et peuvent être ajustées avec validation utilisateur. Toutes les versions ciblent une architecture portable ; la disponibilité sur un OS n'est annoncée qu'après validation sur celui-ci.

| Version | Objectif et livrables | Critère de sortie |
|---|---|---|
| v0.0.1 — Bootstrap | Audit machine, ADR, monorepo minimal, licence, AGENTS.md, CI initiale, fixtures Git/Kopia | Audit sans doublons, compilation minimale, tests isolés documentés |
| v0.1.0 — Foundation | Rust core, SQLite, CLI, Git bare, Linux DriveProvider, journal de tâches, scan | Deux commits et restauration vérifiée, détection disque et échec sûr sans disque ; publication alpha possible |
| v0.2.0 — Desktop | Tauri + React, design WeKa, dashboard, projets, mode compact, navigation, Git fonctionnel | UI branchée au core, tailles d'écran validées, aucun bouton principal factice |
| v0.3.0 — Smart Storage | Kopia, snapshots, mode hybride, exclusions, historique, comparaison, restauration, manifests | Restauration binaire byte-for-byte, vérification, test interruption et état partiel |
| v0.4.0 — Agent Integration | MCP stdio, CLI JSON, plans/permissions, Codex/OpenCode, documentation | Appels réels sur fixtures, refus de chemins interdits, confirmations indépendantes |
| v0.5.0 — Cross-platform | DriveProvider Windows/macOS, trousseaux, chemins, notifications, builds natifs | Tests natifs sur Ubuntu, Windows et macOS ; install/désinstall propres, restauration portable testée |
| v0.6.0 — Reliability & Performance | Tests de panne, benchmark, reprise, vérification, récupération sur autre PC, durcissement | Tests de corruption, disque saturé, arrêt forcé et concurrence réussis ; rapport RAM/CPU/I/O |
| v0.9.0 — Release Candidate | Accessibilité, FR/EN, documentation, licences tierces, installateurs, revue de sécurité | Matrice OS/architecture explicite, checksums, procédures de restauration validées, aucun bug bloquant connu |
| v1.0.0 — Stable | Publication open source stable, artefacts, guide utilisateur et contributeur | Toutes les gates validées, limitations documentées, approbation de publication |

Pas de publication automatique sur un compte distant sans accord de l'utilisateur. Possibilité de version expérimentale open source dès v0.1.0 avec avertissement explicite et sans recommander son usage comme unique sauvegarde.

## 14. Tests, CI et performances

Approche test-driven pour la logique critique. Tests unitaires des modèles, parsers, chemins et politiques ; tests de contrat des adaptateurs ; intégration avec vrais Git/Kopia dans des dossiers temporaires ; tests UI ; E2E natifs. Utiliser des données synthétiques non sensibles : petits fichiers, fichiers binaires de tailles variées, caractères Unicode, espaces, fichiers vides, liens, collisions de casse. Ne pas générer des centaines de Go par défaut : benchmarks paramétrables, avec espace libre vérifié.

Matrice de pannes obligatoire : montage absent/remplacé, disque plein, lecture seule, interruption de processus, déconnexion en écriture (sur volume de test uniquement), fichier source modifié pendant le scan, état Git conflictuel, dépôt Kopia inaccessible, mauvais secret, corruption simulée d'une copie de fixture, deux clients simultanés, catalogue effacé puis reconstruction. Vérifier que les données originales et anciennes versions restent intactes. Tester restauration avec comparaison SHA-256/BLAKE3 des fixtures, pas seulement existence du fichier. Tester aussi désinstallation sans effacement du vault.

CI : `cargo fmt --check`, `cargo clippy` avec politique de warnings documentée, `cargo test --workspace`, typecheck TypeScript, lint, Vitest, build frontend, builds Tauri sur runners natifs Linux/Windows/macOS. Auditer les dépendances (cargo audit/deny et équivalent Node selon disponibilité), licences, lockfiles, SBOM pour les releases. Ne pas installer deux outils équivalents sans justification. CI locale utilisable sans GitHub ; GitHub Actions facultatif pour la publication.

Benchmarks : premier snapshot, snapshot après petite modification, restauration, temps de scan, espace réellement utilisé, RAM maximale, CPU et I/O. Inclure Blender/FreeCAD/vidéos uniquement avec fichiers autorisés ou fixtures. Mesurer sur machine cible modeste, limiter parallélisme et fournir mode économie de ressources. Pas de promesse de gain chiffré sans mesures.

## 15. Distribution multiplateforme et publication

- Ubuntu/Linux : `.deb` et AppImage si compatibles ; WebKitGTK et dépendances système Tauri à vérifier selon distribution. Tester au moins Ubuntu LTS cible, indiquer versions minimales.
- Windows : installateur MSI ou NSIS, WebView2, dépendances natives, x64 d'abord ; ARM64 selon disponibilité et tests. Ne pas demander des privilèges administrateur pour les opérations quotidiennes.
- macOS : `.app` / `.dmg`, Apple Silicon et Intel selon capacités de build/test. Signature et notarisation selon canal de distribution ; un compte développeur Apple ou certificat de signature peut impliquer un coût. Ne pas contourner les protections OS. Builds et tests natifs nécessaires ; compiler sur Ubuntu ne prouve pas la compatibilité macOS/Windows.
- Git et Kopia : choisir une stratégie documentée de détection des binaires système ou sidecars versionnés et isolés, avec checksums, notices et conformité aux licences. Ne pas réinstaller une copie globale si un binaire compatible existe. Git est GPL-2.0 et sa redistribution éventuelle exige le respect de ses obligations ; ne pas supposer que la licence Apache-2.0 du code WeKa couvre toutes les dépendances. Vérifier les licences et la séparation par processus avec une revue adaptée.
- Licence WeKa proposée : Apache-2.0 pour le code original, fichier LICENSE complet officiel, NOTICE si nécessaire. README, CONTRIBUTING, SECURITY, CHANGELOG, politique de confidentialité locale, guides de build et d'installation. Aucun secret, projet client ou fichier de test privé dans le dépôt public. Vérifier disponibilité du nom WeKa et des marques avant publication : il existe potentiellement des homonymes (notamment des logiciels WEKA), aucune validation juridique n'a été faite.
- Artefacts signés lorsque possible, checksums, provenance, notes de release ; mises à jour facultatives, jamais automatiques sans politique explicite. Migration versionnée du format vault et compatibilité documentée.

## 16. Documents officiels à consulter au moment de l'implémentation

- Rust : https://www.rust-lang.org/learn et https://doc.rust-lang.org/cargo/
- Tauri : https://v2.tauri.app/ (prérequis, sécurité, sidecars, distribution)
- React : https://react.dev/ ; TypeScript : https://www.typescriptlang.org/docs/ ; Vite : https://vite.dev/
- Tailwind : https://tailwindcss.com/docs ; shadcn/ui : https://ui.shadcn.com/ ; Lucide : https://lucide.dev/
- Git : https://git-scm.com/docs ; Kopia : https://kopia.io/docs/ et https://github.com/kopia/kopia
- MCP : https://modelcontextprotocol.io/ et https://github.com/modelcontextprotocol/rust-sdk
- UDisks2 : https://storaged.org/doc/udisks2-api/latest/ ; Windows : https://learn.microsoft.com/windows/win32/ ; Apple : https://developer.apple.com/documentation/diskarbitration
- Codex : https://developers.openai.com/codex/ ; OpenCode : https://opencode.ai/docs/

Ces références sont des points d'entrée, pas une certification des versions actuelles. Vérifier documentation, API et licences des versions effectivement retenues. Aucun besoin de clé API payante pour WeKa lui-même.

## 17. Première mission à exécuter maintenant

1. Lire cette spécification entièrement ; créer/mettre à jour AGENTS.md avec règles durables et référence à ce fichier. Conserver une copie dans `docs/architecture/MASTER_SPEC.md` sans altérer l'original.
2. Auditer la machine et le dossier cible selon section 2. Présenter l'inventaire, les dépendances manquantes et les décisions à valider. Ne pas installer en double.
3. Définir ADR initiaux (Git/Kopia, Tauri/Rust, MCP, portabilité et sécurité), plan v0.0.1 et tests. Initialiser le dépôt local et le workspace minimal si nécessaire, sans effacer ni écraser les fichiers présents.
4. Réaliser une preuve Git bare et une preuve Kopia locale sur fixtures autorisées, comprenant une restauration vérifiée. Si un outil manque ou une permission est bloquée, documenter le blocage et poursuivre les tâches indépendantes.
5. Exécuter les tests disponibles, produire `docs/releases/v0.0.1.md` avec commandes, résultats, limitations et prochaine phase. Ne pas déclarer les versions ultérieures réalisées. Demander validation avant de passer aux étapes présentant des choix nouveaux ou des opérations risquées.

### Définition de terminé (par phase)

Code propre, typé, formaté ; aucune donnée réelle sacrifiée ; tests exécutés et résultats reproductibles ; pas de dépendance inutile ; erreurs gérées ; documentation synchronisée ; aucun secret committé ; versions et limitations explicites. Les décisions non prévues doivent être documentées dans un ADR ou le rapport de phase. Ne pas inventer de tests, résultats ou compatibilités.

---
**WeKa — Every version matters.**
