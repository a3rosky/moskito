#!/usr/bin/env bash
# Range les paquets qui viennent d'être fabriqués, sans rien supprimer :
#   packaging/dist/a-tester/            le dernier paquet de chaque type
#   packaging/dist/archives/<version>/  ceux qu'il remplace
# Usage : ranger.sh packaging/dist/moskito-<version>-….{deb,rpm,tar.gz,zip}
set -euo pipefail
# L'intégration continue attend les paquets à la racine de dist/.
[ -n "${CI:-}" ] && exit 0

version_de() { local n=${1##*/}; [[ $n =~ ^moskito-([0-9]+\.[0-9]+\.[0-9]+(-alpha|-beta)?) ]] && echo "${BASH_REMATCH[1]}"; }
type_de() { case $1 in *.tar.gz) echo tar.gz ;; *) echo "${1##*.}" ;; esac; }

for nouveau in "$@"; do
    [ -f "$nouveau" ] || continue
    dist=$(dirname "$nouveau")
    version=$(version_de "$nouveau")
    mkdir -p "$dist/a-tester"
    for ancien in "$dist"/a-tester/moskito-*; do
        [ -f "$ancien" ] || continue
        v=$(version_de "$ancien")
        if [ "$v" != "$version" ] || [ "$(type_de "$ancien")" = "$(type_de "$nouveau")" ]; then
            garde="$dist/archives/$v/$(date -r "$ancien" +%Y%m%d-%H%M%S)"
            mkdir -p "$garde"
            mv --backup=numbered "$ancien" "$garde/"
        fi
    done
    mv "$nouveau" "$dist/a-tester/"
    echo "   à essayer : $dist/a-tester/${nouveau##*/}"
done
