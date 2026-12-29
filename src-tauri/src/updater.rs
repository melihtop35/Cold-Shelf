use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::time::Duration;
use tauri::Url;
use tauri_plugin_updater::UpdaterExt;

pub const GITHUB_RELEASES_API_URL: &str =
    "https://api.github.com/repos/melihtop35/Cold-Shelf/releases?per_page=20";
const GITHUB_HOST: &str = "github.com";
const GITHUB_RELEASES_PATH_PREFIX: &str = "/melihtop35/Cold-Shelf/releases/";
const GITHUB_DOWNLOAD_PATH_PREFIX: &str = "/melihtop35/Cold-Shelf/releases/download/";
const UPDATE_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
pub struct BetaUpdateCandidate {
    pub version: String,
    pub tag: String,
    pub is_prerelease: bool,
    pub signed_in_app_available: bool,
    pub manifest_url: Option<String>,
    pub release_url: String,
    pub asset_download_url: Option<String>,
    pub published_at: Option<String>,
    pub release_name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GitHubReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GitHubRelease {
    pub tag_name: String,
    pub name: Option<String>,
    pub html_url: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    pub published_at: Option<String>,
    #[serde(default)]
    pub assets: Vec<GitHubReleaseAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PrereleaseId {
    Numeric(u64),
    AlphaNum(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Vec<PrereleaseId>,
}

fn parse_non_negative_int(raw: &str) -> Option<u64> {
    if raw.is_empty() {
        return None;
    }
    if raw.len() > 1 && raw.starts_with('0') {
        return None;
    }
    if !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse::<u64>().ok()
}

pub(crate) fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim();
    let without_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);

    // Strip optional build metadata (+...), ignored for SemVer precedence.
    let (core_and_pre, build) = match without_v.split_once('+') {
        Some((left, right)) => (left, Some(right)),
        None => (without_v, None),
    };
    if let Some(meta) = build {
        if meta.is_empty()
            || !meta.split('.').all(|id| {
                !id.is_empty()
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return None;
        }
    }

    let (core, pre_str) = match core_and_pre.split_once('-') {
        Some((left, right)) => (left, Some(right)),
        None => (core_and_pre, None),
    };

    let mut core_parts = core.split('.');
    let major = parse_non_negative_int(core_parts.next()?)?;
    let minor = parse_non_negative_int(core_parts.next()?)?;
    let patch = parse_non_negative_int(core_parts.next()?)?;
    if core_parts.next().is_some() {
        return None;
    }

    let mut prerelease = Vec::new();
    if let Some(pre) = pre_str {
        if pre.is_empty() {
            return None;
        }
        for id in pre.split('.') {
            if id.is_empty()
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                return None;
            }
            if id.bytes().all(|b| b.is_ascii_digit()) {
                let num = parse_non_negative_int(id)?;
                prerelease.push(PrereleaseId::Numeric(num));
            } else {
                prerelease.push(PrereleaseId::AlphaNum(id.to_owned()));
            }
        }
    }

    Some(SemVer {
        major,
        minor,
        patch,
        prerelease,
    })
}

pub(crate) fn compare_semver(a: &SemVer, b: &SemVer) -> Ordering {
    match a
        .major
        .cmp(&b.major)
        .then_with(|| a.minor.cmp(&b.minor))
        .then_with(|| a.patch.cmp(&b.patch))
    {
        Ordering::Equal => {}
        ord => return ord,
    }

    match (a.prerelease.is_empty(), b.prerelease.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            for (left, right) in a.prerelease.iter().zip(b.prerelease.iter()) {
                let ord = match (left, right) {
                    (PrereleaseId::Numeric(l), PrereleaseId::Numeric(r)) => l.cmp(r),
                    (PrereleaseId::Numeric(_), PrereleaseId::AlphaNum(_)) => Ordering::Less,
                    (PrereleaseId::AlphaNum(_), PrereleaseId::Numeric(_)) => Ordering::Greater,
                    (PrereleaseId::AlphaNum(l), PrereleaseId::AlphaNum(r)) => l.cmp(r),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            a.prerelease.len().cmp(&b.prerelease.len())
        }
    }
}

#[cfg(test)]
pub(crate) fn is_newer_semver(candidate: &str, current: &str) -> bool {
    match (parse_semver(candidate), parse_semver(current)) {
        (Some(cand), Some(curr)) => compare_semver(&cand, &curr) == Ordering::Greater,
        _ => false,
    }
}

fn normalize_version_string(tag: &str) -> String {
    let trimmed = tag.trim();
    trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed)
        .to_owned()
}

fn validate_github_url_common(raw: &str, expected_prefix: &str) -> Result<Url, String> {
    let url = Url::parse(raw.trim()).map_err(|e| format!("Invalid GitHub URL: {e}"))?;
    if url.scheme() != "https" {
        return Err("GitHub URL must use HTTPS".to_owned());
    }
    if url.host_str() != Some(GITHUB_HOST) {
        return Err("GitHub URL must point to github.com".to_owned());
    }
    if url.port().is_some() {
        return Err("GitHub URL must not specify a custom port".to_owned());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("GitHub URL must not contain credentials".to_owned());
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err("GitHub URL must not contain query parameters or fragments".to_owned());
    }
    let path = url.path();
    if !path.starts_with(expected_prefix) {
        return Err("GitHub URL path does not match the ColdShelf releases repository".to_owned());
    }
    if path.contains("..") {
        return Err("GitHub URL must not contain path traversal segments".to_owned());
    }
    if let Some(segments) = url.path_segments() {
        for seg in segments {
            let lower = seg.to_ascii_lowercase();
            if seg == ".." || lower.contains("%2e%2e") {
                return Err("GitHub URL must not contain path traversal segments".to_owned());
            }
        }
    }
    Ok(url)
}

pub(crate) fn validate_github_release_url(raw: &str) -> Result<Url, String> {
    validate_github_url_common(raw, GITHUB_RELEASES_PATH_PREFIX)
}

pub(crate) fn validate_github_asset_url(raw: &str) -> Result<Url, String> {
    validate_github_url_common(raw, GITHUB_DOWNLOAD_PATH_PREFIX)
}

pub(crate) fn validate_beta_manifest_url(raw: &str) -> Result<Url, String> {
    let url = validate_github_url_common(raw, GITHUB_DOWNLOAD_PATH_PREFIX)?;
    if !url.path().ends_with("/latest.json") {
        return Err("Beta updater manifest URL must end with /latest.json".to_owned());
    }
    Ok(url)
}

fn asset_matches_installation(name: &str, installation_kind: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".sig") {
        return false;
    }
    match installation_kind {
        "windows" => lower.ends_with(".exe"),
        "appimage" => lower.ends_with(".appimage"),
        "deb" => lower.ends_with(".deb"),
        _ => false,
    }
}

