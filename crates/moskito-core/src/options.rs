//! Options de l'application et disposition mémorisée — équivalent de
//! `AppOptions.cs` (fichier `~/.config/Moskito/options.json`).
//!
//! Les noms de champs JSON reprennent **exactement** ceux du .NET (PascalCase,
//! énumérations en toutes lettres) : un `options.json` est lisible dans les
//! deux sens. La disposition (largeurs de panneaux, panneaux visibles, barre de
//! connexion rapide, état déplié de l'arbre) est mémorisée à la fermeture.

use serde::{Deserialize, Serialize};

/// Mode de synchronisation (« Off » / « Server » / « Folder »).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum SyncModeOption {
    /// Synchronisation désactivée.
    #[default]
    Off,
    /// Serveur Moskito (auto-hébergé).
    Server,
    /// Dossier partagé (Drive, Nextcloud, Syncthing…).
    Folder,
}

/// Onglet mémorisé à la fermeture (restauration au démarrage) : identifiant
/// de la connexion d'origine + type d'onglet.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct OpenTabEntry {
    /// Identifiant de la connexion dans l'arbre (champ `Id` de confCons).
    pub source_id: String,
    /// Type d'onglet (« Terminal », « Externe », « Web »).
    pub kind: String,
}

/// Largeur par défaut du panneau de l'arbre (px) : la moitié de l'ancienne
/// largeur (700 px, imposée par la barre d'outils qui ne se repliait pas).
pub const LARGEUR_PANNEAU_DEFAUT: f32 = 350.0;

/// Largeur minimale du panneau de l'arbre (px) : en dessous, l'arbre n'est plus lisible.
pub const LARGEUR_PANNEAU_MIN: f32 = 160.0;

