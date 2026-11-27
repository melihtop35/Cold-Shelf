//! Tier 1 local `librarycache` (flat + hashed) discovery and exact Steam AppID CDN resolution.

use super::artwork_io::{
    download_image_if_valid, inspect_image_dimensions_path, merge_gallery_asset,
    try_download_cover_urls,
};
use super::providers::steam::parse_steam_appdetails_json;
use super::types::{DownloadedCoverCandidate, MetadataResolveInput};
use crate::model::{CoverAspect, GameRichMetadata, MediaAssetKind, MediaAssetOption, StoreKind};
use std::fs;
use std::path::{Path, PathBuf};

/// True vertical Steam CDN poster URLs tried in strict order for an exact Steam AppID.
pub fn steam_exact_id_portrait_cover_urls(appid: &str) -> Vec<String> {
    vec![
        format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_600x900_2x.jpg"
        ),
        format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_600x900.jpg"
        ),
        format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_capsule.jpg"
        ),
    ]
}

/// Wide Steam CDN banner URLs used ONLY as a `banner_fallback` (never mistaken for a portrait cover).
pub fn steam_exact_id_banner_fallback_urls(appid: &str) -> Vec<String> {
    vec![
        format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/capsule_616x353.jpg"
        ),
        format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/header.jpg"
        ),
    ]
}

/// Official Steam CDN asset URLs tried in strict order for an exact Steam AppID.
pub fn steam_exact_id_cover_urls(appid: &str) -> Vec<String> {
    let mut urls = steam_exact_id_portrait_cover_urls(appid);
    urls.extend(steam_exact_id_banner_fallback_urls(appid));
    urls
}

/// Probes exact-ID Steam CDN URLs followed by `appdetails` fallback URLs for the same AppID.
pub fn select_steam_exact_id_cover_url<F>(
    appid: &str,
    appdetails_fallback_urls: &[String],
    mut probe: F,
) -> Option<String>
where
    F: FnMut(&str) -> bool,
{
    for url in steam_exact_id_cover_urls(appid) {
        if probe(&url) {
            return Some(url);
        }
    }
    for url in appdetails_fallback_urls {
        if probe(url) {
            return Some(url.clone());
        }
    }
    None
}

fn copy_cached_asset(src: &Path, dest_dir: &Path, base_name: &str) -> Option<PathBuf> {
    if !src.is_file() {
        return None;
    }
    let ext = src
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "jpg" | "jpeg" | "png" | "webp"))
        .unwrap_or_else(|| "jpg".to_owned());
    let normalized_ext = if ext == "jpeg" { "jpg" } else { ext.as_str() };
    let dest = dest_dir.join(format!("{base_name}.{normalized_ext}"));
    if fs::copy(src, &dest).is_ok() {
        Some(dest)
    } else {
        None
    }
}

fn find_in_steam_appid_dir(appid_dir: &Path, filenames: &[&str]) -> Option<PathBuf> {
    for name in filenames {
        let direct = appid_dir.join(name);
        if direct.is_file() {
            return Some(direct);
        }
    }
    // Modern Steam clients store hashed subdirectories inside `librarycache/<appid>/<hash>/<file>`.
    let entries = fs::read_dir(appid_dir).ok()?;
    for entry in entries.flatten() {
        let sub = entry.path();
        if sub.is_dir() {
            for name in filenames {
                let nested = sub.join(name);
                if nested.is_file() {
                    return Some(nested);
                }
            }
        }
    }
    None
}

