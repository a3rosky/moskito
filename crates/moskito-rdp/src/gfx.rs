//! Canal graphique EGFX (MS-RDPEGFX) de Moskito.
//!
//! Le serveur Windows peut envoyer le bureau par ce canal dynamique au lieu
//! des mises à jour bitmap. Le décodage (ClearCodec, Planar, RFX Progressive)
//! et la composition sont faits par `ironrdp-egfx` ; `ironrdp-session` peint
//! ensuite dans l'image de session et rapporte les zones modifiées en
//! [`ironrdp_session::ActiveStageOutput::GraphicsUpdate`] — la même sortie que
//! les mises à jour bitmap, déjà gérées par la boucle de session. Ce module
//! fournit donc un gestionnaire minimal qui suit l'état du canal.
//!
//! Sans décodeur H.264, le client n'annonce que des codecs qu'il sait
//! déchiffrer (filtre intégré à `ironrdp-egfx`) : le serveur choisit alors un
//! codec non-AVC.

use ironrdp_egfx::client::GraphicsPipelineHandler;
use ironrdp_egfx::pdu::CapabilitySet;

/// Gestionnaire du canal graphique EGFX.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct GestionnaireGfx {
    /// Vrai une fois les capacités confirmées par le serveur (canal ouvert).
    pub actif: bool,
    /// Vrai une fois le canal fermé par le serveur.
    pub ferme: bool,
}

impl GraphicsPipelineHandler for GestionnaireGfx {
    fn on_capabilities_confirmed(&mut self, _caps: &CapabilitySet) {
        self.actif = true;
    }

    fn on_close(&mut self) {
        self.actif = false;
        self.ferme = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etat_initial_du_canal() {
        let gestionnaire = GestionnaireGfx::default();
        assert!(!gestionnaire.actif);
        assert!(!gestionnaire.ferme);
    }

    #[test]
    fn fermeture_majore_l_etat() {
        let mut gestionnaire = GestionnaireGfx::default();
        gestionnaire.on_capabilities_confirmed(&CapabilitySet::V8 {
            flags: ironrdp_egfx::pdu::CapabilitiesV8Flags::SMALL_CACHE,
        });
        assert!(gestionnaire.actif);
        gestionnaire.on_close();
        assert!(!gestionnaire.actif);
        assert!(gestionnaire.ferme);
    }
}
