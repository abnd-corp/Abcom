use super::*;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "abcom-stage-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn other_versions_are_cleaned_but_the_kept_one_stays() {
    let data = temp_dir("clean");
    let keep = Version::parse("1.0.0-beta.5").unwrap();
    for version in ["1.0.0-beta.4", "1.0.0-beta.5"] {
        std::fs::create_dir_all(data.join("updates").join(version)).unwrap();
    }
    let backup = data.join("updates/database-before-update");
    std::fs::create_dir(&backup).unwrap();
    let db = backup.join("abcom.db");
    std::fs::write(&db, "base intacte").unwrap();
    clean_other_versions(&data, Some(&keep));
    assert!(staging_dir(&data, &keep).is_dir());
    assert!(!data.join("updates/1.0.0-beta.4").exists());
    clean_other_versions(&data, None);
    assert!(!staging_dir(&data, &keep).exists());
    assert_eq!(std::fs::read_to_string(db).unwrap(), "base intacte");
    std::fs::remove_dir_all(&data).unwrap();
}

#[test]
fn windows_archive_member_is_extracted_alone() {
    let dir = temp_dir("zip");
    let archive = dir.join("abcom-windows-x86_64.zip");
    {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
        zip.start_file("abcom.exe", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zip, b"MZ binaire").unwrap();
        zip.finish().unwrap();
    }
    let into = dir.join("app");
    std::fs::create_dir_all(&into).unwrap();
    let kind = InstallKind::Windows {
        exe: PathBuf::from("abcom.exe"),
        installer: false,
    };
    let staged = extract(&kind, &archive, &into).unwrap();
    assert_eq!(std::fs::read(&staged).unwrap(), b"MZ binaire");
    assert_eq!(executable(&kind, &staged), staged);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
fn script(dir: &Path, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("abcom");
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn preflight_accepts_only_the_signed_version() {
    let dir = temp_dir("preflight");
    let expected = Version::parse("1.0.0-beta.5").unwrap();
    let good = script(&dir, "echo 'abcom 1.0.0-beta.5'");
    assert_eq!(preflight(&good, &expected), Ok(()));
    let wrong = script(&dir, "echo 'abcom 1.0.0-beta.4'");
    assert!(preflight(&wrong, &expected).is_err());
    let failing = script(&dir, "exit 3");
    assert!(preflight(&failing, &expected).is_err());
    assert!(preflight(&dir.join("absent"), &expected).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn linux_archive_extracts_only_the_binary_with_system_tar() {
    let dir = temp_dir("tar");
    let source = dir.join("source");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("abcom"), b"ELF").unwrap();
    std::fs::write(source.join("autre"), b"x").unwrap();
    let archive = dir.join("abcom-linux-x86_64.tar.gz");
    let status = Command::new("tar")
        .arg("-czf")
        .arg(&archive)
        .arg("-C")
        .arg(&source)
        .args(["abcom", "autre"])
        .status()
        .unwrap();
    assert!(status.success());
    let into = dir.join("app");
    std::fs::create_dir_all(&into).unwrap();
    let kind = InstallKind::LinuxBinary {
        exe: PathBuf::from("/home/u/.local/bin/abcom"),
    };
    let staged = extract(&kind, &archive, &into).unwrap();
    assert_eq!(std::fs::read(&staged).unwrap(), b"ELF");
    assert!(!into.join("autre").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}
