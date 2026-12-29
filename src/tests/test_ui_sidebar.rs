use super::*;

#[test]
fn badge_and_pin_never_overlap_whatever_the_scale() {
    for scale in [0.8_f32, 1.0, 1.6, 2.4] {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(220.0, 56.0 * scale));
        let badge = egui::vec2(30.0 * scale, 18.0 * scale);
        let layout = trailing_layout(rect, Some(badge), Some((16.0 * scale, true)));
        let (badge, pin) = (layout.badge.unwrap(), layout.pin.unwrap());
        assert!(
            rect.contains_rect(badge) && rect.contains_rect(pin),
            "échelle {scale}"
        );
        assert!(!badge.intersects(pin), "chevauchement à l'échelle {scale}");
        assert!(
            pin.right() < badge.left(),
            "épingle à gauche de la pastille"
        );
        assert!(layout.text_right < pin.left(), "texte avant l'épingle");
        assert!(
            (badge.center().y - rect.center().y).abs() < 0.01,
            "pastille centrée"
        );
        assert!(
            (pin.center().y - rect.center().y).abs() < 0.01,
            "épingle centrée"
        );
    }
}

#[test]
fn a_hidden_pin_leaves_its_room_to_the_text() {
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(220.0, 56.0));
    let hidden = trailing_layout(rect, None, Some((16.0, false)));
    let shown = trailing_layout(rect, None, Some((16.0, true)));
    assert!(hidden.text_right > shown.text_right);
    assert!(hidden.pin.is_some(), "zone de clic conservée");
}

#[test]
fn rows_grow_with_the_text_size() {
    let ctx = egui::Context::default();
    let mut heights = Vec::new();
    for size in [14.0, 40.0] {
        ctx.all_styles_mut(|style| {
            for style_name in [egui::TextStyle::Button, egui::TextStyle::Small] {
                if let Some(font) = style.text_styles.get_mut(&style_name) {
                    font.size = size;
                }
            }
        });
        let mut measured = (0.0, 0.0);
        let mut output = ctx.run_ui(egui::RawInput::default(), |root| {
            measured = (row_height(root, false), row_height(root, true));
        });
        // Rien n'est peint : les textures de polices préparées sont libérées explicitement.
        output.textures_delta.clear();
        heights.push(measured);
    }
    assert_eq!(
        heights[0].0, MIN_ROW_HEIGHT,
        "taille d'origine au réglage par défaut"
    );
    assert!(heights[1].0 > MIN_ROW_HEIGHT, "grandit avec le texte");
    assert!(heights[1].1 > heights[1].0, "le sous-titre ajoute sa ligne");
}
