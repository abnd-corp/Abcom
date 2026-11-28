//! Nom affiché : réglage dans Paramètres → Profil et diffusion aux pairs.

use eframe::egui;

use super::{i18n, AbcomApp};
use crate::message::{ProfileAnnounce, ProfileRequest};
use crate::util::MutexExt;

/// « Nom affiché (nom de session) » quand ils diffèrent : listes et notifications, où une
/// seconde ligne en petit n'existe pas.
pub(crate) fn name_with_session(display: &str, session: &str) -> String {
    if display == session {
        display.to_string()
    } else {
        format!("{display} ({session})")
    }
}

impl AbcomApp {
    /// Libellé d'un utilisateur pour les listes : nom affiché et nom de session.
    pub(crate) fn user_label(&self, username: &str) -> String {
        let display = self.state.lock_safe().peer_display_name(username);
        name_with_session(&display, username)
    }

    /// Champ du nom affiché, avec le nom de session fixe en dessous.
    pub(crate) fn render_display_name_editor(&mut self, ui: &mut egui::Ui) {
        let session = self.state.lock_safe().my_username.clone();
        ui.label(egui::RichText::new(self.t(i18n::NOM_AFFICHE)).strong());
        ui.horizontal(|ui| {
            let field = egui::TextEdit::singleline(&mut self.profile_name_input)
                .hint_text(&session)
                .char_limit(crate::protocol::MAX_DISPLAY_NAME_CHARS)
                .desired_width(220.0);
            let response = ui.add(field);
            let submitted =
                response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            if ui.button(self.t(i18n::ENREGISTRER)).clicked() || submitted {
                self.save_display_name();
            }
        });
        if self.profile_name_invalid {
            ui.label(
                egui::RichText::new(self.t(i18n::NOM_AFFICHE_INVALIDE))
                    .small()
                    .color(crate::ui::theme::palette(ui).danger),
            );
        }
        let help = self
            .t(i18n::NOM_DE_SESSION_MODELE)
            .replace("{session}", &session);
        ui.label(egui::RichText::new(help).small().weak());
    }

    fn save_display_name(&mut self) {
        let saved = self
            .state
            .lock_safe()
            .set_my_display_name(&self.profile_name_input);
        self.profile_name_invalid = !saved;
        if saved {
            self.profile_name_input = self
                .state
                .lock_safe()
                .my_display_name
                .clone()
                .unwrap_or_default();
            self.broadcast_my_profile();
        }
    }

    /// Envoie notre nom à chaque pair en ligne ; les autres le recevront à leur découverte.
    pub(crate) fn broadcast_my_profile(&mut self) {
        let (announce, online) = {
            let s = self.state.lock_safe();
            let online: Vec<_> = s
                .peers
                .iter()
                .filter(|peer| peer.online)
                .map(|peer| (peer.username.clone(), peer.addr))
                .collect();
            (s.profile_announce(), online)
        };
        self.profile_sent_to.clear();
        for (username, addr) in online {
            self.send_profile(username, addr, announce.clone());
        }
    }

    /// Envoie notre nom à un pair, une fois par découverte : vide, il efface un ancien nom.
    pub(crate) fn send_profile(
        &mut self,
        username: String,
        addr: std::net::SocketAddr,
        announce: ProfileAnnounce,
    ) {
        if self.profile_sent_to.contains(&username) {
            return;
        }
        let request = ProfileRequest {
            to_peer: username.clone(),
            to_addr: addr,
            announce,
        };
        if self.net.try_send(request) {
            self.profile_sent_to.insert(username);
        }
    }
}

#[cfg(test)]
#[path = "../tests/test_ui_profile.rs"]
mod tests;
