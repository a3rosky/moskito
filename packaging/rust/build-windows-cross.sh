#!/bin/sh
# Cross-compile Moskito pour Windows (win-x64) depuis Linux, via mingw.
# Variante optionnelle du build natif (packaging/rust/build-windows.ps1).
#
#   ./packaging/rust/build-windows-cross.sh
#
# Prérequis (détectés, messages clairs si absents) :
#   - rustup + cible  : rustup target add x86_64-pc-windows-gnu
#   - chaîne mingw    : paquet gcc-mingw-w64-x86-64 (Debian/Ubuntu)
#   - zip ou 7z       : pour l'archive portable
#
# Sortie : packaging/dist/moskito-<version>-win-x64.zip (même nom que le build
#          natif : les deux produisent le même artefact portable).
#          Avec makensis (paquet nsis), aussi moskito-<version>-win-x64-setup.exe.
#
# Variables : MOSKITO_VERSION, CARGO (voir build-linux.sh).
# Idempotent : relançable à tout moment, les sorties sont remplacées.
set -e

ROOT=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
cd "$ROOT"

APP_TOML="crates/moskito-app/Cargo.toml"
TARGET="x86_64-pc-windows-gnu"
DIST="packaging/dist"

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

if [ ! -f "$APP_TOML" ]; then
    cat >&2 <<'EOF'
ERREUR : crate « crates/moskito-app » introuvable dans le workspace Cargo.

Le script cible le binaire « Moskito.exe » produit par :
    cargo build --release -p moskito-app --target x86_64-pc-windows-gnu

L'application Rust (UI egui) n'est pas encore présente dans le dépôt :
revenir quand crates/moskito-app/ existe (voir docs/rust.md).
EOF
    exit 1
fi

# --- Prérequis mingw + cible Rust ------------------------------------------ #
MINGW_CC="x86_64-w64-mingw32-gcc"
if ! command -v "$MINGW_CC" >/dev/null 2>&1; then
    cat >&2 <<'EOF'
ERREUR : chaîne mingw introuvable (x86_64-w64-mingw32-gcc).
Installer le paquet gcc-mingw-w64-x86-64 (Debian/Ubuntu) ou construire
nativement sous Windows (packaging/rust/build-windows.ps1, voir
docs/rust-packaging.md).
EOF
    exit 1
fi
if command -v rustup >/dev/null 2>&1; then
    if ! rustup target list --installed | grep -qx "$TARGET"; then
        echo "Ajout de la cible $TARGET…"
        rustup target add "$TARGET"
    fi
fi
# Lier avec le gcc mingw (nécessaire hors chaîne rustup par défaut).
if [ -z "${CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER:-}" ]; then
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$MINGW_CC"
    export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER
fi

if [ -z "${MOSKITO_VERSION:-}" ]; then
    MOSKITO_VERSION=$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' \
        "$APP_TOML" | head -n 1)
fi
VERSION="${MOSKITO_VERSION:-0.1.0}"

# --- Aucun chemin du poste de construction dans le binaire ------------------ #
# Les messages de panique et le code C embarquent les chemins des sources.
# Le dernier préfixe qui correspond l'emporte : du plus large au plus précis.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$ROOT=/moskito"
export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$HOME=/build -ffile-prefix-map=${CARGO_HOME:-$HOME/.cargo}=/cargo -ffile-prefix-map=$ROOT=/moskito"

# --- Compilation ----------------------------------------------------------- #
echo "== 1/2 cargo build --release -p moskito-app --target $TARGET =="
"$CARGO" build --release -p moskito-app --target "$TARGET"

BIN=""
for name in Moskito.exe moskito-app.exe; do
    if [ -f "target/$TARGET/release/$name" ]; then
        BIN="target/$TARGET/release/$name"
        break
    fi
done
if [ -z "$BIN" ]; then
    echo "ERREUR : binaire introuvable dans target/$TARGET/release/." >&2
    exit 1
fi

if grep -a -q -F "$HOME/" "$BIN"; then
    echo "ERREUR : le binaire contient des chemins du poste de construction." >&2
    echo "         Relancer après : cargo clean" >&2
    exit 1
fi

# Sans icône dans le fichier, l'épingle de la barre des tâches reste vide.
if x86_64-w64-mingw32-objdump -p "$BIN" | grep -q '0000000000000000 00000000 Resource Directory'; then
    echo "ERREUR : Moskito.exe n'embarque pas d'icône." >&2
    exit 1
fi

# --- Archive zip portable --------------------------------------------------- #
echo "== 2/2 archive zip =="
mkdir -p "$DIST"
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
mkdir "$STAGE/moskito-$VERSION"
cp "$BIN" "$STAGE/moskito-$VERSION/Moskito.exe"
cp LICENSE licenses/GPL-3.0.txt THIRD-PARTY-LICENSES.txt "$STAGE/moskito-$VERSION/"
# La cible gnu lie WebView2Loader dynamiquement (MSVC le lie en statique) :
# sans la DLL à côté, Moskito.exe ne démarre pas.
if x86_64-w64-mingw32-objdump -p "$BIN" | grep -q 'DLL Name: WebView2Loader.dll'; then
    LOADER=$(ls -t target/"$TARGET"/release/build/webview2-com-sys-*/out/x64/WebView2Loader.dll \
        target/"$TARGET"/release/build/webview2-com-sys/*/out/x64/WebView2Loader.dll \
        2>/dev/null | head -n 1)
    if [ -z "$LOADER" ]; then
        echo "ERREUR : WebView2Loader.dll introuvable dans target/$TARGET/release/build/." >&2
        exit 1
    fi
    cp "$LOADER" "$STAGE/moskito-$VERSION/"
fi
ZIP="$DIST/moskito-$VERSION-win-x64.zip"
rm -f "$ZIP"
if command -v zip >/dev/null 2>&1; then
    (cd "$STAGE" && zip -qr "$ROOT/$ZIP" "moskito-$VERSION")
elif command -v 7z >/dev/null 2>&1; then
    (cd "$STAGE" && 7z a -bd "$ROOT/$ZIP" "moskito-$VERSION" >/dev/null)
else
    echo "ERREUR : ni zip ni 7z introuvable — impossible de créer l'archive." >&2
    exit 1
fi
echo "Terminé : $ZIP"
bash packaging/rust/ranger.sh "$ZIP"

# --- Installateur ----------------------------------------------------------- #
if command -v makensis >/dev/null 2>&1; then
    SETUP="$DIST/moskito-$VERSION-win-x64-setup.exe"
    rm -f "$SETUP"
    makensis -V2 -DVERSION="$VERSION" -DSOURCE="$STAGE/moskito-$VERSION" \
        -DSORTIE="$ROOT/$SETUP" packaging/windows/moskito.nsi
    echo "Terminé : $SETUP"
    bash packaging/rust/ranger.sh "$SETUP"
else
    echo "makensis absent (paquet nsis) : installateur setup.exe non produit." >&2
fi
