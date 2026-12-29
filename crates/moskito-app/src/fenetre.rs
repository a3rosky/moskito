//! Fenêtre native de Moskito (webview `tao` + `wry`).
//!
//! La fenêtre est **sans décorations** : la barre supérieure de l'interface
//! sert de barre de titre (glissement, minimiser, plein écran, fermer) — une
//! seule barre, comme dans la maquette.
//!
//! Le pont IPC (`window.ipc`) reçoit :
//! « basculer » (agrandir ou revenir), « fermer », « reduire », « drag »,
//! « redimensionner:<bord> », « copier:<texte> », « coller ».
//!
//! En cas d'impossibilité d'ouverture (pas d'affichage, webview indisponible),
//! la fonction renvoie `false` : le lanceur ouvre alors le navigateur.
//! Une fois la fenêtre créée, la fonction ne revient pas.

use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Icon, ResizeDirection, WindowBuilder};
use wry::WebViewBuilder;

/// Icône de la fenêtre (moustique, 256 px — `tools/make-assets.py`).
const ICONE_PNG: &[u8] = include_bytes!("../../../packaging/flatpak/moskito-256.png");

/// Ordres reçus du pont IPC de l'interface.
enum Ordre {
    /// Agrandir à la zone de travail, ou revenir à la taille précédente.
    Basculer,
    /// Minimiser la fenêtre.
    Reduire,
    /// Glisser la fenêtre (barre de titre personnalisée).
    Glisser,
    /// Redimensionner depuis un bord ou un coin.
    Redimensionner(ResizeDirection),
    /// Copier un texte dans le presse-papier système.
    Copier(String),
    /// Coller le presse-papier système dans la session.
    Coller,
    /// Quitter l'application.
    Fermer,
    /// Revenir de la zone de notification.
    Rouvrir,
}

