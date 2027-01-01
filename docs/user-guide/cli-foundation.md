# CLI Foundation — Linux, v0.1.0

Cette version expérimentale n'est pas qualifiée pour une sauvegarde unique.
Elle sauvegarde un commit Git existant, pas l'ensemble des fichiers de travail.
Si des fichiers suivis ou non suivis ont changé, la synchronisation est refusée.
Git LFS, submodules, opérations Git en cours et filtres Git configurés sont refusés.
Snapshot/Hybride restent réservés à v0.3.0 : la preuve Kopia n'est pas encore
un adaptateur applicatif.

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --workspace --locked --offline
./target/debug/weka --help
./target/debug/weka --version
```
Le mode offline nécessite les archives récupérées avec l'accord de setup.
Pas de nouveau SDK ni de téléchargement automatique par la CLI.

| Commande | Effet |
|---|---|
| `weka project list` | Liste du catalogue local |
| `weka project add --name <nom> --path <absolu>` | Enregistre un dépôt existant et committé, sans modifier son remote |
| `weka drive list` | Lit les volumes montés UDisks2 ; ne monte/éjecte rien |
| `weka scan <project-id>` | Changements Git et tailles, `.gitignore` respecté |
| `weka vault init --mount <absolu> --name <nom> --confirm` | Crée un vault neuf sur volume externe déjà monté/identifié ; les garanties du disque sont essayées avant usage |
| `weka sync <project-id> --vault <vault-id> --dry-run` | Aperçu HEAD/changements/cible ; ce n'est pas un plan autorisé ou une garantie d'exécutabilité |
| `weka sync <project-id> --vault <vault-id> --confirm` | Sauvegarde HEAD dans le bare, vérifie et publie manifest/catalogue |
| `weka versions <project-id>` | Versions vérifiées du projet |
| `weka restore <version-id> --target <nouveau-absolu> --confirm` | Clone/checkout dans un dossier neuf, hors sources/vault |
| `weka jobs` | Dernier état durable ; running ne prouve pas un processus vivant |

`--json` et `--data-dir <absolu>` sont globaux. Sans data-dir : XDG_DATA_HOME/weka
ou HOME/.local/share/weka. Le répertoire/catalogue est créé localement si nécessaire
pour les commandes catalogue ; drive list n'en a pas besoin. Les liens symboliques
dans les chemins de données sont refusés avant création de sous-répertoires.

## Limites de contrat et sécurité
- Confirmation CLI destinée à l'utilisateur humain. Ce booléen n'est pas le
  mécanisme indépendant de confirmation requis par le futur MCP v0.4.0.
- Écritures sur volume réel non testées : recette/accord séparés nécessaires.
  Pas de bypass CLI « faux disque » ; tests par injection Rust du provider.
- Identité native + vault, montage, capacité et verrou contrôlés. Handles de
  dossiers Linux épinglés ; changements hostiles de chemins par le même UID/root
  non entièrement qualifiés comme frontière de sécurité.
- 16 Mio libres minimum : seuil initial, pas estimation garantie du transfert.
  Manque d'espace ultérieur => erreur/partiel, jamais purge des versions.
- Git : arguments séparés, pas de shell ; hooks/fsmonitor/maintenance et réseau
  désactivés. `/usr/bin/git` pour cette recette Linux. fsync demandé, coupure non testée.
- Changements relatifs à l'index/HEAD, pas encore un diff complet vs dernière
  sauvegarde. Pas d'ahead/behind, sync-all, notify ou sauvegarde de fichiers non suivis.
- Listes limitées à 1000 entrées sans pagination publique ; idempotence démontrée
  sur petites fixtures, pas qualifiée sur un grand historique.
- Une interruption peut laisser running, objets Git ou manifest sans validation
  du catalogue. Reprise/reconstruction complète à développer ; ne pas réparer,
  pruner ou supprimer automatiquement ces états.
- Erreurs métier JSON : `error.code`, message expurgé. Sorties : 0 succès,
  2 entrée/confirmation refusée, 3 disque absent/changé ou verrou occupé, 1 autres.
  Les erreurs de syntaxe clap restent textuelles sur stderr.

Pas d'UI ou publication dans ce lot. Voir [rapport](../releases/v0.1.0.md) et
[architecture pédagogique](../architecture/foundation.html).
