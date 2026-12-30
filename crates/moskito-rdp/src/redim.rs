//! Changement de résolution demandé par l'appelant : quand l'envoyer, et quand
//! se résoudre à reconnecter.

use std::time::{Duration, Instant};

use crate::frame::ajuster_taille;

/// Temps laissé au serveur pour annoncer son canal d'affichage avant de
/// reconnecter avec la nouvelle taille.
pub(crate) const PATIENCE_AFFICHAGE: Duration = Duration::from_secs(5);

/// Suite à donner à la demande en attente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Suite {
    /// Rien à faire (pas de demande, ou canal pas encore annoncé).
    Rien,
    /// Envoyer la taille par le canal d'affichage.
    Envoyer(u16, u16),
    /// Le serveur n'a pas ce canal : reconnecter avec la taille.
    Reconnecter(u16, u16),
}

/// Demande de résolution en attente.
#[derive(Debug, Default)]
pub(crate) struct Redimension {
    /// Taille voulue et date de la première demande non servie.
    attente: Option<((u16, u16), Instant)>,
    /// Dernière taille envoyée au serveur, qui peut l'appliquer sans que
    /// l'image la reflète.
    envoyee: Option<(u16, u16)>,
}

impl Redimension {
    /// Note la taille voulue ; la dernière demande l'emporte.
    pub(crate) fn demander(&mut self, largeur: u16, hauteur: u16, maintenant: Instant) {
        // Vue masquée ou pas encore mesurée.
        if largeur == 0 || hauteur == 0 {
            return;
        }
        let depuis = self.attente.map_or(maintenant, |(_, depuis)| depuis);
        self.attente = Some((ajuster_taille(largeur, hauteur), depuis));
    }

    /// `actuel` : taille du bureau ; `pret` : canal d'affichage annoncé.
    pub(crate) fn suite(&mut self, actuel: (u16, u16), pret: bool, maintenant: Instant) -> Suite {
        let Some((voulue, depuis)) = self.attente else {
            return Suite::Rien;
        };
        if voulue == self.envoyee.unwrap_or(actuel) {
            self.attente = None;
            return Suite::Rien;
        }
        if pret {
            self.attente = None;
            self.envoyee = Some(voulue);
            return Suite::Envoyer(voulue.0, voulue.1);
        }
        if maintenant.duration_since(depuis) >= PATIENCE_AFFICHAGE {
            self.attente = None;
            return Suite::Reconnecter(voulue.0, voulue.1);
        }
        Suite::Rien
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUREAU: (u16, u16) = (1280, 720);

    /// Régression : revenir sur un onglet redemandait la taille affichée, ce
    /// qui repeignait ou reconnectait la session.
    #[test]
    fn une_taille_inchangee_ne_fait_rien() {
        for pret in [true, false] {
            let mut r = Redimension::default();
            let t = Instant::now();
            r.demander(1281, 720, t);
            assert_eq!(r.suite(BUREAU, pret, t), Suite::Rien, "prêt : {pret}");
            assert_eq!(r.suite(BUREAU, pret, t + PATIENCE_AFFICHAGE), Suite::Rien);
        }
    }

    /// Régression : la taille demandée à l'ouverture arrivait avant l'annonce
    /// du canal d'affichage et relançait la connexion.
    #[test]
    fn avant_l_annonce_du_canal_la_demande_attend() {
        let mut r = Redimension::default();
        let t = Instant::now();
        r.demander(1600, 900, t);
        assert_eq!(r.suite(BUREAU, false, t), Suite::Rien);
        r.demander(1920, 1080, t + Duration::from_secs(1));
        assert_eq!(r.suite(BUREAU, true, t + Duration::from_secs(2)), Suite::Envoyer(1920, 1080));
        assert_eq!(r.suite(BUREAU, true, t + Duration::from_secs(3)), Suite::Rien);
    }

    #[test]
    fn sans_canal_d_affichage_on_reconnecte_apres_un_delai() {
        let mut r = Redimension::default();
        let t = Instant::now();
        r.demander(1600, 900, t);
        // Une demande répétée ne repousse pas l'échéance.
        r.demander(1600, 900, t + PATIENCE_AFFICHAGE - Duration::from_secs(1));
        assert_eq!(r.suite(BUREAU, false, t + PATIENCE_AFFICHAGE), Suite::Reconnecter(1600, 900));
    }

    /// Le serveur peut appliquer une taille sans que l'image la reflète :
    /// revenir à la précédente doit quand même partir.
    #[test]
    fn la_reference_est_la_derniere_taille_envoyee() {
        let mut r = Redimension::default();
        let t = Instant::now();
        r.demander(1920, 1080, t);
        assert_eq!(r.suite(BUREAU, true, t), Suite::Envoyer(1920, 1080));
        r.demander(1920, 1080, t);
        assert_eq!(r.suite(BUREAU, true, t), Suite::Rien);
        r.demander(1280, 720, t);
        assert_eq!(r.suite(BUREAU, true, t), Suite::Envoyer(1280, 720));
    }

    #[test]
    fn une_taille_nulle_est_ignoree() {
        let mut r = Redimension::default();
        let t = Instant::now();
        r.demander(0, 0, t);
        assert_eq!(r.suite(BUREAU, true, t), Suite::Rien);
    }
}
