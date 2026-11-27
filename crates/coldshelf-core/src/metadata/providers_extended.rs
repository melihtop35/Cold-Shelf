//! Extended keyless metadata providers:
//! - Microsoft Store DisplayCatalog (`displaycatalog.mp.microsoft.com`)
//! - Epic Games Public Store GraphQL (`graphql.epicgames.com/graphql`)
//! - GOG Exact-ID Product API (`api.gog.com/products/{id}`)
//! - Amazon Local `ProductDetails.sqlite` Artwork Extractor
//! - PCGamingWiki Cargo API (`pcgamingwiki.com/w/api.php`)
//! - Wikipedia Public Search + Summary API fallback

use crate::metadata::matcher::{score_candidate, MIN_MATCH_CONFIDENCE};
use crate::metadata::providers::percent_encode;
use crate::model::{MediaAssetKind, MediaAssetOption, MetadataSearchCandidate};
use rusqlite::{Connection, OpenFlags};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn normalize_url(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    if t.starts_with("//") {
        Some(format!("https:{t}"))
    } else if t.starts_with("http://") || t.starts_with("https://") {
        Some(t.to_owned())
    } else {
        None
    }
}

fn extract_year(raw: &str) -> Option<String> {
    for win in raw.as_bytes().windows(4) {
        if win.iter().all(|b| b.is_ascii_digit()) {
            if let Ok(s) = std::str::from_utf8(win) {
                if let Ok(y) = s.parse::<u16>() {
                    if (1970..=2099).contains(&y) {
                        return Some(s.to_owned());
                    }
                }
            }
        }
    }
    None
}

