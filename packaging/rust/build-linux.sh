#!/bin/sh
# Construit les paquets Linux de Moskito (binaire Rust de crates/moskito-app).
#
#   ./packaging/rust/build-linux.sh
#
# Étapes :
#   1) cargo build --release -p moskito-app   (binaire « Moskito ») ;
#   2) arborescence finale publish/moskito-<version>/ (usr/lib/moskito, usr/bin,
#      entrée de menu, icônes hicolor 48 + 256 px) ;
#   3) .deb via dpkg-deb --build --root-owner-group (obligatoire) ;
#   4) .rpm via rpmbuild (spec packaging/rust/moskito.spec) ou nfpm si présent —
#      sinon simple message, sans téléchargement.
#
# Sorties : packaging/dist/moskito-<version>-<arch>.deb
#           packaging/dist/moskito-<version>-linux-<arch>.tar.gz (source RPM)
#           packaging/dist/moskito-<version>-<release>.<arch>.rpm (si outil présent)
#
# Variables : MOSKITO_VERSION (défaut : version de crates/moskito-app/Cargo.toml),
#             CARGO (défaut : ~/.cargo/bin/cargo puis cargo du PATH).
# Idempotent : relançable à tout moment, les sorties sont remplacées.
set -e

ROOT=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
cd "$ROOT"

APP_TOML="crates/moskito-app/Cargo.toml"
DIST="packaging/dist"
FILES="packaging/rust/files"

# --------------------------------------------------------------------------- #
# 0. Outils et version
# --------------------------------------------------------------------------- #
if [ -z "${CARGO:-}" ]; then
    if [ -x "$HOME/.cargo/bin/cargo" ]; then
        CARGO="$HOME/.cargo/bin/cargo"
    else
        CARGO="cargo"
    fi
fi
if ! command -v "$CARGO" >/dev/null 2>&1; then
    echo "ERREUR : cargo introuvable — installer rustup (https://rustup.rs)." >&2
    exit 1
fi
if ! command -v dpkg-deb >/dev/null 2>&1; then
    echo "ERREUR : dpkg-deb introuvable (paquet dpkg / dpkg-dev)." >&2
    exit 1
fi

if [ ! -f "$APP_TOML" ]; then
    cat >&2 <<'EOF'
ERREUR : crate « crates/moskito-app » introuvable dans le workspace Cargo.

Le script cible le binaire « Moskito » produit par :
    cargo build --release -p moskito-app

Lancer le script depuis un clone complet du dépôt (voir docs/rust.md).
EOF
    exit 1
fi

if [ -z "${MOSKITO_VERSION:-}" ]; then
    MOSKITO_VERSION=$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' \
        "$APP_TOML" | head -n 1)
fi
VERSION="${MOSKITO_VERSION:-0.1.0}"
# RPM n'accepte pas « - » dans Version : le pré-release devient « ~ » (RPM ≥ 4.10).
RPM_VERSION=$(printf '%s' "$VERSION" | tr '-' '~')

case "$(uname -m)" in
    x86_64|amd64)  DEB_ARCH=amd64;  RPM_ARCH=x86_64; TARBALL_TAG=x64 ;;
    aarch64|arm64) DEB_ARCH=arm64;  RPM_ARCH=aarch64; TARBALL_TAG=arm64 ;;
    *)             DEB_ARCH=amd64;  RPM_ARCH=x86_64; TARBALL_TAG=x64
                   echo "Attention : architecture $(uname -m) non reconnue, amd64 supposée." ;;
esac
if command -v dpkg >/dev/null 2>&1; then
    DEB_ARCH=$(dpkg --print-architecture)
fi

# --- Aucun chemin du poste de construction dans le binaire ------------------ #
# Les messages de panique et le code C embarquent les chemins des sources.
# Le dernier préfixe qui correspond l'emporte : du plus large au plus précis.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$ROOT=/moskito"
export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$HOME=/build -ffile-prefix-map=${CARGO_HOME:-$HOME/.cargo}=/cargo -ffile-prefix-map=$ROOT=/moskito"

