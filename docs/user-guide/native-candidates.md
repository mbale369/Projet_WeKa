# Candidats Windows/macOS — remise et recette sans données réelles

**Pas une version multiplateforme opérationnelle.** Ce code est en développement,
paquets 0.4.0, feature `native-candidates` explicitement requise. Les lectures de
volumes et les interfaces de secrets ont été vérifiées par compilation croisée,
pas exécutées sur vos machines. Les écritures de vault hors Linux sont bloquées ;
la création privée du catalogue Windows est bloquée jusqu'à qualification des ACL.
ACL : règles du système définissant qui peut lire/écrire un dossier.

## Étape 1 — inventaire local seulement

Utiliser une copie choisie des **sources**, sans déplacer le projet d'origine.
Ne pas transférer `target/`, `.weka-test-runs/`, caches, profils d'agents, clés ou
configurations d'authentification. Aucune copie ou connexion distante n'est faite
par ces instructions ; ne pas envoyer d'identifiant ou mot de passe à l'agent.

Dans le dossier du projet sur chaque machine, avec Python déjà installé et vérifié :

```text
python -B scripts/native_acceptance.py
```

Sur Mac/Linux, la commande peut être `python3`. Ne pas déclencher un alias Windows
ouvrant Microsoft Store ; vérifier que Python est effectivement installé. Si aucun
Python n'est disponible, s'arrêter : aucun installateur n'est lancé par WeKa.

Le dossier ignoré `.weka-test-runs/` doit exister dans cette copie. Le créer seulement
s'il est absent, dans ce projet, sans rien supprimer. La recette crée un sous-dossier
unique et `result.json`. Le défaut ne fait qu'interroger les versions de Rust/Cargo
(y compris les chemins usuels hors PATH) et indique la présence de configuration Git.
Il ne lance pas Git : `/usr/bin/git` sur un Mac sans outils de développement peut
être un déclencheur d'installation Apple. Il ne lit aucune clé ou projet enregistré.

Partager seulement ce reçu non sensible : OS, architecture, versions et statuts.
Pas de copie de profil, de sortie de trousseau ou de JSON brut de volumes.

## Étape 2 — compilation locale, après validation des prérequis

L'utilisateur précise désormais ne pas disposer de Windows/Mac pour le moment.
Cette recette reste préparée pour plus tard ; aucune connexion n'est autorisée
et aucun environnement de développement natif n'a été confirmé. Avant un build,
définir un budget de machine, vérifier les outils existants, et arrêter si quelque
chose manque. Pas de Visual Studio, Xcode, VM, cloud ou SDK installé implicitement.
SDK : bibliothèques et outils de construction propres à l'OS.