fn strip_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parses Microsoft Store DisplayCatalog `v7.0/products` JSON for a product.
pub fn parse_microsoft_displaycatalog_json(
    json_str: &str,
    query_title: Option<&str>,
) -> Option<MetadataSearchCandidate> {
    let val: serde_json::Value = serde_json::from_str(json_str).ok()?;
    let product = val.get("Products")?.as_array()?.first()?;
    let product_id = product
        .get("ProductId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_owned();
    let localized = product
        .get("LocalizedProperties")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())?;

    let title = localized
        .get("ProductTitle")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_owned();
    let description = localized
        .get("ShortDescription")
        .or_else(|| localized.get("ProductDescription"))
        .and_then(|v| v.as_str())
        .map(strip_html)
        .filter(|s| !s.is_empty());
    let developer = localized
        .get("DeveloperName")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let publisher = localized
        .get("PublisherName")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let release_year = product
        .get("MarketProperties")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|m| m.get("OriginalReleaseDate"))
        .and_then(|v| v.as_str())
        .and_then(extract_year);

    let genres = product
        .get("Properties")
        .and_then(|p| p.get("Categories"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .take(4)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();

    let mut cover_url = None;
    let mut preview_url = None;
    let mut hero_url = None;
    let mut logo_url = None;
    let mut extra_assets = Vec::new();
    if let Some(images) = localized.get("Images").and_then(|v| v.as_array()) {
        for (idx, img) in images.iter().enumerate() {
            let p = img
                .get("ImagePurpose")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let Some(uri) = img.get("Uri").and_then(|v| v.as_str()).and_then(normalize_url) else {
                continue;
            };
            let w = img.get("Width").and_then(|v| v.as_u64()).and_then(|n| u32::try_from(n).ok());
            let h = img.get("Height").and_then(|v| v.as_u64()).and_then(|n| u32::try_from(n).ok());
            let kind = if p.eq_ignore_ascii_case("Poster") || p.eq_ignore_ascii_case("BoxArt") {
                MediaAssetKind::Cover
            } else if p.eq_ignore_ascii_case("SuperHeroArt")
                || p.eq_ignore_ascii_case("BrandedKeyArt")
                || p.eq_ignore_ascii_case("TitledHeroArt")
                || p.eq_ignore_ascii_case("Hero")
            {
                MediaAssetKind::Hero
            } else if p.eq_ignore_ascii_case("Logo") {
                MediaAssetKind::Logo
            } else if p.eq_ignore_ascii_case("Screenshot") {
                MediaAssetKind::Screenshot
            } else if p.eq_ignore_ascii_case("Tile")
                || p.eq_ignore_ascii_case("FeaturePromotionalSquareArt")
            {
                MediaAssetKind::Icon
            } else {
                continue;
            };
            extra_assets.push(MediaAssetOption {
                id: format!("ms-{product_id}-{idx}"),
                kind,
                provider: "microsoft_store".to_owned(),
                label: format!("{title} — MS {p}"),
                url: Some(uri),
                local_path: None,
                width: w.filter(|&v| v > 0),
                height: h.filter(|&v| v > 0),
            });
        }
        // First pass: prefer explicit vertical portrait images (Height > Width).
        for purpose in ["Poster", "BoxArt"] {
            if cover_url.is_none() {
                cover_url = images.iter().find_map(|img| {
                    let p = img.get("ImagePurpose").and_then(|v| v.as_str())?;
                    let w = img.get("Width").and_then(|v| v.as_u64()).unwrap_or(0);
                    let h = img.get("Height").and_then(|v| v.as_u64()).unwrap_or(0);
                    if p.eq_ignore_ascii_case(purpose) && h > w && w > 0 {
                        img.get("Uri").and_then(|v| v.as_str()).and_then(normalize_url)
                    } else {
                        None
                    }
                });
            }
        }
        // Second pass: accept Poster/BoxArt/Tile even if dimensions are omitted in payload.
        for purpose in ["Poster", "BoxArt", "Tile"] {
            if cover_url.is_none() {
                cover_url = images.iter().find_map(|img| {
                    let p = img.get("ImagePurpose").and_then(|v| v.as_str())?;
                    if p.eq_ignore_ascii_case(purpose) {
                        img.get("Uri").and_then(|v| v.as_str()).and_then(normalize_url)
                    } else {
                        None
                    }
                });
            }
        }
        for purpose in ["SuperHeroArt", "BrandedKeyArt", "TitledHeroArt"] {
            if hero_url.is_none() {
                hero_url = images.iter().find_map(|img| {
                    let p = img.get("ImagePurpose").and_then(|v| v.as_str())?;
                    if p.eq_ignore_ascii_case(purpose) {
                        img.get("Uri").and_then(|v| v.as_str()).and_then(normalize_url)
                    } else {
                        None
                    }
                });
            }
        }
        logo_url = images.iter().find_map(|img| {
            let p = img.get("ImagePurpose").and_then(|v| v.as_str())?;
            if p.eq_ignore_ascii_case("Logo") {
                img.get("Uri").and_then(|v| v.as_str()).and_then(normalize_url)
            } else {
                None
            }
        });
        preview_url = cover_url.clone().or_else(|| hero_url.clone());
    }

    let confidence = match query_title {
        Some(q) => score_candidate(q, &title),
        None => 1.0,
    };

    Some(MetadataSearchCandidate {
        provider: "microsoft_store".to_owned(),
        provider_id: product_id,
        title,
        release_year,
        developer,
        publisher,
        description,
        genres,
        cover_url,
        preview_url,
        hero_url,
        logo_url,
        extra_assets,
        confidence,
    })
}

/// Fetches exact Microsoft Store DisplayCatalog metadata by 12-char `StoreId` (`bigIds`).
pub fn fetch_microsoft_store_by_id(
    client: &reqwest::blocking::Client,
    store_id: &str,
) -> Option<MetadataSearchCandidate> {
    let trimmed = store_id.trim();
    if trimmed.len() != 12 || !trimmed.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let url = format!(
        "https://displaycatalog.mp.microsoft.com/v7.0/products?bigIds={}&market=US&languages=en-US",
        percent_encode(trimmed)
    );
    let body = client.get(&url).send().ok()?.text().ok()?;
    parse_microsoft_displaycatalog_json(&body, None)
}

/// Searches Microsoft Store keyless autosuggest + DisplayCatalog for scored game candidates.
pub fn search_microsoft_store(
    client: &reqwest::blocking::Client,
    query: &str,
) -> Vec<MetadataSearchCandidate> {
    let url = format!(
        "https://displaycatalog.mp.microsoft.com/v7.0/productFamilies/autosuggest?market=US&languages=en-US&query={}&productFamilyNames=Games",
        percent_encode(query)
    );
    let Ok(body) = client.get(&url).send().and_then(|r| r.text()) else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&body) else {
        return Vec::new();
    };
    let Some(results) = val.get("Results").and_then(|v| v.as_array()) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for group in results {
        let Some(products) = group.get("Products").and_then(|v| v.as_array()) else {
            continue;
        };
        for prod in products.iter().take(4) {
            let Some(pid) = prod.get("ProductId").and_then(|v| v.as_str()) else {
                continue;
            };
            let title_hint = prod.get("Title").and_then(|v| v.as_str()).unwrap_or("");
            if !title_hint.is_empty() && score_candidate(query, title_hint) < 0.45 {
                continue;
            }
            let prod_url = format!(
                "https://displaycatalog.mp.microsoft.com/v7.0/products?bigIds={}&market=US&languages=en-US",
                percent_encode(pid)
            );
            if let Some(detail_body) = client.get(&prod_url).send().ok().and_then(|r| r.text().ok())
            {
                if let Some(cand) = parse_microsoft_displaycatalog_json(&detail_body, Some(query)) {
                    out.push(cand);
                }
            }
        }
    }
    out
}

