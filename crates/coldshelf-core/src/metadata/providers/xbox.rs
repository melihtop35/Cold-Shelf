//! Keyless Microsoft DisplayCatalog (`displaycatalog.mp.microsoft.com`) provider for Xbox & Windows titles.

use crate::metadata::matcher::score_candidate;
use crate::metadata::types::{
    extract_year_from_date, normalize_url, percent_encode, strip_html_tags,
};
use crate::model::{MediaAssetKind, MediaAssetOption, MetadataSearchCandidate};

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
        .map(strip_html_tags)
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
        .and_then(extract_year_from_date);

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
            let Some(uri) = img
                .get("Uri")
                .and_then(|v| v.as_str())
                .and_then(normalize_url)
            else {
                continue;
            };
            let w = img
                .get("Width")
                .and_then(|v| v.as_u64())
                .and_then(|n| u32::try_from(n).ok());
            let h = img
                .get("Height")
                .and_then(|v| v.as_u64())
                .and_then(|n| u32::try_from(n).ok());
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
                        img.get("Uri")
                            .and_then(|v| v.as_str())
                            .and_then(normalize_url)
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
                        img.get("Uri")
                            .and_then(|v| v.as_str())
                            .and_then(normalize_url)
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
                        img.get("Uri")
                            .and_then(|v| v.as_str())
                            .and_then(normalize_url)
                    } else {
                        None
                    }
                });
            }
        }
        logo_url = images.iter().find_map(|img| {
            let p = img.get("ImagePurpose").and_then(|v| v.as_str())?;
            if p.eq_ignore_ascii_case("Logo") {
                img.get("Uri")
                    .and_then(|v| v.as_str())
                    .and_then(normalize_url)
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

/// Searches Microsoft Store keyless autosuggest + DisplayCatalog using `search_query`
/// while scoring returned candidates against `score_target`.
pub(crate) fn search_microsoft_store_scored(
    client: &reqwest::blocking::Client,
    search_query: &str,
    score_target: &str,
) -> Vec<MetadataSearchCandidate> {
    let url = format!(
        "https://displaycatalog.mp.microsoft.com/v7.0/productFamilies/autosuggest?market=US&languages=en-US&query={}&productFamilyNames=Games",
        percent_encode(search_query)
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
            if !title_hint.is_empty()
                && score_candidate(score_target, title_hint)
                    .max(score_candidate(search_query, title_hint))
                    < 0.45
            {
                continue;
            }
            let prod_url = format!(
                "https://displaycatalog.mp.microsoft.com/v7.0/products?bigIds={}&market=US&languages=en-US",
                percent_encode(pid)
            );
            if let Some(detail_body) = client
                .get(&prod_url)
                .send()
                .ok()
                .and_then(|r| r.text().ok())
            {
                if let Some(cand) =
                    parse_microsoft_displaycatalog_json(&detail_body, Some(score_target))
                {
                    out.push(cand);
                }
            }
        }
    }
    out
}

/// Searches Microsoft Store keyless autosuggest + DisplayCatalog for scored game candidates.
pub fn search_microsoft_store(
    client: &reqwest::blocking::Client,
    query: &str,
) -> Vec<MetadataSearchCandidate> {
    search_microsoft_store_scored(client, query, query)
}
