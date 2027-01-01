# Installer WeKa

## Ubuntu : 3 étapes

1. [Téléchargez WeKa](https://github.com/mbale369/Projet_WeKa/releases/download/v0.4.0/weka_0.4.0_amd64.deb).
2. Double-cliquez sur le fichier, puis sur **Installer**. Ubuntu demande votre mot de passe : c'est normal.
3. Ouvrez **WeKa** depuis le menu des applications.

### Le double-clic ne marche pas ?

Ouvrez le **Terminal**, copiez cette ligne, puis appuyez sur Entrée :

```sh
cd "$(xdg-user-dir DOWNLOAD)" && sudo apt install ./weka_0.4.0_amd64.deb
```

## Mettre à jour

Téléchargez le nouveau fichier et installez-le de la même façon. Vos projets et vos sauvegardes restent en place.

Le numéro peut rester 0.4.0 : la [page de téléchargement](https://github.com/mbale369/Projet_WeKa/releases/tag/v0.4.0) indique la date de la dernière mise à jour.

## Désinstaller

```sh
sudo apt remove weka
```

Vos projets, votre historique et vos sauvegardes ne sont pas effacés.

## Quel disque utiliser ?

Clé USB, carte mémoire, disque externe : **branchez, puis cliquez sur Utiliser ce disque**. Il n'y a rien à formater, et vos fichiers déjà présents ne sont pas touchés.

| Format du disque | WeKa fonctionne ? |
|---|---|
| exFAT | ✅ Essayé sur une vraie carte mémoire |
| FAT32, NTFS, ext4 | ✅ Essayé sur des disques simulés |
| Autres | 🟡 WeKa essaie le disque, puis l'accepte ou le refuse |

- **Éjectez toujours le disque avant de le retirer.** C'est encore plus important en exFAT et FAT32 : ces formats supportent mal un retrait brutal.
- **Disque en lecture seule ?** Vérifiez le petit verrou de la carte. Pour un disque Windows, éteignez Windows complètement, puis rebranchez-le.
- **Deuxième disque dans l'ordinateur ?** Il apparaît dans la page **Disques**. Utilisez-le seulement si vos projets sont sur un autre disque.

## Sauvegarder de gros fichiers

Vidéos, plans 3D, photos : utilisez le mode **Snapshot**.

1. Dans **Disques → Options avancées**, cliquez sur **Activer les copies chiffrées**.
2. Choisissez un mot de passe et **notez-le ailleurs**. Sans lui, vos fichiers peuvent être perdus.
3. Dans **Ajouter un projet → Options avancées**, choisissez **Snapshot**.

Si votre dossier contient des raccourcis (liens symboliques), WeKa les montre. Cliquez sur **Laisser ces raccourcis de côté**.

Limite : 2 Gio et 100 000 fichiers par projet. La première copie peut prendre plusieurs minutes : laissez le disque branché.

## Windows et Mac

**WeKa ne s'installe pas encore sur Windows ni sur Mac.** Une partie du code s'y compile, mais la sauvegarde y est bloquée exprès : elle n'a pas été testée sur de vraies machines, et une sauvegarde non testée est dangereuse.

## Problèmes fréquents

| Problème | Solution |
|---|---|
| WeKa ne voit pas mon disque | Ouvrez-le une fois dans **Fichiers**, puis revenez dans WeKa. |
| « Ce disque est en lecture seule » | Voir [quel disque utiliser](#quel-disque-utiliser-). |
| « Des changements non enregistrés » | Cliquez d'abord sur **Enregistrer une version**. |
| « … ne seront PAS sauvegardés » | Le fichier `.gitignore` les écarte. Utilisez le mode [Snapshot](#sauvegarder-de-gros-fichiers) pour tout garder. |
| « La copie a pris trop de temps » | Vérifiez que le disque est bien branché, puis recommencez. |
| WeKa est en anglais | **Settings → Language → Français**. |

## Vérifier le téléchargement (facultatif)

Téléchargez aussi [SHA256SUMS](https://github.com/mbale369/Projet_WeKa/releases/download/v0.4.0/SHA256SUMS), qui contient l'empreinte du fichier. Cette commande doit répondre `OK` :

```sh
cd "$(xdg-user-dir DOWNLOAD)" && sha256sum -c SHA256SUMS
```
