//! Tampon de pixels RGBA et rectangles de mise à jour.
//!
//! Le moteur de session décode le bureau distant dans une image RGBA ; ce
//! module expose à l'UI :
//!
//! - [`Rectangle`] : rectangle de mise à jour (repère bureau) et sa fusion ;
//! - [`FrameBuffer`] : tampon pixels RGBA **compact** (lignes serrées) ;
//! - [`CollecteurMaj`] : agrégation des rectangles de mise à jour avec
//!   limitation de débit (~30 im/s) pour ne pas submerger l'UI.
//!
//! Les fonctions [`extraire_rgba`] et [`appliquer_rgba`] convertissent entre le
//! format « image à pas de ligne » (comme le décodeur IronRDP) et le format
//! compact des événements [`crate::RdpEvent::FrameUpdate`].

use std::time::{Duration, Instant};

/// Rectangle en pixels, repère bureau distant (coin supérieur gauche).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rectangle {
    /// Abscisse du coin supérieur gauche.
    pub x: u16,
    /// Ordonnée du coin supérieur gauche.
    pub y: u16,
    /// Largeur en pixels.
    pub largeur: u16,
    /// Hauteur en pixels.
    pub hauteur: u16,
}

impl Rectangle {
    /// Construit un rectangle.
    pub fn new(x: u16, y: u16, largeur: u16, hauteur: u16) -> Self {
        Rectangle {
            x,
            y,
            largeur,
            hauteur,
        }
    }

    /// Construit un rectangle à partir de coordonnées **inclusives** (coin bas
    /// droit compris, comme les rectangles IronRDP).
    pub fn inclusif(x: u16, y: u16, droite: u16, bas: u16) -> Self {
        Rectangle {
            x,
            y,
            largeur: droite.saturating_sub(x).saturating_add(1),
            hauteur: bas.saturating_sub(y).saturating_add(1),
        }
    }

    /// Vrai si le rectangle est vide (largeur ou hauteur nulle).
    pub fn est_vide(&self) -> bool {
        self.largeur == 0 || self.hauteur == 0
    }

    /// Bock englobante des deux rectangles (utilisée pour fusionner les
    /// mises à jour avant envoi à l'UI).
    pub fn fusionner(&self, autre: &Self) -> Self {
        if self.est_vide() {
            return *autre;
        }
        if autre.est_vide() {
            return *self;
        }
        let x = self.x.min(autre.x);
        let y = self.y.min(autre.y);
        let droite = self
            .x
            .saturating_add(self.largeur)
            .max(autre.x.saturating_add(autre.largeur));
        let bas = self
            .y
            .saturating_add(self.hauteur)
            .max(autre.y.saturating_add(autre.hauteur));
        Rectangle {
            x,
            y,
            largeur: droite.saturating_sub(x),
            hauteur: bas.saturating_sub(y),
        }
    }

    /// Restreint le rectangle à une surface de `largeur_max` × `hauteur_max`
    /// (repère 0,0) ; `None` s'il est entièrement hors surface.
    pub fn restreindre(&self, largeur_max: u16, hauteur_max: u16) -> Option<Self> {
        if self.est_vide() || self.x >= largeur_max || self.y >= hauteur_max {
            return None;
        }
        let largeur = self.largeur.min(largeur_max - self.x);
        let hauteur = self.hauteur.min(hauteur_max - self.y);
        Some(Rectangle::new(self.x, self.y, largeur, hauteur))
    }
}

/// Erreur de manipulation du tampon de pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurFrame {
    /// Le rectangle sort du tampon.
    HorsLimite(Rectangle),
    /// Nombre d'octets de pixels incompatible avec le rectangle.
    TailleInvalide {
        /// Octets fournis.
        fournis: usize,
        /// Octets attendus (`largeur × hauteur × 4`).
        attendus: usize,
    },
}

impl std::fmt::Display for ErreurFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErreurFrame::HorsLimite(rect) => {
                write!(f, "rectangle {rect:?} hors du tampon de pixels")
            }
            ErreurFrame::TailleInvalide { fournis, attendus } => {
                write!(f, "taille de pixels invalide : {fournis} octets pour {attendus} attendus")
            }
        }
    }
}

impl std::error::Error for ErreurFrame {}

/// Nombre d'octets par pixel RGBA (R, G, B, A).
pub const OCTETS_PAR_PIXEL: usize = 4;

