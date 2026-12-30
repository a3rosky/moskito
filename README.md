<p align="center">
  <img src="moskito-logo.png" alt="Logo Moskito" width="120">
</p>

<h1 align="center">Moskito</h1>

<p align="center">
  <b>Toutes vos connexions distantes dans une seule fenêtre : SSH, Telnet et RDP.</b><br>
  Pour Linux et Windows. Libre, utilisable hors ligne, écrit en Rust.
</p>

<p align="center">
  <a href="https://github.com/a3rosky/moskito/releases/latest"><img alt="Dernière version" src="https://img.shields.io/github/v/release/a3rosky/moskito?style=for-the-badge&label=t%C3%A9l%C3%A9charger&color=0a7fc2"></a>
  <img alt="Linux et Windows" src="https://img.shields.io/badge/Linux%20%C2%B7%20Windows-0b1b33?style=for-the-badge">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-0b1b33?style=for-the-badge&logo=rust&logoColor=white">
  <a href="LICENSE"><img alt="Licence GPL v2 ou ultérieure" src="https://img.shields.io/badge/licence-GPL%20v2%2B-0b1b33?style=for-the-badge"></a>
</p>

<p align="center">
  <a href="#-télécharger">Télécharger</a> ·
  <a href="#-ce-que-fait-moskito">Fonctions</a> ·
  <a href="CHANGELOG.md">Nouveautés</a> ·
  <a href="ROADMAP.md">Feuille de route</a> ·
  <a href="SECURITY.md">Sécurité</a>
</p>

<p align="center">
  <img src="docs/main-window.png" alt="Moskito : arbre de connexions à gauche, terminal SSH dans un onglet, propriétés de la connexion et barre de métriques" width="100%">
</p>

Moskito reprend le confort de **mRemoteNG** (un arbre de connexions, des onglets, des
réglages hérités par dossier) et l'apporte sur Linux comme sur Windows. Vos fichiers
`confCons.xml` s'importent tels quels.

## ✨ Ce que fait Moskito

| | |
|---|---|
| 🗂️ **Ranger** | Dossiers réorganisables à la souris, héritage dossier → connexion, recherche instantanée |
| 🖥️ **Se connecter** | SSH et Telnet dans un vrai terminal VT100/xterm, RDP dessiné dans l'onglet ; connexion rapide, palette Ctrl+K, vue partagée (onglets glissés vers un bord) |
| 🔀 **Traverser** | Passerelle RDP, tunnel à travers une connexion SSH, redirections de ports |
| 📁 **Échanger** | Gestionnaire et éditeur de fichiers, en SFTP et vers les PC Windows en RDP ; presse-papiers, son, lecteurs et imprimante en RDP |
| 🔐 **Protéger** | Connexions et mots de passe dans un seul fichier chiffré (AES-256-GCM) |
| 🔄 **Emporter** | Dossier partagé (Nextcloud, Syncthing…) ou serveur de synchro auto-hébergé |
| 📥 **Reprendre** | Import `confCons.xml` (v2.5 à v2.9) et CSV ; export chiffré, ou lisible sans mots de passe |

La passerelle RDP et les redirections RDP n'ont pas encore été essayées sur un serveur réel.

## 📸 En images

<table>
<tr>
<td width="50%"><img src="docs/theme-nuit.png" alt="Thème Nuit avec une session SSH ouverte" width="100%"><br><p align="center"><sub>Thème Nuit (cinq thèmes au choix)</sub></p></td>
<td width="50%"><img src="docs/properties-panel.png" alt="Propriétés avancées d'une connexion SSH : général, authentification, terminal, tunnels, SFTP" width="100%"><br><p align="center"><sub>Tous les réglages d'une connexion</sub></p></td>
</tr>
<tr>
<td width="50%"><img src="docs/settings-window.png" alt="Fenêtre des paramètres, page Apparence" width="100%"><br><p align="center"><sub>Paramètres : apparence, connexions, synchro, sauvegarde</sub></p></td>
<td width="50%" valign="middle">

**Et aussi**

- mémorisation facultative du mot de passe du coffre (30 jours, dans le trousseau du système, ou par empreinte / Windows Hello) ;
- verrouillage après inactivité ou avec la session du poste, sans couper les sessions ;
- zone de notification ;
- copies de sauvegarde automatiques ;
- interface en français ou en anglais.

</td>
</tr>
</table>

<sub>Toutes les captures utilisent des données de démonstration.</sub>

## 📦 Télécharger

Les paquets sont sur la page [**Releases**](https://github.com/a3rosky/moskito/releases/latest).
Sous Linux, il faut glibc 2.38 ou plus récent (Ubuntu 24.04, Linux Mint 22, Debian 13).

**Debian, Ubuntu, Linux Mint**

```sh
sudo apt install ./moskito-1.5.4-amd64.deb
```

**Fedora**

```sh
sudo dnf install ./moskito-1.5.4-1.x86_64.rpm
```

**Windows** : lancer `moskito-1.5.4-win-x64-setup.exe` (installation pour le compte courant,
sans droits d'administrateur), ou décompresser `moskito-1.5.4-win-x64.zip` et lancer
`Moskito.exe`. L'installateur n'est pas encore signé : si Windows le refuse, prendre
l'archive, portable.

Le fichier `SHA256SUMS` de chaque version permet de vérifier le téléchargement.

## 🚀 Premiers pas

1. Au premier lancement, choisir le mot de passe du coffre. Il n'est pas récupérable en cas d'oubli.
2. Créer une connexion avec **＋**, ou importer un fichier par *Fichier → Importer des connexions*.
3. Double-cliquer sur la connexion pour l'ouvrir dans un onglet.

## 🔄 Synchroniser plusieurs machines (facultatif)

Le plus simple est de placer le coffre dans un dossier partagé. Sinon, héberger le petit
[serveur de synchro](src/Moskito.SyncServer/README.md), qui ne voit que des données chiffrées.

## 🛠️ Compiler

```sh
cargo build --release -p moskito-app                    # binaire target/release/Moskito
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

Sous Linux, installer d'abord `libwebkit2gtk-4.1-dev`, `libgtk-3-dev` et `libdbus-1-dev`.

| Documentation | Contenu |
|---|---|
| [Architecture](docs/architecture.md) | Serveur local, sessions, coffre, synchro |
| [Workspace Rust](docs/rust.md) | Rôle de chaque crate, formats de fichiers |
| [Paquets](docs/rust-packaging.md) | `.deb`, `.rpm`, archive et installateur Windows |

Le dossier `src/` contient le code .NET d'origine, gardé comme référence de compatibilité.

## 🤝 Contribuer

Les règles sont dans [`AGENTS.md`](AGENTS.md). La plus importante : **aucune donnée
réelle** (identifiant, machine, client, adresse, chemin) dans le code, les tests, les
captures ou les messages de commit. Utiliser `Exemples`, `user-demo`, `demo.example`, `127.0.0.1`.

Une faille de sécurité se signale [en privé](SECURITY.md).

## 📄 Licence et crédits

Moskito est publié sous **GPL version 2 ou ultérieure** ([v2](LICENSE),
[v3](licenses/GPL-3.0.txt)). Les paquets publiés intègrent des composants sous
Apache 2.0 : ils se distribuent selon la **GPL v3**. Il s'appuie sur
[mRemoteNG](https://mremoteng.org/) : `src/mRemoteNG.Core/` est un portage de son noyau,
et le code source complet est inclus. Détail dans [ATTRIBUTION.md](ATTRIBUTION.md).
mRemoteNG est une marque de ses auteurs ; Moskito n'y est pas affilié.
