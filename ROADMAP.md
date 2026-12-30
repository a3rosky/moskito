# Roadmap

Ce qui vient ensuite pour Moskito. L'ordre est indicatif et évolue avec les retours.

La **1.5.3** ajoute le gestionnaire de fichiers SFTP, la palette, la connexion
rapide, la vue partagée, la gestion des identifiants du coffre et un coffre plus
résistant. La 1.5.2 vérifiait la clé
des serveurs SSH.

## Prochaines versions

### 1.5.4 — Retours d'usage

- [x] RDP : plus réactif, onglets sans rafraîchissement ni reconnexion inutile.
- [x] Windows : fenêtre agrandie sans bord, icône dans `Moskito.exe`.
- [x] Vue partagée : glisser un onglet pour diviser ou échanger, deux sessions
  l'une sous l'autre, volets vides où choisir la session.
- [x] Synchronisation par serveur configurable dans l'application (adresse,
  jeton, essai), puis éprouvée entre deux postes.
- [x] Restaurer une sauvegarde depuis l'application.
- [x] Déplacer les onglets, liste des sessions ouvertes.
- [x] Installateur Windows `setup.exe`.
- [x] Interface en français (par défaut) ou en anglais.
- [x] Fichiers des PC Windows joints en RDP (partage de fichiers).

### 1.6.0 — Prise de main à distance

Nouvelle conception, à valider : un agent installé sur les postes distants
s'enregistre auprès d'un serveur auto-hébergé (avec sa page de gestion), et
Moskito s'y connecte pour ouvrir les postes référencés dans ses onglets.

### Plus tard

- **RDP avancé** : microphone, webcam, fichiers par le presse-papiers, écran
  multi-affichage, fichier .rdp signé.
- **Coffre** : TOTP (codes à usage unique) affichés dans l'éditeur.
- **Synchro** : gestion des conflits dans l'UI (choisir la version à garder),
  serveur Windows (`.exe`), synchronisation du coffre Bitwarden référencé.
- **Terminal** : recherche dans le scrollback, onglets de terminal multiples,
  profils de couleurs.
- **Arbre** : favoris, tri par colonnes, marqueurs de disponibilité (ping).
- **Interface** : icônes personnalisées (fichiers `.ico`/PNG),
  raccourcis clavier configurables.
- **Plateformes** : paquet macOS (les briques sont déjà portables), AppImage.

## Hors périmètre pour l'instant

- Client mail (le projet s'arrête aux connexions distantes et à leurs identifiants).
- Gestion de mots de passe généraliste (le coffre reste lié aux connexions ;
  Bitwarden est le coffre de référence pour le reste).
