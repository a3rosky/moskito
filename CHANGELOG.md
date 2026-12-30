# Changelog

Ce que chaque version de Moskito a ajouté. Numérotation `majeur.mineur.correctif` :

- **+0.0.1 à chaque version publiée** (1.0.1 → 1.0.2 → 1.0.3…) ;
- **+0.1.0 pour une évolution importante** (1.0.x → 1.1.0 → 1.2.0…) ;
- **+1.0.0 pour un changement majeur** (→ 2.0.0…).

## v1.5.4 — 2026-12-30

Paquets : Windows x64 (`setup.exe` et zip portable) et Linux x64 (`.deb`, `.rpm`,
`.tar.gz`). Sous Linux, il faut **glibc 2.38 ou plus récent**. L'installateur
Windows n'est pas encore signé.

### Corrigé
- **RDP : revenir sur un onglet ne rafraîchit plus la session.** La taille du
  bureau n'est redemandée que si elle change ; un onglet masqué ne demande plus
  rien.
- **RDP : ouverture sans reconnexion inutile.** Une taille demandée avant que le
  serveur soit prêt attend son annonce, au lieu de relancer la connexion.
- **RDP plus réactif** : les zones modifiées éloignées partent séparément au lieu
  d'un grand rectangle, les images n'attendent plus une seconde minuterie, les
  onglets masqués n'en reçoivent plus, et la liaison locale envoie les petits
  messages sans attendre.
- **Fenêtre agrandie sans bord** sous Windows.
- **Icône conservée** une fois Moskito épinglé à la barre des tâches de Windows.

### Vue partagée

- Un onglet glissé vers un bord de la zone des sessions ouvre un second volet,
  à gauche, à droite, en haut ou en bas.
- Glissé sur un volet, il y prend place ; deux sessions affichées s'échangent.
- Nouvelle disposition : deux sessions l'une au-dessus de l'autre.
- Un volet sans session reste en place et propose les sessions non affichées,
  ou d'ouvrir une connexion.

### Synchronisation par serveur

- L'adresse et le jeton du serveur se saisissent dans les Paramètres ; « Tester »
  les essaie sans rien enregistrer.
- Changer le jeton relance la synchronisation.
- Un coffre reçu apparaît dans l'arbre sans redémarrer.
- Les réglages affichés suivent le mode choisi.

### Sauvegardes et onglets

- Les copies de sécurité se restaurent depuis les Paramètres ; l'état remplacé
  est gardé à côté du coffre.
- Les onglets se rangent en les glissant dans la barre.
- Un bouton liste les sessions ouvertes.

### Installateur Windows

- `setup.exe` installe Moskito pour le compte courant, sans droits
  d'administrateur, avec un raccourci au menu Démarrer. La désinstallation
  garde les connexions.

### Français ou anglais

- L'interface s'affiche en français (par défaut) ou en anglais : Paramètres,
  Apparence, Langue. Les valeurs enregistrées et les noms saisis ne changent pas.

### Fichiers des PC Windows en RDP

- La fenêtre « Fichiers » s'ouvre aussi sur une connexion RDP, par le partage de
  fichiers Windows, avec le même identifiant et sans rien installer sur le PC.
  Il faut le partage de fichiers autorisé dans son pare-feu et, pour voir `C:`,
  un compte administrateur.
- « Fichiers » (bouton, menu) porte sur la session affichée, et la fenêtre
  nomme la machine visée.
- Les transferts de fichiers montrent une barre de progression (part faite,
  volume, débit) dans les deux sens, puis leur fin ou leur échec.
- Les boutons réagissent au survol et au clic (le thème clair les effaçait),
  restent enfoncés pendant l'action et sont grisés quand ils ne servent pas.
- La barre du haut touche les bords de la fenêtre : plus d'angles clairs.
- La barre d'onglets ne montre plus de barre de défilement inutile, s'aligne
  sur le panneau « Connexions » et la session, et l'onglet affiché se détache.
- Petite fenêtre : l'arbre des connexions reste visible, le bouton de fermeture
  ne sort plus de l'écran et le chemin distant des « Fichiers » reste lisible.


## v1.5.3 — 2026-12-29

Paquets : Windows x64 (zip portable) et Linux x64 (`.deb`, `.rpm`, `.tar.gz`).
Sous Linux, il faut **glibc 2.38 ou plus récent**.

**Si plusieurs postes partagent le même coffre** (dossier partagé ou serveur),
mettez-les tous à jour avant de renforcer son chiffrement : les versions
précédentes ne savent pas lire le nouveau format et répondent « Mot de passe
incorrect ». Pour revenir à une version précédente, remettez à la place de
`moskito.dat` la copie `moskito.dat.avant-1.5.3-<date>` gardée à côté.

### Ajouté
- **Identifiants du coffre** (bouton « Coffre » de la barre principale) : les créer, les modifier, les
  supprimer, voir qui s'en sert, et les choisir dans chaque connexion, dossier,
  nouvelle connexion ou connexion rapide. Un dossier transmet le sien.
- **Un seul coffre** : tout mot de passe saisi ou importé sur une connexion y
  a sa fiche, partagée entre les connexions identiques. Ceux déjà saisis sont
  repris à la première ouverture, après copie du coffre en
  `moskito.dat.avant-identifiants-<date>`. Modifier un identifiant partagé
  demande s'il vaut pour toutes les connexions ou pour celle-ci seule.
- **Bouton « Héritage »** dans les propriétés : reprendre les identifiants du
  dossier, et voir d'un coup d'œil si c'est le cas.
- « Enregistrer » referme la fenêtre du coffre, qui a aussi « Annuler ».
- **Bouton « SFTP »** dans la barre principale.
- **Gestionnaire de fichiers SFTP** : ce poste et le serveur côte à côte, dossiers
  entiers, avancement et arrêt, glisser-déposer, renommer, supprimer, droits.
- **Éditeur de fichiers** intégré, des deux côtés, avec choix de l'encodage, et
  aperçu des images.
- **Palette Ctrl+K** (Ctrl+Maj+K dans un terminal ou un bureau distant) :
  connexions, onglets et commandes.
- **Connexion rapide** (`ssh user-demo@demo.example`), sans rien enregistrer.
- **Vue partagée** : deux ou trois sessions côte à côte, ou grille 2 × 2, avec
  quatre boutons dessinés à droite des onglets.
- **Changement du mot de passe du coffre** (Paramètres → Identifiants).
- **Verrouillage avec la session du poste** (réglage actif par défaut), et
  « Verrouiller le coffre » dans le menu Session.

### Sécurité
- Un nom de connexion ne peut plus faire exécuter de code dans l'interface.
- Un collage dans un champ (mot de passe compris) ne part plus vers la session.
- Coffre verrouillé, plus aucune action n'est acceptée sans son mot de passe.
- **RDP : un certificat non vérifiable est montré à la première connexion**, puis
  comparé. La question se pose donc une fois par connexion.
