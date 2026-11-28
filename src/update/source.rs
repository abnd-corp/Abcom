//! D'où viennent les mises à jour : les releases GitHub, ou le banc d'essai local quand la
//! feature `update-test` est compilée. Sans elle, aucune variable ne change quoi que ce soit.

use std::time::Duration;

const GITHUB_RELEASES: &str = "https://api.github.com/repos/abnd-corp/Abcom/releases?per_page=10";

/// Banc d'essai : adresse de la fausse API (`http://127.0.0.1:<port>/releases.json`).
#[cfg(feature = "update-test")]
const TEST_URL_VAR: &str = "ABCOM_UPDATE_TEST_URL";
/// Banc d'essai : fichier `.pub` de la clé de test, seule clé de confiance.
#[cfg(feature = "update-test")]
const TEST_KEY_VAR: &str = "ABCOM_UPDATE_TEST_KEY";
/// Banc d'essai : redémarre seul dès qu'une version est prête (scénario automatique).
#[cfg(feature = "update-test")]
const TEST_AUTORESTART_VAR: &str = "ABCOM_UPDATE_TEST_AUTORESTART";

#[cfg(feature = "update-test")]
fn test_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Version de ce binaire. Le banc d'essai construit plusieurs versions du même code
/// (`ABCOM_TEST_VERSION` à la compilation).
pub fn version() -> &'static str {
    #[cfg(feature = "update-test")]
    if let Some(version) = option_env!("ABCOM_TEST_VERSION") {
        return version;
    }
    env!("CARGO_PKG_VERSION")
}

/// Liste des releases à interroger.
pub(crate) fn releases_url() -> String {
    #[cfg(feature = "update-test")]
    if let Some(url) = test_var(TEST_URL_VAR) {
        return url;
    }
    GITHUB_RELEASES.to_string()
}

/// Le banc d'essai sert ses fichiers en HTTP sur la machine locale ; jamais en release.
pub(crate) fn local_server_allowed() -> bool {
    #[cfg(feature = "update-test")]
    return test_var(TEST_URL_VAR).is_some();
    #[cfg(not(feature = "update-test"))]
    false
}

/// Clés publiques de confiance, au format `.pub` de minisign.
pub(crate) fn trusted_key_texts() -> Vec<String> {
    #[cfg(feature = "update-test")]
    if let Some(path) = test_var(TEST_KEY_VAR) {
        return std::fs::read_to_string(path).into_iter().collect();
    }
    super::signature::TRUSTED_KEYS
        .iter()
        .map(|text| text.to_string())
        .collect()
}

/// La mise à jour tourne dans l'instance principale d'un build de release ; le banc d'essai
/// l'autorise aussi en développement et sur une instance isolée.
pub fn enabled_for(debug_build: bool, instance: u32) -> bool {
    cfg!(feature = "update-test") || (!debug_build && instance == 0)
}

/// Première recherche après le démarrage, puis intervalle entre deux recherches.
pub(crate) fn check_delays() -> (Duration, Duration) {
    if local_server_allowed() {
        return (Duration::from_secs(3), Duration::from_secs(10));
    }
    (Duration::from_secs(120), Duration::from_secs(6 * 3600))
}

/// Scénario automatique du banc d'essai : redémarrer dès qu'une version est prête.
pub fn auto_restart() -> bool {
    #[cfg(feature = "update-test")]
    return test_var(TEST_AUTORESTART_VAR).is_some();
    #[cfg(not(feature = "update-test"))]
    false
}

// Avec la feature, les variables du banc d'essai changent justement ce comportement.
#[cfg(all(test, not(feature = "update-test")))]
#[path = "../tests/test_update_source.rs"]
mod tests;