/// Tier 1 offline resolver that scans known local Steam `appcache/librarycache` roots (flat + hashed subdirs) and install dirs.
pub fn resolve_local_store_cache_with_roots(
    input: &MetadataResolveInput,
    steam_roots: &[PathBuf],
    dest_dir: &Path,
) -> (
    Option<PathBuf>,
    Option<PathBuf>,
    Option<PathBuf>,
    Option<PathBuf>,
) {
    let mut cover = None;
    let mut hero = None;
    let mut logo = None;
    let mut icon = None;

    if input.store == StoreKind::Steam && !input.store_app_id.trim().is_empty() {
        let appid = input.store_app_id.trim();
        for root in steam_roots {
            let lib_cache = root.join("appcache").join("librarycache");
            if !lib_cache.is_dir() {
                continue;
            }
            let appid_dir = lib_cache.join(appid);
            if cover.is_none() {
                let flat = [
                    lib_cache.join(format!("{appid}_library_600x900.jpg")),
                    lib_cache.join(format!("{appid}_library_capsule.jpg")),
                ];
                cover = flat
                    .iter()
                    .find_map(|p| copy_cached_asset(p, dest_dir, "cover"))
                    .or_else(|| {
                        find_in_steam_appid_dir(
                            &appid_dir,
                            &["library_600x900.jpg", "library_capsule.jpg"],
                        )
                        .and_then(|p| copy_cached_asset(&p, dest_dir, "cover"))
                    });
            }
            if hero.is_none() {
                let flat = [
                    lib_cache.join(format!("{appid}_library_hero.jpg")),
                    lib_cache.join(format!("{appid}_header.jpg")),
                ];
                hero = flat
                    .iter()
                    .find_map(|p| copy_cached_asset(p, dest_dir, "hero"))
                    .or_else(|| {
                        find_in_steam_appid_dir(&appid_dir, &["library_hero.jpg", "header.jpg"])
                            .and_then(|p| copy_cached_asset(&p, dest_dir, "hero"))
                    });
            }
            if logo.is_none() {
                let flat = [lib_cache.join(format!("{appid}_logo.png"))];
                logo = flat
                    .iter()
                    .find_map(|p| copy_cached_asset(p, dest_dir, "logo"))
                    .or_else(|| {
                        find_in_steam_appid_dir(&appid_dir, &["logo.png"])
                            .and_then(|p| copy_cached_asset(&p, dest_dir, "logo"))
                    });
            }
            if icon.is_none() {
                let flat = [lib_cache.join(format!("{appid}_icon.jpg"))];
                icon = flat
                    .iter()
                    .find_map(|p| copy_cached_asset(p, dest_dir, "icon"))
                    .or_else(|| {
                        find_in_steam_appid_dir(&appid_dir, &["icon.jpg"])
                            .and_then(|p| copy_cached_asset(&p, dest_dir, "icon"))
                    });
            }
        }
    }

    if let Some(install_dir) = &input.install_path {
        if install_dir.is_dir() {
            if cover.is_none() {
                for name in ["cover.jpg", "cover.png", "poster.jpg", "poster.png"] {
                    if let Some(found) =
                        copy_cached_asset(&install_dir.join(name), dest_dir, "cover")
                    {
                        cover = Some(found);
                        break;
                    }
                }
            }
            if hero.is_none() {
                for name in ["hero.jpg", "hero.png", "banner.jpg", "banner.png"] {
                    if let Some(found) =
                        copy_cached_asset(&install_dir.join(name), dest_dir, "hero")
                    {
                        hero = Some(found);
                        break;
                    }
                }
            }
            if icon.is_none() {
                for name in ["icon.png", "icon.jpg"] {
                    if let Some(found) =
                        copy_cached_asset(&install_dir.join(name), dest_dir, "icon")
                    {
                        icon = Some(found);
                        break;
                    }
                }
            }
        }
    }

    (cover, hero, logo, icon)
}