- Le fichier des réglages n'est lisible que par son propriétaire (Linux).
- Le coffre dérive sa clé par **Argon2id**. Un coffre local est converti à la
  première ouverture, l'ancien est gardé en `moskito.dat.avant-1.5.3-<date>` ; un
  coffre partagé reste à l'ancien format jusqu'à votre demande.
- Les exports chiffrés passent de 1 000 à 100 000 itérations.
- Le mot de passe mémorisé est confié au **trousseau du système**. Sans
  trousseau, il n'est plus mémorisé.
- Le jeton du serveur de synchro est **chiffré par le mot de passe du coffre**
  dans `options.json`, dès la première ouverture.
- **Synchronisation par serveur** : une version plus ancienne que la dernière
  reçue n'est plus appliquée (« Renvoyer ma version » ou « Importer » pour
  décider) ; un coffre neuf ne remplace plus celui du serveur ; ce qui est
  écrasé à la première rencontre est gardé en `*.distant-<date>`.
- Une séquence de terminal sans fin envoyée par un serveur ne remplit plus la
  mémoire.

### Changé
- **Le verrouillage du coffre ne ferme plus les sessions.** Elles restent
  ouvertes, mais ni clavier ni souris ne les atteignent avant le déverrouillage.

### Corrigé
- Menus dépliés : bord net, et sous Linux la barre de défilement de la liste
  ne les traverse plus.
