//! La croix de fermeture, unique pour les fenêtres et les éléments qu'on retire.

use eframe::egui;

/// Taille de la croix : le dessin est le même, seule l'échelle change.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CloseSize {
    /// En-tête d'une fenêtre.
    Window,
    /// Élément dans une liste ou une rangée : membre, pièce jointe, réponse.
    Item,
}

impl CloseSize {
    /// Côté de la zone cliquable.
    pub(crate) fn side(self) -> f32 {
        match self {
            Self::Window => 22.0,
            Self::Item => 16.0,
        }
    }

    /// Demi-largeur du dessin.
    fn arm(self) -> f32 {
        match self {
            Self::Window => 5.0,
            Self::Item => 3.5,
        }
    }
}

/// Croix peinte : le glyphe « ✕ » n'est pas rendu de façon fiable par les
/// polices embarquées. `label` sert d'infobulle et de libellé accessible.
pub(crate) fn close_button(ui: &mut egui::Ui, label: &str, size: CloseSize) -> egui::Response {
    let d = size.arm();
    let (rect, resp) = ui.allocate_exact_size(egui::Vec2::splat(size.side()), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let palette = crate::ui::theme::palette(ui);
        let color = if resp.hovered() {
            palette.danger
        } else {
            palette.text_muted
        };
        let stroke = egui::Stroke::new(1.8, color);
        let c = rect.center();
        let p = ui.painter();
        p.line_segment([c + egui::vec2(-d, -d), c + egui::vec2(d, d)], stroke);
        p.line_segment([c + egui::vec2(d, -d), c + egui::vec2(-d, d)], stroke);
    }
    // Bouton entièrement peint : sans ceci, il est invisible pour un lecteur
    // d'écran et introuvable pour les tests pilotés par AccessKit.
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    resp.on_hover_text(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
#[path = "../tests/test_ui_close_button.rs"]
mod tests;
