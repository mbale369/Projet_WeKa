# Dépendances Foundation — audit ciblé, 2–3 décembre 2026

Accord utilisateur : démarrer v0.1.0, réutiliser outils/caches et ajouter les seules
dépendances projet nécessaires. Pas de sudo, gestionnaire/runtime global remplacé,
environnement Python, serveur ou doublon Git/Kopia ajouté.

| Dépendance directe | Version | Provenance / licence déclarée | Rôle |
|---|---|---|---|
| rustix | 1.1.6 (direct depuis le 01/01/2027, déjà présent) | crates.io, Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Arrêt des programmes lancés par Git ; publication sans écrasement et montage en lecture seule (`fs`) |
| serde / serde_json | 1.0.229 / 1.0.157 (depuis le 25/12/2026) | crates.io, MIT OR Apache-2.0 | Contrats et manifests JSON |
| uuid | 1.29.0 | crates.io, Apache-2.0 OR MIT | Identifiants aléatoires |
| rusqlite | 0.41.1 | crates.io, MIT | SQLite système, pas de nouvelle copie bundled |
| Tokio | 1.54.1 | crates.io, MIT | Processus Git avec délais et sondes D-Bus |
| zbus | 6.6.0 | crates.io, MIT | Lecture UDisks2, proxy async Tokio |
| clap | 4.6.10 | crates.io, MIT OR Apache-2.0 | CLI typée, couleurs/suggestions inutiles désactivées |
| fs2 | 0.4.3 | crates.io, MIT/Apache-2.0 | Verrou OS et espace disponible |

Rust 1.99.1/Cargo 1.99.1 réutilisés. Prérequis Rust déclarés des dépendances
principales : jusqu'à 1.89 ; seul le compilateur réellement testé est 1.99.1.
SQLite natif trouvé via pkg-config : 3.53.4 ; pas d'installation système.
Les autres choix d'architecture (notify, tracing-subscriber, rmcp, etc.) sont
différés jusqu'à leur usage, pas annoncés implémentés par une entrée de manifeste.

## Résolution et incidents réels
- Plusieurs résolutions réseau globales ont dépassé leurs délais ; pas de tâche
  Cargo laissée en arrière-plan et pas de succès inventé.
- Hors ligne, le cache ne proposait que pin-project-lite 0.2.17 retiré (yanked).
  API officielle consultée : 0.2.16 également retiré, 0.2.19 non retiré. Cargo info
  0.2.19 exécuté normalement hors du workspace incomplet, puis résolution normale.
- Métadonnées/sources manquantes rafraîchies avec Cargo info pour rustix, errno,
  linux-raw-sys, anstyle, clap_lex, tempfile et syn 3.0.10 (exigé par clap_derive).
- `scripts/resolve_foundation.py` borne les rafraîchissements de paquets manquants,
  refuse les autres conflits et ne fabrique ni index ni lockfile. Les versions
  explicitement analysées sont récupérées avec Cargo, pas du code distant exécuté.
- Cargo a finalement généré le lockfile hors ligne, puis le fetch Linux verrouillé
  a récupéré les archives nécessaires. Pas de patch d'une version retirée ni de
  contournement de contrôle d'intégrité Cargo.
- La première compilation a identifié une évolution d'API rusqlite :
  `DatabaseName` remplacé par `MAIN_DB` et `backup::NO_PROGRESS`, selon les sources
  de 0.41.1. Les alias zbus dépréciés ont été remplacés par les types 6.6.0.

## Contrôles et limites
`python3 -B scripts/report_dependencies.py` lit le graphe Linux verrouillé et
affiche noms/versions/licences déclarées, sans chemins privés. Toutes les entrées
du graphe Linux interrogé portent une licence déclarée ; ceci n'est pas une revue
juridique ni un audit de vulnérabilités. Les licences incluent aussi Zlib,
Unicode-3.0 et des alternatives avec exception LLVM sur des transitives.
Avant redistribution, produire les notices complètes des versions effectivement
embarquées. Les outils Git et Kopia ne sont pas redistribués dans ce lot.

Cargo vérifie les checksums des archives du registre avec le lockfile ; cette
intégrité n'est pas un audit de tout le code tiers. cargo-audit/deny non installés,
aucun résultat de vulnérabilités connu n'est prétendu.

Espace observé : cache registre Cargo 547 → 589 Mio, soit +42 Mio environ ;
ensemble des archives en cache (anciens projets compris) 55 Mio. `target` à 919 Mio
au relevé avant dernière validation, puis 938 Mio après contrôles finaux, sous le
plafond de 3 Gio. Fixtures 12 Mio. Aucun nettoyage.
Le volume réseau cumulé (métadonnées/requêtes interrompues incluses) et le cumul
exact des minutes d'exécution n'ont pas été instrumentés ; ne pas assimiler les
pauses de conversation jusqu'au lendemain à un build continu de vingt minutes.
Les builds/checks sont bornés, 2 jobs maximum ; première suite compilée 30,70 s.

Sources : Cargo officiel https://doc.rust-lang.org/cargo/ ; métadonnées crates.io
des versions ci-dessus ; code/documentation des paquets téléchargés ; UDisks2
https://storaged.org/doc/udisks2-api/latest/gdbus-org.freedesktop.UDisks2.Block.html ;
API publique pin-project-lite https://crates.io/api/v1/crates/pin-project-lite.