/// Ouvre la fenêtre native chargeant `url`.
///
/// Renvoie `false` si la fenêtre ne peut pas être créée (le lanceur tente
/// alors le navigateur) ; sinon ne revient jamais — la fermeture de la
/// fenêtre termine l'application.
pub fn ouvrir(url: &str, liaison: moskito_webui::Liaison) -> bool {
    // Pas d'affichage (machine distante, CI) : inutile d'essayer.
    if cfg!(target_os = "linux")
        && std::env::var("DISPLAY")
            .or_else(|_| std::env::var("WAYLAND_DISPLAY"))
            .is_err()
    {
        return false;
    }
    // Rendu WebKitGTK : le renderer DMABUF produit un contenu corrompu ou
    // blanc sur les machines virtuelles et pilotes logiciels — on le
    // désactive par défaut (la variable reste surchargeable).
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }

    let mut constructeur = EventLoopBuilder::<Ordre>::with_user_event();
    let event_loop = constructeur.build();

    let fenetre = match creer_fenetre(&event_loop) {
        Ok(fenetre) => fenetre,
        Err(_) => return false,
    };

    let proxy = event_loop.create_proxy();
    let constructeur_webview = WebViewBuilder::new()
        .with_url(url)
        .with_ipc_handler(move |requete| {
            let corps = requete.body();
            let ordre = if corps == "basculer" {
                Some(Ordre::Basculer)
            } else if corps == "fermer" {
                Some(Ordre::Fermer)
            } else if corps == "reduire" {
                Some(Ordre::Reduire)
            } else if corps == "drag" {
                Some(Ordre::Glisser)
            } else if corps == "coller" {
                Some(Ordre::Coller)
            } else if let Some(nom) = corps.strip_prefix("redimensionner:") {
                bord(nom).map(Ordre::Redimensionner)
            } else {
                corps.strip_prefix("copier:").map(|t| Ordre::Copier(t.to_string()))
            };
            if let Some(ordre) = ordre {
                let _ = proxy.send_event(ordre);
            }
        });
    // Sur Linux (GTK), le webview doit être rattaché à la boîte verticale de
    // la fenêtre (`build_gtk`) ; ailleurs, `build` suffit.
    let webview = {
        #[cfg(not(any(
            target_os = "windows",
            target_os = "macos",
            target_os = "ios",
            target_os = "android"
        )))]
        {
            use tao::platform::unix::WindowExtUnix;
            use wry::WebViewBuilderExtUnix;
            match fenetre.default_vbox() {
                Some(vbox) => constructeur_webview.build_gtk(vbox),
                None => return false,
            }
        }
        #[cfg(any(
            target_os = "windows",
            target_os = "macos",
            target_os = "ios",
            target_os = "android"
        ))]
        {
            constructeur_webview.build(&fenetre)
        }
    };
    if webview.is_err() {
        return false;
    }
    // Le webview doit vivre jusqu'à la fermeture de la fenêtre (et sert au
    // collage : le presse-papier système est renvoyé dans la page).
    let webview = webview.unwrap();

    // Géométrie mémorisée pour le retour après « plein écran ».
    let mut avant_plein_ecran: Memoire = None;

    // Disposition du dernier lancement, si elle tient encore sur un écran.
    let ecrans: Vec<_> = event_loop
        .available_monitors()
        .map(|m| ((m.position().x, m.position().y), (m.size().width, m.size().height)))
        .collect();
    let memorisee = std::fs::read_to_string(fichier_disposition())
        .ok()
        .and_then(|t| Disposition::lire(&t))
        .filter(|d| d.visible_sur(&ecrans));
    if let Some(d) = memorisee {
        fenetre.placer((d.x, d.y), (d.largeur, d.hauteur));
        if d.agrandie {
            basculer(&fenetre, &mut avant_plein_ecran);
        }
    }
    // Dernière géométrie hors agrandissement connue.
    let mut normale = memorisee
        .map(|d| ((d.x, d.y), (d.largeur, d.hauteur)))
        .unwrap_or_else(|| fenetre.geometrie());

    let reveil = event_loop.create_proxy();
    // Présente seulement tant que la fenêtre y est rangée.
    let mut icone_zone: Option<tray_icon::TrayIcon> = None;

    event_loop.run(move |evenement, _, flux| {
        *flux = ControlFlow::Wait;
        match evenement {
            Event::UserEvent(Ordre::Basculer) => basculer(&fenetre, &mut avant_plein_ecran),
            Event::UserEvent(Ordre::Reduire) => {
                if liaison.reduire_en_zone() {
                    let reveil = reveil.clone();
                    icone_zone = zone::ranger(move |ordre| {
                        let _ = reveil.send_event(ordre);
                    });
                }
                if icone_zone.is_some() {
                    fenetre.set_visible(false);
                } else {
                    // Pas de zone de notification : réduction ordinaire.
                    fenetre.set_minimized(true);
                }
            }
            Event::UserEvent(Ordre::Rouvrir) => {
                fenetre.set_visible(true);
                fenetre.set_focus();
                icone_zone = None;
            }
            Event::UserEvent(Ordre::Glisser) => {
                let _ = fenetre.drag_window();
            }
            Event::UserEvent(Ordre::Redimensionner(direction)) => {
                let _ = fenetre.drag_resize_window(direction);
            }
            Event::UserEvent(Ordre::Copier(texte)) => {
                if let Ok(mut presse_papier) = arboard::Clipboard::new() {
                    let _ = presse_papier.set_text(texte);
                }
            }
            Event::UserEvent(Ordre::Coller) => {
                let texte = arboard::Clipboard::new()
                    .and_then(|mut p| p.get_text())
                    .unwrap_or_default();
                let evalue = format!(
                    "if (window.collerNatif) collerNatif({});",
                    serde_json::to_string(&texte).unwrap_or_else(|_| "\"\"".to_string())
                );
                let _ = webview.evaluate_script(&evalue);
            }
            Event::UserEvent(Ordre::Fermer)
            | Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                let ((x, y), (largeur, hauteur)) = avant_plein_ecran.unwrap_or(normale);
                let agrandie = avant_plein_ecran.is_some() || fenetre.is_maximized();
                let d = Disposition { x, y, largeur, hauteur, agrandie };
                // Sans conséquence en cas d'échec : taille par défaut ensuite.
                let _ = std::fs::write(fichier_disposition(), d.ecrire());
                liaison.enregistrer_avant_fermeture();
                *flux = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::Moved(_) | WindowEvent::Resized(_),
                ..
            } if avant_plein_ecran.is_none()
                && !fenetre.is_maximized()
                && !fenetre.is_minimized() =>
            {
                normale = fenetre.geometrie();
            }
            _ => {}
        }
    });
}

