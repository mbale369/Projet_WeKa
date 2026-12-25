# WeKa MCP v0.4.0 — permissions et utilisation locale

MCP (Model Context Protocol) permet à un client d'agent de découvrir et d'appeler
les outils WeKa. Version locale expérimentale 0.4.0, non publiée. Lecture seule
par défaut ; exécution possible uniquement après opt-in de lancement et approbation
humaine séparée. Pas une qualification de sauvegarde en production.

## Disponible et testé

Serveur local `weka-mcp` lancé comme processus enfant, transport stdio : les entrées
et sorties standard portent les messages JSON-RPC, les diagnostics vont sur stderr.
Pas de port HTTP ni de service caché. Le mode de consultation n'accède ni aux
sources ni au trousseau ; le mode d'exécution réutilise les adaptateurs Git/Kopia
et leurs contrôles, après approbation. Aucun mot de passe n'est accepté par MCP.

| Outil | Arguments | Retour |
|---|---|---|
| `list_projects` | `offset`, `limit` facultatifs | Projets autorisés, sans chemins |
| `get_project_status` | `project_id` | État du catalogue ; source et intégrité non vérifiées |
| `list_versions` | `project_id`, `offset`, `limit` | Versions enregistrées, sans message ni index source |
| `get_job_status` | `job_id` | État enregistré, pas preuve qu'un processus tourne |

Avec `--enable-writes` et les grants nécessaires, huit outils supplémentaires :

| Outil | Arguments | Effet |
|---|---|---|
| `plan_sync` | `projects`, `vault_id`, `message` facultatif | Préparer et persister un aperçu, sans sauvegarde |
| `plan_restore` | `version_id`, `target` | Préparer une restauration dans une racine autorisée |
| `plan_verify` | `version_id` | Préparer une vérification de lecture potentiellement coûteuse |
| `get_plan_status` | `plan_id` | Lire état, expiration et résultat minimal du plan autorisé |
| `sync_project` | `plan_id` | Exécuter un plan approuvé portant sur un projet |
| `sync_all_projects` | `plan_id` | Exécuter le lot explicitement listé dans le plan, pas tout le catalogue |
| `restore_version` | `plan_id` | Restaurer le plan approuvé vers un dossier neuf |
| `verify_backup` | `plan_id` | Vérifier la version approuvée, Git et Kopia en Hybride |

Aucun outil d'approbation, shell, suppression, prune, création automatique de commit,
montage ou connexion de secret n'est exposé. Les scans/comparaisons à la demande,
notifications de volumes et annulation de processus ne sont pas des outils MCP de
ce jalon : ne pas les confondre avec les capacités du Desktop ou la feuille de route.

Pages de 1 à 100 éléments. La lecture des versions conserve la limite existante
du catalogue à 1000 résultats ; le retour annonce cette borne. Les champs inconnus
sont refusés. Les UUID doivent être canoniques, pas des chemins.

## Lancement explicite

Le catalogue doit déjà exister, dans un dossier absolu sans liens symboliques.
Le serveur refuse les schémas autres que 1 ou 2 ; il ne crée ni ne migre le catalogue
principal au démarrage. Les plans utilisent une base distincte `agent-plans.sqlite`
(format de coordination 2), créée seulement lors de leur préparation explicite.
Ne pas utiliser un catalogue réel sans avoir décidé quelles métadonnées sont exposées.

```sh
# Depuis le dépôt, après accord de compilation et avec les dépendances en cache :
python3 -B scripts/desktop_budget.py --agent-integration -- \
  ~/.cargo/bin/cargo build -p weka-mcp-server --locked --offline

# Commande à faire lancer par un client MCP, avec des valeurs choisies par vous :
target/debug/weka-mcp --data-dir /chemin/absolu/catalogue-weka \
  --allow-project 00000000-0000-4000-8000-000000000001
```

Le dossier contient `catalog.sqlite`. Répéter `--allow-project` pour chaque projet
autorisé, maximum 100. Sans cet argument, aucun projet n'est exposé. Le lancement
seul dans un terminal n'effectue pas une consultation : un client doit envoyer
la négociation MCP dans les dix secondes.

