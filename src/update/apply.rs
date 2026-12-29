//! Installation d'une version préparée, au même chemin et sans droits administrateur, puis
//! redémarrage supervisé par l'ancienne version, qui revient en arrière si la nouvelle échoue.
//!
//! Renommer un exécutable en cours d'exécution est permis sur les trois systèmes : l'installation
//! actuelle devient une copie de secours cachée, la nouvelle prend sa place, et le processus en
//! cours continue avec l'ancien fichier. Le lancement suivant ouvre donc la nouvelle version, même
//! sans redémarrage demandé.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use semver::Version;

use super::install::InstallKind;
use super::release::current_version;

/// Argument interne du superviseur : `--update-supervise <pid> <exécutable> [arguments…]`.
pub const SUPERVISE_FLAG: &str = "--update-supervise";
/// Démarrages ratés d'une nouvelle version avant qu'elle ne se remplace par l'ancienne.
const MAX_FAILED_STARTS: u32 = 2;
/// Après ce délai de fonctionnement, la nouvelle version est considérée saine.
pub const HEALTHY_AFTER: Duration = Duration::from_secs(10);
/// Le superviseur attend l'arrêt de l'ancienne version, puis la santé de la nouvelle.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(30);
const HEALTH_WAIT: Duration = Duration::from_secs(90);

/// Mise à jour installée mais pas encore démarrée avec succès.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Pending {
    pub(crate) version: Version,
    /// Version remplacée, à réannoncer au système après un retour arrière.
    pub(crate) previous: Version,
    /// Fichier ou bundle remplacé, et sa copie de secours (l'ancienne version).
    pub(crate) target: PathBuf,
    pub(crate) backup: PathBuf,
    /// Exécutables à lancer dans l'un et l'autre.
    pub(crate) launch: PathBuf,
    pub(crate) backup_launch: PathBuf,
    pub(crate) failed_starts: u32,
}

impl Pending {
    fn to_text(&self) -> String {
        format!(
            "version={}\nprevious={}\ntarget={}\nbackup={}\nlaunch={}\nbackup_launch={}\nfailed_starts={}\n",
            self.version,
            self.previous,
            self.target.display(),
            self.backup.display(),
            self.launch.display(),
            self.backup_launch.display(),
            self.failed_starts
        )
    }

    fn from_text(text: &str) -> Option<Self> {
        let field = |key: &str| {
            text.lines()
                .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        };
        Some(Self {
            version: Version::parse(field("version")?).ok()?,
            previous: Version::parse(field("previous")?).ok()?,
            target: field("target")?.into(),
            backup: field("backup")?.into(),
            launch: field("launch")?.into(),
            backup_launch: field("backup_launch")?.into(),
            failed_starts: field("failed_starts")?.parse().ok()?,
        })
    }
}

fn updates_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("updates")
}

fn pending_path(data_dir: &Path) -> PathBuf {
    updates_dir(data_dir).join("pending")
}

pub(crate) fn read_pending(data_dir: &Path) -> Option<Pending> {
    Pending::from_text(&std::fs::read_to_string(pending_path(data_dir)).ok()?)
}

fn write_pending(data_dir: &Path, pending: &Pending) -> Result<(), String> {
    std::fs::create_dir_all(updates_dir(data_dir)).map_err(|e| e.to_string())?;
    std::fs::write(pending_path(data_dir), pending.to_text()).map_err(|e| e.to_string())
}

fn clear_pending(data_dir: &Path) {
    let _ = std::fs::remove_file(pending_path(data_dir));
}