- Un dossier peut de nouveau se créer à la racine (« + » ou clic droit sous
  l'arbre).
- Après la création du coffre puis son verrouillage, l'écran propose bien
  « Déverrouiller ».
- Windows Hello ne répond plus « This is an invalid domain » : l'interface
  s'ouvre sur `localhost`.
- Au démarrage, la synchro ne remplace plus par la copie du serveur une
  modification faite hors ligne.
- Un envoi SFTP interrompu ne laisse plus un fichier tronqué à la place de
  l'ancien.

## v1.5.2 — 2026-12-29

Paquets : Windows x64 (zip portable) et Linux x64 (`.deb`, `.rpm`, `.tar.gz`).
Sous Linux, il faut **glibc 2.38 ou plus récent**.

### Sécurité
- **La clé des serveurs SSH est vérifiée** (sessions, SFTP, tunnels et rebonds).
  À la première connexion, Moskito montre son empreinte et demande de
  l'accepter ; elle est enregistrée avec la connexion. Si elle change, la
  connexion est refusée et un avertissement s'affiche. **Les connexions
  existantes posent donc la question une fois** après la mise à jour.

### Changé
- **Licence : GPL v2 ou ultérieure.** Les paquets, qui intègrent des composants
  sous Apache 2.0, se distribuent selon la GPL v3, dont le texte est joint.
- Documentation revue pour la publication du dépôt, avec de nouvelles captures
  sur données de démonstration.

### Corrigé
- Les paquets joignent la licence du projet et les mentions des composants tiers ;
  le `.deb` ne recommande plus un terminal externe inutile.
- La page embarquée ne contient plus d'historique de synchronisation factice
  (dont un nom de poste d'exemple).
- Paquets : l'archive Linux et le `.rpm` n'enregistrent plus le compte ni le
  nom de la machine de construction.

## v1.5.1 — 2026-12-29

Paquets : Windows x64 (zip portable) et Linux x64 (`.deb`, `.rpm`, `.tar.gz`).
Sous Linux, il faut **glibc 2.38 ou plus récent**.

### Corrigé
- **Linux : icône absente** du menu et de la barre des tâches après
  installation : les fichiers d'icônes du paquet n'étaient lisibles que par
  root. Déjà présent dans les paquets 1.5.0.
- **Terminal : texte superposé aux sorties précédentes.** Les séquences à
  préfixe privé (protocole clavier « kitty » : `CSI < u`, `CSI > 1 u`…)
  étaient prises pour « restaurer le curseur » ou pour un style ; elles sont
  désormais ignorées.
- **Terminal : redimensionnement.** La réduction retire d'abord les lignes vides
  du bas ; un redimensionnement pendant un plein écran (vim, htop…) ajuste aussi
  l'écran principal ; un onglet masqué n'annonce plus une taille inventée au
  serveur ; replier la colonne est annoncé comme un redimensionnement.
- **Terminal : QR codes.** Cellules deux fois plus hautes que larges et alignées
  sur les pixels, quadrants peints, caractères posés colonne par colonne.
  L'interligne du terminal est en conséquence plus serré.

## v1.5.0 — 2026-12-28 (version finale)

Paquets : Windows x64 (zip portable) et Linux x64 (`.deb`, `.rpm`, `.tar.gz`).
Sous Linux, il faut **glibc 2.38 ou plus récent** (Ubuntu 24.04, Linux Mint 22,
Debian 13).

### Ajouté
- **Passerelle RDP** (RD Gateway) : toujours, ou seulement quand le serveur ne
  répond pas en direct, avec les identifiants de la connexion ou les siens. Le
  certificat de la passerelle est vérifié. **Pas encore essayée sur une vraie
  passerelle.**
- **Tunnels SSH** : toute connexion peut passer par une connexion SSH ; une
  session SSH peut ouvrir des redirections de ports locales et distantes.
- **Affichage et expérience RDP** appliqués : mode ajusté, fenêtre ou plein
  écran, résolution, couleurs, redimensionnement dynamique, effets du bureau.
- **Exporter les connexions** (confCons.xml) : chiffré en entier avec les mots
  de passe, ou lisible sans aucun mot de passe.
- **Importer un confCons.xml** (protégé ou non), ajouté à l'existant.
- **Nouveau logo**, thèmes **Marine** (par défaut), **Nuit** et **Neutre**.
- **Arborescence réorganisable à la souris** : glisser une connexion ou un
  dossier dans un autre dossier, entre deux éléments, ou à la racine (bandeau
  dédié). Un dossier fermé s'ouvre au survol, l'arbre défile près des bords,
  Échap annule.
- **Type de connexion modifiable** dans le panneau Propriétés.
- **Historique du terminal** à la molette.
- **Fenêtre Paramètres** : tous les réglages proposés sont désormais
  enregistrés et appliqués (enregistrement automatique, apparence, onglets à
  rouvrir, comportement des connexions, identifiants, verrouillage après
  inactivité, synchronisation, copies de sauvegarde).
- **Zone de notification** : « Réduire » peut y ranger la fenêtre. Sans zone de
  notification sur le bureau, la réduction reste ordinaire.
- **Journal de débogage** (`moskito.log`), avec en option les messages des
  moteurs RDP et SSH.
- **SSH** : clé avec phrase secrète, agent, authentification interactive, délai,
  maintien de la connexion, compression, commande à l'ouverture, encodage,
  police et couleurs du terminal, saut d'hôte.
- **Fichiers (SFTP)** : parcourir, télécharger, envoyer et créer un dossier.
- **Sécurité RDP** : niveau (NLA, TLS, automatique) et conduite devant un
  certificat non vérifiable (accepter, avertir, demander, refuser).
- **Redirections RDP** : presse-papiers (texte), son, lecteurs ou dossier
  partagé, imprimante par défaut, ports série (Moskito sous Windows). **Pas
  encore essayées sur un serveur qui les utilise.**

### Changé
- Les cinq boutons flottants de la session sont retirés : tout est dans les menus
  Session et Édition, au clavier, et sur la croix de l'onglet.
- **Couper** ne supprime plus rien : l'élément est déplacé au collage. **Copier**
  conserve tous les champs de la connexion.
- **Bandes de redimensionnement affinées** (4 px au lieu d'environ 23 px entre
  deux panneaux), marges et barres resserrées.
- **Menus opaques** dans tous les thèmes ; la liste déroulante suit le thème
  clair.

- **Redimensionnement de la fenêtre** par les quatre bords et les quatre coins.
- **Taille et position de la fenêtre** retrouvées d'un lancement à l'autre.
- **Ctrl+Maj+L** (ou Affichage) masque la colonne de gauche.
- « Enregistrer » reste visible dans le panneau Propriétés ; la barre du bas ne
  montre que les cases renseignées (« Latence » retirée) ; les échecs
  s'affichent en rouge.

### Retiré
- **VNC, Web (HTTP/HTTPS) et Take Control** : l'application se limite à RDP, SSH
  et Telnet. Les connexions existantes de ces types restent dans le fichier avec
  tous leurs réglages, sans pouvoir être ouvertes. La prise de main à distance
  sera reconçue pour la 1.6.0.
- **Réglages sans objet** : redirection de la webcam, enregistrement audio,
  chiffrement RDP ancien, langue, « ouvrir la dernière configuration »,
  « mémoriser les identifiants » (doublon) et choix de l'algorithme du coffre.
- L'ancienne interface egui (`moskito-ui`), qui n'était plus dans le binaire.

### Corrigé
- **Connexion RDP** : Moskito se fermait au passage en TLS (défaut apparu avec
  l'ajout de la passerelle).
- **Panne d'une session** : elle ne ferme plus tout le programme, seul son onglet
  se ferme avec un message.
- **Propriétés avancées** : « Appliquer » échouait dès que la fenêtre contenait
  un interrupteur ; rien n'était enregistré.
- **Thème** : « Nuit Sobre » ou « Gaming Néon » revenait à « Clair » au
  redémarrage.
- **SSH et Telnet** : un échec de connexion affiche sa cause avant la fermeture
  de l'onglet.
- **Glisser-déposer sous Linux** : il ne sélectionne plus de texte au passage.
- **Écran du coffre** : la barre de titre reste accessible (réduire, déplacer,
  fermer).
- **Double-clic sur la barre** : il agrandit la fenêtre, puis la remet à sa taille.
- **Fenêtre agrandie impossible à réduire** : elle revient à sa taille précédente.
- **RDP : écran noir** quand la taille du bureau change sans que le serveur
  renégocie la session (canal graphique, ou reconnexion à la taille de la
  fenêtre) : la nouvelle taille est annoncée à l'interface.
- **confCons.xml : redirections RDP** d'un fichier importé reprises, héritage
  dossier vers connexion compris. Des lecteurs choisis par lettre restent les
  seuls partagés sous Windows, et ne partagent rien sous Linux. « Lecteurs
  locaux » partage tous les lecteurs. Les réglages d'un dossier sont désormais
  enregistrés dans ses attributs, et donc hérités.
- **confCons.xml : attributs en double** à l'écriture (imprimantes, ports,
  cartes à puce, raccourcis, session PuTTY), qui rendaient le fichier illisible
  ailleurs. Les valeurs d'origine sont retrouvées.
- **Fermer depuis l'écran du coffre** : la confirmation s'affichait derrière
  l'écran, et la fenêtre ne se fermait pas.
- Les binaires ne contiennent plus les chemins du poste qui les a construits.
- Paquet Windows construit depuis Linux : `WebView2Loader.dll` manquait à
  l'archive, et l'application ne démarrait pas.
- **Boîtes de dialogue** : une règle CSS corrompue leur retirait cadre et largeur.
- **Création SSH et WEB** : la connexion créée était en RDP.
- **Terminal** : au-delà d'un écran de sortie, il montrait le début de
  l'historique au lieu des dernières lignes.
- **Sous-dossiers** : un élément créé ou collé depuis une connexion de deuxième
  niveau pouvait aller dans le dossier du dessus.
- **WEB** : le port et le schéma (http/https) de la connexion sont respectés.
- **Mot de passe mémorisé 30 jours** : il était relu abîmé s'il contenait des
  accents.
- **Coffre** : écriture atomique (plus de fichier tronqué en cas de coupure) ;
  enregistrement avant de quitter.
- Un refus de l'application s'affiche au lieu d'être annoncé comme réussi.
- **Take Control** : session figée après 64 entrées par relais, désynchronisation
  sous charge, bouton distant resté enfoncé, accents perdus, agent disparaissant
  de l'annuaire après une session.

- **Agent en ligne de commande** : il ne compilait plus.
- **Client en ligne de commande** : il ne pouvait pas passer par le relais, faute
  de secret, et utilisait un mot de passe par défaut.

### Sécurité
- **API locale** : le jeton d'accès est exigé partout. Elle renvoyait l'arbre et
  ses mots de passe à tout programme du poste connaissant le port.
- **Take Control** : une clé par sens (les nonces étaient réutilisés), échange
  authentifié par SPAKE2 (le mot de passe n'est plus transmis, un relais ne peut
  plus s'interposer), rejeu refusé, tailles bornées, frappes non journalisées.
- **Relais** : l'annuaire et l'ouverture de session exigent le secret.

### Technique
- Écran du terminal envoyé au plus 60 fois par seconde ; files bornées sur toute
  la chaîne Take Control ; image complète renvoyée après un retard ; logo servi
  une seule fois (page réduite de 416 à 32 Ko).
- `moskito-remote` compile à nouveau hors Linux (dépendances mal rangées).

## v1.5.0, jalon intermédiaire — 2026-12-22

### Ajouté
- **Arborescence plus lisible** (interface web **et** UI egui) : lignes
  alternées (« zebra ») pour distinguer nettement chaque ligne, rails de
  guidage pointillés dans les colonnes d'indentation et connecteurs vers
  chaque élément — repères visuels d'un explorateur de fichiers, adaptés à
  chaque thème (clair, sobre, nuit).
- **Type de connexion proposé à la création** : « Nouvelle connexion » ouvre
  un formulaire (nom, type de connexion, hôte, port) — RDP, SSH, TELNET, WEB,
  VNC ou Take Control — avec port par défaut adapté au type choisi.
- **Prise de main à distance (Take Control)** : protocole de contrôle à distance
  inspiré de RustDesk, intégré directement dans Moskito :
  - **Serveur relais `moskito-relais`** : les agents appellent le relais en
    WebSocket **sortante** — les connexions traversent donc les pare-feux,
    comme ISL Online. Le relais tient l'**annuaire des machines en ligne**
    (`GET /api/machines`) et **ponte les sessions** de contrôle ; déployable
    sur une VM centrale **ou sur un serveur local chez le client** (mode
    offline), le flux restant chiffré de bout en bout (opaque au relais) ;
  - **Agent `moskito-takecontrol-serveur`** : installé sur le poste à
    contrôler, en mode **relais** (`--relais ws://… --id bureau-01`) ou
    **direct** (réseau local, sans aucun serveur — repli offline) ;
  - **Client `moskito-takecontrol-client`** : contrôleur en mode direct ou
    `--relais ws://… --machine bureau-01` ;
  - **Connexion directe TCP** avec handshake cryptographique X25519 (clés
    éphémères, perfect forward secrecy) puis échange chiffré ChaCha20-Poly1305 ;
  - **Authentification par mot de passe** transmis chiffré (refus net côté
    serveur avec message explicite) ;
  - **Capture d'écran** du poste contrôlé (`X11Capture` via x11rb pur Rust sous
    Linux, repli sur une capture simulée) avec **diff par tuiles de 64 px** :
    seules les zones modifiées sont transmises, compressées en deflate ;
  - **Contrôle clavier/souris** injecté sur le poste contrôlé (`X11Input` via
    l'extension XTEST : mouvements, clics, molette, touches, texte Unicode) ;
  - **Presse-papier bidirectionnel** (messages dédiés client ↔ serveur) ;
  - **Keep-alive** (ping/pong) et **reconnexion automatique** avec backoff
    exponentiel (1 s → 30 s) en cas de coupure ;
  - **Onglet intégré** dans Moskito (`Take Control`, port par défaut 21114,
    icône `Remote_Assistance`) : rendu du framebuffer, envoi des entrées,
    bouton Déconnexion ;
  - **Binaires de test** `test_server` / `test_client` et scripts
    `test_local.sh` / `deploy_test.sh` pour la QA sur le réseau local.

### Technique
- **Nouveaux crates** : `moskito-relais` (serveur relais axum : annuaire,
  pont de sessions, API machines) et `moskito-remote` : `protocol` (messages
  binaires), `crypto` (X25519 + ChaCha20-Poly1305), `transport` (framing
  chiffré + compression deflate, générique TCP ou WebSocket), `ws`
  (adaptateur WebSocket sortante), `agent` (logique agent partagée),
  `capture` (X11/simulée), `inject` (XTEST/enregistreur), `frame`, `client`
  et `server` (tokio) ;
- **Intégration `moskito-core`** : `Protocol::TakeControl` (nom, port 21114,
  parsing) ;
- **Intégration `moskito-ui`** : `TabKind::Remote`, `RemoteSession`, rendu +
  entrées, icône `Remote_Assistance` ;
- **Version unique** : toutes les crates du workspace alignées (la version
  affichée par l'interface venait de `moskito-webui`, restée en arrière) ;
- **45 tests** : 30 unitaires + 7 d'intégration (session complète sur localhost,
  authentification refusée, reconnexion après coupure) + 8 protocole ;
- Clippy strict à 0 warning sur les crates concernés.

## v1.4.0 — 2026-12-19

### Ajouté
- **Thème « Clair » par défaut** : interface plate et claire, sans reflets ni
  lueurs — charge graphique minimale (confortable en rendu logiciel et en
  machine virtuelle). Les thèmes Nuit Sobre, Gaming Néon et Terminal sont
  réellement commutables depuis Paramètres → Apparence et mémorisés ; la
  surface de session reste sombre (c'est le poste distant).
- **Déverrouillage du coffre simplifié** :
  - **« Se souvenir du mot de passe sur ce poste (30 jours) »** : le coffre
    s'ouvre automatiquement au lancement — la demande n'est plus
    systématique ; la mémorisation est effaçable à tout moment ;
  - **empreinte / Windows Hello** (WebAuthn) : déverrouillage biométrique
    quand le poste le permet — le mot de passe est chiffré par la clé de
    l'empreinte, jamais stocké en clair ; là où la biométrie est absente,
    c'est la mémorisation 30 jours qui prend le relais.
- **Menus Fichier / Édition / Aide entièrement fonctionnels** — fin des
  entrées « non disponible dans l'interface web » :
  - **Ouvrir un fichier… (Ctrl+O)** : charge un autre coffre `.dat`
    (sauvegarde, clé USB, dossier partagé) — avec garde des modifications
    non enregistrées ;
  - **Enregistrer sous…** : écrit une copie chiffrée du coffre vers un
    chemin choisi (le « ~ » est déplié) ;
  - **Importer un CSV…** : import d'exports Remote Desktop Manager /
    mRemoteNG (dossiers imbriqués, protocoles, domaines, identifiants,
    avertissements de ports illisibles) ;
  - **Couper / Copier / Coller (Ctrl+X/C/V)** : coupe, copie et colle les
    connexions et dossiers de l'arbre (identifiants compris, récursif) ;
  - **Guide de démarrage** : les grands repères et raccourcis en un écran.
- **Paramètres → Import / Export et Maintenance opérationnels** : export de
  la configuration (copie chiffrée), import CSV, réinitialisation des
  réglages aux valeurs d'usine (les connexions sont conservées, l'emplacement
  du coffre est gardé), vidage du cache de synchronisation.

### Corrigé
- **Clic droit dans une session** : plus de menu intempestif — le clic droit
  est transmis au bureau distant en RDP et colle en terminal ; le menu de
  session passe par le bouton ⋯ de la barre d'actions.
- **Double barre de titre** : la fenêtre native est désormais sans
  décorations — la barre de l'interface sert de barre de titre (glisser,
  minimiser, plein écran, fermer, redimensionnement par le coin bas-droit).
- **Copie SSH** : fin du message « non disponible dans l'interface web » —
  chaîne de copie robuste (presse-papier natif → API navigateur → repli),
  idem pour le collage.
- **QR codes illisibles** : les caractères de bloc (▀▄█▌▐░▒▓) sont peints en
  rectangles bicolores, comme dans un vrai terminal.
- **Lisibilité** : Paramètres et Propriétés avancées en fenêtres centrées
  (écart texte/contrôles réduit), version affichée dynamiquement.
- **Menus illisibles au clic** : le texte des menus et listes ne passe plus
  en blanc sur fond clair — la couleur suit le thème actif.
- **Barre des tâches masquée en plein écran (Windows)** : le mode « plein
  écran » occupe désormais toute la zone de travail sans couvrir la barre
  des tâches.
- **Fenêtres modales refondues** : dialogues plus larges, coins adoucis,
  apparition animée, boutons arrondis, titres respirants (plus de capitales
  massives).

## v1.3.0 — 2026-12-18

### Changé
- **Gestion des mots de passe entièrement refondue — un seul coffre chiffré
  (`moskito.dat`)** qui contient les connexions **et** les identifiants :
  - le coffre est stocké **en local** (synchro désactivée) ou **dans le
    dossier partagé** (Nextcloud, Drive…) — dans ce cas il y est déplacé et
    partagé tel quel par toutes les machines, sans fichiers intermédiaires ;
  - **mot de passe du coffre demandé à chaque ouverture** du programme, puis
    tous les identifiants sont disponibles ;
  - **plus jamais de ressaisie** : les identifiants vivent dans le fichier
    chiffré et les sessions s'ouvrent directement ;
  - tout mot de passe saisi dans une connexion est automatiquement dans le
    coffre (il en fait partie intégrante).
- **Synchro simplifiée** : en mode Dossier partagé, le fichier est partagé
  directement (plus de `.blob`) ; le mode Serveur Moskito synchronise
  l'unique fichier `moskito.dat` (chiffré avec le mot de passe du coffre) ;
  les conflits sont conservés en `*.conflict-<date>` (jamais de perte).
- **Migration automatique** : les anciens `connections.xml` + `vault.enc` sont
  importés au premier déverrouillage (les références `vault:` deviennent des
  mots de passe dans le coffre) ; les anciens fichiers sont gardés en `.bak`.
- L'écran de déverrouillage indique l'emplacement du coffre et son mode de
  stockage ; la page Paramètres → Synchronisation reflète le nouveau modèle.

## v1.2.3 — 2026-12-18

### Corrigé
- **Affichage RDP** : le canvas suit désormais le repère du bureau distant
  (échelle CSS dédiée) — fin des images décalées ou corrompues ; adoption de
  la résolution appliquée par le serveur (redimensionnement dynamique
  effectif, ex. 1340 × 902 ajusté à la fenêtre) ; le relâchement de bouton
  est toujours transmis, même après un glissement hors canvas (le bouton
  distant ne restait plus jamais enfoncé).
- **Terminal SSH — sélection de texte** : glissé multi-lignes surligné,
  double-clic = mot, extraction et copie vers le presse-papier
  (Ctrl+Maj+C, Maj+Ins, bouton ⧉, et Ctrl+C quand une sélection existe).
- **Terminal SSH — coller** : Ctrl+Maj+V, bouton 📋, et événement de collage
  du navigateur ; Ctrl+C sans sélection reste le SIGINT du shell (« ^C »).
- **Panneaux redimensionnables** : la colonne de gauche et le panneau
  Propriétés se redimensionnent à la souris et la taille est mémorisée
  (`LeftPanelWidth`, `SessionPanelHeight`) ; le panneau Propriétés défile
  quand la hauteur est limitée.

## v1.2.2 — 2026-12-11

### Corrigé
- **Rendu de la fenêtre native sous Linux** : le renderer DMABUF de WebKitGTK
  est désactivé par défaut (variable `WEBKIT_DISABLE_DMABUF_RENDERER` toujours
  surchargeable) — l'interface s'affiche désormais correctement dès le
  lancement, y compris en machine virtuelle et en rendu logiciel.

## v1.2.1 — 2026-12-11

### Corrigé
- **Fenêtre native : contenu blanc sous Linux** — le webview n'était pas
  rattaché à la boîte GTK de la fenêtre (`build_gtk` requis sur Linux,
  `build` ailleurs) : la fenêtre s'ouvrait sans jamais afficher l'interface.

## v1.2.0 — 2026-12-11

### Ajouté
- **Interface web locale (webui)** : l'application pilote un serveur local
  (`127.0.0.1`, port aléatoire, jeton d'accès) qui sert une interface
  HTML/CSS/JS **embarquée dans le binaire** — thème sombre néon, arbre avec
  badges de protocole, recherche, onglets, barre de métriques en direct,
  menus contextuels, bouton « + », mode fenêtre/plein écran, fermeture.
- **Sessions intégrées à l'interface** : SSH et Telnet (terminal VT rendu par
  l'émulateur intégré, grille diffusée en WebSocket) ; RDP (bureau diffusé en
  rectangles RGBA dans un canvas, ~30 im/s, clics, molette, redimensionnement
  dynamique, Ctrl+Alt+Suppr). La fin de session ferme automatiquement l'onglet.
- **Propriétés avancées** (clic droit ou icône ⚙ du panneau Propriétés) :
  RDP — affichage, **passerelle RD Gateway**, expérience, redirections
  (presse-papier, imprimantes, audio…), sécurité ; SSH — authentification par
  clé, terminal, keep-alive, tunnels, SFTP ; WEB et dossiers (héritage
  multi-niveaux). Stockage dans les attributs étendus du format confCons.
- **Page Paramètres** (8 sections) : démarrage, apparence (4 thèmes),
  connexions, identifiants, protocoles, synchronisation, sauvegarde, avancé.
- **Enregistrement automatique** de la configuration 2 s après toute
  modification ; les identifiants partent dans le fichier chiffré `vault.enc`
  sans aucune saisie.
- **Synchro visible** : pastille d'état, détail des derniers changements
  (sens, fichier, date), poussée et import manuels.
- **Fenêtre native** (webview) avec icône du moustique, plein écran et
  fermeture de l'application ; repli automatique sur le navigateur par défaut
  si la fenêtre ne peut pas s'ouvrir (mode `--serve` : serveur seul).
- API REST/WebSocket locale (nouveau crate `moskito-webui`) ; modes `--serve`
  (serveur seul) et `--self-test` (contrôles de logique) conservés.

### Changé
- **Architecture 1.2.0 (avec webui)** : le moteur (confCons v2.5→v2.9, coffre
  AES-GCM, SSH, RDP IronRDP, synchro) est inchangé ; la logique partagée
  (options `options.json`, arbre, corbeille, références `vault:<nom>`) migre de
  `moskito-ui` vers `moskito-core` pour être commune aux deux interfaces.
- **Clavier RDP** : les caractères imprimables sont transmis en unicode (saisie
  exacte quelle que soit la disposition du poste distant), les touches
  spéciales en scancodes PS/2 — la saisie fonctionne dans tous les champs.
- L'API accepte le protocole « SSH » comme « SSH2 » (noms confCons).

## v1.0.2 — 2026-12-09

### Corrigé
- **RDP — les clics de souris n'avaient aucun effet** : l'événement de bouton
  était transmis avec le drapeau `MOVE` combiné (`MOVE | bouton | DOWN`) —
  certains serveurs (dont Windows Server) le traitaient comme un simple
  déplacement : le survol fonctionnait, les clics jamais. Chaque clic part
  désormais comme mstsc/FreeRDP : un déplacement puis l'événement de bouton
  **sans** `MOVE`. Validé sur une session Windows (sélections, boutons,
  navigation complète à la souris).

## v1.0.1 — 2026-12-09

Correctifs et intégration RDP issus des retours vidéo QA.

### Changé
- **Identifiants : tout dans les propriétés, stockage chiffré automatique** —
  plus aucune gestion : le menu « Coffre », la fenêtre d'identifiants, le
  bouton « Enregistrer au coffre » et les options Bitwarden/Vaultwarden ont
  disparu. Utilisateur / mot de passe / domaine se saisissent directement
  dans les propriétés de la connexion **ou du dossier** ; à l'enregistrement,
  le secret part automatiquement dans le fichier chiffré (`vault.enc`,
  AES-GCM, mot de passe maître) et la connexion ne garde qu'une référence
  (`vault:<nom>`). Si le fichier est absent ou verrouillé, sa protection se
  crée/déverrouille en une fenêtre puis l'écriture reprend.
- **Identifiants hérités par dossier** : définis sur un dossier, les
  identifiants (SSH, RDP…) s'appliquent aux connexions du dossier et des
  sous-dossiers, de niveau en niveau — chaque connexion peut décocher
  l'héritage pour garder les siens (case « Héritage du dossier »).
- **Fenêtre d'ouverture de fichier refondue** : dossier courant affiché,
  accès rapides (parent, répertoire perso, dossier de configuration) et
  liste des dossiers/fichiers toujours visible — double-clic pour ouvrir.
- **À propos affiche la version** du programme (1.0.0-alpha).

### Corrigé
- **Arbre — l'état replié n'était pas conservé** : la restauration de l'état
  déplié/replié était incomplète (un dossier absent de l'état revenait de son
  attribut `Expanded` du XML) ; l'état est désormais total, et la disposition
  s'enregistre automatiquement deux secondes après la dernière modification,
  quelle que soit la façon dont le programme se termine.
- **RDP — les clics pouvaient ne plus rien faire** : un relâchement de bouton
  arrivé hors de la zone du bureau n'était pas transmis, laissant le bouton
  distant « enfoncé » — le survol continuait de fonctionner mais plus aucun
  clic ne répondait. Le relâchement est désormais toujours transmis, et un
  bouton « enfoncé » perdu est automatiquement relâché.
- **Session SSH — le clavier partait dans le panneau Propriétés** : la saisie
  n'est plus captée par la zone Identifiants au lancement d'une session ; le
  terminal garde le focus (filtre de focus posé chaque frame, saisie limitée au
  champ réellement focusé).
- **Arbre — l'état déplié/replié n'était pas conservé** : tous les dossiers
  dépliés sont mémorisés à la fermeture (pas seulement ceux qui contiennent un
  sous-dossier), restaurés au démarrage et synchronisés avec la
  configuration.
- **RDP — le bureau ne reprenait pas la taille de l'onglet** : la session est
  redimensionnée sur la zone allouée (avec anti-rebond), y compris au
  redimensionnement de la fenêtre. Le serveur applique le changement sans
  `DeactivateAll` : la nouvelle taille est désormais adoptée dès la première
  peinture pleine écran identique à la demande — le bureau remplit alors
  toute la zone allouée et la résolution affichée suit, au lieu de rester
  figée (« Résolution — » ou ancienne taille) avec le bureau dans un coin.
- **RDP — focus à l'ouverture** : l'onglet RDP prend le focus dès son
  ouverture, la saisie clavier/souris part directement au bureau distant.
- **Synchro** : le worker tourne en boucle continue et chaque enregistrement
  de la configuration, du coffre ou des options déclenche une poussée
  immédiate.
- **RDP ouvert dans une autre fenêtre** : le bureau distant est maintenant
  dessiné **dans l'onglet Moskito** (moteur `moskito-rdp`, IronRDP) — plus de
  fenêtre `mstsc`/FreeRDP pour RDP (VNC reste en fenêtre externe). Souris,
  clavier et texte envoyés au bureau distant, affichage via le canal graphique
  EGFX.
- **SSH — la touche Entrée fermait l'onglet** : le bouton ✕ de l'onglet était
  focusable par le clavier (egui 0.37) et Entrée l'activait. Les éléments
  cliquables ne sont plus focusables.
- **Fermeture des dialogues** : les boutons Oui/Non/OK rétablissaient l'état
  « ouvert » en fin de trame ; confirmation demandée pour fermer une session
  active, fermeture effective des boîtes (mot de passe, paramètres, guide…).
- **RDP — session coupée après ~30 s** : le serveur exige une activité du
  client ; une activité de maintien est envoyée toutes les 10 s, la boucle de
  session ne bloque plus sur l'interface, et le canal Echo (MS-RDPEECO) est
  enregistré comme RustConn.
- **Barre latérale de l'arbre** : largeur par défaut divisée par deux
  (350 px) avec poignée de redimensionnement (elle ne répondait pas), plancher
  à 160 px.
- **Panneau Propriétés** : grille libellé | champ par section, champs
  contenus même quand le panneau est étroit.

## Historique — application .NET d'origine (avant la réécriture Rust)

## v1.1.1 — 2026-11-20

Correctifs issus de la QA Windows et du retour utilisateur sur la v1.1.0.

### Corrigé
- **Windows — texte blanc sur fond blanc** : l'arbre et les champs étaient
  illisibles quand le thème du bureau était clair alors que Moskito était en
  thème sombre. Un mode explicite (Clair / Sombre) est désormais épinglé, et en
  mode Système la palette suit le bureau pendant la session.
- **Windows — fenêtre console parasite** : la fenêtre noire qui accompagnait
  l'interface n'apparaît plus (`--self-test` garde sa sortie texte).
- **RDP — ouverture en plein écran** : mstsc s'ouvre en fenêtre (1280 × 800) ;
  le plein écran n'est demandé que si le réglage « Résolution » de la connexion
  est « Plein écran ». Même règle pour FreeRDP.
- **Chemins affichés sous Windows** : la barre d'état affiche le chemin réel
  abrégé en `~\…` depuis le profil utilisateur (au lieu de `~\Moskito\…`).
- **Panneau Propriétés** : tous les champs et listes ont la même largeur (plus
  de champs « trop larges » à côté de champs « trop fins »), le port est
  libellé « Port TCP (1 à 65535) ».
- **Panneau de l'arbre** : largeur maximale proportionnée à la fenêtre ; une
  largeur mémorisée sur grand écran ne réduit plus la zone de session sur un
  écran 1024 px.

## v1.1.0

### Ajouté
- **Corbeille (annuler une suppression)** : « Supprimer » déplace la connexion
  ou le dossier dans une corbeille au lieu de le détruire. Panneau « Corbeille »
  (bouton de la barre d'outils de l'arbre avec compteur, menu Édition) avec
  **Restaurer** (remet à l'emplacement d'origine, la racine sinon) et
  **Supprimer définitivement** (confirmation). Persistance dans le fichier de
  connexions : un dossier racine technique `_trash` (container `confCons.xml`
  ordinaire, masqué de l'arbre Moskito) + attribut technique
  `MoskitoTrashOrigin` pour l'emplacement d'origine — format v2.5 → v2.9
  inchangé ; le .NET affiche `_trash` comme un dossier normal et perd
  l'attribut en cas de réécriture (la restauration retombe alors sur la
  racine).
- **Snippets de commandes** (menu Session → « Snippets de commandes… ») :
  bibliothèque globale de commandes enregistrées (nom, commande, raccourci),
  ajout / mise à jour / suppression, persistance dans `snippets.json`.
  **Double-clic = envoie la commande au terminal actif suivie de Entrée** ;
  « Insérer (sans Entrée) » colle la commande à éditer.
- **Recherche dans le terminal** (Ctrl+Shift+F sur un onglet terminal) : champ
  de recherche, occurrences précédente/suivante, surlignage de toutes les
  occurrences du scrollback en couleur d'accent (occurrence courante plus
  marquée), position « 3/12 », Échap ferme. Recherche calculée côté UI sur les
  lignes de vue (`moskito-terminal` inchangé).
- **Restauration des onglets au démarrage** : les onglets ouverts sont
  mémorisés à la fermeture (id de connexion + type, dans la disposition) et
  restaurés au démarrage avec l'action **« Se reconnecter »** — aucune session
  réseau ni demande de mot de passe automatique au démarrage. Option
  « Rouvrir les onglets à la fermeture » (Paramètres → Onglets & panneaux,
  activée par défaut).
- **Gestion des identifiants à 4 sources explicites** (panneau Propriétés) : un
  seul champ « Source des identifiants » remplace l'ancien couple de boutons
  « Coffre… » / « Bitwarden… » — **Saisie manuelle** (le champ mot de passe,
  compatibilité des connexions existantes), **Coffre intégré** (réf
  `vault:<nom>`), **Demander à l'ouverture** (rien de stocké, mot de passe
  demandé à chaque session) et **Bitwarden / Vaultwarden** (réf `bw:<id>`).
  La zone sous la source ne montre que ce qui la concerne (le champ mot de
  passe disparaît hors saisie manuelle), le nom de l'identifiant choisi est
  affiché et la source est héritée du dossier avec la case « Mot de passe ».
  Format `confCons` inchangé, anciennes références compatibles sans migration.
