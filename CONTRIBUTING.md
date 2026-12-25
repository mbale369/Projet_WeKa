# Contribuer à WeKa

Lire `AGENTS.md`, la spécification et le plan de phase avant toute modification.
Petites unités testées, séparation domaine/ports/adaptateurs, pas de dépendances
anticipées. Aucun projet réel ni secret dans les fixtures.

Rust stable existant : activer temporairement `~/.cargo/bin` si nécessaire.
Commandes de contrôle complètes dans `AGENTS.md`. Cargo.lock doit être généré
par Cargo, conservé et contrôlé avec `--locked`. Foundation récupère les seules
dépendances projet avec `cargo fetch --locked`, puis vérifie hors ligne. Aucun
installateur de SDK/runtime dans la CI.
La CI suppose les outils préinstallés et ne déclenche aucune publication.

Python 3.11+ système est facultatif pour le produit mais nécessaire aux scripts
de vérification du bootstrap (tomllib, unittest ; aucune dépendance tierce).
Ne pas mélanger Conda, SDK métier et environnement WeKa.

Ne pas déclarer un contrôle passé s'il est sauté. Les changements importants de
contrat nécessitent ADR, tests et validation de phase. Les plateformes doivent
être testées nativement avant annonce de support.
