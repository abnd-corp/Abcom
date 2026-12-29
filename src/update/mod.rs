//! Mise à jour automatique depuis les releases GitHub : recherche, téléchargement, vérification de
//! la signature et préparation. Rien n'est exécuté ni extrait avant la vérification.

pub mod apply;
pub(crate) mod fetch;
pub(crate) mod install;
pub(crate) mod release;
pub(crate) mod signature;
pub mod source;
pub(crate) mod stage;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use semver::Version;
use tokio::sync::{mpsc, watch};

use install::InstallKind;
pub use install::ManualReason;

/// Une recherche toutes les 6 h, ± 30 min pour étaler les postes d'un même réseau.
const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 3600);
const CHECK_JITTER_SECS: u64 = 3600;
/// Une version dont la préparation échoue autant de fois est écartée jusqu'à la suivante.
const MAX_ATTEMPTS: u32 = 3;

/// État présenté à l'interface.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum UpdateStatus {
    /// Pas encore de recherche, ou mises à jour automatiques coupées.
    #[default]
    Idle,
    Checking,
    UpToDate,
    Downloading {
        version: String,
        percent: u8,
    },
    /// Version vérifiée et installée : elle s'ouvre au prochain lancement ou au redémarrage.
    Ready {
        version: String,
        page: String,
    },
    /// Version disponible que l'utilisateur installe lui-même.
    Manual {
        version: String,
        page: String,
        reason: ManualReason,
    },
    Failed(String),
}

enum Command {
    CheckNow,
    SetEnabled(bool),
}

/// Accès de l'interface au processus de mise à jour.
pub struct UpdateHandle {
    status: watch::Receiver<UpdateStatus>,
    commands: mpsc::UnboundedSender<Command>,
}

impl UpdateHandle {
    pub fn status(&self) -> UpdateStatus {
        self.status.borrow().clone()
    }

    pub fn check_now(&self) {
        let _ = self.commands.send(Command::CheckNow);
    }

    pub fn set_enabled(&self, enabled: bool) {
        let _ = self.commands.send(Command::SetEnabled(enabled));
    }

    /// État figé, pour les tests d'interface.
    #[cfg(test)]
    pub(crate) fn fixed(status: UpdateStatus) -> Self {
        let (_, status) = watch::channel(status);
        let (commands, _) = mpsc::unbounded_channel();
        Self { status, commands }
    }
}

/// Lance la recherche périodique ; `wake` réveille l'interface à chaque changement d'état.
pub fn spawn(
    runtime: &tokio::runtime::Handle,
    data_dir: PathBuf,
    enabled: bool,
    wake: impl Fn() + Send + Sync + 'static,
) -> UpdateHandle {
    let (status_tx, status) = watch::channel(UpdateStatus::Idle);
    let (commands, receiver) = mpsc::unbounded_channel();
    let reporter = Reporter {
        status: Arc::new(status_tx),
        wake: Arc::new(wake),
    };
    runtime.spawn(run(receiver, reporter, data_dir, enabled));
    UpdateHandle { status, commands }
}

/// Publie l'état et réveille l'interface ; partagé avec le fil du téléchargement.
#[derive(Clone)]
struct Reporter {
    status: Arc<watch::Sender<UpdateStatus>>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Reporter {
    fn set(&self, status: UpdateStatus) {
        self.status.send_replace(status);
        (self.wake)();
    }
}

async fn run(
    mut commands: mpsc::UnboundedReceiver<Command>,
    reporter: Reporter,
    data_dir: PathBuf,
    mut enabled: bool,
) {
    let kind = InstallKind::detect();
    tracing::info!(?kind, "mise à jour automatique");
    let mut client = Some(fetch::Client::new());
    let mut attempts: Vec<(Version, u32)> = Vec::new();
    let (first_delay, _) = source::check_delays();
    let mut next = tokio::time::Instant::now() + first_delay;
    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(next), if enabled => {}
            command = commands.recv() => match command {
                None => return,
                Some(Command::CheckNow) => {}
                Some(Command::SetEnabled(value)) => {
                    enabled = value;
                    if !enabled {
                        reporter.set(UpdateStatus::Idle);
                    }
                    next = tokio::time::Instant::now();
                    continue;
                }
            },
        }
        // Tant que ce démarrage n'est pas confirmé, conserver la version et la base de secours.
        if apply::read_pending(&data_dir)
            .is_some_and(|pending| pending.version == release::current_version())
        {
            next = tokio::time::Instant::now() + apply::HEALTHY_AFTER;
            continue;
        }
        reporter.set(UpdateStatus::Checking);
        let job = Job {
            client: client.take().unwrap_or_else(fetch::Client::new),
            kind: kind.clone(),
            data_dir: data_dir.clone(),
            skipped: [skipped(&attempts), apply::failed_versions(&data_dir)].concat(),
            reporter: reporter.clone(),
        };
        let wait = match tokio::task::spawn_blocking(move || job.check()).await {
            Ok((returned, outcome)) => {
                client = Some(returned);
                match outcome {
                    Ok(status) => {
                        reporter.set(status);
                        None
                    }
                    Err(failure) => {
                        tracing::warn!(erreur = %failure.message, "mise à jour non préparée");
                        if let Some(version) = failure.version {
                            record_attempt(&mut attempts, version);
                        }
                        reporter.set(UpdateStatus::Failed(failure.message));
                        failure.retry_after
                    }
                }
            }
            Err(error) => {
                reporter.set(UpdateStatus::Failed(error.to_string()));
                None
            }
        };
        next = tokio::time::Instant::now() + wait.unwrap_or_else(next_interval);
    }
}