/// Parses Epic Games Public Store GraphQL `Catalog.searchStore` JSON response.
pub fn parse_epic_graphql_json(
    json_str: &str,
    query: &str,
    namespace_hint: Option<&str>,
) -> Vec<MetadataSearchCandidate> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return Vec::new();
    };
    let Some(elements) = val
        .get("data")
        .and_then(|d| d.get("Catalog"))
        .and_then(|c| c.get("searchStore"))
        .and_then(|s| s.get("elements"))
        .and_then(|e| e.as_array())
    else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for el in elements {
        let Some(title) = el
            .get("title")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let ns = el.get("namespace").and_then(|v| v.as_str()).unwrap_or("");
        let id = el.get("id").and_then(|v| v.as_str()).unwrap_or(ns);
        let ns_match = namespace_hint.is_some_and(|h| !h.is_empty() && h == ns);
        let mut confidence = score_candidate(query, title);
        if ns_match {
            confidence = 1.0;
        }

        let description = el
            .get("description")
            .and_then(|v| v.as_str())
            .map(strip_html)
            .filter(|s| !s.is_empty());
        let developer = el
            .get("developer")
            .and_then(|v| v.as_str())
            .or_else(|| {
                el.get("seller")
                    .and_then(|s| s.get("name"))
                    .and_then(|v| v.as_str())
            })
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let publisher = el
            .get("publisher")
            .and_then(|v| v.as_str())
            .or_else(|| {
                el.get("seller")
                    .and_then(|s| s.get("name"))
                    .and_then(|v| v.as_str())
            })
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let release_year = el
            .get("effectiveDate")
            .and_then(|v| v.as_str())
            .and_then(extract_year);

        let mut cover_url = None;
        let mut hero_url = None;
        let mut logo_url = None;
        let mut extra_assets = Vec::new();
        if let Some(images) = el.get("keyImages").and_then(|v| v.as_array()) {
            for (idx, img) in images.iter().enumerate() {
                let k = img.get("type").and_then(|v| v.as_str()).unwrap_or("");
                let Some(u) = img.get("url").and_then(|v| v.as_str()).and_then(normalize_url) else {
                    continue;
                };
                let kind = match k {
                    "DieselGameBoxTall" | "OfferImageTall" | "CodeRedemption_340x440" => {
                        MediaAssetKind::Cover
                    }
                    "DieselGameBox" | "OfferImageWide" | "DieselStoreFrontWide" | "FeaturedMedia" => {
                        MediaAssetKind::Hero
                    }
                    "DieselGameBoxLogo" | "ProductLogo" => MediaAssetKind::Logo,
                    "Thumbnail" => MediaAssetKind::Icon,
                    _ => MediaAssetKind::Screenshot,
                };
                extra_assets.push(MediaAssetOption {
                    id: format!("epic-{id}-{idx}"),
                    kind,
                    provider: "epic_graphql".to_owned(),
                    label: format!("{title} — Epic {k}"),
                    url: Some(u),
                    local_path: None,
                    width: None,
                    height: None,
                });
            }
            for kind in ["DieselGameBoxTall", "OfferImageTall", "Thumbnail"] {
                if cover_url.is_none() {
                    cover_url = images.iter().find_map(|img| {
                        let k = img.get("type").and_then(|v| v.as_str())?;
                        if k == kind {
                            img.get("url").and_then(|v| v.as_str()).and_then(normalize_url)
                        } else {
                            None
                        }
                    });
                }
            }
            for kind in ["DieselGameBox", "OfferImageWide", "DieselStoreFrontWide"] {
                if hero_url.is_none() {
                    hero_url = images.iter().find_map(|img| {
                        let k = img.get("type").and_then(|v| v.as_str())?;
                        if k == kind {
                            img.get("url").and_then(|v| v.as_str()).and_then(normalize_url)
                        } else {
                            None
                        }
                    });
                }
            }
            logo_url = images.iter().find_map(|img| {
                let k = img.get("type").and_then(|v| v.as_str())?;
                if k == "DieselGameBoxLogo" {
                    img.get("url").and_then(|v| v.as_str()).and_then(normalize_url)
                } else {
                    None
                }
            });
        }

        let preview_url = cover_url.clone().or_else(|| hero_url.clone());
        out.push(MetadataSearchCandidate {
            provider: "epic_graphql".to_owned(),
            provider_id: if ns.is_empty() { id.to_owned() } else { format!("{ns}:{id}") },
            title: title.to_owned(),
            release_year,
            developer,
            publisher,
            description,
            genres: Vec::new(),
            cover_url,
            preview_url,
            hero_url,
            logo_url,
            extra_assets,
            confidence,
        });
    }
    out
}

