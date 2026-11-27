//! Keyless Steam `storesearch`, `IStoreBrowseService`, `steamcmd`, and `appdetails` providers.

use crate::metadata::matcher::{score_candidate, MIN_MATCH_CONFIDENCE};
use crate::metadata::types::{
    extract_year_from_date, normalize_url, percent_encode, strip_html_tags, SteamAppDetails,
};
use crate::model::{MediaAssetKind, MediaAssetOption, MetadataSearchCandidate};
use chrono::{DateTime, Datelike};
use std::collections::HashMap;

/// Rich hashed asset & metadata payload parsed from Steam `IStoreBrowseService/GetItems/v1/`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SteamBrowseAssets {
    pub title: Option<String>,
    pub description: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub franchise: Option<String>,
    pub release_year: Option<String>,
    pub genres: Vec<String>,
    pub cover_portrait_urls: Vec<String>,
    pub hero_urls: Vec<String>,
    pub banner_urls: Vec<String>,
    pub logo_urls: Vec<String>,
    pub icon_url: Option<String>,
    pub background_urls: Vec<String>,
    pub screenshots: Vec<String>,
}

/// Hashed library assets parsed from public `api.steamcmd.net/v1/info/{appid}`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SteamCmdAssets {
    pub cover_portrait_urls: Vec<String>,
    pub hero_urls: Vec<String>,
    pub banner_urls: Vec<String>,
    pub logo_urls: Vec<String>,
    pub icon_url: Option<String>,
}

fn resolve_steam_asset_path(appid: &str, format_template: Option<&str>, rel_or_url: &str) -> Option<String> {
    let trimmed = rel_or_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Some(trimmed.to_owned());
    }
    let clean_rel = trimmed.trim_start_matches('/');
    if let Some(fmt) = format_template.map(str::trim).filter(|s| !s.is_empty()) {
        let joined = if fmt.contains("${FILENAME}") {
            fmt.replace("${FILENAME}", clean_rel)
        } else {
            format!("steam/apps/{appid}/{clean_rel}")
        };
        return Some(format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/{}",
            joined.trim_start_matches('/')
        ));
    }
    Some(format!(
        "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/{clean_rel}"
    ))
}

fn extract_localized_asset_paths(node: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    for key in ["image2x", "image"] {
        let Some(obj) = node.get(key).and_then(|v| v.as_object()) else {
            continue;
        };
        if let Some(en) = obj.get("english").and_then(|v| v.as_str()).map(str::trim) {
            if !en.is_empty() {
                out.push(en.to_owned());
            }
        }
        for val in obj.values() {
            if let Some(s) = val.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                if !out.iter().any(|existing| existing == s) {
                    out.push(s.to_owned());
                }
            }
        }
    }
    out
}

