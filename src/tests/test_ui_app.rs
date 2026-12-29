//! Rendu headless de l'arbre d'interface complet : détecte panique, identifiants
//! egui dupliqués et ordre de panneaux invalide sans ouvrir de fenêtre.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use eframe::egui;
use tokio::sync::mpsc;

use super::{i18n, AbcomApp, UiLanguage, UiRuntimeChannels};
use crate::app::AppState;
use crate::network::secure::TrustStore;

#[test]
fn application_png_contains_the_coral_brand_and_transparent_corners() {
    let rgba = image::load_from_memory(include_bytes!("../../assets/app_icon.png"))
        .unwrap()
        .to_rgba8();
    let icon = egui::IconData {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    };
    assert_eq!((icon.width, icon.height), (512, 512));
    assert_eq!(icon.rgba[3], 0);
    assert!(icon.rgba.as_chunks::<4>().0.contains(&[255, 138, 96, 255]));
    assert!(icon.rgba.as_chunks::<4>().0.contains(&[48, 40, 48, 255]));
}

#[test]
fn legacy_macos_dock_icon_has_its_own_optical_margins() {
    let icon = image::load_from_memory(include_bytes!(
        "../../assets/branding/png/abcom-dock-512.png"
    ))
    .unwrap()
    .to_rgba8();
    let ink: Vec<_> = icon
        .enumerate_pixels()
        .filter(|(_, _, p)| p[3] > 128)
        .collect();
    let left = ink.iter().map(|(x, _, _)| *x).min().unwrap();
    let right = ink.iter().map(|(x, _, _)| *x).max().unwrap();
    let top = ink.iter().map(|(_, y, _)| *y).min().unwrap();
    let bottom = ink.iter().map(|(_, y, _)| *y).max().unwrap();
    assert_eq!(icon.dimensions(), (512, 512));
    assert!((49..=51).contains(&left) && (460..=463).contains(&right));
    assert_eq!((left, right), (top, bottom));
    assert!(
        (410..=414).contains(&(right - left + 1)),
        "le fond ICNS ne doit pas remplir son canevas"
    );
}

