# Sécurité et confidentialité

WeKa n'est pas prêt pour des sauvegardes réelles. Ne transmettre aucun secret,
catalogue client ou données privées dans les rapports de bug.

Le bootstrap ne collecte pas de télémétrie et ne contacte aucun service dans
ses tests. Git et Kopia sont des processus externes ; leurs licences, versions,
permissions et provenance devront être validées avant redistribution.

Dernier contrôle interne : [audit du 25 décembre 2026](docs/setup/security-audit-2026-12.md).
Installez le paquet publié à cette date ou après : il corrige des failles.

Pour une vulnérabilité, préparer un rapport local expurgé. Aucun canal privé
du mainteneur n'est encore défini : ne pas publier de détails exploitables ni
inventer une adresse de sécurité ; convenir d'un canal avant envoi.

Invariants futurs obligatoires : permissions minimales, chemins approuvés,
validation d'identité avant écriture, restauration vers dossier neuf, secrets
dans le trousseau, verrous interprocessus, journaux durables et états partiels.
Le chiffrement Kopia ne chiffre pas les dépôts Git ni tous les manifests.
Une seule copie externe n'assure pas la pérennité ; tester les restaurations et
conserver une seconde copie indépendante. Aucun effacement automatique.
