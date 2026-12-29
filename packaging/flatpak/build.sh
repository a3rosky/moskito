#!/bin/sh
# Construit et installe le flatpak Moskito (installation utilisateur, pas de sudo).
#
#   ./packaging/flatpak/build.sh
#   flatpak run org.moskito.Moskito
#
# Prérequis :
#   - flatpak + remote flathub (org.freedesktop.Platform//25.08)
#   - flatpak-builder : binaire système, ou paquet org.flatpak.Builder de Flathub
#     (installé automatiquement avec --user si absent)
set -e
cd "$(dirname "$0")/../.."
VERSION=0.1.0
ARCHIVE="packaging/dist/moskito-$VERSION-linux-x64.flatpak.tar.gz"

echo "== 1/3 dotnet publish + archive =="
~/.dotnet/dotnet publish src/Moskito/Moskito.csproj -c Release -r linux-x64 \
    --self-contained true -p:PublishSingleFile=false -o publish/Moskito >/dev/null
mkdir -p packaging/dist
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
# Contenu à la racine de l'archive (le manifeste fait un cp -a . )
cp -a publish/Moskito/. "$STAGE/"
tar -C "$STAGE" -czf "$ARCHIVE" .
echo "   $(du -h "$ARCHIVE" | cut -f1)"

echo "== 2/3 flatpak-builder =="
if command -v flatpak-builder >/dev/null 2>&1; then
    BUILDER="flatpak-builder"
else
    # Équivalent conteneurisé fourni par Flathub (installation utilisateur).
    flatpak --user remote-add --if-not-exists flathub \
        https://dl.flathub.org/repo/flathub.flatpakrepo
    if ! flatpak info --user org.flatpak.Builder >/dev/null 2>&1; then
        flatpak --user install -y flathub org.flatpak.Builder
    fi
    BUILDER="flatpak run org.flatpak.Builder"
fi

# --force-clean : build reproductible ; --user : rien à installer en root.
$BUILDER --force-clean --user --install \
    packaging/flatpak/build packaging/flatpak/org.moskito.Moskito.yml

echo "== 3/3 installé =="
echo "Lancement : flatpak run org.moskito.Moskito"