- **Assistant Bitwarden** (dialogue dédié) : configuration guidée étape par
  étape du coffre tierce — État → Serveur → Connexion → Vérification, **une
  seule action par étape** et messages français précis (CLI `bw` absente →
  installation guidée, serveur Vaultwarden injoignable → champ URL + test de
  connexion, non connecté → ouverture de session, verrouillé → déverrouillage).
  Diagnostic structuré (`moskito-tools::bitwarden::diagnostic`) testé état par
  état ; `bw login` piloté depuis l'assistant (mot de passe maître par variable
  éphémère, jamais en ligne de commande).
- **Client RDP embarqué** (crate `moskito-rdp`, moteur sans UI) : connexion
  TCP + TLS + NLA (CredSSP/NTLM) et rendu de l'écran distant dans l'onglet via
  la bibliothèque IronRDP — flux de pixels RGBA agrégés (~30 im/s), entrées
  clavier/souris, résolution dynamique (canal Display Control, reconnexion de
  repli). Destiné à remplacer le lancement externe `mstsc`/`xfreerdp` ; non
  encore câblé dans l'interface. 59 tests sans vrai serveur (`docs/rust.md`).

### Modifié
- **Sélection d'identifiant sans impasse** : le coffre intégré propose son
  déverrouillage directement dans la fenêtre de sélection (fini le renvoi au
  menu Coffre), et le sélecteur Bitwarden donne accès à l'assistant guidé dès
  qu'un problème bloque (CLI, serveur, session).
