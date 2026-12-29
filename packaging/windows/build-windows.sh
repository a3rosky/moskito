#!/bin/sh
# Publie Moskito pour Windows (win-x64, autonome) depuis Linux ou Windows (Git Bash) :
#   ./packaging/windows/build-windows.sh
# Sorties :
#   publish/Moskito-win/                    application complète
#   packaging/dist/moskito-<version>-win-x64.zip   archive portable
#
# L'installateur (optionnel) se génère avec Inno Setup sur Windows :
#   iscc packaging/windows/moskito.iss
set -e

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
VERSION="${MOSKITO_VERSION:-0.3.0}"
OUT="$ROOT/publish/Moskito-win"
DIST="$ROOT/packaging/dist"

if [ -x "$HOME/.dotnet/dotnet" ]; then
    DOTNET="$HOME/.dotnet/dotnet"
else
    DOTNET="dotnet"
fi

echo "1. Publication win-x64 autonome…"
"$DOTNET" publish "$ROOT/src/Moskito/Moskito.csproj" \
    -c Release -r win-x64 --self-contained true \
    -p:PublishSingleFile=false -o "$OUT"

echo "2. Archive portable…"
mkdir -p "$DIST"
STAGE="$ROOT/publish/.win-stage"
rm -rf "$STAGE"
mkdir -p "$STAGE/moskito-$VERSION"
cp -r "$OUT/." "$STAGE/moskito-$VERSION/"
(cd "$STAGE" && zip -qr "$DIST/moskito-$VERSION-win-x64.zip" "moskito-$VERSION")
rm -rf "$STAGE"

echo "Terminé : $DIST/moskito-$VERSION-win-x64.zip"