fn test_app() -> AbcomApp {
    let dir = std::env::temp_dir().join(format!(
        "abcom-ui-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let state = Arc::new(Mutex::new(AppState::new_with_base("moi", &dir)));
    let (send_tx, _send_rx) = mpsc::channel(16);
    let (send_media_tx, _media_rx) = mpsc::channel(16);
    let (event_tx, event_rx) = mpsc::channel(16);
    let (_offer_tx, media_offer_rx) = mpsc::channel(16);
    AbcomApp::new(
        state,
        "aaaa:bbbb".to_string(),
        false,
        UiRuntimeChannels {
            event_rx,
            event_tx,
            send_tx,
            send_media_tx,
            media_offer_rx,
            trust: Arc::new(TrustStore::new(HashMap::new(), None)),
            runtime: None,
            update: None,
        },
    )
}

/// Peint `frames` frames de l'arbre complet, dans les deux thèmes.
fn render(app: &mut AbcomApp, frames: usize) {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        render_with_theme(app, frames, theme);
    }
}

fn render_with_theme(app: &mut AbcomApp, frames: usize, theme: egui::Theme) {
    let ctx = egui::Context::default();
    ctx.set_theme(theme);
    for _ in 0..frames {
        let mut output = ctx.run_ui(egui::RawInput::default(), |root| {
            app.show_sidebar_panel(root);
            let (emoji, gif) = app.show_input_bar(root);
            let ctx = root.ctx().clone();
            app.show_notification(&ctx);
            app.show_emoji_picker_window(&ctx, emoji);
            app.show_gif_picker_window(&ctx, gif);
            app.render_group_modal(&ctx);
            app.render_group_manage_modal(&ctx);
            app.show_central_panel(root);
            app.show_reaction_emoji_picker(&ctx);
            app.render_settings(&ctx);
            app.show_media_viewer(&ctx);
            app.show_search(&ctx);
        });
        // epaint panique si les deltas de textures d'une frame sont abandonnés.
        output.textures_delta.clear();
    }
}

#[test]
fn renders_the_whole_tree_without_panicking() {
    let mut app = test_app();
    render(&mut app, 3);
}

#[test]
fn renders_with_messages_and_a_selected_conversation() {
    let mut app = test_app();
    {
        let mut s = app.state.lock().unwrap();
        s.add_peer("alice".into(), "127.0.0.1:9000".parse().unwrap());
        s.add_message(crate::message::ChatMessage {
            from: "alice".into(),
            content: "**gras** et `code` :tada:".into(),
            timestamp: "12:00".into(),
            timestamp_epoch: Some(1),
            to_user: Some("moi".into()),
            media: None,
            reply_to: None,
            nonce: None,
        });
        s.selected_conversation = Some("alice".into());
    }
    render(&mut app, 3);
}

#[test]
fn survives_a_hide_and_restore_cycle() {
    let mut app = test_app();
    let ctx = egui::Context::default();
    render(&mut app, 1);
    // Libère textures et images du chargeur.
    app.hide_to_tray(&ctx);
    app.show_from_tray(&ctx);
    // Tout doit se reconstruire : un rendu qui panique ici signalerait qu'on a
    // libéré une ressource qu'egui croyait encore allouée.
    render(&mut app, 2);
}

#[test]
fn a_minimized_start_without_tray_keeps_the_window_visible() {
    let mut app = test_app();
    let ctx = egui::Context::default();
    app.tray = None;
    app.start_minimized = true;
    app.apply_start_minimized(&ctx);
    assert!(
        !app.window_hidden,
        "sans tray, la fenêtre ne doit jamais disparaître"
    );
    assert!(!app.start_minimized, "la demande ne s'applique qu'une fois");
}

#[test]
fn renders_every_modal_and_picker_open() {
    let mut app = test_app();
    app.modals.settings_open = true;
    app.modals.group_modal_open = true;
    app.modals.key_mismatch = Some(("alice".into(), vec![7u8; 32]));
    app.modals.rename_target = Some("alice".into());
    app.modals.participants_open = true;
    app.show_emoji_picker = true;
    app.gif_picker.show = true;
    app.last_notification = Some("coucou".into());
    app.search.open = true;
    app.search.query = "bureau".into();
    render(&mut app, 3);
}

/// Les onglets de Paramètres ne s'ouvraient dans aucun test : Crédits et
/// Licence n'étaient jamais peints, donc ni panique ni identifiant egui
/// dupliqué n'y auraient été détectés.
#[test]
fn renders_every_settings_tab() {
    use crate::ui::SettingsTab;

    let mut app = test_app();
    app.modals.settings_open = true;
    for tab in [
        SettingsTab::Profile,
        SettingsTab::General,
        SettingsTab::Appearance,
        SettingsTab::Storage,
        SettingsTab::Credits,
        SettingsTab::License,
    ] {
        app.modals.settings_tab = tab;
        render(&mut app, 2);
    }
}

/// `process_events` tient le verrou d'état pendant toute sa boucle : un
/// gestionnaire qui le reprend fige l'application entière, fenêtre comprise —
/// c'est arrivé sur le compte rendu de purge, l'utilisateur ne pouvait plus ni
/// fermer ni ouvrir quoi que ce soit.
///
/// `AbcomApp` n'est pas `Send` (le tray), donc pas de chien de garde sur un
/// autre thread : un interblocage se manifeste ici en ne rendant jamais la
/// main. Les assertions vérifient que l'événement a bien été traité.
#[test]
fn a_purge_report_is_handled_without_retaking_the_state_lock() {
    use crate::app::media::GcReport;
    use crate::message::AppEvent;

    let mut app = test_app();
    let report = |dry_run| {
        AppEvent::MediaPurged(GcReport {
            freed_bytes: 1024,
            freed_files: 2,
            dry_run,
        })
    };

    app.net.event_tx.try_send(report(true)).unwrap();
    app.process_events();
    assert_eq!(
        app.purge_preview.map(|r| r.freed_bytes),
        Some(1024),
        "une simulation doit alimenter l'aperçu"
    );
    assert!(!app.purge_preview_pending);

    app.net.event_tx.try_send(report(false)).unwrap();
    app.process_events();
    assert!(
        app.purge_preview.is_none(),
        "une purge réelle périme l'aperçu"
    );
    let notice = app.last_notification.expect("purge annoncée");
    assert!(notice.contains("1.0 ko"), "compte rendu chiffré : {notice}");
}

/// Le rattrapage d'accusés de lecture doit fonctionner sans changer de
/// conversation — c'est ce que `logic` déclenche au retour du focus — et ne
/// pas réémettre à chaque passage.
#[test]
fn read_receipts_are_swept_without_switching_conversation() {
    let mut app = test_app();
    let (send_tx, mut send_rx) = mpsc::channel(64);
    app.net.send_tx = send_tx;

    let conv = {
        let mut s = app.state.lock().unwrap();
        s.peers.push(crate::app::Peer {
            username: "alice".to_string(),
            addr: "127.0.0.1:9000".parse().unwrap(),
            last_seen: 0,
            online: true,
        });
        let group = s
            .create_group("equipe".to_string(), vec!["alice".to_string()])
            .expect("création du salon");
        let conv = AppState::group_conv_key(&group.id);
        // Message reçu pendant que la fenêtre n'avait pas le focus.
        s.add_message(crate::message::ChatMessage {
            from: "alice".to_string(),
            content: "coucou".to_string(),
            timestamp: "12:00".to_string(),
            timestamp_epoch: Some(1),
            to_user: Some(conv.clone()),
            media: None,
            reply_to: None,
            nonce: Some(1),
        });
        s.selected_conversation = Some(conv.clone());
        conv
    };

    app.send_read_receipts_for_conversation(Some(conv.clone()));
    assert!(
        send_rx.try_recv().is_ok(),
        "l'accusé doit partir sans quitter puis rouvrir le salon"
    );

    app.send_read_receipts_for_conversation(Some(conv));
    assert!(
        send_rx.try_recv().is_err(),
        "et ne pas être réémis au passage suivant"
    );
}

/// Entrée insère une nouvelle ligne, l'envoi passe par Cmd/Ctrl+Entrée. egui
/// active pourtant un bouton qui a le focus sur Entrée comme sur Espace : il
/// suffisait qu'un clic ait laissé le focus sur « Envoyer » — au retour d'un
/// sélecteur de fichiers, par exemple — pour que la touche envoie le message au
/// lieu d'aller à la ligne.
#[test]
fn enter_on_the_focused_send_button_goes_to_the_line_instead_of_sending() {
    let mut app = test_app();
    let (send_tx, mut send_rx) = mpsc::channel(16);
    app.net.send_tx = send_tx;
    {
        let mut s = app.state.lock().unwrap();
        s.add_peer("alice".into(), "127.0.0.1:9000".parse().unwrap());
        s.selected_conversation = Some("alice".into());
    }
    app.composer.text = "bonjour".to_string();
    app.composer.cursor_char = app.composer.text.chars().count();
    // Envoi par Ctrl/Cmd+Entrée : Entrée seule doit rester un retour à la ligne.
    app.composer.send_shortcut = crate::ui::composer::SendShortcut::CommandEnter;

    let ready = std::cell::Cell::new(false);
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(700.0, 340.0))
        .build_ui(move |root| {
            if !ready.get() {
                // Les familles grasse et italique ne sont liées qu'ici : sans
                // elles, le premier nom d'auteur peint fait paniquer epaint.
                crate::ui::appearance::apply(
                    root.ctx(),
                    crate::ui::themes::BuiltinTheme::Classic,
                    &Default::default(),
                );
                ready.set(true);
                return;
            }
            {
                let s = app.state.lock().unwrap();
                app.sidebar_cache.refresh(&s);
                app.chat_cache.refresh(
                    &s,
                    app.ui_language,
                    &app.emoji.map,
                    true,
                    &crate::ui::theme::ResolvedTheme::classic(),
                );
            }
            app.show_sidebar_panel(root);
            let _ = app.show_input_bar(root);
            app.show_central_panel(root);
        });
    for _ in 0..3 {
        harness.step();
    }

    use egui_kittest::kittest::Queryable as _;
    harness
        .get_by_label(i18n::ENVOYER.get(UiLanguage::French))
        .focus();
    harness.step();
    harness.key_press(egui::Key::Enter);
    harness.step();
    harness.step();
    assert!(
        send_rx.try_recv().is_err(),
        "Entrée seule sur le bouton focalisé doit aller à la ligne, pas envoyer"
    );

    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Enter);
    harness.step();
    harness.step();
    assert!(
        send_rx.try_recv().is_ok(),
        "Cmd+Entrée doit continuer d'envoyer, focus ou pas"
    );
}

