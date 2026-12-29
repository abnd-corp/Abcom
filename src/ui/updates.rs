//! Interface de la mise à jour automatique : réglage, recherche manuelle et état.

use eframe::egui;

use super::{i18n, AbcomApp, UiLanguage};
use crate::update::{ManualReason, UpdateStatus};
use crate::util::MutexExt;

/// Préférence « Mettre à jour automatiquement », active par défaut.
pub const UPDATE_AUTO_PREF: &str = "update_auto";

/// Phrase d'état ; `None` pour la page de la release quand elle n'a pas lieu d'être.
pub(crate) fn status_text(
    status: &UpdateStatus,
    enabled: bool,
    language: UiLanguage,
) -> (String, Option<String>) {
    let t = |entry: i18n::Entry| entry.get(language);
    match status {
        UpdateStatus::Idle if !enabled => (t(i18n::MAJ_ETAT_COUPEES).to_string(), None),
        UpdateStatus::Idle => (t(i18n::MAJ_ETAT_ATTENTE).to_string(), None),
        UpdateStatus::Checking => (t(i18n::MAJ_ETAT_RECHERCHE).to_string(), None),
        UpdateStatus::UpToDate => (t(i18n::MAJ_ETAT_A_JOUR).to_string(), None),
        UpdateStatus::Downloading { version, percent } => (
            t(i18n::MAJ_ETAT_TELECHARGEMENT_MODELE)
                .replace("{version}", version)
                .replace("{pourcent}", &percent.to_string()),
            None,
        ),
        UpdateStatus::Ready { version, page, .. } => (
            t(i18n::MAJ_ETAT_PRETE_MODELE).replace("{version}", version),
            Some(page.clone()),
        ),
        UpdateStatus::Manual {
            version,
            page,
            reason,
        } => {
            let advice = match reason {
                ManualReason::Flatpak => t(i18n::MAJ_RAISON_FLATPAK).to_string(),
                ManualReason::Nix => t(i18n::MAJ_RAISON_NIX).to_string(),
                ManualReason::MacNotInApplications => t(i18n::MAJ_RAISON_MAC).to_string(),
                ManualReason::ReadOnlyLocation => t(i18n::MAJ_RAISON_DOSSIER).to_string(),
                ManualReason::Packaged(explanation) => explanation.clone(),
                ManualReason::Unknown => t(i18n::MAJ_RAISON_INCONNUE).to_string(),
            };
            let available = t(i18n::MAJ_ETAT_MANUELLE_MODELE).replace("{version}", version);
            (format!("{available} {advice}"), Some(page.clone()))
        }
        UpdateStatus::Failed(error) => (
            t(i18n::MAJ_ETAT_ECHEC_MODELE).replace("{erreur}", error),
            None,
        ),
    }
}

impl AbcomApp {
    /// Rubrique « Mises à jour » de Paramètres → Général.
    pub(crate) fn render_updates_settings(&mut self, ui: &mut egui::Ui) {
        let mut restart = false;
        ui.vertical(|ui| {
            let version = self
                .t(i18n::MAJ_VERSION_MODELE)
                .replace("{version}", crate::update::source::version());
            ui.label(version);
            let auto_label = self.t(i18n::MAJ_AUTO);
            let check_label = self.t(i18n::MAJ_RECHERCHER);
            let page_label = self.t(i18n::MAJ_PAGE);
            let restart_label = self.t(i18n::MAJ_REDEMARRER);
            let Some(update) = &self.update else {
                ui.label(egui::RichText::new(self.t(i18n::MAJ_DEV)).small().weak());
                return;
            };
            let status = update.status();
            if ui.checkbox(&mut self.update_auto, auto_label).changed() {
                update.set_enabled(self.update_auto);
                let value = if self.update_auto { "1" } else { "0" };
                self.state.lock_safe().set_pref(UPDATE_AUTO_PREF, value);
            }
            let busy = matches!(
                status,
                UpdateStatus::Checking | UpdateStatus::Downloading { .. }
            );
            if ui
                .add_enabled(!busy, egui::Button::new(check_label))
                .clicked()
            {
                update.check_now();
            }
            let (text, page) = status_text(&status, self.update_auto, self.ui_language);
            ui.label(egui::RichText::new(text).small().weak());
            if matches!(status, UpdateStatus::Ready { .. }) && ui.button(restart_label).clicked() {
                restart = true;
            }
            if let Some(page) = page {
                ui.hyperlink_to(page_label, page);
            }
        });
        if restart {
            self.restart_to_update(ui.ctx());
        }
    }
}

