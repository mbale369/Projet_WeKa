# Changelog

## Disques sans formatage : exFAT, FAT32, NTFS — 2027-01-01
- WeKa n'exige plus ext4. Avant d'utiliser un disque, il essaie ce dont il a besoin dans
  son nouveau dossier : écrire, publier sans écraser, verrouiller. Sinon il refuse avec
  `unsupported_volume` et ne laisse rien.
- exFAT et FAT32 n'ont pas de liens physiques : les manifests y sont publiés par un
  renommage qui refuse d'écraser un fichier existant.
- Un deuxième disque physique de l'ordinateur est accepté, avec un avertissement. Jamais celui
  du système ; si Linux est chiffré ou en LVM, seuls les disques amovibles comptent.
- Un disque monté en lecture seule est reconnu même si l'appareil accepte l'écriture.
- Corrigé : une sauvegarde échouait (`drive_unavailable`) si un autre disque était branché ou
  retiré au même moment. Les disques sont maintenant lus en une seule réponse d'UDisks2.
- Essai sur une vraie carte exFAT, moteur seul, sans la fenêtre : images, vidéos et scripts
  restaurés à l'identique en Git et Snapshot, y compris après démontage et remontage.
  FAT32, NTFS (ntfs3) et ext4 essayés sur des disques virtuels avec 4,5 Mio de fichiers.
- Non essayé : disque dur externe physique, retrait brutal pendant une copie, deuxième disque
  interne réel, Btrfs, XFS.

## Essai sur une carte mémoire et corrections — 2027-01-01
- Essai sur une vraie carte, avec des copies de projets contenant images, vidéos et
  scripts. La carte est en exFAT, toujours refusé : l'essai utilise un disque ext4
  virtuel, dans un fichier posé sur la carte, et un programme d'essai hors de la fenêtre.
- Corrigé : la copie Git était coupée à 20 s. La durée suit maintenant la taille du projet ;
  543 Mio ont pris 237 s à copier et jusqu'à 150 s à restaurer. Délai Kopia allongé aussi.
- Corrigé : après un délai dépassé, les programmes lancés par Git restaient actifs et
  empêchaient de retirer le disque. Ils sont arrêtés, d'abord en douceur (Linux).
- L'aperçu liste ce que `.gitignore` écarte, avec le nombre et la taille. Ces fichiers
  restent hors des versions Git. La CLI l'ajoute à `sync --dry-run` (`left_out`).
- En mode Snapshot, l'aperçu nomme les liens symboliques et propose de les exclure.
- Résultat : deux versions de chaque projet vérifiées et restaurées, y compris après retrait
  et retour du disque virtuel. Seuls les fichiers annoncés comme écartés manquent.
- README : téléchargement en premier, court résumé en anglais, aide. Paquet 0.4.0 reconstruit.
- Non essayé : disque externe ext4 physique, retrait pendant une copie, dossier proche de 2 Gio.

## Audit de sécurité — 2026-12-25
- Corrigé : un projet ou un disque piégé pouvait faire exécuter une commande par
  Git, détourner une sauvegarde, enregistrer des fichiers hors du projet ou bloquer WeKa.
- Contrôle des réglages Git avant chaque opération ; sauvegarde du disque refusée si
  elle contient autre chose que ce que WeKa crée. Nouveau code `unsafe_git_config`.
- Caractères invisibles affichés en clair par la CLI, notamment avant une approbation.
- `serde_json` 1.0.157 et Vite 8.3.7. Attaques conservées comme tests.
- Bilan et limites : `docs/setup/security-audit-2026-12.md`. Paquet 0.4.0 reconstruit.

## Code source publié — 2026-12-25
- Dépôt public, sans chemins personnels, inventaire du PC ni anciennes captures.

## Logo, paquet Ubuntu et documentation — 2026-12-25
- Nouveau logo : trois dossiers empilés, W de WeKa, frise inspirée des tissus africains.
- `scripts/build_deb.py` : un fichier `.deb`, Kopia et licences inclus, sans chemin personnel.
  `scripts/test_deb.py` : dépendances, installation, fenêtre réelle, réinstallation et
  retrait dans une racine isolée ; données conservées. Double-clic et Ubuntu 24.04 non testés.
