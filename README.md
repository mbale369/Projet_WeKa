<p align="center"><img src="apps/desktop/src-tauri/icons/icon.png" width="128" alt="Logo WeKa : des dossiers empilés avec un grand W"></p>

# WeKa

**Gardez toutes les versions de vos projets sur votre propre disque. Sans compte. Sans Internet.**

<p align="center"><strong><a href="https://github.com/mbale369/Projet_WeKa/releases/download/v0.4.0/weka_0.4.0_amd64.deb">⬇️ Télécharger WeKa pour Ubuntu</a></strong> (18 Mio, gratuit)<br><a href="docs/user-guide/installation.md">Guide d'installation</a> · <a href="#in-english">In English</a></p>

![Accueil de WeKa, avec des projets d'exemple](docs/design-system/desktop/apercu.png)

## Installer sur Ubuntu

1. **[Téléchargez WeKa](https://github.com/mbale369/Projet_WeKa/releases/download/v0.4.0/weka_0.4.0_amd64.deb)**.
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

Vous gardez surtout des vidéos ou des photos ? [Choisissez le mode Snapshot](docs/user-guide/installation.md#sauvegarder-de-gros-fichiers), bien plus rapide.

Pour revenir en arrière : **Sauvegardes → Restaurer**. WeKa crée un nouveau dossier et ne remplace jamais vos fichiers.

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
Limite prévue : 2 Gio et 100 000 fichiers par projet. Notre plus gros essai : un dossier de 543 Mio avec des vidéos et des images, restauré à l'identique.

## À savoir

- WeKa est **expérimental** : gardez toujours une deuxième copie ailleurs.
- Essayé sur une vraie carte mémoire **exFAT**, et sur des disques simulés FAT32, NTFS et ext4. Pas encore essayé sur un vrai disque dur externe.
- En mode *Git*, les fichiers listés dans `.gitignore` ne sont **pas** sauvegardés. WeKa vous les montre avant chaque copie.
- Ne débranchez pas le disque pendant une copie, et **éjectez-le** avant de le retirer.
- **Pas besoin de formater.** Clé USB, carte mémoire ou disque externe conviennent, en exFAT, FAT32, NTFS ou ext4. [En savoir plus](docs/user-guide/installation.md#quel-disque-utiliser-)
- En mode *Git*, les versions ne sont pas chiffrées. En mode *Snapshot*, les fichiers le sont.

## Un problème, une idée ?

[Écrivez-nous ici](https://github.com/mbale369/Projet_WeKa/issues/new) : dites ce que vous avez fait et le message affiché. N'envoyez ni mot de passe ni fichier privé. Voir aussi les [problèmes fréquents](docs/user-guide/installation.md#problèmes-fréquents).

## In English

WeKa keeps every version of your projects on your own external disk. No account, no Internet.

1. **[Download WeKa for Ubuntu](https://github.com/mbale369/Projet_WeKa/releases/download/v0.4.0/weka_0.4.0_amd64.deb)** (64-bit), then double-click the file and choose **Install**.
2. Open **WeKa**, plug in a USB stick, memory card or external disk (no formatting needed) and click **Use this disk**.
3. Add a project folder, then click **Save a version**. To go back: **Backups → Restore**.

WeKa is experimental: always keep a second copy. Windows and Mac are not supported yet. The app follows your computer's language (French or English).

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
