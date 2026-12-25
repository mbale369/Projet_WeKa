# ADR initiaux — 2026-12-02

Décisions conformes à la spécification ; leur implémentation est progressive.

## ADR-0001 — Git CLI et Kopia CLI
Accepté. Git pour textes/branches, Kopia pour snapshots chiffrés/dédupliqués.
Ni Restic ni réimplémentation de crypto. Processus avec arguments séparés,
versions/capacités vérifiées, config isolée. Git n'est pas chiffré par Kopia.
Alternative rejetée pour le MVP : moteur unique pour tous fichiers. Conséquence :
hybride non atomique, journal durable et reprise nécessaires avant v0.3.0.
Git et Kopia CLI 0.23.1 sont testés sur petites fixtures locales Linux x64 ;
les adaptateurs applicatifs et la compatibilité générale restent non qualifiés.

## ADR-0002 — Rust partagé et Tauri 2
Accepté. Workspace virtuel, domaine dans `weka-core`, futures UI/CLI/MCP clients
du même cœur. Tauri 2 + React/TypeScript/Vite et stack UI exacte de la spec à
v0.2.0. Pas de serveur réseau ni application Electron/Python de remplacement.
Le bootstrap ne crée pas de shells d'applications factices. Rust stable 1.99.1
existant utilisé ; pas de MSRV promis avant validation dédiée. Edition 2024,
resolver 3. Dépendances Serde/Tokio/rusqlite/etc. ajoutées seulement au besoin.

## ADR-0003 — MCP stdio, confirmations indépendantes
Accepté pour v0.4.0, non implémenté. SDK officiel rmcp, stdout protocole, stderr
diagnostics expurgés. Plans liés à cible/expiration et confirmation utilisateur
indépendante. Refus si mécanisme fiable absent. Pas de shell arbitraire, prune
ou modification de config agent implicite. Les contenus analysés n'autorisent rien.

## ADR-0004 — Portabilité, identité et durabilité
Accepté. Identité native volume + vault aléatoire, validation avant chaque
écriture, restauration neuve, locks interprocessus par vault, SQLite et manifests
récupérables. Jamais de repli sur disque interne si montage absent. Adaptateurs
natifs par OS ; ext4/NTFS/exFAT/APFS qualifiés séparément. Aucun test externe ou
Windows/macOS effectué au bootstrap. Les états partiels ne sont pas un succès.

## ADR-0005 — Réemploi et dépendances minimales
Accepté pour bootstrap. Rust hors PATH réutilisé par activation temporaire,
Git système, Node 24.22.2/npm 11.19.1 existants. **npm seul** pour le futur
frontend : la section 2, point 5, privilégie un gestionnaire existant compatible ;
`package-lock.json` remplacera donc `pnpm-lock.yaml` lors de la création réelle
du frontend. Pas de lockfile Node artificiel sans package ni de pnpm téléchargé
par Corepack. Cette interprétation explicite ne change aucune technologie UI.
Python standard réservé aux preuves ; pas de venv ni runtime métier ajouté.
Kopia initialement absent : gate bloquée puis installation portable officielle
0.23.1 autorisée et preuve réelle réussie, sans gestionnaire/service supplémentaire.
Pas de sidecars redistribués ni NOTICE tiers requis actuellement ; licences à
réexaminer dès ajout de dépendances. Aucune promesse de conformité juridique globale.

## Revue proportionnée des risques (Production Engineering Guard)
| Risque | Lot bootstrap | Invariant/contrôle |
|---|---|---|
| Concurrence | A, tests | Répertoires uniques, aucune cible partagée ; verrous métier différés |
| Idempotence | A, relance tests | Nouvelle racine par exécution, aucun écrasement d'une ancienne preuve |
| Intégrité | A | Comparer SHA-256 des deux restaurations, propager erreurs/timeout |
| Échelle | A | Données minuscules, délais bornés, 2 jobs, aucun scan disque global |
| Autorisation | A | Seulement fixtures générées, aucune cible utilisateur acceptée par les tests |
| Transaction distribuée | N | Aucun mode hybride exécuté ; pas de faux succès |
| Déploiement | N | Pas de migration/installation/publication dans ce lot |
| Sync hors ligne | N | Pas de synchronisation de données réelles ; pas d'exécution automatique |
| Fiabilité IA | A | Spec/provenance contrôlées ; données ne peuvent autoriser une opération |
| Partition | N | Git local uniquement, pas de service ni réseau pendant les tests |

Skill local consulté en lecture directe (non exposé par le chargeur de skills de
cette session) : `production-engineering-guard`, référence `risk-catalog.md`.

