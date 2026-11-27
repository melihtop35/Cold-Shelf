//! Open/community metadata providers: Amazon local SQLite, PCGamingWiki Cargo,
//! Lutris Public API, Wikipedia REST summary fallback, and optional SteamGridDB keyring client.

use crate::metadata::artwork_io::download_image_if_valid;
use crate::metadata::matcher::{score_candidate, MIN_MATCH_CONFIDENCE};
use crate::metadata::types::{
    extract_year_from_date, normalize_url, percent_encode, strip_html_tags, AmazonLocalMeta,
    PluggableSteamGridAssets,
};
use crate::model::{MediaAssetKind, MediaAssetOption, MetadataSearchCandidate};
use rusqlite::{Connection, OpenFlags};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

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
            .map(strip_html_tags)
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
pub fn parse_pcgamingwiki_cargo_json(json_str: &str, query: &str) -> Vec<MetadataSearchCandidate> {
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
            .and_then(extract_year_from_date);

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

fn clean_wikitext_field(raw: &str) -> String {
    let mut s = raw.to_owned();
    // Strip HTML comments
    while let Some(start) = s.find("<!--") {
        if let Some(end) = s[start..].find("-->") {
            s.replace_range(start..start + end + 3, " ");
        } else {
            break;
        }
    }
    // Strip MediaWiki templates like {{Ref|...}} or {{Availability/row|...}} if short, keeping simple inner text
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        if i + 1 < chars.len() && chars[i] == '[' && chars[i + 1] == '[' {
            if let Some(rel_end) =
                s[s.char_indices().nth(i).map(|(b, _)| b).unwrap_or(0)..].find("]]")
            {
                let start_b = s.char_indices().nth(i).map(|(b, _)| b).unwrap_or(0);
                let inner = &s[start_b + 2..start_b + rel_end];
                let display = inner.rsplit('|').next().unwrap_or(inner);
                out.push_str(display);
                i += inner.chars().count() + 4;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out.replace("{{", " ")
        .replace("}}", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parses PCGamingWiki MediaWiki Infobox wikitext (`{{Infobox game ...}}`) into a scored candidate.
pub fn parse_pcgamingwiki_wikitext_infobox(
    page_title: &str,
    wikitext: &str,
    query: &str,
) -> Option<MetadataSearchCandidate> {
    let title = page_title.trim();
    if title.is_empty() {
        return None;
    }
    let mut steam_id: Option<String> = None;
    let mut gog_id: Option<String> = None;
    let mut developer: Option<String> = None;
    let mut publisher: Option<String> = None;
    let mut release_year: Option<String> = None;
    let mut genres: Vec<String> = Vec::new();

    for line in wikitext.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix('|') else {
            continue;
        };
        let Some((raw_key, raw_val)) = rest.split_once('=') else {
            continue;
        };
        let key = raw_key.trim().to_ascii_lowercase();
        let val = clean_wikitext_field(raw_val.trim());
        if val.is_empty() {
            continue;
        }
        match key.as_str() {
            "steam appid" | "steam_appid" => {
                if let Some(first) = val
                    .split([',', ';', ' '])
                    .map(str::trim)
                    .find(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
                {
                    if steam_id.is_none() {
                        steam_id = Some(first.to_owned());
                    }
                }
            }
            "gogcom id" | "gogcom_id" => {
                if let Some(first) = val
                    .split([',', ';', ' '])
                    .map(str::trim)
                    .find(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
                {
                    if gog_id.is_none() {
                        gog_id = Some(first.to_owned());
                    }
                }
            }
            "developers" | "developer" => {
                if developer.is_none() {
                    developer = val
                        .split([',', ';'])
                        .next()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned);
                }
            }
            "publishers" | "publisher" => {
                if publisher.is_none() {
                    publisher = val
                        .split([',', ';'])
                        .next()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned);
                }
            }
            "released" | "release" => {
                if release_year.is_none() {
                    release_year = extract_year_from_date(&val);
                }
            }
            "genres" | "genre" => {
                if genres.is_empty() {
                    genres = val
                        .split([',', ';'])
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .take(4)
                        .map(ToOwned::to_owned)
                        .collect();
                }
            }
            _ => {}
        }
    }

    let confidence = score_candidate(query, title);
    let cover_url = steam_id.as_ref().map(|id| {
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id}/library_600x900.jpg")
    });
    let preview_url = steam_id.as_ref().map(|id| {
        format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id}/header.jpg"
        )
    });
    let hero_url = steam_id.as_ref().map(|id| {
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id}/library_hero.jpg")
    });
    let logo_url = steam_id.as_ref().map(|id| {
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id}/logo.png")
    });
    let provider_id = if let Some(sid) = steam_id {
        format!("steam:{sid}")
    } else if let Some(gid) = gog_id {
        format!("gog:{gid}")
    } else {
        title.to_owned()
    };

    Some(MetadataSearchCandidate {
        provider: "pcgamingwiki".to_owned(),
        provider_id,
        title: title.to_owned(),
        release_year,
        developer,
        publisher,
        description: None,
        genres,
        cover_url,
        preview_url,
        hero_url,
        logo_url,
        extra_assets: Vec::new(),
        confidence,
    })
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
        let mut steam_id: Option<String> = None;
        let mut gog_id: Option<String> = None;
        if let Some(p_games) = item.get("provider_games").and_then(|v| v.as_array()) {
            for pg in p_games {
                let svc = pg.get("service").and_then(|v| v.as_str()).unwrap_or("");
                let slug = pg
                    .get("slug")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .unwrap_or("");
                if !slug.is_empty() && slug.chars().all(|c| c.is_ascii_digit()) {
                    if svc == "steam" && steam_id.is_none() {
                        steam_id = Some(slug.to_owned());
                    } else if svc == "gog" && gog_id.is_none() {
                        gog_id = Some(slug.to_owned());
                    }
                }
            }
        }

        let id = if let Some(ref sid) = steam_id {
            format!("steam:{sid}")
        } else if let Some(ref gid) = gog_id {
            format!("gog:{gid}")
        } else {
            item.get("id")
                .and_then(|v| v.as_u64().map(|n| n.to_string()))
                .or_else(|| {
                    item.get("slug")
                        .and_then(|v| v.as_str())
                        .map(ToOwned::to_owned)
                })
                .unwrap_or_else(|| title.to_owned())
        };
        let confidence = score_candidate(query, title);
        let cover_url = item
            .get("coverart")
            .and_then(|v| v.as_str())
            .and_then(normalize_url);
        let hero_url = item
            .get("banner_url")
            .or_else(|| item.get("banner"))
            .and_then(|v| v.as_str())
            .and_then(normalize_url);
        let release_year = item.get("year").and_then(|v| {
            v.as_u64()
                .map(|y| y.to_string())
                .or_else(|| v.as_str().and_then(extract_year_from_date))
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

/// Queries the keyless Lutris Public API using `search_query` and scores against `score_target`.
pub(crate) fn search_lutris_scored(
    client: &reqwest::blocking::Client,
    search_query: &str,
    score_target: &str,
) -> Vec<MetadataSearchCandidate> {
    let trimmed = search_query.trim();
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
    parse_lutris_search_json(&body, score_target)
}

/// Queries the keyless Lutris Public API for vertical cover posters (`coverart`).
pub fn search_lutris(
    client: &reqwest::blocking::Client,
    query: &str,
) -> Vec<MetadataSearchCandidate> {
    search_lutris_scored(client, query, query)
}

/// Queries PCGamingWiki MediaWiki Search + Infobox wikitext using `search_query`,
/// scoring returned page titles against `score_target`.
pub(crate) fn search_pcgamingwiki_scored(
    client: &reqwest::blocking::Client,
    search_query: &str,
    score_target: &str,
) -> Vec<MetadataSearchCandidate> {
    let trimmed = search_query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let search_url = format!(
        "https://www.pcgamingwiki.com/w/api.php?action=query&list=search&srsearch={}&srlimit=4&format=json",
        percent_encode(trimmed)
    );
    let Some(search_body) = client
        .get(&search_url)
        .send()
        .ok()
        .filter(|r| r.status().is_success())
        .and_then(|r| r.text().ok())
    else {
        return Vec::new();
    };
    let Ok(s_val) = serde_json::from_str::<serde_json::Value>(&search_body) else {
        return Vec::new();
    };
    let Some(hits) = s_val
        .get("query")
        .and_then(|q| q.get("search"))
        .and_then(|v| v.as_array())
    else {
        return Vec::new();
    };

    let candidate_titles: Vec<String> = hits
        .iter()
        .filter_map(|h| h.get("title").and_then(|v| v.as_str()).map(str::trim))
        .filter(|t| {
            !t.is_empty()
                && score_candidate(score_target, t).max(score_candidate(trimmed, t)) >= 0.50
        })
        .take(3)
        .map(ToOwned::to_owned)
        .collect();
    if candidate_titles.is_empty() {
        return Vec::new();
    }

    let joined_titles = candidate_titles.join("|");
    let rev_url = format!(
        "https://www.pcgamingwiki.com/w/api.php?action=query&prop=revisions&rvprop=content&rvslots=main&rvsection=0&titles={}&format=json",
        percent_encode(&joined_titles)
    );
    let Some(rev_body) = client
        .get(&rev_url)
        .send()
        .ok()
        .filter(|r| r.status().is_success())
        .and_then(|r| r.text().ok())
    else {
        return Vec::new();
    };
    let Ok(r_val) = serde_json::from_str::<serde_json::Value>(&rev_body) else {
        return Vec::new();
    };
    let Some(pages) = r_val
        .get("query")
        .and_then(|q| q.get("pages"))
        .and_then(|v| v.as_object())
    else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for page in pages.values() {
        let Some(page_title) = page.get("title").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(wikitext) = page
            .get("revisions")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|r| r.get("slots"))
            .and_then(|s| s.get("main"))
            .and_then(|m| m.get("*").or_else(|| m.get("content")))
            .and_then(|v| v.as_str())
        else {
            continue;
        };
        if let Some(cand) = parse_pcgamingwiki_wikitext_infobox(page_title, wikitext, score_target)
        {
            out.push(cand);
        }
    }
    out.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    out
}

/// Queries the keyless PCGamingWiki MediaWiki Search + Infobox wikitext API (`action=query`).
pub fn search_pcgamingwiki(
    client: &reqwest::blocking::Client,
    query: &str,
) -> Vec<MetadataSearchCandidate> {
    search_pcgamingwiki_scored(client, query, query)
}

/// Optional keyless Wikipedia search + REST summary fallback strictly gated by `MIN_MATCH_CONFIDENCE`
/// against `score_target`.
pub(crate) fn search_wikipedia_fallback_scored(
    client: &reqwest::blocking::Client,
    search_query: &str,
    score_target: &str,
) -> Option<MetadataSearchCandidate> {
    let search_url = format!(
        "https://en.wikipedia.org/w/api.php?action=query&list=search&srsearch={}%20video%20game&srlimit=3&format=json",
        percent_encode(search_query)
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
        let confidence = score_candidate(score_target, cleaned_title);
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

/// Optional keyless Wikipedia search + REST summary fallback strictly gated by `MIN_MATCH_CONFIDENCE`.
pub fn search_wikipedia_fallback(
    client: &reqwest::blocking::Client,
    query: &str,
) -> Option<MetadataSearchCandidate> {
    search_wikipedia_fallback_scored(client, query, query)
}

/// Extracts the highest-scoring SteamGridDB game ID >= `MIN_MATCH_CONFIDENCE` from `/search/autocomplete/{term}`.
pub fn parse_steamgriddb_search_best_id(json: &str, query_title: Option<&str>) -> Option<u64> {
    let parsed: serde_json::Value = serde_json::from_str(json).ok()?;
    if parsed.get("success").and_then(|v| v.as_bool()) == Some(false) {
        return None;
    }
    let arr = parsed.get("data")?.as_array()?;
    let Some(q) = query_title else {
        return arr.first()?.get("id")?.as_u64();
    };
    let mut best: Option<(f64, u64)> = None;
    for item in arr {
        let Some(id) = item.get("id").and_then(|v| v.as_u64()) else {
            continue;
        };
        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let score = score_candidate(q, name);
        if score >= MIN_MATCH_CONFIDENCE {
            match best {
                Some((b_score, _)) if score <= b_score => {}
                _ => best = Some((score, id)),
            }
        }
    }
    best.map(|(_, id)| id)
}

/// Extracts the first SteamGridDB game ID from `/search/autocomplete/{term}` JSON.
pub fn parse_steamgriddb_search_first_id(json: &str) -> Option<u64> {
    parse_steamgriddb_search_best_id(json, None)
}

/// Extracts up to `limit` downloadable asset URLs (with optional dimensions) from a SteamGridDB response.
pub fn parse_steamgriddb_asset_urls(
    json: &str,
    limit: usize,
) -> Vec<(String, Option<u32>, Option<u32>)> {
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    if parsed.get("success").and_then(|v| v.as_bool()) == Some(false) {
        return Vec::new();
    }
    let Some(items) = parsed.get("data").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items.iter().take(limit) {
        if let Some(url) = item.get("url").and_then(|v| v.as_str()) {
            let w = item
                .get("width")
                .and_then(|v| v.as_u64())
                .and_then(|n| u32::try_from(n).ok());
            let h = item
                .get("height")
                .and_then(|v| v.as_u64())
                .and_then(|n| u32::try_from(n).ok());
            out.push((url.to_owned(), w, h));
        }
    }
    out
}

/// Extracts the best downloadable asset URL from a SteamGridDB `/grids|heroes|logos/game/{id}` JSON response.
pub fn parse_steamgriddb_asset_url(json: &str) -> Option<String> {
    let parsed: serde_json::Value = serde_json::from_str(json).ok()?;
    if parsed.get("success").and_then(|v| v.as_bool()) == Some(false) {
        return None;
    }
    let items = parsed.get("data")?.as_array()?;
    // Prefer JPEG assets first so pure-Rust PDF DCTDecode embedding succeeds without transcoding.
    for item in items {
        if let Some(url) = item.get("url").and_then(|v| v.as_str()) {
            let lower = url.to_ascii_lowercase();
            if lower.contains(".jpg") || lower.contains(".jpeg") {
                return Some(url.to_owned());
            }
        }
    }
    items.iter().find_map(|item| {
        item.get("url")
            .and_then(|v| v.as_str())
            .map(ToOwned::to_owned)
    })
}

/// Pluggable optional SteamGridDB provider sharing the unified pipeline's HTTP client & `asset_dir`.
pub(crate) fn fetch_steamgriddb_assets(
    client: &reqwest::blocking::Client,
    api_key: &str,
    title: &str,
    asset_dir: &Path,
    notes: &mut Vec<String>,
) -> Option<PluggableSteamGridAssets> {
    let search_url = format!(
        "https://www.steamgriddb.com/api/v2/search/autocomplete/{}",
        percent_encode(title)
    );
    let resp = match client.get(&search_url).bearer_auth(api_key).send() {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            notes.push(format!("SteamGridDB search returned HTTP {}", r.status()));
            return None;
        }
        Err(err) => {
            notes.push(format!("SteamGridDB search failed: {err}"));
            return None;
        }
    };

    let body = match resp.text() {
        Ok(text) => text,
        Err(err) => {
            notes.push(format!("SteamGridDB search body unreadable: {err}"));
            return None;
        }
    };

    let Some(game_id) = parse_steamgriddb_search_best_id(&body, Some(title)) else {
        notes.push(format!(
            "No confident SteamGridDB title match found for '{title}'."
        ));
        return None;
    };

    let fetch_first = |endpoint: &str, stem: &str, default_ext: &str| -> Option<PathBuf> {
        let mut url = format!("https://www.steamgriddb.com/api/v2/{endpoint}/game/{game_id}");
        if endpoint == "grids" {
            url.push_str("?dimensions=600x900,342x482,660x930");
        }
        let res = client.get(&url).bearer_auth(api_key).send().ok()?;
        if !res.status().is_success() {
            return None;
        }
        let json = res.text().ok()?;
        let asset_url = parse_steamgriddb_asset_url(&json)?;
        download_image_if_valid(client, &asset_url, asset_dir, stem, default_ext)
    };

    let cover_path = fetch_first("grids", "cover", "png");
    let hero_path = fetch_first("heroes", "hero", "jpg");
    let logo_path = fetch_first("logos", "logo", "png");

    if cover_path.is_none() && hero_path.is_none() && logo_path.is_none() {
        return None;
    }

    Some(PluggableSteamGridAssets {
        cover_path,
        hero_path,
        logo_path,
    })
}