La recette `--build` est hors ligne et refuse Windows/macOS tant qu'un linker
(programme assemblant l'exécutable final) absolu existant n'est pas explicitement
déclaré par `CARGO_TARGET_<TRIPLE>_LINKER`. Le triple exact provient de `rustc -vV`,
ligne `host`, en majuscules avec les tirets remplacés par des underscores.
Sur Mac, `SDKROOT` doit aussi désigner un SDK existant avec `System/Library/Frameworks`.
Ces chemins ne sont pas exportés dans le reçu. Ne pas inventer ou recopier un chemin
d'exemple comme s'il s'agissait de votre installation. Sans prérequis : statut bloqué.

Après accord local et prérequis confirmés :

```text
python -B scripts/native_acceptance.py --build --max-seconds 300
```

Cela construit **uniquement la sonde de lecture**, pas le Desktop ni un installateur.
Les dépendances doivent déjà être en cache ; tout téléchargement nécessaire exige
un budget explicite, puis un fetch verrouillé adapté à la cible. Aucun login requis.
La recette arrête ses propres processus au délai via groupe Unix ou tentative taskkill
sur Windows, sans arrêter de service système. L'arrêt complet des descendants sur
Windows reste à vérifier nativement ; aucune garantie équivalente à un Job Object
Windows n'est annoncée par ce script de préparation.

## Étape 3 — volumes : consentement séparé de lecture

```text
python -B scripts/native_acceptance.py --build --read-volumes --max-seconds 300
```

La sonde n'effectue que des requêtes de métadonnées sur les volumes déjà montés.
Le reçu conserve des **comptes et statuts**, pas les GUID, noms ou chemins des volumes.
Pas de montage, formatage, rétention, prune, restauration, source de projet ou secret.
Un champ natif absent ou une identité incohérente provoque un refus, pas un succès vide.
Un succès de sonde reste `CANDIDATE_PROBED_NOT_BACKUP_QUALIFIED`, pas « sauvegarde prête ».

À vérifier : volumes montés détectés, clés de plist compatibles avec l'OS, durée,
disques internes/externe et readonly. Un lecteur Thunderbolt/NVMe externe peut être
classé conservativement comme interne sur Windows : le détecteur candidat se limite
aux types amovibles/bus reconnus. Ne pas s'en servir pour décider une écriture.

## Secrets : ne pas lancer de test réel pour l'instant

Le code contient Credential Manager Windows en persistance `Local` et Keychain
macOS exact service/compte. La persistance itinérante Windows est refusée. Le code
Mac interdit l'UI pendant ses appels sans déverrouiller/créer une collection et
respecte l'état d'interaction déjà désactivé dans le processus.

Les constructeurs ne font pas de get/put ; les méthodes natives n'ont pas été
exécutées. Tout roundtrip réel devra être autorisé séparément sur une **nouvelle**
entrée dédiée `WeKa/test/v0.5.0/<UUID>`, avec nettoyage de cette seule entrée.
Les API de test suivent les IDs créés par l'instance et vérifient la valeur avant
suppression. Ne jamais essayer de lire vos autres mots de passe pour « tester ».

Credential Manager ne fournit pas de création CAS native face à un autre programme
du même utilisateur. Le contrôle avant création, le mutex de processus et le verrou
de vault protègent le flux WeKa, pas un autre programme malveillant du même compte.
Les latences, refus ACL et appels bloqués des services natifs restent à qualifier.

## Ce qui empêche encore une livraison complète

1. ACL privée Windows : **implémentation/qualification manquante**, pas seulement test reporté.
2. Pinning des répertoires natifs et publication durable sans écrasement : à réaliser
   et vérifier avant de lever `native_writes_unqualified`. L'ext4/proc-fd Linux n'est
   pas une solution NTFS/APFS/exFAT par renommage.
3. Git natif : opérateur fournissant `WEKA_GIT_BINARY` absolu de confiance ; pas de
   recherche PATH ou lancement automatique d'un installateur. Le mode enfant utilise
   NUL sous Windows et les réglages natifs d'environnement, à essayer sur l'hôte.
4. Kopia : l'artefact Linux x86_64 reste le seul épinglé/exécutable. Aucun binaire
   Windows/Mac n'a été téléchargé ou accepté ; sa provenance, son hash et la licence
   doivent être vérifiés avant toute utilisation sur les machines.
5. Réattachement d'un vault entre OS : pas de réécriture silencieuse de l'identité
   stockée. Une procédure d'adoption explicite et testée reste nécessaire.
6. Recettes de panne, restauration byte-for-byte, verrous, notifications et Desktop
   Windows/Mac : non exécutées. Pas d'installateur signé livré par ce lot.

La CI `.github/workflows/native-candidates.yml` est **manuelle seulement**, non
déclenchée ici. Elle prépare des vérifications sur des runners natifs sans annoncer
la qualification des secrets ou des sauvegardes. Son lancement cloud et toute
publication du dépôt exigent un autre accord ; rien n'a été poussé.

Voir le [bilan détaillé](../releases/v0.5.0.md), le [plan](../setup/v0.5.0-plan.md)
et le [support pédagogique](../architecture/cross-platform.html).
