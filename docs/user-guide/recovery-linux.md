# Récupération de catalogue Linux — prototype v0.6.0

Ce flux a été testé sur des fixtures Linux du même poste. Ce n'est pas une récupération
qualifiée sur un autre ordinateur ou un disque endommagé. Ne pas utiliser comme seule
garantie de sauvegarde. Paquets encore en 0.4.0 pendant le développement.

## Préserver avant d'agir

Conserver vault, catalogue existant, sauvegardes de migration et secret indépendant.
Ne rien supprimer, renommer pour « réparer », reformater, pruner ou recopier en force.
Une panne de catalogue ne prouve pas que les artefacts de sauvegarde sont absents.
Le secret Kopia reste hors arguments et fichiers de récupération.

Le vault doit être monté et satisfaire les vérifications Linux actuelles : identité
de volume et de vault, écriture/lock autorisés, ext4, espace suffisant. Un montage
ou une identité changés restent refusés : ce prototype n'adopte pas silencieusement
un disque déplacé. Un vault en readonly n'est pas un nouveau mode de sauvetage supporté.

## Prévisualiser sans créer de catalogue cible

Utiliser un dossier de contexte privé pour les configs temporaires de vérification,
distinct du vault et de la nouvelle destination. Si l'ancien catalogue est corrompu,
choisir un contexte neuf ; ne pas tenter de l'ouvrir comme contexte opérationnel.
Les exemples sont des chemins à adapter, pas des commandes déjà exécutées pour vos données.

```sh
weka --data-dir /ABSOLU/contexte-recovery --json recover-catalogue \
  --vault-json /ABSOLU/vault/vault.json \
  --target-data-dir /ABSOLU/catalogue-neuf --dry-run
```

L'aperçu compte les manifests finaux, projets et versions et indique les sources
non liées. Les `.UUID.tmp` sont comptés comme temporaires non importés, pas supprimés.
Un nom/ID, schéma, état, index ou pointeur incohérent est refusé ; pas de parse de logs
libres. Il n'y a aucune interprétation d'une instruction présente dans un message.

## Importer seulement après revue et accord spécifique

```sh
weka --data-dir /ABSOLU/contexte-recovery --json recover-catalogue \
  --vault-json /ABSOLU/vault/vault.json \
  --target-data-dir /ABSOLU/catalogue-neuf --confirm
```

La destination doit être neuve et son parent existant, hors du vault, du contexte et
des sources connues. Pas d'écrasement. Le contexte peut contenir les configs/cache
Kopia générés, mais le catalogue d'origine n'est pas modifié par l'import.

Le flux vérifie Git et l'association des snapshots au job d'origine, puis compare
le contenu d'une restauration de vérification au digest du manifest. Seule ensuite
une base vide reçoit toutes les lignes dans une transaction. Si les artefacts sont
refusés, aucun catalogue cible n'est publié ; si l'import SQL échoue, la transaction
ne laisse pas de projets/versions partiellement importés. Le dossier vide créé peut
rester pour inspection : recommencer vers un autre dossier neuf, pas nettoyer en force.

**Bornes actuelles :** 1000 versions/projets, 1 Mio par manifest, 16 Mio de manifests
et 16 Mio de restaurations de vérification cumulées. La taille est demandée aux
métadonnées structurées Kopia et comparée au manifest avant la copie. Si elle est
inconnue ou dépasse le plafond, le flux refuse ; il ne remplit pas le disque pour tester.
Ce prototype ne promet donc pas de traiter vos gros projets sans lot adapté.

Le dossier `.weka-recovery-check-<UUID>` indiqué dans le résultat conserve les copies
de vérification, sans suppression automatique. L'import ne modifie ni manifeste,
référence Git, repo Kopia ou enregistrement de clé sur le vault ; le verrou du vault
et les connexions de lecture/config temporaires restent utilisés.

## Ce que le catalogue reconstruit signifie

- Schéma de catalogue **3** : les anciens binaires n'acceptant que 1/2 doivent refuser
  cette base. Les catalogues existants 1/2 ne sont pas migrés par cette commande.
- Versions `recovered=true` et artefacts vérifiés ; cela ne reconstitue pas tous les
  réglages ou métadonnées originales. Les versions ordinaires omettent ce nouveau
  champ pour préserver la forme des manifests et leur idempotence.
- Projets **archivés**, pas de sauvegarde automatique. Sans source liée, un chemin
  technique `unbound-sources/<UUID>` est un marqueur, pas le chemin original ni un
  dossier source prétendument retrouvé. Les noms génériques ne sont pas les noms perdus.
- Les restaurations historiques vers un dossier neuf sont disponibles. Le diff de
  fichiers Snapshot ne prétend pas disposer de l'index original : il renvoie
  `source_index_unavailable` après réactivation si aucune nouvelle baseline n'existe.
- Une source actuelle peut être fournie explicitement à l'import via `--project-map`
  (fichier JSON, taille maximale 1 Mio) :

```json
[{"project_id":"PROJECT_UUID","name":"Nom choisi par vous","source":"/ABSOLU/source-actuelle"}]
```

Les sources liées doivent exister et ne pas entrer en conflit avec le vault/cible.
Elles ne sont pas modifiées. Les réactiver par le mode correct est un choix explicite.
Une nouvelle sauvegarde CLI confirmée peut créer une nouvelle baseline avec index
complet ; l'ancien index perdu n'est jamais réinventé à partir de métadonnées modifiées.
Sans source liée à l'import, l'historique reste archival : ne pas éditer directement
la base pour forcer sa réactivation. Refaire un import neuf avec une liaison validée.

## État incertain après interruption

Un plan `claimed` sans résultat final ne revient pas à `pending` automatiquement.
Consulter plans/jobs et artefacts avant toute nouvelle opération ; la réponse perdue
n'est pas une autorisation de rejeu. La réconciliation complète à chaque frontière
de crash n'est pas livrée par ce premier lot.

Les manifests ne sont pas signés : l'intégrité/association technique vérifiée ne
prouve pas une provenance hostile indépendante. Les données du vault sélectionné
doivent être de confiance ; aucun contenu n'autorise l'import à la place de l'humain.

Voir le [bilan réel](../releases/v0.6.0.md) et le [plan](../setup/v0.6.0-plan.md).
