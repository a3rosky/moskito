"use strict";
/* Interface en anglais. Le code et la page restent écrits en français ; en
   anglais, le texte affiché est remplacé au passage. Les valeurs enregistrées
   restent françaises : `texteFr` les relit telles qu'écrites. Une clé avec « {} »
   couvre un message à trous. Les zones marquées translate="no" (noms saisis,
   fichiers) ne sont pas touchées. */

const ANGLAIS = {
  /* menus et barre */
  "Fichier": "File", "Session": "Session", "Édition": "Edit", "Affichage": "Display", "Aide": "Help",
  "＋ Nouvelle connexion": "＋ New connection", "📂 Ouvrir un fichier…": "📂 Open a file…", "💾 Enregistrer": "💾 Save",
  "Enregistrer sous…": "Save as…", "Importer des connexions…": "Import connections…",
  "Exporter les connexions…": "Export connections…", "⚙ Paramètres…": "⚙ Settings…", "Quitter": "Quit",
  "▶ Se connecter": "▶ Connect", "Entrée": "Enter", "⏹ Déconnecter": "⏹ Disconnect", "📁 Fichiers…": "📁 Files…", "Fichiers de la session affichée, sinon de la connexion sélectionnée": "Files of the session shown, otherwise of the selected connection",
  "Fichiers — {}": "Files — {}", "Fichiers de la session affichée": "Files of the session shown",
   "Les fichiers demandent une connexion SSH ou RDP": "Files need an SSH or RDP connection",
  "Le transfert de fichiers passe par une connexion SSH ou RDP": "File transfer needs an SSH or RDP connection",
  "Les droits ne se règlent pas sur un partage Windows": "Permissions cannot be set on a Windows share",
  "accès refusé par le PC distant": "access denied by the remote computer", "choisissez d'abord un partage, par exemple C$": "choose a share first, for example C$",
  "un partage ne se modifie pas d'ici": "a share cannot be changed from here", "fichier utilisé par un programme du PC distant": "file in use on the remote computer",
  "disque plein sur le PC distant": "disk full on the remote computer", "un déplacement reste dans le même partage": "items can only be moved within one share",
  "le PC distant refuse ces identifiants — vérifiez l'utilisateur, le mot de passe et le domaine": "the remote computer refuses these credentials — check the user, password and domain",
  "partage de fichiers injoignable sur {} — activez « Partage de fichiers et d'imprimantes » dans le pare-feu du PC distant ({})": "file sharing unreachable on {} — allow “File and printer sharing” in the remote computer's firewall ({})",
  "accès refusé à {} : il faut un compte administrateur ; avec un compte local, autorisez aussi les partages administratifs à distance (LocalAccountTokenFilterPolicy)": "access to {} denied: an administrator account is needed; with a local account, also allow remote administrative shares (LocalAccountTokenFilterPolicy)",
  "renseignez l'utilisateur et le mot de passe de cette connexion": "fill in the user and password of this connection",
  "⚡ Connexion rapide…": "⚡ Quick connect…", "🔑 Identifiants du coffre…": "🔑 Vault credentials…",
  "🔒 Verrouiller le coffre": "🔒 Lock the vault", "⛶ Plein écran": "⛶ Full screen", "Copier la sélection": "Copy selection",
  "Ctrl+Maj+C": "Ctrl+Shift+C", "Coller": "Paste", "Ctrl+Maj+V": "Ctrl+Shift+V", "Envoyer Ctrl+Alt+Suppr": "Send Ctrl+Alt+Del",
  "Couper": "Cut", "Copier": "Copy", "Dupliquer la connexion": "Duplicate connection", "Renommer": "Rename",
  "🔍 Rechercher…": "🔍 Search…", "Ctrl+K · Ctrl+Maj+K": "Ctrl+K · Ctrl+Shift+K", "▢ Une seule session": "▢ Single session",
  "◫ Deux côte à côte": "◫ Two side by side", "⫼ Trois côte à côte": "⫼ Three side by side", "⊞ Grille 2 × 2": "⊞ 2 × 2 grid",
  "Tout déplier": "Expand all", "Tout replier": "Collapse all", "Masquer / afficher la colonne de gauche": "Hide / show the left column",
  "Ctrl+Maj+L": "Ctrl+Shift+L", "☑ Panneau Connexions": "☑ Connections panel", "☑ Panneau Propriétés": "☑ Properties panel",
  "☑ Barre de métriques": "☑ Metrics bar", "☐ Panneau Connexions": "☐ Connections panel",
  "☐ Panneau Propriétés": "☐ Properties panel", "☐ Barre de métriques": "☐ Metrics bar", "Guide de démarrage": "Getting started",
  "ℹ À propos de Moskito": "ℹ About Moskito",   "Identifiants du coffre": "Vault credentials", "Coffre": "Vault", "Paramètres": "Settings", "Réduire": "Minimise",
  "Mode fenêtre / plein écran": "Windowed / full screen", "Fermer Moskito": "Close Moskito",

  /* colonne de gauche et propriétés */
  "Connexions": "Connections", "Nouvelle connexion ou nouveau dossier": "New connection or folder",
  "🔍 Rechercher (nom, hôte, utilisateur)…": "🔍 Search (name, host, user)…", "⤒ Déposer ici pour placer à la racine": "⤒ Drop here to move to the root",
  "Redimensionner": "Resize", "Propriétés ·": "Properties ·", "Propriétés avancées": "Advanced properties",
  "Connexion": "Connection", "Connexion · {}": "Connection · {}", "Dossier · {}": "Folder · {}", "Alt+Entrée": "Alt+Enter",
  "dossier · paramètres de la connexion": "folder · connection settings", "Nom": "Name", "Hôte / IP": "Host / IP", "Port TCP": "TCP port", "Identifiants": "Credentials",
  "Héritage": "Inheritance", "Identifiant enregistré dans le coffre": "Credential saved in the vault",
  "Gérer les identifiants du coffre": "Manage vault credentials", "Utilisateur": "User", "Mot de passe": "Password",
  "Domaine": "Domain", "Enregistrer": "Save", "Annuler": "Cancel", "Saisie manuelle": "Typed here",
  "✓ Hérite du dossier {}": "✓ Inherits from folder {}", "Hériter du dossier {}": "Inherit from folder {}",
  "Hérité du dossier": "Inherited from the folder", "Aucune session ouverte": "No open session",
  "Double-cliquez sur une connexion pour démarrer une session": "Double-click a connection to start a session",

  /* barre d'état et synchronisation */
  "Session ouverte": "Session open", "Aucune session": "No session", "Hôte": "Host", "Port": "Port", "Résolution": "Resolution",
  "Débit": "Rate", "Durée": "Duration", "Chiffrement": "Encryption", "Aucun": "None",
  "Voir le détail des synchronisations": "Show synchronisation details", "Synchronisé": "Synchronised",
  "Synchronisation à jour": "Synchronisation up to date", "Pousser la configuration": "Push the configuration",
  "↑ Pousser": "↑ Push", "Importer l'état distant": "Import the remote state", "↓ Importer": "↓ Import",
  "Remplacer la version du serveur par celle de ce poste (celle du serveur est d'abord copiée ici)": "Replace the server version with this computer's (the server one is copied here first)",
  "⇈ Renvoyer ma version": "⇈ Send my version again", "dernier passage : —": "last run: —", "dernier passage : {}": "last run: {}",
  "aucun passage": "never run", "il y a {}": "{} ago", "Synchronisation inactive": "Synchronisation off",
  "Synchronisation désactivée": "Synchronisation off", "Synchronisation active": "Synchronisation on",
  "Synchronisation": "Synchronisation", "Synchronisation lancée": "Synchronisation started", "Import lancé": "Import started",
  "Envoi de la version de ce poste lancé": "Sending this computer's version", "Cache de synchronisation vidé": "Synchronisation cache cleared",
  "Coffre partagé directement dans le dossier": "Vault shared directly in the folder", "envoyé": "sent", "reçu": "received",
  "Poussé vers le support de synchronisation": "Pushed to the synchronisation target",
  "Importé depuis le support de synchronisation": "Imported from the synchronisation target",
  "Conflit — une copie de sécurité *.conflict a été conservée": "Conflict — a *.conflict safety copy was kept",
  "Synchronisation en cours…": "Synchronising…", "Synchronisé.": "Synchronised.", "Import de l'état distant…": "Importing the remote state…",
  "État distant importé.": "Remote state imported.", "Version de ce poste renvoyée.": "This computer's version was sent again.",
  "État distant importé — copies locales conservées en *.conflict-<date>.": "Remote state imported — local copies kept as *.conflict-<date>.",
  "Conflit(s) : la copie locale a été conservée en *.conflict-<date>, la version distante a été appliquée.": "Conflict(s): the local copy was kept as *.conflict-<date>, the remote version was applied.",
  "distant injoignable : {}": "remote unreachable: {}", "Dossier de synchro injoignable : {}": "Sync folder unreachable: {}",
  "déchiffrement impossible : secret de synchro incorrect ou paquet altéré": "cannot decrypt: wrong vault password or damaged data",
  "Poussée": "Push", "Import": "Import", "Envoi": "Sending", "Vidage du cache": "Clearing the cache",
  "Poussée effectuée": "Push done", "Import effectuée": "Import done", "Vidage du cache effectuée": "Cache cleared",
  "Renvoyer la version de ce poste": "Send this computer's version again",
  "La version du serveur sera remplacée par celle de ce poste. Une copie de celle du serveur est d'abord gardée ici. Continuer ?": "The server version will be replaced with this computer's. A copy of the server one is kept here first. Continue?",

  /* paramètres */
  "Moskito — configuration locale": "Moskito — local configuration", "Moskito {} — configuration locale": "Moskito {} — local configuration", "✕ Fermer": "✕ Close", "Échap": "Esc",
  "Application": "Application", "Général": "General", "Apparence": "Appearance", "Protocoles": "Protocols", "Données": "Data",
  "Sauvegarde": "Backup", "Avancé": "Advanced", "Comportement de base de l'application au démarrage et à la fermeture.": "Basic behaviour at start-up and on exit.",
  "Démarrage": "Start-up", "Restaurer les onglets ouverts": "Restore open tabs",
  "Rouvre les sessions actives lors de la dernière fermeture.": "Reopens the sessions that were active at the last exit.",
  "Réduire dans la zone de notification": "Minimise to the notification area",
  "L'application reste active en arrière-plan.": "The application keeps running in the background.", "Enregistrement": "Saving",
  "Enregistrement automatique": "Automatic saving", "Sauvegarde la configuration à chaque modification.": "Saves the configuration on every change.",
  "Intervalle d'enregistrement": "Saving interval", "Délai maximal entre deux sauvegardes automatiques.": "Longest delay between two automatic saves.",
  "Thème, densité et rendu de l'interface.": "Theme, density and rendering.", "Thème": "Theme", "Marine": "Navy", "Nuit": "Night",
  "Neutre": "Neutral", "Gaming Néon": "Neon gaming", "Terminal": "Terminal", "Densité de l'interface": "Interface density",
  "Compacte": "Compact", "Confort": "Comfortable", "Aérée": "Spacious", "Taille du texte": "Text size",
  "Effets de lueur (néon)": "Glow effects (neon)", "Halos lumineux sur les éléments actifs.": "Light halos on active elements.",
  "Animations": "Animations", "Transitions douces des menus et onglets.": "Smooth menu and tab transitions.",
  "Afficher la barre de métriques": "Show the metrics bar", "Langue": "Language",
  "Français, ou anglais. Les noms et valeurs que vous avez saisis ne changent pas.": "French or English. The names and values you typed stay as they are.",
  "Comportement par défaut des sessions et de l'arbre.": "Default behaviour of sessions and of the tree.", "Sessions": "Sessions",
  "Fermer l'onglet à la fin de la session": "Close the tab when the session ends",
  "L'onglet se clôture automatiquement quand la session distante se termine (exit, déconnexion).": "The tab closes by itself when the remote session ends (exit, sign-out).",
  "Confirmer avant de fermer une session active": "Ask before closing an active session",
  "Ouvrir les connexions en double-clic": "Open connections with a double-click",
  "Un simple clic sélectionne, un double-clic connecte.": "One click selects, a double-click connects.",
  "Comportement à l'ouverture": "When opening", "Nouvel onglet": "New tab", "Onglet courant": "Current tab",
  "Arbre des connexions": "Connection tree", "Afficher les hôtes à droite des noms": "Show hosts next to names",
  "Afficher les badges de protocole": "Show protocol badges", "Déplier les dossiers au démarrage": "Expand folders at start-up",
  "Les connexions et leurs identifiants sont enregistrés dans un seul fichier chiffré.": "Connections and their credentials are stored in a single encrypted file.",
  "Stockage": "Storage", "Emplacement du fichier chiffré": "Location of the encrypted file",
  "Vide : dossier de configuration de Moskito. Sans effet en mode Dossier partagé.": "Empty: Moskito's configuration folder. No effect in Shared folder mode.",
  "Emplacement par défaut": "Default location", "AES-256-GCM, clé dérivée du mot de passe par Argon2id.": "AES-256-GCM, key derived from the password with Argon2id.",
  "Protection": "Protection", "Mot de passe du coffre": "Vault password", "Changer…": "Change…",
  "Ce coffre partagé utilise l'ancien chiffrement": "This shared vault uses the old encryption",
  "À renforcer quand tous les postes qui le partagent sont à jour.": "Strengthen it once every computer sharing it is up to date.",
  "Renforcer…": "Strengthen…", "Verrouiller avec la session du poste": "Lock with the computer session",
  "Les sessions distantes restent ouvertes.": "Remote sessions stay open.", "Saisie": "Typing",
  "Mémoriser les identifiants saisis dans les propriétés": "Remember credentials typed in the properties",
  "Hériter des identifiants du dossier parent": "Inherit credentials from the parent folder",
  "Héritage multi-niveaux : dossier → sous-dossier → connexion.": "Multi-level inheritance: folder → subfolder → connection.",
  "Verrouiller après": "Lock after", "{} min d'inactivité": "{} min of inactivity", "Jamais": "Never",
  "Valeurs par défaut et réglages de chaque protocole.": "Defaults and settings of each protocol.",
  "RDP — Bureau à distance": "RDP — Remote desktop", "Affichage RDP des nouvelles connexions.": "RDP display for new connections.",
  "Ajuster à la fenêtre": "Fit to window", "Onglet intégré": "Embedded tab", "Qualité des couleurs": "Colour depth", "32 bits": "32 bits",
  "Redimensionnement dynamique": "Dynamic resizing", "Adopte la taille appliquée par le serveur.": "Adopts the size applied by the server.",
  "Presse-papiers partagé": "Shared clipboard", "Texte copié d'un poste, collé sur l'autre. Modifiable par connexion.": "Text copied on one computer, pasted on the other. Can be set per connection.",
  "Son du poste distant": "Remote sound", "Joué sur ce poste. Modifiable par connexion.": "Played on this computer. Can be set per connection.",
  "SSH — Terminal sécurisé": "SSH — Secure terminal", "Police du terminal": "Terminal font", "Palette du terminal": "Terminal colours",
  "Vert sur noir": "Green on black", "Gris sur noir": "Grey on black", "Blanc sur noir": "White on black", "Solarisé": "Solarized",
  "Conserver les sessions (keep-alive)": "Keep sessions alive",
  "Partage de la configuration entre vos machines — les fichiers locaux font foi, tout ce qui transite est chiffré.": "Share the configuration between your computers — local files prevail, everything sent is encrypted.",
  "Mode": "Mode", "Mode de synchronisation": "Synchronisation mode", "Désactivé": "Off", "Dossier partagé": "Shared folder",
  "Serveur Moskito": "Moskito server", "dossier partagé": "shared folder",
  "Drive, Nextcloud, Syncthing… le coffre moskito.dat y est déposé.": "Drive, Nextcloud, Syncthing… the moskito.dat vault is stored there.",
  "Utilisé quand le mode « Serveur Moskito » est choisi ci-dessus.": "Used when the “Moskito server” mode is selected above.",
  "Adresse du serveur": "Server address", "Celle de votre serveur de synchro, port compris.": "Your sync server's address, with the port.",
  "Jeton du serveur": "Server token", "Conservé chiffré. Vide : le jeton enregistré est gardé.": "Stored encrypted. Empty: the saved token is kept.",
  "Essai de la connexion": "Connection test", "Les deux postes ouvrent leur coffre avec le même mot de passe.": "Both computers open their vault with the same password.",
  "Tester": "Test", "Essai en cours…": "Testing…", "Essai indisponible en démonstration.": "Not available in the demo.",
  "Vos connexions et identifiants sont chiffrés avec le mot de passe du coffre — rien de lisible ne transite ni ne se stocke.": "Your connections and credentials are encrypted with the vault password — nothing readable is sent or stored.",
  "Fonctionnement": "Operation", "Synchronisation automatique": "Automatic synchronisation",
  "Envoi à chaque enregistrement, puis surveillance continue.": "Sends on every save, then keeps watching.",
  "Importer l'état distant au démarrage": "Import the remote state at start-up", "Conserver un backup en cas de conflit": "Keep a backup on conflict",
  "Le fichier écrasé est sauvé en *.conflict-date — jamais de perte.": "The overwritten file is saved as *.conflict-date — nothing is lost.",
  "Fréquence de vérification": "Check frequency", "Toutes les 15 s": "Every 15 s", "Toutes les 30 s": "Every 30 s",
  "Toutes les 60 s": "Every 60 s", "Toutes les 5 min": "Every 5 min",
  "Serveur joignable et jeton accepté. {}": "Server reachable and token accepted. {}",
  "Serveur joignable et jeton accepté. Un coffre y est déjà présent.": "Server reachable and token accepted. It already holds a vault.",
  "Serveur joignable et jeton accepté. Aucun coffre pour l'instant.": "Server reachable and token accepted. No vault on it yet.",
  "Serveur joignable et jeton accepté. Un coffre y est déjà présent. Attention : sans https, le jeton circule en clair sur le réseau.": "Server reachable and token accepted. It already holds a vault. Warning: without https, the token travels unencrypted.",
  "Serveur joignable et jeton accepté. Aucun coffre pour l'instant. Attention : sans https, le jeton circule en clair sur le réseau.": "Server reachable and token accepted. No vault on it yet. Warning: without https, the token travels unencrypted.",
  "L'adresse doit commencer par http:// ou https://": "The address must start with http:// or https://",
  "Saisissez le jeton de ce serveur": "Type this server's token", "Jeton refusé par le serveur": "Token refused by the server",
  "Cette adresse ne répond pas comme un serveur de synchronisation Moskito ({})": "This address does not answer like a Moskito sync server ({})",
  "Serveur injoignable : {}": "Server unreachable: {}",
  "Copies de sécurité automatiques de la configuration.": "Automatic safety copies of the configuration.", "Copies automatiques": "Automatic copies",
  "Effectuer une sauvegarde à chaque enregistrement": "Make a backup on every save", "Nombre de copies conservées": "Number of copies kept",
  "5 copies": "5 copies", "10 copies": "10 copies", "20 copies": "20 copies", "50 copies": "50 copies",
  "Dossier des sauvegardes": "Backup folder", "Dossier « Backups » à côté du coffre": "“Backups” folder next to the vault",
  "Restaurer": "Restore", "Revenir à une copie": "Go back to a copy",
  "Connexions et identifiants reprennent leur contenu d'alors ; l'état actuel est gardé à côté du coffre.": "Connections and credentials return to what they were; the current state is kept next to the vault.",
  "Aucune copie pour l'instant.": "No copy yet.", "Restaurer une copie": "Restore a copy",
  "Revenir à la copie du {} ? L'état actuel est gardé à côté du coffre.": "Go back to the copy of {}? The current state is kept next to the vault.",
  "Mot de passe de cette copie": "Password of this copy", "Mot de passe du coffre à la date de la copie": "Vault password at the date of the copy",
  "Mot de passe incorrect": "Wrong password", "Copie de sécurité restaurée": "Safety copy restored", "Copie de sécurité restaurée.": "Safety copy restored.",
  "Restauration impossible : {}": "Cannot restore: {}", "Copie introuvable": "Copy not found", "Copie illisible : {}": "Unreadable copy: {}",
  "Import / Export": "Import / Export", "Exporter les connexions": "Export connections",
  "Fichier confCons.xml : chiffré avec les mots de passe, ou lisible sans aucun.": "confCons.xml file: encrypted with passwords, or readable without any.",
  "Exporter…": "Export…", "Importer des connexions": "Import connections",
  "Fichier CSV ou confCons.xml, ajouté à l'existant.": "CSV or confCons.xml file, added to what you have.", "Importer…": "Import…",
  "Options de diagnostic et de maintenance — à manipuler avec précaution.": "Diagnostic and maintenance options — handle with care.",
  "Diagnostic": "Diagnostics", "Journal de débogage": "Debug log",
  "Événements de Moskito dans moskito.log, dans son dossier de configuration.": "Moskito events in moskito.log, in its configuration folder.",
  "Niveau de journalisation": "Log level", "Erreur": "Error", "Avertissement": "Warning", "Information": "Information", "Débogage": "Debug",
  "Redirection des journaux RDP/SSH vers fichier": "Send RDP/SSH logs to the file",
  "Messages des moteurs de connexion, dans le même fichier.": "Messages from the connection engines, in the same file.",
  "Maintenance": "Maintenance", "Réinitialiser les réglages": "Reset settings",
  "Restaure les valeurs d'usine — les connexions sont conservées.": "Restores factory values — connections are kept.",
  "Réinitialiser…": "Reset…", "Vider le cache de synchronisation": "Clear the synchronisation cache", "Vider": "Clear",
  "Les modifications prennent effet avec « Appliquer ».": "Changes take effect with “Apply”.", "Fermer": "Close", "Appliquer": "Apply",
  "Ces paramètres remplacent ceux hérités du dossier parent.": "These settings override those inherited from the parent folder.",
  "Paramètres appliqués": "Settings applied", "Paramètres non enregistrés : {}": "Settings not saved: {}",
  "Option activée": "Option on", "Option désactivée": "Option off", "Thème appliqué : {}": "Theme applied: {}",
  "« {} » : non disponible dans l'interface web": "“{}”: not available in the web interface",

  /* coffre */
  "Coffre Moskito": "Moskito vault", "Entrez le mot de passe du coffre pour accéder à vos connexions et identifiants.": "Enter the vault password to reach your connections and credentials.",
  "Première utilisation : choisissez le mot de passe du coffre. Il protège vos connexions et identifiants.": "First use: choose the vault password. It protects your connections and credentials.",
  "Première utilisation : créez le mot de passe du coffre.": "First use: create the vault password.",
  "🔑 Empreinte / Windows Hello": "🔑 Fingerprint / Windows Hello", "Déverrouiller": "Unlock", "Créer le coffre": "Create the vault",
  "Se souvenir du mot de passe sur ce poste (30 jours, dans le trousseau du système)": "Remember the password on this computer (30 days, in the system keyring)",
  "Se souvenir avec l'empreinte / Windows Hello": "Remember with fingerprint / Windows Hello",
  "Le mot de passe est mémorisé sur ce poste —": "The password is remembered on this computer —", "l'oublier": "forget it",
  "Mot de passe requis": "Password required", "Coffre ouvert": "Vault open", "Coffre ouvert par empreinte": "Vault opened with fingerprint",
  "Coffre ouvert — empreinte / Hello activée": "Vault open — fingerprint / Hello enabled",
  "Coffre ouvert — empreinte non activée : {}": "Vault open — fingerprint not enabled: {}", "Empreinte : {}": "Fingerprint: {}", "annulée": "cancelled",
  "Coffre ouvert : {}": "Vault open: {}", "Coffre créé : {}": "Vault created: {}", "Coffre enregistré : {}": "Vault saved: {}",
  "Coffre ouvert et renforcé (nouveau chiffrement).": "Vault opened and strengthened (new encryption).",
  "Ancienne configuration importée dans le coffre.": "Old configuration imported into the vault.",
  "Coffre verrouillé.": "Vault locked.", "Le coffre est verrouillé": "The vault is locked", "le coffre est verrouillé": "the vault is locked",
  "Coffre rechargé depuis le disque.": "Vault reloaded from disk.", "Coffre illisible : {}": "Unreadable vault: {}",
  "Coffre ouvert. Mot de passe non mémorisé : le trousseau du système est indisponible.": "Vault open. Password not remembered: the system keyring is unavailable.",
  "Mot de passe du coffre changé. Il sera demandé à la prochaine ouverture.": "Vault password changed. It will be asked at the next opening.",
  "Mot de passe du coffre changé. Il sera demandé à la prochaine ouverture. Les autres postes synchronisés devront saisir le nouveau.": "Vault password changed. It will be asked at the next opening. Other synchronised computers will need the new one.",
  "Mot de passe du coffre changé.": "Vault password changed.", "Coffre renforcé. Une copie de l'ancien est gardée à côté.": "Vault strengthened. A copy of the old one is kept next to it.",
  "Mémorisation effacée sur ce poste": "Remembered password removed from this computer",
  "Déverrouillage par empreinte activé": "Fingerprint unlock enabled",
  "Le mot de passe ne peut pas être vide": "The password cannot be empty", "Le mot de passe actuel est incorrect": "The current password is wrong",
  "Le nouveau mot de passe doit compter au moins 8 caractères": "The new password needs at least 8 characters",
  "Le nouveau mot de passe est identique à l'actuel": "The new password is the same as the current one",
  "Le coffre a changé sur le disque : rechargez-le d'abord": "The vault changed on disk: reload it first",
  "Copie de sécurité impossible : {}": "Cannot make a safety copy: {}", "Écriture impossible : {}": "Cannot write: {}",
  "Changer le mot de passe du coffre": "Change the vault password", "Mot de passe actuel": "Current password",
  "Nouveau mot de passe (8 caractères au moins)": "New password (at least 8 characters)", "Nouveau mot de passe, à nouveau": "New password, again",
  "Changer": "Change", "Les deux nouveaux mots de passe diffèrent": "The two new passwords differ", "Mot de passe changé": "Password changed",
  "La mémorisation et l'empreinte sont à réactiver à la prochaine ouverture.": "Turn password memory and fingerprint on again at the next opening.",
  "Mot de passe inchangé : {}": "Password unchanged: {}", "Renforcer le chiffrement du coffre": "Strengthen the vault encryption",
  "Les autres postes qui partagent ce coffre doivent d'abord passer en version 1.5.3 : les versions précédentes ne sauront plus l'ouvrir. Une copie de l'ancien coffre est gardée. Continuer ?": "Other computers sharing this vault must first move to version 1.5.3: earlier versions will no longer open it. A copy of the old vault is kept. Continue?",
  "Chiffrement renforcé": "Encryption strengthened", "Coffre inchangé : {}": "Vault unchanged: {}",

  /* fermeture */
  "Moskito est fermé": "Moskito is closed", "À bientôt — toutes vos données ont été enregistrées": "See you soon — all your data has been saved",
  "Relancer la démo": "Restart the demo", "Les modifications seront enregistrées. Quitter l'application ?": "Changes will be saved. Quit the application?",
  "Fermeture annulée : {}": "Exit cancelled: {}", "Non": "No", "Oui": "Yes", "OK": "OK",

  /* sessions et onglets */
  "Fermer la session": "Close the session", "La session est active. La fermer maintenant ?": "The session is active. Close it now?",
  "La session « {} » est active. La fermer maintenant ?": "Session “{}” is active. Close it now?",
  "La session « {} » est active. La fermer pour ouvrir « {} » ?": "Session “{}” is active. Close it to open “{}”?",
  "Remplacer la session": "Replace the session", "Session ouverte : {}": "Session opened: {}", "Session fermée": "Session closed",
  "Session terminée : {}": "Session ended: {}", "Session terminée — onglet fermé : {}": "Session ended — tab closed: {}",
  "Impossible d'ouvrir la session : {}": "Cannot open the session: {}", "Le protocole {} n'est plus pris en charge": "The {} protocol is no longer supported",
  "Le protocole {} n'est plus pris en charge (la connexion est conservée)": "The {} protocol is no longer supported (the connection is kept)",
  "Aucun hôte défini pour cette connexion": "No host set for this connection", "Aucun hôte indiqué": "No host given",
  "Session introuvable": "Session not found", "Session interrompue par une erreur interne": "Session stopped by an internal error",
  "Accès refusé": "Access denied", "Affichage des sessions": "Session layout", "Une seule session": "Single session",
  "Deux sessions côte à côte": "Two sessions side by side", "Deux sessions l'une au-dessus de l'autre": "Two sessions stacked",
  "Trois sessions côte à côte": "Three sessions side by side", "Quatre sessions en grille (2 × 2)": "Four sessions in a 2 × 2 grid",
  "Sessions ouvertes": "Open sessions", "Volet vide": "Empty pane", "Ouvrir une connexion…": "Open a connection…",
  "Copié : {}": "Copied: {}", "Copie impossible dans ce contexte": "Cannot copy here", "Aucune session pour coller": "No session to paste into",
  "Collage refusé par le navigateur — essayez Ctrl+Maj+V": "Paste refused by the browser — try Ctrl+Shift+V",
  "Collage : utilisez Ctrl+Maj+V ou le menu du navigateur": "To paste, use Ctrl+Shift+V or the browser menu",
  "Le collage est disponible dans les sessions terminal": "Pasting works in terminal sessions", "Rien à copier": "Nothing to copy",
  "Erreur du terminal": "Terminal error",
  "Le certificat du serveur a changé": "The server certificate has changed", "Certificat inconnu": "Unknown certificate",
  "Attention : « {} » ne présente plus le certificat enregistré. Le serveur a pu le renouveler, ou quelqu'un s'interpose sur le réseau. Nouvelle empreinte SHA-256 : {}. N'acceptez que si ce changement est attendu.": "Warning: “{}” no longer shows the saved certificate. The server may have renewed it, or someone is intercepting the network. New SHA-256 fingerprint: {}. Accept only if you expect this change.",
  "L'identité du serveur « {} » ne peut pas être vérifiée. Empreinte SHA-256 : {}. Faire confiance à ce certificat et se connecter ?": "The identity of server “{}” cannot be verified. SHA-256 fingerprint: {}. Trust this certificate and connect?",
  "La clé du serveur a changé": "The server key has changed",
  "Attention : {} ne présente plus la clé enregistrée. Le serveur a pu être réinstallé, ou quelqu'un s'interpose sur le réseau. Nouvelle clé : {}. N'acceptez que si ce changement est attendu.": "Warning: {} no longer shows the saved key. The server may have been reinstalled, or someone is intercepting the network. New key: {}. Accept only if you expect this change.",
  "Première connexion à {} depuis cette connexion. Empreinte de sa clé : {}. Faire confiance à ce serveur et continuer ?": "First connection to {} from this entry. Key fingerprint: {}. Trust this server and continue?",

  /* arbre et menus contextuels */
  "Racine": "Root", "Dossier": "Folder", "DOSSIER": "FOLDER", "Créer": "Create", "Se connecter": "Connect",
  "🗔 Ouvrir dans un nouvel onglet": "🗔 Open in a new tab", "Ouvrir dans un nouvel onglet": "Open in a new tab",
  "⚙ Propriétés avancées": "⚙ Advanced properties", "Nouvelle connexion": "New connection", "Nouveau dossier": "New folder",
  "▾ Tout déplier": "▾ Expand all", "▸ Tout replier": "▸ Collapse all", "Supprimer": "Delete", "Suppr": "Del", "Dupliquer": "Duplicate",
  "↑ Déplacer vers le haut": "↑ Move up", "↓ Déplacer vers le bas": "↓ Move down", "📄 Importer des connexions…": "📄 Import connections…",
  "📁 Nouveau dossier à la racine": "📁 New folder at the root", "＋ Nouvelle connexion à la racine": "＋ New connection at the root",
  "Nouvelle connexion à la racine": "New connection at the root", "Nouveau dossier à la racine": "New folder at the root",
  "Déplacement impossible : {}": "Cannot move: {}", "Déplacement impossible": "Cannot move",
  "« {} » déplacé à la racine": "“{}” moved to the root", "« {} » déplacé dans « {} »": "“{}” moved into “{}”",
  "Identifiant partagé avec {}": "Credential shared with {}", "Appliquer ce changement à": "Apply this change to",
  "Toutes les connexions qui l'utilisent": "Every connection that uses it", "Cette connexion seulement": "This connection only",
  "Échec de l'enregistrement : {}": "Save failed: {}", "Modifications enregistrées": "Changes saved", "Valeurs du modèle restaurées": "Values restored",
  "Déconnecter": "Disconnect", "Se déconnecter": "Disconnect", "Configuration enregistrée": "Configuration saved",
  "Ajouter dans « {} »": "Add to “{}”", "Hôte ou adresse IP": "Host or IP address", "Type": "Type", "Identifiant du coffre": "Vault credential",
  "{} créé dans {}": "{} created in {}", "Création impossible : {}": "Cannot create: {}", "Nouveau nom pour « {} »": "New name for “{}”",
  "Renommé en {}": "Renamed to {}", "Supprimer définitivement « {} » ?": "Delete “{}” for good?", "« {} » supprimé": "“{}” deleted",
  "Connexion dupliquée": "Connection duplicated", "Rien à couper": "Nothing to cut",
  "« {} » coupé — collez-le dans un dossier": "“{}” cut — paste it into a folder", "« {} » copié — collez dans un dossier": "“{}” copied — paste into a folder",
  "L'élément n'existe plus": "The item no longer exists", "Un dossier ne peut pas être déplacé dans lui-même": "A folder cannot be moved into itself",
  "Collé dans {}": "Pasted into {}", "La racine ne peut pas être déplacée": "The root cannot be moved", "Élément introuvable": "Item not found",
  "Dossier cible introuvable": "Target folder not found", "La cible n'est pas un dossier": "The target is not a folder",
  "Dossier parent introuvable": "Parent folder not found", "Identifiant ou nom manquant": "Missing identifier or name",
  "Type de connexion inconnu : {}": "Unknown connection type: {}", "Type de connexion plus pris en charge : {}": "Connection type no longer supported: {}",
  "Restaurer les valeurs d'usine ? Les connexions du coffre sont conservées.": "Restore factory values? The vault's connections are kept.",
  "Réglages réinitialisés": "Settings reset", "Réglages réinitialisés (emplacement du coffre conservé).": "Settings reset (vault location kept).",
  "Réinitialisation impossible : {}": "Cannot reset: {}", "Déplacé vers le haut": "Moved up", "Déplacé vers le bas": "Moved down",
  "À propos": "About", "À propos de Moskito": "About Moskito", "Colonne de gauche": "Left column", "Panneau Propriétés": "Properties panel",
  "Panneau Connexions": "Connections panel", "Barre de métriques": "Metrics bar", "{} : affichage modifié": "{}: display changed",

  /* ouvrir, exporter, importer */
  "Modifications non enregistrées": "Unsaved changes",
  "La configuration actuelle comporte des modifications non enregistrées. Les remplacer en ouvrant un autre coffre ?": "The current configuration has unsaved changes. Replace them by opening another vault?",
  "Ouvrir un coffre": "Open a vault", "Mot de passe du coffre sélectionné :": "Password of the selected vault:", "Coffre chargé": "Vault loaded",
  "Coffre chargé — il remplace la configuration courante.": "Vault loaded — it replaces the current configuration.",
  "Chemin de la copie chiffrée (le « ~ » est accepté) :": "Path of the encrypted copy (“~” is accepted):",
  "Copie chiffrée écrite : {}": "Encrypted copy written: {}", "Copie chiffrée écrite": "Encrypted copy written",
  "Avec les mots de passe (fichier chiffré)": "With passwords (encrypted file)", "Sans mots de passe (fichier lisible)": "Without passwords (readable file)",
  "Contenu": "Content", "Fichier (« ~ » accepté)": "File (“~” accepted)", "Mot de passe du fichier (si chiffré)": "File password (if encrypted)",
  "Confirmer le mot de passe": "Confirm the password", "Exporter": "Export", "Indiquez un fichier": "Give a file",
  "Un mot de passe est nécessaire pour exporter les mots de passe": "A password is needed to export passwords",
  "Les deux mots de passe diffèrent": "The two passwords differ", "Export écrit": "Export written", "Export chiffré écrit": "Encrypted export written",
  "Export sans mot de passe écrit": "Export without passwords written",
  "Ce chemin est celui du coffre : choisissez un autre fichier": "This path is the vault itself: choose another file",
  "Fichier protégé": "Protected file", "Mot de passe incorrect. Réessayez :": "Wrong password. Try again:", "Mot de passe du fichier :": "File password:",
  "Import terminé": "Import done", "Import terminé : {} connexion(s) ajoutée(s)": "Import done: {} connection(s) added",
  "Fichier illisible ou mot de passe incorrect": "Unreadable file or wrong password",

  /* guide et à propos */
  "1. « ＋ » dans Connexions crée votre première connexion.\n2. Double-cliquez dessus (ou Entrée) pour démarrer la session.\n3. Saisissez les identifiants une fois : ils sont gardés dans le coffre chiffré.\n4. Paramètres ▸ Apparence change le thème ; les panneaux sont redimensionnables.\n5. Paramètres ▸ Synchronisation partage la configuration entre vos machines.\n\nRaccourcis : Ctrl+N nouvelle connexion · Ctrl+O ouvrir un coffre ·\nCtrl+S enregistrer · F2 renommer · Suppr supprimer · F11 plein écran ·\nCtrl+Maj+L masquer la colonne de gauche.": "1. “＋” in Connections creates your first connection.\n2. Double-click it (or press Enter) to start the session.\n3. Type the credentials once: they are kept in the encrypted vault.\n4. Settings ▸ Appearance changes the theme; panels can be resized.\n5. Settings ▸ Synchronisation shares the configuration between your computers.\n\nShortcuts: Ctrl+N new connection · Ctrl+O open a vault ·\nCtrl+S save · F2 rename · Del delete · F11 full screen ·\nCtrl+Shift+L hide the left column.",

  /* palette et connexion rapide */
  "Protocole": "Protocol", "par défaut": "default", "Connexion rapide": "Quick connect", "Connecter": "Connect",
  "Connexion rapide…": "Quick connect…", "Rechercher…": "Search…", "Verrouiller le coffre": "Lock the vault",
  "Identifiants du coffre…": "Vault credentials…", "Ouvrir un fichier…": "Open a file…", "Deux côte à côte": "Two side by side",
  "Trois côte à côte": "Three side by side", 
  "Affichage : une seule session": "Display: single session", "Affichage : deux sessions côte à côte": "Display: two sessions side by side",
  "Affichage : trois sessions côte à côte": "Display: three sessions side by side", "Aucun résultat": "No result",
  "Connexion, commande, ou ssh user-demo@demo.example": "Connection, command, or ssh user-demo@demo.example",
  "onglet ouvert": "open tab", "commande": "command", "Rechercher": "Search",

  /* propriétés avancées */
  "Toujours": "Always", "Si nécessaire": "If needed", "Ne pas rediriger": "Do not redirect", "Rediriger sur le poste": "Play on this computer",
  "NLA — Authentification au niveau réseau": "NLA — Network Level Authentication", "SSL — Sécurité TLS": "SSL — TLS security",
  "Négociation automatique": "Automatic negotiation", "Accepter sans vérifier": "Accept without checking", "Accepter et avertir": "Accept and warn",
  "Demander": "Ask", "Refuser si non vérifiable": "Refuse if it cannot be verified", "Clé privée": "Private key",
  "Identifiants de connexion": "Connection credentials", "Adresse du serveur distant": "Address of the remote server",
  "Stocké dans le fichier chiffré": "Stored in the encrypted file", "Hérité du dossier parent si vide": "Inherited from the parent folder when empty",
  "Passer par la connexion": "Go through connection", "La session transite par ce serveur SSH": "The session goes through this SSH server",
  "Mode d'affichage": "Display mode", "Ajuster : suit la taille de l'onglet. Plein écran : fenêtre agrandie, colonne masquée": "Fit: follows the tab size. Full screen: maximised window, column hidden",
  "Ajuster": "Fit", "Fenêtre": "Window", "Plein écran": "Full screen", "Utilisée par le mode Fenêtre": "Used by Window mode",
  "Sous 32 bits, le canal graphique n'est pas utilisé": "Below 32 bits the graphics channel is not used",
  "Change la résolution quand la fenêtre change": "Changes the resolution when the window changes", "Utiliser une passerelle": "Use a gateway",
  "Si nécessaire : seulement quand le serveur ne répond pas en direct": "If needed: only when the server does not answer directly",
  "Serveur passerelle": "Gateway server", "Utiliser les identifiants de connexion": "Use the connection credentials",
  "Réutilise utilisateur / mot de passe": "Reuses user / password", "Utilisateur de la passerelle": "Gateway user", "Si différent": "If different",
  "Mot de passe de la passerelle": "Gateway password", "Domaine de la passerelle": "Gateway domain", "Redirections": "Redirections",
  "Partagé avec le poste distant": "Shared with the remote computer", "Texte seulement": "Text only", "Son": "Sound",
  "Jouer sur ce poste le son du poste distant": "Play the remote sound on this computer", "Imprimante": "Printer",
  "L'imprimante par défaut de ce poste": "This computer's default printer", "Lecteurs": "Drives",
  "Sous Windows : tous les disques. Sous Linux : votre dossier personnel": "On Windows: all drives. On Linux: your home folder",
  "Facultatif : ce dossier à la place": "Optional: this folder instead", "Ports série": "Serial ports",
  "Depuis un Moskito sous Windows seulement": "From Moskito on Windows only", "Expérience": "Experience",
  "Effets demandés au serveur": "Effects requested from the server", "Fond d'écran": "Wallpaper", "Thèmes visuels": "Visual themes",
  "Police d'écriture lissée": "Font smoothing", "Composition du bureau": "Desktop composition", "Animations des menus": "Menu animations",
  "Contenu des fenêtres pendant leur déplacement": "Window contents while dragging", "Ombre du curseur": "Cursor shadow",
  "Sécurité": "Security", "Authentification": "Authentication", "Niveau de sécurité": "Security level",
  "Authentification du serveur": "Server authentication", "Vérifier l'identité du serveur distant": "Check the identity of the remote server",
  "Méthode d'authentification": "Authentication method", "Méthode": "Method", "Fichier de clé privée": "Private key file",
  "Clé locale du poste": "Key on this computer", "Passphrase de la clé": "Key passphrase",
  "Utiliser l'agent du système (ssh-agent)": "Use the system agent (ssh-agent)", "Tenter le mot de passe en second": "Try the password second",
  "Repli si la clé est refusée": "Fallback when the key is refused", "Émulation": "Emulation", "Type de terminal": "Terminal type",
  "Encodage": "Encoding", "Police": "Font", "Couleurs": "Colours", "Lignes d'historique": "Scrollback lines", "Défilement conservé": "Lines kept",
  "Curseur clignotant": "Blinking cursor", "Sélection = copie, clic milieu = collage": "Selecting copies, middle click pastes",
  "Maintien de session": "Keep-alive", "Empêche la coupure par inactivité": "Prevents disconnection for inactivity", "Intervalle": "Interval",
  "Délai d'attente": "Timeout", "Abandon de la connexion": "Give up connecting", "Compression": "Compression",
  "Utile sur liaison lente": "Useful on a slow link", "Commande à l'ouverture": "Command on opening",
  "Exécutée après connexion (optionnel)": "Run after connecting (optional)", "Hôte relais (bastion)": "Jump host (bastion)",
  "Saut d'hôte": "Host jump", "Se connecter via un serveur intermédiaire": "Connect through an intermediate server", "Hôte relais": "Jump host",
  "Nom d’une connexion SSH ou [utilisateur@]hôte[:port] ; mêmes identifiants": "Name of an SSH connection or [user@]host[:port]; same credentials",
  "Tunnels": "Tunnels", "Redirections de ports": "Port forwarding", "Tunnels locaux": "Local tunnels",
  "port local:hôte:port — ex. 8080:127.0.0.1:80, séparés par des virgules": "local port:host:port — e.g. 8080:127.0.0.1:80, comma separated",
  "Tunnels distants": "Remote tunnels", "port sur le serveur:hôte:port — ex. 9090:127.0.0.1:9090": "port on the server:host:port — e.g. 9090:127.0.0.1:9090",
  "Transfert de fichiers": "File transfer", "Répertoire par défaut": "Default directory", "Chemin d'ouverture du navigateur": "Folder the browser opens",
  "Créer le dossier s'il n'existe pas": "Create the folder if missing", "Description": "Description", "Protocole par défaut": "Default protocol",
  "Appliqué aux nouvelles connexions": "Applied to new connections", "Identifiants du dossier": "Folder credentials",
  "Transmis aux connexions filles": "Passed to child connections", "Transmission": "Passing on",
  "Hériter du dossier parent": "Inherit from the parent folder", "Récupère les identifiants des dossiers parents": "Takes the parent folders' credentials",
  "Héritage multi-niveaux": "Multi-level inheritance", "Transmettre aux connexions": "Pass to connections",
  "Sauf valeur définie sur la connexion": "Unless the connection sets its own value", "Propriétés avancées — {}": "Advanced properties — {}",
  "{} · paramètres de la connexion": "{} · connection settings", "Propriétés avancées appliquées": "Advanced properties applied", "Échec : {}": "Failed: {}",

  /* fichiers (SFTP) */
  "Fichiers": "Files", "Ce poste": "This computer", "Chemin, ce poste": "Path, this computer", "↑ Parent": "↑ Up", "⟳ Actualiser": "⟳ Refresh",
  "+ Dossier": "+ Folder", "+ Fichier": "+ File", "Ouvrir": "Open", "Taille": "Size", "Modifié": "Modified", "Droits": "Permissions",
  "Copier la sélection vers le serveur": "Copy the selection to the server", "Envoyer →": "Send →",
  "Copier la sélection vers ce poste": "Copy the selection to this computer", "← Récupérer": "← Fetch", "Serveur": "Server",
  "Chemin, serveur": "Path, server", "Arrêter": "Stop", "Encodage du fichier": "File encoding", "Contenu du fichier": "File content",
  "Indisponible en démonstration": "Not available in the demo",
  "Connexion au serveur…": "Connecting to the server…", "Transfert en cours": "Transfer in progress",
  "Fermer la fenêtre arrête le transfert. Continuer ?": "Closing the window stops the transfer. Continue?", "Nouveau fichier": "New file",
  "Nom du dossier à créer :": "Name of the folder to create:", "Nom du fichier à créer :": "Name of the file to create:",
  "Un nom ne contient pas de barre oblique": "A name cannot contain a slash", "Choisissez un élément à renommer": "Choose an item to rename",
  "Nouveau nom (ou chemin complet pour déplacer) :": "New name (or full path to move):", "Choisissez les éléments à supprimer": "Choose the items to delete",
  "Mettre {} à la corbeille de ce poste ?": "Move {} to this computer's bin?",
  "Supprimer définitivement {} du serveur, contenu des dossiers compris ?": "Delete {} from the server for good, folder contents included?",
  "Suppression de {}": "Deleting {}", "Choisissez des éléments du serveur": "Choose items on the server", "Dossiers": "Folders",
  "Le dossier seul": "The folder only", "Avec tout son contenu": "With all its contents",
  "Droits invalides : trois ou quatre chiffres de 0 à 7": "Invalid permissions: three or four digits from 0 to 7",
  "Droits non appliqués : {}": "Permissions not applied: {}", "Un transfert est déjà en cours": "A transfer is already running",
  "Choisissez ce qu'il faut copier": "Choose what to copy", "Déjà présent à l'arrivée": "Already there", "« {} » existe déjà": "“{}” already exists",
  "{} éléments existent déjà": "{} items already exist", "Garder les fichiers présents": "Keep existing files",
  "Remplacer les fichiers présents": "Replace existing files", "Certains éléments n'ont pas été copiés": "Some items were not copied",
  "Déjà présent sur le serveur": "Already on the server",
  "Des éléments du même nom existent déjà. Remplacer les fichiers présents ? (Non : ils sont gardés.)": "Items with the same name already exist. Replace the files? (No: they are kept.)",
  "Envoi de {}": "Sending {}", "Ouverture de {}": "Opening {}", "{} (ce poste)": "{} (this computer)", "Fins de ligne Windows": "Windows line endings",
  "Fins de ligne Unix": "Unix line endings", "Aperçu": "Preview", "Fermer sans enregistrer « {} » ?": "Close “{}” without saving?",
  "Fichier modifié entre-temps": "File changed in the meantime",
  "« {} » a changé depuis son ouverture. L'écraser avec votre version ?": "“{}” has changed since you opened it. Overwrite it with your version?",
  "Enregistré : {}": "Saved: {}", "Choisissez un fichier": "Choose a file", "Relire le fichier": "Read the file again", "Relire en {}": "Read again as {}",
  "La fenêtre de fichiers a été fermée": "The file window was closed",   "Le SFTP est désactivé pour cette connexion": "SFTP is disabled for this connection", "Un élément porte déjà ce nom": "An item already has this name",
  "Nom de fichier refusé": "File name refused", "Ce n'est pas un fichier": "Not a file", "Fichier de plus de 5 Mo : téléchargez-le": "File over 5 MB: download it",
  "Fichier binaire : pas d'aperçu": "Binary file: no preview", "Dossier illisible : {}": "Unreadable folder: {}",

  /* à propos, verrou et connexions */
  "Version {} — format confCons {}\nConfiguration : {}\nLogiciel libre sous licence GPL v2 ou ultérieure ; les paquets publiés suivent la GPL v3.": "Version {} — confCons format {}\nConfiguration: {}\nFree software under GPL v2 or later; published packages follow GPL v3.",
  "Fichier : {} · Stockage : {}": "File: {} · Storage: {}",
  "connexion SSH vers {} impossible : {}": "cannot connect over SSH to {}: {}",
  "connexion à {} impossible : {}": "cannot connect to {}: {}",
  "délai de connexion dépassé ({} s) — serveur {} injoignable": "connection timed out ({} s) — server {} unreachable",
  "délai de connexion dépassé ({} s)": "connection timed out ({} s)", "délai de connexion dépassé": "connection timed out",
  "authentification refusée par le serveur — vérifiez l'hôte, le port et les identifiants": "authentication refused by the server — check the host, port and credentials",
  "authentification SSH impossible : {}": "SSH authentication failed: {}", "clé SSH refusée": "SSH key refused",
  "clé illisible : {} (fichier absent, format ou passphrase)": "unreadable key: {} (missing file, format or passphrase)",
  "Connexion refusée par {} — aucun serveur RDP n'écoute sur ce port.": "Connection refused by {} — no RDP server is listening on this port.",
  "Serveur {} injoignable — vérifiez l'adresse et le réseau ({}).": "Server {} unreachable — check the address and the network ({}).",
  "Authentification refusée par le serveur — vérifiez le nom d'utilisateur, le mot de passe et le domaine.": "Authentication refused by the server — check the user name, password and domain.",
  "Session RDP interrompue — {}": "RDP session interrupted — {}", "Échange TLS impossible avec le serveur ({}).": "TLS exchange with the server failed ({}).",
  "Négociation RDP refusée par le serveur — {}": "RDP negotiation refused by the server — {}",
  "certificat du serveur non accepté": "server certificate not accepted",
  "Session terminée.": "Session ended.", "session terminée": "session ended", "Session terminée par le serveur.": "Session ended by the server.",
  "Connexion interrompue.": "Connection lost.", "déconnexion demandée par le serveur": "disconnected by the server",
  "déconnexion demandée par l'utilisateur": "disconnected by the user",

  /* progression des transferts */
  "Envoi de {} — {} % · {} sur {} · {}": "Sending {} — {} % · {} of {} · {}", "Envoi de {} — {} % · {} sur {}": "Sending {} — {} % · {} of {}",
  "Réception de {} — {} % · {} sur {} · {}": "Receiving {} — {} % · {} of {} · {}", "Réception de {} — {} % · {} sur {}": "Receiving {} — {} % · {} of {}",
  "Envoi de {} — finalisation…": "Sending {} — finishing…", "Réception de {} — finalisation…": "Receiving {} — finishing…",
  "Réception de {} — {}": "Receiving {} — {}", "Préparation…": "Preparing…",
  "✓ Envoi : terminé — {}": "✓ Upload done — {}", "✓ Réception : terminé — {}": "✓ Download done — {}",
  "✗ Envoi : échec — {}": "✗ Upload failed — {}", "✗ Réception : échec — {}": "✗ Download failed — {}",
  "■ Envoi arrêté — {}": "■ Upload stopped — {}", "■ Réception arrêté — {}": "■ Download stopped — {}",
  "Envoi : terminé": "Upload done", "Réception : terminé": "Download done", "Envoi : échec": "Upload failed", "Réception : échec": "Download failed",
  "Envoi arrêté": "Upload stopped", "Réception arrêté": "Download stopped", "✗ Échec : {}": "✗ Failed: {}",
  "{} fichier(s) copié(s)": "{} file(s) copied", "envoi interrompu": "upload interrupted", "arrêté": "stopped",

  /* identifiants du coffre */
  "Rechercher un identifiant": "Search credentials", "＋ Nouvel identifiant": "＋ New credential", "Nouvel identifiant": "New credential",
  "Aucun identifiant pour l'instant": "No credential yet", "Connexions et dossiers qui l'utilisent": "Connections and folders using it",
  "{} · chiffrés dans le coffre": "{} · encrypted in the vault", "chiffrés dans le coffre": "encrypted in the vault", "{} enregistré": "{} saved",
  "Afficher": "Show", "Masquer": "Hide", "Voir dans l'arbre": "Show in the tree", "· par son dossier": "· through its folder",
  "Enregistré · laisser vide pour le garder": "Saved · leave empty to keep it", "Aucun mot de passe à copier": "No password to copy",
  "Identifiant enregistré": "Credential saved", "Supprimer l'identifiant": "Delete the credential", "Identifiant supprimé": "Credential deleted",
  "Supprimer « {} » ? Aucune connexion ne l'utilise.": "Delete “{}”? No connection uses it.",
  "Donnez un nom à l'identifiant": "Give the credential a name", "Un identifiant « {} » existe déjà": "A credential “{}” already exists",
};

