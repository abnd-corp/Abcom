use super::*;

#[cfg(feature = "tray")]
#[test]
fn macos_tray_and_unread_badge_remain_alpha_templates() {
    let (normal, badge) = tray_images(true, 36).unwrap();
    assert_eq!(normal.dimensions(), badge.dimensions());
    assert_eq!(normal.dimensions(), (36, 36));
    for icon in [&normal, &badge] {
        assert!(icon.pixels().any(|p| p[3] > 0));
        assert!(icon.pixels().any(|p| p[3] == 0));
        assert!(icon.pixels().all(|p| p[3] == 0 || p.0[..3] == [0, 0, 0]));
    }
    assert_ne!(
        normal, badge,
        "les non-lus doivent rester identifiables en mode template"
    );
}

#[cfg(feature = "tray")]
#[test]
fn desktop_tray_uses_colour_artwork_and_a_visible_unread_badge() {
    let (normal, badge) = tray_images(false, 64).unwrap();
    assert_eq!(normal.dimensions(), (64, 64));
    assert!(normal.pixels().any(|p| p.0 == [255, 138, 96, 255]));
    assert!(normal.pixels().any(|p| p.0 == [48, 40, 48, 255]));
    assert_ne!(normal, badge);
    assert_eq!(normal.dimensions(), badge.dimensions());
}

#[cfg(feature = "tray")]
#[test]
fn macos_tray_preserves_its_canvas_and_retina_ink_bounds() {
    let (normal, _) = tray_images(true, 36).unwrap();
    let ink: Vec<_> = normal
        .enumerate_pixels()
        .filter(|(_, _, p)| p[3] > 128)
        .collect();
    let top = ink.iter().map(|(_, y, _)| *y).min().unwrap();
    let bottom = ink.iter().map(|(_, y, _)| *y).max().unwrap();
    assert!(
        top >= 5 && bottom <= 30,
        "le symbole doit conserver ses marges dans le canevas Retina"
    );
    assert!(bottom - top < 26, "l'encre doit tenir dans 13 points à 2×");
}

#[cfg(feature = "tray")]
#[test]
fn colour_tray_and_badge_fit_the_requested_system_pixels() {
    for size in [16, 20, 24, 32, 40, 48, 64] {
        let (normal, badge) = tray_images(false, size).unwrap();
        assert_eq!(normal.dimensions(), (size, size));
        assert_eq!(normal.dimensions(), badge.dimensions());
        assert_ne!(normal, badge, "badge non lu à {size} px");
        assert!(normal.pixels().any(|p| p[3] > 0));
        assert!(normal.pixels().any(|p| p[3] == 0));
    }
}

#[cfg(feature = "tray")]
fn ids() -> (MenuId, MenuId, MenuId) {
    (
        MenuId::new("ouvrir"),
        MenuId::new("quitter"),
        MenuId::new("mettre-a-jour"),
    )
}

#[cfg(feature = "tray")]
#[test]
fn menu_actions_are_routed_by_id() {
    let (open, quit, update) = ids();
    let menu = MenuIds {
        open: &open,
        quit: &quit,
        update: &update,
    };
    assert_eq!(
        action_for(RawEvent::Menu(open.clone()), &menu),
        Some(TrayAction::Open)
    );
    assert_eq!(
        action_for(RawEvent::Menu(quit.clone()), &menu),
        Some(TrayAction::Quit)
    );
    assert_eq!(
        action_for(RawEvent::Menu(update.clone()), &menu),
        Some(TrayAction::RestartToUpdate)
    );
}

#[cfg(feature = "tray")]
#[test]
fn unrelated_menu_events_are_ignored() {
    let (open, quit, update) = ids();
    let menu = MenuIds {
        open: &open,
        quit: &quit,
        update: &update,
    };
    assert_eq!(
        action_for(RawEvent::Menu(MenuId::new("autre")), &menu),
        None
    );
}

#[cfg(feature = "tray")]
#[test]
fn icon_activation_opens_the_window() {
    let (open, quit, update) = ids();
    let menu = MenuIds {
        open: &open,
        quit: &quit,
        update: &update,
    };
    assert_eq!(action_for(RawEvent::Click, &menu), Some(TrayAction::Open));
}

#[cfg(not(feature = "tray"))]
#[test]
fn disabled_tray_has_no_actions_and_no_icon() {
    assert!(Tray::new("Ouvrir", "Quitter").is_none());
    let mut tray = Tray;
    tray.set_unread(true);
    assert!(tray.poll().is_empty());
}

#[cfg(all(feature = "tray", target_os = "linux"))]
#[test]
#[ignore = "requires a private D-Bus session; run by Linux CI"]
fn ksni_creates_menu_and_updates_badge_without_gtk() {
    assert!(std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some());
    let mut tray = Tray::new("Ouvrir", "Quitter").expect("KSNI sur le bus de test");
    assert_ne!(tray.open_id, tray.quit_id);
    tray.set_unread(true);
    assert!(tray.badge_shown);
    tray.set_unread(false);
    assert!(!tray.badge_shown);
}

#[cfg(feature = "tray")]
#[test]
fn unread_badges_are_red_and_large_enough_to_see() {
    let red = |image: &image::RgbaImage| {
        image
            .pixels()
            .filter(|p| p.0 == [BADGE_RED[0], BADGE_RED[1], BADGE_RED[2], 255])
            .count()
    };
    // Barre des menus macOS : logo de la couleur du texte de la barre, pastille rouge.
    for dark in [true, false] {
        let image = macos_unread_image(dark).unwrap();
        assert_eq!(image.dimensions(), (36, 36));
        let ink = if dark { 255 } else { 0 };
        assert!(image
            .pixels()
            .any(|p| p[3] == 255 && p.0[..3] == [ink, ink, ink]));
        // Disque d'environ 15 px de diamètre sur 36 (42 % de la largeur), contre 4 px avant.
        assert!(red(&image) > 36 * 36 / 10, "pastille macOS trop petite");
    }
    for size in [16, 32, 64] {
        let (_, badge) = tray_images(false, size).unwrap();
        assert!(
            red(&badge) * 10 > (size * size) as usize,
            "pastille à {size} px"
        );
    }
}