- **Nouveau layout de la fenêtre principale** : l'arbre de connexions devient une
  colonne étroite à gauche (~260 px) et toute la largeur restante va à la zone de
  visualisation (onglets + terminal/RDP). Sous l'arbre, un panneau
  **« Propriétés » en édition directe** remplace la popup d'édition (supprimée) :
  tous les paramètres visibles d'un coup d'œil, frappe immédiate sans validation
  par champ (« ● modifié » dans la barre d'état), Ctrl+S / Fichier → Enregistrer
  pour valider, bouton « Réinitialiser » pour recharger les valeurs du modèle —
  hauteur du panneau redimensionnable et mémorisée. Les métriques live (état de
  session, icône protocole, nom, durée, débit ↓/↑, latence, résolution) passent
  dans une fine barre en bas de la visualisation ; les badges « paramètres
  actifs » rejoignent le panneau Propriétés.

## v1.0.0 — 2026-11-18

### Ajouté
- **Réécriture complète en Rust** : l'application est désormais un binaire unique
  (`Moskito`, UI [egui](https://github.com/emilk/egui)) sans dépendance d'exécution —
  7,8 Mo contre 41 Mo pour la version .NET, démarrage instantané. Le code .NET reste
  dans le dépôt comme référence de compatibilité.
- **Moteurs portés avec parité** : terminal VT100/xterm (`moskito-terminal`), sessions
  SSH et Telnet (`moskito-net`, SSH via russh avec shell PTY interactif), synchro
  multi-machines offline-first (`moskito-sync`), coffre Bitwarden et lanceurs système
  (`moskito-tools`) — les fichiers de configuration (`confCons.xml`, `vault.enc`,
  `options.json`, `sync-state.json`) sont **compatibles dans les deux sens** avec la
  version .NET : aucun migration.
- **Terminal intégré** : rendu des couleurs SGR (256 couleurs + RVB), curseur
  clignotant, sélection souris avec copie automatique, collage, molette (scrollback
  2 000 lignes), redimensionnement en direct.
- **326 tests Rust** (émulateur, protocoles, synchro, outils, UI) + les 274 tests .NET
  conservés — `cargo clippy` sans avertissement, aucun `unsafe`.
- Paquets Rust : `.deb`, `.rpm`/`nfpm`, zip portable Windows + installateur Inno
  Setup, CI Linux et Windows avec cache Cargo, release automatique sur tag (`docs/rust-packaging.md`).

### Modifié
- L'interface reste en français et visuellement identique : arbre de connexions,
  onglets, panneau Session, éditeur, Paramètres (6 pages), guide de premier
  démarrage, coffre intégré et Bitwarden.
- La **durée** du panneau Session court depuis l'ouverture de la session (elle
  repartait à zéro au changement d'onglet).
- Le rendu du terminal affiche correctement les caractères répétés et rafraîchit
  à l'arrivée des sorties serveur (les deux étaient affectés par le portage).
- **Windows** : les clés SSH (`%USERPROFILE%\.ssh`) et les polices utilisateur
  (Inter) sont désormais détectées, le PATH de la CLI `bw` est découpé selon la
  plateforme, et les fichiers suivis par la synchro sont comparés par contenu
  (la seule date ne distinguait pas deux écritures rapprochées).

### Limites connues
- Sous Windows, certaines machines affichent malgré tout l'avertissement
  « Impossible d'identifier l'éditeur » de mstsc (contrôle d'éditeur appliqué par
  le système, indépendant du fichier .rdp). Astuce : cocher « Ne pas me redemander
  pour les connexions à cet ordinateur » dans le dialogue — la piste de correction
  (fichier .rdp signé) reste au [roadmap](ROADMAP.md).
- L'italique du terminal n'est pas rendu (egui ne sait pas incliner les glyphes
  sans police italique dédiée) ; gras, souligné, inverse et atténué sont rendus.

## v0.3.0 — 2026-11-18

### Ajouté
- **Modes de synchronisation** : *Désactivé*, *Serveur Moskito*, ou **Dossier partagé**
  (Drive, Nextcloud, Syncthing, SMB) — même moteur de fusion sans perte, transport
  par fichiers chiffrés, changement de mode à tout moment **sans perte de données**.
- **Serveur de synchro installable en 3 commandes** : image Docker (multi-stage,
  non-root, healthcheck) + `docker-compose.yml`, guide complet (binaire, systemd,
  HTTPS via reverse proxy).
- **Coffre : intégré ou tierce** — choix au démarrage (guide) et dans les Paramètres ;
  configuration du serveur **Vaultwarden/Bitwarden**, **installation automatique des
  pré-requis** (CLI `bw`, source officielle + SHA-256), **test de connexion**, et copie
  optionnelle des identifiants tierces vers le coffre intégré (par connexion ou en masse).
- **Outils standard sous Windows** : RDP via `mstsc`, SSH/Telnet via PuTTY (repli
  terminal intégré), VNC via `tvnviewer` — aucune dépendance à installer.
- **Mémoire de disposition** : panneaux, largeurs, hauteur du panneau Session et état
  déplié/replié de l'arbre enregistrés à la fermeture, restaurés au démarrage.
- **Panneau Session auto-ajustable** en hauteur selon son contenu.
- **Script de diagnostic Windows** (`packaging/windows/diagnostic.bat`) : collecte
  locale (journal d'événements, GPU, tentative de lancement) pour le support.

### Modifié
- La barre de connexion rapide est masquée par défaut.
- Documentation : README refondu (galerie de captures, fonctionnalités, installation
  par plateforme), `CHANGELOG`, `ROADMAP`, `SECURITY` (signalement privé GitHub),
  `ATTRIBUTION` (crédits mRemoteNG et composants), `docs/architecture.md`.
- Fondation de la future réécriture Rust (`crates/moskito-core`) : compatibilité
  `confCons.xml` vérifiée dans les deux sens avec le code .NET.

### Limites connues
- Sous Windows, certaines machines affichent malgré tout l'avertissement
  « Impossible d'identifier l'éditeur » de mstsc (contrôle d'éditeur appliqué par
  le système, indépendant du fichier .rdp). Astuce : cocher « Ne pas me redemander
  pour les connexions à cet ordinateur » dans le dialogue — la piste de correction
  (fichier .rdp signé) reste au [roadmap](ROADMAP.md).

## v0.2.0 — 2026-11-17

### Ajouté
- **Terminal SSH/Telnet interactif** : émulateur VT100/xterm intégré (couleurs 256 +
  RVB, curseur, scrollback 2 000 lignes, écran alternatif — `htop`, `vim`, `sudo`),
  saisie directe au clavier, sélection/copie/coller, redimensionnement du shell en
  direct. Le champ « commande » a disparu.
- **Synchronisation multi-machines offline-first** : petit serveur auto-hébergé
  (`Moskito.SyncServer`, blobs versionnés, jeton Bearer, mono-fichier + service
  systemd), moteur client (file d'attente hors ligne, backoff, merge LWW sans perte,
  copies `*.conflict-<date>`), **blobs chiffrés AES-GCM côté client** (clé dérivée du
  mot de passe maître), page *Paramètres → Synchro* avec statut en direct.
- **Coffre Bitwarden / Vaultwarden** (CLI `bw`) : import d'identifiants depuis
  l'éditeur de connexion, résolution `bw:<ref>` à l'ouverture de session.
- **Panneau « Session »** (remplace le panneau Config) : latence (sonde TCP), débit
  ↓/↑, durée, résolution, chiffrement, badges des paramètres actifs.
- **Popup d'édition refondue** : boutons alignés à droite, contrôles uniformes,
  mots de passe toujours masqués, sélecteurs de couleurs avec pastilles, icônes avec
  aperçu, vraies valeurs pour chaque champ.
- **Guide de premier démarrage** : assistant 5 étapes, rejouable via *Aide*.

### Corrigé
- Combo Protocole vide dans l'éditeur ; alias « General » → « Général » des données
  anciennes ; navigation des pages Paramètres (binding `Tag` muet) ; libellés
  français manquants (Couleur, Couleur de l'onglet, Couleur du cadre, Ouvrir en
  console) ; statuts SSH qui affichaient le nom d'utilisateur.

## v0.1.0 — 2026-11-12

### Ajouté
- Arbre de connexions, onglets de session, panneau de propriétés, popup d'édition,
  connexion rapide, recherche, clic droit complet.
- Protocoles : SSH et Telnet intégrés, RDP via FreeRDP (fenêtre enfant, resize
  dynamique, fermeture auto de l'onglet à la déconnexion), VNC (TigerVNC), HTTP/HTTPS.
- Coffre de mots de passe (AES-GCM + PBKDF2), héritage dossier → connexion,
  import `confCons.xml` de mRemoteNG (v2.5 → v2.9), import CSV.
- Logo à fond transparent, icônes par type (dossier, protocoles), champ Domaine,
  libellés français.
- Paquets : `.deb`, RPM (`rpmbuild`/`nfpm`), Flatpak, **portage Windows** (win-x64
  autonome + installateur Inno Setup), CI Linux + Windows.
