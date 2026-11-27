//! Keyless GOG Catalog & exact-ID Product API provider.

use crate::metadata::matcher::score_candidate;
use crate::metadata::types::{
    extract_year_from_date, normalize_url, strip_html_tags, GogCatalogMatch,
};
use crate::model::{MediaAssetKind, MediaAssetOption, MetadataSearchCandidate};

fn parse_gog_product_obj(product: &serde_json::Value) -> Option<GogCatalogMatch> {
    let title = product.get("title")?.as_str()?.trim().to_owned();
    let id = product
        .get("id")
        .and_then(|v| {
            v.as_str()
                .map(ToOwned::to_owned)
                .or_else(|| v.as_u64().map(|n| n.to_string()))
        })
        .unwrap_or_else(|| title.clone());

    let cover_vertical = product
        .get("boxArtImage")
        .or_else(|| product.get("coverVertical"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let cover_horizontal = product
        .get("coverHorizontal")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let developer = product
        .get("developers")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned);
    let publisher = product
        .get("publishers")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned);
    let release_year = product
        .get("releaseDate")
        .and_then(|v| v.as_str())
        .and_then(extract_year_from_date);
    let genres = product
        .get("genres")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|g| {
                    g.get("name")
                        .and_then(|v| v.as_str())
                        .or_else(|| g.as_str())
                })
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .take(4)
                .collect()
        })
        .unwrap_or_default();

    Some(GogCatalogMatch {
        id,
        title,
        cover_vertical,
        cover_horizontal,
        developer,
        publisher,
        release_year,
        genres,
    })
}

/// Parses GOG's public `catalog.gog.com/v1/catalog` JSON search response into scored candidates.
pub fn parse_gog_catalog_candidates(
    json_str: &str,
    query_title: &str,
) -> Vec<MetadataSearchCandidate> {
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return Vec::new();
    };
    let Some(products) = parsed.get("products").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out: Vec<MetadataSearchCandidate> = products
        .iter()
        .filter_map(parse_gog_product_obj)
        .map(|m| {
            let preview_url = m.cover_vertical.clone().or_else(|| m.cover_horizontal.clone());
            let mut extra_assets = Vec::new();
            if let Some(ref cv) = m.cover_vertical {
                extra_assets.push(MediaAssetOption {
                    id: format!("gog-{}-cover", m.id),
                    kind: MediaAssetKind::Cover,
                    provider: "gog".to_owned(),
                    label: format!("{} — GOG Box Art", m.title),
                    url: Some(cv.clone()),
                    local_path: None,
                    width: None,
                    height: None,
                });
            }
            if let Some(ref ch) = m.cover_horizontal {
                extra_assets.push(MediaAssetOption {
                    id: format!("gog-{}-hero", m.id),
                    kind: MediaAssetKind::Hero,
                    provider: "gog".to_owned(),
                    label: format!("{} — GOG Banner", m.title),
                    url: Some(ch.clone()),
                    local_path: None,
                    width: None,
                    height: None,
                });
            }
            MetadataSearchCandidate {
                provider: "gog".to_owned(),
                provider_id: m.id,
                confidence: score_candidate(query_title, &m.title),
                title: m.title,
                release_year: m.release_year,
                developer: m.developer,
                publisher: m.publisher,
                description: None,
                genres: m.genres,
                cover_url: m.cover_vertical,
                preview_url,
                hero_url: m.cover_horizontal,
                logo_url: None,
                extra_assets,
            }
        })
        .collect();
    out.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    out
}

/// Parses GOG's public `catalog.gog.com/v1/catalog` JSON search response (first entry for legacy callers).
pub fn parse_gog_catalog_json(json_str: &str) -> Option<GogCatalogMatch> {
    let parsed: serde_json::Value = serde_json::from_str(json_str).ok()?;
    let product = parsed.get("products")?.as_array()?.first()?;
    parse_gog_product_obj(product)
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
            if let Some(m) = parse_gog_catalog_json(&cat_body) {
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
        .map(strip_html_tags)
        .filter(|s| !s.is_empty());
    let release_year = val
        .get("release_date")
        .and_then(|v| v.as_str())
        .and_then(extract_year_from_date);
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
