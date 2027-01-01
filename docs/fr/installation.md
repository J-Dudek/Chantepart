# Installer Chantepart

[← Retour au README](../../README.md) · [English](../en/installation.md)

## Configuration minimale

| | Minimum | Conseillé |
|---|---|---|
| Système | Windows 10 à jour ou Windows 11 ; Linux sorti depuis 2022 (Ubuntu 22.04, Debian 12, Fedora…) | |
| Processeur | Intel ou AMD, 64 bits, 2 cœurs | 4 cœurs |
| Mémoire vive | 4 Go | 8 Go |
| Disque | 600 Mo, ou 1,3 Go avec les paroles | |
| Écran | 1024 × 768 | 1440 × 900 |
| Internet | à l'installation et à la première utilisation | |

Il n'y a pas de version pour Mac, ni pour les processeurs ARM. Aucune carte graphique n'est nécessaire.

Sur un petit processeur à 2 cœurs, une chanson de 3 minutes demande environ 3 minutes d'analyse, et une page de
partition une demi-minute.

## Choisir un fichier

Tout se trouve sur la [page des versions](https://github.com/J-Dudek/Chantepart/releases/latest). Il n'y a rien à
compiler.

| Système | Version installée | Version portable |
|---|---|---|
| Windows | `windows-x64-setup.exe` | `windows-x64-portable.zip` |
| Ubuntu, Debian, Mint | `linux-x64.deb` | `linux-x64-portable.tar.gz` |
| Fedora | `linux-x64.rpm` | `linux-x64-portable.tar.gz` |

- **Version installée** : elle a sa place dans le menu, ouvre les projets `.chantepart` d'un double-clic et se met
  à jour elle-même. Sous Windows, elle s'installe sans droits d'administrateur. Sous Linux, ouvrez le paquet, ou
  tapez `sudo apt install ./Chantepart-….deb` (`sudo dnf install ./Chantepart-….rpm` sur Fedora).
- **Version portable** : décompressez l'archive où vous voulez, sur une clé USB par exemple, et lancez
  `Chantepart.exe` ou `Chantepart.AppImage`.

## Avertissement de Windows

Le programme n'est pas signé auprès de Microsoft : Windows peut afficher un avertissement (« Informations
complémentaires », puis « Exécuter quand même »).

L'application a besoin de WebView2, déjà présent sur Windows 11 et sur les Windows 10 à jour. L'installeur l'ajoute
s'il manque.

## Mises à jour

À chaque lancement, l'application demande à GitHub s'il existe une version plus récente, et vous la
propose. La version installée la télécharge, vérifie sa signature, l'installe et se rouvre ; sous Linux, le système
demande votre mot de passe. La version portable ouvre la page de téléchargement : remplacez le programme, et
gardez le dossier `donnees-chantepart`. Rien d'autre n'est envoyé, et la case au bas de l'accueil coupe cette
recherche.

## Désinstaller

Passez par les paramètres de Windows, ou par `sudo apt remove chantepart` (`sudo dnf remove
chantepart`). Vos projets restent. Les modèles et les réglages aussi : sous Windows, la désinstallation propose
de les effacer ; sous Linux, supprimez `~/.local/share/fr.byj6n.chantepart`. Une version portable s'efface avec son
dossier.

## Ce qui est téléchargé

Au premier morceau, l'application télécharge ses deux modèles d'analyse (112 Mo) ; à la première partition, le
moteur de lecture (116 Mo). Leur empreinte est vérifiée. Sur un poste sans accès à GitHub, ces fichiers peuvent
être importés à la main.

## Où sont les données

La version portable range tout dans `donnees-chantepart`, à côté d'elle, tant que `portable.txt`
(Windows) ou ce dossier (Linux) s'y trouve, bibliothèque comprise. La version installée utilise votre dossier
personnel, et range la bibliothèque dans « Documents/Chantepart ».
