<p align="center"><img src="apps/desktop/src-tauri/icons/icon.png" width="128" alt="Logo WeKa : des dossiers empilés avec un grand W"></p>

# WeKa

**Gardez toutes les versions de vos projets sur votre propre disque. Sans compte. Sans Internet.**

![Accueil de WeKa, avec des projets d'exemple](docs/design-system/desktop/apercu.png)

## À quoi ça sert ?

Vous avez déjà eu `projet_final`, `projet_final2` et `projet_VRAI_final` ?
WeKa range tout cela pour vous.

1. Vous travaillez normalement dans votre dossier.
2. Vous cliquez sur **Enregistrer une version**.
3. WeKa garde une copie sur votre disque externe. Vous pouvez revenir en arrière.

## Pourquoi c'est utile pour les gros fichiers ?

- **GitHub refuse les fichiers de plus de 100 Mio.** WeKa les accepte, car tout reste chez vous.
- **Pas besoin d'Internet** pour envoyer ou récupérer vos fichiers.
- **Moins de place perdue.** En mode *Snapshot*, WeKa ne garde que ce qui a changé.

Notre test : un fichier de 200 Mio, dont 1 Mio modifié.

| | Place utilisée sur le disque |
|---|---|
| Première sauvegarde | 200 Mio |
| Deuxième sauvegarde | **12 Mio de plus**, au lieu de 200 |

Pour vos gros fichiers, [choisissez le mode Snapshot](docs/user-guide/installation.md#sauvegarder-de-gros-fichiers).
Limite prévue : 2 Gio et 100 000 fichiers par projet. Nous avons testé jusqu'à 200 Mio.

## Installer sur Ubuntu

1. **[Téléchargez WeKa](https://github.com/mbale369/Projet_WeKa/releases/download/v0.4.0/weka_0.4.0_amd64.deb)** (18 Mio).
2. **Double-cliquez** sur le fichier, puis cliquez sur **Installer**.
3. **Ouvrez WeKa** depuis le menu des applications.

Le double-clic ne marche pas ? Voir le [guide d'installation](docs/user-guide/installation.md).

| Votre ordinateur | WeKa fonctionne ? |
|---|---|
| Ubuntu 26.10 (64 bits) | ✅ Testé |
| Ubuntu 24.04 ou plus récent | 🟡 Prévu, pas encore testé |
| Windows, Mac | ❌ Pas encore |

## Premiers pas

1. **Branchez votre disque externe.** WeKa le voit tout seul. Cliquez sur **Utiliser ce disque**.
2. **Ajoutez un projet** : choisissez son dossier.
3. **Enregistrez une version** quand vous avez bien avancé.

Pour revenir en arrière : **Sauvegardes → Restaurer**. WeKa crée un nouveau dossier et ne remplace jamais vos fichiers.

## À savoir

- WeKa est **expérimental** : gardez toujours une deuxième copie ailleurs.
- Nos essais utilisent un **disque simulé**. WeKa n'a pas encore été testé avec un vrai disque externe.
- Le disque externe doit être au format **ext4**. [Vérifier mon disque](docs/user-guide/installation.md#mon-disque-est-il-au-bon-format-)
- En mode *Git*, les versions ne sont pas chiffrées. En mode *Snapshot*, les fichiers le sont.

## Pour les développeurs

Il faut Rust, Node.js 24 et les bibliothèques GTK 3 et WebKitGTK 4.1.

```sh
npm --prefix apps/desktop ci --ignore-scripts
npm --prefix apps/desktop run build
cargo test --workspace --locked
cargo build --release --locked -p weka-cli -p weka-mcp-server -p weka-desktop \
  --features weka-desktop/native,weka-desktop/custom-protocol
```

[Contribuer](CONTRIBUTING.md) · [Architecture](docs/architecture/decisions.md) · [État technique](docs/setup/project-status.md) · [Sécurité](SECURITY.md)

Licence : [Apache 2.0](LICENSE)
