use super::*;

#[test]
fn every_status_reads_as_a_sentence_in_both_languages() {
    let statuses = [
        UpdateStatus::Idle,
        UpdateStatus::Checking,
        UpdateStatus::UpToDate,
        UpdateStatus::Downloading {
            version: "1.0.0-beta.5".into(),
            percent: 42,
        },
        UpdateStatus::Ready {
            version: "1.0.0-beta.5".into(),
            page: "https://github.com/abnd-corp/Abcom/releases/tag/v1.0.0-beta.5".into(),
        },
        UpdateStatus::Failed("réseau".into()),
    ];
    for language in [UiLanguage::French, UiLanguage::English] {
        for status in &statuses {
            let (text, _) = status_text(status, true, language);
            assert!(
                !text.is_empty() && !text.contains('{'),
                "{status:?} : {text}"
            );
        }
    }
    let (downloading, _) = status_text(&statuses[3], true, UiLanguage::French);
    assert_eq!(
        downloading,
        "Téléchargement de la version 1.0.0-beta.5 : 42 %"
    );
    let (off, _) = status_text(&UpdateStatus::Idle, false, UiLanguage::English);
    assert_eq!(off, "Automatic updates are off.");
}

#[test]
fn manual_updates_explain_what_to_do_and_link_the_release() {
    let status = |reason| UpdateStatus::Manual {
        version: "1.0.0-beta.5".into(),
        page: "https://github.com/abnd-corp/Abcom/releases/tag/v1.0.0-beta.5".into(),
        reason,
    };
    let (text, page) = status_text(&status(ManualReason::Flatpak), true, UiLanguage::French);
    assert!(text.starts_with("Version 1.0.0-beta.5 disponible."));
    assert!(text.contains("flatpak update"));
    assert!(page.is_some());
    let packaged = ManualReason::Packaged("Mise à jour par le gestionnaire de paquets.".into());
    let (text, _) = status_text(&status(packaged), true, UiLanguage::English);
    assert!(text.ends_with("Mise à jour par le gestionnaire de paquets."));
}

#[test]
fn relaunch_keeps_the_arguments_and_follows_the_window_state() {
    let args = || ["alice".to_string(), "--minimized".to_string()].into_iter();
    assert_eq!(relaunch_args(args(), false), vec!["alice".to_string()]);
    assert_eq!(
        relaunch_args(args(), true),
        vec!["alice".to_string(), "--minimized".to_string()]
    );
}