/// Scans local Steam `librarycache` roots and optional install dir for all available offline image variants.
pub(crate) fn collect_local_store_gallery_with_roots(
    input: &MetadataResolveInput,
    steam_roots: &[PathBuf],
) -> Vec<MediaAssetOption> {
    let mut assets = Vec::new();
    if input.store == StoreKind::Steam && !input.store_app_id.trim().is_empty() {
        let appid = input.store_app_id.trim();
        let candidates = [
            ("library_600x900_2x.jpg", MediaAssetKind::Cover, "Steam Local 600x900 2x"),
            ("library_600x900.jpg", MediaAssetKind::Cover, "Steam Local 600x900"),
            ("library_capsule.jpg", MediaAssetKind::Cover, "Steam Local Capsule"),
            ("library_hero.jpg", MediaAssetKind::Hero, "Steam Local Hero"),
            ("header.jpg", MediaAssetKind::Hero, "Steam Local Header"),
            ("logo.png", MediaAssetKind::Logo, "Steam Local Logo"),
            ("icon.jpg", MediaAssetKind::Icon, "Steam Local Icon"),
        ];
        for root in steam_roots {
            let lib_cache = root.join("appcache").join("librarycache");
            if !lib_cache.is_dir() {
                continue;
            }
            let appid_dir = lib_cache.join(appid);
            for (fname, kind, label) in candidates {
                let flat = lib_cache.join(format!("{appid}_{fname}"));
                let found = if flat.is_file() {
                    Some(flat)
                } else {
                    find_in_steam_appid_dir(&appid_dir, &[fname])
                };
                if let Some(p) = found {
                    let dims = inspect_image_dimensions_path(&p);
                    assets.push(MediaAssetOption {
                        id: format!("local-steam-{appid}-{fname}"),
                        kind,
                        provider: "local_steam_cache".to_owned(),
                        label: label.to_owned(),
                        url: None,
                        local_path: Some(p),
                        width: dims.map(|(w, _)| w),
                        height: dims.map(|(_, h)| h),
                    });
                }
            }
        }
    }

    if let Some(install_dir) = &input.install_path {
        if install_dir.is_dir() {
            for (fname, kind, label) in [
                ("cover.jpg", MediaAssetKind::Cover, "Local Folder Cover"),
                ("cover.png", MediaAssetKind::Cover, "Local Folder Cover"),
                ("poster.jpg", MediaAssetKind::Cover, "Local Folder Poster"),
                ("hero.jpg", MediaAssetKind::Hero, "Local Folder Hero"),
                ("banner.jpg", MediaAssetKind::Hero, "Local Folder Banner"),
                ("icon.png", MediaAssetKind::Icon, "Local Folder Icon"),
            ] {
                let p = install_dir.join(fname);
                if p.is_file() {
                    let dims = inspect_image_dimensions_path(&p);
                    assets.push(MediaAssetOption {
                        id: format!("local-dir-{fname}"),
                        kind,
                        provider: "local_install".to_owned(),
                        label: label.to_owned(),
                        url: None,
                        local_path: Some(p),
                        width: dims.map(|(w, _)| w),
                        height: dims.map(|(_, h)| h),
                    });
                }
            }
        }
    }
    assets
}

pub(crate) fn push_steam_cdn_gallery(gallery: &mut Vec<MediaAssetOption>, appid: &str) {
    let entries = [
        (
            format!("steam-{appid}-poster2x"),
            MediaAssetKind::Cover,
            "Steam Poster 2x",
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_600x900_2x.jpg"),
            Some((600, 900)),
        ),
        (
            format!("steam-{appid}-poster"),
            MediaAssetKind::Cover,
            "Steam Poster",
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_600x900.jpg"),
            Some((600, 900)),
        ),
        (
            format!("steam-{appid}-hero2x"),
            MediaAssetKind::Hero,
            "Steam Hero 2x",
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_hero_2x.jpg"),
            None,
        ),
        (
            format!("steam-{appid}-hero"),
            MediaAssetKind::Hero,
            "Steam Hero",
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_hero.jpg"),
            None,
        ),
        (
            format!("steam-{appid}-header"),
            MediaAssetKind::Hero,
            "Steam Header Banner",
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/header.jpg"),
            Some((460, 215)),
        ),
        (
            format!("steam-{appid}-capsule"),
            MediaAssetKind::Hero,
            "Steam Capsule 616x353",
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/capsule_616x353.jpg"),
            Some((616, 353)),
        ),
        (
            format!("steam-{appid}-logo"),
            MediaAssetKind::Logo,
            "Steam Transparent Logo",
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/logo.png"),
            None,
        ),
    ];
    for (id, kind, label, url, dims) in entries {
        merge_gallery_asset(
            gallery,
            MediaAssetOption {
                id,
                kind,
                provider: "steam".to_owned(),
                label: label.to_owned(),
                url: Some(url),
                local_path: None,
                width: dims.map(|(w, _)| w),
                height: dims.map(|(_, h)| h),
            },
        );
    }
}

