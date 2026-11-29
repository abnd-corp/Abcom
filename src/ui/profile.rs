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

    /// Fiche d'un utilisateur, ouverte d'un clic sur son nom ou sa photo : photo, nom choisi,
    /// nom de session (l'identité, qui ne change pas) et alias qu'on lui a donné.
    pub(crate) fn show_profile_card(&mut self, ctx: &egui::Context) {
        let Some(username) = self.modals.profile_card.clone() else {
            return;
        };
        let texture = self.avatar_texture(ctx, &username);
        let (chosen, alias, online, is_me) = {
            let s = self.state.lock_safe();
            let is_me = username == s.my_username;
            let chosen = if is_me {
                s.my_display_name().to_string()
            } else {
                s.peer_display_names
                    .get(&username)
                    .cloned()
                    .unwrap_or_else(|| username.clone())
            };
            let alias = s
                .peer_records
                .iter()
                .find(|record| record.username == username)
                .and_then(|record| record.alias.clone());
            (chosen, alias, is_me || s.is_peer_online(&username), is_me)
        };
        let labels = (
            self.t(i18n::PROFIL),
            self.t(i18n::FERMER),
            self.t(i18n::NOM_DE_SESSION),
            self.t(i18n::ALIAS_CHEZ_VOUS),
            if online {
                self.t(i18n::EN_LIGNE)
            } else {
                self.t(i18n::HORS_LIGNE)
            },
            self.t(i18n::VOUS_3),
        );
        let (title, close, session_label, alias_label, presence, you) = labels;
        let mut open = true;
        super::dialog::Modal::new("profile_card", title, close, 320.0).show(ctx, &mut open, |ui| {
            ui.vertical_centered(|ui| {
                super::avatar::show_avatar(ui, texture.as_ref(), &chosen, 96.0);
                ui.add_space(8.0);
                let heading = if is_me {
                    format!("{chosen} ({you})")
                } else {
                    chosen.clone()
                };
                ui.label(egui::RichText::new(heading).heading().strong());
                ui.label(egui::RichText::new(presence).small().weak());
            });
            ui.add_space(10.0);
            egui::Grid::new("profile_card_names")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(session_label).weak());
                    ui.label(&username);
                    ui.end_row();
                    if let Some(alias) = &alias {
                        ui.label(egui::RichText::new(alias_label).weak());
                        ui.label(alias);
                        ui.end_row();
                    }
                });
        });
        if !open {
            self.modals.profile_card = None;
        }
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
