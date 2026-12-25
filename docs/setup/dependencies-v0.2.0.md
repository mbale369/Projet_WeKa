# Audit ciblé Desktop — 3 décembre 2026

Outils réutilisés : Rust/Cargo 1.99.1 hors PATH, Node 24.22.2/npm 11.19.1,
Git 2.55, GTK 3.24.52/WebKitGTK 2.52.6. Chrome et Playwright existants, pas de
téléchargement de navigateur. Les bindings Tauri/GTK/Wry étaient déjà en cache
Cargo : aucun paquet système, SDK, runtime, plugin ou serveur MCP ajouté.

| Élément | Version retenue | Licence déclarée / contrôle |
|---|---|---|
| Tauri Rust / tauri-build | 2.12.5 / 2.7.4 | Apache-2.0 OR MIT ; sources/cache, build natif réussi |
| API/CLI Tauri npm | 2.12.4 | Apache-2.0 OR MIT ; archives en cache réutilisées |
| React / react-dom | 19.3.1 | MIT ; cache réutilisé, UI et build testés |
| TypeScript | 5.9.3 | Apache-2.0 ; version existante compatible, typage strict validé |
| Vite / plugin React | 8.3.7 (depuis le 25/12/2026) / 6.3.1 | MIT ; Node requis >=20.19 ou >=22.12, runtime 24 validé |
| Tailwind / plugin Vite | 4.3.5 | MIT ; génération locale, pas de CDN |
| Zustand | 5.1.0 | MIT ; état de vue uniquement |
| Lucide React | 1.87.0 | ISC ; icônes, pas le logo final |
| Radix Dialog / Slot | 1.3.1 / 1.5.0 | MIT ; composition shadcn locale |
| CVA / clsx | 0.7.1 / 2.1.1 | Apache-2.0 / MIT déclarés ; lockfile installé |
| Vitest / Testing Library / jsdom | 5.1.2 / 16.3.3 / 31.0.1 | MIT ; tests passés sur Node 24 |
| ESLint / typescript-eslint / hooks | 10.16.0 / 8.74.0 / 7.1.1 | MIT ; pairs compatibles, zéro warning |

Un seul gestionnaire Node : npm, package-lock v3 local. Cargo.lock commun,
version 0.2.0 des packages WeKa, dépendances centralisées. Python stdlib seulement.
Les paquets de déclaration React et Node sont aussi épinglés dans package.json.
Les licences déclarées ne constituent pas un audit juridique de toutes les transitives.

## Incidents traités et provenance
- Première préférence cache npm : métadonnées jsdom obsolètes malgré tarball/version
  publique disponible ; rafraîchissement ciblé, pas de version inventée/forcée.
- ESLint 9 signalé déprécié pendant setup : remplacé par 10.16.0 avec versions de
  pairs compatibles. Lockfile mis à jour normalement ; aucun --force/legacy-peer-deps.
- Timeouts du client npm sur une poignée de tarballs pourtant disponibles. Quatre
  archives du lockfile ont été récupérées via curl existant, SHA-512 vérifié, puis
  insérées via l'API normale npm cache add. Installation npm ci offline ensuite réussie.
  Aucun index/codage de checksum altéré, aucun script d'installation tiers exécuté.
- Toutes les installations npm ont utilisé --ignore-scripts. Les addons précompilés
  présents dans les paquets suffisent ; aucun rebuild/installeur distant improvisé.
- Un premier check natif a perdu son retour d'outil : aucun succès déduit. Aucun
  Cargo/rustc laissé actif ; réserve conservatrice 180 s inscrite dans le budget.
  Le build natif explicite suivant a réellement réussi en 128,89 s, puis en incrémental.
- Ressources : scripts/desktop_budget.py mesure les commandes enveloppées, garde
  les plafonds et ne nettoie rien. Le journal est conservé dans .weka-test-runs.
  La croissance des caches surveillée est un proxy disque conservateur, pas une
  mesure exacte des octets réseau (métadonnées/audit documentaire hors compteur).

## Sécurité et licences
CSP production : scripts self, aucune frame/objet/code distant, pas de shell/fs
générique. Une seule permission applicative, fenêtre main. Styles inline limités
aux besoins des composants Radix ; unsafe-eval absent. Profil WebView dans le
data-dir privé, comme le catalogue. Tests de configuration statiques distincts
d'une revue de sécurité complète. Pas d'upload, télémétrie ou clef de signature.

Notices shadcn et 37 paquets runtime conservées et lisibles dans l'application.
react-remove-scroll-bar 2.3.8 déclare MIT sans texte complet livré ; source au
gitHead indiqué renvoie 404. Écart documenté, revue avant redistribution, aucun
texte/copyright supposé vérifié inventé. Git/Kopia et Chrome non redistribués.

Pas d'audit complet cargo-audit/deny ou npm audit exécuté, pas de SBOM/signature/
notarisation ni validation juridique de marque. Pas de conformité globale annoncée.

Sources consultées : https://v2.tauri.app/develop/calling-rust/ (25 novembre 2026),
https://v2.tauri.app/security/capabilities/ (5 novembre 2026), registre npm des
versions retenues, sources installées/lockfiles ; shadcn Button et licence MIT
officielles référencées dans docs/design-system/v0.2.0.md.

Clôture : builds et lint natifs réussis, 13 tests Rust + helper enfant, 8 tests UI,
dix cas navigateur et sonde native séparée réussis. Compteur local environ 960 s
avec réserve 180 s, sorties principales environ 3171 Mio, cache +418,2 Mio ;
plafonds d'espace et temps imputé observés sous le budget. Les octets réseau
cumulés exacts ne sont pas mesurés. Pas de tâche/serveur de recette laissé actif.
