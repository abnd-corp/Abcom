use super::*;

fn asset(name: &str) -> Asset {
    Asset {
        name: name.to_string(),
        size: 10,
        browser_download_url: format!(
            "https://github.com/abnd-corp/Abcom/releases/download/x/{name}"
        ),
    }
}

fn release(tag: &str, assets: &[&str]) -> Release {
    Release {
        tag_name: tag.to_string(),
        draft: false,
        html_url: format!("https://github.com/abnd-corp/Abcom/releases/tag/{tag}"),
        assets: assets.iter().map(|name| asset(name)).collect(),
    }
}

fn v(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn linux(_: &Version) -> String {
    "abcom-linux-x86_64.tar.gz".to_string()
}

const FILES: [&str; 2] = [
    "abcom-linux-x86_64.tar.gz",
    "abcom-linux-x86_64.tar.gz.minisig",
];

#[test]
fn picks_the_highest_newer_release_with_semver_ordering() {
    let releases = [
        release("v1.0.0-beta.9", &FILES),
        release("v1.0.0-beta.10", &FILES),
        release("v1.0.0-beta.3", &FILES),
    ];
    let picked = pick(&releases, &v("1.0.0-beta.3"), Some(&linux), &[]).unwrap();
    assert_eq!(picked.version, v("1.0.0-beta.10"));
    let (artifact, signature) = picked.files.unwrap();
    assert_eq!(artifact.name, FILES[0]);
    assert_eq!(signature.name, FILES[1]);
}

#[test]
fn nothing_newer_means_no_candidate() {
    let releases = [release("v1.0.0-beta.3", &FILES), release("v0.9.0", &FILES)];
    assert_eq!(pick(&releases, &v("1.0.0-beta.3"), Some(&linux), &[]), None);
}

#[test]
fn drafts_skipped_versions_and_unsigned_or_partial_releases_are_ignored() {
    let mut draft = release("v1.0.0-beta.7", &FILES);
    draft.draft = true;
    let releases = [
        draft,
        release("v1.0.0-beta.6", &FILES),
        release("v1.0.0-beta.5", &[FILES[0]]),
        release("v1.0.0-beta.4", &FILES),
        release("pas-une-version", &FILES),
    ];
    let current = v("1.0.0-beta.3");
    let skipped = [v("1.0.0-beta.6")];
    let picked = pick(&releases, &current, Some(&linux), &skipped).unwrap();
    assert_eq!(picked.version, v("1.0.0-beta.4"));
}

#[test]
fn a_stable_install_ignores_prereleases_but_a_beta_follows_both() {
    let releases = [release("v1.1.0-beta.1", &FILES), release("v1.0.1", &FILES)];
    let stable = pick(&releases, &v("1.0.0"), Some(&linux), &[]).unwrap();
    assert_eq!(stable.version, v("1.0.1"));
    let beta = pick(&releases, &v("1.0.0-beta.3"), Some(&linux), &[]).unwrap();
    assert_eq!(beta.version, v("1.1.0-beta.1"));
}

#[test]
fn a_manual_install_only_needs_a_newer_release() {
    let releases = [release("v1.0.0-beta.4", &[])];
    let picked = pick(&releases, &v("1.0.0-beta.3"), None, &[]).unwrap();
    assert_eq!(picked.files, None);
    assert!(picked.page.ends_with("/v1.0.0-beta.4"));
}

#[test]
fn github_listing_parses_with_unknown_fields() {
    let json = r#"[{"tag_name":"v1.0.0-beta.4","draft":false,"prerelease":true,
        "html_url":"https://github.com/abnd-corp/Abcom/releases/tag/v1.0.0-beta.4",
        "assets":[{"name":"a","size":3,"browser_download_url":"https://github.com/a","id":1}]}]"#;
    let releases: Vec<Release> = serde_json::from_str(json).unwrap();
    assert_eq!(releases[0].assets[0].size, 3);
    assert_eq!(tag_version(&releases[0].tag_name), Some(v("1.0.0-beta.4")));
    assert_eq!(tag_version("1.0.0"), None);
}

#[test]
fn current_version_is_the_package_version() {
    assert_eq!(current_version().to_string(), env!("CARGO_PKG_VERSION"));
}
