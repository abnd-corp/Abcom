use eframe::egui;
use egui_kittest::kittest::Queryable as _;

use super::{close_button, CloseSize};

#[test]
fn both_sizes_are_named_clickable_and_ask_for_the_hand_cursor() {
    for (size, side) in [(CloseSize::Window, 22.0), (CloseSize::Item, 16.0)] {
        let mut harness = egui_kittest::Harness::new_ui_state(
            move |ui, clicks: &mut u32| {
                if close_button(ui, "Fermer", size).clicked() {
                    *clicks += 1;
                }
            },
            0,
        );
        harness.run();
        let rect = harness.get_by_label("Fermer").rect();
        assert_eq!(rect.size(), egui::Vec2::splat(side), "{size:?}");

        harness.hover_at(rect.center());
        harness.step();
        harness.step();
        assert_eq!(
            harness.output().platform_output.cursor_icon,
            egui::CursorIcon::PointingHand
        );

        harness.get_by_label("Fermer").click();
        harness.run();
        assert_eq!(*harness.state(), 1, "{size:?}");
    }
}
