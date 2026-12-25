# Audit de sécurité — 25 décembre 2026

Audit interne : lecture du code, puis attaques réelles sur des données de test.
Ce n'est ni un audit indépendant, ni une garantie d'absence de faille.

## Failles trouvées et corrigées

Git peut lancer des programmes nommés dans les réglages d'un dépôt. WeKa ouvrait
des projets et des disques sans refuser tous ces réglages : un projet reçu d'un
inconnu, ou un disque piégé, pouvait exécuter une commande avec les droits de l'utilisateur.

| Attaque réussie avant correction | Protection ajoutée |
|---|---|
| Programme (*hook*) ou réglage caché dans la sauvegarde du disque | Contrôle complet **avant** l'envoi ; seuls les fichiers et réglages créés par WeKa sont acceptés |
| Second dépôt caché dans la sauvegarde | Entrée inconnue refusée |
| Filtre dans un dossier sans première version | Réglages contrôlés avant toute action |
| *Hooks* déclarés dans les réglages du projet | Projet refusé |
| Réglages énormes qui masquent un filtre | Lecture des noms seuls ; toute erreur est un refus |
| Fichier manquant qui déclenche un « téléchargement » | Projet refusé, téléchargement Git désactivé |
| Sauvegarde détournée vers un autre dépôt | Redirections d'adresse refusées |
| Enregistrement de fichiers situés hors du projet | Dossier de travail déplacé refusé |
| Tube (*pipe*) à la place d'un fichier du disque : WeKa restait bloqué | Fichiers ordinaires et de petite taille exigés |

Renforcement : `weka` affiche les caractères invisibles ou inversés sous forme de
code, pour qu'un agent ne puisse pas maquiller le plan présenté à l'utilisateur.

## Attaques qui n'ont pas abouti

- Agents IA (MCP) : projet ou disque non autorisé, injection SQL, sortie du dossier
  de restauration, lien symbolique, approbation forgée, rejeu, messages géants ou très imbriqués.
- Projet : programmes de comparaison, de signature et de transport, *hooks* classiques.
- Disque : objets remplacés, signature modifiée ou copiée.

## Composants

476 composants Rust, 313 npm et Kopia comparés à la base publique OSV.

- `serde_json` 1.0.154 → 1.0.157 et Vite 8.3.5 → 8.3.7 : failles publiées, sans
  chemin d'attaque trouvé dans WeKa (option non activée ; serveur de développement local seulement).
- Restent signalés, sans correctif appliqué : `glib` 0.18.5 (défaut mémoire dans une
  fonction que nous n'avons pas trouvée dans les bibliothèques d'interface examinées),
  `chrono` et `proc-macro-error` (plus maintenus). Ils viennent d'autres composants.

## Limites

- Un programme qui tourne déjà avec le même compte peut modifier WeKa et ses données.
- Les versions Git ne sont pas chiffrées sur le disque.
- Disque externe simulé ; Windows, Mac et le pilote du disque ne sont pas couverts.
- Un projet qui utilise ces réglages Git pour de bonnes raisons est aussi refusé.

## Rejouer les attaques

```sh
cargo test -p weka-git --test hostile --locked --offline
cargo test -p weka-application --locked --offline pipes_and_huge
python3 -B scripts/test_mcp_attacks.py
```
La dernière commande demande les binaires de test décrits dans le [guide MCP](../mcp/README.md).