/// Icône de la zone de notification.
mod zone {
    use super::{Ordre, ICONE_PNG};
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

    /// Identifiants des entrées du menu.
    const OUVRIR: &str = "ouvrir";
    const QUITTER: &str = "quitter";

    pub(super) fn ordre(entree: &str) -> Option<Ordre> {
        match entree {
            OUVRIR => Some(Ordre::Rouvrir),
            QUITTER => Some(Ordre::Fermer),
            _ => None,
        }
    }

    /// Sans zone de notification à l'écoute, une fenêtre cachée serait perdue.
    #[cfg(target_os = "linux")]
    fn disponible() -> bool {
        std::process::Command::new("gdbus")
            .args([
                "call", "--session", "--dest", "org.freedesktop.DBus",
                "--object-path", "/org/freedesktop/DBus",
                "--method", "org.freedesktop.DBus.NameHasOwner",
                "org.kde.StatusNotifierWatcher",
            ])
            .output()
            .is_ok_and(|s| s.stdout.starts_with(b"(true"))
    }

    #[cfg(not(target_os = "linux"))]
    fn disponible() -> bool {
        true
    }

    /// Crée l'icône ; `None` si le bureau ne le permet pas.
    pub(super) fn ranger(
        envoyer: impl Fn(Ordre) + Clone + Send + Sync + 'static,
    ) -> Option<TrayIcon> {
        if !disponible() {
            return None;
        }
        let rgba = image::load_from_memory(ICONE_PNG).ok()?.to_rgba8();
        let (largeur, hauteur) = rgba.dimensions();
        let icone = Icon::from_rgba(rgba.into_raw(), largeur, hauteur).ok()?;
        let menu = Menu::new();
        menu.append(&MenuItem::with_id(OUVRIR, "Ouvrir Moskito", true, None))
            .ok()?;
        menu.append(&MenuItem::with_id(QUITTER, "Quitter", true, None))
            .ok()?;
        let choix = envoyer.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            if let Some(o) = ordre(e.id().as_ref()) {
                choix(o);
            }
        })));
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if matches!(e, TrayIconEvent::Click { button: MouseButton::Left, .. }) {
                envoyer(Ordre::Rouvrir);
            }
        }));
        TrayIconBuilder::new()
            .with_tooltip("Moskito")
            .with_icon(icone)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .ok()
    }
}

/// Crée la fenêtre principale (sans décorations : la barre de l'interface
/// sert de barre de titre ; icône du moustique).
fn creer_fenetre(
    event_loop: &tao::event_loop::EventLoopWindowTarget<Ordre>,
) -> Result<tao::window::Window, tao::error::OsError> {
    let mut constructeur = WindowBuilder::new()
        .with_title("Moskito")
        .with_decorations(false)
        .with_inner_size(LogicalSize::new(1240.0, 820.0))
        .with_min_inner_size(LogicalSize::new(900.0, 560.0));
    if let Ok(image) = image::load_from_memory(ICONE_PNG) {
        let rgba = image.to_rgba8();
        let (largeur, hauteur) = rgba.dimensions();
        if let Ok(icone) = Icon::from_rgba(rgba.into_raw(), largeur, hauteur) {
            constructeur = constructeur.with_window_icon(Some(icone));
        }
    }
    constructeur.build(event_loop)
}

/// Fait occuper à la fenêtre toute la **zone de travail** de l'écran
/// (l'écran moins la barre des tâches) — la barre reste visible.
///
/// Sous Windows, les fenêtres sans décorations couvrent la barre des tâches
/// quand on les agrandit : le rectangle de la zone de travail est donc posé
/// explicitement via l'API Win32 (`GetMonitorInfoW` → `rcWork`). Les marges
/// invisibles (ombre DWM) entre rectangle extérieur et zone cliente sont
/// mesurées puis déduites pour que le bord **visible** tombe pile sur la
/// barre des tâches.
#[cfg(target_os = "windows")]
fn plein_ecran_zone_travail(fenetre: &tao::window::Window) {
    use tao::platform::windows::WindowExtWindows;
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect};

    unsafe {
        let hwnd = fenetre.hwnd() as HWND;
        let moniteur = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(moniteur, &mut info) == 0 {
            fenetre.set_maximized(true);
            return;
        }
        let zone = info.rcWork;

        // Marges invisibles (ombre DWM) : extérieur − zone cliente.
        let mut ext: RECT = std::mem::zeroed();
        let mut interne: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut ext);
        GetClientRect(hwnd, &mut interne);
        let marge_l = (ext.right - ext.left) - (interne.right - interne.left);
        let marge_h = (ext.bottom - ext.top) - (interne.bottom - interne.top);

        fenetre.set_maximized(false);
        fenetre.set_outer_position(PhysicalPosition::new(zone.left, zone.top));
        fenetre.set_inner_size(PhysicalSize::new(
            ((zone.right - zone.left) - marge_l).max(1) as u32,
            ((zone.bottom - zone.top) - marge_h).max(1) as u32,
        ));
    }
}