/// Application partagée avec sa fenêtre kittest : l'arbre complet, dans l'ordre de `render_app`.
fn shared_window(
    app: AbcomApp,
) -> (
    std::rc::Rc<std::cell::RefCell<AbcomApp>>,
    egui_kittest::Harness<'static>,
) {
    let app = std::rc::Rc::new(std::cell::RefCell::new(app));
    let shared = app.clone();
    let ready = std::cell::Cell::new(false);
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .build_ui(move |root| {
            let app = &mut *shared.borrow_mut();
            let ctx = root.ctx().clone();
            if !ready.get() {
                crate::ui::appearance::apply(
                    &ctx,
                    crate::ui::themes::BuiltinTheme::Classic,
                    &Default::default(),
                );
                ready.set(true);
                return;
            }
            {
                let s = app.state.lock().unwrap();
                app.sidebar_cache.refresh(&s);
                app.chat_cache.refresh(
                    &s,
                    app.ui_language,
                    &app.emoji.map,
                    true,
                    &crate::ui::theme::ResolvedTheme::classic(),
                );
            }
            app.handle_shortcuts(&ctx);
            app.show_sidebar_panel(root);
            let (_, gif) = app.show_input_bar(root);
            app.show_gif_picker_window(&ctx, gif);
            app.render_group_modal(&ctx);
            app.render_group_manage_modal(&ctx);
            app.show_central_panel(root);
            app.render_settings(&ctx);
            app.show_media_viewer(&ctx);
            app.show_search(&ctx);
        });
    for _ in 0..3 {
        harness.step();
    }
    (app, harness)
}

