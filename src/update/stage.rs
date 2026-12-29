//! Préparation d'une version vérifiée : extraction dans le dossier de l'application, puis
//! contrôle que le nouveau binaire démarre sur cette machine.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use semver::Version;

use super::install::InstallKind;

/// Le binaire doit répondre à `--version` dans ce délai.
const PREFLIGHT_TIMEOUT: Duration = Duration::from_secs(10);

/// Dossier de préparation d'une version, dans les données de l'application.
pub(crate) fn staging_dir(data_dir: &Path, version: &Version) -> PathBuf {
    data_dir.join("updates").join(version.to_string())
}

/// Retire les préparations des autres versions (abandonnées ou déjà installées).
pub(crate) fn clean_other_versions(data_dir: &Path, keep: Option<&Version>) {
    let Ok(entries) = std::fs::read_dir(data_dir.join("updates")) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(version) = name.to_str().and_then(|name| Version::parse(name).ok()) else {
            continue;
        };
        if keep == Some(&version) {
            continue;
        }
        if let Err(error) = std::fs::remove_dir_all(entry.path()) {
            tracing::warn!(%error, chemin = %entry.path().display(), "préparation non supprimée");
        }
    }
}

/// Extrait l'artefact vérifié ; renvoie ce qui remplacera l'installation (exe, .app, AppImage).
pub(crate) fn extract(kind: &InstallKind, artifact: &Path, into: &Path) -> Result<PathBuf, String> {
    match kind {
        InstallKind::Windows { .. } => extract_zip_member(artifact, "abcom.exe", into),
        InstallKind::MacBundle { .. } => system_tar(artifact, "Abcom.app", into),
        InstallKind::LinuxBinary { .. } => system_tar(artifact, "abcom", into),
        InstallKind::AppImage { .. } => {
            make_executable(artifact)?;
            Ok(artifact.to_path_buf())
        }
        InstallKind::Manual(_) => Err("installation manuelle".to_string()),
    }
}

/// Exécutable à lancer dans ce qui a été extrait.
pub(crate) fn executable(kind: &InstallKind, staged: &Path) -> PathBuf {
    match kind {
        InstallKind::MacBundle { .. } => staged.join("Contents/MacOS/abcom"),
        _ => staged.to_path_buf(),
    }
}

/// Le nouveau binaire doit démarrer ici et annoncer la version signée : détecte une mauvaise
/// architecture, une glibc trop récente ou une bibliothèque manquante avant tout remplacement.
pub(crate) fn preflight(binary: &Path, expected: &Version) -> Result<(), String> {
    let mut child = Command::new(binary)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("lancement impossible : {error}"))?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < PREFLIGHT_TIMEOUT => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("pas de réponse à --version".to_string());
            }
            Err(error) => return Err(error.to_string()),
        }
    };
    let mut output = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        use std::io::Read;
        let _ = stdout.read_to_string(&mut output);
    }
    let expected_line = format!("abcom {expected}");
    if status.success() && output.trim() == expected_line {
        Ok(())
    } else {
        Err(format!(
            "réponse inattendue à --version : {}",
            output.trim()
        ))
    }
}

fn extract_zip_member(archive: &Path, member: &str, into: &Path) -> Result<PathBuf, String> {
    let file = std::fs::File::open(archive).map_err(|error| error.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|error| error.to_string())?;
    let mut entry = zip
        .by_name(member)
        .map_err(|_| format!("{member} absent de l'archive"))?;
    let target = into.join(member);
    let mut output = std::fs::File::create(&target).map_err(|error| error.to_string())?;
    std::io::copy(&mut entry, &mut output).map_err(|error| error.to_string())?;
    Ok(target)
}

/// `tar` du système (macOS, Linux) : il conserve les droits et la signature du bundle. Seul le
/// membre attendu est extrait, dans un dossier neuf.
fn system_tar(archive: &Path, member: &str, into: &Path) -> Result<PathBuf, String> {
    let status = Command::new("tar")
        .arg("-xzf")
        .arg(archive)
        .arg("-C")
        .arg(into)
        .arg(member)
        .stdin(Stdio::null())
        .status()
        .map_err(|error| format!("tar : {error}"))?;
    let target = into.join(member);
    if status.success() && target.exists() {
        Ok(target)
    } else {
        Err(format!("extraction de {member} impossible"))
    }
}

fn make_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
            .map_err(|error| error.to_string())?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(test)]
#[path = "../tests/test_update_stage.rs"]
mod tests;