- Kopia est aussi cherché dans `/usr/lib/weka/`, avec la même empreinte exigée.
- Test réel de 200 Mio en Snapshot : 1 Mio modifié ajoute environ 12 Mio.
- Textes de licence manquants retrouvés dans les dépôts d'origine.
- README simplifié ; l'ancien contenu est dans `docs/setup/project-status.md`.

## Couleurs X-Ray Black, ergonomie et réglages du PC — 2026-12-25
- Palette graphite, titane, ambre, jade et cuivre ; plus de bleu dans l'interface ni
  dans le logo. Ambre : à faire ; jade : sauvegardé ; cuivre : problème.
- Langue et mode « Comme le PC » par défaut, suivis en direct pour le mode ; un choix
  explicite reste prioritaire. Une langue du PC autre que le français donne l'anglais.
- Accueil : une phrase d'état et une seule action principale. Sauvegarde désactivée
  sans disque. Messages toujours visibles, options techniques repliées, boutons de
  confirmation nommés, dates étiquetées, différences colorées avec leurs signes.
- Une fenêtre plus ancienne refuse un catalogue où « Comme le PC » a été enregistré.

## Simplicité, signature des disques et versions locales — 2026-12-25
- Détection automatique des disques montés, toutes les 3 s, fenêtre visible seulement.
- Signature de chaque disque (`signature.json`, BLAKE3 à clé locale `disk.key`) :
  un disque signé est suivi s'il est monté ailleurs ; signature altérée ou étrangère :
  nouvelles sauvegardes refusées, restauration toujours possible.
- « GitHub local » : dossier ordinaire transformé en dépôt, « Enregistrer une
  version » (commit, puis copie sur le disque), historique, contenu, README.
  Toujours après aperçu et confirmation ; les agents MCP n'y ont pas accès.
- Accueil en trois étapes, textes simplifiés FR/EN, bouton Parcourir, page MCP
  déplacée dans Réglages. Nouveau logo « Grenier », rendu depuis `mark.svg`.
- Tests sur données synthétiques ; ni disque physique ni fenêtre Parcourir testés.

## Reconnaissance du disque après rebranchement — 2026-12-25
- Le vault est reconnu par l'identifiant du volume, même si Linux lui donne un
  autre numéro de périphérique ; mêmes point de montage, format et droits exigés.
- Un rebranchement pendant une opération, ou entre l'aperçu et la confirmation,
  reste refusé. `vault.json` n'est pas réécrit.
- Tests sur volumes synthétiques ; aucun disque physique débranché.

## Installation locale et analyse — 2026-12-25
- Construction optimisée 0.4.0 installée pour l'utilisateur, avec entrée de menu ;
  voir `docs/user-guide/install-linux.md`. Aucun changement de code ni de version.
- Analyse et priorités dans `docs/architecture/improvement-roadmap.html` :
  rebranchement de disque, liens symboliques et plafond de 2 Gio reproduits
  sur dossiers synthétiques, corrections non commencées.

## Préparation locale v0.9.0 — non prête pour une candidate
- Lien FR/EN d'accès direct au contenu principal, focus clavier visible ; test
  de non-régression reproduisant son absence avant correction.
- Parité récursive des traductions et contrôles Chrome des six écrans, labels,
  réagencement à 480/683 px, dialogues et retour du focus. Pas de lecteur d'écran
  ou zoom natif 200 % qualifié.
- Inventaire local des lockfiles et empreintes des textes de licences candidats,
  sans téléchargement de dépendance ; attribution frontend manquante conservée
  comme blocage, notice Apple distincte identifiée.
- Guides clarifiés Git/Snapshot/Hybride et récupération CLI ; aucune version de
  paquet changée, aucune clôture des phases partielles, aucun artefact de release.

