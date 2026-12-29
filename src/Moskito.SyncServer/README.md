# Moskito.SyncServer — serveur de synchro auto-hébergé

Petit serveur REST (Minimal API .NET 10) qui stocke les blobs de configuration
Moskito (connexions, coffre, options) pour la synchronisation multi-machines.
**Le serveur ne voit que des données déjà chiffrées côté client** (AES-GCM) : il
ne peut pas lire les connexions ni les mots de passe. Il ne fait que versionner
et redistribuer des paquets opaques.

> Pas besoin de serveur ? Moskito sait aussi synchroniser via un simple
> **dossier partagé** (Google Drive, Nextcloud, Syncthing, SMB…) : mode
> « Dossier partagé » dans Paramètres → Synchro. Le présent serveur correspond
> au mode « Serveur Moskito ».

## Installation avec Docker — 3 commandes

```sh
git clone <ce-dépôt> moskito && cd moskito/src/Moskito.SyncServer
printf 'MOSKITO_SYNC_TOKEN=%s\n' "$(openssl rand -hex 32)" > .env   # jeton fort, à conserver
docker compose up -d                                                # http://<hôte>:5210
```

Côté client Moskito : Paramètres → Synchro → mode « Serveur Moskito », URL
`http://<hôte>:5210`, même jeton que dans `.env`.

Détails :

* `Dockerfile` multi-stage : construction sur image SDK, exécution sur image
  ASP.NET Alpine minimale, **processus non-root** (uid 10001), sonde
  `/health`, volume `/data` pour les blobs.
* `docker-compose.yml` d'exemple : jeton en variable d'environnement (jamais
  codé en dur), volume `moskito-sync-data`, port **5210**.
* Construire l'image à la main : `./packaging/docker/build.sh` (depuis la
  racine du dépôt) ou `docker build -t moskito-sync src/Moskito.SyncServer`.
* Mise à jour : `docker compose pull && docker compose up -d` (ou rebuild).

## API

| Méthode | Chemin | Rôle |
|---|---|---|
| `GET` | `/health` | Sonde de disponibilité (sans jeton) |
| `GET` | `/api/blobs` | Métadonnées : `[{ name, version, updated }]` |
| `GET` | `/api/blobs/{name}` | Contenu binaire + `ETag` / `X-Blob-Version` |
| `PUT` | `/api/blobs/{name}` | Écriture conditionnelle `If-Match: <version>` ; réponse = nouvelle version |
| `PUT` | `/api/blobs/{name}` avec `If-Match: 0` | Création uniquement (échec si le blob existe déjà) |

* Authentification : `Authorization: Bearer <jeton>` sur `/api/*` (401 sinon).
* Conflit (`If-Match` obsolète) : **412 Precondition Failed** avec la version
  courante dans le corps — le client réconcilie ensuite (voir la section
  Synchronisation du README principal).
* Les noms de blobs acceptés : `a-z 0-9 . _ -` (64 max.), ex. `connections`,
  `vault`, `options`.
* Version par blob, monotone, démarrant à 1 ; écriture atomique (fichier
  temporaire puis renommage) — jamais de version en demi-teinte.

## Démarrage (variante binaire, sans Docker)

```sh
# Jeton obligatoire (sinon jeton aléatoire affiché au démarrage) :
export MOSKITO_SYNC_TOKEN="jeton-demo"          # à remplacer par votre jeton
export MOSKITO_SYNC_DATA="/var/lib/moskito-sync"

dotnet run --project src/Moskito.SyncServer -- --urls http://0.0.0.0:5210
```

Arguments : `--token <jeton>`, `--token-file <fichier>`, `--data <répertoire>`,
`--urls <url>`, `--quiet` (pas de journal des requêtes).
Variables : `MOSKITO_SYNC_TOKEN`, `MOSKITO_SYNC_DATA`, `ASPNETCORE_URLS`.

Par défaut le serveur n'écoute que sur `http://127.0.0.1:5210` ; utilisez
`--urls http://0.0.0.0:5210` pour le réseau local et **derrière un reverse
proxy HTTPS** (Caddy, nginx) pour Internet — le jeton Bearer et les blobs
doivent transiter sous TLS.

### Publication mono-fichier

```sh
~/.dotnet/dotnet publish src/Moskito.SyncServer/Moskito.SyncServer.csproj \
    -c Release -r linux-x64 --self-contained true -p:PublishSingleFile=true \
    -o publish/Moskito.SyncServer

# Résultat : un unique exécutable publish/Moskito.SyncServer/Moskito.SyncServer
./publish/Moskito.SyncServer/Moskito.SyncServer --data /var/lib/moskito-sync --urls http://0.0.0.0:5210
```

## Service systemd d'exemple

Fichier `moskito-sync.service` (à copier dans `/etc/systemd/system/`) :

```ini
[Unit]
Description=Moskito SyncServer — synchronisation de la configuration Moskito
After=network.target

[Service]
Type=simple
User=moskito-sync
Environment=MOSKITO_SYNC_TOKEN=jeton-demo
Environment=MOSKITO_SYNC_DATA=/var/lib/moskito-sync
ExecStart=/opt/moskito-sync/Moskito.SyncServer --urls http://0.0.0.0:5210
Restart=on-failure
RestartSec=5

[Install]
WantedBy=multi-user.target
```

```sh
sudo systemctl enable --now moskito-sync
sudo journalctl -u moskito-sync -f      # journal minimal (une ligne par requête)
```

Préférez `EnvironmentFile=/etc/moskito-sync.env` (fichier privé, mode 600) pour
le jeton plutôt qu'une ligne `Environment=` lisible par `systemctl show`.
L'arrêt propre (Ctrl+C, `systemctl stop`, SIGTERM) est assuré par Kestrel.

## Sécurité

* **Jeton fort** : 32 octets aléatoires minimum — `openssl rand -hex 32` —
  différent par site, gardé secret. Comparaison en temps constant côté serveur ;
  sans jeton valide, aucune donnée n'est lisible ni accessible (401).
* **HTTPS obligatoire hors localhost** : le jeton Bearer et les blobs circulent
  en clair en HTTP. Derrière un reverse proxy qui termine le TLS — le plus
  simple est [Caddy](https://caddyserver.com) :

  ```
  sync.demo.example {
      reverse_proxy 127.0.0.1:5210
  }
  ```

  ou nginx (`proxy_pass http://127.0.0.1:5210;` avec `proxy_set_header
  Authorization $http_authorization;`). Exposez alors **443**, pas 5210.
* **Réseau** : sans proxy, réservez le port 5210 au réseau local (pare-feu,
  VPN, SSH tunneling) — jamais en exposition publique en HTTP.
* **Ce que le serveur voit** : uniquement des paquets chiffrés côté client
  (AES-GCM, clé dérivée du mot de passe maître) ; une copie intégrale du
  volume `/data` est inutilisable sans le secret de synchro.
* **Sauvegarde** : sauvegardez le volume `moskito-sync-data` (ou le répertoire
  `--data`) — c'est la seule donnée du serveur. Les clients restent
  utilisables hors ligne et rejouent leur file d'attente.

## Tests

La mécanique de version / `If-Match` est couverte par les tests xunit du dépôt
(`BlobStoreTests`, `SyncServerHttpTests` dans `tests/mRemoteNG.Core.Tests/`) :
`~/.dotnet/dotnet test tests/mRemoteNG.Core.Tests/mRemoteNG.Core.Tests.csproj`.