# --------------------------------------------------------------------------- #
# 1. Compilation du binaire Rust
# --------------------------------------------------------------------------- #
echo "== 1/4 cargo build --release -p moskito-app =="
# Fenêtre native (feature « fenetre ») : nécessite dbus-1 + gtk3 + webkit2gtk-4.1
# au build (headers). Sans eux, repli sur la variante navigateur
# (--no-default-features) — le binaire ouvre alors le navigateur par défaut.
FEATURES_ARGS=""
if ! pkg-config --exists dbus-1 gtk+-3.0 webkit2gtk-4.1 2>/dev/null; then
    FEATURES_ARGS="--no-default-features"
    echo "   Attention : headers dbus-1 / gtk3 / webkit2gtk-4.1 absents."
    echo "   Variante SANS fenêtre native (ouverture dans le navigateur)."
    echo "   Pour la fenêtre native : sudo apt install libdbus-1-dev libgtk-3-dev libwebkit2gtk-4.1-dev"
fi
"$CARGO" build --release -p moskito-app $FEATURES_ARGS

BIN=""
for name in Moskito moskito-app; do
    if [ -f "target/release/$name" ]; then
        BIN="target/release/$name"
        break
    fi
done
if [ -z "$BIN" ]; then
    echo "ERREUR : binaire introuvable dans target/release/ (Moskito ou moskito-app)." >&2
    exit 1
fi

if grep -a -q -F "$HOME/" "$BIN"; then
    echo "ERREUR : le binaire contient des chemins du poste de construction." >&2
    echo "         Relancer après : cargo clean" >&2
    exit 1
fi

# --------------------------------------------------------------------------- #
# 2. Arborescence finale
# --------------------------------------------------------------------------- #
echo "== 2/4 arborescence publish/moskito-$VERSION =="
# Icônes hicolor : sorties de tools/make-assets.py (packaging/flatpak puis
# packaging/deb), régénérées si besoin.
ICONS48=""
ICONS256=""
for cand in "packaging/flatpak/moskito-48.png" \
            "packaging/deb/usr/share/icons/hicolor/48x48/apps/moskito.png"; do
    [ -f "$cand" ] && ICONS48="$cand" && break
done
for cand in "packaging/flatpak/moskito-256.png" \
            "packaging/deb/usr/share/icons/hicolor/256x256/apps/moskito.png"; do
    [ -f "$cand" ] && ICONS256="$cand" && break
done
if [ -z "$ICONS48" ] || [ -z "$ICONS256" ]; then
    if [ -f "moskito-logo.png" ] && command -v python3 >/dev/null 2>&1 \
        && python3 -c "import PIL" >/dev/null 2>&1; then
        echo "   icônes absentes — génération par tools/make-assets.py…"
        python3 tools/make-assets.py
        ICONS48="packaging/deb/usr/share/icons/hicolor/48x48/apps/moskito.png"
        ICONS256="packaging/deb/usr/share/icons/hicolor/256x256/apps/moskito.png"
    fi
fi
if [ ! -f "$ICONS48" ] || [ ! -f "$ICONS256" ]; then
    cat >&2 <<'EOF'
ERREUR : icônes hicolor introuvables (moskito-48.png / moskito-256.png).
Les générer avec : python3 tools/make-assets.py
(requiert moskito-logo.png à la racine et PIL/Pillow).
EOF
    exit 1
fi

TREE="publish/moskito-$VERSION"
rm -rf "$TREE"
mkdir -p "$TREE/usr/lib/moskito" \
         "$TREE/usr/share/icons/hicolor/48x48/apps" \
         "$TREE/usr/share/icons/hicolor/256x256/apps"
