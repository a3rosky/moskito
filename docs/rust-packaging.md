# Packaging Rust — `docs/rust-packaging.md`

Construction des paquets de l'application Rust (`crates/moskito-app`, binaire
`Moskito` / `Moskito.exe`) : `.deb`, `.rpm`, archive Windows portable
et installateur Inno Setup. Le packaging .NET (`packaging/deb`, `packaging/rpm`,
`packaging/windows/moskito.iss`) reste la référence fonctionnelle pendant la
migration ; la variante Rust vit dans `packaging/rust/` et ne touche jamais au
.NET.

## Versionnement

Chaque version publiée incrémente le **correctif de 0.0.1** (1.0.1 → 1.0.2 →
1.0.3) ; une évolution importante incrémente le **mineur** (1.0.x → 1.1.0),
un changement majeur le **majeur** (→ 2.0.0). La version est unique : elle
vit dans les `Cargo.toml` des crates (affichée dans Aide → À propos) et dans
`MOSKITO_VERSION` de `.github/workflows/rust-ci.yml`. Pour publier : bump de
la version + section dans `CHANGELOG.md`, commit, puis `git tag v<x.y.z> &&
git push origin v<x.y.z>` — le workflow « Release Rust » construit et attache
les 5 paquets (`.deb`, `.rpm`, `.tar.gz`, `.zip`, `-setup.exe`) à la release.

## Licences

Chaque paquet joint `LICENSE` et `THIRD-PARTY-LICENSES.txt`. Ce dernier se
régénère par `python3 tools/make-notices.py` quand `Cargo.lock` change (un test
le vérifie).

## Fichiers

| Chemin | Rôle |
|---|---|
| `packaging/rust/build-linux.sh` | build release + arborescence + `.deb` (dpkg-deb) + variante `.rpm` |
| `packaging/rust/build-windows.ps1` | build win-x64 natif + `.zip` portable + installateur Inno (optionnel) |
| `packaging/rust/build-windows-cross.sh` | variante cross mingw depuis Linux (optionnelle) |
| `packaging/rust/moskito.spec` | spec RPM (binaire Rust) |
| `packaging/rust/nfpm.yaml` | config nfpm (repli si `rpmbuild` absent) |
| `packaging/rust/files/` | fichiers statiques du paquet (lanceur, entrée de menu, postinst/postrm) |
| `packaging/windows/moskito.nsi` | installateur NSIS, construit avec le zip croisé si `makensis` est présent |
| `packaging/windows/moskito-rust.iss` | installateur Inno Setup 6, construit sous Windows |
| `.github/workflows/rust-ci.yml` | CI : build/tests/clippy + paquets (ubuntu-latest, windows-latest) |
| `.github/workflows/release-rust.yml` | release sur tag `v*` : artefacts attachés à la release GitHub |

## Artefacts

| Cible | Artefact |
|---|---|
| Linux x86_64 | `packaging/dist/moskito-<version>-amd64.deb` |
| Linux (source RPM) | `packaging/dist/moskito-<version>-linux-x64.tar.gz` |
| Fedora/RHEL | `packaging/dist/moskito-<version>-1.x86_64.rpm` (si `rpmbuild` ou `nfpm`) |
| Windows x64 | `packaging/dist/moskito-<version>-win-x64.zip` (portable) |
| Windows (installateur) | `packaging/dist/moskito-<version>-win-x64-setup.exe` (Inno Setup) |

Les scripts `build-linux.sh` et `build-windows-cross.sh` rangent ensuite ces
fichiers dans `packaging/dist/a-tester/`, et déplacent ceux qu'ils remplacent dans
`packaging/dist/archives/<version>/` (sauf en intégration continue). Ce qui est en
ligne se garde dans `packaging/dist/publiees/<version>/`.

Tous les scripts sont **idempotents** (relançables, sorties remplacées) et
détectent les outils optionnels : seul `cargo` est obligatoire, plus
`dpkg-deb` pour le `.deb`. Si `crates/moskito-app/` n'existe pas encore, ils
s'arrêtent avec un message clair (le workspace Cargo ne contient pas encore
l'application).

## Version

`MOSKITO_VERSION` si défini, sinon la `version` de
`crates/moskito-app/Cargo.toml`, sinon `0.1.0`. Pour RPM, un éventuel
pré-release `x.y.z-dev` devient `x.y.z~dev` (RPM interdit `-` dans `Version`).

