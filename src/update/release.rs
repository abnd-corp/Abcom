//! Releases GitHub : lecture de la liste et choix de la version à installer.

use semver::Version;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Release {
    pub(crate) tag_name: String,
    #[serde(default)]
    pub(crate) draft: bool,
    pub(crate) html_url: String,
    #[serde(default)]
    pub(crate) assets: Vec<Asset>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub(crate) struct Asset {
    pub(crate) name: String,
    pub(crate) size: u64,
    pub(crate) browser_download_url: String,
}

/// Version proposée, avec son artefact et sa signature quand l'installation est automatique.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Candidate {
    pub(crate) version: Version,
    pub(crate) page: String,
    pub(crate) files: Option<(Asset, Asset)>,
}

/// Version de ce binaire.
pub(crate) fn current_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("version de Cargo.toml au format SemVer")
}

/// `v1.0.0-beta.4` → 1.0.0-beta.4 ; tout autre tag est ignoré.
pub(crate) fn tag_version(tag: &str) -> Option<Version> {
    Version::parse(tag.strip_prefix('v')?).ok()
}

/// Une installation en préversion suit les préversions ; une version stable, les stables seules.
fn same_channel(current: &Version, candidate: &Version) -> bool {
    !current.pre.is_empty() || candidate.pre.is_empty()
}

/// Plus haute version strictement supérieure, du même canal, hors brouillons et versions écartées.
/// Avec `artifact`, la release doit publier ce fichier et sa signature `.minisig` : une release
/// en cours de publication est ignorée jusqu'à la recherche suivante.
pub(crate) fn pick(
    releases: &[Release],
    current: &Version,
    artifact: Option<&dyn Fn(&Version) -> String>,
    skipped: &[Version],
) -> Option<Candidate> {
    releases
        .iter()
        .filter(|release| !release.draft)
        .filter_map(|release| Some((tag_version(&release.tag_name)?, release)))
        .filter(|(version, _)| {
            version > current && same_channel(current, version) && !skipped.contains(version)
        })
        .filter_map(|(version, release)| {
            let files = match artifact {
                Some(name_for) => {
                    let name = name_for(&version);
                    let signature = format!("{name}.minisig");
                    let find = |wanted: &str| release.assets.iter().find(|a| a.name == wanted);
                    Some((find(&name)?.clone(), find(&signature)?.clone()))
                }
                None => None,
            };
            Some(Candidate {
                version,
                page: release.html_url.clone(),
                files,
            })
        })
        .max_by(|a, b| a.version.cmp(&b.version))
}

#[cfg(test)]
#[path = "../tests/test_update_release.rs"]
mod tests;
