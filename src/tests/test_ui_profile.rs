use super::*;

#[test]
fn session_name_is_added_only_when_it_differs() {
    assert_eq!(name_with_session("alice", "alice"), "alice");
    assert_eq!(
        name_with_session("Alice Martin", "alice"),
        "Alice Martin (alice)"
    );
}