fn skipped(attempts: &[(Version, u32)]) -> Vec<Version> {
    attempts
        .iter()
        .filter(|(_, count)| *count >= MAX_ATTEMPTS)
        .map(|(version, _)| version.clone())
        .collect()
}

fn record_attempt(attempts: &mut Vec<(Version, u32)>, version: Version) {
    match attempts.iter_mut().find(|(known, _)| *known == version) {
        Some((_, count)) => *count += 1,
        None => attempts.push((version, 1)),
    }
}

/// Banc d'essai : intervalle court et fixe ; production : 6 h étalées sur une heure.
fn next_interval() -> Duration {
    if source::local_server_allowed() {
        source::check_delays().1
    } else {
        interval_with_jitter()
    }
}

fn interval_with_jitter() -> Duration {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.subsec_nanos() as u64)
        .unwrap_or(0);
    CHECK_INTERVAL - Duration::from_secs(CHECK_JITTER_SECS / 2)
        + Duration::from_secs(seed % CHECK_JITTER_SECS)
}

/// Échec d'une recherche : la version en cause compte un essai de plus.
struct Failure {
    message: String,
    version: Option<Version>,
    retry_after: Option<Duration>,
}

impl Failure {
    fn new(message: impl Into<String>, version: Option<&Version>) -> Self {
        Self {
            message: message.into(),
            version: version.cloned(),
            retry_after: None,
        }
    }
}

/// Une recherche complète, dans un fil bloquant (HTTP, disque, processus).
struct Job {
    client: fetch::Client,
    kind: InstallKind,
    data_dir: PathBuf,
    skipped: Vec<Version>,
    reporter: Reporter,
}

impl Job {
    fn check(mut self) -> (fetch::Client, Result<UpdateStatus, Failure>) {
        let outcome = self.find_and_prepare();
        (self.client, outcome)
    }

    fn find_and_prepare(&mut self) -> Result<UpdateStatus, Failure> {
        // Une seule mise à jour en attente : la copie de secours doit rester la version qui tourne.
        if let Some(pending) = apply::read_pending(&self.data_dir) {
            if pending.version != release::current_version() {
                return Ok(ready(&pending.version));
            }
        }
        let releases = self.client.releases().map_err(|error| Failure {
            retry_after: match error {
                fetch::FetchError::RateLimited(wait) => Some(wait),
                _ => None,
            },
            ..Failure::new(error.to_string(), None)
        })?;
        let current = release::current_version();
        let kind = &self.kind;
        let artifact = |_: &Version| kind.artifact_name().unwrap_or_default();
        let automatic = !matches!(kind, InstallKind::Manual(_));
        let name_for: Option<&dyn Fn(&Version) -> String> = automatic.then_some(&artifact);
        let Some(candidate) = release::pick(&releases, &current, name_for, &self.skipped) else {
            stage::clean_other_versions(&self.data_dir, None);
            return Ok(UpdateStatus::UpToDate);
        };
        let version = candidate.version.to_string();
        let Some((artifact, signature)) = candidate.files else {
            let InstallKind::Manual(reason) = kind else {
                unreachable!("une installation automatique exige ses fichiers");
            };
            return Ok(UpdateStatus::Manual {
                version,
                page: candidate.page,
                reason: reason.clone(),
            });
        };
        stage::clean_other_versions(&self.data_dir, Some(&candidate.version));
        let dir = stage::staging_dir(&self.data_dir, &candidate.version);
        let fail = |message| Failure::new(message, Some(&candidate.version));
        let staged = match read_ready_marker(&dir) {
            Some(staged) => staged,
            None => self
                .prepare(&candidate.version, &artifact, &signature, &dir)
                .map_err(fail)?,
        };
        apply::install(kind, &staged, &candidate.version, &self.data_dir).map_err(fail)?;
        Ok(UpdateStatus::Ready {
            version,
            page: candidate.page,
        })
    }