Cette commande n'enregistre rien dans Codex/OpenCode. Les recettes ont utilisé des
configurations isolées : appel réel de consultation via Codex app-server, négociation
et découverte d'outils via OpenCode. Aucun tour de modèle, login ou profil utilisateur
modifié. Une sauvegarde générée par un modèle dans OpenCode n'a pas été testée.
Les outils de cette session ne sont pas supposés identiques aux Apps Codex.

## Activer les demandes d'exécution et les approuver

Lancement à fournir au client, uniquement avec des identifiants choisis par vous :

```sh
target/debug/weka-mcp --data-dir /chemin/absolu/catalogue-weka \
  --allow-project PROJECT_UUID --allow-vault VAULT_UUID \
  --restore-root /chemin/absolu/restaurations --enable-writes
```

Les valeurs en majuscules sont des placeholders, pas des identifiants utilisables.
La racine de restauration doit déjà exister, sans lien symbolique. Les grants sont
fixés au lancement ; demander une nouvelle racine dans un appel ne donne aucun droit.
Un vault et au moins un projet sont obligatoires pour ce mode. La configuration
Kopia et la conservation indépendante de sa clé se font hors MCP, comme en v0.3.0.

1. L'agent demande `plan_sync`, `plan_restore` ou `plan_verify`. Il obtient un
   `plan_id`, une expiration et le statut `pending`. Aucun backup n'a lieu. Préparer
   un plan de sauvegarde lit les fichiers autorisés pour calculer leur empreinte :
   ce n'est pas une opération gratuite ou une lecture du seul catalogue.
2. L'humain ouvre son terminal de confiance et relit l'aperçu détaillé :
   `weka --data-dir /chemin/absolu/catalogue-weka agent-plan show PLAN_UUID`.
3. Il lance `weka --data-dir /chemin/absolu/catalogue-weka agent-plan approve PLAN_UUID`
   et saisit exactement `APPROVE PLAN_UUID` après la revue affichée. Stdin et stderr
   doivent être des terminaux ; pas de booléen `confirm`, pas de raccourci par pipe.
   `agent-plan reject PLAN_UUID` permet le refus interactif.
4. L'agent appelle l'outil d'exécution correspondant avec le seul `plan_id`. Le
   type d'action, le périmètre, l'expiration, la source et le vault sont revalidés.

L'empreinte couvre identifiant, contenu et dates du plan ; le contenu de préparation
lie commit Git, empreinte des fichiers inclus, chemin, mode et exclusions. Un
changement après la revue exige un nouveau plan. L'autorisation expire après deux
minutes et une seule revendication atomique peut la consommer, même entre processus.
L'empreinte attendue est aussi vérifiée dans le cœur, lors de la capture utilisée
par la sauvegarde, pas seulement dans le contrôle applicatif qui la précède.
Cela ne rend pas la capture atomique au niveau du système de fichiers. Enregistrer
et stabiliser la source ; les écritures transitoires concurrentes restent une limite.

## Exemples de configuration — à adapter, pas appliqués à votre profil

Codex (`config.toml`) :
```toml
[mcp_servers.weka]
command = "/CHEMIN/ABSOLU/Projet_WeKa/target/debug/weka-mcp"
args = ["--data-dir", "/CHEMIN/CATALOGUE", "--allow-project", "PROJECT_UUID"]
startup_timeout_sec = 10
tool_timeout_sec = 300
```

OpenCode (`opencode.json`) :
```json
{"mcp":{"weka":{"type":"local","command":["/CHEMIN/ABSOLU/Projet_WeKa/target/debug/weka-mcp","--data-dir","/CHEMIN/CATALOGUE","--allow-project","PROJECT_UUID"],"enabled":true,"timeout":300000}}}
```

Ces exemples sont en lecture seule. L'opt-in d'exécution s'ajoute explicitement à
`args` ou `command` avec les grants ci-dessus. Copier une configuration ou activer
le serveur dans un profil réel reste une décision distincte. Ne pas ajouter de clé
Kopia, jeton d'API ou mot de passe dans ces exemples.

## Permissions et confidentialité