pub(crate) fn select_best_github_release(
    releases: &[GitHubRelease],
    current_version: &str,
    installation_kind: &str,
) -> Option<BetaUpdateCandidate> {
    let current = parse_semver(current_version)?;

    let mut best: Option<(SemVer, &GitHubRelease, Url)> = None;
    for release in releases {
        if release.draft {
            continue;
        }
        let Some(parsed) = parse_semver(&release.tag_name) else {
            continue;
        };
        if compare_semver(&parsed, &current) != Ordering::Greater {
            continue;
        }
        let Ok(release_url) = validate_github_release_url(&release.html_url) else {
            continue;
        };
        let is_better = match &best {
            Some((best_ver, _, _)) => compare_semver(&parsed, best_ver) == Ordering::Greater,
            None => true,
        };
        if is_better {
            best = Some((parsed, release, release_url));
        }
    }

    let (best_semver, release, release_url) = best?;
    let is_prerelease = release.prerelease || !best_semver.prerelease.is_empty();

    let manifest_url = if matches!(installation_kind, "windows" | "appimage") {
        release.assets.iter().find_map(|asset| {
            if asset.name.eq_ignore_ascii_case("latest.json") {
                validate_beta_manifest_url(&asset.browser_download_url)
                    .ok()
                    .map(|url| url.to_string())
            } else {
                None
            }
        })
    } else {
        None
    };

    let asset_download_url = release.assets.iter().find_map(|asset| {
        if asset_matches_installation(&asset.name, installation_kind) {
            validate_github_asset_url(&asset.browser_download_url)
                .ok()
                .map(|url| url.to_string())
        } else {
            None
        }
    });

    Some(BetaUpdateCandidate {
        version: normalize_version_string(&release.tag_name),
        tag: release.tag_name.trim().to_owned(),
        is_prerelease,
        signed_in_app_available: false,
        manifest_url,
        release_url: release_url.to_string(),
        asset_download_url,
        published_at: release.published_at.clone(),
        release_name: release.name.clone(),
    })
}