/// Parses Steam `IStoreBrowseService/GetItems/v1/` JSON response into per-AppID hashed asset bundles.
pub fn parse_steam_store_browse_json(json_str: &str) -> Vec<(String, SteamBrowseAssets)> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return Vec::new();
    };
    let Some(items) = val
        .get("response")
        .and_then(|r| r.get("store_items"))
        .and_then(|v| v.as_array())
    else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for item in items {
        let Some(appid) = item.get("appid").and_then(|v| {
            v.as_u64()
                .map(|n| n.to_string())
                .or_else(|| v.as_str().map(str::trim).map(ToOwned::to_owned))
        }) else {
            continue;
        };
        if appid.is_empty() {
            continue;
        }
        let title = item
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        let basic = item.get("basic_info");
        let description = basic
            .and_then(|b| b.get("short_description"))
            .and_then(|v| v.as_str())
            .map(strip_html_tags)
            .filter(|s| !s.is_empty());
        let developer = basic
            .and_then(|b| b.get("developers"))
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|d| d.get("name"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let publisher = basic
            .and_then(|b| b.get("publishers"))
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|p| p.get("name"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let franchise = basic
            .and_then(|b| b.get("franchises"))
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|f| f.get("name"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);

        let release_year = item
            .get("release")
            .and_then(|r| r.get("steam_release_date"))
            .and_then(|v| v.as_i64())
            .and_then(|ts| DateTime::from_timestamp(ts, 0))
            .map(|dt| dt.year().to_string());

        let assets_obj = item.get("assets");
        let fmt = assets_obj
            .and_then(|a| a.get("asset_url_format"))
            .and_then(|v| v.as_str());

        let push_keys = |keys: &[&str], target: &mut Vec<String>| {
            let Some(a) = assets_obj else {
                return;
            };
            for key in keys {
                if let Some(rel) = a.get(*key).and_then(|v| v.as_str()) {
                    if let Some(url) = resolve_steam_asset_path(&appid, fmt, rel) {
                        if !target.iter().any(|u| u == &url) {
                            target.push(url);
                        }
                    }
                }
            }
        };

        let mut cover_portrait_urls = Vec::new();
        push_keys(
            &["library_capsule_2x", "library_capsule"],
            &mut cover_portrait_urls,
        );

        let mut hero_urls = Vec::new();
        push_keys(&["library_hero_2x", "library_hero"], &mut hero_urls);

        let mut banner_urls = Vec::new();
        push_keys(
            &[
                "header_2x",
                "header",
                "main_capsule_2x",
                "main_capsule",
                "hero_capsule_2x",
                "hero_capsule",
            ],
            &mut banner_urls,
        );

        let mut logo_urls = Vec::new();
        push_keys(&["library_logo_2x", "library_logo"], &mut logo_urls);

        let mut background_urls = Vec::new();
        push_keys(
            &["raw_page_background", "page_background"],
            &mut background_urls,
        );

        let icon_url = assets_obj
            .and_then(|a| a.get("community_icon"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|hash| {
                format!("https://shared.fastly.steamstatic.com/community_assets/images/apps/{appid}/{hash}.jpg")
            });

        let mut screenshots = Vec::new();
        if let Some(ss_arr) = item
            .get("screenshots")
            .and_then(|s| s.get("all_ages_screenshots"))
            .and_then(|v| v.as_array())
        {
            for ss in ss_arr.iter().take(8) {
                if let Some(file) = ss.get("filename").and_then(|v| v.as_str()) {
                    let trimmed = file.trim();
                    if let Some(u) = normalize_url(trimmed).or_else(|| {
                        let clean = trimmed.trim_start_matches('/');
                        if clean.is_empty() {
                            None
                        } else {
                            Some(format!(
                                "https://shared.fastly.steamstatic.com/store_item_assets/{clean}"
                            ))
                        }
                    }) {
                        screenshots.push(u);
                    }
                }
            }
        }

        out.push((
            appid,
            SteamBrowseAssets {
                title,
                description,
                developer,
                publisher,
                franchise,
                release_year,
                genres: Vec::new(),
                cover_portrait_urls,
                hero_urls,
                banner_urls,
                logo_urls,
                icon_url,
                background_urls,
                screenshots,
            },
        ));
    }
    out
}

/// Queries Steam's keyless `IStoreBrowseService/GetItems/v1/` endpoint for hashed CDN URLs and franchises.
pub fn fetch_steam_store_browse_items(
    client: &reqwest::blocking::Client,
    appids: &[&str],
) -> HashMap<String, SteamBrowseAssets> {
    let numeric_ids: Vec<serde_json::Value> = appids
        .iter()
        .filter_map(|id| id.trim().parse::<u64>().ok())
        .map(|n| serde_json::json!({ "appid": n }))
        .collect();
    if numeric_ids.is_empty() {
        return HashMap::new();
    }
    let payload = serde_json::json!({
        "ids": numeric_ids,
        "context": {
            "language": "english",
            "country_code": "US"
        },
        "data_request": {
            "include_assets": true,
            "include_assets_without_overrides": true,
            "include_basic_info": true,
            "include_release": true,
            "include_screenshots": true
        }
    });
    let url = format!(
        "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={}",
        percent_encode(&payload.to_string())
    );
    let Some(body) = client
        .get(&url)
        .send()
        .ok()
        .filter(|r| r.status().is_success())
        .and_then(|r| r.text().ok())
    else {
        return HashMap::new();
    };
    parse_steam_store_browse_json(&body).into_iter().collect()
}

/// Parses `api.steamcmd.net/v1/info/{appid}` JSON for hashed `library_assets_full` (logos, capsules, heroes, icon).
pub fn parse_steamcmd_info_json(json_str: &str, appid: &str) -> Option<SteamCmdAssets> {
    let val: serde_json::Value = serde_json::from_str(json_str).ok()?;
    let common = val.get("data")?.get(appid)?.get("common")?;
    let laf = common.get("library_assets_full");

    let build_urls = |section: &str| -> Vec<String> {
        let Some(node) = laf.and_then(|l| l.get(section)) else {
            return Vec::new();
        };
        extract_localized_asset_paths(node)
            .into_iter()
            .filter_map(|rel| resolve_steam_asset_path(appid, None, &rel))
            .collect()
    };

    let cover_portrait_urls = build_urls("library_capsule");
    let hero_urls = build_urls("library_hero");
    let banner_urls = build_urls("library_header");
    let logo_urls = build_urls("library_logo");
    let icon_url = common
        .get("icon")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|hash| {
            format!("https://shared.fastly.steamstatic.com/community_assets/images/apps/{appid}/{hash}.jpg")
        });

    if cover_portrait_urls.is_empty()
        && hero_urls.is_empty()
        && banner_urls.is_empty()
        && logo_urls.is_empty()
        && icon_url.is_none()
    {
        return None;
    }

    Some(SteamCmdAssets {
        cover_portrait_urls,
        hero_urls,
        banner_urls,
        logo_urls,
        icon_url,
    })
}

/// Fetches hashed library logos and capsules from the keyless public SteamCMD info API.
pub fn fetch_steamcmd_library_assets(
    client: &reqwest::blocking::Client,
    appid: &str,
) -> Option<SteamCmdAssets> {
    let trimmed = appid.trim();
    if trimmed.is_empty() || !trimmed.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let url = format!("https://api.steamcmd.net/v1/info/{trimmed}");
    let body = client
        .get(&url)
        .send()
        .ok()
        .filter(|r| r.status().is_success())
        .and_then(|r| r.text().ok())?;
    parse_steamcmd_info_json(&body, trimmed)
}

/// Parses Steam's keyless `storesearch` JSON response into scored candidates.
pub fn parse_steam_storesearch_candidates(
    json_str: &str,
    query_title: &str,
) -> Vec<MetadataSearchCandidate> {
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return Vec::new();
    };
    let Some(items) = parsed.get("items").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        let id = item.get("id").and_then(|v| {
            v.as_u64()
                .map(|n| n.to_string())
                .or_else(|| v.as_str().map(ToOwned::to_owned))
        });
        let Some(id_str) = id else {
            continue;
        };
        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
        if name.is_empty() {
            continue;
        }
        let confidence = score_candidate(query_title, name);
        let cover_url = Some(format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id_str}/library_600x900.jpg"
        ));
        let tiny_image = item
            .get("tiny_image")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
            .map(ToOwned::to_owned);
        let preview_url = tiny_image.or_else(|| {
            Some(format!(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id_str}/header.jpg"
            ))
        });
        let hero_url = Some(format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id_str}/library_hero.jpg"
        ));
        let logo_url = Some(format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id_str}/logo.png"
        ));
        let mut extra_assets = Vec::new();
        if let Some(ref c) = cover_url {
            extra_assets.push(MediaAssetOption {
                id: format!("steam-{id_str}-cover"),
                kind: MediaAssetKind::Cover,
                provider: "steam".to_owned(),
                label: format!("{name} — Steam Cover"),
                url: Some(c.clone()),
                local_path: None,
                width: Some(600),
                height: Some(900),
            });
        }
        if let Some(ref h) = hero_url {
            extra_assets.push(MediaAssetOption {
                id: format!("steam-{id_str}-hero"),
                kind: MediaAssetKind::Hero,
                provider: "steam".to_owned(),
                label: format!("{name} — Steam Hero"),
                url: Some(h.clone()),
                local_path: None,
                width: None,
                height: None,
            });
        }
        extra_assets.push(MediaAssetOption {
            id: format!("steam-{id_str}-header"),
            kind: MediaAssetKind::Hero,
            provider: "steam".to_owned(),
            label: format!("{name} — Steam Header"),
            url: Some(format!(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id_str}/header.jpg"
            )),
            local_path: None,
            width: Some(460),
            height: Some(215),
        });
        if let Some(ref l) = logo_url {
            extra_assets.push(MediaAssetOption {
                id: format!("steam-{id_str}-logo"),
                kind: MediaAssetKind::Logo,
                provider: "steam".to_owned(),
                label: format!("{name} — Steam Logo"),
                url: Some(l.clone()),
                local_path: None,
                width: None,
                height: None,
            });
        }
        out.push(MetadataSearchCandidate {
            provider: "steam".to_owned(),
            provider_id: id_str,
            title: name.to_owned(),
            release_year: None,
            developer: None,
            publisher: None,
            description: None,
            genres: Vec::new(),
            cover_url,
            preview_url,
            hero_url,
            logo_url,
            extra_assets,
            confidence,
        });
    }
    out.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    out
}