/// Repli non Windows : l'agrandedissement natif respecte les panneaux.
#[cfg(not(target_os = "windows"))]
fn plein_ecran_zone_travail(fenetre: &tao::window::Window) {
    fenetre.set_maximized(true);
}

/// Ce que la bascule demande à la fenêtre (isolé pour être testé).
trait Geometrie {
    fn est_agrandie(&self) -> bool;
    fn agrandir(&self);
    fn desagrandir(&self);
    fn placer(&self, position: (i32, i32), taille: (u32, u32));
    fn geometrie(&self) -> ((i32, i32), (u32, u32));
}

/// Position puis taille, en pixels physiques.
type Zone = ((i32, i32), (u32, u32));
type Memoire = Option<Zone>;

fn basculer(fenetre: &impl Geometrie, avant: &mut Memoire) {
    if fenetre.est_agrandie() || avant.is_some() {
        // Désagrandir d'abord : une fenêtre agrandie ignore taille et position.
        fenetre.desagrandir();
        if let Some((position, taille)) = avant.take() {
            fenetre.placer(position, taille);
        }
    } else {
        *avant = Some(fenetre.geometrie());
        fenetre.agrandir();
    }
}

impl Geometrie for tao::window::Window {
    fn est_agrandie(&self) -> bool {
        self.is_maximized()
    }
    fn agrandir(&self) {
        plein_ecran_zone_travail(self);
    }
    fn desagrandir(&self) {
        self.set_maximized(false);
    }
    fn placer(&self, (x, y): (i32, i32), (largeur, hauteur): (u32, u32)) {
        self.set_outer_position(PhysicalPosition::new(x, y));
        self.set_inner_size(PhysicalSize::new(largeur, hauteur));
    }
    fn geometrie(&self) -> ((i32, i32), (u32, u32)) {
        let position = self.outer_position().unwrap_or(PhysicalPosition::new(0, 0));
        let taille = self.inner_size();
        ((position.x, position.y), (taille.width, taille.height))
    }
}

/// Taille et position hors agrandissement, gardées d'un lancement à l'autre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Disposition {
    x: i32,
    y: i32,
    largeur: u32,
    hauteur: u32,
    agrandie: bool,
}

impl Disposition {
    fn ecrire(&self) -> String {
        let Self { x, y, largeur, hauteur, agrandie } = *self;
        format!("{x} {y} {largeur} {hauteur} {}", u8::from(agrandie))
    }

    fn lire(texte: &str) -> Option<Self> {
        let mut v = texte.split_whitespace().map(|n| n.parse::<i64>().ok());
        let mut suivant = || v.next().flatten();
        let d = Disposition {
            x: suivant()?.try_into().ok()?,
            y: suivant()?.try_into().ok()?,
            largeur: suivant()?.try_into().ok()?,
            hauteur: suivant()?.try_into().ok()?,
            agrandie: suivant()? == 1,
        };
        (d.largeur >= 400 && d.hauteur >= 300).then_some(d)
    }

    /// Vrai si le milieu de la barre de titre tombe sur un des écrans
    /// (position, taille) : la fenêtre reste alors saisissable.
    fn visible_sur(&self, ecrans: &[Zone]) -> bool {
        let x = i64::from(self.x) + i64::from(self.largeur) / 2;
        let y = i64::from(self.y) + 20;
        ecrans.iter().any(|&((ex, ey), (l, h))| {
            (i64::from(ex)..i64::from(ex) + i64::from(l)).contains(&x)
                && (i64::from(ey)..i64::from(ey) + i64::from(h)).contains(&y)
        })
    }
}

