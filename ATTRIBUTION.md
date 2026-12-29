# Crédits et composants tiers

## Licence

Moskito est publié sous **GPL version 2 ou ultérieure** (`GPL-2.0-or-later`).
mRemoteNG se dit publié « sous la GNU General Public License (GPL) » sans préciser
de version ; la GPL (article 9 de la v2) permet alors de choisir toute version.
Les paquets intègrent des composants sous Apache 2.0, compatible avec la v3 mais
pas avec la v2 seule : ils se distribuent selon la [GPL v3](licenses/GPL-3.0.txt).

Tout actif non-code de ce dépôt a une ligne ici (chemin, auteur, source, licence).

## Code dérivé

| Composant | Origine | Licence |
|---|---|---|
| `src/mRemoteNG.Core/` | Noyau de [mRemoteNG](https://mremoteng.org/) v1.78.2-dev, porté (shims portables dans `Shims/`) | GPL (version non précisée), reprise en v2 ou ultérieure |
| `src/Moskito/Assets/Toolbar/` | Icônes de barre d'outils des ressources de mRemoteNG | GPL (v2 ou ultérieure) |
| Modèle `confCons.xml` | Format de fichier de mRemoteNG (compatibilité v2.5 → v2.9) | — |

Le code source complet du noyau dérivé est inclus dans ce dépôt, conformément à la GPL.

## Actifs graphiques

| Actif | Origine | Licence |
|---|---|---|
| `moskito-logo*.png`, `crates/moskito-webui/web/logo.png`, `src/Moskito/Assets/moskito.*` | Logo du projet, traité par `tools/make-assets.py` | GPL v2 ou ultérieure |
| `src/Moskito/Assets/Icons*` | Jeu d'icônes hérité de mRemoteNG, et icônes ajoutées par script | GPL v2 ou ultérieure |
| `src/Moskito/Assets/avalonia-logo.ico` | Icône du gabarit [Avalonia](https://github.com/AvaloniaUI/Avalonia) | MIT |
| `docs/*.png` | Captures d'écran du projet (données de démonstration) | GPL v2 ou ultérieure |

L'interface livrée utilise les polices du système et n'en embarque aucune.

## Dépendances de l'application (Rust)

| Crates | Rôle | Licence |
|---|---|---|
| [IronRDP](https://github.com/Devolutions/IronRDP) (`ironrdp-*`) | Client RDP | MIT ou Apache-2.0 |
| [russh](https://github.com/Eugeny/russh), `russh-sftp` | SSH et SFTP | Apache-2.0 |
| [tokio](https://tokio.rs/), [axum](https://github.com/tokio-rs/axum) | Exécution asynchrone, serveur local | MIT |
| [wry](https://github.com/tauri-apps/wry), [tao](https://github.com/tauri-apps/tao), `tray-icon` | Fenêtre native et zone de notification | Apache-2.0 ou MIT |
| [rustls](https://github.com/rustls/rustls), RustCrypto (`aes-gcm`, `pbkdf2`, `sha2`…) | TLS et chiffrement | MIT ou Apache-2.0 (rustls : aussi ISC) |
| `serde`, `quick-xml`, `ureq`, `uuid`, `chrono`, `tracing`, `image`, `arboard` | Formats et utilitaires | MIT ou Apache-2.0 (`quick-xml`, `tracing` : MIT) |
| `encoding_rs` | Encodages de texte | (Apache-2.0 ou MIT) et BSD-3-Clause |

La liste complète, avec les versions et les textes de licence, est dans
[`THIRD-PARTY-LICENSES.txt`](THIRD-PARTY-LICENSES.txt), joint à chaque paquet
(régénéré par `tools/make-notices.py`).

## Dépendances de la référence .NET (NuGet)

| Paquet | Rôle | Licence |
|---|---|---|
| [Avalonia](https://github.com/AvaloniaUI/Avalonia) (+ Fluent, Fonts.Inter) | UI multiplateforme | MIT |
| [CommunityToolkit.Mvvm](https://github.com/CommunityToolkit/dotnet) | MVVM | MIT |
| [SSH.NET](https://github.com/sshnet/SSH.NET) | Client SSH | MIT |
| [Newtonsoft.Json](https://github.com/JamesNK/Newtonsoft.Json) / `System.Text.Json` | Sérialisation JSON | MIT |
| [Microsoft.Data.Sqlite](https://www.nuget.org/packages/Microsoft.Data.Sqlite) | Stockage du serveur de synchro | MIT |

Les licences complètes sont dans les paquets NuGet restaurés à la compilation.

## Outils externes appelés (non embarqués)

| Outil | Usage | Licence |
|---|---|---|
| `xdg-utils` | Ouverture des liens sous Linux | MIT |

La référence .NET peut aussi appeler FreeRDP, TigerVNC et la CLI Bitwarden.

## Remerciements

L'équipe et les contributeurs de **mRemoteNG** (et de mRemote d'origine) pour des
années de travail dont ce projet reprend l'architecture et la compatibilité de
fichier. mRemoteNG est une marque de ses auteurs ; Moskito n'y est pas affilié.
