#!/bin/sh
# Après installation : rafraîchir les caches de menus/icônes (silencieux si absents).
if [ -x /usr/bin/update-desktop-database ]; then
    /usr/bin/update-desktop-database -q /usr/share/applications || true
fi
if [ -x /usr/bin/gtk-update-icon-cache ]; then
    /usr/bin/gtk-update-icon-cache -q -t /usr/share/icons/hicolor || true
fi
exit 0