cp "$BIN" "$TREE/usr/lib/moskito/Moskito"
chmod 0755 "$TREE/usr/lib/moskito/Moskito"
# Garde-fou compatibilité : le binaire doit rester lisible par Mint 21 /
# Ubuntu 22.04+ (glibc 2.35). La CI ayant migré vers de nouvelles images
# (ubuntu-latest → Ubuntu 26, glibc 2.43), un build non surveillé produit
# des paquets « Version `GLIBC_2.43' not found » — refuser net.
#
# MOSKITO_SKIP_GLIBC_CHECK=1 : contournement réservé à la QA locale
# (postes de test en glibc ≥ 2.39). JAMAIS pour un paquet publié.
if [ "${MOSKITO_SKIP_GLIBC_CHECK:-0}" != "1" ] && command -v objdump >/dev/null 2>&1; then
    GLIBC_MAX=$(objdump -T "$TREE/usr/lib/moskito/Moskito" 2>/dev/null \
        | grep -oE "GLIBC_[0-9]+\.[0-9]+" | sort -Vu | tail -1)
    if [ -n "$GLIBC_MAX" ] && [ "$(printf '%s\n' "$GLIBC_MAX" "GLIBC_2.35" | sort -Vu | tail -1)" != "GLIBC_2.35" ]; then
        cat >&2 <<EOF
ERREUR : le binaire exige $GLIBC_MAX (max autorisé : GLIBC_2.35).
Le build doit tourner sur ubuntu-22.04 (ou un environnement plus ancien)
pour rester compatible Mint 21 / Ubuntu 22.04+.
EOF
        exit 1
    fi
    echo "   glibc requise : $GLIBC_MAX (≤ 2.35) — Mint 21 / Ubuntu 22.04+ OK"
fi
# Fichiers statiques : lanceur usr/bin/moskito, entrée de menu (le dossier
# DEBIAN/ est réservé au .deb et copié à l'étape 3).
cp -a "$FILES/usr/." "$TREE/usr/"
chmod 0755 "$TREE/usr/bin/moskito"
cp "$ICONS48" "$TREE/usr/share/icons/hicolor/48x48/apps/moskito.png"
cp "$ICONS256" "$TREE/usr/share/icons/hicolor/256x256/apps/moskito.png"
# Lisibles par tous : `cp` reprend les droits de la source (icônes en 0600 =
# aucune icône une fois le paquet installé par root).
# La GPL et les licences des composants demandent de joindre leurs textes.
cp LICENSE licenses/GPL-3.0.txt THIRD-PARTY-LICENSES.txt "$TREE/"
chmod -R u=rwX,go=rX "$TREE"

# --------------------------------------------------------------------------- #
# 3. Paquet .deb (dpkg-deb)
# --------------------------------------------------------------------------- #
echo "== 3/4 paquet .deb =="
DEBROOT="publish/moskito-deb-$VERSION"
rm -rf "$DEBROOT"
cp -a "$TREE" "$DEBROOT"
mkdir -p "$DEBROOT/DEBIAN" "$DEBROOT/usr/share/doc/moskito"
mv "$DEBROOT/LICENSE" "$DEBROOT/usr/share/doc/moskito/copyright"
mv "$DEBROOT/THIRD-PARTY-LICENSES.txt" "$DEBROOT/GPL-3.0.txt" "$DEBROOT/usr/share/doc/moskito/"
chmod -R u=rwX,go=rX "$DEBROOT/usr/share/doc"
cp "$FILES/DEBIAN/postinst" "$FILES/DEBIAN/postrm" "$DEBROOT/DEBIAN/"
chmod 0755 "$DEBROOT/DEBIAN/postinst" "$DEBROOT/DEBIAN/postrm"
INSTALLED_SIZE=$(du -sk "$DEBROOT" | cut -f1)
cat > "$DEBROOT/DEBIAN/control" <<EOF
Package: moskito
Version: $VERSION
Section: net
Priority: optional
Architecture: $DEB_ARCH
Depends: libwebkit2gtk-4.1-0, libgtk-3-0, xdg-utils
Installed-Size: $INSTALLED_SIZE
Maintainer: Moskito project <moskito@localhost>
Homepage: https://github.com/a3rosky/moskito
Description: Gestionnaire de connexions distantes multiplateforme (port de mRemoteNG)
 Moskito est un gestionnaire de connexions distantes inspiré de mRemoteNG,
 porté en application native multiplateforme (Linux, Windows) en Rust.
 L'interface web est servie en local (127.0.0.1) et ouverte dans une fenêtre
 native ; rien ne sort de la machine.
 .
 Protocoles pris en charge :
  - SSH et Telnet (terminal intégré)
  - RDP (client embarqué)
 .
 Importe les fichiers de connexions confCons.xml de mRemoteNG (v2.5 à v2.9),
 y compris les fichiers chiffrés par mot de passe maître.