/// Queries Epic Games' keyless public GraphQL store catalog.
pub fn search_epic_store_catalog(
    client: &reqwest::blocking::Client,
    query: &str,
    namespace_hint: Option<&str>,
) -> Vec<MetadataSearchCandidate> {
    let gql = serde_json::json!({
        "query": "query searchStoreQuery($keywords: String!, $count: Int, $country: String!, $locale: String) { Catalog { searchStore(keywords: $keywords, count: $count, country: $country, locale: $locale, category: \"games/edition/base|software/edition/base|games/edition\") { elements { title id namespace description effectiveDate seller { name } keyImages { type url } } } } }",
        "variables": {
            "keywords": query,
            "count": 8,
            "country": "US",
            "locale": "en-US"
        }
    });
    let Ok(resp) = client
        .post("https://graphql.epicgames.com/graphql")
        .json(&gql)
        .send()
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(body) = resp.text() else {
        return Vec::new();
    };
    parse_epic_graphql_json(&body, query, namespace_hint)
}

/// Resolves exact-ID GOG product metadata via GOG v2/catalog (vertical boxArtImage) + `api.gog.com/products/{id}`.
pub fn fetch_gog_product_by_id(
    client: &reqwest::blocking::Client,
    product_id: &str,
) -> Option<MetadataSearchCandidate> {
    let trimmed = product_id.trim();
    if trimmed.is_empty() || !trimmed.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }

    // Try GOG v2 / catalog endpoint first to obtain true vertical boxArtImage/coverVertical + screenshots.
    let mut vertical_cover: Option<String> = None;
    let mut v2_developer: Option<String> = None;
    let mut v2_publisher: Option<String> = None;
    let mut v2_genres: Vec<String> = Vec::new();
    let mut extra_assets: Vec<MediaAssetOption> = Vec::new();
    let v2_url = format!("https://api.gog.com/v2/games/{trimmed}?locale=en-US");
    if let Some(v2_body) = client.get(&v2_url).send().ok().and_then(|r| r.text().ok()) {
        if let Ok(v2) = serde_json::from_str::<serde_json::Value>(&v2_body) {
            vertical_cover = v2
                .get("_links")
                .and_then(|l| l.get("boxArtImage"))
                .and_then(|b| b.get("href"))
                .and_then(|v| v.as_str())
                .and_then(normalize_url);
            if let Some(bg_href) = v2
                .get("_links")
                .and_then(|l| l.get("backgroundImage"))
                .and_then(|b| b.get("href"))
                .and_then(|v| v.as_str())
                .and_then(normalize_url)
            {
                extra_assets.push(MediaAssetOption {
                    id: format!("gog-{trimmed}-v2bg"),
                    kind: MediaAssetKind::Background,
                    provider: "gog".to_owned(),
                    label: "GOG Background".to_owned(),
                    url: Some(bg_href),
                    local_path: None,
                    width: None,
                    height: None,
                });
            }
            let emb = v2.get("_embedded");
            if let Some(shots) = emb.and_then(|e| e.get("screenshots")).and_then(|s| s.as_array()) {
                for (idx, shot) in shots.iter().take(6).enumerate() {
                    if let Some(href) = shot
                        .get("_links")
                        .and_then(|l| l.get("self"))
                        .and_then(|s| s.get("href"))
                        .and_then(|v| v.as_str())
                    {
                        let formatted = href.replace("{formatter}", "ggvgm_2x");
                        if let Some(url) = normalize_url(&formatted) {
                            extra_assets.push(MediaAssetOption {
                                id: format!("gog-{trimmed}-ss-{idx}"),
                                kind: MediaAssetKind::Screenshot,
                                provider: "gog".to_owned(),
                                label: format!("GOG Screenshot {}", idx + 1),
                                url: Some(url),
                                local_path: None,
                                width: None,
                                height: None,
                            });
                        }
                    }
                }
            }
            v2_developer = emb
                .and_then(|e| e.get("developers"))
                .and_then(|d| d.as_array())
                .and_then(|a| a.first())
                .and_then(|x| x.get("name"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
            v2_publisher = emb
                .and_then(|e| e.get("publisher"))
                .and_then(|p| p.get("name"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
            v2_genres = emb
                .and_then(|e| e.get("tags"))
                .and_then(|t| t.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|item| item.get("name").and_then(|v| v.as_str()))
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .take(4)
                        .collect()
                })
                .unwrap_or_default();
        }
    }

    if vertical_cover.is_none() {
        let cat_url = format!("https://catalog.gog.com/v1/catalog?productIds={trimmed}");
        if let Some(cat_body) = client.get(&cat_url).send().ok().and_then(|r| r.text().ok()) {
            if let Some(m) = crate::metadata::providers::parse_gog_catalog_json(&cat_body) {
                vertical_cover = m.cover_vertical;
                if v2_developer.is_none() {
                    v2_developer = m.developer;
                }
                if v2_publisher.is_none() {
                    v2_publisher = m.publisher;
                }
                if v2_genres.is_empty() {
                    v2_genres = m.genres;
                }
            }
        }
    }

    let url = format!("https://api.gog.com/products/{trimmed}?expand=description");
    let body = client.get(&url).send().ok()?.text().ok()?;
    let val: serde_json::Value = serde_json::from_str(&body).ok()?;
    let title = val
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_owned();
    let description = val
        .get("description")
        .and_then(|d| d.get("lead").or_else(|| d.get("full")))
        .and_then(|v| v.as_str())
        .map(strip_html)
        .filter(|s| !s.is_empty());
    let release_year = val
        .get("release_date")
        .and_then(|v| v.as_str())
        .and_then(extract_year);
    let images = val.get("images");
    let wide_logo = images
        .and_then(|i| i.get("logo2x").or_else(|| i.get("logo")))
        .and_then(|v| v.as_str())
        .and_then(normalize_url);
    let hero_url = images
        .and_then(|i| i.get("background"))
        .and_then(|v| v.as_str())
        .and_then(normalize_url)
        .or_else(|| wide_logo.clone());
    let preview_url = vertical_cover.clone().or_else(|| wide_logo.clone());
    if let Some(ref vc) = vertical_cover {
        extra_assets.push(MediaAssetOption {
            id: format!("gog-{trimmed}-boxart"),
            kind: MediaAssetKind::Cover,
            provider: "gog".to_owned(),
            label: format!("{title} — GOG Box Art"),
            url: Some(vc.clone()),
            local_path: None,
            width: None,
            height: None,
        });
    }
    if let Some(ref wl) = wide_logo {
        extra_assets.push(MediaAssetOption {
            id: format!("gog-{trimmed}-widelogo"),
            kind: MediaAssetKind::Hero,
            provider: "gog".to_owned(),
            label: format!("{title} — GOG Wide Banner"),
            url: Some(wl.clone()),
            local_path: None,
            width: None,
            height: None,
        });
    }
    if let Some(ref bg) = hero_url {
        extra_assets.push(MediaAssetOption {
            id: format!("gog-{trimmed}-hero"),
            kind: MediaAssetKind::Background,
            provider: "gog".to_owned(),
            label: format!("{title} — GOG Background"),
            url: Some(bg.clone()),
            local_path: None,
            width: None,
            height: None,
        });
    }
    if let Some(icon_u) = images
        .and_then(|i| i.get("icon"))
        .and_then(|v| v.as_str())
        .and_then(normalize_url)
    {
        extra_assets.push(MediaAssetOption {
            id: format!("gog-{trimmed}-icon"),
            kind: MediaAssetKind::Icon,
            provider: "gog".to_owned(),
            label: format!("{title} — GOG Icon"),
            url: Some(icon_u),
            local_path: None,
            width: None,
            height: None,
        });
    }

    Some(MetadataSearchCandidate {
        provider: "gog_product".to_owned(),
        provider_id: trimmed.to_owned(),
        title,
        release_year,
        developer: v2_developer,
        publisher: v2_publisher,
        description,
        genres: v2_genres,
        cover_url: vertical_cover.or(wide_logo),
        preview_url,
        hero_url,
        logo_url: None,
        extra_assets,
        confidence: 1.0,
    })
}

/// Amazon Games local `ProductDetails.sqlite` extracted artwork & description metadata.
#[derive(Debug, Clone, Default)]
pub struct AmazonLocalMeta {
    pub title: Option<String>,
    pub description: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub cover_url: Option<String>,
    pub hero_url: Option<String>,
    pub icon_url: Option<String>,
    pub extra_assets: Vec<MediaAssetOption>,
}

/// Reads Amazon Games local `ProductDetails.sqlite` (`game_product_info`) for `product_id`.
pub fn resolve_amazon_local_metadata(
    product_id: &str,
    custom_paths: &[PathBuf],
) -> Option<AmazonLocalMeta> {
    let mut dirs_to_check = BTreeSet::new();
    if let Some(local_data) = dirs::data_local_dir() {
        dirs_to_check.insert(
            local_data
                .join("Amazon Games")
                .join("Data")
                .join("Games")
                .join("Sql"),
        );
    }
    for p in custom_paths {
        dirs_to_check.insert(p.clone());
    }

    for dir in dirs_to_check {
        let db = dir.join("ProductDetails.sqlite");
        if !db.is_file() {
            continue;
        }
        let Ok(conn) = Connection::open_with_flags(
            &db,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) else {
            continue;
        };
        let Ok(raw): rusqlite::Result<Vec<u8>> = conn.query_row(
            "SELECT value FROM game_product_info WHERE key = ?1",
            rusqlite::params![product_id],
            |r| r.get(0),
        ) else {
            continue;
        };
        let Ok(val) = serde_json::from_slice::<serde_json::Value>(&raw) else {
            continue;
        };
        let product = val.get("Product").unwrap_or(&val);
        let detail = product.get("ProductDetail").unwrap_or(product);
        let details_inner = detail.get("Details").unwrap_or(detail);

        let title = val
            .get("ProductTitle")
            .or_else(|| product.get("Title"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let description = details_inner
            .get("ShortDescription")
            .or_else(|| details_inner.get("Description"))
            .and_then(|v| v.as_str())
            .map(strip_html)
            .filter(|s| !s.is_empty());
        let developer = details_inner
            .get("Developer")
            .and_then(|v| v.as_str())
            .map(ToOwned::to_owned);
        let publisher = details_inner
            .get("Publisher")
            .and_then(|v| v.as_str())
            .map(ToOwned::to_owned);
        let cover_url = details_inner
            .get("BoxArtUrl")
            .or_else(|| detail.get("IconUrl"))
            .and_then(|v| v.as_str())
            .and_then(normalize_url);
        let hero_url = details_inner
            .get("BackgroundUrl1")
            .or_else(|| details_inner.get("HeroUrl"))
            .and_then(|v| v.as_str())
            .and_then(normalize_url);
        let icon_url = detail
            .get("IconUrl")
            .and_then(|v| v.as_str())
            .and_then(normalize_url);

        let mut extra_assets = Vec::new();
        if let Some(ref c) = cover_url {
            extra_assets.push(MediaAssetOption {
                id: format!("amz-{product_id}-cover"),
                kind: MediaAssetKind::Cover,
                provider: "amazon".to_owned(),
                label: "Amazon Box Art".to_owned(),
                url: Some(c.clone()),
                local_path: None,
                width: None,
                height: None,
            });
        }
        if let Some(ref h) = hero_url {
            extra_assets.push(MediaAssetOption {
                id: format!("amz-{product_id}-hero"),
                kind: MediaAssetKind::Hero,
                provider: "amazon".to_owned(),
                label: "Amazon Hero".to_owned(),
                url: Some(h.clone()),
                local_path: None,
                width: None,
                height: None,
            });
        }
        if let Some(bg2) = details_inner
            .get("BackgroundUrl2")
            .and_then(|v| v.as_str())
            .and_then(normalize_url)
        {
            extra_assets.push(MediaAssetOption {
                id: format!("amz-{product_id}-bg2"),
                kind: MediaAssetKind::Background,
                provider: "amazon".to_owned(),
                label: "Amazon Background 2".to_owned(),
                url: Some(bg2),
                local_path: None,
                width: None,
                height: None,
            });
        }
        if let Some(logo_u) = details_inner
            .get("LogoUrl")
            .and_then(|v| v.as_str())
            .and_then(normalize_url)
        {
            extra_assets.push(MediaAssetOption {
                id: format!("amz-{product_id}-logo"),
                kind: MediaAssetKind::Logo,
                provider: "amazon".to_owned(),
                label: "Amazon Logo".to_owned(),
                url: Some(logo_u),
                local_path: None,
                width: None,
                height: None,
            });
        }
        if let Some(shots) = details_inner.get("Screenshots").and_then(|v| v.as_array()) {
            for (idx, item) in shots.iter().take(6).enumerate() {
                if let Some(u) = item
                    .get("Url")
                    .or(item.get("url"))
                    .or(Some(item))
                    .and_then(|v| v.as_str())
                    .and_then(normalize_url)
                {
                    extra_assets.push(MediaAssetOption {
                        id: format!("amz-{product_id}-ss-{idx}"),
                        kind: MediaAssetKind::Screenshot,
                        provider: "amazon".to_owned(),
                        label: format!("Amazon Screenshot {}", idx + 1),
                        url: Some(u),
                        local_path: None,
                        width: None,
                        height: None,
                    });
                }
            }
        }

        return Some(AmazonLocalMeta {
            title,
            description,
            developer,
            publisher,
            cover_url,
            hero_url,
            icon_url,
            extra_assets,
        });
    }
    None
}

/// Parses PCGamingWiki Cargo API JSON response (`cargoquery`) into scored candidates.
/// Preserves Steam AppID / GOG ID mappings so abbreviated titles resolve to exact vertical store posters.
pub fn parse_pcgamingwiki_cargo_json(
    json_str: &str,
    query: &str,
) -> Vec<MetadataSearchCandidate> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return Vec::new();
    };
    let Some(rows) = val.get("cargoquery").and_then(|v| v.as_array()) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for row in rows {
        let Some(title_obj) = row.get("title") else {
            continue;
        };
        let Some(title) = title_obj
            .get("Title")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let confidence = score_candidate(query, title);
        let steam_id = title_obj
            .get("Steam AppID")
            .or_else(|| title_obj.get("Steam_AppID"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()));
        let gog_id = title_obj
            .get("GOGcom ID")
            .or_else(|| title_obj.get("GOGcom_ID"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()));
        let cover_url = steam_id
            .map(|id| {
                format!(
                    "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id}/library_600x900.jpg"
                )
            })
            .or_else(|| {
                title_obj
                    .get("Cover URL")
                    .or_else(|| title_obj.get("Cover_URL"))
                    .and_then(|v| v.as_str())
                    .and_then(normalize_url)
            });
        let preview_url = steam_id
            .map(|id| {
                format!(
                    "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id}/header.jpg"
                )
            })
            .or_else(|| cover_url.clone());
        let hero_url = steam_id.map(|id| {
            format!(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id}/library_hero.jpg"
            )
        });
        let logo_url = steam_id.map(|id| {
            format!(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id}/logo.png"
            )
        });
        let developer = title_obj
            .get("Developers")
            .and_then(|v| v.as_str())
            .map(|s| s.split(',').next().unwrap_or(s).trim().to_owned())
            .filter(|s| !s.is_empty());
        let publisher = title_obj
            .get("Publishers")
            .and_then(|v| v.as_str())
            .map(|s| s.split(',').next().unwrap_or(s).trim().to_owned())
            .filter(|s| !s.is_empty());
        let release_year = title_obj
            .get("Released")
            .and_then(|v| v.as_str())
            .and_then(extract_year);

        let provider_id = if let Some(sid) = steam_id {
            format!("steam:{sid}")
        } else if let Some(gid) = gog_id {
            format!("gog:{gid}")
        } else {
            title.to_owned()
        };

        out.push(MetadataSearchCandidate {
            provider: "pcgamingwiki".to_owned(),
            provider_id,
            title: title.to_owned(),
            release_year,
            developer,
            publisher,
            description: None,
            genres: Vec::new(),
            cover_url,
            preview_url,
            hero_url,
            logo_url,
            extra_assets: Vec::new(),
            confidence,
        });
    }
    out
}

