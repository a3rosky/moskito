# AGENTS.md — Moskito

Gestionnaire de connexions distantes **multiplateforme (Linux, Windows)** : portage
du noyau de mRemoteNG (GPL v2 ou ultérieure), réécrit en **Rust** avec une interface web embarquée.
Le code .NET d'origine (.NET 10 + Avalonia 12) reste dans le dépôt comme référence de
compatibilité. Interface et échanges en **français**. Dépôt public : la propreté et
l'anonymisation comptent autant que le code.

## Structure

| Chemin | Rôle |
|---|---|
| `CHANGELOG.md` / `ROADMAP.md` / `SECURITY.md` / `ATTRIBUTION.md` | Vie du projet : versions, feuille de route, signalements, crédits — **à maintenir à jour** |
| `docs/architecture.md` | Vue technique (noyau, UI, sessions, coffre, synchro) — point d'entrée pour contribuer |
| `docs/ETAT_IMPLEMENTATION.md` | État de la prise de main à distance (retirée, prévue en 1.6.0) — **à maintenir à jour** |
| `crates/moskito-app/` | Binaire `Moskito` : lance le serveur local et la fenêtre native (ou le navigateur) |
| `crates/moskito-webui/` | **Interface livrée** : serveur local, API et `web/` (HTML, CSS, JavaScript sans dépendance) |
| `crates/moskito-core/` | Modèle, héritage, confCons, coffre, import CSV |
| `crates/moskito-terminal/`, `moskito-net/`, `moskito-rdp/` | Émulateur VT100 ; SSH et Telnet ; client RDP embarqué (IronRDP) |
| `crates/moskito-sync/`, `moskito-tools/` | Synchro ; coffre Bitwarden et lanceurs d'outils |
| `src/mRemoteNG.Core/` | Noyau portable .NET (référence) — voir son `AGENTS.md` |
| `src/Moskito/` | UI .NET d'origine (référence, tests conservés verts) — voir son `AGENTS.md` |
| `src/Moskito.SyncServer/` | Serveur de synchro (Minimal API, blobs versionnés, jeton Bearer) |
| `tests/mRemoteNG.Core.Tests/` | Suite xunit du noyau .NET, fixtures **fictives uniquement** |
| `packaging/` | `rust/` (paquets de l'application livrée), `windows/` (Inno Setup) ; `deb/`, `rpm/`, `flatpak/` empaquettent encore la version .NET |
| `packaging/dist/` (non versionné) | `a-tester/` (dernier paquet), `publiees/<version>/`, `archives/<version>/` — ranger au fur et à mesure |
| `tools/make-assets.py` | Régénère logo transparent + icônes depuis `moskito-logo.png` |
| `docs/` | Documentation et captures — **données de démonstration uniquement** |
| `upstream/` | Clone amont (non versionné) |

## Commandes

```sh
# Application livrée (Rust)
~/.cargo/bin/cargo build --release -p moskito-app                  # binaire target/release/Moskito
~/.cargo/bin/cargo test --workspace
~/.cargo/bin/cargo clippy --workspace --all-targets -- -D warnings # 0 avertissement
./packaging/rust/build-linux.sh                                    # .deb + .tar.gz (+ .rpm si rpmbuild ou nfpm)
./packaging/rust/build-windows.ps1                                 # zip win-x64

# Référence .NET
~/.dotnet/dotnet build src/Moskito/Moskito.csproj                  # 0 erreur / 0 avertissement
~/.dotnet/dotnet test tests/mRemoteNG.Core.Tests/mRemoteNG.Core.Tests.csproj
```

Compilation Linux avec fenêtre native : `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`,
`libdbus-1-dev`. Détails des paquets : `docs/rust-packaging.md`.

## Règles

1. **Ne jamais lancer l'application en local** (ni `dotnet run`, ni binaire, ni paquet
   installé) : les fenêtres apparaissent sur l'écran de l'utilisateur. Builds/tests
   seuls en local ; toute QA graphique sur le poste de test distant (voir le skill
   `qa-distante`, accès dans le fichier local `PROMPT_SESSION.md` — jamais commité).