/// Extrait un rectangle d'une image RGBA **à pas de ligne** (lignes espacées de
/// `pas` octets) vers un tampon **compact** (lignes serrées) — c'est le format
/// des [`crate::RdpEvent::FrameUpdate`].
///
/// Renvoie `None` si le rectangle sort de l'image source.
pub fn extraire_rgba(source: &[u8], pas: usize, rect: &Rectangle) -> Option<Vec<u8>> {
    if rect.est_vide() {
        return Some(Vec::new());
    }
    let ligne = usize::from(rect.largeur) * OCTETS_PAR_PIXEL;
    if pas < ligne {
        return None;
    }
    // Dernier octet utile de la dernière ligne.
    let fin = (usize::from(rect.y) + usize::from(rect.hauteur) - 1)
        .checked_mul(pas)?
        .checked_add(usize::from(rect.x) * OCTETS_PAR_PIXEL)?
        .checked_add(ligne)?;
    if fin > source.len() {
        return None;
    }
    let mut sortie = Vec::with_capacity(ligne * usize::from(rect.hauteur));
    for rang in 0..usize::from(rect.hauteur) {
        let debut = (usize::from(rect.y) + rang) * pas + usize::from(rect.x) * OCTETS_PAR_PIXEL;
        sortie.extend_from_slice(&source[debut..debut + ligne]);
    }
    Some(sortie)
}

/// Copie des pixels **compacts** dans une image RGBA **à pas de ligne** (opération
/// inverse de [`extraire_rgba`]).
///
/// Renvoie `None` si le rectangle sort de la cible ou si la taille des pixels
/// fournis ne correspond pas au rectangle.
pub fn appliquer_rgba(
    cible: &mut [u8],
    pas: usize,
    rect: &Rectangle,
    pixels: &[u8],
) -> Result<(), ErreurFrame> {
    let ligne = usize::from(rect.largeur) * OCTETS_PAR_PIXEL;
    let attendus = ligne * usize::from(rect.hauteur);
    if pixels.len() != attendus {
        return Err(ErreurFrame::TailleInvalide {
            fournis: pixels.len(),
            attendus,
        });
    }
    if rect.est_vide() {
        return Ok(());
    }
    if pas < ligne {
        return Err(ErreurFrame::HorsLimite(*rect));
    }
    let fin = (usize::from(rect.y) + usize::from(rect.hauteur) - 1)
        .saturating_mul(pas)
        .saturating_add(usize::from(rect.x) * OCTETS_PAR_PIXEL)
        .saturating_add(ligne);
    if fin > cible.len() {
        return Err(ErreurFrame::HorsLimite(*rect));
    }
    for rang in 0..usize::from(rect.hauteur) {
        let debut = (usize::from(rect.y) + rang) * pas + usize::from(rect.x) * OCTETS_PAR_PIXEL;
        cible[debut..debut + ligne]
            .copy_from_slice(&pixels[rang * ligne..(rang + 1) * ligne]);
    }
    Ok(())
}

/// Tampon de pixels RGBA du bureau distant (format compact, lignes serrées).
///
/// L'UI peut y maintenir son image d'affichage : [`FrameBuffer::appliquer`] y
/// verse les [`crate::RdpEvent::FrameUpdate`], [`FrameBuffer::pixels_rect`] en
/// extrait une région (sélection, capture…).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameBuffer {
    largeur: u16,
    hauteur: u16,
    pixels: Vec<u8>,
}

impl FrameBuffer {
    /// Crée un tampon `largeur` × `hauteur` entièrement transparent (RGBA nuls).
    pub fn new(largeur: u16, hauteur: u16) -> Self {
        let taille = usize::from(largeur) * usize::from(hauteur) * OCTETS_PAR_PIXEL;
        FrameBuffer {
            largeur,
            hauteur,
            pixels: vec![0; taille],
        }
    }

    /// Largeur en pixels.
    pub fn largeur(&self) -> u16 {
        self.largeur
    }

    /// Hauteur en pixels.
    pub fn hauteur(&self) -> u16 {
        self.hauteur
    }

    /// Tous les pixels (RGBA compact, `largeur × hauteur × 4` octets).
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Pas de ligne du tampon compact (octets).
    pub fn pas(&self) -> usize {
        usize::from(self.largeur) * OCTETS_PAR_PIXEL
    }

    /// Applique une mise à jour rectangulaire (pixels compacts).
    pub fn appliquer(
        &mut self,
        rect: &Rectangle,
        pixels: &[u8],
    ) -> Result<(), ErreurFrame> {
        let ajuste = rect
            .restreindre(self.largeur, self.hauteur)
            .filter(|r| r.largeur == rect.largeur && r.hauteur == rect.hauteur)
            .ok_or(ErreurFrame::HorsLimite(*rect))?;
        let pas = self.pas();
        appliquer_rgba(&mut self.pixels, pas, &ajuste, pixels)
    }

    /// Extrait un rectangle de pixels (format compact).
    pub fn pixels_rect(&self, rect: &Rectangle) -> Option<Vec<u8>> {
        let rect = rect.restreindre(self.largeur, self.hauteur)?;
        extraire_rgba(&self.pixels, self.pas(), &rect)
    }

    /// Redimensionne le tampon (le contenu conservé n'est pas garanti : le
    /// serveur repeint le bureau après un redimensionnement).
    pub fn redimensionner(&mut self, largeur: u16, hauteur: u16) {
        self.largeur = largeur;
        self.hauteur = hauteur;
        self.pixels
            .resize(usize::from(largeur) * usize::from(hauteur) * OCTETS_PAR_PIXEL, 0);
    }
}