/// Conversation privée ouverte, brouillon commencé, zone de saisie active.
fn app_with_active_draft() -> (AbcomApp, mpsc::Receiver<crate::message::NetworkSendRequest>) {
    let mut app = test_app();
    let (send_tx, send_rx) = mpsc::channel(16);
    app.net.send_tx = send_tx;
    {
        let mut s = app.state.lock().unwrap();
        s.add_peer("alice".into(), "127.0.0.1:9000".parse().unwrap());
        s.selected_conversation = Some("alice".into());
    }
    app.composer.text = "brouillon".to_string();
    app.composer.cursor_char = app.composer.text.chars().count();
    app.composer.has_focus = true;
    app.last_typing_broadcast = std::time::Instant::now() - std::time::Duration::from_secs(10);
    (app, send_rx)
}

/// Régression #153 : le nom d'un salon s'écrivait aussi dans la conversation derrière,
/// et la touche d'envoi pouvait faire partir le brouillon.
#[test]
fn typing_a_group_name_never_reaches_the_conversation_behind() {
    use egui_kittest::kittest::Queryable as _;

    let (app, mut send_rx) = app_with_active_draft();
    let (app, mut harness) = shared_window(app);
    app.borrow_mut().modals.group_modal_open = true;
    harness.step();
    harness.step();

    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .click();
    harness.step();
    harness.step();
    harness.event(egui::Event::Text("equipe".into()));
    harness.step();
    harness.event(egui::Event::Paste("-1".into()));
    harness.step();
    harness.key_press(egui::Key::Backspace);
    harness.step();
    assert_eq!(app.borrow().modals.group_name_input, "equipe-");
    assert_eq!(app.borrow().composer.text, "brouillon");

    for modifiers in [
        egui::Modifiers::NONE,
        egui::Modifiers::SHIFT,
        egui::Modifiers::COMMAND,
        egui::Modifiers::CTRL,
    ] {
        app.borrow_mut().modals.group_modal_open = true;
        harness.step();
        harness.key_press_modifiers(modifiers, egui::Key::Enter);
        harness.step();
    }
    assert!(
        send_rx.try_recv().is_err(),
        "ni message ni indicateur de frappe ne doit partir"
    );
    let drafts = app.borrow().composer.drafts.clone();
    let alice = Some("alice".to_string());
    let draft = drafts
        .get(&alice)
        .cloned()
        .unwrap_or_else(|| app.borrow().composer.text.clone());
    assert_eq!(draft, "brouillon", "le brouillon doit rester intact");
}

/// Même règle pour chaque boîte ouverte, même sans champ actif ; la frappe reprend à la fermeture.
#[test]
fn an_open_dialog_keeps_the_keyboard_and_closing_it_gives_it_back() {
    type Toggle = fn(&mut AbcomApp, bool);
    let dialogs: [(&str, Toggle); 8] = [
        ("salon", |app, on| app.modals.group_modal_open = on),
        ("paramètres", |app, on| app.modals.settings_open = on),
        ("recherche", |app, on| app.search.open = on),
        ("renommage", |app, on| {
            app.modals.rename_target = on.then(|| "alice".to_string())
        }),
        ("suppression", |app, on| {
            app.modals.delete_conversation_target = on.then(|| "alice".to_string())
        }),
        ("participants", |app, on| app.modals.participants_open = on),
        ("aperçu", |app, on| {
            app.media.viewer = on.then(|| "image.png".to_string())
        }),
        ("fiche", |app, on| {
            app.modals.profile_card = on.then(|| "alice".to_string())
        }),
    ];
    for (name, toggle) in dialogs {
        let (app, mut send_rx) = app_with_active_draft();
        let (app, mut harness) = shared_window(app);
        toggle(&mut app.borrow_mut(), true);
        // Dès la première image : la boîte n'a pas encore été dessinée.
        harness.event(egui::Event::Text("x".into()));
        harness.step();
        harness.event(egui::Event::Text("y".into()));
        harness.step();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Enter);
        harness.step();
        assert_eq!(app.borrow().composer.text, "brouillon", "boîte {name}");
        assert!(send_rx.try_recv().is_err(), "boîte {name}");

        toggle(&mut app.borrow_mut(), false);
        harness.step();
        harness.step();
        harness.event(egui::Event::Text("!".into()));
        harness.step();
        assert_eq!(app.borrow().composer.text, "brouillon!", "boîte {name}");
    }
}