2. **Anonymisation systématique** (skill `anonymisation`) : aucune donnée réelle dans
   le dépôt — code, fixtures, captures, messages de commit, description du dépôt,
   notes de release. **Signaler** toute capture ou tout extrait fourni qui en contient.
   **Y compris tout ce qui touche à OpenCode** : `AGENTS.md`,
   `.opencode/` (commandes, skills), `opencode.jsonc`, prompts et notes de session —
   ces fichiers d'instructions regorgent d'exemples où un identifiant se glisse
   facilement (machines, comptes, chemins, jetons). Démo = `Exemples`, `user-demo`,
   `demo.example`, `127.0.0.1`.
3. **Ne rien casser** : format `confCons.xml` v2.5–v2.9 (clair/chiffré), coffre
   chiffré `moskito.dat` (AES-GCM + PBKDF2) et reprise des anciens `connections.xml`
   + `vault.enc`, héritage dossier→connexion, usage hors ligne, protocoles
   (SSH/Telnet intégrés, RDP embarqué ; les autres protocoles sont conservés dans le fichier), toute la suite de
   tests, les paquets. Le noyau upstream ne se modifie qu'en dernier recours, avec
   un diff minimal justifié.
4. Libellés d'interface en français partout (côté .NET, ressources du noyau déjà câblées) ;
   champs jamais tronqués ; chemins affichés via `PathDisplay` (« ~ »).
5. Commits : **seulement sur demande**, avec `git -c user.name=Moskito -c user.email=moskito@localhost commit`,
   **un commit par jalon**, message en français et anonymisé (les sujets deviennent
   les titres des runs CI). CI verte avant push : le push lance build + tests Linux **et** Windows.
6. Icônes et logo : régénérés par `python3 tools/make-assets.py`, jamais édités à la main.
7. Après modification UI : reconstruire le `.deb` (`packaging/rust/build-linux.sh`),
   régénérer `docs/*.png` (sur démo).
8. Toute correction arrive avec un test qui échouait avant elle. Avant de conclure :
   clippy sans avertissement et suite de tests verte.
9. Tenir à jour `CHANGELOG.md`, `ROADMAP.md` et `docs/ETAT_IMPLEMENTATION.md`.

## Pièges connus — ne pas retomber

- **Ressources localisées** : les satellites `Language.<culture>.resx` gardent le
  nommage PAR DÉFAUT du SDK. Un `LogicalName` avec `%(Culture)` est évalué avant
  l'assignation MSBuild → nom de ressource faux → repli silencieux sur l'anglais.
- **Avalonia 12** : pas de `StatusBar` natif ; `DockPanel` sans `Spacing` ;
  `PasswordBox` non résolu en XAML (utiliser `TextBox PasswordChar`) ; bindings
  compilés : les chemins `Type` non résolus plantent l'app → `x:CompileBindings="False"`.
- `IsVisible` n'occupe pas de place (mutuellement exclusif TextBox/ComboBox OK).
- Thème Fluent : `CheckBoxBackgroundChecked` peint **toute la ligne** du CheckBox —
  laisser Transparent, le bullet utilise `CheckBoxCheckBackgroundFillChecked`.
- `pkill -f <motif>` peut tuer sa propre commande ssh (le motif est dans sa ligne de
  commande) → `pkill -x <nom-de-processus>`.
- Le `/tmp` du poste de test est purgé régulièrement : recréer les scripts d'aide QA.
- `web/app.css` : ne jamais passer un `sed` avec `\b` dessus — `.box` y était devenu
  `.\boxed`, règle ignorée en silence, et toutes les modales avaient perdu leur cadre.
- `Emulator::view_line` numérote depuis le début de l'historique, pas de l'écran.
- Boucles `tokio::select!` : ne jamais y lire avec `read_exact` (octets perdus à
  l'annulation) — passer par `transport::LecteurChiffre`.
- La culture UI est forcée en français dans `Program.Main` (ne pas retirer).