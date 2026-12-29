use super::*;

/// Sans la feature du banc d'essai, les variables d'environnement ne changent rien.
#[test]
fn production_ignores_test_variables() {
    // SAFETY du test : variables propres à ce test, lues seulement par lui.
    unsafe {
        std::env::set_var("ABCOM_UPDATE_TEST_URL", "http://127.0.0.1:9/releases.json");
        std::env::set_var("ABCOM_UPDATE_TEST_AUTORESTART", "1");
    }
    assert_eq!(releases_url(), GITHUB_RELEASES);
    assert!(!local_server_allowed());
    assert!(!auto_restart());
    assert_eq!(version(), env!("CARGO_PKG_VERSION"));
    assert!(!enabled_for(true, 0), "jamais en développement");
    assert!(!enabled_for(false, 1), "jamais sur une instance secondaire");
    assert!(enabled_for(false, 0));
    assert_eq!(trusted_key_texts().len(), 2);
    assert_eq!(check_delays().0, Duration::from_secs(120));
}