pub(crate) fn enrich_steam_appid_exact(
    client: &reqwest::blocking::Client,
    appid: &str,
    meta: &mut GameRichMetadata,
    asset_dir: &Path,
    banner_fallback: &mut Option<DownloadedCoverCandidate>,
) -> Option<String> {
    let mut resolved_title = None;
    if meta.canonical_id.is_none() {
        meta.canonical_id = Some(format!("steam:{appid}"));
    }
    push_steam_cdn_gallery(&mut meta.gallery_assets, appid);
    if meta.cover_aspect != Some(CoverAspect::Portrait) {
        let portrait_urls = steam_exact_id_portrait_cover_urls(appid);
        try_download_cover_urls(client, &portrait_urls, meta, asset_dir, banner_fallback, false);
    }
    if meta.hero_path.is_none() {
        let hero_url = format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_hero.jpg"
        );
        meta.hero_path = download_image_if_valid(client, &hero_url, asset_dir, "hero", "jpg");
    }
    if meta.logo_path.is_none() {
        let logo_url = format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/logo.png"
        );
        meta.logo_path = download_image_if_valid(client, &logo_url, asset_dir, "logo", "png");
    }

    if meta.description.is_none()
        || meta.developer.is_none()
        || meta.publisher.is_none()
        || meta.release_year.is_none()
        || meta.genres.is_empty()
        || meta.cover_aspect != Some(CoverAspect::Portrait)
        || meta.hero_path.is_none()
    {
        let details_url =
            format!("https://store.steampowered.com/api/appdetails?appids={appid}&l=english");
        if let Some(details_json) = client
            .get(&details_url)
            .send()
            .ok()
            .and_then(|r| r.text().ok())
        {
            if let Some(details) = parse_steam_appdetails_json(&details_json, appid) {
                resolved_title = details.title;
                if meta.description.is_none() {
                    meta.description = details.description;
                }
                if meta.developer.is_none() {
                    meta.developer = details.developer;
                }
                if meta.publisher.is_none() {
                    meta.publisher = details.publisher;
                }
                if meta.release_year.is_none() {
                    meta.release_year = details.release_year;
                }
                if meta.genres.is_empty() {
                    meta.genres = details.genres;
                }
                if meta.cover_aspect != Some(CoverAspect::Portrait) {
                    let fallback_urls: Vec<String> = [details.header_image.clone(), details.capsule_image]
                        .into_iter()
                        .flatten()
                        .chain(steam_exact_id_banner_fallback_urls(appid))
                        .collect();
                    try_download_cover_urls(
                        client,
                        &fallback_urls,
                        meta,
                        asset_dir,
                        banner_fallback,
                        false,
                    );
                }
                if meta.hero_path.is_none() {
                    if let Some(bg) = details
                        .background_raw
                        .as_deref()
                        .or(details.header_image.as_deref())
                    {
                        meta.hero_path =
                            download_image_if_valid(client, bg, asset_dir, "hero", "jpg");
                    }
                }
                if let Some(ref bg_raw) = details.background_raw {
                    merge_gallery_asset(
                        &mut meta.gallery_assets,
                        MediaAssetOption {
                            id: format!("steam-{appid}-bgraw"),
                            kind: MediaAssetKind::Background,
                            provider: "steam".to_owned(),
                            label: "Steam Key Art Background".to_owned(),
                            url: Some(bg_raw.clone()),
                            local_path: None,
                            width: None,
                            height: None,
                        },
                    );
                }
                if let Some(ref bg) = details.background {
                    merge_gallery_asset(
                        &mut meta.gallery_assets,
                        MediaAssetOption {
                            id: format!("steam-{appid}-bg"),
                            kind: MediaAssetKind::Background,
                            provider: "steam".to_owned(),
                            label: "Steam Store Backdrop".to_owned(),
                            url: Some(bg.clone()),
                            local_path: None,
                            width: None,
                            height: None,
                        },
                    );
                }
                for (idx, ss_url) in details.screenshots.iter().enumerate() {
                    merge_gallery_asset(
                        &mut meta.gallery_assets,
                        MediaAssetOption {
                            id: format!("steam-{appid}-ss-{idx}"),
                            kind: MediaAssetKind::Screenshot,
                            provider: "steam".to_owned(),
                            label: format!("Steam Screenshot {}", idx + 1),
                            url: Some(ss_url.clone()),
                            local_path: None,
                            width: None,
                            height: None,
                        },
                    );
                }
                for (idx, thumb) in details.movie_thumbnails.iter().enumerate() {
                    merge_gallery_asset(
                        &mut meta.gallery_assets,
                        MediaAssetOption {
                            id: format!("steam-{appid}-mv-{idx}"),
                            kind: MediaAssetKind::Screenshot,
                            provider: "steam".to_owned(),
                            label: format!("Steam Trailer Still {}", idx + 1),
                            url: Some(thumb.clone()),
                            local_path: None,
                            width: None,
                            height: None,
                        },
                    );
                }
            }
        }
    }
    resolved_title
}