## En cours — v0.6.0, lot fiabilité Linux
- Tests réels de quota SQLite, finalisation atomique et refus d'import sur catalogue
  peuplé ; interruption du seul enfant de fixture après claim, sans réautorisation.
- Corruption de référence Git et de digest de manifest dans des copies neuves seulement ;
  détection et restauration des anciennes données vérifiées, originaux conservés.
- `recover-catalogue` : prévisualisation/confirmation CLI, validation des manifests,
  tags et artefacts, restauration de vérification bornée puis import atomique neuf.
- Schéma 3 seulement pour le catalogue reconstruit ; marqueur recovered, projets
  archivés, index original manquant signalé. Aucun catalogue d'origine migré/écrasé.
- Référence de performance synthétique 4 Mio + 100 petits fichiers, trois mesures
  après chauffe, métriques wait4 distinctes de la durée interne ; aucun gain revendiqué.
- Windows/macOS, coupure physique, arrêt à toutes les frontières et récupération sur
  un second ordinateur restent non qualifiés. Pas de release 0.6.0 publiée.

## En cours — v0.5.0, préparation de la portabilité
- Candidats Windows : découverte locale par requête PowerShell fixe/JSON, GUID de
  volume et numéro de série contrôlés via un handle ; Credential Manager local uniquement.
- Candidats macOS : découverte diskutil/plist, vérification du périphérique monté,
  Keychain exact service/compte, UI temporairement interdite et état précédent préservé.
- Candidats derrière feature explicite ; aucun bloc unsafe ajouté dans WeKa.
  Reparse points et chemins UNC/device refusés ; défauts de données propres aux OS.
- Vérifications croisées des composants sur Windows GNU et Mac ARM ; option BLAKE3
  portable pour le contrôle Mac, sans changement du hash Linux par défaut.
- Recette native d'inventaire, sonde sans secrets/écritures et workflow CI manuel
  préparés, non exécutés sur Windows/macOS ; aucune machine distante contactée.
- Fabriques natives de volumes et secrets partagées par CLI/Desktop ; choix Linux
  isolé et refus explicite des plateformes sans adaptateur, sans faux volume ou secret.
- Secret Service déplacé dans un module Linux ; dépendances zbus/Tokio des adaptateurs
  limitées à Linux, adaptateur mémoire conservé pour injection de test uniquement.
- Sélection Git centrale : `/usr/bin/git` ou chemin absolu `WEKA_GIT_BINARY` fourni par
  l'opérateur, jamais recherche PATH ; contrôle fichier régulier, liens et permissions.
- Garde d'architecture sur l'artefact Kopia Linux x86_64 épinglé ; identité inchangée.
- Premier lot Linux vérifié, puis cibles standard Rust Windows GNU/Mac ARM ajoutées
  après accord. Aucun SDK système, trousseau réel ou release multiplateforme ajouté.
  Pinning natif, ACL Windows, binaires Kopia natifs et recettes restent des gates ouvertes.
  Paquets maintenus en 0.4.0, refus des écritures natives non qualifiées conservé.

## 0.4.0 — Agent Integration locale expérimentale, 2026-12-04
- Binaire local `weka-mcp`, SDK officiel rmcp 3.12.1 épinglé, aucun transport réseau.
- Quatre consultations bornées par défaut et huit outils de plans/exécution après
  opt-in explicite. Aucun outil MCP d'approbation ; revue et décision CLI interactives.
- Orchestration extraite dans weka-application, partagée Desktop/CLI/MCP sans Tauri ;
  plans persistants dans une base séparée, empreinte couvrant contenu/identifiant/dates,
  états durables et revendication atomique unique avant revalidation Git/Kopia.
- Connexion SQLite en lecture seule, sans création ni migration de catalogue ;
  test de refus de mutation et preuve stdio indépendante sur catalogue synthétique.
- Négociation 2025-11-25, refus hors périmètre et message trop grand testés ;
  arrêt propre après fermeture de stdin. Configurations Codex/OpenCode inchangées.
- Restaurations réelles Git/Snapshot/Hybride via MCP, concurrence et plans altérés,
  expirés ou rejoués testés. Codex : appel réel sans modèle ; OpenCode : découverte.
