# AGENTS.md — src/Moskito (UI Avalonia 12)

MVVM CommunityToolkit, palette VS2015 (accent `#007ACC`), typo Inter 13 px.
Règle transversale : **tout ce qui s'affiche passe par les helpers d'affichage**
(`PathDisplay`, `Icons`) — jamais de chemin brut ni d'icône codée en dur.

## Organisation

- `ViewModels/` — `MainViewModel` (arbre, onglets, import), `ConnectionFormViewModel`
  (éditeur), `PropertyItemViewModel` (grille de propriétés + héritage), `TabViewModel`,
  `SessionInfoViewModel` (panneau « Session » : chips live + badges paramètres actifs).
- `Sessions/` — backends par protocole : `SshSessionViewModel` / `TelnetSessionViewModel`
  (**terminal interactif VT100** : `Sessions/Terminal/` émulateur + `TerminalView`,
  PTY `xterm-256color`, comptage exact des octets), `RdpSessionViewModel` (FreeRDP
  `/parent-window` dans une fenêtre X11 enfant, repli fenêtre externe hors X11,
  **onglet fermé automatiquement à la déconnexion** via `AutoCloseOnSessionEnd`),
  `WebSessionViewModel` (ShellExecute sous Windows, `xdg-open` ailleurs),
  `UnsupportedSessionViewModel`. Les backends exposent `ISessionMetrics`
  (résolution, débit) pour le panneau « Session ».
- `Sync/` — synchro multi-machines **offline-first** (fichiers locaux faisant foi,
  file d'attente hors ligne, merge LWW sans perte, blobs chiffrés AES-GCM dérivés du
  mot de passe maître). Serveur associé : `src/Moskito.SyncServer/`.
- `Services/Bitwarden/` — coffre externe Bitwarden/Vaultwarden via CLI `bw`
  (déverrouillage, recherche, résolution `bw:<ref>` ; jeton en mémoire seulement).
- `Security/` — coffre `vault.enc` (AES-GCM + PBKDF2) ; les mots de passe ne
  transitent jamais par `connections.xml` (attribut `MoskitoCredential`).
- `Views/` — fenêtres (`TourWindow` = guide de premier démarrage) ; `Assets/` —
  icônes générées (`tools/make-assets.py`).

## Règles d'interface

- Onglets 30 px (max 260 px), panneau Config 350 px (9 propriétés essentielles dont
  **Domaine** après Mot de passe), colonne de libellés 132 px (libellés FR longs),
  barres 26–28 px, splitters 3 px.
- Libellés des propriétés : ressources du noyau en français (culture forcée dans
  `Program.Main` — ne pas retirer). Les valeurs `mRemote`/`mRemoteNG` du champ Icône
  s'affichent comme « automatique » (jamais de nom mRemote dans l'UI).
- Chemins affichés : **toujours** `PathDisplay.Shorten` (« ~ ») — anti-fuite du nom
  d'utilisateur dans l'UI et les captures d'écran.
- Cases à cocher : thème Fluent peint la ligne avec `CheckBoxBackgroundChecked` →
  les brushes restent Transparent, le bullet accent porte la couleur.

## Pièges Avalonia

- `PasswordBox` non résolu en XAML → `TextBox PasswordChar="•"`.
- Bindings compilés : un chemin `Type` non résoluble plante au démarrage →
  `x:CompileBindings="False"` sur TreeView/TabControl.
- `DockPanel` sans `Spacing` ; `IsVisible` ne réserve pas de place.
- Redimensionnement RDP : c'est le `ConfigureNotify` de la fenêtre enfant qui
  déclenche le dynamic display update — `ScheduleViewportRefits` ne pas supprimer.