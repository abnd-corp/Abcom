use super::*;
use std::collections::HashMap;

fn emoji_index() -> (HashMap<String, String>, Vec<String>) {
    let mut alias_to_char = HashMap::new();
    alias_to_char.insert("joy".to_string(), "😂".to_string());
    alias_to_char.insert("joy_cat".to_string(), "😹".to_string());
    alias_to_char.insert("smile".to_string(), "😊".to_string());
    let aliases = vec![
        "joy".to_string(),
        "joy_cat".to_string(),
        "smile".to_string(),
    ];
    (alias_to_char, aliases)
}

const SHIFT: egui::Modifiers = egui::Modifiers {
    shift: true,
    alt: false,
    ctrl: false,
    mac_cmd: false,
    command: false,
};

#[test]
fn enter_with_shortcode_menu_accepts_selection_instead_of_submit() {
    assert_eq!(
        enter_key_action(SendShortcut::CommandEnter, true, egui::Modifiers::NONE),
        EnterKeyAction::AcceptShortcode
    );
}

#[test]
fn plain_enter_inserts_newline() {
    assert_eq!(
        enter_key_action(SendShortcut::CommandEnter, false, egui::Modifiers::NONE),
        EnterKeyAction::InsertNewline
    );
}

#[test]
fn shift_enter_inserts_newline_even_when_shortcode_menu_is_open() {
    assert_eq!(
        enter_key_action(SendShortcut::CommandEnter, true, SHIFT),
        EnterKeyAction::InsertNewline
    );
}

#[test]
fn command_or_ctrl_enter_submits_message() {
    assert_eq!(
        enter_key_action(SendShortcut::CommandEnter, false, egui::Modifiers::COMMAND),
        EnterKeyAction::Submit
    );
    assert_eq!(
        enter_key_action(SendShortcut::CommandEnter, false, egui::Modifiers::CTRL),
        EnterKeyAction::Submit
    );
    // Même menu ouvert : l'envoi explicite garde la priorité.
    assert_eq!(
        enter_key_action(SendShortcut::CommandEnter, true, egui::Modifiers::COMMAND),
        EnterKeyAction::Submit
    );
}

#[test]
fn enter_shortcut_sends_on_enter_and_keeps_shift_enter_for_new_lines() {
    let enter = SendShortcut::Enter;
    assert_eq!(
        enter_key_action(enter, false, egui::Modifiers::NONE),
        EnterKeyAction::Submit
    );
    assert_eq!(
        enter_key_action(enter, false, egui::Modifiers::COMMAND),
        EnterKeyAction::Submit
    );
    assert_eq!(
        enter_key_action(enter, false, SHIFT),
        EnterKeyAction::InsertNewline
    );
    // Le menu de shortcodes garde la priorité sur Entrée seule.
    assert_eq!(
        enter_key_action(enter, true, egui::Modifiers::NONE),
        EnterKeyAction::AcceptShortcode
    );
}

#[test]
fn shift_enter_shortcut_sends_only_on_shift_enter() {
    let shift = SendShortcut::ShiftEnter;
    assert_eq!(
        enter_key_action(shift, false, SHIFT),
        EnterKeyAction::Submit
    );
    assert_eq!(enter_key_action(shift, true, SHIFT), EnterKeyAction::Submit);
    assert_eq!(
        enter_key_action(shift, false, egui::Modifiers::NONE),
        EnterKeyAction::InsertNewline
    );
    assert_eq!(
        enter_key_action(shift, false, egui::Modifiers::COMMAND),
        EnterKeyAction::InsertNewline
    );
}

#[test]
fn send_shortcut_round_trips_through_its_preference_and_defaults_to_enter() {
    for shortcut in SendShortcut::ALL {
        assert_eq!(
            SendShortcut::from_pref(Some(shortcut.pref_value())),
            shortcut
        );
    }
    assert_eq!(SendShortcut::from_pref(None), SendShortcut::Enter);
    assert_eq!(
        SendShortcut::from_pref(Some("inconnu")),
        SendShortcut::Enter
    );
}

