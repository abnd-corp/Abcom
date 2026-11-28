use super::*;

#[test]
fn only_https_github_hosts_are_allowed() {
    for url in [
        "https://github.com/abnd-corp/Abcom/releases/download/v1/a.zip",
        "https://api.github.com/repos/abnd-corp/Abcom/releases",
        "https://release-assets.githubusercontent.com/github-production-release-asset/1",
        "https://objects.githubusercontent.com/x",
    ] {
        assert!(allowed_url(url), "{url}");
    }
    for url in [
        "http://github.com/a",
        "https://github.com.evil.example/a",
        "https://evilgithubusercontent.com/a",
        "https://github.com:8443/a",
        "https://example.org/a",
        "file:///etc/passwd",
        "pas une adresse",
    ] {
        assert!(!allowed_url(url), "{url}");
    }
}

fn headers(pairs: &[(&'static str, &str)]) -> ureq::http::HeaderMap {
    let mut map = ureq::http::HeaderMap::new();
    for (name, value) in pairs {
        map.insert(*name, value.parse().unwrap());
    }
    map
}

#[test]
fn rate_limits_are_read_from_retry_after_or_reset() {
    assert_eq!(
        rate_limit_wait(429, &headers(&[("retry-after", "120")])),
        Some(Duration::from_secs(120))
    );
    let reset = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 600;
    let wait = rate_limit_wait(
        403,
        &headers(&[
            ("x-ratelimit-remaining", "0"),
            ("x-ratelimit-reset", &reset.to_string()),
        ]),
    )
    .unwrap();
    assert!(wait >= Duration::from_secs(590) && wait <= Duration::from_secs(600));
    // Un 403 ordinaire (accès refusé) n'est pas un quota.
    assert_eq!(rate_limit_wait(403, &headers(&[])), None);
    assert_eq!(
        rate_limit_wait(200, &headers(&[("retry-after", "5")])),
        None
    );
}

#[test]
fn a_download_shorter_than_announced_is_an_error() {
    let dir = std::env::temp_dir().join(format!("abcom-fetch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let target = dir.join("artifact");
    let seen = std::cell::Cell::new(0);
    let ok = write_exactly(&b"12345"[..], &target, 5, &|n| seen.set(n));
    assert_eq!(ok, Ok(()));
    assert_eq!(seen.get(), 5);
    assert_eq!(std::fs::read(&target).unwrap(), b"12345");
    let short = write_exactly(&b"123"[..], &target, 5, &|_| {});
    assert!(matches!(short, Err(FetchError::Invalid(_))));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Contre le vrai GitHub : `cargo test -- --ignored live_github`. Hors CI (réseau, quota).
#[test]
#[ignore = "réseau : interroge api.github.com"]
fn live_github_listing_and_redirected_download() {
    let mut client = Client::new();
    let releases = client.releases().expect("liste des releases");
    let release = releases
        .iter()
        .find(|release| release.assets.iter().any(|a| a.name == "SHA256SUMS.txt"))
        .expect("une release publiée");
    // Deuxième appel : requête conditionnelle, la liste revient identique.
    assert_eq!(client.releases().unwrap().len(), releases.len());
    let sums = release
        .assets
        .iter()
        .find(|a| a.name == "SHA256SUMS.txt")
        .unwrap();
    let dir = std::env::temp_dir().join(format!("abcom-live-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let target = dir.join("SHA256SUMS.txt");
    client
        .download(sums, &target, &|_| {})
        .expect("téléchargement redirigé");
    let text = std::fs::read_to_string(&target).unwrap();
    assert!(text.lines().any(|line| line.contains("abcom")));
    std::fs::remove_dir_all(&dir).unwrap();
}
