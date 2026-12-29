---
name: QA distante
description: Procédure de QA visuelle de Moskito sur le poste de test distant X11 (captures, clics XTest, scénarios RDP/SSH/CSV) — jamais d'exécution locale de l'UI. À charger pour toute validation graphique ou capture de documentation.
---

## Principe

L'application ne se lance **jamais** sur la machine de travail (les fenêtres
apparaissent sur l'écran de l'utilisateur). Toute QA graphique passe par le poste
de test distant : SSH + session X11. Les accès réels sont dans le fichier local
`PROMPT_SESSION.md` (gitignoré, jamais commité) ; ici, uniquement la méthode.

## Boîte à outils

- Session X11 : `DISPLAY=:0 XAUTHORITY=~/.Xauthority` sur toutes les commandes.
- Contrôleur X11 `x11ctl.py` (raise / click / rclick / type / key / chord) — le
  `/tmp` du poste est purgé régulièrement : **recréer le script s'il a disparu**.
- Captures : `gnome-screenshot -f /tmp/shot.png`, puis recadrage PIL en local.
  Recadrer au pixel près : jamais de bureau, jamais de barre d'état non vérifiée.
- Ciblage : toujours relire `xwininfo -root -tree` ou `xdotool getwindowgeometry`
  **juste avant** les clics (les fenêtres se repositionnent), et viser les modales
  par `xdotool search --name` + `windowactivate`. La barre d'état et la disposition
  bougent quand les panneaux changent de taille : re-calculer les coordonnées.

## Pièges

- `pkill -f <motif>` tue sa propre commande ssh (le motif est dans sa ligne de
  commande) → utiliser `pkill -x <nom-de-processus>`.
- Saisie XTest à travers un canal RDP : mapping clavier dégradé (majuscules,
  chiffres) → ne pas taper dans la session distante ; déconnecter **côté serveur**
  (`loginctl terminate-session` sur la session `xrdp-sesman`, pas sur les sessions ssh).
- `convert` (ImageMagick) n'est pas installé sur le poste de test : recadrer en local.
- Un `pkill` brutal de l'application ne déclenche pas l'enregistrement à la
  fermeture : pour tester la persistance, fermer proprement ou utiliser
  Fichier → Enregistrer.

## Scénarios de non-régression (à rejouer après changement UI)

1. **Arbre** : dossiers et connexions avec la pastille de leur protocole, glisser-déposer.
2. **Propriétés** : libellés français non tronqués, réglages avancés enregistrés.
3. **Import** : `confCons.xml` et CSV de démonstration, puis redémarrage = persistance.
4. **SSH / Telnet** : ouverture dans un onglet, redimensionnement, fermeture confirmée.
5. **RDP** : bureau dessiné dans l'onglet, déconnexion propre, message clair en cas d'échec.
6. **Captures de doc** (`docs/*.png`) : uniquement sur données de démonstration —
   skill `anonymisation` obligatoire avant commit. Sans écran disponible sur le
   poste de test, `Moskito --serve` et un navigateur sans affichage suffisent.
