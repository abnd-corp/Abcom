use crate::app::{AppState, ConversationId};
use crate::message::{Group, TypingIndicator};
use std::time::{Duration, SystemTime};

fn state() -> AppState {
    let mut s = AppState::new("alice".to_string(), Default::default(), None);
    s.typing_users.clear();
    s.groups = vec![Group {
        id: "g1".to_string(),
        name: "equipe".to_string(),
        members: vec!["alice".to_string(), "bob".to_string()],
        owner: "bob".to_string(),
        created_at: String::new(),
    }];
    s
}

/// Ce que `from` émet quand il écrit dans `to`, vu de chez lui.
fn typing(from: &str, to: ConversationId) -> TypingIndicator {
    TypingIndicator::new(from.to_string(), &to)
}

fn everyone(from: &str) -> TypingIndicator {
    typing(from, ConversationId::Broadcast)
}

fn shown_in(s: &mut AppState, conversation: Option<&str>) -> Vec<String> {
    s.selected_conversation = conversation.map(str::to_string);
    s.typing_users_list()
}

#[test]
fn typing_is_shown_only_in_the_conversation_it_targets() {
    let cases = [
        (ConversationId::Broadcast, None),
        (ConversationId::Peer("alice".into()), Some("bob")),
        (ConversationId::Group("g1".into()), Some("#g1")),
    ];
    for (target, expected) in cases {
        let mut s = state();
        s.set_user_typing(&typing("bob", target.clone()));
        for open in [None, Some("bob"), Some("charlie"), Some("#g1"), Some("#g2")] {
            let shown = shown_in(&mut s, open);
            if open == expected {
                assert_eq!(shown, ["bob"], "{target:?} doit s'afficher dans {open:?}");
            } else {
                assert!(shown.is_empty(), "{target:?} s'affiche dans {open:?}");
            }
        }
    }
}

#[test]
fn typing_follows_a_person_who_changes_conversation() {
    let mut s = state();
    s.set_user_typing(&everyone("bob"));
    s.set_user_typing(&typing("bob", ConversationId::Peer("alice".into())));
    assert!(shown_in(&mut s, None).is_empty());
    assert_eq!(shown_in(&mut s, Some("bob")), ["bob"]);
}

#[test]
fn typing_without_a_conversation_is_ignored() {
    let mut s = state();
    let old_version = TypingIndicator {
        from: "bob".to_string(),
        conversation: None,
    };
    s.set_user_typing(&old_version);
    assert!(s.typing_users.is_empty());
}

#[test]
fn typing_in_a_group_requires_membership() {
    let mut s = state();
    s.set_user_typing(&typing("mallory", ConversationId::Group("g1".into())));
    s.set_user_typing(&typing("bob", ConversationId::Group("inconnu".into())));
    assert!(s.typing_users.is_empty());
}

#[test]
fn test_set_and_list_typing() {
    let mut s = state();
    s.set_user_typing(&everyone("charlie"));
    s.set_user_typing(&everyone("bob"));
    assert_eq!(s.typing_users_list(), ["bob", "charlie"]);
}

#[test]
fn test_clear_typing_mixed() {
    let mut s = state();
    let old_time = SystemTime::now() - Duration::from_secs(10);
    s.typing_users
        .insert("old".to_string(), (ConversationId::Broadcast, old_time));
    s.set_user_typing(&everyone("recent"));
    s.clear_typing_if_old();
    assert_eq!(s.typing_users_list(), ["recent"]);
}
