use super::*;
use crate::update::signature::tests::{PAYLOAD, SIGNATURE, TEST_PUBLIC_KEY};

fn files() -> (PathBuf, PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "abcom-verify-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let artifact = dir.join("abcom-linux-x86_64.tar.gz");
    std::fs::write(&artifact, PAYLOAD).unwrap();
    let signature = dir.join("abcom-linux-x86_64.tar.gz.minisig");
    std::fs::write(&signature, SIGNATURE).unwrap();
    (dir, artifact, signature)
}

#[test]
fn verify_binds_the_file_to_its_version_and_name() {
    let (dir, artifact, signature) = files();
    let keys = [signature::PublicKey::parse(TEST_PUBLIC_KEY).unwrap()];
    let version = Version::parse("1.0.0-beta.5").unwrap();
    let name = "abcom-linux-x86_64.tar.gz";
    assert_eq!(verify(&keys, &signature, &artifact, &version, name), Ok(()));
    // Bonne signature, mauvaise version annoncée : un ancien artefact ne passe pas pour neuf.
    let newer = Version::parse("1.0.0-beta.6").unwrap();
    assert!(verify(&keys, &signature, &artifact, &newer, name).is_err());
    // Bonne signature, autre plateforme.
    assert!(verify(
        &keys,
        &signature,
        &artifact,
        &version,
        "abcom-windows-x86_64.zip"
    )
    .is_err());
    // Sans clé de confiance (clés intégrées encore à créer), rien ne passe.
    assert!(verify(&[], &signature, &artifact, &version, name).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ready_marker_points_to_an_existing_staged_item() {
    let (dir, artifact, _) = files();
    assert_eq!(read_ready_marker(&dir), None);
    write_ready_marker(&dir, &artifact).unwrap();
    assert_eq!(read_ready_marker(&dir), Some(artifact.clone()));
    std::fs::remove_file(&artifact).unwrap();
    assert_eq!(read_ready_marker(&dir), None);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_version_is_skipped_after_three_failed_preparations() {
    let mut attempts = Vec::new();
    let version = Version::parse("1.0.0-beta.5").unwrap();
    for _ in 0..2 {
        record_attempt(&mut attempts, version.clone());
    }
    assert!(skipped(&attempts).is_empty());
    record_attempt(&mut attempts, version.clone());
    assert_eq!(skipped(&attempts), vec![version]);
}

#[test]
fn check_interval_stays_within_its_jitter() {
    let interval = interval_with_jitter();
    assert!(interval >= CHECK_INTERVAL - Duration::from_secs(CHECK_JITTER_SECS / 2));
    assert!(interval < CHECK_INTERVAL + Duration::from_secs(CHECK_JITTER_SECS / 2));
}

/// Chaîne complète sur une vraie archive signée : vérification, extraction, essai, marqueur.
#[cfg(unix)]
#[test]
fn a_signed_archive_is_verified_extracted_and_tried_before_being_ready() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures/update");
    let (dir, _, _) = files();
    let keys = [signature::PublicKey::parse(TEST_PUBLIC_KEY).unwrap()];
    let kind = InstallKind::LinuxBinary {
        exe: PathBuf::from("/home/u/.local/bin/abcom"),
    };
    let version = Version::parse("1.0.0-beta.5").unwrap();
    let artifact = fixtures.join("abcom-linux-x86_64.tar.gz");
    let signature = fixtures.join("abcom-linux-x86_64.tar.gz.minisig");
    let downloaded = Downloaded {
        artifact: &artifact,
        signature: &signature,
        name: "abcom-linux-x86_64.tar.gz",
    };
    let staged = stage_verified(&kind, &keys, &version, &downloaded, &dir).unwrap();
    assert_eq!(staged, dir.join("app/abcom"));
    assert_eq!(read_ready_marker(&dir), Some(staged));

    // Clé inconnue : rien n'est extrait, aucun marqueur.
    let other = std::env::temp_dir().join(format!("abcom-unsigned-{}", std::process::id()));
    std::fs::create_dir_all(&other).unwrap();
    assert!(stage_verified(&kind, &[], &version, &downloaded, &other).is_err());
    assert!(!other.join("app").exists());
    assert_eq!(read_ready_marker(&other), None);
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&other).unwrap();
}
