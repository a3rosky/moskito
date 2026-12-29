#!/bin/sh
# Construit localement l'image Docker du serveur de synchro Moskito.
# Usage : ./packaging/docker/build.sh [tag]        (tag par défaut : moskito-sync:latest)
set -e

tag="${1:-moskito-sync:latest}"
root="$(cd "$(dirname "$0")/../.." && pwd)"

docker build -t "$tag" "$root/src/Moskito.SyncServer"

echo "Image « $tag » construite."
echo "Exemple : docker run -d -p 5210:5210 -e MOSKITO_SYNC_TOKEN=<jeton> -v moskito-sync-data:/data $tag"
