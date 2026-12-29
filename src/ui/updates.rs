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
        ui.vertical(|ui| {
            let version = self
                .t(i18n::MAJ_VERSION_MODELE)
                .replace("{version}", env!("CARGO_PKG_VERSION"));
            ui.label(version);
            let auto_label = self.t(i18n::MAJ_AUTO);
            let check_label = self.t(i18n::MAJ_RECHERCHER);
            let page_label = self.t(i18n::MAJ_PAGE);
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
            if let Some(page) = page {
                ui.hyperlink_to(page_label, page);
            }
        });
    }
}

#[cfg(test)]
#[path = "../tests/test_ui_updates.rs"]
mod tests;