/// Parses Steam's keyless `storesearch` JSON response and picks the highest-scoring AppID >= `MIN_MATCH_CONFIDENCE`.
pub fn parse_steam_storesearch_appid(json_str: &str, query_title: &str) -> Option<String> {
    parse_steam_storesearch_candidates(json_str, query_title)
        .into_iter()
        .find(|c| c.confidence >= MIN_MATCH_CONFIDENCE)
        .map(|c| c.provider_id)
}

/// Parses Steam's keyless `store.steampowered.com/api/appdetails` JSON for `app_id`.
pub fn parse_steam_appdetails_json(json_str: &str, app_id: &str) -> Option<SteamAppDetails> {
    let parsed: serde_json::Value = serde_json::from_str(json_str).ok()?;
    let entry = parsed.get(app_id)?;
    if entry.get("success").and_then(|v| v.as_bool()) == Some(false) {
        return None;
    }
    let data = entry.get("data")?;

    let title = data
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let description = data
        .get("short_description")
        .and_then(|v| v.as_str())
        .map(strip_html_tags)
        .filter(|s| !s.is_empty());
    let developer = data
        .get("developers")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let publisher = data
        .get("publishers")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let release_year = data
        .get("release_date")
        .and_then(|v| v.get("date"))
        .and_then(|v| v.as_str())
        .and_then(extract_year_from_date);
    let genres = data
        .get("genres")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.get("description").and_then(|v| v.as_str()))
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .take(4)
                .collect()
        })
        .unwrap_or_default();
    let header_image = data
        .get("header_image")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let capsule_image = data
        .get("capsule_image")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let background_raw = data
        .get("background_raw")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let background = data
        .get("background")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let screenshots = data
        .get("screenshots")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    item.get("path_full")
                        .or_else(|| item.get("path_thumbnail"))
                        .and_then(|v| v.as_str())
                })
                .map(str::trim)
                .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
                .take(8)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let movie_thumbnails = data
        .get("movies")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.get("thumbnail").and_then(|v| v.as_str()))
                .map(str::trim)
                .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
                .take(3)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();

    Some(SteamAppDetails {
        title,
        description,
        developer,
        publisher,
        release_year,
        genres,
        header_image,
        capsule_image,
        background_raw,
        background,
        screenshots,
        movie_thumbnails,
    })
}
