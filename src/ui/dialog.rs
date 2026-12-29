//! Boîtes de dialogue modales.
//!
//! `egui::Window` n'empêche rien derrière elle : on pouvait écrire dans le
//! composeur, changer de conversation ou déclencher une action de la barre
//! latérale pendant que les réglages ou la création de salon étaient ouverts.
//! `egui::Modal` pose un fond qui assombrit l'application, avale les clics et
//! réserve le clavier à la boîte.

use eframe::egui;

use super::close_button::{close_button, CloseSize};

/// Marge laissée entre une boîte modale et le bord de la fenêtre, par axe.
const MODAL_MARGIN: f32 = 48.0;
/// Plancher de largeur et de hauteur : en deçà, la boîte n'est plus utilisable.
const MODAL_MIN_WIDTH: f32 = 240.0;
const MODAL_MIN_HEIGHT: f32 = 160.0;

/// Boîte modale centrée : bandeau de titre, croix de fermeture, puis le
/// contenu.
pub(crate) struct Modal<'a> {
    id: &'a str,
    title: &'a str,
    close_label: &'a str,
    width: f32,
    height: Option<f32>,
}

impl<'a> Modal<'a> {
    pub(crate) fn new(id: &'a str, title: &'a str, close_label: &'a str, width: f32) -> Self {
        Self {
            id,
            title,
            close_label,
            width,
            height: None,
        }
    }

    /// Fixe la hauteur totale. Sans elle, la boîte s'ajuste à son contenu — la
    /// borner évite qu'une zone de défilement `auto_shrink(false)` s'étire sur
    /// toute la fenêtre, faute de contrainte venant du parent.
    pub(crate) fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// Ne dessine rien et renvoie `None` quand `open` est faux. `open` retombe
    /// à faux sur la croix, un clic sur le fond ou Échap.
    pub(crate) fn show<R>(
        self,
        ctx: &egui::Context,
        open: &mut bool,
        content: impl FnOnce(&mut egui::Ui) -> R,
    ) -> Option<R> {
        if !*open {
            return None;
        }

        let Self {
            id,
            title,
            close_label,
            width,
            height,
        } = self;

        // Une boîte plus grande que la fenêtre déborderait : on la borne.
        let available = ctx.content_rect().size() - egui::vec2(MODAL_MARGIN, MODAL_MARGIN);
        let width = width.min(available.x).max(MODAL_MIN_WIDTH);
        let height = height.map(|h| h.min(available.y).max(MODAL_MIN_HEIGHT));

        let response = egui::Modal::new(egui::Id::unique(id)).show(ctx, |ui| {
            ui.set_min_width(width);
            ui.set_max_width(width);
            if let Some(height) = height {
                ui.set_min_height(height);
                ui.set_max_height(height);
            }

            let mut close = false;
            ui.horizontal(|ui| {
                // Sans hauteur minimale, la rangée est plus basse que la croix et la décentre.
                ui.set_min_height(CloseSize::Window.side());
                // La croix se place d'abord : un titre trop long se tronque sans la chasser.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = close_button(ui, close_label, CloseSize::Window).clicked();
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let title = egui::RichText::new(title).heading();
                        ui.add(egui::Label::new(title).truncate());
                    });
                });
            });
            ui.separator();
            ui.add_space(4.0);

            (content(ui), close)
        });

        // Échap est déjà consommé en amont par `close_topmost_overlay` ; il
        // reste le clic sur le fond. Évalué avant de sortir `inner`.
        let close = response.inner.1 || response.should_close();
        if close {
            *open = false;
        }
        Some(response.inner.0)
    }
}