/// Versions revenues en arrière : écartées jusqu'à la suivante.
pub(crate) fn failed_versions(data_dir: &Path) -> Vec<Version> {
    std::fs::read_to_string(updates_dir(data_dir).join("failed"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| Version::parse(line.trim()).ok())
        .collect()
}

fn record_failed_version(data_dir: &Path, version: &Version) {
    let mut versions = failed_versions(data_dir);
    if !versions.contains(version) {
        versions.push(version.clone());
    }
    let text: String = versions.iter().map(|v| format!("{v}\n")).collect();
    let _ = std::fs::create_dir_all(updates_dir(data_dir));
    let _ = std::fs::write(updates_dir(data_dir).join("failed"), text);
}

/// Copie de secours cachée, à côté de la cible : même volume, donc un simple renommage.
pub(crate) fn sibling(target: &Path, suffix: &str) -> PathBuf {
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    target.with_file_name(format!(".{name}.{suffix}"))
}

/// Remplace l'installation par `staged` ; la version courante reste en copie de secours.
pub(crate) fn install(
    kind: &InstallKind,
    staged: &Path,
    version: &Version,
    data_dir: &Path,
) -> Result<Pending, String> {
    let target = kind
        .replaced_path()
        .ok_or("installation manuelle")?
        .to_path_buf();
    let backup = sibling(&target, "old");
    let incoming = sibling(&target, "new");
    remove_any(&incoming);
    move_path(staged, &incoming)?;
    remove_any(&backup);
    swap_in(&target, &incoming, &backup)?;
    let launch_in = |root: &Path| super::stage::executable(kind, root);
    let pending = Pending {
        version: version.clone(),
        previous: current_version(),
        launch: launch_in(&target),
        backup_launch: launch_in(&backup),
        target,
        backup,
        failed_starts: 0,
    };
    write_pending(data_dir, &pending)?;
    #[cfg(windows)]
    if matches!(
        kind,
        InstallKind::Windows {
            installer: true,
            ..
        }
    ) {
        windows::set_display_version(version);
    }
    tracing::info!(%version, cible = %pending.target.display(), "mise à jour installée");
    Ok(pending)
}

/// `target` → `backup`, puis `incoming` → `target`. Si la seconde étape échoue, la première est
/// défaite : il reste toujours une version complète à l'emplacement d'origine.
fn swap_in(target: &Path, incoming: &Path, backup: &Path) -> Result<(), String> {
    rename_retrying(target, backup)?;
    if let Err(error) = rename_retrying(incoming, target) {
        let _ = rename_retrying(backup, target);
        return Err(error);
    }
    Ok(())
}

/// Un antivirus peut verrouiller un fichier neuf un instant : quelques essais espacés.
fn rename_retrying(from: &Path, to: &Path) -> Result<(), String> {
    let mut last = None;
    for _ in 0..5 {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(error) => last = Some(error),
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(format!(
        "renommage de {} impossible : {}",
        from.display(),
        last.map(|e| e.to_string()).unwrap_or_default()
    ))
}

/// Déplace un fichier ou un dossier ; d'un volume à l'autre, copie puis supprime.
fn move_path(from: &Path, to: &Path) -> Result<(), String> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_tree(from, to).map_err(|e| format!("copie vers {} : {e}", to.display()))?;
    remove_any(from);
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        // `fs::copy` conserve les droits, donc le bit exécutable.
        std::fs::copy(from, to).map(|_| ())
    }
}

fn remove_any(path: &Path) {
    let _ = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
}

/// Ce que doit faire `main` après le contrôle de démarrage.
#[derive(Debug, Eq, PartialEq)]
pub enum Startup {
    Continue,
    /// La version précédente a été restaurée et relancée : ce processus s'arrête.
    RolledBack,
}

/// Au démarrage de l'instance principale, avant la base : sauvegarde la base avant la première
/// migration d'une nouvelle version, compte ses démarrages ratés et revient en arrière au-delà.
pub fn on_startup(data_dir: &Path, args: &[String]) -> Result<Startup, String> {
    remove_leftovers(data_dir);
    let Some(mut pending) = read_pending(data_dir) else {
        return Ok(Startup::Continue);
    };
    if pending.version != current_version() {
        // La copie de secours tourne (superviseur ou retour arrière) : rien à compter ici.
        return Ok(Startup::Continue);
    }
    if pending.failed_starts == 0 && !db_backup_dir(data_dir).is_dir() {
        backup_database(data_dir)
            .map_err(|error| format!("sauvegarde de la base avant la mise à jour : {error}"))?;
    }
    if pending.failed_starts >= MAX_FAILED_STARTS {
        tracing::error!(version = %pending.version, "démarrages ratés : retour à la version précédente");
        return Ok(
            match rollback(data_dir, &pending).and_then(|()| relaunch(&pending.launch, args)) {
                Ok(()) => Startup::RolledBack,
                Err(error) => {
                    tracing::error!(%error, "retour arrière impossible");
                    Startup::Continue
                }
            },
        );
    }
    pending.failed_starts += 1;
    write_pending(data_dir, &pending)?;
    Ok(Startup::Continue)
}

/// La nouvelle version a tenu : on oublie la mise à jour en attente et sa copie de secours.
/// Renvoie la version confirmée, pour l'annoncer une fois.
pub fn report_healthy(data_dir: &Path) -> Option<Version> {
    let pending = read_pending(data_dir)?;
    if pending.version != current_version() {
        return None;
    }
    clear_pending(data_dir);
    // Sous Windows, le superviseur tourne peut-être encore depuis la copie : elle partira au
    // prochain démarrage (`remove_leftovers`).
    remove_any(&pending.backup);
    remove_any(&db_backup_dir(data_dir));
    super::stage::clean_other_versions(data_dir, None);
    tracing::info!(version = %pending.version, "mise à jour confirmée");
    Some(pending.version)
}

