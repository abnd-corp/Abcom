use super::*;

fn v(text: &str) -> Version {
    Version::parse(text).unwrap()
}

#[test]
fn flatpak_and_nix_are_managed_by_their_tools() {
    assert_eq!(
        classify(Path::new("/app/bin/abcom"), None, true),
        InstallKind::Manual(ManualReason::Flatpak)
    );
    assert_eq!(
        classify(Path::new("/nix/store/abc-abcom/bin/abcom"), None, false),
        InstallKind::Manual(ManualReason::Nix)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn macos_replaces_the_bundle_unless_it_runs_from_the_disk_image() {
    let exe = Path::new("/Applications/Abcom.app/Contents/MacOS/abcom");
    assert_eq!(
        classify(exe, None, false),
        InstallKind::MacBundle {
            bundle: PathBuf::from("/Applications/Abcom.app")
        }
    );
    for exe in [
        "/Volumes/Abcom/Abcom.app/Contents/MacOS/abcom",
        "/private/var/folders/x/AppTranslocation/y/d/Abcom.app/Contents/MacOS/abcom",
    ] {
        assert_eq!(
            classify(Path::new(exe), None, false),
            InstallKind::Manual(ManualReason::MacNotInApplications)
        );
    }
    assert_eq!(
        classify(Path::new("/usr/local/bin/abcom"), None, false),
        InstallKind::Manual(ManualReason::Unknown)
    );
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn linux_replaces_the_appimage_file_rather_than_its_mount_point() {
    let mounted = Path::new("/tmp/.mount_AbcomX/usr/bin/abcom");
    let file = Path::new("/home/u/Applications/Abcom-1.0.0-beta.3-x86_64.AppImage");
    assert_eq!(
        classify(mounted, Some(file), false),
        InstallKind::AppImage {
            file: file.to_path_buf()
        }
    );
    // Une variable relative ne désigne pas un fichier sûr.
    assert_eq!(
        classify(mounted, Some(Path::new("Abcom.AppImage")), false),
        InstallKind::LinuxBinary {
            exe: mounted.to_path_buf()
        }
    );
}

#[test]
fn artifact_names_match_the_release_files() {
    let arch = host_arch();
    let version = v("1.0.0-beta.5");
    let cases = [
        (
            InstallKind::Windows {
                exe: PathBuf::from("abcom.exe"),
                installer: true,
            },
            format!("abcom-windows-{arch}.zip"),
        ),
        (
            InstallKind::MacBundle {
                bundle: PathBuf::from("/Applications/Abcom.app"),
            },
            "abcom-macos-universal.tar.gz".to_string(),
        ),
        (
            InstallKind::AppImage {
                file: PathBuf::from("/a.AppImage"),
            },
            format!("Abcom-1.0.0-beta.5-{arch}.AppImage"),
        ),
        (
            InstallKind::LinuxBinary {
                exe: PathBuf::from("/home/u/.local/bin/abcom"),
            },
            format!("abcom-linux-{arch}.tar.gz"),
        ),
    ];
    for (kind, expected) in cases {
        assert_eq!(kind.artifact_name(&version), Some(expected));
    }
    assert_eq!(
        InstallKind::Manual(ManualReason::Nix).artifact_name(&version),
        None
    );
}

#[test]
fn write_probe_detects_a_writable_folder_and_leaves_nothing_behind() {
    let dir = std::env::temp_dir().join(format!("abcom-install-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let target = dir.join("abcom");
    assert!(parent_writable(&target));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    assert!(!parent_writable(Path::new("/")));
    std::fs::remove_dir_all(&dir).unwrap();
}
