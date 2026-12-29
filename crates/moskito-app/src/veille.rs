//! Détection du verrouillage de la session du poste : le coffre se ferme alors
//! avec elle (les sessions distantes continuent).

use moskito_webui::Liaison;

/// Surveille le poste depuis un fil à part, pour toute la vie de l'application.
pub fn surveiller(liaison: Liaison) {
    std::thread::spawn(move || ecouter(&liaison));
}

/// Vrai pour les signaux des économiseurs d'écran (Cinnamon, GNOME, KDE,
/// MATE, Xfce), qui annoncent aussi le verrouillage.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn est_economiseur(interface: &str) -> bool {
    interface.ends_with(".ScreenSaver")
}

#[cfg(target_os = "linux")]
fn ecouter(liaison: &Liaison) {
    use zbus::blocking::{Connection, MessageIterator};
    use zbus::{message::Type, MatchRule};

    let ouvrir = || -> zbus::Result<MessageIterator> {
        let bus = Connection::session()?;
        let regle = MatchRule::builder()
            .msg_type(Type::Signal)
            .member("ActiveChanged")?
            .build();
        MessageIterator::for_match_rule(regle, &bus, Some(16))
    };
    let Ok(signaux) = ouvrir() else { return };
    for message in signaux.flatten() {
        let entete = message.header();
        if !entete.interface().is_some_and(|i| est_economiseur(i)) {
            continue;
        }
        if message.body().deserialize::<bool>().is_ok_and(|actif| actif) {
            liaison.verrouiller_avec_le_poste();
        }
    }
}

#[cfg(target_os = "windows")]
fn ecouter(liaison: &Liaison) {
    use windows_sys::Win32::System::RemoteDesktop::{
        WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW,
        WTS_CURRENT_SESSION,
    };

    /// `WTS_SESSIONSTATE_LOCK`.
    const VERROUILLEE: i32 = 0;

    let verrouillee = || -> bool {
        let mut tampon: *mut u16 = std::ptr::null_mut();
        let mut taille = 0u32;
        // SAFETY : le tampon rendu par Windows est lu dans la limite de sa
        // taille puis libéré.
        unsafe {
            let ok = WTSQuerySessionInformationW(
                0, // ce poste
                WTS_CURRENT_SESSION,
                WTSSessionInfoEx,
                &mut tampon,
                &mut taille,
            );
            if ok == 0 || tampon.is_null() {
                return false;
            }
            let infos = tampon.cast::<WTSINFOEXW>();
            let resultat = taille as usize >= std::mem::size_of::<WTSINFOEXW>()
                && (*infos).Level == 1
                && (*infos).Data.WTSInfoExLevel1.SessionFlags == VERROUILLEE;
            WTSFreeMemory(tampon.cast());
            resultat
        }
    };
    let mut avant = false;
    loop {
        let maintenant = verrouillee();
        if maintenant && !avant {
            liaison.verrouiller_avec_le_poste();
        }
        avant = maintenant;
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn ecouter(_: &Liaison) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_economiseurs_des_bureaux_sont_reconnus() {
        assert!(est_economiseur("org.cinnamon.ScreenSaver"));
        assert!(est_economiseur("org.freedesktop.ScreenSaver"));
        assert!(!est_economiseur("org.freedesktop.DBus"));
    }
}