#[tauri::command]
pub async fn check_beta_update_cmd(
    app: tauri::AppHandle,
) -> Result<Option<BetaUpdateCandidate>, String> {
    let installation_kind = crate::update_installation_kind_value();
    if installation_kind == "unsupported" {
        return Ok(None);
    }

    let current_version = app.package_info().version.to_string();
    let client = reqwest::Client::builder()
        .timeout(UPDATE_TIMEOUT)
        .user_agent(format!("ColdShelf/{current_version}"))
        .build()
        .map_err(|error| format!("Could not initialize GitHub release client: {error}"))?;

    let response = client
        .get(GITHUB_RELEASES_API_URL)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|error| format!("Could not check GitHub releases: {error}"))?;

    if !response.status().is_success() {
        return Err(format!(
            "GitHub release check failed with HTTP {}",
            response.status()
        ));
    }

    let releases: Vec<GitHubRelease> = response
        .json()
        .await
        .map_err(|error| format!("Could not parse GitHub releases response: {error}"))?;

    let Some(mut candidate) =
        select_best_github_release(&releases, &current_version, installation_kind)
    else {
        return Ok(None);
    };

    if matches!(installation_kind, "windows" | "appimage") {
        if let Some(ref raw_manifest_url) = candidate.manifest_url {
            if let Ok(parsed_manifest_url) = validate_beta_manifest_url(raw_manifest_url) {
                let check_res = match app
                    .updater_builder()
                    .endpoints(vec![parsed_manifest_url])
                    .and_then(|builder| builder.timeout(UPDATE_TIMEOUT).build())
                {
                    Ok(updater) => updater.check().await,
                    Err(err) => Err(err),
                };
                match check_res {
                    Ok(Some(_)) => {
                        candidate.signed_in_app_available = true;
                    }
                    _ => {
                        candidate.signed_in_app_available = false;
                        candidate.manifest_url = None;
                    }
                }
            } else {
                candidate.manifest_url = None;
            }
        }
    }

    Ok(Some(candidate))
}