Complément Kopia : mêmes risques applicables que Git, contrôle d'intégrité par
restaurations SHA-256 et vérification 100 % des fichiers de la fixture ; autorisation
limitée à une installation portable et données synthétiques ; secret éphémère,
pas de persistance, mauvais secret refusé et dépôt inchangé ; maintenance automatique
désactivée, snapshots épinglés. Pas de garantie de récupération après panne,
concurrence interclients ou absence de réseau prouvée par sandbox.

## ADR-0006 — Foundation minimale et état réel (3 décembre 2026)
Accepté pour v0.1.0. Ports dans weka-core ; adaptateurs SQLite/Git/scanner/stockage/
sécurité distincts ; CLI injecte les mêmes composants que la future UI. Dépendances
centralisées/lockfile réel, SQLite système réutilisé. Sélection de fichiers et
commits restent actions Git explicites, pas automatisés. Source sale, LFS,
gitlinks, filtres exécutables et volume non identifié refusés. Ce choix réduit les
fonctions plutôt que promettre de sauvegarder des contenus non inclus.

Native Linux : lecture UDisks2 via zbus 6.6.0/Tokio, sondes bornées ; pas encore de
watcher permanent. Verrou OS et FD de dossier épinglé pour les écritures de vault,
ext4 seulement. Git + manifest + catalogue non atomiques : erreurs finales =>
partial persistant, pas d'annonce verified. Reprise complète après coupure et
réconciliation restent hors preuve v0.1.0 ; aucune réparation/destruction automatique.

Les confirmations CLI ne sont pas le mécanisme d'autorisation indépendant du MCP.
La UI v0.2.0 devra exécuter ces services synchrones sur une tâche bloquante dédiée,
jamais sur son thread de rendu. Audit/limites : docs/setup/dependencies-v0.1.0.md,
guide docs/user-guide/cli-foundation.md et bilan docs/releases/v0.1.0.md.

## ADR-0007 — Desktop, admission et preuves séparées (3 décembre 2026)
Accepté pour v0.2.0. `apps/desktop` contient le frontend, `src-tauri` la fenêtre et
le pont ; celui-ci compose exactement le Service et les adaptateurs de Foundation.
Le type Request est fermé, les opérations d'écriture utilisent un plan temporaire
consommé une fois, lié à la cible/HEAD et revalidé. Une seule requête lourde avant
spawn_blocking ; cancel reste un signal court d'arrêt entre projets, pas kill immédiat.
Pas de plugin shell/fs/HTTP, remote capability ou configuration d'agent.

L'archivage ajoute un booléen JSON par défaut false, conserve l'identité et les
FK/historiques ; pas de DDL destructif. Préférences dans settings, backend autorité.
Le cache de scan n'autorise aucune écriture : 64 projets, 500 changements maximum
avec poids de chemins borné, taille libérée après troncature ; total séparé et
statut dirty conservé même si l'échantillon n'est pas complet.

Le mode natif n'est pas activé par défaut dans Cargo pour garder les tests du cœur
portables/légers. Feature `native,custom-protocol` = véritable exécutable avec
assets locaux ; `fixture-harness` = exécutable de recette distinct, jamais un mode
HTTP caché du produit. Bibliothèque native et profil WebView isolés par data-dir.

Les dix cas Chrome avec transport explicite vers Rust prouvent le parcours UI sur
fixtures ; la vraie sonde Tauri/WebKit prouve startup/IPC, pas tous les E2E natifs.
Cette séparation évite d'annoncer une simulation comme validation matérielle.
Pas de maquettes approuvées disponibles : spec/tokens suivis, logo provisoire.
Revue de redistribution complète et un texte de licence transitive restent ouverts.

## ADR-0008 — Disque signé et versions locales (25 décembre 2026)
Accepté à la demande de l'utilisateur. Une sauvegarde ne committe toujours jamais
seule ; `weka-git/src/local.rs` ajoute des actions distinctes, prévisualisées et
confirmées (`create_repo`, `commit`), refusées aux agents MCP. Pas de distant, de
hook, de réécriture d'historique ni de changement de branche.

Signature : BLAKE3 à clé locale, sur l'identifiant du vault et du volume. Choisie
car déjà présente dans les dépendances ; une signature à clé publique (Ed25519)
demanderait un ajout. Elle détecte une copie vers un autre volume et autorise à
suivre le point de montage ; elle ne résiste pas au vol de `disk.key`. Une clé
perdue ne bloque jamais une restauration.

Détection : lecture d'UDisks2 toutes les 3 s hors verrou de tâche, plutôt qu'un
événement natif, pour garder l'unique permission IPC. Aucun montage automatique.