#[test]
fn send_shortcut_labels_follow_the_language_and_the_system_command_key() {
    use crate::ui::UiLanguage;
    assert_eq!(SendShortcut::Enter.label(UiLanguage::French), "Entrée");
    assert_eq!(
        SendShortcut::ShiftEnter.label(UiLanguage::English),
        "Shift + Enter"
    );
    let command = if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    };
    assert_eq!(
        SendShortcut::CommandEnter.label(UiLanguage::French),
        format!("{command} + Entrée")
    );
}

#[test]
fn plain_enter_submits_with_the_default_shortcut_in_a_real_frame() {
    let mut input = "hello".to_string();
    let mut cursor = input.chars().count();

    let (submitted, _) = run_composer_session(
        &mut input,
        &mut cursor,
        vec![vec![key_event(egui::Key::Enter, egui::Modifiers::NONE)]],
        false,
        SendShortcut::Enter,
    );

    assert!(submitted);
    assert_eq!(input, "hello");
}

#[test]
fn accept_selected_shortcode_replaces_query_for_enter_without_adding_space() {
    let (alias_to_char, aliases) = emoji_index();
    let mut input = "hello :jo".to_string();
    let mut cursor = input.chars().count();

    let accepted = accept_selected_shortcode(&mut input, &mut cursor, &alias_to_char, &aliases, 0);

    assert!(accepted);
    assert_eq!(input, "hello 😂");
    assert_eq!(cursor, input.chars().count());
}

#[test]
fn regular_space_does_not_accept_shortcode() {
    let (alias_to_char, aliases) = emoji_index();
    let mut input = "hello :jo".to_string();
    let mut cursor = input.chars().count();

    insert_text_at_cursor(&mut input, &mut cursor, " ");

    assert_eq!(input, "hello :jo ");
    assert_eq!(cursor, input.chars().count());
    let suggestions = crate::ui::emoji_picker::shortcode_suggestions(
        &input,
        cursor,
        &alias_to_char,
        &aliases,
        10,
    );
    assert!(suggestions.is_empty());
}

/// Pilote `custom_composer_input` dans un contexte egui headless : injecte des
/// événements clavier et rend plusieurs frames comme le ferait l'application.
fn run_composer_frames(
    input: &mut String,
    cursor: &mut usize,
    frames: Vec<Vec<egui::Event>>,
) -> bool {
    run_composer_session(input, cursor, frames, false, SendShortcut::CommandEnter).0
}

/// Variante exposant le menu de shortcodes et le défilement final.
fn run_composer_session(
    input: &mut String,
    cursor: &mut usize,
    frames: Vec<Vec<egui::Event>>,
    shortcode_menu_open: bool,
    send_shortcut: SendShortcut,
) -> (bool, f32) {
    let ctx = egui::Context::default();
    let mut has_focus = true;
    let mut scroll = 0.0f32;
    let mut anchor = None;
    let emoji_map = HashMap::new();
    let textures = crate::ui::EmojiTextures::default();
    let (alias_to_char, aliases) = emoji_index();
    let mut submitted = false;

    for events in frames {
        let raw = egui::RawInput {
            events,
            ..Default::default()
        };
        // epaint 0.36 panique si les deltas de textures d'une frame sont
        // abandonnés : ici on ne peint rien, on les libère explicitement.
        let mut output = ctx.run_ui(raw, |root| {
            egui::CentralPanel::default().show(root, |ui| {
                let (_, submit, _, _) = custom_composer_input(
                    ui,
                    input,
                    cursor,
                    &mut has_focus,
                    &mut scroll,
                    &emoji_map,
                    &textures,
                    &alias_to_char,
                    &aliases,
                    shortcode_menu_open,
                    0,
                    300.0,
                    &mut anchor,
                    "",
                    send_shortcut,
                    false,
                );
                submitted |= submit;
            });
        });
        output.textures_delta.clear();
    }
    (submitted, scroll)
}