/// Parses Lutris Public Keyless API (`https://lutris.net/api/games?search=...&format=json`) JSON.
pub fn parse_lutris_search_json(json_str: &str, query: &str) -> Vec<MetadataSearchCandidate> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return Vec::new();
    };
    let Some(results) = val.get("results").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in results {
        let Some(title) = item
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let id = item
            .get("id")
            .and_then(|v| v.as_u64().map(|n| n.to_string()))
            .or_else(|| {
                item.get("slug")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned)
            })
            .unwrap_or_else(|| title.to_owned());
        let confidence = score_candidate(query, title);
        let cover_url = item
            .get("coverart")
            .and_then(|v| v.as_str())
            .and_then(normalize_url);
        let hero_url = item
            .get("banner")
            .and_then(|v| v.as_str())
            .and_then(normalize_url);
        let release_year = item
            .get("year")
            .and_then(|v| {
                v.as_u64()
                    .map(|y| y.to_string())
                    .or_else(|| v.as_str().and_then(extract_year))
            });
        let genres = item
            .get("genre")
            .and_then(|v| v.as_str())
            .map(|s| {
                s.split(',')
                    .map(|p| p.trim().to_owned())
                    .filter(|p| !p.is_empty())
                    .take(4)
                    .collect()
            })
            .unwrap_or_default();
        let preview_url = cover_url.clone().or_else(|| hero_url.clone());
        let mut extra_assets = Vec::new();
        if let Some(ref c) = cover_url {
            extra_assets.push(MediaAssetOption {
                id: format!("lutris-{id}-cover"),
                kind: MediaAssetKind::Cover,
                provider: "lutris".to_owned(),
                label: format!("{title} — Lutris Cover"),
                url: Some(c.clone()),
                local_path: None,
                width: None,
                height: None,
            });
        }
        if let Some(ref h) = hero_url {
            extra_assets.push(MediaAssetOption {
                id: format!("lutris-{id}-hero"),
                kind: MediaAssetKind::Hero,
                provider: "lutris".to_owned(),
                label: format!("{title} — Lutris Banner"),
                url: Some(h.clone()),
                local_path: None,
                width: None,
                height: None,
            });
        }
        if let Some(icon_u) = item
            .get("icon_url")
            .and_then(|v| v.as_str())
            .and_then(normalize_url)
        {
            extra_assets.push(MediaAssetOption {
                id: format!("lutris-{id}-icon"),
                kind: MediaAssetKind::Icon,
                provider: "lutris".to_owned(),
                label: format!("{title} — Lutris Icon"),
                url: Some(icon_u),
                local_path: None,
                width: None,
                height: None,
            });
        }

        out.push(MetadataSearchCandidate {
            provider: "lutris".to_owned(),
            provider_id: id,
            title: title.to_owned(),
            release_year,
            developer: None,
            publisher: None,
            description: None,
            genres,
            cover_url,
            preview_url,
            hero_url,
            logo_url: None,
            extra_assets,
            confidence,
        });
    }
    out.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    out
}