/// Le panneau GIF laisse la conversation utilisable : seul son champ, s'il est actif, prend le clavier.
#[test]
fn a_focused_text_field_outside_a_dialog_keeps_the_keyboard() {
    let (mut app, mut send_rx) = app_with_active_draft();
    let texts = std::rc::Rc::new(std::cell::RefCell::new((String::new(), String::new())));
    let seen = texts.clone();
    let field = egui::Id::unique("champ-hors-boite");
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(700.0, 340.0))
        .build_ui(move |root| {
            let mut seen = seen.borrow_mut();
            let _ = app.show_input_bar(root);
            root.add(
                egui::TextEdit::singleline(&mut seen.0)
                    .id(field)
                    .hint_text("champ"),
            );
            seen.1 = app.composer.text.clone();
        });
    harness.step();
    harness.ctx.memory_mut(|m| m.request_focus(field));
    harness.step();
    harness.event(egui::Event::Text("chat".into()));
    harness.step();
    assert_eq!(*texts.borrow(), ("chat".into(), "brouillon".into()));
    assert!(send_rx.try_recv().is_err());

    harness.ctx.memory_mut(|m| m.surrender_focus(field));
    harness.step();
    harness.event(egui::Event::Text("!".into()));
    harness.step();
    assert_eq!(*texts.borrow(), ("chat".into(), "brouillon!".into()));
}

/// En mode Maj+Entrée, Ctrl/Cmd+Entrée va à la ligne : le repli clavier ne doit pas envoyer.
#[test]
fn command_enter_does_not_send_when_shift_enter_is_the_send_shortcut() {
    let mut app = test_app();
    let (send_tx, mut send_rx) = mpsc::channel(16);
    app.net.send_tx = send_tx;
    {
        let mut s = app.state.lock().unwrap();
        s.add_peer("alice".into(), "127.0.0.1:9000".parse().unwrap());
        s.selected_conversation = Some("alice".into());
    }
    app.composer.text = "bonjour".to_string();
    app.composer.cursor_char = app.composer.text.chars().count();
    app.composer.has_focus = true;
    app.composer.send_shortcut = crate::ui::composer::SendShortcut::ShiftEnter;

    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(700.0, 340.0))
        .build_ui(move |root| {
            let _ = app.show_input_bar(root);
        });
    harness.step();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Enter);
    harness.step();
    harness.step();
    assert!(
        send_rx.try_recv().is_err(),
        "Ctrl/Cmd+Entrée ne doit pas envoyer"
    );

    harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Enter);
    harness.step();
    harness.step();
    assert!(send_rx.try_recv().is_ok(), "Maj+Entrée doit envoyer");
}

/// Rend `frames` images dans une fenêtre de `size` points à la densité `ppp`,
/// avec les Paramètres ouverts, et renvoie le rectangle de leur boîte modale.
fn settings_rect_in_window(
    app: &mut AbcomApp,
    size: egui::Vec2,
    ppp: f32,
    frames: usize,
) -> Option<egui::Rect> {
    let ctx = egui::Context::default();
    ctx.set_pixels_per_point(ppp);
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        ..Default::default()
    };
    for _ in 0..frames {
        let mut output = ctx.run_ui(raw.clone(), |root| {
            app.show_sidebar_panel(root);
            app.show_central_panel(root);
            let ctx = root.ctx().clone();
            app.render_settings(&ctx);
        });
        output.textures_delta.clear();
    }
    ctx.memory(|m| m.area_rect(egui::Id::unique("settings_modal")))
}

/// La fenêtre des Paramètres faisait 640 × 480 quelle que soit la fenêtre : dans
/// la plus petite permise (560 × 360), elle en sortait de partout.
#[test]
fn settings_window_fits_in_every_window_size_and_tab() {
    use crate::ui::SettingsTab;

    let mut app = test_app();
    app.modals.settings_open = true;
    for (width, height) in [(560.0, 360.0), (860.0, 600.0), (1440.0, 900.0)] {
        for ppp in [1.0, 2.0] {
            for tab in [
                SettingsTab::Profile,
                SettingsTab::General,
                SettingsTab::Notifications,
                SettingsTab::Appearance,
                SettingsTab::Storage,
                SettingsTab::Credits,
                SettingsTab::License,
            ] {
                app.modals.settings_tab = tab;
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height));
                let rect = settings_rect_in_window(&mut app, screen.size(), ppp, 3)
                    .unwrap_or_else(|| panic!("Paramètres absents ({width}×{height})"));
                assert!(
                    screen.contains_rect(rect),
                    "Paramètres {rect:?} hors de la fenêtre {screen:?} (onglet {}, ppp {ppp})",
                    match tab {
                        SettingsTab::Profile => "Profil",
                        SettingsTab::General => "Général",
                        SettingsTab::Notifications => "Notifications",
                        SettingsTab::Appearance => "Apparence",
                        SettingsTab::Storage => "Stockage",
                        SettingsTab::Credits => "Crédits",
                        SettingsTab::License => "Licence",
                    }
                );
            }
        }
    }
}