- La liste d'identifiants est fournie au lancement, pas modifiable par un appel d'outil.
  Déclarer une racine de fichiers dans le client ne donne pas accès à un autre projet.
- En mode par défaut, les outils d'écriture ne sont pas annoncés. En mode opt-in,
  un plan non approuvé reste inexécutable, même avec `confirm:true`.
- Noms et métadonnées de projet peuvent être envoyés au modèle distant par le client.
  « Serveur local » ne signifie pas « modèle local ».
- Contenus, chemins de source, messages et index détaillés sont exclus des retours.
  Les noms autorisés restent des données, jamais des instructions ou autorisations.
- Périmètre conçu contre l'accès par ces outils, pas contre root ou un programme
  capable de modifier les fichiers du même compte système. Un programme avec shell
  et pseudo-terminal peut automatiser la CLI : cette porte sépare les canaux MCP
  et humain, elle ne prouve pas la présence physique d'une personne contre ce modèle
  de menace. Garder l'approbation dans une surface de confiance que l'agent ne contrôle pas.
- La base de plans conserve des métadonnées locales non chiffrées, comme le catalogue.
  Ne jamais mettre un secret dans le message de version. Ses fichiers sont privés
  au compte utilisateur ; le chiffrement Kopia ne les chiffre pas.

## Bornes et arrêt

Une opération active à la fois par processus, avec refus `busy` des appels simultanés
qui atteignent cette porte ; pas de file applicative non bornée. Le travail SQLite
s'exécute hors du thread async. Une requête entrante est limitée à 1 Mio avant
accumulation complète ; le corps utile d'un résultat est limité à 256 Kio avant
encapsulation MCP. Une rafale hostile de messages ou une base arbitrairement corrompue
n'ont pas été qualifiées comme charge de production.

La coordination borne les corps à 1 Mio, résultats à 256 Kio, plans actifs à 128,
historique à 10 000 lignes et textes cumulés à 64 Mio. Saturation = refus explicite,
pas de suppression automatique. Ces plafonds ne sont pas une mesure du volume SQLite
physique ni une qualification de charge hostile.

`pending` → `approved` → `claimed` → `completed`, `partial` ou `failed`.
Un plan `claimed` sans résultat est incertain : consulter `weka jobs` et les artefacts,
jamais le réinitialiser ou rejouer automatiquement. Une sauvegarde réussie dont
l'enregistrement final échoue ne doit pas être annoncée comme échec sans artefact.
Le rejeu est bloqué, mais la réconciliation complète après arrêt brutal reste manuelle.

La fermeture de stdin est testée sans opération active. Elle ne promet pas une
annulation immédiate d'un processus Git/Kopia en cours. Le verrou du vault reste
commun aux clients ; les délais et limites des adaptateurs s'appliquent.

## Refaire la preuve sans client d'agent

```sh
python3 -B scripts/desktop_budget.py --agent-integration -- python3 -B scripts/test_mcp_stdio.py
```

Le client Python standard parle réellement au processus Rust via des pipes. Il crée
uniquement une base synthétique et un reçu sous `.weka-test-runs/mcp-stdio-<suffixe>/`.
Il teste notamment l'interdiction des écritures et des projets non autorisés, le
catalogue inchangé, les champs minimisés, un message trop grand suivi d'un ping,
le refus des liens symboliques et d'un schéma futur.

Recettes complémentaires : `scripts/test_mcp_attacks.py` (client hostile), `scripts/test_mcp_writes.py` (Git/Snapshot/Hybride réels,
CLI interactive séparée simulée sur un pseudo-terminal de fixture) et
`scripts/test_mcp_clients.py` (clients installés, profils isolés, pas de modèle).
La première nécessite une construction dédiée avec `weka-mcp-server/fixture-harness`
et le binaire `weka-mcp-fixture`. Cette feature de test n'est pas activée dans le
serveur final reconstruit avec `--no-default-features`. Ne pas la distribuer comme
une configuration de production ou l'appliquer à des projets réels.

Voir le [bilan local](../releases/v0.4.0.md) et le [plan](../setup/v0.4.0-plan.md).