#[tauri::command]
pub async fn install_signed_beta_update_cmd(
    app: tauri::AppHandle,
    manifest_url: String,
) -> Result<(), String> {
    let installation_kind = crate::update_installation_kind_value();
    if !matches!(installation_kind, "windows" | "appimage") {
        return Err(
            "Signed in-app beta updates are only supported for Windows and AppImage installations"
                .to_owned(),
        );
    }

    let parsed_url = validate_beta_manifest_url(&manifest_url)?;
    let updater = app
        .updater_builder()
        .endpoints(vec![parsed_url])
        .map_err(|error| format!("Invalid beta updater endpoint: {error}"))?
        .timeout(UPDATE_TIMEOUT)
        .build()
        .map_err(|error| format!("Could not configure beta updater: {error}"))?;

    let update = updater
        .check()
        .await
        .map_err(|error| format!("Could not verify signed beta update: {error}"))?
        .ok_or_else(|| "No newer signed beta update is available at that manifest".to_owned())?;

    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|error| format!("Could not download and install signed beta update: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_release(
        tag: &str,
        prerelease: bool,
        draft: bool,
        assets: Vec<(&str, &str)>,
    ) -> GitHubRelease {
        GitHubRelease {
            tag_name: tag.to_owned(),
            name: Some(format!("ColdShelf {tag}")),
            html_url: format!("https://github.com/melihtop35/Cold-Shelf/releases/tag/{tag}"),
            draft,
            prerelease,
            published_at: Some("2026-12-30T00:00:00Z".to_owned()),
            assets: assets
                .into_iter()
                .map(|(name, url)| GitHubReleaseAsset {
                    name: name.to_owned(),
                    browser_download_url: url.to_owned(),
                })
                .collect(),
        }
    }

    #[test]
    fn semver_ordering_handles_betas_and_metadata() {
        assert!(is_newer_semver("0.77.0-beta.1", "0.76.0"));
        assert!(is_newer_semver("v0.77.0-beta.10", "0.77.0-beta.2"));
        assert!(is_newer_semver("0.77.0", "0.77.0-beta.99"));
        assert!(!is_newer_semver("0.76.0-beta.5", "0.76.0"));
        assert!(!is_newer_semver("0.76.0+build.99", "0.76.0"));
        assert!(!is_newer_semver("nightly-latest", "0.76.0"));
        assert!(!is_newer_semver("0.77.0-beta.01", "0.76.0"));
        assert!(is_newer_semver("0.77.0-beta.1+meta.2", "0.77.0-alpha.9"));
        assert!(is_newer_semver("0.77.0-alpha.beta", "0.77.0-alpha.1"));
    }

    #[test]
    fn url_validation_restricts_origin_path_and_format() {
        assert!(validate_github_release_url(
            "https://github.com/melihtop35/Cold-Shelf/releases/tag/v0.77.0-beta.1"
        )
        .is_ok());
        assert!(validate_github_release_url(
            "http://github.com/melihtop35/Cold-Shelf/releases/tag/v0.77.0-beta.1"
        )
        .is_err());
        assert!(validate_github_release_url(
            "https://evil.example/melihtop35/Cold-Shelf/releases/tag/v0.77.0-beta.1"
        )
        .is_err());
        assert!(validate_github_release_url(
            "https://github.com/other/repo/releases/tag/v0.77.0-beta.1"
        )
        .is_err());
        assert!(validate_github_release_url(
            "https://github.com/melihtop35/Cold-Shelf/releases/tag/v0.77.0-beta.1?foo=bar"
        )
        .is_err());
        assert!(validate_github_release_url(
            "https://github.com/melihtop35/Cold-Shelf/releases/../other"
        )
        .is_err());

        assert!(validate_beta_manifest_url(
            "https://github.com/melihtop35/Cold-Shelf/releases/download/v0.77.0-beta.1/latest.json"
        )
        .is_ok());
        assert!(validate_beta_manifest_url(
            "https://github.com/melihtop35/Cold-Shelf/releases/download/v0.77.0-beta.1/setup.exe"
        )
        .is_err());
        assert!(validate_beta_manifest_url(
            "https://github.com/melihtop35/Cold-Shelf/releases/tag/v0.77.0-beta.1/latest.json"
        )
        .is_err());
    }

    #[test]
    fn select_best_release_ignores_drafts_and_picks_highest() {
        let base = "https://github.com/melihtop35/Cold-Shelf/releases/download";
        let releases = vec![
            sample_release("v0.99.0-beta.1", true, true, vec![]),
            sample_release("invalid-tag", true, false, vec![]),
            sample_release(
                "v0.77.0-beta.2",
                true,
                false,
                vec![(
                    "ColdShelf_0.77.0_x64-setup.exe",
                    &format!("{base}/v0.77.0-beta.2/ColdShelf_0.77.0_x64-setup.exe"),
                )],
            ),
            sample_release(
                "v0.77.0-beta.10",
                true,
                false,
                vec![
                    (
                        "ColdShelf_0.77.0_x64-setup.exe",
                        &format!("{base}/v0.77.0-beta.10/ColdShelf_0.77.0_x64-setup.exe"),
                    ),
                    (
                        "ColdShelf_0.77.0_x64-setup.exe.sig",
                        &format!("{base}/v0.77.0-beta.10/ColdShelf_0.77.0_x64-setup.exe.sig"),
                    ),
                    (
                        "ColdShelf_0.77.0_amd64.AppImage",
                        &format!("{base}/v0.77.0-beta.10/ColdShelf_0.77.0_amd64.AppImage"),
                    ),
                    (
                        "cold-shelf_0.77.0_amd64.deb",
                        &format!("{base}/v0.77.0-beta.10/cold-shelf_0.77.0_amd64.deb"),
                    ),
                    (
                        "latest.json",
                        &format!("{base}/v0.77.0-beta.10/latest.json"),
                    ),
                ],
            ),
        ];

        let win = select_best_github_release(&releases, "0.76.0", "windows").unwrap();
        assert_eq!(win.version, "0.77.0-beta.10");
        assert_eq!(win.tag, "v0.77.0-beta.10");
        assert!(win.is_prerelease);
        assert!(win.manifest_url.as_deref().unwrap().ends_with("/latest.json"));
        assert!(win
            .asset_download_url
            .as_deref()
            .unwrap()
            .ends_with(".exe"));

        let appimage = select_best_github_release(&releases, "0.76.0", "appimage").unwrap();
        assert!(appimage
            .manifest_url
            .as_deref()
            .unwrap()
            .ends_with("/latest.json"));
        assert!(appimage
            .asset_download_url
            .as_deref()
            .unwrap()
            .ends_with(".AppImage"));

        let deb = select_best_github_release(&releases, "0.76.0", "deb").unwrap();
        assert!(deb.manifest_url.is_none());
        assert!(deb
            .asset_download_url
            .as_deref()
            .unwrap()
            .ends_with(".deb"));
    }

    #[test]
    fn select_best_release_prefers_stable_over_older_same_version_beta() {
        let releases = vec![
            sample_release("v0.77.0-beta.5", true, false, vec![]),
            sample_release("v0.77.0", false, false, vec![]),
        ];
        let picked = select_best_github_release(&releases, "0.76.0", "windows").unwrap();
        assert_eq!(picked.version, "0.77.0");
        assert!(!picked.is_prerelease);

        assert!(select_best_github_release(&releases, "0.77.0", "windows").is_none());
    }
}
