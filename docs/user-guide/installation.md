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

## Mon disque est-il au bon format ?

WeKa a besoin d'un disque externe au format **ext4**. Beaucoup de disques neufs sont en exFAT ou NTFS.

1. Branchez le disque et ouvrez WeKa.
2. S'il convient, le bouton **Utiliser ce disque** apparaît. Sinon, WeKa affiche son format.

> ⚠️ **Changer le format efface tout le disque.** Copiez d'abord son contenu ailleurs. En cas de doute, demandez de l'aide.

Le changement se fait avec l'application **Disques** d'Ubuntu : choisissez le disque, puis *Formater* et le type *Ext4*.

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
| « Ce disque est au format exfat » | Voir [le format du disque](#mon-disque-est-il-au-bon-format-). |
| « Des changements non enregistrés » | Cliquez d'abord sur **Enregistrer une version**. |
| « … ne seront PAS sauvegardés » | Le fichier `.gitignore` les écarte. Utilisez le mode [Snapshot](#sauvegarder-de-gros-fichiers) pour tout garder. |
| « La copie a pris trop de temps » | Vérifiez que le disque est bien branché, puis recommencez. |
| WeKa est en anglais | **Settings → Language → Français**. |

## Vérifier le téléchargement (facultatif)

Téléchargez aussi [SHA256SUMS](https://github.com/mbale369/Projet_WeKa/releases/download/v0.4.0/SHA256SUMS), qui contient l'empreinte du fichier. Cette commande doit répondre `OK` :

```sh
cd "$(xdg-user-dir DOWNLOAD)" && sha256sum -c SHA256SUMS
```