fn rollback_notice_path(data_dir: &Path) -> PathBuf {
    updates_dir(data_dir).join("rolled-back")
}

/// Version annulée par le dernier retour arrière, à annoncer une seule fois.
pub fn take_rollback_notice(data_dir: &Path) -> Option<Version> {
    let path = rollback_notice_path(data_dir);
    let version = Version::parse(std::fs::read_to_string(&path).ok()?.trim()).ok();
    let _ = std::fs::remove_file(path);
    version
}

/// Restes d'une mise à jour terminée : copies de secours, fichiers entrants, versions refusées.
fn remove_leftovers(data_dir: &Path) {
    if read_pending(data_dir).is_some() {
        return;
    }
    let Some(target) = InstallKind::detect().replaced_path().map(Path::to_path_buf) else {
        return;
    };
    for suffix in ["old", "new", "failed"] {
        remove_any(&sibling(&target, suffix));
    }
}

fn db_backup_dir(data_dir: &Path) -> PathBuf {
    updates_dir(data_dir).join("database-before-update")
}

/// Base SQLite et journaux WAL : une migration n'est pas forcément lisible par l'ancienne version.
fn database_files(data_dir: &Path) -> Vec<PathBuf> {
    ["abcom.db", "abcom.db-wal", "abcom.db-shm"]
        .iter()
        .map(|name| data_dir.join(name))
        .filter(|path| path.is_file())
        .collect()
}

fn backup_database(data_dir: &Path) -> std::io::Result<()> {
    let dir = db_backup_dir(data_dir);
    if dir.try_exists()? {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "la destination de la sauvegarde existe déjà",
        ));
    }
    let staging = dir.with_extension(format!("tmp-{}", std::process::id()));
    // Une copie incomplète ne doit jamais pouvoir remplacer la base au retour arrière.
    remove_any(&staging);
    std::fs::create_dir_all(&staging)?;
    let result = (|| {
        for file in database_files(data_dir) {
            std::fs::copy(&file, staging.join(file.file_name().unwrap_or_default()))?;
        }
        std::fs::rename(&staging, &dir)
    })();
    if result.is_err() {
        remove_any(&staging);
    }
    result
}

fn restore_database(data_dir: &Path) -> std::io::Result<()> {
    let dir = db_backup_dir(data_dir);
    if !dir.is_dir() {
        return Ok(());
    }
    for file in database_files(data_dir) {
        std::fs::remove_file(file)?;
    }
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        std::fs::copy(entry.path(), data_dir.join(entry.file_name()))?;
    }
    std::fs::remove_dir_all(dir)
}

/// Remet l'ancienne version à sa place (la nouvelle est mise de côté) et restaure la base.
pub(crate) fn rollback(data_dir: &Path, pending: &Pending) -> Result<(), String> {
    let failed = sibling(&pending.target, "failed");
    remove_any(&failed);
    rename_retrying(&pending.target, &failed)?;
    if let Err(error) = rename_retrying(&pending.backup, &pending.target) {
        let _ = rename_retrying(&failed, &pending.target);
        return Err(error);
    }
    if let Err(error) = restore_database(data_dir) {
        tracing::error!(%error, "base non restaurée après le retour arrière");
    }
    // Sinon « Applications installées » et WinGet garderaient le numéro de la version refusée.
    #[cfg(windows)]
    if pending.target.with_file_name("unins000.exe").is_file() {
        windows::set_display_version(&pending.previous);
    }
    record_failed_version(data_dir, &pending.version);
    let _ = std::fs::write(rollback_notice_path(data_dir), pending.version.to_string());
    clear_pending(data_dir);
    tracing::warn!(version = %pending.version, "mise à jour annulée, version précédente restaurée");
    Ok(())
}

fn relaunch(exe: &Path, args: &[String]) -> Result<(), String> {
    Command::new(exe)
        .args(args)
        .spawn()
        .map(drop)
        .map_err(|e| format!("lancement de {} impossible : {e}", exe.display()))
}

/// « Redémarrer pour mettre à jour » : lance le superviseur depuis la copie de secours (l'ancienne
/// version, qui fonctionne) ; l'application doit ensuite se fermer normalement.
pub fn restart(data_dir: &Path, args: &[String]) -> Result<(), String> {
    let pending = read_pending(data_dir).ok_or("aucune mise à jour installée")?;
    let mut supervisor_args = vec![
        SUPERVISE_FLAG.to_string(),
        std::process::id().to_string(),
        pending.launch.to_string_lossy().into_owned(),
    ];
    supervisor_args.extend(args.iter().cloned());
    relaunch(&pending.backup_launch, &supervisor_args)
}