    /// Télécharge, vérifie, extrait et essaie la version ; le marqueur n'est écrit qu'à la fin.
    fn prepare(
        &self,
        version: &Version,
        artifact: &release::Asset,
        signature: &release::Asset,
        dir: &Path,
    ) -> Result<PathBuf, String> {
        let _ = std::fs::remove_dir_all(dir);
        create_private_dir(dir)?;
        let downloads = dir.join("download");
        create_private_dir(&downloads)?;

        let signature_path = downloads.join(&signature.name);
        self.client
            .download(signature, &signature_path, &|_| {})
            .map_err(|error| error.to_string())?;
        let artifact_path = downloads.join(&artifact.name);
        let total = artifact.size.max(1);
        let label = version.to_string();
        // Un état par point de pourcentage, pas un par bloc reçu.
        let last_percent = std::cell::Cell::new(u8::MAX);
        self.client
            .download(artifact, &artifact_path, &|received| {
                let percent = (received.saturating_mul(100) / total).min(100) as u8;
                if last_percent.replace(percent) != percent {
                    self.reporter.set(UpdateStatus::Downloading {
                        version: label.clone(),
                        percent,
                    });
                }
            })
            .map_err(|error| error.to_string())?;

        let downloaded = Downloaded {
            artifact: &artifact_path,
            signature: &signature_path,
            name: &artifact.name,
        };
        let staged = stage_verified(
            &self.kind,
            &signature::trusted_keys(),
            version,
            &downloaded,
            dir,
        )?;
        tracing::info!(%version, "mise à jour prête");
        Ok(staged)
    }
}

fn ready(version: &Version) -> UpdateStatus {
    UpdateStatus::Ready {
        version: version.to_string(),
        page: format!("https://github.com/abnd-corp/Abcom/releases/tag/v{version}"),
    }
}

/// Fichiers téléchargés d'une version, pas encore vérifiés.
pub(crate) struct Downloaded<'a> {
    pub(crate) artifact: &'a Path,
    pub(crate) signature: &'a Path,
    pub(crate) name: &'a str,
}

/// Vérifie la signature, puis seulement extrait et essaie le binaire ; le marqueur « prête »
/// n'est écrit qu'à la fin.
pub(crate) fn stage_verified(
    kind: &InstallKind,
    keys: &[signature::PublicKey],
    version: &Version,
    downloaded: &Downloaded,
    dir: &Path,
) -> Result<PathBuf, String> {
    verify(
        keys,
        downloaded.signature,
        downloaded.artifact,
        version,
        downloaded.name,
    )?;
    let extracted = dir.join("app");
    create_private_dir(&extracted)?;
    let staged = stage::extract(kind, downloaded.artifact, &extracted)?;
    stage::preflight(&stage::executable(kind, &staged), version)?;
    write_ready_marker(dir, &staged)?;
    Ok(staged)
}

/// Signature valide d'une clé de confiance, et commentaire signé égal à celui attendu.
pub(crate) fn verify(
    keys: &[signature::PublicKey],
    signature: &Path,
    artifact: &Path,
    version: &Version,
    name: &str,
) -> Result<(), String> {
    let text = std::fs::read_to_string(signature).map_err(|error| error.to_string())?;
    let parsed = signature::SignatureFile::parse(&text).map_err(|error| error.to_string())?;
    let expected = format!("abcom {version} {name}");
    if parsed.trusted_comment() != expected {
        return Err(format!(
            "commentaire signé inattendu : {}",
            parsed.trusted_comment()
        ));
    }
    let file = std::fs::File::open(artifact).map_err(|error| error.to_string())?;
    parsed.verify(keys, file).map_err(|error| error.to_string())
}

const READY_MARKER: &str = "ready";

fn read_ready_marker(dir: &Path) -> Option<PathBuf> {
    let staged = PathBuf::from(std::fs::read_to_string(dir.join(READY_MARKER)).ok()?.trim());
    staged.exists().then_some(staged)
}

fn write_ready_marker(dir: &Path, staged: &Path) -> Result<(), String> {
    std::fs::write(dir.join(READY_MARKER), staged.to_string_lossy().as_bytes())
        .map_err(|error| error.to_string())
}

/// Dossier réservé à l'utilisateur : rien ne doit pouvoir y glisser un autre fichier.
fn create_private_dir(dir: &Path) -> Result<(), String> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir).map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "../tests/test_update_mod.rs"]
mod tests;