fn key_event(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

#[test]
fn shift_enter_inserts_newline_and_next_frame_renders_without_panic() {
    let mut input = "hello".to_string();
    let mut cursor = input.chars().count();

    let submitted = run_composer_frames(
        &mut input,
        &mut cursor,
        vec![vec![key_event(egui::Key::Enter, SHIFT)], vec![], vec![]],
    );

    assert!(!submitted);
    assert_eq!(input, "hello\n");
    assert_eq!(cursor, input.chars().count());
}

#[test]
fn plain_enter_inserts_newline_instead_of_submitting() {
    let mut input = "hello".to_string();
    let mut cursor = input.chars().count();

    let submitted = run_composer_frames(
        &mut input,
        &mut cursor,
        vec![
            vec![key_event(egui::Key::Enter, egui::Modifiers::NONE)],
            vec![],
        ],
    );

    assert!(!submitted);
    assert_eq!(input, "hello\n");
}

#[test]
fn command_enter_submits_without_touching_text() {
    let mut input = "hello".to_string();
    let mut cursor = input.chars().count();

    let submitted = run_composer_frames(
        &mut input,
        &mut cursor,
        vec![vec![key_event(egui::Key::Enter, egui::Modifiers::COMMAND)]],
    );

    assert!(submitted);
    assert_eq!(input, "hello");
}

/// Régression : saisie et création de sélection dans la MÊME frame (rafale
/// clavier, répétition avec Maj). Les positions de caractères étaient
/// calculées avant le traitement des événements et la peinture de la
/// sélection lisait des points périmés → « index out of bounds: the len is 1
/// but the index is 1 » (abort en release).
#[test]
fn same_frame_typing_and_selection_does_not_panic() {
    let mut input = String::new();
    let mut cursor = 0usize;

    run_composer_frames(
        &mut input,
        &mut cursor,
        vec![
            vec![
                egui::Event::Text("a".to_string()),
                key_event(egui::Key::ArrowLeft, SHIFT),
            ],
            vec![],
        ],
    );

    assert_eq!(input, "a");
    assert_eq!(cursor, 0);
}

#[test]
fn alt_backspace_deletes_previous_word() {
    let mut input = "hello world".to_string();
    let mut cursor = input.chars().count();
    let alt = egui::Modifiers {
        alt: true,
        ..egui::Modifiers::NONE
    };

    run_composer_frames(
        &mut input,
        &mut cursor,
        vec![vec![key_event(egui::Key::Backspace, alt)]],
    );

    assert_eq!(input, "hello ");
    assert_eq!(cursor, 6);
}

#[test]
fn mac_cmd_backspace_deletes_to_line_start() {
    let mut input = "salut\nles amis".to_string();
    let mut cursor = input.chars().count();
    let cmd = egui::Modifiers {
        mac_cmd: true,
        command: true,
        ..egui::Modifiers::NONE
    };

    run_composer_frames(
        &mut input,
        &mut cursor,
        vec![vec![key_event(egui::Key::Backspace, cmd)]],
    );

    assert_eq!(input, "salut\n");
}

#[test]
fn ctrl_delete_removes_next_word() {
    let mut input = "hello world".to_string();
    let mut cursor = 0usize;
    let ctrl = egui::Modifiers {
        ctrl: true,
        command: true,
        ..egui::Modifiers::NONE
    };

    run_composer_frames(
        &mut input,
        &mut cursor,
        vec![vec![key_event(egui::Key::Delete, ctrl)]],
    );

    assert_eq!(input, " world");
    assert_eq!(cursor, 0);
}

#[test]
fn word_and_line_navigation_moves_cursor() {
    let alt = egui::Modifiers {
        alt: true,
        ..egui::Modifiers::NONE
    };
    let cmd = egui::Modifiers {
        mac_cmd: true,
        command: true,
        ..egui::Modifiers::NONE
    };

    let mut input = "hello world".to_string();
    let mut cursor = input.chars().count();
    run_composer_frames(
        &mut input,
        &mut cursor,
        vec![vec![key_event(egui::Key::ArrowLeft, alt)]],
    );
    assert_eq!(cursor, 6);

    run_composer_frames(
        &mut input,
        &mut cursor,
        vec![vec![key_event(egui::Key::ArrowLeft, cmd)]],
    );
    assert_eq!(cursor, 0);

    run_composer_frames(
        &mut input,
        &mut cursor,
        vec![vec![key_event(egui::Key::ArrowRight, cmd)]],
    );
    assert_eq!(cursor, input.chars().count());
}

#[test]
fn accept_selected_shortcode_uses_highlighted_suggestion() {
    let (alias_to_char, aliases) = emoji_index();
    let mut input = "hello :jo".to_string();
    let mut cursor = input.chars().count();

    let accepted = accept_selected_shortcode(&mut input, &mut cursor, &alias_to_char, &aliases, 1);

    assert!(accepted);
    assert_eq!(input, "hello 😹");
    assert_eq!(cursor, input.chars().count());
}

// ── normalize_paste : retours à la ligne conservés ────────────

#[test]
fn paste_keeps_unix_newlines() {
    assert_eq!(
        normalize_paste("ligne un\nligne deux"),
        "ligne un\nligne deux"
    );
}

#[test]
fn paste_normalizes_windows_and_mac_line_endings() {
    assert_eq!(normalize_paste("a\r\nb\rc\nd"), "a\nb\nc\nd");
}

// ── cursor_from_point : placement ligne d'abord, puis colonne ──────────────

/// Positions de curseur pour « hello\nhi » : ligne 0 (y=0) longue jusqu'à
/// x=50, ligne 1 (y=22) courte jusqu'à x=16.
fn hello_hi_points() -> Vec<egui::Pos2> {
    vec![
        egui::pos2(0.0, 0.0),   // 0 : avant 'h'
        egui::pos2(10.0, 0.0),  // 1
        egui::pos2(20.0, 0.0),  // 2
        egui::pos2(30.0, 0.0),  // 3
        egui::pos2(40.0, 0.0),  // 4
        egui::pos2(50.0, 0.0),  // 5 : fin de « hello »
        egui::pos2(0.0, 22.0),  // 6 : début de « hi »
        egui::pos2(8.0, 22.0),  // 7
        egui::pos2(16.0, 22.0), // 8 : fin de « hi »
    ]
}

#[test]
fn click_right_of_short_line_stays_on_that_line() {
    // Clic loin à droite au niveau de la ligne courte (y=22) : le curseur doit
    // se poser en fin de « hi » (idx 8), PAS sauter sur la ligne du dessus
    // dont le texte s'étend plus loin — c'était le bug signalé.
    let points = hello_hi_points();
    let cursor = cursor_from_point(&points, egui::pos2(400.0, 22.0), 22.0);
    assert_eq!(cursor, 8);
}

#[test]
fn click_far_right_of_long_line_lands_at_its_end() {
    let points = hello_hi_points();
    let cursor = cursor_from_point(&points, egui::pos2(400.0, 0.0), 22.0);
    assert_eq!(cursor, 5);
}

#[test]
fn click_picks_nearest_column_on_target_line() {
    let points = hello_hi_points();
    // x=12 sur la ligne 0 → entre idx1 (10) et idx2 (20), plus proche de 10.
    assert_eq!(cursor_from_point(&points, egui::pos2(12.0, 0.0), 22.0), 1);
    // x=6 sur la ligne 1 → entre idx6 (0) et idx7 (8), plus proche de 8.
    assert_eq!(cursor_from_point(&points, egui::pos2(6.0, 22.0), 22.0), 7);
}

#[test]
fn click_below_all_text_clamps_to_last_line() {
    let points = hello_hi_points();
    // Clic bien en dessous (y=200) → dernière ligne, fin du texte.
    let cursor = cursor_from_point(&points, egui::pos2(400.0, 200.0), 22.0);
    assert_eq!(cursor, 8);
}

#[test]
fn cursor_from_point_empty_is_zero() {
    assert_eq!(
        cursor_from_point(&[egui::pos2(0.0, 0.0)], egui::pos2(9.0, 9.0), 22.0),
        0
    );
}

#[test]
fn caret_signature_distinguishes_every_input() {
    let base = super::caret_signature("bonjour", 18.0, 300.0, 2.0);
    assert_eq!(base, super::caret_signature("bonjour", 18.0, 300.0, 2.0));
    // Chaque paramètre change le tracé, donc la signature.
    assert_ne!(base, super::caret_signature("bonjou", 18.0, 300.0, 2.0));
    assert_ne!(base, super::caret_signature("bonjour", 20.0, 300.0, 2.0));
    assert_ne!(base, super::caret_signature("bonjour", 18.0, 301.0, 2.0));
    assert_ne!(base, super::caret_signature("bonjour", 18.0, 300.0, 1.0));
}

/// Régression : `menu_open_now` est vrai dès qu'un `:xyz` précède le curseur,
/// sans vérifier qu'une suggestion existe. Entrée partait donc sur
/// `AcceptShortcode`, qui échouait sans rien insérer : la touche ne faisait plus
/// rien du tout, alors qu'aucune popup n'était affichée.
#[test]
fn enter_without_matching_shortcode_falls_back_to_newline() {
    let mut input = "hello :zzz".to_string();
    let mut cursor = input.chars().count();

    let (submitted, _) = run_composer_session(
        &mut input,
        &mut cursor,
        vec![
            vec![key_event(egui::Key::Enter, egui::Modifiers::NONE)],
            vec![],
        ],
        true,
        SendShortcut::Enter,
    );

    assert!(!submitted);
    assert_eq!(input, "hello :zzz\n");
    assert_eq!(cursor, input.chars().count());
}

#[test]
fn enter_with_matching_shortcode_still_accepts_it() {
    let mut input = "hello :jo".to_string();
    let mut cursor = input.chars().count();

    let (submitted, _) = run_composer_session(
        &mut input,
        &mut cursor,
        vec![
            vec![key_event(egui::Key::Enter, egui::Modifiers::NONE)],
            vec![],
        ],
        true,
        SendShortcut::Enter,
    );

    assert!(!submitted);
    assert_eq!(input, "hello 😂");
}

/// Régression : le composeur est dimensionné avec le nombre de lignes d'AVANT
/// la frappe. Le défilement suiveur se basait sur cette hauteur périmée et
/// poussait le texte d'une ligne vers le haut dès qu'un retour à la ligne
/// apparaissait — alors que la frame suivante se contente d'agrandir le cadre.
#[test]
fn creating_a_line_does_not_scroll_the_composer() {
    let mut input = "hello".to_string();
    let mut cursor = input.chars().count();

    let (_, scroll) = run_composer_session(
        &mut input,
        &mut cursor,
        vec![vec![key_event(egui::Key::Enter, SHIFT)]],
        false,
        SendShortcut::Enter,
    );

    assert_eq!(input, "hello\n");
    assert_eq!(scroll, 0.0);
}

#[test]
fn follow_caret_scroll_keeps_text_at_top_while_it_fits() {
    assert_eq!(follow_caret_scroll(0.0, 1.0, 2), 0.0);
    // Dernière ligne encore visible : toujours rien à faire défiler.
    assert_eq!(follow_caret_scroll(0.0, 9.0, MAX_VISIBLE_LINES), 0.0);
}

#[test]
fn follow_caret_scroll_follows_caret_beyond_the_visible_height() {
    // 12 lignes pour 10 visibles : le curseur en dernière ligne en défile 2.
    assert_eq!(follow_caret_scroll(0.0, 11.0, 12), 2.0);
    // Curseur au-dessus de la fenêtre : on recale sur sa ligne.
    assert_eq!(follow_caret_scroll(5.0, 1.0, 12), 1.0);
    // Curseur déjà visible : le défilement molette est conservé.
    assert_eq!(follow_caret_scroll(2.0, 5.0, 12), 2.0);
}

#[test]
fn caret_blink_wakes_once_per_toggle() {
    // Une bascule toutes les 500 ms : le réveil vise la suivante, pas un rythme fixe plus rapide.
    assert!((caret_blink_wait(0.0) - 0.5).abs() < 1e-6);
    assert!((caret_blink_wait(0.2) - 0.3).abs() < 1e-6);
    assert!((caret_blink_wait(10.75) - 0.25).abs() < 1e-6);
    // Juste avant une bascule : réveil minimal, jamais nul (sinon repaint en boucle).
    assert!(caret_blink_wait(0.4999999) >= 0.01);
}

/// Zone d'écriture entre deux voisins, avec sa géométrie et le pointeur demandé par egui.
struct CursorProbe {
    harness: egui_kittest::Harness<'static, (String, egui::Rect)>,
}

impl CursorProbe {
    fn new(text: &str) -> Self {
        let (alias_to_char, aliases) = emoji_index();
        let emoji_map = HashMap::new();
        let textures = crate::ui::EmojiTextures::default();
        let (mut cursor, mut has_focus, mut scroll, mut anchor) = (0, false, 0.0, None);
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(400.0, 320.0))
            .build_ui_state(
                move |ui, (input, rect): &mut (String, egui::Rect)| {
                    let (response, ..) = custom_composer_input(
                        ui,
                        input,
                        &mut cursor,
                        &mut has_focus,
                        &mut scroll,
                        &emoji_map,
                        &textures,
                        &alias_to_char,
                        &aliases,
                        false,
                        0,
                        300.0,
                        &mut anchor,
                        "",
                        SendShortcut::default(),
                        false,
                    );
                    *rect = response.rect;
                    ui.add_space(12.0);
                    let _ = ui.button("Envoyer");
                },
                (text.to_string(), egui::Rect::NOTHING),
            );
        harness.step();
        Self { harness }
    }

    fn rect(&self) -> egui::Rect {
        self.harness.state().1
    }

    fn send(&mut self, event: egui::Event) -> egui::CursorIcon {
        self.harness.event(event);
        self.harness.step();
        self.harness.step();
        self.harness.output().platform_output.cursor_icon
    }

    fn move_to(&mut self, pos: egui::Pos2) -> egui::CursorIcon {
        self.send(egui::Event::PointerMoved(pos))
    }

    fn button(&mut self, pos: egui::Pos2, pressed: bool) -> egui::CursorIcon {
        self.send(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        })
    }
}