impl AbcomApp {
    /// Version installée qu'un redémarrage ouvrirait, pour l'en-tête et le menu du tray.
    pub(crate) fn update_ready_version(&self) -> Option<String> {
        match self.update.as_ref()?.status() {
            UpdateStatus::Ready { version, .. } => Some(version),
            _ => None,
        }
    }

    /// Bouton discret à droite de l'en-tête, comme celui de Zed, seulement quand une version
    /// attend un redémarrage. Placé sans déplacer le titre centré ; vrai au clic.
    pub(crate) fn update_header_button(&self, ui: &mut egui::Ui, header: egui::Rect) -> bool {
        let Some(version) = self.update_ready_version() else {
            return false;
        };
        let accent = super::theme::palette(ui).accent;
        let button = egui::Button::new(
            egui::RichText::new(self.t(i18n::MAJ_BOUTON))
                .small()
                .color(accent),
        )
        .fill(egui::Color32::TRANSPARENT)
        .stroke(egui::Stroke::new(1.0, accent))
        .corner_radius(10.0);
        let size = egui::vec2(ui.spacing().interact_size.x * 3.6, 22.0);
        let rect = egui::Rect::from_min_size(
            egui::pos2(header.right() - size.x, header.center().y - size.y / 2.0),
            size,
        );
        let tooltip = self
            .t(i18n::MAJ_BOUTON_AIDE_MODELE)
            .replace("{version}", &version);
        ui.put(rect, button)
            .on_hover_text(tooltip)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    }

    /// Après quelques secondes de fonctionnement, une version tout juste installée est confirmée.
    /// Banc d'essai automatique : redémarre dès qu'une version est prête, une seule fois.
    pub(crate) fn auto_restart_for_tests(&mut self, ctx: &egui::Context) {
        if crate::update::source::auto_restart()
            && !self.really_quit
            && self.update_ready_version().is_some()
        {
            self.restart_to_update(ctx);
        }
    }

    pub(crate) fn confirm_update_health(&mut self, ctx: &egui::Context) {
        let Some(due) = self.update_health_due else {
            return;
        };
        let now = std::time::Instant::now();
        if now < due {
            ctx.request_repaint_after(due - now);
            return;
        }
        self.update_health_due = None;
        let data_dir = crate::config::data_dir();
        if let Some(version) = crate::update::apply::take_rollback_notice(&data_dir) {
            let text = self
                .t(i18n::MAJ_ANNULEE_MODELE)
                .replace("{version}", &version.to_string());
            self.notify(&text);
        }
        if let Some(version) = crate::update::apply::report_healthy(&data_dir) {
            let text = self
                .t(i18n::MAJ_FAITE_MODELE)
                .replace("{version}", &version.to_string());
            self.notify(&text);
        }
    }

    /// « Redémarrer pour mettre à jour » : l'ancienne version supervise le lancement de la
    /// nouvelle, puis l'application se ferme normalement (base enregistrée, ports libérés).
    pub(crate) fn restart_to_update(&mut self, ctx: &egui::Context) {
        let args = relaunch_args(std::env::args().skip(1), self.window_hidden);
        match crate::update::apply::restart(&crate::config::data_dir(), &args) {
            Ok(()) => {
                tracing::info!("arrêt : redémarrage pour mise à jour");
                self.really_quit = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(error) => {
                tracing::warn!(%error, "redémarrage pour mise à jour impossible");
                let message = self
                    .t(i18n::MAJ_ETAT_ECHEC_MODELE)
                    .replace("{erreur}", &error);
                self.notify(&message);
            }
        }
    }
}

/// Arguments de la nouvelle version : ceux du lancement, avec `--minimized` seulement si la
/// fenêtre est repliée au moment du redémarrage.
pub(crate) fn relaunch_args(args: impl Iterator<Item = String>, hidden: bool) -> Vec<String> {
    let flag = crate::platform::autostart::START_MINIMIZED_FLAG;
    let mut kept: Vec<String> = args.filter(|arg| arg != flag).collect();
    if hidden {
        kept.push(flag.to_string());
    }
    kept
}

#[cfg(test)]
#[path = "../tests/test_ui_updates.rs"]
mod tests;