## Linux

### Prérequis

- `cargo` (rustup, chaîne `stable` de `rust-toolchain.toml`) ;
- `dpkg-deb` (paquet `dpkg`) ;
- optionnel : `rpmbuild` (paquet `rpm`/`rpm-build`) ou `nfpm` pour le `.rpm`,
  `python3` + Pillow pour régénérer les icônes.

### Commandes

```sh
./packaging/rust/build-linux.sh                    # .deb (+ .rpm si outil présent)
MOSKITO_VERSION=0.2.0 ./packaging/rust/build-linux.sh   # version forcée
```

Le script :

1. `cargo build --release -p moskito-app` (profil release strié du workspace) ;
2. assemble `publish/moskito-<version>/` :
   `usr/lib/moskito/Moskito` (binaire), `usr/bin/moskito` (lanceur),
   `usr/share/applications/moskito.desktop` (entrée de menu),
   icônes hicolor 48 + 256 px ;
3. construit le `.deb` avec `dpkg-deb --build --root-owner-group` (control
   généré : dépendances `libwebkit2gtk-4.1-0`, `libgtk-3-0`, `xdg-utils`) ;
4. variante `.rpm` : `rpmbuild -bb packaging/rust/moskito.spec` si présent,
   sinon `nfpm` (config `packaging/rust/nfpm.yaml` renseignée par `sed`),
   sinon simple message. Aucun téléchargement automatique.

### Arborescence installée

```
/usr/lib/moskito/Moskito        binaire autonome (cargo release)
/usr/bin/moskito                lanceur (exec /usr/lib/moskito/Moskito)
/usr/share/applications/moskito.desktop
/usr/share/icons/hicolor/48x48/apps/moskito.png
/usr/share/icons/hicolor/256x256/apps/moskito.png
```

`postinst`/`postrm` rafraîchissent les caches de menus/icônes (silencieux si
absents). Installation : `sudo apt install ./packaging/dist/a-tester/moskito-<v>-amd64.deb`
ou `sudo dnf install ./packaging/dist/a-tester/moskito-<v>-1.x86_64.rpm`.

### RPM : deux chemins

- **rpmbuild** : la spec `packaging/rust/moskito.spec` attend l'archive
  `moskito-<version>-linux.tar.gz` (dossier interne `moskito-<version>`) — le
  script monte cette source dans un `_topdir` temporaire, rien à faire à la
  main. La version se surcharge par `--define "moskito_version X"`.
- **nfpm** : `packaging/rust/nfpm.yaml` contient les marqueurs `@VERSION@` et
  `@ARCH@` remplacés par le script dans `publish/nfpm-rust.yaml` — ne pas
  appeler nfpm sur le fichier brut.

## Windows

### Build natif (référence)

Sur Windows (PowerShell 5.1 ou 7) :

```powershell
.\packaging\rust\build-windows.ps1                 # Moskito.exe + zip portable
.\packaging\rust\build-windows.ps1 -Installer      # + installateur Inno Setup
```