/// Queries the keyless Lutris Public API for vertical cover posters (`coverart`).
pub fn search_lutris(
    client: &reqwest::blocking::Client,
    query: &str,
) -> Vec<MetadataSearchCandidate> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let url = format!(
        "https://lutris.net/api/games?search={}&format=json",
        percent_encode(trimmed)
    );
    let Ok(resp) = client.get(&url).send() else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(body) = resp.text() else {
        return Vec::new();
    };
    parse_lutris_search_json(&body, trimmed)
}

/// Queries the keyless PCGamingWiki Cargo API (`Infobox_game`).
pub fn search_pcgamingwiki(
    client: &reqwest::blocking::Client,
    query: &str,
) -> Vec<MetadataSearchCandidate> {
    let safe_where: String = query
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ')
        .collect();
    let trimmed = safe_where.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let where_clause = format!("_pageName LIKE '%{trimmed}%'");
    let url = format!(
        "https://www.pcgamingwiki.com/w/api.php?action=cargoquery&tables=Infobox_game&fields=_pageName%3DTitle,Cover_URL,Developers,Publishers,Released,Steam_AppID,GOGcom_ID&where={}&limit=6&format=json",
        percent_encode(&where_clause)
    );
    let Ok(body) = client.get(&url).send().and_then(|r| r.text()) else {
        return Vec::new();
    };
    parse_pcgamingwiki_cargo_json(&body, query)
}