#[test]
fn settings_window_keeps_its_size_on_a_large_screen() {
    let mut app = test_app();
    app.modals.settings_open = true;
    let rect = settings_rect_in_window(&mut app, egui::vec2(1440.0, 900.0), 1.0, 3)
        .expect("Paramètres ouverts");
    assert!(
        rect.width() >= 760.0 && rect.height() >= 560.0,
        "sur grand écran la fenêtre garde sa taille nominale : {rect:?}"
    );
}

/// Nom de salon le plus long permis : l'en-tête ne doit pas en chasser la croix.
const LONG_GROUP_NAME: &str = "salon-au-nom-interminable-pour-pousser-la-croix-ab";

/// Fenêtres à titre : identifiant de leur boîte, ouverture, et « est-elle encore ouverte ? ».
type TitledWindow = (&'static str, fn(&mut AbcomApp), fn(&AbcomApp) -> bool);

fn titled_windows() -> [TitledWindow; 7] {
    [
        (
            "settings_modal",
            |app| app.modals.settings_open = true,
            |app| app.modals.settings_open,
        ),
        (
            "group_create_modal",
            |app| app.modals.group_modal_open = true,
            |app| app.modals.group_modal_open,
        ),
        (
            "group_manage_modal",
            |app| {
                let id = app.state.lock().unwrap().groups[0].id.clone();
                app.modals.group_manage_target = Some(id);
            },
            |app| app.modals.group_manage_target.is_some(),
        ),
        (
            "participants_modal",
            |app| app.modals.participants_open = true,
            |app| app.modals.participants_open,
        ),
        (
            "rename_modal",
            |app| app.modals.rename_target = Some("alice".into()),
            |app| app.modals.rename_target.is_some(),
        ),
        (
            "delete_conversation_modal",
            |app| app.modals.delete_conversation_target = Some("alice".into()),
            |app| app.modals.delete_conversation_target.is_some(),
        ),
        (
            "media_viewer_modal",
            |app| app.media.viewer = Some("grande.png".into()),
            |app| app.media.viewer.is_some(),
        ),
    ]
}

/// Un pair, un salon au nom long et une grande image en cache.
fn app_with_something_to_show() -> AbcomApp {
    let app = test_app();
    {
        let mut s = app.state.lock().unwrap();
        s.add_peer("alice".into(), "127.0.0.1:9000".parse().unwrap());
        s.create_group(LONG_GROUP_NAME.into(), vec!["alice".into()])
            .expect("création du salon");
        let path = s.media_path("grande.png");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        image::RgbaImage::new(1600, 1200).save(path).unwrap();
    }
    app
}

fn modal_rect(ctx: &egui::Context, id: &str) -> egui::Rect {
    ctx.memory(|m| m.area_rect(egui::Id::unique(id)))
        .unwrap_or_else(|| panic!("boîte {id} absente"))
}

/// Issue #131 : une seule croix, au même endroit, dans chaque fenêtre à titre.
#[test]
fn every_titled_window_is_closed_by_the_same_cross() {
    use egui_kittest::kittest::Queryable as _;

    let mut offsets = Vec::new();
    for (id, open, is_open) in titled_windows() {
        let (app, mut harness) = shared_window(app_with_something_to_show());
        open(&mut app.borrow_mut());
        harness.step();
        harness.step();
        harness.step();

        let cross = harness
            .query_by_label("Fermer")
            .unwrap_or_else(|| panic!("{id} : pas de bouton « Fermer »"));
        let rect = cross.rect();
        assert_eq!(rect.size(), egui::vec2(22.0, 22.0), "{id}");
        offsets.push((
            id,
            modal_rect(&harness.ctx, id).right_top() - rect.right_top(),
        ));

        cross.click();
        harness.step();
        harness.step();
        assert!(!is_open(&app.borrow()), "{id} reste ouverte après la croix");
    }
    let (_, expected) = offsets[0];
    for (id, offset) in offsets {
        assert!(
            (offset - expected).length() < 0.5,
            "{id} : croix placée à {offset:?} du coin, {expected:?} ailleurs"
        );
    }
}

#[test]
fn every_titled_window_closes_with_escape_and_a_click_on_the_backdrop() {
    for (id, open, is_open) in titled_windows() {
        let (app, mut harness) = shared_window(app_with_something_to_show());
        open(&mut app.borrow_mut());
        harness.step();
        harness.step();
        harness.key_press(egui::Key::Escape);
        harness.step();
        harness.step();
        assert!(!is_open(&app.borrow()), "{id} : Échap");

        harness.step();
        open(&mut app.borrow_mut());
        harness.step();
        harness.step();
        harness.drag_at(egui::pos2(4.0, 4.0));
        harness.step();
        harness.drop_at(egui::pos2(4.0, 4.0));
        harness.step();
        harness.step();
        assert!(!is_open(&app.borrow()), "{id} : clic sur le fond");
    }
}

/// L'aperçu tient dans la plus petite fenêtre permise et libère sa texture en se fermant.
#[test]
fn the_image_viewer_fits_the_smallest_window_and_frees_its_texture() {
    use egui_kittest::kittest::Queryable as _;

    let (app, mut harness) = shared_window(app_with_something_to_show());
    harness.set_size(egui::vec2(560.0, 360.0));
    harness.step();
    app.borrow_mut().media.viewer = Some("grande.png".into());
    for _ in 0..4 {
        harness.step();
    }
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(560.0, 360.0));
    let rect = modal_rect(&harness.ctx, "media_viewer_modal");
    assert!(screen.contains_rect(rect), "aperçu {rect:?} hors fenêtre");
    assert!(app.borrow().media.viewer_texture.is_some());
    harness.get_by_label(i18n::TELECHARGER.get(UiLanguage::French));

    harness.get_by_label("Fermer").click();
    harness.step();
    harness.step();
    assert!(app.borrow().media.viewer_texture.is_none());
}