fn fichier_disposition() -> std::path::PathBuf {
    moskito_core::options::AppOptions::config_dir().join("fenetre.txt")
}

/// Bord ou coin désigné par l'interface.
fn bord(nom: &str) -> Option<ResizeDirection> {
    Some(match nom {
        "n" => ResizeDirection::North,
        "s" => ResizeDirection::South,
        "e" => ResizeDirection::East,
        "o" => ResizeDirection::West,
        "ne" => ResizeDirection::NorthEast,
        "no" => ResizeDirection::NorthWest,
        "se" => ResizeDirection::SouthEast,
        "so" => ResizeDirection::SouthWest,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fenêtre factice : comme un gestionnaire de fenêtres, elle ignore les
    /// changements de taille tant qu'elle est agrandie.
    #[derive(Default)]
    struct Factice {
        agrandie: std::cell::Cell<bool>,
        taille: std::cell::Cell<(u32, u32)>,
    }

    impl Geometrie for Factice {
        fn est_agrandie(&self) -> bool {
            self.agrandie.get()
        }
        fn agrandir(&self) {
            self.agrandie.set(true);
        }
        fn desagrandir(&self) {
            self.agrandie.set(false);
        }
        fn placer(&self, _: (i32, i32), taille: (u32, u32)) {
            if !self.agrandie.get() {
                self.taille.set(taille);
            }
        }
        fn geometrie(&self) -> ((i32, i32), (u32, u32)) {
            ((10, 10), self.taille.get())
        }
    }

    /// Régression : après « plein écran », la fenêtre restait agrandie.
    #[test]
    fn la_bascule_revient_a_la_taille_precedente() {
        let f = Factice::default();
        f.taille.set((1240, 820));
        let mut avant = None;
        basculer(&f, &mut avant);
        assert!(f.est_agrandie());
        f.taille.set((1920, 1040));
        basculer(&f, &mut avant);
        assert!(!f.est_agrandie());
        assert_eq!(f.taille.get(), (1240, 820));
    }

    /// Fenêtre agrandie par le système (glissée en haut de l'écran) : la
    /// bascule la réduit, elle ne l'agrandit pas une seconde fois.
    #[test]
    fn la_bascule_reduit_une_fenetre_agrandie_par_le_systeme() {
        let f = Factice::default();
        f.agrandie.set(true);
        basculer(&f, &mut None);
        assert!(!f.est_agrandie());
    }

    #[test]
    fn le_menu_de_la_zone_de_notification() {
        assert!(matches!(zone::ordre("ouvrir"), Some(Ordre::Rouvrir)));
        assert!(matches!(zone::ordre("quitter"), Some(Ordre::Fermer)));
        assert!(zone::ordre("autre").is_none());
    }

    #[test]
    fn les_bords_demandes_par_l_interface() {
        assert_eq!(bord("n"), Some(ResizeDirection::North));
        assert_eq!(bord("so"), Some(ResizeDirection::SouthWest));
        assert_eq!(bord("x"), None);
    }

    #[test]
    fn la_geometrie_memorisee_se_relit() {
        let g = Disposition { x: -8, y: 12, largeur: 1500, hauteur: 900, agrandie: true };
        assert_eq!(Disposition::lire(&g.ecrire()), Some(g));
        assert_eq!(Disposition::lire("n'importe quoi"), None);
        assert_eq!(Disposition::lire("0 0 10 10 0"), None, "trop petite");
    }

    /// Un écran débranché ne doit pas faire rouvrir la fenêtre hors de vue.
    #[test]
    fn une_position_hors_ecran_est_ignoree() {
        let ecrans = [((0, 0), (1920, 1080))];
        let g = |x, y| Disposition { x, y, largeur: 1200, hauteur: 800, agrandie: false };
        assert!(g(100, 50).visible_sur(&ecrans));
        assert!(!g(2500, 50).visible_sur(&ecrans));
        assert!(!g(-32000, -32000).visible_sur(&ecrans), "fenêtre réduite");
        assert!(!g(100, -200).visible_sur(&ecrans), "barre de titre hors de l'écran");
    }
}
