//! Type d'installation : ce qu'on remplace, quel artefact télécharger, ou pourquoi l'utilisateur
//! doit installer lui-même. Jamais de demande de droits administrateur.

use std::path::{Path, PathBuf};

/// Pourquoi une nouvelle version ne s'installe pas toute seule.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ManualReason {
    /// Gérée par Flatpak : `/app` est en lecture seule dans le bac à sable.
    Flatpak,
    /// Gérée par Nix : le store est en lecture seule.
    Nix,
    /// Lancée depuis l'image disque ou depuis un emplacement isolé par Gatekeeper.
    MacNotInApplications,
    /// Dossier d'installation non modifiable sans droits administrateur.
    ReadOnlyLocation,
    /// Paquet qui gère lui-même ses mises à jour (`ABCOM_UPDATE_EXPLANATION` à la compilation).
    Packaged(String),
    /// Binaire hors d'une installation connue (build depuis les sources).
    Unknown,
}

/// Installation remplaçable en place, sans droits administrateur.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum InstallKind {
    /// Exécutable Windows, installé par Inno Setup ou portable.
    Windows {
        exe: PathBuf,
        installer: bool,
    },
    /// Bundle `Abcom.app`.
    MacBundle {
        bundle: PathBuf,
    },
    /// Fichier AppImage (`$APPIMAGE`).
    AppImage {
        file: PathBuf,
    },
    /// Binaire de l'archive Linux (`~/.local/bin/abcom`).
    LinuxBinary {
        exe: PathBuf,
    },
    Manual(ManualReason),
}

impl InstallKind {
    /// Installation de ce processus.
    pub(crate) fn detect() -> Self {
        if let Some(explanation) = option_env!("ABCOM_UPDATE_EXPLANATION") {
            return Self::Manual(ManualReason::Packaged(explanation.to_string()));
        }
        let Ok(exe) = std::env::current_exe()
            .and_then(std::fs::canonicalize)
            .map(plain_path)
        else {
            return Self::Manual(ManualReason::Unknown);
        };
        let appimage = std::env::var_os("APPIMAGE").map(PathBuf::from);
        let kind = classify(&exe, appimage.as_deref(), crate::platform::in_flatpak());
        match kind.replaced_path() {
            Some(path) if !parent_writable(path) => Self::Manual(ManualReason::ReadOnlyLocation),
            _ => kind,
        }
    }

    /// Fichier ou dossier remplacé par la mise à jour.
    pub(crate) fn replaced_path(&self) -> Option<&Path> {
        match self {
            Self::Windows { exe, .. } | Self::LinuxBinary { exe } => Some(exe),
            Self::MacBundle { bundle } => Some(bundle),
            Self::AppImage { file } => Some(file),
            Self::Manual(_) => None,
        }
    }

    /// Nom de l'artefact de release pour cette installation et cette machine.
    pub(crate) fn artifact_name(&self) -> Option<String> {
        let arch = host_arch();
        match self {
            Self::Windows { .. } => Some(format!("abcom-windows-{arch}.zip")),
            Self::MacBundle { .. } => Some("abcom-macos-universal.tar.gz".to_string()),
            Self::AppImage { .. } => Some(format!("Abcom-{arch}.AppImage")),
            Self::LinuxBinary { .. } => Some(format!("abcom-linux-{arch}.tar.gz")),
            Self::Manual(_) => None,
        }
    }
}

/// `canonicalize` rend sous Windows `\\?\C:\…`. La nouvelle version, relancée par ce chemin, le
/// recopierait dans le démarrage automatique et l'icône des notifications.
pub(crate) fn plain_path(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path,
    }
}

/// Classement d'après le chemin de l'exécutable, sans accès au disque.
pub(crate) fn classify(exe: &Path, appimage: Option<&Path>, flatpak: bool) -> InstallKind {
    if flatpak {
        return InstallKind::Manual(ManualReason::Flatpak);
    }
    if exe.starts_with("/nix/store") {
        return InstallKind::Manual(ManualReason::Nix);
    }
    if cfg!(target_os = "macos") {
        let Some(bundle) = mac_bundle(exe) else {
            return InstallKind::Manual(ManualReason::Unknown);
        };
        let text = bundle.to_string_lossy();
        if text.starts_with("/Volumes/") || text.contains("/AppTranslocation/") {
            return InstallKind::Manual(ManualReason::MacNotInApplications);
        }
        return InstallKind::MacBundle { bundle };
    }
    if cfg!(windows) {
        let installer = exe
            .parent()
            .is_some_and(|dir| dir.join("unins000.exe").is_file());
        return InstallKind::Windows {
            exe: exe.to_path_buf(),
            installer,
        };
    }
    match appimage.filter(|path| path.is_absolute()) {
        Some(file) => InstallKind::AppImage {
            file: file.to_path_buf(),
        },
        None => InstallKind::LinuxBinary {
            exe: exe.to_path_buf(),
        },
    }
}

/// `…/Abcom.app/Contents/MacOS/abcom` → `…/Abcom.app`.
fn mac_bundle(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    let is_bundle = macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && bundle.extension()? == "app";
    is_bundle.then(|| bundle.to_path_buf())
}

/// Le remplacement crée un fichier à côté de la cible : on l'essaie vraiment.
fn parent_writable(path: &Path) -> bool {
    let Some(dir) = path.parent() else {
        return false;
    };
    let probe = dir.join(format!(".abcom-write-test-{}", std::process::id()));
    let writable = std::fs::File::create(&probe).is_ok();
    let _ = std::fs::remove_file(&probe);
    writable
}

/// Architecture de la machine, pas du processus : un binaire x86-64 émulé sous Windows ARM64
/// passe au binaire natif.
pub(crate) fn host_arch() -> &'static str {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::IMAGE_FILE_MACHINE_ARM64;
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, IsWow64Process2};
        let (mut process, mut native) = (0, 0);
        // SAFETY : pointeurs vers deux entiers locaux ; pseudo-handle du processus courant.
        let ok = unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, &mut native) };
        if ok != 0 && native == IMAGE_FILE_MACHINE_ARM64 {
            return "aarch64";
        }
    }
    std::env::consts::ARCH
}

#[cfg(test)]
#[path = "../tests/test_update_install.rs"]
mod tests;