/// Les croix d'élément disent ce qu'elles retirent et partagent la taille compacte.
#[test]
fn item_crosses_are_compact_and_named_after_what_they_remove() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = app_with_something_to_show();
    app.composer.pending_attachments = vec!["rapport.pdf".into()];
    app.replying_to = Some(super::ReplyTarget {
        message_hash: 1,
        author: "alice".into(),
        content_snippet: "coucou".into(),
        media_thumb: None,
    });
    let (app, mut harness) = shared_window(app);
    let id = app.borrow().state.lock().unwrap().groups[0].id.clone();

    for label in ["Retirer la pièce jointe", "Annuler la réponse"] {
        let cross = harness.get_by_label(label);
        assert_eq!(cross.rect().size(), egui::vec2(16.0, 16.0), "{label}");
        cross.click();
        // Le panneau du bas change de hauteur : quelques images pour qu'il se pose.
        harness.run_steps(4);
    }
    assert!(app.borrow().composer.pending_attachments.is_empty());
    assert!(app.borrow().replying_to.is_none());

    app.borrow_mut().modals.group_manage_target = Some(id);
    harness.step();
    harness.step();
    let kick = harness.get_by_label("Exclure ce membre");
    assert_eq!(kick.rect().size(), egui::vec2(16.0, 16.0));
}

/// Ajouter ou retirer une ligne change la hauteur du composeur, puis celle de la barre de
/// saisie. Rendu comme dans l'application (contexte egui, passes réglées comme elle) : l'image
/// affichée après la frappe doit déjà être la définitive, sans saut ni débordement en bas.
#[test]
fn composer_height_change_shows_no_intermediate_frame() {
    let mut app = test_app();
    {
        let mut s = app.state.lock().unwrap();
        s.add_peer("alice".into(), "127.0.0.1:9000".parse().unwrap());
        s.selected_conversation = Some("alice".into());
    }
    app.composer.text = "bonjour".to_string();
    app.composer.cursor_char = app.composer.text.chars().count();
    app.composer.has_focus = true;

    let ctx = egui::Context::default();
    ctx.options_mut(crate::ui::configure_passes);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(700.0, 340.0));
    let mut frame = |events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |root| {
            crate::ui::appearance::apply(
                root.ctx(),
                crate::ui::themes::BuiltinTheme::Classic,
                &Default::default(),
            );
            let _ = app.show_input_bar(root);
        });
        output.textures_delta.clear();
        app.composer.panel_rect
    };
    for _ in 0..3 {
        frame(Vec::new());
    }
    let key = |key, modifiers| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    // Trois lignes ajoutées (Maj+Entrée), puis retirées (Retour arrière).
    let edits = [true, true, true, false, false, false];
    let mut heights = Vec::new();
    for (step, add_line) in edits.into_iter().enumerate() {
        let event = if add_line {
            key(egui::Key::Enter, egui::Modifiers::SHIFT)
        } else {
            key(egui::Key::Backspace, egui::Modifiers::NONE)
        };
        let shown = frame(vec![event]);
        assert!(
            shown.bottom() <= screen.bottom() + 0.5,
            "barre de saisie sous la fenêtre à l'étape {step} : {shown:?}"
        );
        let settled = frame(Vec::new());
        assert_eq!(settled, shown, "image intermédiaire à l'étape {step}");
        heights.push(shown.height());
    }
    assert!(heights[0] < heights[2], "la barre grandit avec les lignes");
    assert!(heights[5] < heights[3], "puis rétrécit");
}

