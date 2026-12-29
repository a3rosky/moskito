#!/bin/sh
# Lanceur Moskito dans le bac à sable flatpak — le binaire autonome est
# installé dans /app/lib/moskito (chemin non exposé sur l'hôte).
exec /app/lib/moskito/Moskito "$@"