/// Options de l'application (`~/.config/Moskito/options.json`).
///
/// `serde(default)` : un `options.json` partiel (écrit par une version
/// antérieure) garde les valeurs par défaut pour les champs absents. Les
/// champs ajoutés par Moskito Rust (`ReopenTabs`, `OpenTabs`) sont ignorés par
/// le .NET (System.Text.Json saute les propriétés inconnues) : la compatibilité
/// du fichier est conservée dans les deux sens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AppOptions {
    // ----- Apparence -----
    /// « Système », « Clair » ou « Sombre ».
    pub theme: String,
    /// Langue de l'interface : « fr » (défaut) ou « en ».
    pub language: String,

    // ----- Général -----
    /// Confirmation avant suppression d'un nœud.
    pub confirm_delete: bool,
    /// Enregistrement du fichier de connexions à la fermeture.
    pub save_on_exit: bool,
    /// Barre de connexion rapide visible (masquée par défaut).
    pub show_quick_connect: bool,

    // ----- Onglets & panneaux -----
    /// Largeur maximale (px) du titre d'onglet avant troncature.
    pub tab_title_max_width: f32,
    /// Panneau « Propriétés » visible (sous l'arbre, colonne de gauche).
    pub show_config_panel: bool,
    /// Panneau Connexions visible.
    pub show_connections_panel: bool,
    /// Largeur de la colonne de gauche (px) — mémorisée à la fermeture.
    pub left_panel_width: f32,
    /// Hauteur du panneau Propriétés (px) — mémorisée, ajustable.
    pub session_panel_height: f32,
    /// État déplié/replié de l'arbre : chemins « A/B » séparés par « | ».
    pub tree_expanded_state: String,
    /// Rouvrir les onglets ouverts à la fermeture (défaut : activé).
    pub reopen_tabs: bool,
    /// Onglets mémorisés à la fermeture (restaurés au démarrage avec l'action
    /// « Se reconnecter » — aucune session automatique au démarrage).
    pub open_tabs: Vec<OpenTabEntry>,

    // ----- Identifiants chiffrés -----
    /// Verrouillage des identifiants à la fermeture.
    pub lock_vault_on_exit: bool,

    // ----- Synchro multi-machines -----
    /// Mode de synchronisation effectif.
    pub sync_mode: SyncModeOption,
    /// Dossier partagé du mode Folder.
    pub sync_folder: String,
    /// URL du serveur de synchro.
    pub sync_server_url: String,
    /// Jeton Bearer du serveur de synchro.
    pub sync_token: String,
    /// Le même jeton, chiffré par le mot de passe du coffre : c'est lui qui
    /// est écrit sur le disque.
    pub sync_token_chiffre: String,
    /// Vrai quand `sync_token_chiffre` correspond au jeton en mémoire.
    #[serde(skip)]
    pub jeton_protege: bool,
    /// Phrase secrète de chiffrement des blobs.
    pub sync_secret: String,

    // ----- Réglages de la fenêtre Paramètres -----
    /// Réduire dans la zone de notification.
    pub minimize_to_tray: bool,
    /// Enregistrement automatique du coffre.
    pub auto_save: bool,
    /// « 1 s », « 2 s », « 5 s » ou « 10 s ».
    pub auto_save_interval: String,
    /// « Compacte », « Confort » ou « Aérée ».
    pub ui_density: String,
    /// Taille du texte de l'interface (px).
    pub ui_font_size: u32,
    /// Halos lumineux.
    pub neon_glow: bool,
    /// Transitions de l'interface.
    pub animations: bool,
    /// Barre du bas.
    pub show_metrics_bar: bool,
    /// Fermer l'onglet quand la session se termine.
    pub close_tab_on_session_end: bool,
    /// Confirmer la fermeture d'une session active.
    pub confirm_close_active_session: bool,
    /// Faux : un simple clic connecte.
    pub open_on_double_click: bool,
    /// « Nouvel onglet » ou « Onglet courant ».
    pub open_behavior: String,
    /// Hôtes à droite des noms.
    pub show_tree_hosts: bool,
    /// Badges de protocole.
    pub show_tree_badges: bool,
    /// Déplier les dossiers au démarrage.
    pub expand_folders_on_start: bool,
    /// Fichier du coffre (vide : emplacement par défaut).
    pub vault_path: String,
    /// Enregistrer les mots de passe saisis.
    pub remember_credentials: bool,
    /// Identifiants hérités des dossiers.
    pub inherit_folder_credentials: bool,
    /// Verrouillage après inactivité.
    pub vault_lock_after: String,
    /// Verrouiller quand la session du poste est verrouillée.
    pub lock_with_session: bool,
    /// Résolution RDP par défaut.
    pub rdp_default_resolution: String,
    /// Couleurs RDP par défaut.
    pub rdp_default_colors: String,
    /// Redimensionnement dynamique par défaut.
    pub rdp_dynamic_resize: bool,
    /// Presse-papiers partagé avec les bureaux distants, par défaut.
    pub rdp_clipboard: bool,
    /// Son des bureaux distants joué sur ce poste, par défaut.
    pub rdp_audio: bool,
    /// Police du terminal par défaut.
    pub ssh_font: String,
    /// Palette du terminal par défaut.
    pub ssh_palette: String,
    /// Keep-alive SSH par défaut.
    pub ssh_keep_alive: bool,
    /// Synchronisation automatique.
    pub sync_auto: bool,
    /// Importer l'état distant au démarrage.
    pub sync_import_on_start: bool,
    /// Garder une copie en cas de conflit.
    pub sync_keep_conflict_backup: bool,
    /// Fréquence de vérification.
    pub sync_check_frequency: String,
    /// Copie de sauvegarde à chaque enregistrement.
    pub backup_on_save: bool,
    /// Nombre de copies gardées.
    pub backup_count: String,
    /// Dossier des copies (vide : « Backups » à côté).
    pub backup_folder: String,
    /// Journal de débogage.
    pub debug_log: bool,
    /// Niveau du journal.
    pub log_level: String,
    /// Messages des sessions dans le journal.
    pub redirect_logs: bool,

    // ----- Guide -----
    /// Guide de premier démarrage « Ne plus afficher ».
    pub tour_done: bool,
}

