use super::*;

struct Sandbox {
    root: PathBuf,
    data: PathBuf,
    target: PathBuf,
}

impl Sandbox {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "abcom-apply-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let data = root.join("data");
        let bin = root.join("bin");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        let target = bin.join("abcom");
        std::fs::write(&target, "ancienne").unwrap();
        Self { root, data, target }
    }

    fn kind(&self) -> InstallKind {
        InstallKind::LinuxBinary {
            exe: self.target.clone(),
        }
    }

    /// Installe une « nouvelle version » au nom de la version courante.
    fn install_current(&self) -> Pending {
        let staged = self.root.join("staged");
        std::fs::write(&staged, "nouvelle").unwrap();
        install(&self.kind(), &staged, &current_version(), &self.data).unwrap()
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn pending_state_round_trips_through_its_file() {
    let pending = Pending {
        version: Version::parse("1.0.0-beta.5").unwrap(),
        previous: Version::parse("1.0.0-beta.4").unwrap(),
        target: "/Applications/Abcom.app".into(),
        backup: "/Applications/.Abcom.app.old".into(),
        launch: "/Applications/Abcom.app/Contents/MacOS/abcom".into(),
        backup_launch: "/Applications/.Abcom.app.old/Contents/MacOS/abcom".into(),
        failed_starts: 1,
    };
    assert_eq!(Pending::from_text(&pending.to_text()), Some(pending));
    assert_eq!(Pending::from_text("version=pas-une-version\n"), None);
}

#[test]
fn backups_are_hidden_siblings_of_the_target() {
    assert_eq!(
        sibling(Path::new("/Applications/Abcom.app"), "old"),
        PathBuf::from("/Applications/.Abcom.app.old")
    );
    assert_eq!(
        sibling(Path::new("C:/Abcom/abcom.exe"), "new"),
        PathBuf::from("C:/Abcom/.abcom.exe.new")
    );
}

#[test]
fn install_swaps_in_place_and_keeps_the_running_version_as_backup() {
    let sandbox = Sandbox::new("install");
    let pending = sandbox.install_current();
    assert_eq!(Sandbox::read(&sandbox.target), "nouvelle");
    assert_eq!(Sandbox::read(&pending.backup), "ancienne");
    assert_eq!(pending.launch, sandbox.target);
    assert_eq!(pending.previous, current_version());
    assert_eq!(read_pending(&sandbox.data), Some(pending));
    assert!(!sibling(&sandbox.target, "new").exists());
}

#[test]
fn a_failed_second_rename_puts_the_original_back() {
    let sandbox = Sandbox::new("swap");
    let backup = sibling(&sandbox.target, "old");
    let missing = sandbox.root.join("absent");
    assert!(swap_in(&sandbox.target, &missing, &backup).is_err());
    assert_eq!(Sandbox::read(&sandbox.target), "ancienne");
    assert!(!backup.exists());
}

#[test]
fn healthy_start_forgets_the_update_and_its_backups() {
    let sandbox = Sandbox::new("healthy");
    std::fs::write(sandbox.data.join("abcom.db"), "base").unwrap();
    let pending = sandbox.install_current();
    assert_eq!(on_startup(&sandbox.data, &[]).unwrap(), Startup::Continue);
    assert!(db_backup_dir(&sandbox.data).join("abcom.db").is_file());
    assert_eq!(report_healthy(&sandbox.data), Some(current_version()));
    assert_eq!(read_pending(&sandbox.data), None);
    assert_eq!(
        report_healthy(&sandbox.data),
        None,
        "annoncée une seule fois"
    );
    assert!(!pending.backup.exists());
    assert!(!db_backup_dir(&sandbox.data).exists());
    assert_eq!(Sandbox::read(&sandbox.target), "nouvelle");
}

#[test]
fn repeated_failed_starts_roll_back_files_and_database() {
    let sandbox = Sandbox::new("rollback");
    std::fs::write(sandbox.data.join("abcom.db"), "avant migration").unwrap();
    let pending = sandbox.install_current();
    for expected in 1..=MAX_FAILED_STARTS {
        assert_eq!(on_startup(&sandbox.data, &[]).unwrap(), Startup::Continue);
        assert_eq!(read_pending(&sandbox.data).unwrap().failed_starts, expected);
        // La nouvelle version « migre » la base puis plante avant d'être saine.
        std::fs::write(sandbox.data.join("abcom.db"), "migrée").unwrap();
    }
    // Troisième démarrage : retour arrière. Le relancement échoue ici (fichier non exécutable),
    // ce qui laisse le test sans processus fils.
    on_startup(&sandbox.data, &[]).unwrap();
    assert_eq!(Sandbox::read(&sandbox.target), "ancienne");
    assert_eq!(
        Sandbox::read(&sibling(&sandbox.target, "failed")),
        "nouvelle"
    );
    assert!(!pending.backup.exists());
    assert_eq!(
        Sandbox::read(&sandbox.data.join("abcom.db")),
        "avant migration"
    );
    assert_eq!(read_pending(&sandbox.data), None);
    assert_eq!(failed_versions(&sandbox.data), vec![current_version()]);
    assert_eq!(take_rollback_notice(&sandbox.data), Some(current_version()));
    assert_eq!(
        take_rollback_notice(&sandbox.data),
        None,
        "annoncé une seule fois"
    );
}

#[test]
fn another_version_pending_is_left_to_the_running_backup() {
    let sandbox = Sandbox::new("other");
    let staged = sandbox.root.join("staged");
    std::fs::write(&staged, "nouvelle").unwrap();
    let newer = Version::parse("99.0.0").unwrap();
    install(&sandbox.kind(), &staged, &newer, &sandbox.data).unwrap();
    assert_eq!(on_startup(&sandbox.data, &[]).unwrap(), Startup::Continue);
    assert_eq!(read_pending(&sandbox.data).unwrap().failed_starts, 0);
    assert_eq!(report_healthy(&sandbox.data), None);
    assert!(read_pending(&sandbox.data).is_some());
}

#[test]
fn a_failed_snapshot_prevents_starting_the_migration() {
    let sandbox = Sandbox::new("backup-failed");
    let db = sandbox.data.join("abcom.db");
    std::fs::write(&db, "base intacte").unwrap();
    let pending = sandbox.install_current();
    std::fs::write(
        db_backup_dir(&sandbox.data),
        "fichier qui bloque le renommage",
    )
    .unwrap();

    assert!(on_startup(&sandbox.data, &[]).is_err());
    assert_eq!(read_pending(&sandbox.data), Some(pending));
    let staging =
        db_backup_dir(&sandbox.data).with_extension(format!("tmp-{}", std::process::id()));
    assert!(!staging.exists());
    assert_eq!(Sandbox::read(&db), "base intacte");
}

#[cfg(windows)]
#[test]
fn supervisor_waits_for_the_process_to_exit() {
    assert_eq!(
        windows::wait_for_shutdown(std::process::id(), Duration::from_millis(5))
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::TimedOut
    );

    let mut child = Command::new("cmd.exe")
        .args(["/D", "/C", "exit"])
        .spawn()
        .unwrap();
    child.wait().unwrap();
    windows::wait_for_shutdown(child.id(), Duration::from_secs(1)).unwrap();
}

#[cfg(unix)]
#[test]
fn copying_across_volumes_keeps_bundle_layout_and_execute_bits() {
    use std::os::unix::fs::PermissionsExt;
    let sandbox = Sandbox::new("copy");
    let bundle = sandbox.root.join("Abcom.app/Contents/MacOS");
    std::fs::create_dir_all(&bundle).unwrap();
    let exe = bundle.join("abcom");
    std::fs::write(&exe, "binaire").unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let copy = sandbox.root.join("copie.app");
    copy_tree(&sandbox.root.join("Abcom.app"), &copy).unwrap();
    let copied = copy.join("Contents/MacOS/abcom");
    assert_eq!(Sandbox::read(&copied), "binaire");
    let mode = std::fs::metadata(&copied).unwrap().permissions().mode();
    assert_eq!(mode & 0o111, 0o111);
}
