//! Port of upstream `UpdateChecker.kt`: version comparison, GitHub latest release query (notify-only, never downloads).

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: String,
    pub page: String,
    pub download: String,
}

#[derive(Deserialize)]
struct GhRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: String,
}

pub const HORIZON_RELEASES_LATEST: &str = "https://api.github.com/repos/tianyasura8/MineKUmusic-Horizon/releases/latest";
pub const UPSTREAM_RELEASES_LATEST: &str = "https://api.github.com/repos/kuxiaole/MineKUmusic/releases/latest";

/// Exact port of upstream `compareVersions(a, b)` (returns positive if `a` is newer than `b`).
pub fn compare_versions(a: &str, b: &str) -> i32 {
    let (am, ap) = split_version(a);
    let (bm, bp) = split_version(b);
    for i in 0..am.len().max(bm.len()) {
        let x = am.get(i).copied().unwrap_or(0);
        let y = bm.get(i).copied().unwrap_or(0);
        if x != y {
            return if x > y { 1 } else { -1 };
        }
    }
    match (ap.is_empty(), bp.is_empty()) {
        (true, false) => return 1,
        (false, true) => return -1,
        _ => {}
    }
    for i in 0..ap.len().max(bp.len()) {
        let Some(x) = ap.get(i) else { return -1 };
        let Some(y) = bp.get(i) else { return 1 };
        let xn = x.parse::<i64>();
        let yn = y.parse::<i64>();
        let cmp = match (xn, yn) {
            (Ok(xn), Ok(yn)) => xn.cmp(&yn),
            (Ok(_), Err(_)) => std::cmp::Ordering::Less,
            (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
            (Err(_), Err(_)) => x.cmp(y),
        };
        match cmp {
            std::cmp::Ordering::Less => return -1,
            std::cmp::Ordering::Greater => return 1,
            std::cmp::Ordering::Equal => {}
        }
    }
    0
}

fn split_version(v: &str) -> (Vec<i64>, Vec<String>) {
    let (main, pre) = match v.split_once('-') {
        Some((m, p)) => (m, p.split('.').filter(|s| !s.is_empty()).map(str::to_owned).collect()),
        None => (v, Vec::new()),
    };
    let nums = main.split('.').map(|s| s.parse::<i64>().unwrap_or(0)).collect();
    (nums, pre)
}

fn valid_version(v: &str) -> bool {
    if v.is_empty() {
        return false;
    }
    let mut has_digit = false;
    for c in v.chars() {
        if c.is_ascii_digit() {
            has_digit = true;
        } else if !matches!(c, '.' | '-' | '_' | 'a'..='z' | 'A'..='Z') {
            return false;
        }
    }
    has_digit
}

pub fn safe_release_url(url: &str) -> bool {
    (url.starts_with("https://github.com/tianyasura8/MineKUmusic-Horizon/releases/") || url.starts_with("https://github.com/kuxiaole/MineKUmusic/releases/"))
        && !url.chars().any(char::is_whitespace)
}

pub fn parse_github_release(body: &str) -> Option<ReleaseInfo> {
    let gh: GhRelease = serde_json::from_str(body).ok()?;
    let version = gh.tag_name.trim().trim_start_matches('v').to_owned();
    if !valid_version(&version) || !safe_release_url(&gh.html_url) {
        return None;
    }
    let hmod_asset = gh.assets.iter().find(|a| a.name.ends_with(".hmod") && safe_asset_url(&a.browser_download_url));
    let download = hmod_asset.map(|a| a.browser_download_url.clone()).unwrap_or_else(|| gh.html_url.clone());
    Some(ReleaseInfo { version, page: gh.html_url, download })
}

fn safe_asset_url(url: &str) -> bool {
    safe_release_url(url) || url.starts_with("https://github.com/tianyasura8/MineKUmusic-Horizon/releases/download/")
}

/// Notify-only check for a newer `.hmod` release of this Rust port on GitHub.
/// Returns `Ok(Some(info))` when a newer version exists, `Ok(None)` when up to date or check unavailable.
#[cfg(not(target_arch = "wasm32"))]
pub fn fetch_newer_release(current_version: &str, timeout_secs: u64) -> Result<Option<ReleaseInfo>, String> {
    let agent: ureq::Agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(5))
        .timeout_read(std::time::Duration::from_secs(10))
        .build();
    let resp = agent.get(HORIZON_RELEASES_LATEST)
        .set("Accept", "application/json")
        .set("User-Agent", &format!("MineKUmusic-rs/{}", current_version))
        .timeout(std::time::Duration::from_secs(timeout_secs.clamp(3, 30)))
        .call()
        .map_err(|e| e.to_string())?;
    if resp.status() != 200 {
        return Ok(None);
    }
    let body = resp.into_string().map_err(|e| e.to_string())?;
    if body.len() > 1_048_576 {
        return Err("Update response exceeded 1 MB".to_owned());
    }
    let Some(info) = parse_github_release(&body) else { return Ok(None) };
    if compare_versions(&info.version, current_version) > 0 {
        Ok(Some(info))
    } else {
        Ok(None)
    }
}

#[cfg(target_arch = "wasm32")]
pub fn fetch_newer_release(_current_version: &str, _timeout_secs: u64) -> Result<Option<ReleaseInfo>, String> {
    Err("online update checks are unavailable in Horizon WASM (no HTTP host API)".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_versions_matches_upstream_vectors() {
        assert!(compare_versions("1.6.0", "1.6.0-beta.21") > 0);
        assert!(compare_versions("1.6.0-beta.21", "1.6.0-beta.3") > 0);
        assert!(compare_versions("1.6.0-beta.3", "1.5.0") > 0);
        assert_eq!(compare_versions("1.6.0", "1.6.0"), 0);
        assert_eq!(compare_versions("1.6", "1.6.0"), 0);
        assert!(compare_versions("1.10.0", "1.9.6") > 0);
        assert!(compare_versions("1.6.0-beta.2", "1.6.0-beta.10") < 0);
    }

    #[test]
    fn parse_release_handles_assets_and_rejects_bad_urls() {
        let good = r#"{"tag_name":"v0.2.0","html_url":"https://github.com/tianyasura8/MineKUmusic-Horizon/releases/tag/v0.2.0","assets":[{"name":"minekumusic.hmod","browser_download_url":"https://github.com/tianyasura8/MineKUmusic-Horizon/releases/download/v0.2.0/minekumusic.hmod"}]}"#;
        let r = parse_github_release(good).expect("valid release");
        assert_eq!(r.version, "0.2.0");
        assert!(r.download.ends_with(".hmod"));
        let bad = r#"{"tag_name":"v0.2.0","html_url":"https://evil.example.com/releases/tag/v0.2.0"}"#;
        assert!(parse_github_release(bad).is_none());
    }
}