impl Default for AppOptions {
    fn default() -> AppOptions {
        // Mêmes valeurs par défaut que `AppOptions.cs`.
        AppOptions {
            theme: "Système".to_string(),
            language: "fr".to_string(),
            confirm_delete: true,
            save_on_exit: true,
            show_quick_connect: false,
            tab_title_max_width: 150.0,
            show_config_panel: true,
            show_connections_panel: true,
            left_panel_width: LARGEUR_PANNEAU_DEFAUT,
            session_panel_height: 360.0,
            tree_expanded_state: String::new(),
            reopen_tabs: true,
            open_tabs: Vec::new(),
            lock_vault_on_exit: false,
            sync_mode: SyncModeOption::Off,
            sync_folder: String::new(),
            sync_server_url: String::new(),
            sync_token: String::new(),
            sync_token_chiffre: String::new(),
            jeton_protege: false,
            sync_secret: String::new(),
            tour_done: false,
            minimize_to_tray: false,
            lock_with_session: true,
            auto_save: true,
            auto_save_interval: "2 s".to_string(),
            ui_density: "Confort".to_string(),
            ui_font_size: 13,
            neon_glow: true,
            animations: true,
            show_metrics_bar: true,
            close_tab_on_session_end: true,
            confirm_close_active_session: true,
            open_on_double_click: true,
            open_behavior: "Nouvel onglet".to_string(),
            show_tree_hosts: true,
            show_tree_badges: true,
            expand_folders_on_start: false,
            vault_path: String::new(),
            remember_credentials: true,
            inherit_folder_credentials: true,
            vault_lock_after: "Jamais".to_string(),
            rdp_default_resolution: "Ajuster à la fenêtre".to_string(),
            rdp_default_colors: "32 bits".to_string(),
            rdp_dynamic_resize: true,
            rdp_clipboard: true,
            rdp_audio: false,
            ssh_font: "DejaVu Sans Mono 13 px".to_string(),
            ssh_palette: "Vert sur noir".to_string(),
            ssh_keep_alive: true,
            sync_auto: true,
            sync_import_on_start: true,
            sync_keep_conflict_backup: true,
            sync_check_frequency: "Toutes les 30 s".to_string(),
            backup_on_save: true,
            backup_count: "10 copies".to_string(),
            backup_folder: String::new(),
            debug_log: false,
            log_level: "Information".to_string(),
            redirect_logs: false,
        }
    }
}