- Bundle natif requalifié avec les transitives rafraîchies, écran MCP documentaire
  FR/EN, recettes Chrome/Rust et sonde WebKit séparées. Aucun profil réel activé.
- Clôture locale expérimentale uniquement : coupure physique, charge hostile,
  isolation contre shell du même compte et multiplateforme restent non qualifiés.

## 0.3.0 — Smart Storage local expérimental, 2026-12-03
- Adaptateur Kopia 0.23.1 épinglé, modes Snapshot/Hybride partagés CLI/Desktop,
  index source, exclusions littérales et restauration vers un dossier neuf.
- Secrets opaques, adaptateurs mémoire pour tests et Secret Service Linux sans
  déverrouillage ni prompt ; aucune clé dans les arguments, catalogue ou manifests.
- Migration catalogue sauvegardée, tâches partielles durables, reprise explicite
  par identifiant ; refus de source modifiée et vérification Git + Kopia en Hybride.
- Tests réels : deux versions, restauration binaire exacte, mauvais secret,
  interruption simulée et reprise ; parcours Chrome/Rust/Kopia dans les trois modes.
- Bundle natif reconstruit et sonde WebKit réelle réussie, distincte d'un parcours
  intégral natif. Limites et récupération documentées ; aucune publication.

## 0.2.0 — Desktop local expérimental, 2026-12-03
- Fenêtre Tauri 2 et UI React/TypeScript/Vite, tokens WeKa, shadcn/Radix, Lucide,
  Zustand, FR/EN, clair/sombre et mode compact. Aucun moteur métier dupliqué.
- Dashboard/projets, scan, diff au clic, historique/restauration, volumes/vaults et
  préférences persistées. Archivage/réactivation sans suppression de fichiers/historique.
- Aperçus liés aux commits/cibles, expiration deux minutes, consommation unique,
  revalidation backend ; travail bloquant hors rendu, une requête lourde native.
- CSP/capacité minimale locale main, pas de shell/fs générique ; profil WebView
  dans le data-dir privé. Transport HTTP de recette absent du produit.
- Dix cas taille/thème, parcours UI vers vrai service Rust sur fixtures, lancement
  et IPC natifs séparés validés. Captures/notices/guide et rapport conservés.
- Aucun backup réel, publication, mise à jour globale ou SDK/navigateur ajouté.
  Plateformes non Linux, reprise complète et redistribution restent non qualifiées.

## 0.1.0 — Foundation locale, 2026-12-03
- Cœur partagé et ports typés, identifiants UUID, erreurs structurées.
- Catalogue SQLite transactionnel et journal persistant, erreur de commit propagée.
- CLI clap, scan metadata Git, modes non implémentés non exposés comme fonctionnels.
- Git bare : commits existants seulement, références de version distinctes, contrôle
  des objets, restauration neuve ; refus de source modifiée et de filtres exécutables.
- Lecture UDisks2/zbus réelle, identité volume/vault, verrou interprocessus et
  dossiers épinglés par descripteur Linux pour éviter un repli sur un autre montage.
- Tests Foundation sur fixtures, CLI réelle et document HTML pédagogique local.
- Dépendances Cargo épinglées et vérifiées par compilation ; versions retirées
  non forcées. Pas de publication ni de sauvegarde réelle. Limites dans le rapport.

## 0.0.1 — préparation locale, 2026-12-02
- Audit ciblé sans installation ni modification du PATH global.
- Spécification conservée, règles locales, ADR et plan de phase.
- Cargo Workspace et vocabulaire partagé minimal, sans dépendance externe.
- Tests synthétiques Git bare et contrôles locaux/CI manuels préparés.
- Blocage Kopia levé après accord : v0.23.1 portable, archive SHA-256 vérifiée,
  deux snapshots/restaurations SHA-256 exactes, mauvais secret refusé, vérification
  de fichiers à 100 % sur fixtures. Premier essai de politique refusé documenté.
- Aucune publication, aucune annonce des phases suivantes.