/// Intervalle minimal entre deux [`crate::RdpEvent::FrameUpdate`] (~30 im/s).
pub const INTERVALLE_TRAME: Duration = Duration::from_millis(33);

/// Zones gardées séparées entre deux émissions.
const ZONES_MAX: usize = 4;

/// Pixels inchangés qu'on accepte de renvoyer pour n'émettre qu'une zone.
const SURPLUS_TOLERE: u64 = 64 * 64;

/// Pixels renvoyés pour rien si `a` et `b` partaient en une seule zone.
fn surplus(a: &Rectangle, b: &Rectangle) -> u64 {
    let aire = |r: &Rectangle| u64::from(r.largeur) * u64::from(r.hauteur);
    aire(&a.fusionner(b)).saturating_sub(aire(a) + aire(b))
}

/// Agrège les rectangles de mise à jour et limite le débit d'émission.
///
/// Les rectangles reçus entre deux émissions sont fusionnés quand ils se
/// touchent ou presque, et gardés séparés sinon (au plus [`ZONES_MAX`]) : deux
/// petits changements aux deux bouts de l'écran ne le renvoient pas en entier.
/// [`CollecteurMaj::vider`] ne rend quelque chose que si l'intervalle minimal
/// ([`INTERVALLE_TRAME`]) est écoulé depuis l'émission précédente, afin de ne
/// pas submerger l'UI.
#[derive(Debug, Clone)]
pub struct CollecteurMaj {
    en_attente: Vec<Rectangle>,
    derniere_emission: Option<Instant>,
    intervalle: Duration,
}

impl CollecteurMaj {
    /// Crée un collecteur avec l'intervalle minimal d'émission donné.
    pub fn new(intervalle: Duration) -> Self {
        CollecteurMaj {
            en_attente: Vec::new(),
            derniere_emission: None,
            intervalle,
        }
    }

    /// Vrai si aucune mise à jour n'est en attente.
    pub fn est_vide(&self) -> bool {
        self.en_attente.is_empty()
    }

    /// Ajoute un rectangle de mise à jour.
    pub fn ajouter(&mut self, mut rect: Rectangle) {
        if rect.est_vide() {
            return;
        }
        // La zone grandie peut à son tour en rejoindre une autre.
        while let Some(i) = self.en_attente.iter().position(|z| surplus(z, &rect) <= SURPLUS_TOLERE) {
            rect = rect.fusionner(&self.en_attente.swap_remove(i));
        }
        self.en_attente.push(rect);
        while self.en_attente.len() > ZONES_MAX {
            // La paire la moins coûteuse à réunir.
            let paires = (0..self.en_attente.len())
                .flat_map(|i| (i + 1..self.en_attente.len()).map(move |j| (i, j)));
            let Some((i, j)) =
                paires.min_by_key(|&(i, j)| surplus(&self.en_attente[i], &self.en_attente[j]))
            else {
                break;
            };
            let autre = self.en_attente.remove(j);
            self.en_attente[i] = self.en_attente[i].fusionner(&autre);
        }
    }

    /// Date à laquelle la prochaine émission est possible.
    pub fn echeance(&self, maintenant: Instant) -> Instant {
        match self.derniere_emission {
            Some(prec) => prec + self.intervalle,
            None => maintenant,
        }
    }

    /// Rend les zones en attente si l'intervalle est écoulé, sinon aucune.
    pub fn vider(&mut self, maintenant: Instant) -> Vec<Rectangle> {
        if maintenant < self.echeance(maintenant) {
            return Vec::new();
        }
        self.prendre(maintenant)
    }

    /// Rend les zones en attente sans attendre l'intervalle (fin de session,
    /// redimensionnement…).
    pub fn vider_sans_delai(&mut self) -> Vec<Rectangle> {
        self.prendre(Instant::now())
    }

    fn prendre(&mut self, maintenant: Instant) -> Vec<Rectangle> {
        if !self.en_attente.is_empty() {
            self.derniere_emission = Some(maintenant);
        }
        std::mem::take(&mut self.en_attente)
    }
}

impl Default for CollecteurMaj {
    fn default() -> Self {
        CollecteurMaj::new(INTERVALLE_TRAME)
    }
}

/// Ajuste une taille d'écran aux contraintes du canal de contrôle d'affichage
/// ([MS-RDPEDISP] 2.2.2.2.1) : largeur paire, chaque dimension entre 200 et
/// 8192 pixels.
pub fn ajuster_taille(largeur: u16, hauteur: u16) -> (u16, u16) {
    fn contraindre(valeur: u16) -> u16 {
        valeur.clamp(200, 8192)
    }
    let largeur = if largeur.is_multiple_of(2) {
        largeur
    } else {
        largeur.saturating_sub(1)
    };
    (contraindre(largeur), contraindre(hauteur))
}