/// Mode superviseur, sans interface ni réseau : attend la fermeture de l'application, lance la
/// nouvelle version et revient en arrière si elle s'arrête en échec avant d'être saine.
pub fn supervise(data_dir: &Path, parent_pid: u32, exe: &Path, args: &[String]) {
    // Sous Windows, sonder le port depuis la copie de secours déclencherait le pare-feu.
    #[cfg(windows)]
    if let Err(error) = windows::wait_for_shutdown(parent_pid, SHUTDOWN_WAIT) {
        tracing::error!(%error, parent_pid, "l'ancienne version ne s'est pas arrêtée");
        return;
    }
    #[cfg(not(windows))]
    {
        let _ = parent_pid;
        wait_until_ports_free(SHUTDOWN_WAIT);
    }
    let mut child = match Command::new(exe).args(args).spawn() {
        Ok(child) => child,
        Err(error) => {
            tracing::error!(%error, "nouvelle version non lancée");
            roll_back_and_relaunch(data_dir, args);
            return;
        }
    };
    let started = Instant::now();
    while started.elapsed() < HEALTH_WAIT {
        let still_pending = read_pending(data_dir).is_some_and(|pending| pending.launch == exe);
        if !still_pending {
            return;
        }
        match child.try_wait() {
            Ok(Some(status)) if !status.success() => {
                tracing::error!(%status, "la nouvelle version s'est arrêtée en échec");
                roll_back_and_relaunch(data_dir, args);
                return;
            }
            // Fermée volontairement avant d'être déclarée saine : le compteur de démarrages
            // prendra le relais au prochain lancement.
            Ok(Some(_)) => return,
            _ => std::thread::sleep(Duration::from_millis(250)),
        }
    }
}

fn roll_back_and_relaunch(data_dir: &Path, args: &[String]) {
    let Some(pending) = read_pending(data_dir) else {
        return;
    };
    // Après le retour arrière, l'ancienne version est revenue à l'emplacement d'origine.
    match rollback(data_dir, &pending).and_then(|()| relaunch(&pending.launch, args)) {
        Ok(()) => {}
        Err(error) => tracing::error!(%error, "retour arrière impossible"),
    }
}

/// L'application libère ses ports en se fermant ; la nouvelle version ne pourrait pas écouter
/// avant (il n'y a pas d'instance unique).
#[cfg(not(windows))]
fn wait_until_ports_free(limit: Duration) {
    let port = crate::config::chat_port();
    let started = Instant::now();
    while started.elapsed() < limit {
        if std::net::TcpListener::bind(("0.0.0.0", port)).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    tracing::warn!(
        port,
        "port toujours occupé : lancement de la nouvelle version quand même"
    );
}

#[cfg(windows)]
mod windows {
    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{ERROR_INVALID_PARAMETER, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };

    pub(super) fn wait_for_shutdown(pid: u32, limit: Duration) -> io::Result<()> {
        // SAFETY : ouverture du processus par PID, avec le seul droit d'attente.
        let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        if process.is_null() {
            let error = io::Error::last_os_error();
            return if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
                // L'ancien processus est déjà sorti avant l'ouverture du handle.
                Ok(())
            } else {
                Err(error)
            };
        }
        // SAFETY : handle valide et possédé, renvoyé par OpenProcess.
        let process = unsafe { OwnedHandle::from_raw_handle(process) };
        let millis = limit.as_millis().min(u128::from(u32::MAX - 1)) as u32;
        // SAFETY : le handle reste valide pendant toute l'attente.
        match unsafe { WaitForSingleObject(process.as_raw_handle(), millis) } {
            WAIT_OBJECT_0 => Ok(()),
            WAIT_TIMEOUT => Err(io::Error::from(io::ErrorKind::TimedOut)),
            _ => Err(io::Error::last_os_error()),
        }
    }

    /// Paramètres → Applications et WinGet lisent la version de l'installation Inno.
    pub(super) fn set_display_version(version: &semver::Version) {
        let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
        let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\corp.abnd.abcom_is1");
        let name = wide("DisplayVersion");
        let value = wide(&version.to_string());
        // SAFETY : chaînes UTF-16 terminées par NUL, taille en octets NUL compris.
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        };
        if status != 0 {
            tracing::warn!(status, "version de l'installation Windows non mise à jour");
        }
    }
}

#[cfg(test)]
#[path = "../tests/test_update_apply.rs"]
mod tests;
