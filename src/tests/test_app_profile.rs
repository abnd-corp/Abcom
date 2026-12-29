use super::*;

fn state() -> AppState {
    let dir = std::env::temp_dir().join(format!(
        "abcom-profile-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    AppState::new_with_base("bob", &dir)
}

#[test]
fn my_display_name_defaults_to_the_session_and_can_be_reset() {
    let mut s = state();
    assert_eq!(s.my_display_name(), "bob");
    assert!(s.set_my_display_name("  Robert  "));
    assert_eq!(s.my_display_name(), "Robert");
    assert_eq!(s.profile_announce().display_name, "Robert");
    // Vide ou égal au nom de session : retour au nom de session.
    assert!(s.set_my_display_name(""));
    assert_eq!(s.my_display_name(), "bob");
    assert!(s.set_my_display_name("bob"));
    assert_eq!(s.my_display_name_raw(), None);
    assert_eq!(s.profile_announce().display_name, "");
}

#[test]
fn an_invalid_name_changes_nothing() {
    let mut s = state();
    assert!(s.set_my_display_name("Robert"));
    assert!(!s.set_my_display_name("trop\nlong"));
    assert!(!s.set_my_display_name(&"x".repeat(33)));
    assert_eq!(s.my_display_name(), "Robert");
}

#[test]
fn names_survive_a_restart_through_preferences() {
    let mut s = state();
    s.set_my_display_name("Robert");
    s.apply_profile(&ProfileAnnounce {
        from: "alice".into(),
        display_name: "Alice Martin".into(),
    });
    let (mine, peers) = load_display_names(&s.kv);
    assert_eq!(mine.as_deref(), Some("Robert"));
    assert_eq!(peers.get("alice").map(String::as_str), Some("Alice Martin"));
}

#[test]
fn local_alias_wins_then_the_announced_name_then_the_session() {
    let mut s = state();
    assert_eq!(s.peer_display_name("alice"), "alice");
    assert_eq!(s.session_name_if_different("alice"), None);
    s.apply_profile(&ProfileAnnounce {
        from: "alice".into(),
        display_name: "Alice Martin".into(),
    });
    assert_eq!(s.peer_display_name("alice"), "Alice Martin");
    assert_eq!(s.session_name_if_different("alice"), Some("alice"));
    s.set_peer_alias("alice", Some("Alice (compta)".into()));
    assert_eq!(s.peer_display_name("alice"), "Alice (compta)");
    // Un nom vide annoncé efface l'ancien ; un nom invalide est ignoré.
    s.set_peer_alias("alice", None);
    s.apply_profile(&ProfileAnnounce {
        from: "alice".into(),
        display_name: "mal\u{7}formé".into(),
    });
    assert_eq!(s.peer_display_name("alice"), "Alice Martin");
    s.apply_profile(&ProfileAnnounce {
        from: "alice".into(),
        display_name: String::new(),
    });
    assert_eq!(s.peer_display_name("alice"), "alice");
}

#[test]
fn our_own_messages_use_our_chosen_name() {
    let mut s = state();
    s.set_my_display_name("Robert");
    assert_eq!(s.peer_display_name("bob"), "Robert");
    assert_eq!(s.session_name_if_different("bob"), Some("bob"));
}