#[test]
fn hovering_the_composer_shows_the_text_cursor() {
    use egui_kittest::kittest::Queryable as _;

    let mut probe = CursorProbe::new("bonjour");
    let rect = probe.rect();
    assert_eq!(probe.move_to(rect.center()), egui::CursorIcon::Text);

    let below = egui::pos2(rect.center().x, rect.bottom() + 100.0);
    assert_eq!(probe.move_to(below), egui::CursorIcon::Default);

    let button = probe.harness.get_by_label("Envoyer").rect().center();
    assert_eq!(probe.move_to(button), egui::CursorIcon::Default);
}

#[test]
fn the_text_cursor_holds_during_a_mouse_selection() {
    let mut probe = CursorProbe::new("bonjour à tous");
    let start = probe.rect().left_center() + egui::vec2(10.0, 0.0);
    let outside = egui::pos2(start.x + 40.0, probe.rect().bottom() + 100.0);

    probe.move_to(start);
    probe.button(start, true);
    assert_eq!(
        probe.move_to(start + egui::vec2(30.0, 0.0)),
        egui::CursorIcon::Text
    );
    assert_eq!(probe.move_to(outside), egui::CursorIcon::Text);
    assert_eq!(probe.button(outside, false), egui::CursorIcon::Default);
}

#[test]
fn the_composer_scrollbar_keeps_the_arrow() {
    let mut probe = CursorProbe::new(&"ligne\n".repeat(20));
    let rect = probe.rect();
    let track = egui::pos2(rect.right() - 6.0, rect.center().y);

    assert_eq!(probe.move_to(rect.center()), egui::CursorIcon::Text);
    assert_eq!(probe.move_to(track), egui::CursorIcon::Default);

    // Glisser l'ascenseur au-dessus du texte reste un geste de défilement.
    probe.button(track, true);
    assert_eq!(probe.move_to(rect.center()), egui::CursorIcon::Default);
}