Prérequis : `cargo` (rustup, cible hôte `x86_64-pc-windows-msvc`, présente par
défaut) ; `-Installer` exige [Inno Setup 6](https://jrsoftware.org/isinfo.php)
(`iscc` dans le PATH ou `C:\Program Files (x86)\Inno Setup 6\`).

Sorties : `publish\Moskito-win-rust\` (application), `packaging\dist\moskito-<v>-win-x64.zip`,
et avec `-Installer` `packaging\dist\moskito-<v>-win-x64-setup.exe`
(`packaging\windows\moskito-rust.iss`, icône de l'installateur :
`src\Moskito\Assets\moskito.ico`).

### Cross-compilation depuis Linux (optionnelle)

```sh
./packaging/rust/build-windows-cross.sh
```

Prérequis : `gcc-mingw-w64-x86-64` (Debian/Ubuntu), rustup + cible
`x86_64-pc-windows-gnu` (ajoutée automatiquement si rustup est présent),
`zip` ou `7z`. Le script lie avec `x86_64-w64-mingw32-gcc`
(`CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER`) et produit le même
`moskito-<v>-win-x64.zip`. La cible `*-windows-gnu` est une commodité : la
cible de référence reste MSVC (build natif), et l'installateur Inno Setup se
construit de toute façon **sur Windows** (`iscc`).

## Icônes

Les icônes ne s'éditent **jamais à la main** : elles se régénèrent depuis
`moskito-logo.png` (racine) par `python3 tools/make-assets.py` (Pillow requis),
qui produit notamment :

- `packaging/flatpak/moskito-48.png`, `moskito-256.png` et les copies hicolor
  `packaging/deb/usr/share/icons/hicolor/{48x48,256x256}/apps/moskito.png`
  (utilisées par `build-linux.sh`) ;
- `src/Moskito/Assets/moskito.ico` (installateur Windows) ;
- les icônes d'arbre `src/Moskito/Assets/Icons*/`.

Pour ajouter une icône : modifier le logo source ou `tools/make-assets.py`,
relancer le script, puis vérifier que `build-linux.sh` trouve bien les deux
tailles hicolor (il les régénère lui-même si elles manquent et que Pillow est
installé). L'icône embarquée dans `Moskito.exe` (`.rc`/`winres`) relève du
crate `crates/moskito-app` et se référence dans `moskito-rust.iss` par
`SetupIconFile`.

## CI (`.github/workflows/rust-ci.yml`)

Déclencheurs : push et PR sur `main`. Deux jobs, `ubuntu-latest` et
`windows-latest`, exécutent les mêmes garde-fous :

```sh
cargo build --release -p moskito-app
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings   # 0 avertissement
```

puis construisent les paquets (`build-linux.sh` / `build-windows.ps1`) et
téléversent les artefacts (`moskito-linux-x64`, `moskito-win-x64`). Le cache
Cargo (`~/.cargo/registry`, `~/.cargo/git`, `target`) est indexé sur
`Cargo.lock`. Tant que `crates/moskito-app/` est absent, les jobs s'arrêtent
sur une erreur explicite — ils deviennent verts dès l'arrivée de l'app.

## Release (`.github/workflows/release-rust.yml`)

Sur tag `v*` (ex. `v0.2.0`) : création de la release GitHub (notes en français),
build Linux (`.deb` + archive) et Windows (`.zip`), puis attachement des
artefacts (`gh release upload --clobber`, rejouable).

```sh
git tag v0.2.0 && git push origin v0.2.0
```

La version est le tag sans le `v` (`MOSKITO_VERSION`). L'installateur Inno
Setup n'est pas produit en CI (Inno Setup est un outil Windows) : le builder
localement avec `build-windows.ps1 -Installer` et l'attacher à la main si
besoin.

## Checklist de release

1. **Tests** : `cargo test --workspace` et
   `cargo clippy --workspace --all-targets -- -D warnings` verts (la CI
   refait les deux sur Linux et Windows).
2. **Paquets** : `./packaging/rust/build-linux.sh` et
   `.\packaging\rust\build-windows.ps1` ; vérifier l'installation du `.deb`
   (icône du menu, lancement depuis le menu — jamais depuis le poste de
   travail, cf. règle QA distante d'`AGENTS.md`).
3. **Anonymisation** (skill `anonymisation`, obligatoire avant toute
   publication) : aucun identifiant réel (compte, machine, IP, chemin
   utilisateur, jeton) dans le code, les paquets, les notes de release, les
   noms d'artefacts, les messages de commit ni les captures. Démo = `Exemples`,
   `user-demo`, `demo.example`, `127.0.0.1`. La liste des motifs interdits se
   tient **hors dépôt** (fichier local gitignoré) et sert à l'audit
   d'historique décrit dans le skill.
4. **Paquet propre** : `dpkg-deb --contents` / `rpm -qlp` ne montrent que les
   chemins prévus (aucun fichier de démo, aucun chemin utilisateur) ;
   `dpkg-deb --info` relit la version, la description et le mainteneur
   (`Moskito project <moskito@localhost>`).
5. **Tag et release** : tag `vX.Y.Z` sur un commit dont la CI est verte ;
   relire les notes de release générées ; vérifier les noms d'artefacts.
6. **Après publication** : `CHANGELOG.md` / `ROADMAP.md` à jour, relecture
   GitHub (description du dépôt, titres des runs CI issus des sujets de commit).
