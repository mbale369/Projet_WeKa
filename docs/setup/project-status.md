# État technique du projet

Ancien README, conservé pour les développeurs. La présentation simple est dans le
[README](../../README.md). Texte antérieur à la publication du 25 décembre 2026 :
« non publiée » décrit l'état d'alors.

**Every version matters.**

Gestion de versions et sauvegarde desktop, local-first, pour projets d'ingénierie.
Modes implémentés expérimentalement : Git, Snapshot (Kopia), Hybride. Aucun service payant obligatoire.

## État réel

**v0.4.0 — Agent Integration locale testée, expérimentale et non publiée.**
Application Tauri 2 + React/TypeScript : dashboard, projets, changements/diff Git,
historique/restauration, stockage et préférences FR/EN, clair/sombre, compact.
Les actions appellent le même service Rust que la CLI, avec plans d'aperçu,
confirmation et revalidation. Retirer du catalogue archive sans effacer les fichiers.

Dix cas taille/thème et parcours UI vers vrai Rust testés sur fixtures ; lancement
et IPC natif WebKit vérifiés séparément sur catalogue vide isolé. Aucun test de
sauvegarde sur vos projets ou volumes externes réels. Git sauvegarde des commits
existants, ne stage/committe rien et refuse un workspace modifié/non suivi.

Snapshot/Hybride sont branchés au moteur partagé Kopia 0.23.1 : exclusions,
sauvegarde, vérification et restauration testées sur données synthétiques.
La reprise après interruption de confirmation est testée ; elle refuse une source
modifiée. Parcours Chrome/Rust/Kopia validés, sonde WebKit native séparée.
Reprise après coupure physique, reconstruction complète du catalogue perdu
et support Windows/macOS restent non qualifiés ou non implémentés.
Ne pas utiliser comme unique sauvegarde.

**MCP local :** quatre consultations en lecture seule par défaut ; huit outils de
plans/exécution avec opt-in, projets/vaults/racines autorisés et approbation humaine
CLI séparée. Plans durables, expiration, refus du rejeu et exécution concurrente
testés ; restaurations réelles Git/Snapshot/Hybride identiques octet par octet.
Codex : appel réel de consultation sans modèle ; OpenCode : découverte réelle des
outils, pas de sauvegarde générée par modèle revendiquée. Profils réels inchangés.
Voir le [guide MCP](../mcp/README.md) et le [bilan local](../releases/v0.4.0.md).
La porte CLI/MCP ne protège pas d'un programme ayant le même shell et les mêmes fichiers.

**v0.5.0 en préparation :** adaptateurs candidats de découverte des volumes et secrets
Windows/macOS, chemins natifs, contrôles croisés Windows x64 GNU et Mac ARM.
Ils sont derrière `native-candidates`, pas une release multiplateforme : écritures
de vault et création de catalogue Windows restent bloquées avant qualification.
Voir le [bilan partiel](../releases/v0.5.0.md) et la [recette native](../user-guide/native-candidates.md).

Faute de machine Windows/Mac disponible, ces essais sont reportés. Le
[lot v0.6.0 Linux](v0.6.0-plan.md) poursuit la fiabilité sans clôturer
artificiellement v0.5.0 : récupération vers un catalogue neuf, tests de panne sur copies
et première référence mesurée. Voir le [bilan](../releases/v0.6.0.md) et le
[guide de récupération](../user-guide/recovery-linux.md). Pas de coupure physique,
de second ordinateur testé ou de performance générale qualifiés ; paquets encore 0.4.0.

**Point suivant choisi :** [préparation locale v0.9.0](v0.9.0-plan.md),
sans CI cloud ni transmission du code. Verdict actuel **non prêt pour une candidate** ;
les phases partielles et leurs limites restent visibles, sans nouvelle version annoncée.
Premier [audit local de préparation](../releases/v0.9.0-preparation.md) : accès
clavier au contenu, contrôles FR/EN et inventaire de licences. Ni certification
d'accessibilité, ni validation juridique, ni qualification multiplateforme.

## Lancer l'application native déjà construite
```sh
bash scripts/run_desktop.sh
# Ou un catalogue local isolé pour un premier essai, sans vos projets :
bash scripts/run_desktop.sh --data-dir "$PWD/.weka-test-runs/manual-desktop"
```
Cela ouvre uniquement WeKa, pas un service caché. Aucun accès à des projets de
travail n'est enregistré sans sélection explicite ; les volumes montés sont lus
par UDisks2. Aucun backup ne démarre sans aperçu et confirmation. Les fichiers
WebView et le catalogue sont rangés dans le data-dir choisi.

## Sources et démarrage

- [Spécification complète](../architecture/MASTER_SPEC.md)
- Audit machine : document local, non publié
- [Plan et gates](v0.0.1-plan.md)
- [ADR](../architecture/decisions.md)
- [Rapport réel](../releases/v0.0.1.md)
- [Rapport Foundation v0.1.0](../releases/v0.1.0.md)
- [Rapport Desktop v0.2.0](../releases/v0.2.0.md)
- [Bilan Smart Storage v0.3.0](../releases/v0.3.0.md)
- [Bilan Agent Integration v0.4.0](../releases/v0.4.0.md)
- [Utilisation et récupération Smart Storage](../user-guide/smart-storage.md)
- [Guide de lancement et de validation Desktop](../user-guide/desktop.md)
- [Design system et captures synthétiques](../design-system/v0.2.0.md)
- [Comprendre les fondations (HTML hors ligne)](../architecture/foundation.html)
- [Commandes et limites](../user-guide/cli-foundation.md)
- [Instructions contributeurs](../../CONTRIBUTING.md) et [sécurité](../../SECURITY.md)

```sh
export PATH="$HOME/.cargo/bin:$PATH" # terminal courant, pas le profil global
cargo build --workspace --locked --offline
cargo test --workspace --locked --offline
python3 -B -m unittest discover -s tests/integration -v
python3 -B scripts/check.py
python3 -B scripts/smoke_foundation.py # lecture UDisks2, fixtures CLI seulement
# Preuve séparée, seulement avec le Kopia portable épinglé déjà installé :
python3 -B scripts/prove_kopia.py
```

Les dépendances Rust sont désormais centralisées et épinglées dans Cargo.lock.
Le frontend utilise npm seul et `apps/desktop/package-lock.json`. Le build Cargo
par défaut compile la CLI et la bibliothèque desktop ; le binaire GUI demande
les features explicites `native,custom-protocol` et les assets Vite préconstruits.
Après le premier fetch autorisé, compilation/tests hors ligne. Les scripts de
preuve n'installent rien. Les
fixtures Git créent deux commits, poussent vers un bare **local**, restaurent les
deux versions dans des dossiers neufs et comparent leurs SHA-256. Aucun commit
du dépôt principal n'est créé automatiquement.

La preuve Kopia génère un secret éphémère transmis seulement aux processus enfants,
sans persistance ni trousseau utilisateur. Les dépôts synthétiques restent sur
disque mais leur mot de passe n'est pas conservé : relancer le script pour refaire
la preuve, pas pour rouvrir un ancien dépôt. Ne jamais appliquer cette politique
éphémère à des données réelles.

Licence du code original : Apache-2.0 (`LICENSE`). Git/Kopia non redistribués.
Nom/marque et logo final non validés juridiquement ou graphiquement.