/// Optional keyless Wikipedia search + REST summary fallback strictly gated by `MIN_MATCH_CONFIDENCE`.
pub fn search_wikipedia_fallback(
    client: &reqwest::blocking::Client,
    query: &str,
) -> Option<MetadataSearchCandidate> {
    let search_url = format!(
        "https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch={}%20video%20game&srlimit=3&format=json",
        percent_encode(query)
    );
    let body = client.get(&search_url).send().ok()?.text().ok()?;
    let val: serde_json::Value = serde_json::from_str(&body).ok()?;
    let hits = val.get("query")?.get("search")?.as_array()?;

    for hit in hits {
        let raw_title = hit.get("title").and_then(|v| v.as_str())?;
        let cleaned_title = raw_title
            .trim_end_matches(" (video game)")
            .trim_end_matches(" (game)")
            .trim();
        let confidence = score_candidate(query, cleaned_title);
        if confidence < MIN_MATCH_CONFIDENCE {
            continue;
        }
        let summary_url = format!(
            "https://en.wikipedia.org/api/rest_v1/page/summary/{}",
            percent_encode(raw_title)
        );
        let summary_body = client.get(&summary_url).send().ok()?.text().ok()?;
        let s_val: serde_json::Value = serde_json::from_str(&summary_body).ok()?;
        let description = s_val
            .get("extract")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let cover_url = s_val
            .get("thumbnail")
            .and_then(|t| t.get("source"))
            .and_then(|v| v.as_str())
            .and_then(normalize_url);
        let preview_url = cover_url.clone();
        return Some(MetadataSearchCandidate {
            provider: "wikipedia".to_owned(),
            provider_id: raw_title.to_owned(),
            title: cleaned_title.to_owned(),
            release_year: None,
            developer: None,
            publisher: None,
            description,
            genres: Vec::new(),
            cover_url,
            preview_url,
            hero_url: None,
            logo_url: None,
            extra_assets: Vec::new(),
            confidence,
        });
    }
    None
}
