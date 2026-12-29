//! Accès HTTPS aux releases GitHub, sans jeton ni identifiant. Les redirections ne mènent qu'à
//! GitHub, les tailles sont bornées et les fichiers s'écrivent en flux.

use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use super::release::{Asset, Release};

/// Liste des releases : quelques dizaines de Ko en pratique.
const MAX_LISTING_BYTES: u64 = 4 * 1024 * 1024;
/// Plafond absolu d'un artefact, quelle que soit la taille annoncée.
const MAX_ARTIFACT_BYTES: u64 = 300 * 1024 * 1024;
const MAX_REDIRECTS: usize = 5;

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum FetchError {
    /// Quota de l'API atteint : réessayer après ce délai.
    RateLimited(Duration),
    Status(u16),
    Network(String),
    Invalid(String),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RateLimited(wait) => {
                write!(
                    f,
                    "quota GitHub atteint, nouvel essai dans {} min",
                    wait.as_secs() / 60 + 1
                )
            }
            Self::Status(code) => write!(f, "réponse HTTP {code}"),
            Self::Network(error) => write!(f, "réseau : {error}"),
            Self::Invalid(error) => write!(f, "réponse invalide : {error}"),
        }
    }
}

/// Client des releases ; garde l'ETag de la dernière liste pour les requêtes conditionnelles.
pub(crate) struct Client {
    agent: ureq::Agent,
    listing: Option<(String, Vec<Release>)>,
}

impl Client {
    pub(crate) fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .https_only(!super::source::local_server_allowed())
            .http_status_as_error(false)
            // Chaque saut est contrôlé par `allowed_redirect`.
            .max_redirects(0)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_recv_body(Some(Duration::from_secs(600)))
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
            listing: None,
        }
    }

    /// Dix dernières releases ; un 304 réutilise la liste précédente.
    pub(crate) fn releases(&mut self) -> Result<Vec<Release>, FetchError> {
        let mut request = self
            .agent
            .get(&super::source::releases_url())
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header("User-Agent", user_agent());
        if let Some((etag, _)) = &self.listing {
            request = request.header("If-None-Match", etag);
        }
        let response = request
            .call()
            .map_err(|error| FetchError::Network(error.to_string()))?;
        let status = response.status().as_u16();
        if status == 304 {
            if let Some((_, releases)) = &self.listing {
                return Ok(releases.clone());
            }
        }
        if let Some(wait) = rate_limit_wait(status, response.headers()) {
            return Err(FetchError::RateLimited(wait));
        }
        if status != 200 {
            return Err(FetchError::Status(status));
        }
        let etag = header(response.headers(), "etag");
        let body = response
            .into_body()
            .into_with_config()
            .limit(MAX_LISTING_BYTES)
            .read_to_string()
            .map_err(|error| FetchError::Network(error.to_string()))?;
        let releases: Vec<Release> =
            serde_json::from_str(&body).map_err(|error| FetchError::Invalid(error.to_string()))?;
        if let Some(etag) = etag {
            self.listing = Some((etag, releases.clone()));
        }
        Ok(releases)
    }

    /// Télécharge `asset` dans `destination`, en suivant les redirections autorisées.
    /// `progress` reçoit le nombre d'octets reçus.
    pub(crate) fn download(
        &self,
        asset: &Asset,
        destination: &Path,
        progress: &dyn Fn(u64),
    ) -> Result<(), FetchError> {
        if asset.size > MAX_ARTIFACT_BYTES {
            return Err(FetchError::Invalid(format!(
                "{} trop volumineux",
                asset.name
            )));
        }
        let mut url = asset.browser_download_url.clone();
        for _ in 0..=MAX_REDIRECTS {
            if !allowed_url(&url) {
                return Err(FetchError::Invalid(format!("adresse refusée : {url}")));
            }
            let response = self
                .agent
                .get(&url)
                .header("User-Agent", user_agent())
                .header("Accept", "application/octet-stream")
                .call()
                .map_err(|error| FetchError::Network(error.to_string()))?;
            let status = response.status().as_u16();
            if (300..400).contains(&status) {
                url = header(response.headers(), "location")
                    .ok_or_else(|| FetchError::Invalid("redirection sans destination".into()))?;
                continue;
            }
            if status != 200 {
                return Err(FetchError::Status(status));
            }
            let reader = response
                .into_body()
                .into_with_config()
                // ureq refuse un corps qui atteint la limite : un octet de marge, la taille exacte
                // est contrôlée par `write_exactly`.
                .limit(asset.size + 1)
                .reader();
            return write_exactly(reader, destination, asset.size, progress);
        }
        Err(FetchError::Invalid("trop de redirections".into()))
    }
}

fn user_agent() -> String {
    format!("Abcom/{}", super::source::version())
}

fn header(headers: &ureq::http::HeaderMap, name: &str) -> Option<String> {
    headers.get(name)?.to_str().ok().map(str::to_string)
}

/// HTTPS vers GitHub uniquement : `github.com` ou un de ses domaines de fichiers. Le banc
/// d'essai ajoute son serveur HTTP local.
pub(crate) fn allowed_url(url: &str) -> bool {
    let Ok(uri) = url.parse::<ureq::http::Uri>() else {
        return false;
    };
    let host = uri.host().unwrap_or_default().to_ascii_lowercase();
    if super::source::local_server_allowed()
        && uri.scheme_str() == Some("http")
        && (host == "127.0.0.1" || host == "localhost")
    {
        return true;
    }
    uri.scheme_str() == Some("https")
        && uri.port().is_none()
        && (host == "github.com"
            || host == "api.github.com"
            || host.ends_with(".githubusercontent.com"))
}

/// Délai imposé par GitHub sur un 403 ou un 429 de quota, d'après `retry-after` ou
/// `x-ratelimit-reset` ; un 403 sans ces en-têtes reste une erreur ordinaire.
pub(crate) fn rate_limit_wait(status: u16, headers: &ureq::http::HeaderMap) -> Option<Duration> {
    if status != 403 && status != 429 {
        return None;
    }
    if let Some(seconds) = header(headers, "retry-after").and_then(|v| v.parse::<u64>().ok()) {
        return Some(Duration::from_secs(seconds));
    }
    let exhausted = header(headers, "x-ratelimit-remaining").as_deref() == Some("0");
    let reset = header(headers, "x-ratelimit-reset").and_then(|v| v.parse::<u64>().ok())?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    (exhausted || status == 429).then(|| Duration::from_secs(reset.saturating_sub(now).max(60)))
}

/// Écrit le flux sur le disque ; une taille différente de l'annonce est une erreur.
fn write_exactly(
    mut reader: impl Read,
    destination: &Path,
    expected: u64,
    progress: &dyn Fn(u64),
) -> Result<(), FetchError> {
    let io = |error: std::io::Error| FetchError::Network(error.to_string());
    let mut file = std::fs::File::create(destination).map_err(io)?;
    let mut buffer = vec![0u8; 256 * 1024];
    let mut received = 0u64;
    loop {
        let read = reader.read(&mut buffer).map_err(io)?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read]).map_err(io)?;
        received += read as u64;
        progress(received);
    }
    file.sync_all().map_err(io)?;
    if received != expected {
        return Err(FetchError::Invalid(format!(
            "{received} octets reçus au lieu de {expected}"
        )));
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/test_update_fetch.rs"]
mod tests;
