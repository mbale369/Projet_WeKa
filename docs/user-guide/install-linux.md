# Installation locale Linux — construction optimisée 0.4.0

Installation pour un seul utilisateur, sans `sudo`, service ni démarrage automatique.
Version expérimentale : ne pas en faire l'unique sauvegarde. Pour le paquet publié, voir
[l'installation simple](installation.md).

## Construire
```sh
export PATH="$HOME/.cargo/bin:$PATH"
npm --prefix apps/desktop run build
CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 cargo build --release --locked --offline \
  -p weka-cli -p weka-mcp-server -p weka-desktop \
  --features weka-desktop/native,weka-desktop/custom-protocol
```
Construire l'interface avant Rust : le binaire embarque `apps/desktop/dist`.
Mesuré le 2026-12-25 : 5 min 33 s, environ 1,4 Gio ajoutés dans `target/`.

## Emplacements
| Chemin | Rôle |
|---|---|
| `~/.local/share/weka-tools/weka/0.4.0/` | `weka-desktop`, `weka`, `weka-mcp` et `SHA256SUMS` |
| `~/.local/bin/weka`, `weka-desktop`, `weka-mcp` | liens vers cette version |
| `~/.local/share/applications/dev.weka.desktop.desktop` | entrée du menu |
| `~/.local/share/icons/hicolor/{scalable,128x128}/apps/dev.weka.desktop.*` | icônes |
| `~/.local/share/weka-tools/weka/0.4.0/weka-dossiers.svg` | image utilisée par l'entrée du menu ; changer son nom si le logo change, car GNOME garde l'ancienne en mémoire |
| `~/.local/share/weka/` | catalogue et profil WebView, créés au premier lancement |

`weka-mcp` est copié mais n'est relié à aucun agent. Kopia 0.23.1 reste à son
emplacement épinglé, voir [preuve Kopia](../setup/kopia-proof.md).

## Vérifier
```sh
cd ~/.local/share/weka-tools/weka/0.4.0 && sha256sum -c SHA256SUMS
weka --version
gtk-launch dev.weka.desktop.desktop
```

## Désinstaller
Retirer le dossier de version, les trois liens, l'entrée du menu et les deux icônes.
Ne pas retirer `~/.local/share/weka/` ni un vault sans l'avoir décidé séparément :
ils contiennent l'historique et les versions. Désinstallation décrite, non testée.
