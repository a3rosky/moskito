#!/bin/sh
# Construit le paquet RPM de Moskito.
#
#   ./packaging/rpm/build-rpm.sh
#
# Étapes :
#   1) publier l'application (dotnet publish, self-contained linux-x64) ;
#   2) créer packaging/dist/moskito-0.1.0-linux-x64.tar.gz (arborescence finale) ;
#   3) builder le .rpm :
#        - avec rpmbuild si présent (spec packaging/rpm/moskito.spec) ;
#        - sinon avec nfpm (config packaging/rpm/nfpm.yaml), téléchargé si besoin.
#
# Installation sur Fedora :  dnf install ./packaging/dist/moskito-0.1.0-1.x86_64.rpm
set -e
cd "$(dirname "$0")/../.."
VERSION=0.1.0
DIST=packaging/dist
SRC="$DIST/moskito-$VERSION-linux-x64.tar.gz"

echo "== 1/3 dotnet publish =="
~/.dotnet/dotnet publish src/Moskito/Moskito.csproj -c Release -r linux-x64 \
    --self-contained true -p:PublishSingleFile=false -o publish/Moskito >/dev/null

echo "== 2/3 archive $SRC =="
mkdir -p "$DIST"
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
mkdir -p "$STAGE/moskito-$VERSION"
cp -a publish/Moskito/. "$STAGE/moskito-$VERSION/"
mkdir -p "$STAGE/moskito-$VERSION/usr/bin" \
         "$STAGE/moskito-$VERSION/usr/share/applications" \
         "$STAGE/moskito-$VERSION/usr/share/icons/hicolor/48x48/apps" \
         "$STAGE/moskito-$VERSION/usr/share/icons/hicolor/256x256/apps"
cp packaging/deb/usr/bin/moskito "$STAGE/moskito-$VERSION/usr/bin/moskito"
cp packaging/deb/usr/share/applications/moskito.desktop \
   "$STAGE/moskito-$VERSION/usr/share/applications/"
cp packaging/deb/usr/share/icons/hicolor/48x48/apps/moskito.png \
   "$STAGE/moskito-$VERSION/usr/share/icons/hicolor/48x48/apps/"
cp packaging/deb/usr/share/icons/hicolor/256x256/apps/moskito.png \
   "$STAGE/moskito-$VERSION/usr/share/icons/hicolor/256x256/apps/"
tar -C "$STAGE" -czf "$SRC" "moskito-$VERSION"
echo "   $(du -h "$SRC" | cut -f1)"

echo "== 3/3 RPM =="
if command -v rpmbuild >/dev/null 2>&1; then
    TOP=$(mktemp -d)
    mkdir -p "$TOP"/{SOURCES,SPECS,BUILD,RPMS,SRPMS}
    cp "$SRC" "$TOP/SOURCES/"
    cp packaging/rpm/moskito.spec "$TOP/SPECS/"
    rpmbuild -bb "$TOP/SPECS/moskito.spec" \
        --define "_sourcedir $TOP/SOURCES" --define "_topdir $TOP"
    cp "$TOP"/RPMS/x86_64/*.rpm "$DIST/"
    echo "RPM (rpmbuild) : $DIST/$(basename "$(ls "$TOP"/RPMS/x86_64/*.rpm)")"
else
    # nfpm : binaire autonome, fonctionne aussi hors Fedora.
    NFPM=packaging/dist/nfpm
    if [ ! -x "$NFPM" ]; then
        echo "   rpmbuild absent — téléchargement de nfpm…"
        URL=$(curl -s https://api.github.com/repos/goreleaser/nfpm/releases/latest \
            | grep -o 'https://[^"]*nfpm_[^"]*_Linux_x86_64\.tar\.gz"' | head -1 | tr -d '"')
        [ -n "$URL" ] || { echo "URL nfpm introuvable" >&2; exit 1; }
        curl -sL "$URL" -o "$DIST/nfpm.tar.gz"
        tar -C "$DIST" -xzf "$DIST/nfpm.tar.gz" nfpm
        rm -f "$DIST/nfpm.tar.gz"
    fi
    "$NFPM" package --config packaging/rpm/nfpm.yaml --packager rpm \
        --target "$DIST/moskito-$VERSION-1.x86_64.rpm"
    echo "RPM (nfpm) : $DIST/moskito-$VERSION-1.x86_64.rpm"
fi
echo "Installation : dnf install ./$DIST/moskito-$VERSION-1.x86_64.rpm"