impl AppOptions {
    /// Répertoire de configuration (`~/.config/Moskito` sur Linux,
    /// `%APPDATA%\Moskito` sous Windows).
    pub fn config_dir() -> std::path::PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.is_empty() {
                return std::path::PathBuf::from(appdata).join("Moskito");
            }
        }
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return std::path::PathBuf::from(xdg).join("Moskito");
            }
        }
        let maison = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_default();
        std::path::PathBuf::from(maison).join(".config").join("Moskito")
    }

    /// Chemin du fichier d'options.
    pub fn options_path() -> std::path::PathBuf {
        Self::config_dir().join("options.json")
    }

    /// Chemin du fichier de connexions par défaut (`connections.xml`).
    pub fn connections_path() -> std::path::PathBuf {
        Self::config_dir().join("connections.xml")
    }

    /// Chemin du fichier d'identifiants chiffrés (`vault.enc`).
    pub fn vault_path() -> std::path::PathBuf {
        Self::config_dir().join("vault.enc")
    }

    /// Charge les options (fichier absent ou illisible : valeurs par défaut).
    pub fn load() -> AppOptions {
        Self::load_from(&Self::options_path())
    }

    /// Charge depuis un chemin explicite (testable).
    pub fn load_from(path: &std::path::Path) -> AppOptions {
        if let Ok(texte) = std::fs::read_to_string(path) {
            if let Ok(options) = serde_json::from_str::<AppOptions>(&texte) {
                return options;
            }
        }
        AppOptions::default()
    }

    /// Enregistre les options (erreur non fatale : les options ne sont pas
    /// critiques).
    pub fn save(&self) {
        let _ = self.save_to(&Self::options_path());
    }

    /// Enregistre vers un chemin explicite (testable).
    pub fn save_to(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut ecrites = self.clone();
        if ecrites.jeton_protege {
            ecrites.sync_token.clear();
        }
        std::fs::write(path, ecrites.to_json_pretty())?;
        // Un jeton saisi à la main reste en clair jusqu'à l'ouverture du
        // coffre : lecture réservée au propriétaire.
        #[cfg(unix)]
        std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        Ok(())
    }

    /// Sérialisation JSON (format identique au .NET : indenté, PascalCase).
    pub fn to_json_pretty(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

/// Chemin affiché : le répertoire personnel est abrégé en « ~ »
/// (`PathDisplay.Shorten` côté .NET) — lisibilité **et** anonymisation.
///
/// Répertoire personnel : `HOME` (Linux), sinon `USERPROFILE` (Windows).
/// Ne jamais utiliser `APPDATA` : ce n'est pas le répertoire personnel, et
/// l'abréviation produisait `~\Moskito\…` au lieu de la vraie arborescence.
pub fn shorten_path(chemin: &str) -> String {
    let maison = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    shorten_path_avec(chemin, &maison)
}

/// Cœur pur de [`shorten_path`] (testable sans variables d'environnement).
/// Le séparateur qui suit le répertoire personnel est conservé tel quel
/// (`/` ou `\`) : seules les frontières de dossier comptent.
pub fn shorten_path_avec(chemin: &str, maison: &str) -> String {
    if chemin.is_empty() {
        return String::new();
    }
    let maison = maison.trim_end_matches(['/', '\\']);
    if maison.is_empty() {
        return chemin.to_string();
    }
    if let Some(reste) = chemin.strip_prefix(maison) {
        if reste.is_empty() || reste.starts_with(['/', '\\']) {
            return format!("~{reste}");
        }
    }
    chemin.to_string()
}

#[cfg(test)]
mod tests {
    /// Régression : le fichier, qui porte le jeton de synchro, était lisible
    /// par les autres comptes du poste.
    #[cfg(unix)]
    #[test]
    fn le_fichier_d_options_n_est_lisible_que_par_son_proprietaire() {
        use std::os::unix::fs::PermissionsExt;
        let chemin = std::env::temp_dir().join(format!("moskito-options-{}.json", std::process::id()));
        std::fs::write(&chemin, "{}").unwrap();
        std::fs::set_permissions(&chemin, std::fs::Permissions::from_mode(0o664)).unwrap();
        super::AppOptions::default().save_to(&chemin).unwrap();
        let mode = std::fs::metadata(&chemin).unwrap().permissions().mode();
        let _ = std::fs::remove_file(&chemin);
        assert_eq!(mode & 0o777, 0o600);
    }

    use super::*;

    #[test]
    fn defauts_identiques_au_dotnet() {
        let options = AppOptions::default();
        assert_eq!(options.theme, "Système");
        assert!(options.confirm_delete);
        assert!(options.save_on_exit);
        assert!(!options.show_quick_connect);
        assert_eq!(options.tab_title_max_width, 150.0);
        assert_eq!(options.left_panel_width, LARGEUR_PANNEAU_DEFAUT);
        assert_eq!(options.session_panel_height, 360.0);
        assert_eq!(options.sync_mode, SyncModeOption::Off);
        assert!(!options.tour_done);
        assert!(options.reopen_tabs);
        assert!(options.open_tabs.is_empty());
    }

    #[test]
    fn serialisation_liste_onglets() {
        // Restauration des onglets : la liste (id de connexion + type) fait
        // l'aller-retour JSON, sous les noms PascalCase du .NET.
        let options = AppOptions {
            open_tabs: vec![
                OpenTabEntry {
                    source_id: "uuid-demo-1".to_string(),
                    kind: "Terminal".to_string(),
                },
                OpenTabEntry {
                    source_id: "uuid-demo-2".to_string(),
                    kind: "Externe".to_string(),
                },
            ],
            ..AppOptions::default()
        };
        let json = options.to_json_pretty();
        assert!(json.contains("\"ReopenTabs\": true"));
        assert!(json.contains("\"SourceId\": \"uuid-demo-1\""));
        assert!(json.contains("\"Kind\": \"Terminal\""));

        let relu: AppOptions = serde_json::from_str(&json).expect("JSON lisible");
        assert_eq!(relu.open_tabs, options.open_tabs);
        assert!(relu.reopen_tabs);

        // Option désactivée : la liste reste lisible.
        let options = AppOptions { reopen_tabs: false, ..options };
        let relu: AppOptions = serde_json::from_str(&options.to_json_pretty()).expect("JSON lisible");
        assert!(!relu.reopen_tabs);
        assert_eq!(relu.open_tabs.len(), 2);
    }

    #[test]
    fn aller_retour_json() {
        let options = AppOptions {
            theme: "Sombre".to_string(),
            show_quick_connect: true,
            sync_mode: SyncModeOption::Folder,
            sync_folder: "~/Partage".to_string(),
            ..AppOptions::default()
        };

        let json = options.to_json_pretty();
        let relu: AppOptions = serde_json::from_str(&json).expect("JSON lisible");
        assert_eq!(relu, options);
    }

    #[test]
    fn format_json_compatible_dotnet() {
        // Noms de champs PascalCase et énumérations en toutes lettres, comme
        // le sérialiseur System.Text.Json du .NET.
        let json = AppOptions::default().to_json_pretty();
        assert!(json.contains("\"ConfirmDelete\""));
        assert!(json.contains("\"SyncMode\": \"Off\""));
        // Les anciens champs de gestion de coffre ont disparu du modèle.
        assert!(!json.contains("VaultMode"));
        assert!(!json.contains("BwServerUrl"));
        assert!(json.contains("\"Theme\": \"Système\""));
    }

    #[test]
    fn lecture_options_anciens() {
        // Un options.json écrit par le .NET (champs partiels) est relu avec
        // des replis sur les valeurs par défaut.
        let json = r#"{ "Theme": "Clair", "ConfirmDelete": false, "TabTitleMaxWidth": 200.0 }"#;
        let options: AppOptions = serde_json::from_str(json).expect("JSON partiel lisible");
        assert_eq!(options.theme, "Clair");
        assert!(!options.confirm_delete);
        assert_eq!(options.tab_title_max_width, 200.0);
        assert!(options.save_on_exit); // défaut conservé
    }

    #[test]
    fn lecture_json_invalide_repli_defauts() {
        let options = AppOptions::load_from(std::path::Path::new("/chemin/inexistant.json"));
        assert_eq!(options, AppOptions::default());
    }

    #[test]
    fn chemins_abreges_en_tilde() {
        // « ~ » : jamais de nom d'utilisateur dans l'affichage.
        let maison = "/home/user-demo";
        assert_eq!(
            shorten_path_avec("/home/user-demo/.config/Moskito/x.xml", maison),
            "~/.config/Moskito/x.xml"
        );
        assert_eq!(shorten_path_avec("/etc/hosts", maison), "/etc/hosts");
        assert_eq!(shorten_path_avec("", maison), "");
        assert_eq!(shorten_path_avec("/chemin", ""), "/chemin");
    }

    #[test]
    fn chemins_windows_abreges_au_profil_utilisateur() {
        // Régression v1.1.1 : le répertoire personnel Windows est USERPROFILE,
        // pas APPDATA (qui produisait « ~\Moskito\… »).
        let maison = r"C:\Users\user-demo";
        assert_eq!(
            shorten_path_avec(r"C:\Users\user-demo\AppData\Roaming\Moskito\connections.xml", maison),
            r"~\AppData\Roaming\Moskito\connections.xml"
        );
        // Frontière de dossier : « user-demo2 » n'est pas le profil.
        assert_eq!(
            shorten_path_avec(r"C:\Users\user-demo2\x.xml", maison),
            r"C:\Users\user-demo2\x.xml"
        );
        // Barre oblique finale dans la maison : tolérée.
        assert_eq!(
            shorten_path_avec(r"C:\Users\user-demo\x.xml", r"C:\Users\user-demo\"),
            r"~\x.xml"
        );
    }
}

#[cfg(test)]
mod tests_parametres {
    use super::*;

    /// Régression : la fenêtre Paramètres envoyait des réglages que l'application
    /// ne connaissait pas, donc ne gardait pas.
    #[test]
    fn les_reglages_de_la_fenetre_sont_gardes() {
        let page = include_str!("../../moskito-webui/web/index.html");
        let debut = page.find("id=\"settings\"").expect("fenêtre Paramètres");
        let connus = serde_json::to_value(AppOptions::default()).expect("json");
        let oublies: Vec<&str> = page[debut..]
            .split("data-opt=\"")
            .skip(1)
            .filter_map(|m| m.split('"').next())
            .filter(|cle| !cle.contains('.') && connus.get(cle).is_none())
            .collect();
        assert!(oublies.is_empty(), "{oublies:?}");
    }
}
