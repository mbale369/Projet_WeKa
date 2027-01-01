# Smart Storage v0.3.0 — usage et récupération

Version expérimentale locale. Ne pas en faire l'unique copie de fichiers utiles.
Les preuves utilisent des données synthétiques, pas vos projets ou disques réels.

## Choisir le mode
- **Git** : sauvegarde un commit existant ; ne sélectionne ni ne committe les fichiers.
- **Snapshot** : Kopia capture les fichiers inclus par la politique d'exclusion.
  Pas de comparaison textuelle des binaires ni de fusion automatique.
- **Hybride** : associe le commit Git existant au snapshot des fichiers, y compris
  leurs modifications non committées. `.git` est exclu automatiquement du snapshot ;
  le contexte Git est restauré séparément, sans remplacer les fichiers restaurés.

Les exclusions sont des chemins relatifs littéraux, un par ligne : `cache`, par
exemple. Pas de wildcard ; `.gitignore` ne définit pas la politique Kopia.
Un lien symbolique bloque la sauvegarde tant qu'il n'est pas exclu ; l'aperçu de l'ajout
les nomme et propose de les exclure. Le fichier visé par le lien n'est pas copié.
En Snapshot, `.git` n'est pas exclu implicitement : décider explicitement de sa copie.

## Parcours Desktop
1. Stockage : choisir un vault déjà autorisé, puis « Activer ou reconnecter Kopia ».
2. Saisir le mot de passe et conserver sa propre copie protégée hors de WeKa avant
   confirmation. L'application utilise Secret Service sous Linux ; elle refuse de
   déverrouiller ou créer une collection et ne lance pas de dialogue de trousseau.
3. Ajouter un projet avec son mode et ses exclusions ; confirmer le changement de
   format du catalogue. Une sauvegarde précède la migration vers le format 2.
4. Scanner, examiner les différences et confirmer « Sauvegarder les fichiers ».
5. Versions : demander explicitement la vérification ou restaurer dans un dossier
   neuf, hors des sources et des vaults. Contrôler les fichiers restaurés.

Le message de version et les manifests ne sont pas chiffrés par Kopia. Aucun secret
ne doit y être inscrit. Git n'est pas chiffré par le chiffrement Kopia non plus.

## Une tâche est partielle
« Partiel » n'est pas un succès. Conserver source, vault et catalogue, sans nettoyage.
Utiliser « Reprendre la tâche partielle » et son aperçu. La reprise réutilise la
tâche et recherche le snapshot par son identifiant ; si la source diffère de
l'index enregistré, elle refuse avec `source_changed` et conserve les artefacts.
Ne pas remettre artificiellement la tâche à l'état vérifié ni changer la rétention.
La v0.3.0 ne fournit pas d'interface de récupération d'un artefact isolé non publié.

## Mot de passe et récupération sans catalogue
Perdre le mot de passe et tout accès récupérable au trousseau peut rendre Kopia
inaccessible. WeKa ne fournit pas de mot de passe de secours ni d'export automatique
du secret. Les tests utilisent un secret uniquement en mémoire : leurs dépôts ne
sont donc pas destinés à une récupération durable après arrêt du processus.

Préserver une copie indépendante du catalogue, de sa sauvegarde de migration et
du vault entier, ainsi que le secret conservé séparément. Les manifests contiennent
les identifiants Git/Kopia, mais pas tout l'index source : la reconstruction complète
du catalogue perdu n'est pas livrée. Ne pas promettre une récupération WeKa complète
à partir des seuls manifests. Git/Kopia natifs restent les formats sous-jacents ;
une connexion Kopia manuelle doit utiliser une configuration isolée et un dossier
de restauration neuf, avec syntaxe vérifiée pour 0.23.1. Aucune commande destructive
de maintenance, de prune ou de réparation n'est recommandée par ce guide.

## Limites de validation
Voir le [bilan des contrôles](../releases/v0.3.0.md). Les preuves Chrome vers le vrai
service Rust et la sonde WebKit native sont distinctes. Une coupure physique, un
disque plein, tous les systèmes de fichiers et Windows/macOS restent non qualifiés.