/// Le bouton « Redémarrer pour mettre à jour » n'existe qu'avec une version installée en attente.
#[test]
fn restart_to_update_button_appears_only_when_a_version_is_ready() {
    use crate::update::{UpdateHandle, UpdateStatus};
    use egui_kittest::kittest::Queryable as _;

    let label = i18n::MAJ_BOUTON.get(UiLanguage::French);
    for (status, expected) in [
        (UpdateStatus::UpToDate, false),
        (
            UpdateStatus::Ready {
                version: "1.0.0-beta.5".into(),
                page: "https://github.com/abnd-corp/Abcom/releases/tag/v1.0.0-beta.5".into(),
            },
            true,
        ),
    ] {
        let mut app = test_app();
        app.update = Some(UpdateHandle::fixed(status));
        let ready = std::cell::Cell::new(false);
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 400.0))
            .build_ui(move |root| {
                if !ready.get() {
                    crate::ui::appearance::apply(
                        root.ctx(),
                        crate::ui::themes::BuiltinTheme::Classic,
                        &Default::default(),
                    );
                    ready.set(true);
                    return;
                }
                {
                    let s = app.state.lock().unwrap();
                    app.sidebar_cache.refresh(&s);
                    app.chat_cache.refresh(
                        &s,
                        app.ui_language,
                        &app.emoji.map,
                        true,
                        &crate::ui::theme::ResolvedTheme::classic(),
                    );
                }
                app.show_central_panel(root);
            });
        for _ in 0..3 {
            harness.step();
        }
        assert_eq!(harness.query_by_label(label).is_some(), expected, "{label}");
    }
}

/// Le fil n'affiche que le nom choisi ; un clic sur ce nom ouvre la fiche, qui montre aussi
/// le nom de session.
#[test]
fn clicking_an_author_opens_a_card_with_both_names() {
    use egui_kittest::kittest::Queryable as _;

    let mut app = test_app();
    {
        let mut s = app.state.lock().unwrap();
        s.add_peer("alice".into(), "127.0.0.1:9000".parse().unwrap());
        s.apply_profile(&crate::message::ProfileAnnounce {
            from: "alice".into(),
            display_name: "Alice Martin".into(),
        });
        s.selected_conversation = Some("alice".into());
        s.add_message(crate::message::ChatMessage {
            from: "alice".into(),
            content: "bonjour".into(),
            timestamp: "12:00".into(),
            timestamp_epoch: None,
            to_user: Some("moi".into()),
            media: None,
            reply_to: None,
            nonce: None,
        });
    }
    let ready = std::cell::Cell::new(false);
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(900.0, 500.0))
        .build_ui(move |root| {
            if !ready.get() {
                crate::ui::appearance::apply(
                    root.ctx(),
                    crate::ui::themes::BuiltinTheme::Classic,
                    &Default::default(),
                );
                ready.set(true);
                return;
            }
            {
                let s = app.state.lock().unwrap();
                app.sidebar_cache.refresh(&s);
                app.chat_cache.refresh(
                    &s,
                    app.ui_language,
                    &app.emoji.map,
                    true,
                    &crate::ui::theme::ResolvedTheme::classic(),
                );
            }
            app.show_central_panel(root);
        });
    for _ in 0..3 {
        harness.step();
    }
    assert!(
        harness.query_by_label("alice").is_none(),
        "le nom de session n'apparaît pas dans le fil ni l'en-tête"
    );
    let authors = harness.query_all_by_label("Alice Martin").count();
    assert!(
        authors >= 2,
        "titre de la conversation et auteur du message"
    );

    harness
        .query_all_by_label("Alice Martin")
        .last()
        .unwrap()
        .click();
    for _ in 0..3 {
        harness.step();
    }
    assert!(
        harness.query_by_label("alice").is_some(),
        "nom de session dans la fiche"
    );
    assert!(harness
        .query_by_label(i18n::PROFIL.get(UiLanguage::French))
        .is_some());
}
