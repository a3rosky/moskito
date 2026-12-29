# Architecture

Comment Moskito est construit. Les règles de contribution sont dans les `AGENTS.md`
(racine, `src/mRemoteNG.Core/`, `src/Moskito/`) ; ce document décrit les pièces et
leurs rapports.

## Vue d'ensemble

L'application livrée est un workspace Rust (`crates/`). Son interface est une page web
embarquée dans le binaire.

```
┌──────────────────────────────────────────────────────────────┐
│ Fenêtre native (tao + wry) ou navigateur                     │
│ crates/moskito-webui/web : HTML, CSS, JavaScript             │
└──────────────┬───────────────────────────────────────────────┘
               │ API REST + WebSocket (127.0.0.1, jeton)
┌──────────────▼───────────────────────────────────────────────┐
│ moskito-webui : serveur local, modèle d'état, sessions       │
└───┬──────────────┬──────────────┬──────────────┬─────────────┘
    ▼              ▼              ▼              ▼
 moskito-core   moskito-net    moskito-rdp
 (modèle,       moskito-       (IronRDP)
  confCons,     terminal
  coffre)       (SSH, Telnet)
    ▲
 moskito-sync (synchro « Serveur Moskito »)
```

`moskito-app` produit le binaire `Moskito`. `moskito-tools` (coffre Bitwarden,
lanceurs d'outils) n'est plus appelé par l'application.

## Serveur local — `crates/moskito-webui`

- Écoute sur `127.0.0.1`, port aléatoire ; un jeton tiré à chaque lancement est exigé
  sur l'API et les WebSockets.
- `serveur` (routes), `api` (handlers), `modele` (coffre, options, enregistrement),
  `sessions`, `sync`, `dto`.
- Toute modification est enregistrée automatiquement (passage toutes les 2 s).
- `fichiers` : gestionnaire SFTP (les transferts vont de disque à disque, la page
  n'affiche que l'avancement).
- La page : `app.js`, `fichiers.js` (fichiers et éditeur), `outils.js` (verrou,
  palette, vue partagée), en scripts simples partageant la portée globale.

## Sessions

| Protocole | Fonctionnement |
|---|---|
| SSH, Telnet | `moskito-net` (clé du serveur SSH vérifiée) ; les octets alimentent l'émulateur `moskito-terminal` côté serveur, la grille part vers l'onglet en JSON |
| RDP | `moskito-rdp` (IronRDP) ; les rectangles modifiés partent en binaire vers un canvas |

Les autres protocoles d'un fichier `confCons.xml` sont lus et réécrits sans perte, mais
ne s'ouvrent pas.

## Modèle et coffre — `crates/moskito-core`

- `model` : arbre, héritage dossier → connexion, protocoles ; `arbre` : mutations.
- `confcons` : lecture v2.5 → v2.9 (clair ou chiffré), écriture v2.9.
- `coffre` : **fichier unique `moskito.dat`** (AES-256-GCM, clé Argon2id ; les coffres
  antérieurs à la 1.5.3, en PBKDF2, restent lisibles) contenant la
  configuration au format confCons et les identifiants. Écriture atomique ; si le
  fichier a changé sur disque entre-temps, sa version est d'abord copiée en
  `moskito.dat.conflict-<date>`.
- `vault`, `credential` : ancien coffre `vault.enc` et références `MoskitoCredential`.
  Au premier déverrouillage sans `moskito.dat`, les anciens `connections.xml` et
  `vault.enc` sont importés puis conservés en `.bak`.
- `options` : `options.json`, propre à chaque machine.

Le mot de passe du coffre est demandé à l'ouverture. La mémorisation facultative
(30 jours) le confie au trousseau du système ; `souvenir.json` ne porte que la date
d'expiration.

## Synchro

Les trois modes se choisissent dans les paramètres :

- **Désactivé** : `moskito.dat` est dans le dossier de configuration.
- **Dossier partagé** : `moskito.dat` vit directement dans ce dossier ; la réplication
  est faite par le client de fichiers. « Importer » relit le fichier.
- **Serveur Moskito** : `moskito-sync` envoie `moskito.dat` comme blob unique, chiffré
  une seconde fois côté client, vers `src/Moskito.SyncServer` (.NET). Un envoi suit
  chaque enregistrement ; l'import est déclenché depuis l'interface.

## Référence .NET — `src/`

`src/mRemoteNG.Core` (portage du noyau mRemoteNG v1.78.2-dev), `src/Moskito` (UI
Avalonia) et `tests/` restent dans le dépôt comme référence de compatibilité. Voir
leurs `AGENTS.md`.

## Tests, outils et packaging

- Tests Rust dans `crates/*/tests` et dans les modules ; xunit dans
  `tests/mRemoteNG.Core.Tests`. Toute correction a un test qui échouait avant elle.
- `tools/make-assets.py` — logo et icônes (jamais édités à la main).
- `packaging/rust/` — paquets de l'application livrée ([détails](rust-packaging.md)).
- CI : `rust-ci.yml` (build, tests, clippy, paquets) et `ci.yml` (.NET), sur Linux et
  Windows ; `release-rust.yml` sur tag `v*`.

## Invariants à ne jamais casser

1. Compatibilité `confCons.xml` v2.5 → v2.9 (aller-retour testé).
2. Le coffre et les blobs de synchro ne contiennent aucun mot de passe en clair.
3. L'application reste utilisable **hors ligne** (la synchro n'est jamais bloquante).
4. Zéro donnée réelle dans le dépôt (voir skill `anonymisation`).
5. Interface et échanges en français ; chemins affichés abrégés en « ~ ».