/** Clés à trous, les plus précises d'abord. */
const MOTIFS = Object.keys(ANGLAIS)
  .filter((cle) => cle.includes("{}"))
  .sort((a, b) => b.length - a.length)
  .map((cle) => ({
    re: new RegExp("^" + cle.split("{}").map((m) => m.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("([\\s\\S]*?)") + "$"),
    en: ANGLAIS[cle],
  }));

/** Traduction d'un texte, espaces de bord conservés ; inchangé s'il est inconnu. */
function traduire(texte) {
  const net = texte.trim();
  if (!net) return texte;
  const en = chercher(net.replace(/ {2,}/g, " "));
  return en === null ? texte : texte.replace(net, () => en);
}

/** Anglais d'un texte sans espaces de bord, ou null. */
function chercher(net) {
  let en = Object.prototype.hasOwnProperty.call(ANGLAIS, net) ? ANGLAIS[net] : null;
  if (en === null) {
    for (const motif of MOTIFS) {
      const trouve = motif.re.exec(net);
      if (!trouve) continue;
      let rang = 0;
      en = motif.en.replace(/\{\}/g, () => {
        const morceau = trouve[++rang];
        // Une raison en toutes lettres se traduit aussi ; un nom seul reste.
        return morceau.includes(" ") && Object.prototype.hasOwnProperty.call(ANGLAIS, morceau) ? ANGLAIS[morceau] : morceau;
      });
      break;
    }
  }
  if (en === null) {
    // Un pictogramme devant un texte connu : on traduit la suite.
    const picto = /^([^\p{L}\p{N}«“"'( ]+ )([\s\S]+)$/u.exec(net);
    const suite = picto ? chercher(picto[2]) : null;
    if (suite !== null) en = picto[1] + suite;
  }
  return en;
}

/* ------------------------------ sur la page ------------------------------ */
let LANGUE = "fr";
let SUIVI = null;
const ATTRIBUTS = ["title", "placeholder", "aria-label"];

function exclu(noeud) {
  const el = noeud.nodeType === 1 ? noeud : noeud.parentElement;
  return !el || !!el.closest('[translate="no"], script, style, textarea, canvas, .term');
}

function traduireTexte(n) {
  if (n.anglais === n.nodeValue) return;       // déjà fait
  n.francais = n.nodeValue;
  const en = traduire(n.nodeValue);
  n.anglais = en;
  if (en !== n.nodeValue) n.nodeValue = en;
}

function traduireAttributs(el) {
  for (const a of ATTRIBUTS) {
    const v = el.getAttribute(a);
    if (v === null || (el.anglaisDe && el.anglaisDe[a] === v)) continue;
    (el.francaisDe ||= {})[a] = v;
    (el.anglaisDe ||= {})[a] = traduire(v);
    if (el.anglaisDe[a] !== v) el.setAttribute(a, el.anglaisDe[a]);
  }
}

function parcourir(racine) {
  if (racine.nodeType === 3) { if (!exclu(racine)) traduireTexte(racine); return; }
  if (racine.nodeType !== 1 || exclu(racine)) return;
  traduireAttributs(racine);
  for (const enfant of racine.childNodes) parcourir(enfant);
}

/** Texte français d'un élément, quelle que soit la langue affichée. */
function texteFr(el) {
  if (el.nodeType === 3) return el.anglais === el.nodeValue ? el.francais : el.nodeValue;
  return Array.from(el.childNodes).map(texteFr).join("");
}

function restaurerFrancais(racine) {
  if (racine.nodeType === 3) { racine.nodeValue = texteFr(racine); racine.anglais = undefined; return; }
  if (racine.nodeType !== 1) return;
  for (const [a, v] of Object.entries(racine.francaisDe || {})) {
    if (racine.getAttribute(a) === racine.anglaisDe[a]) racine.setAttribute(a, v);
  }
  racine.francaisDe = racine.anglaisDe = undefined;
  for (const enfant of racine.childNodes) restaurerFrancais(enfant);
}

/** Affiche l'interface dans la langue voulue (« fr » ou « en »). */
function appliquerLangue(code) {
  const langue = code === "en" ? "en" : "fr";
  if (langue === LANGUE) return;
  LANGUE = langue;
  document.documentElement.lang = langue;
  if (SUIVI) SUIVI.disconnect();
  if (langue === "fr") { restaurerFrancais(document.body); return; }
  parcourir(document.body);
  SUIVI = new MutationObserver((changements) => {
    for (const c of changements) {
      if (c.type === "childList") c.addedNodes.forEach(parcourir);
      else if (c.type === "characterData") { if (!exclu(c.target)) traduireTexte(c.target); }
      else if (!exclu(c.target)) traduireAttributs(c.target);
    }
  });
  SUIVI.observe(document.body, {
    subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRIBUTS,
  });
}
