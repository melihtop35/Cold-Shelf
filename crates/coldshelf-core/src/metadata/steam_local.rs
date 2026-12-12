//! Tier 1 local `librarycache` (flat + hashed) discovery and exact Steam AppID CDN resolution.

use super::artwork_io::{
    download_image_if_valid, inspect_image_dimensions_path, merge_gallery_asset,
    try_download_cover_urls,
};
use super::providers::steam::{
    fetch_steam_store_browse_items, fetch_steamcmd_library_assets, parse_steam_appdetails_json,
};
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
                    lib_cache.join(format!("{appid}_library_600x900_2x.jpg")),
                    lib_cache.join(format!("{appid}_library_600x900.jpg")),
                    lib_cache.join(format!("{appid}_library_capsule_2x.jpg")),
                    lib_cache.join(format!("{appid}_library_capsule.jpg")),
                ];
                cover = flat
                    .iter()
                    .find_map(|p| copy_cached_asset(p, dest_dir, "cover"))
                    .or_else(|| {
                        find_in_steam_appid_dir(
                            &appid_dir,
                            &[
                                "library_600x900_2x.jpg",
                                "library_600x900.jpg",
                                "library_capsule_2x.jpg",
                                "library_capsule.jpg",
                            ],
                        )
                        .and_then(|p| copy_cached_asset(&p, dest_dir, "cover"))
                    });
            }
            if hero.is_none() {
                let flat = [
                    lib_cache.join(format!("{appid}_library_hero_2x.jpg")),
                    lib_cache.join(format!("{appid}_library_hero.jpg")),
                    lib_cache.join(format!("{appid}_header.jpg")),
                ];
                hero = flat
                    .iter()
                    .find_map(|p| copy_cached_asset(p, dest_dir, "hero"))
                    .or_else(|| {
                        find_in_steam_appid_dir(
                            &appid_dir,
                            &["library_hero_2x.jpg", "library_hero.jpg", "header.jpg"],
                        )
                        .and_then(|p| copy_cached_asset(&p, dest_dir, "hero"))
                    });
            }
            if logo.is_none() {
                let flat = [
                    lib_cache.join(format!("{appid}_logo_2x.png")),
                    lib_cache.join(format!("{appid}_logo.png")),
                ];
                logo = flat
                    .iter()
                    .find_map(|p| copy_cached_asset(p, dest_dir, "logo"))
                    .or_else(|| {
                        find_in_steam_appid_dir(&appid_dir, &["logo_2x.png", "logo.png"])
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
    enrich_steam_appid_exact_with_artwork(client, appid, meta, asset_dir, banner_fallback, true, false)
}

pub(crate) fn enrich_steam_appid_exact_with_artwork(
    client: &reqwest::blocking::Client,
    appid: &str,
    meta: &mut GameRichMetadata,
    asset_dir: &Path,
    banner_fallback: &mut Option<DownloadedCoverCandidate>,
    allow_artwork: bool,
    preserve_artwork: bool,
) -> Option<String> {
    let existing_gallery = if allow_artwork { None } else { Some(meta.gallery_assets.clone()) };
    let mut resolved_title = None;
    if meta.canonical_id.is_none() {
        meta.canonical_id = Some(format!("steam:{appid}"));
    }

    // Step 1: Query official IStoreBrowseService for hashed Steam CDN URLs & franchise metadata.
    let browse_map = fetch_steam_store_browse_items(client, &[appid]);
    let browse = browse_map.get(appid);
    let mut portrait_urls: Vec<String> = Vec::new();
    let mut hero_urls: Vec<String> = Vec::new();
    let mut logo_urls: Vec<String> = Vec::new();
    let mut banner_urls: Vec<String> = Vec::new();
    let mut icon_urls: Vec<String> = Vec::new();

    if let Some(b) = browse {
        if resolved_title.is_none() {
            resolved_title = b.title.clone();
        }
        if meta.description.is_none() {
            meta.description = b.description.clone();
        }
        if meta.developer.is_none() {
            meta.developer = b.developer.clone();
        }
        if meta.publisher.is_none() {
            meta.publisher = b.publisher.clone();
        }
        if meta.franchise.is_none() {
            meta.franchise = b.franchise.clone();
        }
        if meta.release_year.is_none() {
            meta.release_year = b.release_year.clone();
        }
        for u in &b.cover_portrait_urls {
            portrait_urls.push(u.clone());
        }
        for u in &b.hero_urls {
            hero_urls.push(u.clone());
        }
        for u in &b.logo_urls {
            logo_urls.push(u.clone());
        }
        for u in &b.banner_urls {
            banner_urls.push(u.clone());
        }
        if let Some(ref ic) = b.icon_url {
            icon_urls.push(ic.clone());
        }
        for (idx, u) in b.cover_portrait_urls.iter().enumerate() {
            merge_gallery_asset(
                &mut meta.gallery_assets,
                MediaAssetOption {
                    id: format!("steam-{appid}-browse-cover-{idx}"),
                    kind: MediaAssetKind::Cover,
                    provider: "steam".to_owned(),
                    label: if idx == 0 {
                        "Steam Poster 2x".to_owned()
                    } else {
                        "Steam Poster".to_owned()
                    },
                    url: Some(u.clone()),
                    local_path: None,
                    width: Some(600),
                    height: Some(900),
                },
            );
        }
        for (idx, u) in b.hero_urls.iter().enumerate() {
            merge_gallery_asset(
                &mut meta.gallery_assets,
                MediaAssetOption {
                    id: format!("steam-{appid}-browse-hero-{idx}"),
                    kind: MediaAssetKind::Hero,
                    provider: "steam".to_owned(),
                    label: if idx == 0 {
                        "Steam Hero 2x".to_owned()
                    } else {
                        "Steam Hero".to_owned()
                    },
                    url: Some(u.clone()),
                    local_path: None,
                    width: None,
                    height: None,
                },
            );
        }
        for (idx, u) in b.banner_urls.iter().take(2).enumerate() {
            merge_gallery_asset(
                &mut meta.gallery_assets,
                MediaAssetOption {
                    id: format!("steam-{appid}-browse-banner-{idx}"),
                    kind: MediaAssetKind::Hero,
                    provider: "steam".to_owned(),
                    label: "Steam Header Banner".to_owned(),
                    url: Some(u.clone()),
                    local_path: None,
                    width: None,
                    height: None,
                },
            );
        }
        for (idx, bg) in b.background_urls.iter().enumerate() {
            merge_gallery_asset(
                &mut meta.gallery_assets,
                MediaAssetOption {
                    id: format!("steam-{appid}-browse-bg-{idx}"),
                    kind: MediaAssetKind::Background,
                    provider: "steam".to_owned(),
                    label: "Steam Key Art Background".to_owned(),
                    url: Some(bg.clone()),
                    local_path: None,
                    width: None,
                    height: None,
                },
            );
        }
        for (idx, ss) in b.screenshots.iter().enumerate() {
            merge_gallery_asset(
                &mut meta.gallery_assets,
                MediaAssetOption {
                    id: format!("steam-{appid}-ss-{idx}"),
                    kind: MediaAssetKind::Screenshot,
                    provider: "steam".to_owned(),
                    label: format!("Steam Screenshot {}", idx + 1),
                    url: Some(ss.clone()),
                    local_path: None,
                    width: None,
                    height: None,
                },
            );
        }
    }

    // Step 2: Query public SteamCMD info API when hashed transparent logo (or capsule/hero/icon) is still needed.
    if meta.logo_path.is_none()
        || logo_urls.is_empty()
        || (meta.cover_aspect != Some(CoverAspect::Portrait) && portrait_urls.is_empty())
        || (meta.hero_path.is_none() && hero_urls.is_empty())
        || (meta.icon_path.is_none() && icon_urls.is_empty())
    {
        if let Some(cmd) = fetch_steamcmd_library_assets(client, appid) {
            for u in cmd.logo_urls {
                if !logo_urls.iter().any(|x| x == &u) {
                    logo_urls.push(u.clone());
                }
                merge_gallery_asset(
                    &mut meta.gallery_assets,
                    MediaAssetOption {
                        id: format!("steam-{appid}-cmd-logo"),
                        kind: MediaAssetKind::Logo,
                        provider: "steam".to_owned(),
                        label: "Steam Transparent Logo".to_owned(),
                        url: Some(u),
                        local_path: None,
                        width: None,
                        height: None,
                    },
                );
            }
            for u in cmd.cover_portrait_urls {
                if !portrait_urls.iter().any(|x| x == &u) {
                    portrait_urls.push(u);
                }
            }
            for u in cmd.hero_urls {
                if !hero_urls.iter().any(|x| x == &u) {
                    hero_urls.push(u);
                }
            }
            for u in cmd.banner_urls {
                if !banner_urls.iter().any(|x| x == &u) {
                    banner_urls.push(u);
                }
            }
            if let Some(ic) = cmd.icon_url {
                if !icon_urls.iter().any(|x| x == &ic) {
                    icon_urls.push(ic);
                }
            }
        }
    }

    // Step 3: Append legacy unhashed CDN fallbacks after hashed URLs.
    for u in steam_exact_id_portrait_cover_urls(appid) {
        if !portrait_urls.iter().any(|x| x == &u) {
            portrait_urls.push(u);
        }
    }
    for u in [
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_hero_2x.jpg"),
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_hero.jpg"),
    ] {
        if !hero_urls.iter().any(|x| x == &u) {
            hero_urls.push(u);
        }
    }
    for u in [
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/logo_2x.png"),
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/logo.png"),
    ] {
        if !logo_urls.iter().any(|x| x == &u) {
            logo_urls.push(u);
        }
    }
    if browse.is_none() {
        push_steam_cdn_gallery(&mut meta.gallery_assets, appid);
    }

    if allow_artwork && meta.cover_aspect != Some(CoverAspect::Portrait)
        && (!preserve_artwork || meta.cover_path.is_none()) {
        try_download_cover_urls(client, &portrait_urls, meta, asset_dir, banner_fallback, false);
    }
    if allow_artwork && meta.hero_path.is_none() {
        for hero_url in &hero_urls {
            if let Some(p) = download_image_if_valid(client, hero_url, asset_dir, "hero", "jpg") {
                meta.hero_path = Some(p);
                break;
            }
        }
    }
    if allow_artwork && meta.logo_path.is_none() {
        for logo_url in &logo_urls {
            if let Some(p) = download_image_if_valid(client, logo_url, asset_dir, "logo", "png") {
                meta.logo_path = Some(p);
                break;
            }
        }
    }
    if allow_artwork && meta.icon_path.is_none() {
        for icon_url in &icon_urls {
            if let Some(p) = download_image_if_valid(client, icon_url, asset_dir, "icon", "jpg") {
                meta.icon_path = Some(p.clone());
                merge_gallery_asset(
                    &mut meta.gallery_assets,
                    MediaAssetOption {
                        id: format!("steam-{appid}-icon"),
                        kind: MediaAssetKind::Icon,
                        provider: "steam".to_owned(),
                        label: "Steam App Icon".to_owned(),
                        url: Some(icon_url.clone()),
                        local_path: Some(p),
                        width: None,
                        height: None,
                    },
                );
                break;
            }
        }
    }

    let has_screenshots = meta
        .gallery_assets
        .iter()
        .any(|a| a.kind == MediaAssetKind::Screenshot);
    if meta.description.is_none()
        || meta.developer.is_none()
        || meta.publisher.is_none()
        || meta.release_year.is_none()
        || meta.genres.is_empty()
        || meta.cover_aspect != Some(CoverAspect::Portrait)
        || meta.hero_path.is_none()
        || !has_screenshots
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
                if resolved_title.is_none() {
                    resolved_title = details.title;
                }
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
                if allow_artwork && meta.cover_aspect != Some(CoverAspect::Portrait)
                    && (!preserve_artwork || meta.cover_path.is_none()) {
                    let mut fallback_urls: Vec<String> = banner_urls;
                    for u in [details.header_image.clone(), details.capsule_image]
                        .into_iter()
                        .flatten()
                        .chain(steam_exact_id_banner_fallback_urls(appid))
                    {
                        if !fallback_urls.iter().any(|x| x == &u) {
                            fallback_urls.push(u);
                        }
                    }
                    try_download_cover_urls(
                        client,
                        &fallback_urls,
                        meta,
                        asset_dir,
                        banner_fallback,
                        false,
                    );
                }
                if allow_artwork && meta.hero_path.is_none() {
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
    if let Some(gallery) = existing_gallery {
        meta.gallery_assets = gallery;
    }
    resolved_title
}