EOF
mkdir -p "$DIST"
DEB_OUT="$DIST/moskito-$VERSION-$DEB_ARCH.deb"
dpkg-deb --build --root-owner-group "$DEBROOT" "$DEB_OUT" >/dev/null
echo "   DEB : $DEB_OUT ($(du -h "$DEB_OUT" | cut -f1))"

# --------------------------------------------------------------------------- #
# 4. Variante RPM (rpmbuild ou nfpm, détectés ; sinon ignorée)
# --------------------------------------------------------------------------- #
echo "== 4/4 variante RPM =="
TARBALL="$DIST/moskito-$VERSION-linux-$TARBALL_TAG.tar.gz"
# Ni compte ni groupe du poste dans l'archive publiée.
tar --owner=0 --group=0 --numeric-owner -czf "$TARBALL" -C publish "moskito-$VERSION"
echo "   archive : $TARBALL"

if command -v rpmbuild >/dev/null 2>&1; then
    TOP=$(mktemp -d)
    STAGE=$(mktemp -d)
    trap 'rm -rf "$TOP" "$STAGE"' EXIT
    mkdir -p "$TOP"/SOURCES "$TOP"/SPECS "$TOP"/BUILD "$TOP"/RPMS "$TOP"/SRPMS
    # La spec attend Source0 « moskito-<version>-linux.tar.gz » avec le dossier
    # interne « moskito-<version> » (requis par %setup -q).
    mkdir "$STAGE/moskito-$RPM_VERSION"
    cp -a "$TREE/." "$STAGE/moskito-$RPM_VERSION/"
    [ -f LICENSE ] && cp LICENSE "$STAGE/moskito-$RPM_VERSION/"
    tar -C "$STAGE" -czf "$TOP/SOURCES/moskito-$RPM_VERSION-linux.tar.gz" \
        "moskito-$RPM_VERSION"
    cp packaging/rust/moskito.spec "$TOP/SPECS/"
    rpmbuild -bb "$TOP/SPECS/moskito.spec" \
        --define "_sourcedir $TOP/SOURCES" \
        --define "_topdir $TOP" \
        --define "_buildhost localhost" \
        --define "moskito_version $RPM_VERSION"
    cp "$TOP"/RPMS/"$RPM_ARCH"/*.rpm "$DIST/"
    echo "   RPM (rpmbuild) : $DIST/$(basename "$(ls "$TOP"/RPMS/"$RPM_ARCH"/*.rpm)")"
    rm -rf "$TOP" "$STAGE"
    trap - EXIT
elif command -v nfpm >/dev/null 2>&1; then
    sed -e "s/@VERSION@/$VERSION/g" -e "s/@ARCH@/$DEB_ARCH/g" \
        packaging/rust/nfpm.yaml > publish/nfpm-rust.yaml
    RPM_OUT="$DIST/moskito-$VERSION-1.$RPM_ARCH.rpm"
    nfpm package --config publish/nfpm-rust.yaml --packager rpm --target "$RPM_OUT"
    echo "   RPM (nfpm) : $RPM_OUT"
else
    echo "   rpmbuild et nfpm absents — .rpm ignoré (voir docs/rust-packaging.md)."
fi

echo "Terminé : $DEB_OUT"
bash packaging/rust/ranger.sh "$DIST/moskito-$VERSION"-*
