//! Clean-room Steam Web API & authenticated Webview session client.

use crate::accounts::{emit_progress, StoreAchievement, StoreGameActivity, SyncProgressFn};
use crate::error::{ColdShelfError, Result};
use crate::model::{OwnedCloudGame, Platform, StoreKind};
use serde::Deserialize;
use std::io::Read;

const STEAM_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Parses the Steam ID and JWT stored in a `steamLoginSecure` cookie.
pub fn parse_steam_login_secure_cookie(raw_value: &str) -> Option<(String, String)> {
    let trimmed = raw_value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let decoded = if trimmed.contains("||") {
        trimmed.to_owned()
    } else {
        let idx = trimmed.to_ascii_lowercase().find("%7c%7c")?;
        format!("{}||{}", &trimmed[..idx], &trimmed[idx + 6..])
    };
    let (steam_id, jwt) = decoded.split_once("||")?;
    let steam_id = steam_id.trim();
    let jwt = jwt.trim();
    if steam_id.len() < 16 || !steam_id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if jwt.is_empty() || !jwt.contains('.') {
        return None;
    }
    Some((steam_id.to_owned(), jwt.to_owned()))
}

pub(super) fn token_from_cookie(cookie: &str, expected_id: &str) -> Option<String> {
    cookie.split(';').map(str::trim).find_map(|part| {
        let (name, value) = part.split_once('=')?;
        if !name.trim().eq_ignore_ascii_case("steamLoginSecure") {
            return None;
        }
        let (id, token) = parse_steam_login_secure_cookie(value)?;
        (id == expected_id).then_some(token)
    })
}

#[derive(Deserialize)]
struct ActivityGame {
    appid: u32,
    playtime_forever: Option<u64>,
    rtime_last_played: Option<u64>,
}

fn parse_activity(body: &str, app_id: u32) -> Result<(Option<u64>, Option<u64>)> {
    #[derive(Deserialize)]
    struct Response {
        response: ActivityResponse,
    }
    #[derive(Deserialize)]
    struct ActivityResponse {
        game_count: Option<usize>,
        games: Option<Vec<ActivityGame>>,
    }
    let response: Response = serde_json::from_str(body)?;
    let games = response.response.games.ok_or_else(|| {
        ColdShelfError::AccountError(
            "Steam did not provide activity for this game; check ownership and privacy settings"
                .to_owned(),
        )
    })?;
    if response.response.game_count != Some(games.len()) {
        return Err(ColdShelfError::AccountError(
            "Incomplete Steam activity response".to_owned(),
        ));
    }
    let game = games
        .into_iter()
        .find(|g| g.appid == app_id)
        .ok_or_else(|| ColdShelfError::AccountError("Steam did not return this game".to_owned()))?;
    Ok((
        game.playtime_forever,
        game.rtime_last_played.filter(|&time| time > 0),
    ))
}

fn parse_achievements(body: &str) -> Result<Vec<StoreAchievement>> {
    #[derive(Deserialize)]
    struct Response {
        playerstats: PlayerStats,
    }
    #[derive(Deserialize)]
    struct PlayerStats {
        success: bool,
        achievements: Option<Vec<AchievementRow>>,
    }
    #[derive(Deserialize)]
    struct AchievementRow {
        apiname: String,
        name: Option<String>,
        description: Option<String>,
        achieved: u8,
        unlocktime: Option<u64>,
    }
    let response: Response = serde_json::from_str(body)?;
    if !response.playerstats.success {
        return Err(ColdShelfError::AccountError(
            "Steam did not provide achievements for this game".to_owned(),
        ));
    }
    let rows = response.playerstats.achievements.ok_or_else(|| {
        ColdShelfError::AccountError("Steam did not provide an achievement list".to_owned())
    })?;
    rows.into_iter()
        .map(|row| {
            if row.achieved > 1 {
                return Err(ColdShelfError::AccountError(
                    "Invalid Steam achievement state".to_owned(),
                ));
            }
            Ok(StoreAchievement {
                id: row.apiname,
                name: row.name,
                description: row.description,
                unlocked: row.achieved == 1,
                unlocked_at: if row.achieved == 1 {
                    row.unlocktime.filter(|&time| time > 0)
                } else {
                    None
                },
            })
        })
        .collect()
}

fn extract_valve_ssr_json(html: &str) -> Option<Result<serde_json::Value>> {
    let invalid = || {
        ColdShelfError::AccountError("Steam Community data is unavailable or incomplete".into())
    };
    let mut payload = None;
    for part in html.split("<script").skip(1) {
        let Some((tag, body)) = part.split_once('>') else {
            continue;
        };
        let compact: String = tag.chars().filter(|c| !c.is_whitespace()).collect();
        if !compact.contains("id=\"valve-ssr-data\"") && !compact.contains("id='valve-ssr-data'") {
            continue;
        }
        if payload.is_some() {
            return Some(Err(invalid()));
        }
        payload = Some(match body.split_once("</script>") {
            Some((content, _)) => content,
            None => return Some(Err(invalid())),
        });
    }
    let raw = payload?;
    Some(serde_json::from_str(raw).map_err(Into::into))
}

fn parse_ssr_owned_games(
    html: &str,
    expected_steam_id: Option<&str>,
) -> Option<Result<Vec<OwnedCloudGame>>> {
    let root = match extract_valve_ssr_json(html)? {
        Ok(val) => val,
        Err(err) => return Some(Err(err)),
    };
    if root.pointer("/UserConfig/logged_in").and_then(|v| v.as_bool()) != Some(true) {
        let msg = match extract_html_title(html) {
            Some(title) => format!(
                "Steam community session is not authenticated for this profile (page title: '{title}')"
            ),
            None => "Steam community session is not authenticated for this profile".to_owned(),
        };
        return Some(Err(ColdShelfError::AccountError(msg)));
    }
    let viewer_id = root.pointer("/UserConfig/steamid").and_then(|v| v.as_str());
    if let Some(expected) = expected_steam_id {
        if viewer_id != Some(expected) {
            return Some(Err(ColdShelfError::AccountError(
                "Steam Community session does not match the linked account".into(),
            )));
        }
    }
    let Some(cache_val) = root.pointer("/renderContext/queryData") else {
        return Some(Err(ColdShelfError::AccountError(
            "Steam community SSR page did not include OwnedGames data".into(),
        )));
    };
    let cache: serde_json::Value = match cache_val.as_str() {
        Some(raw) => match serde_json::from_str(raw) {
            Ok(parsed) => parsed,
            Err(err) => return Some(Err(err.into())),
        },
        None => cache_val.clone(),
    };
    let Some(queries) = cache.get("queries").and_then(|v| v.as_array()) else {
        return Some(Err(ColdShelfError::AccountError(
            "Steam community SSR page did not include OwnedGames data".into(),
        )));
    };
    let target_id = expected_steam_id.or(viewer_id);
    let matched = queries.iter().find(|query| {
        let Some(key) = query.get("queryKey").and_then(|v| v.as_array()) else {
            return false;
        };
        if key.len() < 2 || key[0].as_str() != Some("OwnedGames") {
            return false;
        }
        if let Some(id) = target_id {
            if key[1].as_str() != Some(id) {
                return false;
            }
        }
        query
            .pointer("/state/status")
            .and_then(|v| v.as_str())
            == Some("success")
    });
    let Some(query) = matched else {
        return Some(Err(ColdShelfError::AccountError(
            "Steam community SSR page did not include OwnedGames data".into(),
        )));
    };
    let data = query.pointer("/state/data");
    let rows_val = data.and_then(|d| {
        if d.is_array() {
            Some(d)
        } else {
            d.get("games").or_else(|| d.get("rgGames"))
        }
    });
    let Some(rows_val) = rows_val else {
        return Some(Err(ColdShelfError::AccountError(
            "Steam community SSR page did not include OwnedGames data".into(),
        )));
    };
    match serde_json::from_value::<Vec<SteamOwnedGameRow>>(rows_val.clone()) {
        Ok(rows) => Some(Ok(map_steam_rows(rows))),
        Err(err) => Some(Err(err.into())),
    }
}

fn community_queries(html: &str, steam_id: &str) -> Result<serde_json::Value> {
    let invalid = || ColdShelfError::AccountError("Steam Community data is unavailable or incomplete".into());
    let root = extract_valve_ssr_json(html).ok_or_else(invalid)??;
    if root.pointer("/UserConfig/logged_in").and_then(|v| v.as_bool()) != Some(true) {
        return Err(ColdShelfError::AccountError("Steam Community session expired; reconnect Steam".into()));
    }
    if root.pointer("/UserConfig/steamid").and_then(|v| v.as_str()) != Some(steam_id) {
        return Err(ColdShelfError::AccountError("Steam Community session does not match the linked account".into()));
    }
    let cache = root.pointer("/renderContext/queryData").ok_or_else(invalid)?;
    let cache: serde_json::Value = if let Some(raw) = cache.as_str() {
        serde_json::from_str(raw)?
    } else { cache.clone() };
    if cache.get("queries").and_then(|v| v.as_array()).is_none() {
        return Err(invalid());
    }
    Ok(cache)
}

fn parse_community_activity(html: &str, steam_id: &str, app_id: u32) -> Result<(Option<u64>, Option<u64>)> {
    let invalid = || ColdShelfError::AccountError("Steam Community game activity unavailable or incomplete".into());
    let cache = community_queries(html, steam_id)?;
    let queries = cache.get("queries").and_then(|v| v.as_array()).ok_or_else(invalid)?;
    let mut matched = queries.iter().filter(|query| {
        let Some(key) = query.get("queryKey").and_then(|v| v.as_array()) else { return false };
        key.len() == 3 && key[0].as_str() == Some("OwnedGames") && key[1].as_str() == Some(steam_id)
    });
    let query = matched.next().ok_or_else(invalid)?;
    if matched.next().is_some() || query.pointer("/state/status").and_then(|v| v.as_str()) != Some("success") {
        return Err(invalid());
    }
    let rows = query.pointer("/state/data").and_then(|v| v.as_array()).ok_or_else(invalid)?;
    let mut games = rows.iter().filter(|row| row.get("appid").and_then(|v| v.as_u64()) == Some(u64::from(app_id)));
    let game = games.next().ok_or_else(invalid)?;
    if games.next().is_some() { return Err(invalid()); }
    let parse_optional = |field: &str| -> Result<Option<u64>> {
        match game.get(field) {
            None | Some(serde_json::Value::Null) => Ok(None),
            Some(value) => value.as_u64().map(Some).ok_or_else(invalid),
        }
    };
    Ok((parse_optional("playtime_forever")?, parse_optional("rtime_last_played")?.filter(|v| *v > 0)))
}

fn parse_community_achievements(html: &str, steam_id: &str, app_id: u32) -> Result<Vec<StoreAchievement>> {
    let invalid = || ColdShelfError::AccountError("Steam Community achievement data is unavailable or incomplete".into());
    let cache = community_queries(html, steam_id)?;
    let queries = cache.get("queries").and_then(|v| v.as_array()).ok_or_else(invalid)?;
    let mut schema = None;
    let mut schema_v2 = false;
    let mut progress = None;
    for query in queries {
        let Some(key) = query.get("queryKey").and_then(|v| v.as_array()) else { continue };
        if key.len() < 3 || key[0].as_str() != Some("achievements")
            || key[1].as_u64().or_else(|| key[1].as_str().and_then(|v| v.parse().ok())) != Some(u64::from(app_id)) { continue; }
        let data = query.pointer("/state/data").filter(|_| query.pointer("/state/status").and_then(|v| v.as_str()) == Some("success"));
        match key[2].as_str() {
            Some("schema" | "schema_v2") if schema.is_none() => {
                schema_v2 = key[2].as_str() == Some("schema_v2");
                schema = data;
            }
            Some("user_achievements") if key.get(3).and_then(|v| v.as_str()) == Some(steam_id) && progress.is_none() => progress = data,
            Some("schema" | "schema_v2") => return Err(invalid()),
            Some("user_achievements") if key.get(3).and_then(|v| v.as_str()) == Some(steam_id) => return Err(invalid()),
            _ => {}
        }
    }
    let schema = schema.ok_or_else(invalid)?;
    let progress = progress.ok_or_else(invalid)?;
    if schema_v2 && (schema.get("schema_hash").filter(|v| !v.is_null()).is_none()
        || schema.get("schema_hash") != progress.get("schema_hash")
        || schema.get("appid").and_then(|v| v.as_u64()) != Some(u64::from(app_id))
        || progress.get("appid").and_then(|v| v.as_u64()) != Some(u64::from(app_id))
        || progress.get("steamid").and_then(|v| v.as_str()) != Some(steam_id)) {
        return Err(invalid());
    }
    if let (Some(a), Some(b)) = (schema.get("schema_hash"), progress.get("schema_hash")) {
        if a != b { return Err(invalid()); }
    }
    let states = progress.get("achievements").ok_or_else(invalid)?;
    let entries: Vec<_> = match states {
        serde_json::Value::Object(map) => map.values().collect(),
        serde_json::Value::Array(items) => items.iter().collect(),
        _ => return Err(invalid()),
    };
    let mut by_key = std::collections::HashMap::new();
    for row in entries {
        let key = row.get("internal_key").and_then(|v| v.as_i64()).ok_or_else(invalid)?;
        if by_key.insert(key, row).is_some() { return Err(invalid()); }
    }
    let mut result = Vec::new();
    let mut ids = std::collections::HashSet::new();
    let mut definition_keys = std::collections::HashSet::new();
    let mut group_counts = std::collections::HashMap::new();
    for group in schema.get("groups").and_then(|v| v.as_array()).ok_or_else(invalid)? {
        let group_id = if schema_v2 { Some(group.get("id").and_then(|v| v.as_i64()).ok_or_else(invalid)?) } else { None };
        let mut unlocked_count = 0u64;
        for definition in group.get("achievements").and_then(|v| v.as_array()).ok_or_else(invalid)? {
            let id = definition.get("api_name").and_then(|v| v.as_str()).filter(|v| !v.is_empty()).ok_or_else(invalid)?;
            let key = definition.get("internal_key").and_then(|v| v.as_i64()).ok_or_else(invalid)?;
            let state = by_key.remove(&key);
            let unlocked = match state {
                Some(state) if schema_v2 && state.get("unlocked").is_none()
                    && state.get("unlock_time").is_none_or(|v| v.is_null() || v.as_u64() == Some(0))
                    && ["progress", "progress_int", "progress_float"].iter()
                        .any(|field| state.get(field).and_then(|v| v.as_f64()).is_some_and(f64::is_finite)) => false,
                Some(state) => state.get("unlocked").and_then(|v| v.as_bool()).ok_or_else(invalid)?,
                None if schema_v2 => false,
                None => return Err(invalid()),
            };
            if unlocked { unlocked_count += 1; }
            if !ids.insert(id) || !definition_keys.insert(key) { return Err(invalid()); }
            result.push(StoreAchievement {
                id: id.to_owned(),
                name: definition.get("name").and_then(|v| v.as_str()).map(str::to_owned),
                description: definition.get("description").and_then(|v| v.as_str()).map(str::to_owned),
                unlocked,
                unlocked_at: if unlocked { state.and_then(|v| v.get("unlock_time")).and_then(|v| v.as_u64()).filter(|v| *v > 0) } else { None },
            });
        }
        if let Some(group_id) = group_id {
            if group_counts.insert(group_id, unlocked_count).is_some() { return Err(invalid()); }
        }
    }
    if !by_key.is_empty() { return Err(invalid()); }
    if schema_v2 {
        let groups = progress.get("groups").and_then(|v| v.as_object()).ok_or_else(invalid)?;
        let mut seen = std::collections::HashSet::new();
        for group in groups.values() {
            let id = group.get("groupid").and_then(|v| v.as_i64()).ok_or_else(invalid)?;
            let completed = group.get("completed_achievements").and_then(|v| v.as_u64()).ok_or_else(invalid)?;
            if !seen.insert(id) || group_counts.get(&id).copied().unwrap_or(0) != completed {
                return Err(invalid());
            }
        }
        if group_counts.keys().any(|id| !seen.contains(id)) { return Err(invalid()); }
    }
    Ok(result)
}

fn build_activity_result(
    activity: Result<(Option<u64>, Option<u64>)>,
    achievements: Result<Vec<StoreAchievement>>,
) -> StoreGameActivity {
    let (playtime_minutes, last_played, playtime_error, last_played_error) = match activity {
        Ok((playtime, last)) => (playtime, last, None, None),
        Err(error) => {
            let msg = error.to_string();
            (None, None, Some(msg.clone()), Some(msg))
        }
    };
    let (achievements, achievements_error) = match achievements {
        Ok(items) => (Some(items), None),
        Err(error) => (None, Some(error.to_string())),
    };
    StoreGameActivity {
        playtime_minutes,
        last_played,
        last_played_error,
        playtime_error,
        achievements,
        achievements_error,
        ..Default::default()
    }
}

pub fn fetch_game_activity(
    steam_id: &str,
    credential_name: &str,
    credential: &str,
    app_id: u32,
    language: &str,
    community_cookie: Option<&str>,
) -> Result<StoreGameActivity> {
    if steam_id.len() < 16 || steam_id.len() > 20 || !steam_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ColdShelfError::AccountError("Invalid Steam account ID".into()));
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(STEAM_USER_AGENT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    let community_client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(STEAM_USER_AGENT)
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                attempt.error("Too many Steam Community redirects")
            } else if attempt.url().scheme() == "https" && attempt.url().host_str() == Some("steamcommunity.com") {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    let cookie = community_cookie.filter(|cookie| token_from_cookie(cookie, steam_id).is_some());
    let community_page = |url: &str| -> Result<String> {
        let cookie = cookie.ok_or_else(|| ColdShelfError::AccountError("Steam Community session unavailable; reconnect Steam".into()))?;
        let response = community_client.get(url).header(reqwest::header::COOKIE, cookie)
            .query(&[("l", language)]).send()
            .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        if !response.status().is_success() {
            return Err(ColdShelfError::AccountError(format!("Steam Community returned HTTP {}", response.status())));
        }
        let mut body = String::new();
        std::io::Read::take(response, 8 * 1024 * 1024 + 1).read_to_string(&mut body)
            .map_err(|e| ColdShelfError::Http(e.to_string()))?;
        if body.len() > 8 * 1024 * 1024 {
            return Err(ColdShelfError::AccountError("Steam Community response is too large".into()));
        }
        Ok(body)
    };
    let id = app_id.to_string();
    let activity_input = serde_json::json!({
        "steamid": steam_id,
        "include_played_free_games": true,
        "include_extended_appinfo": true,
        "skip_unvetted_apps": false,
        "appids_filter": [app_id]
    }).to_string();
    let request = |endpoint: &str, extra: &[(&str, &str)]| -> Result<String> {
        let response = client
            .get(endpoint)
            .query(&[(credential_name, credential), ("steamid", steam_id)])
            .query(extra)
            .send()
            .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
        if !response.status().is_success() {
            return Err(ColdShelfError::AccountError(format!(
                "Steam returned HTTP {}",
                response.status()
            )));
        }
        response
            .text()
            .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))
    };
    let activity = request(
        "https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/",
        &[("input_json", &activity_input)],
    )
    .and_then(|body| parse_activity(&body, app_id))
    .or_else(|api_error| {
        if cookie.is_none() { return Err(api_error); }
        let url = format!("https://steamcommunity.com/profiles/{steam_id}/games/?tab=all");
        community_page(&url)
            .and_then(|body| parse_community_activity(&body, steam_id, app_id))
            .map_err(|fallback_error| {
                ColdShelfError::AccountError(format!("{fallback_error} (API: {api_error})"))
            })
    });
    let achievements = request(
        "https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/v1/",
        &[("appid", &id), ("l", language)],
    )
    .and_then(|body| parse_achievements(&body))
    .or_else(|api_error| {
        if cookie.is_none() { return Err(api_error); }
        let url = format!("https://steamcommunity.com/profiles/{steam_id}/achievements/{app_id}");
        community_page(&url)
            .and_then(|body| parse_community_achievements(&body, steam_id, app_id))
            .map_err(|fallback_error| {
                ColdShelfError::AccountError(format!("{fallback_error} (API: {api_error})"))
            })
    });
    Ok(build_activity_result(activity, achievements))
}

#[derive(Debug, Deserialize)]
struct SteamOwnedGamesEnvelope {
    response: SteamOwnedGamesResponse,
}

#[derive(Debug, Deserialize)]
struct SteamOwnedGamesResponse {
    game_count: usize,
    #[serde(default)]
    games: Vec<SteamOwnedGameRow>,
}

#[derive(Debug, Deserialize)]
struct SteamCommunityGamesEnvelope {
    #[serde(default, alias = "rgGames")]
    rg_games: Vec<SteamOwnedGameRow>,
}

#[derive(Debug, Deserialize)]
struct SteamOwnedGameRow {
    appid: u64,
    #[serde(default)]
    name: Option<String>,
}

fn map_steam_rows(rows: Vec<SteamOwnedGameRow>) -> Vec<OwnedCloudGame> {
    let mut by_id = std::collections::BTreeMap::new();
    for row in rows {
        let app_id = row.appid.to_string();
        let title = row
            .name
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("Steam App {app_id}"));
        by_id
            .entry(app_id.clone())
            .and_modify(|existing: &mut OwnedCloudGame| {
                if existing.title.starts_with("Steam App ") && !title.starts_with("Steam App ") {
                    existing.title = title.clone();
                }
            })
            .or_insert(OwnedCloudGame {
                store: StoreKind::Steam,
                store_app_id: app_id,
                title,
                platform: Platform::current(),
            });
    }
    let mut out: Vec<OwnedCloudGame> = by_id.into_values().collect();
    out.sort_by_key(|g| g.title.to_lowercase());
    out
}

/// Parses a Steam Web API `GetOwnedGames` JSON payload into `OwnedCloudGame` entries.
pub fn parse_owned_games_json(body: &str) -> Result<Vec<OwnedCloudGame>> {
    let env: SteamOwnedGamesEnvelope = serde_json::from_str(body)?;
    if env.response.game_count != env.response.games.len() {
        return Err(ColdShelfError::AccountError(
            "Steam owned games response is incomplete".to_owned(),
        ));
    }
    Ok(map_steam_rows(env.response.games))
}

/// Parses a Steam Community `rgGames` JSON array or object payload extracted from
/// `steamcommunity.com/my/games/?tab=all` (including private profiles while signed in).
pub fn parse_community_games_json(raw_json: &str) -> Result<Vec<OwnedCloudGame>> {
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if trimmed.starts_with('[') {
        let rows: Vec<SteamOwnedGameRow> = serde_json::from_str(trimmed)?;
        return Ok(map_steam_rows(rows));
    }
    let env: SteamCommunityGamesEnvelope = serde_json::from_str(trimmed)?;
    Ok(map_steam_rows(env.rg_games))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSteamSession {
    pub steam_id64: String,
    pub persona_name: Option<String>,
    pub access_token: Option<String>,
    pub fallback_games: Vec<OwnedCloudGame>,
}

/// Validates and normalizes captured Steam Webview session identity and optional fallback list.
pub fn parse_steam_session_payload(
    steam_id64: &str,
    persona_name: Option<&str>,
    access_token: Option<&str>,
    fallback_games_json: Option<&str>,
) -> Result<ParsedSteamSession> {
    let id = steam_id64.trim();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return Err(ColdShelfError::AccountError(
            "Valid numeric SteamID64 was not found in Steam session".to_owned(),
        ));
    }
    let persona_name = persona_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let access_token = access_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let fallback_games = match fallback_games_json {
        Some(raw) if !raw.trim().is_empty() => parse_community_games_json(raw)?,
        _ => Vec::new(),
    };
    Ok(ParsedSteamSession {
        steam_id64: id.to_owned(),
        persona_name,
        access_token,
        fallback_games,
    })
}

/// Extracts `webapi_token` from `https://store.steampowered.com/pointssummary/ajaxgetasyncconfig` JSON.
pub fn parse_steam_async_config_token(raw_json: &str) -> Option<String> {
    let parsed: serde_json::Value = serde_json::from_str(raw_json).ok()?;
    parsed
        .get("data")
        .and_then(|d| d.get("webapi_token"))
        .or_else(|| parsed.get("webapi_token"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn unescape_html_attr(raw: &str) -> String {
    raw.replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#39;", "'")
        .replace("&#039;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
}

/// Extracts owned games from Steam Community `games/?tab=all` HTML (`#gameslist_config` or `var rgGames = [...]`).
pub fn parse_steam_games_page_html(html: &str) -> Result<Vec<OwnedCloudGame>> {
    if let Some(attr_idx) = html.find("data-profile-gameslist=") {
        let rest = &html[attr_idx + "data-profile-gameslist=".len()..];
        let trimmed = rest.trim_start();
        if let Some(quote) = trimmed.chars().next().filter(|c| *c == '"' || *c == '\'') {
            if let Some(end) = trimmed[1..].find(quote) {
                let raw_attr = &trimmed[1..1 + end];
                let unescaped = unescape_html_attr(raw_attr);
                if let Ok(games) = parse_community_games_json(&unescaped) {
                    if !games.is_empty() {
                        return Ok(games);
                    }
                }
            }
        }
    }

    if let Some(rg_idx) = html.find("rgGames") {
        let after = &html[rg_idx..];
        if let Some(eq_idx) = after.find('=') {
            let after_eq = after[eq_idx + 1..].trim_start();
            if after_eq.starts_with('[') {
                let mut depth = 0i32;
                let mut in_str = false;
                let mut esc = false;
                let mut end_pos = None;
                for (i, ch) in after_eq.char_indices() {
                    if esc {
                        esc = false;
                        continue;
                    }
                    if ch == '\\' && in_str {
                        esc = true;
                        continue;
                    }
                    if ch == '"' {
                        in_str = !in_str;
                        continue;
                    }
                    if !in_str {
                        if ch == '[' {
                            depth += 1;
                        } else if ch == ']' {
                            depth -= 1;
                            if depth == 0 {
                                end_pos = Some(i + 1);
                                break;
                            }
                        }
                    }
                }
                if let Some(end) = end_pos {
                    return parse_community_games_json(&after_eq[..end]);
                }
            }
        }
    }

    Ok(Vec::new())
}

/// Fetches owned Steam games via `IPlayerService/GetOwnedGames/v1/` using a Steam Web API key.
pub fn fetch_owned_games(steam_id64: &str, api_key: &str) -> Result<Vec<OwnedCloudGame>> {
    fetch_owned_games_with_progress(steam_id64, api_key, None)
}

/// Fetches owned Steam games via API key with progress callbacks.
pub fn fetch_owned_games_with_progress(
    steam_id64: &str,
    api_key: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    emit_progress(
        progress,
        StoreKind::Steam,
        "fetching_pages",
        0,
        None,
        Some(1),
        Some("Querying Steam Web API GetOwnedGames".to_owned()),
    );
    let games = fetch_owned_games_query(
        &[
            ("key", api_key),
            ("steamid", steam_id64),
            ("include_appinfo", "1"),
            ("include_played_free_games", "1"),
            ("skip_unvetted_apps", "0"),
        ],
        steam_id64,
    )?;
    emit_progress(
        progress,
        StoreKind::Steam,
        "merging_catalog",
        games.len(),
        Some(games.len()),
        Some(1),
        None,
    );
    Ok(games)
}

/// Fetches owned Steam games via `IPlayerService/GetOwnedGames/v1/` using the user's own
/// Webview session `access_token` (no Steam Web API key required; works on private profiles).
pub fn fetch_owned_games_with_access_token(
    steam_id64: &str,
    access_token: &str,
) -> Result<Vec<OwnedCloudGame>> {
    fetch_owned_games_with_access_token_progress(steam_id64, access_token, None)
}

/// Fetches owned Steam games using session `webapi_token` with progress callbacks.
pub fn fetch_owned_games_with_access_token_progress(
    steam_id64: &str,
    access_token: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    emit_progress(
        progress,
        StoreKind::Steam,
        "fetching_pages",
        0,
        None,
        Some(1),
        Some("Querying Steam GetOwnedGames with session token".to_owned()),
    );
    let games = fetch_owned_games_query(
        &[
            ("access_token", access_token),
            ("steamid", steam_id64),
            ("include_appinfo", "1"),
            ("include_played_free_games", "1"),
            ("skip_unvetted_apps", "0"),
        ],
        steam_id64,
    )?;
    emit_progress(
        progress,
        StoreKind::Steam,
        "merging_catalog",
        games.len(),
        Some(games.len()),
        Some(1),
        None,
    );
    Ok(games)
}

fn extract_html_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start_tag = lower.find("<title>")?;
    let rest_start = start_tag + "<title>".len();
    let end_rel = lower[rest_start..].find("</title>")?;
    let raw = &html[rest_start..rest_start + end_rel];
    let collapsed: String = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect();
    let trimmed = collapsed.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Parses a Steam community `games/?tab=all` page (modern `valve-ssr-data` or legacy
/// `gameslist_config`/`rgGames`) after verifying the HTML came from an authenticated session.
pub fn parse_authenticated_steam_games_page_html_for_user(
    html: &str,
    expected_steam_id: Option<&str>,
) -> Result<Vec<OwnedCloudGame>> {
    if let Some(ssr_result) = parse_ssr_owned_games(html, expected_steam_id) {
        return ssr_result;
    }
    let has_games_marker = html.contains("gameslist_config")
        || html.contains("data-profile-gameslist")
        || html.contains("rgGames");
    if !has_games_marker {
        let msg = match extract_html_title(html) {
            Some(title) => format!(
                "Steam community session is not authenticated for this profile (page title: '{title}')"
            ),
            None => "Steam community session is not authenticated for this profile".to_owned(),
        };
        return Err(ColdShelfError::AccountError(msg));
    }
    parse_steam_games_page_html(html)
}

/// Parses a Steam community `games/?tab=all` page only after verifying that the HTML
/// came from an authenticated session (contains game list payload markers rather than a login gate).
pub fn parse_authenticated_steam_games_page_html(html: &str) -> Result<Vec<OwnedCloudGame>> {
    parse_authenticated_steam_games_page_html_for_user(html, None)
}

/// Fallback: fetches owned games from `steamcommunity.com/profiles/{steam_id64}/games/?tab=all`
/// using authenticated session cookies if `webapi_token` returns 401/403.
pub fn fetch_owned_games_from_community_page(
    steam_id64: &str,
    cookie_header: &str,
) -> Result<Vec<OwnedCloudGame>> {
    fetch_owned_games_from_community_page_progress(steam_id64, cookie_header, None)
}

/// Fetches owned Steam games from the authenticated Steam Community profile page with progress callbacks.
pub fn fetch_owned_games_from_community_page_progress(
    steam_id64: &str,
    cookie_header: &str,
    progress: Option<SyncProgressFn<'_>>,
) -> Result<Vec<OwnedCloudGame>> {
    emit_progress(
        progress,
        StoreKind::Steam,
        "fetching_pages",
        0,
        None,
        Some(1),
        Some("Fetching Steam library from authenticated community session".to_owned()),
    );
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(STEAM_USER_AGENT)
        .build()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    let url = format!("https://steamcommunity.com/profiles/{steam_id64}/games/?tab=all");
    let resp = client
        .get(&url)
        .header("Cookie", cookie_header)
        .header(
            "Accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Referer", "https://steamcommunity.com/")
        .send()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "Steam community games page ({url}) returned HTTP {}",
            resp.status()
        )));
    }
    let html = resp
        .text()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    let games = parse_authenticated_steam_games_page_html_for_user(&html, Some(steam_id64))?;
    emit_progress(
        progress,
        StoreKind::Steam,
        "merging_catalog",
        games.len(),
        Some(games.len()),
        Some(1),
        None,
    );
    Ok(games)
}

fn fetch_owned_games_query(
    query: &[(&str, &str)],
    steam_id64: &str,
) -> Result<Vec<OwnedCloudGame>> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(STEAM_USER_AGENT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;

    let endpoint = "https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/";
    let resp = client
        .get(endpoint)
        .query(query)
        .send()
        .map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;

    if !resp.status().is_success() {
        return Err(ColdShelfError::AccountError(format!(
            "Steam API {endpoint} returned HTTP {} for steamid {steam_id64}",
            resp.status()
        )));
    }
    let body = resp.text().map_err(|e| ColdShelfError::Http(e.without_url().to_string()))?;
    parse_owned_games_json(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn community_page(cache: &serde_json::Value, viewer: &str, logged_in: bool) -> String {
        format!("<script type=\"application/json\" id=\"valve-ssr-data\">{}</script>",
            serde_json::json!({"UserConfig":{"logged_in":logged_in,"steamid":viewer},"renderContext":{"queryData":cache.to_string()}}))
    }

    #[test]
    fn community_activity_requires_authenticated_exact_identity_and_game() {
        let id = "76561198000000001";
        let cache = serde_json::json!({"queries":[{"queryKey":["OwnedGames",id,0],"state":{"status":"success","data":[
            {"appid":620,"playtime_forever":61,"rtime_last_played":1700000000},
            {"appid":400,"playtime_forever":0,"rtime_last_played":0}
        ]}}]});
        let page = community_page(&cache, id, true);
        assert_eq!(parse_community_activity(&page, id, 620).unwrap(), (Some(61), Some(1700000000)));
        assert_eq!(parse_community_activity(&page, id, 400).unwrap(), (Some(0), None));
        assert!(parse_community_activity(&page, id, 123).is_err());
        assert!(parse_community_activity(&page, "76561198000000002", 620).is_err());
        assert!(parse_community_activity(&community_page(&cache, id, false), id, 620).is_err());
        let mut bad = cache.clone();
        bad["queries"][0]["state"]["data"][0]["playtime_forever"] = "invalid".into();
        assert!(parse_community_activity(&community_page(&bad, id, true), id, 620).is_err());
        let mut duplicate = cache.clone();
        let row = duplicate["queries"][0]["state"]["data"][0].clone();
        duplicate["queries"][0]["state"]["data"].as_array_mut().unwrap().push(row);
        assert!(parse_community_activity(&community_page(&duplicate, id, true), id, 620).is_err());
    }

    #[test]
    fn community_schema_v2_validates_sparse_progress_and_group_totals() {
        let id = "76561198000000001";
        let cache = serde_json::json!({"queries":[
            {"queryKey":["achievements",620,"schema_v2"],"state":{"status":"success","data":{"appid":620,"schema_hash":2,"groups":[
                {"id":1,"achievements":[{"api_name":"A","internal_key":1},{"api_name":"B","internal_key":2}]}
            ]}}},
            {"queryKey":["achievements",620,"user_achievements",id],"state":{"status":"success","data":{"appid":620,"steamid":id,"schema_hash":2,
                "achievements":{"1":{"internal_key":1,"unlocked":true,"unlock_time":1700000000}},
                "groups":{"1":{"groupid":1,"completed_achievements":1}}
            }}}
        ]});
        let page = community_page(&cache, id, true);
        let items = parse_community_achievements(&page, id, 620).unwrap();
        assert_eq!(items.len(), 2);
        assert!(items[0].unlocked);
        assert_eq!(items[0].unlocked_at, Some(1700000000));
        assert!(!items[1].unlocked);
        let mut partial = cache.clone();
        partial["queries"][1]["state"]["data"]["achievements"] = serde_json::json!({});
        assert!(parse_community_achievements(&community_page(&partial, id, true), id, 620).is_err());
        let mut bad_hash = cache.clone();
        bad_hash["queries"][1]["state"]["data"]["schema_hash"] = 3.into();
        assert!(parse_community_achievements(&community_page(&bad_hash, id, true), id, 620).is_err());
        let mut wrong_user = cache.clone();
        wrong_user["queries"][1]["state"]["data"]["steamid"] = "76561198000000002".into();
        assert!(parse_community_achievements(&community_page(&wrong_user, id, true), id, 620).is_err());
        let mut progress_only = cache.clone();
        progress_only["queries"][1]["state"]["data"]["achievements"]["2"] =
            serde_json::json!({"internal_key":2,"progress_int":15});
        let items = parse_community_achievements(&community_page(&progress_only, id, true), id, 620).unwrap();
        assert!(!items[1].unlocked);
        progress_only["queries"][1]["state"]["data"]["achievements"]["2"]["unlock_time"] = 1700000000.into();
        assert!(parse_community_achievements(&community_page(&progress_only, id, true), id, 620).is_err());
        progress_only["queries"][1]["state"]["data"]["achievements"]["2"] =
            serde_json::json!({"internal_key":2,"progress_int":"invalid"});
        assert!(parse_community_achievements(&community_page(&progress_only, id, true), id, 620).is_err());
    }

    #[test]
    fn community_achievements_require_matching_account_and_complete_progress() {
        let cache = serde_json::json!({"queries":[
            {"queryKey":["achievements",620,"schema"],"state":{"status":"success","data":{"schema_hash":2,"groups":[{"achievements":[
                {"api_name":"A","internal_key":1,"name":"First"},
                {"api_name":"B","internal_key":2,"description":"Second"}
            ]}]}}},
            {"queryKey":["achievements",620,"user_achievements","76561198000000001"],"state":{"status":"success","data":{"schema_hash":2,"achievements":{
                "1":{"internal_key":1,"unlocked":true,"unlock_time":1700000000},
                "2":{"internal_key":2,"unlocked":false}
            }}}}
        ]});
        let page = |cache: &serde_json::Value, viewer: &str| format!(
            "<script type=\"application/json\" id=\"valve-ssr-data\">{}</script>",
            serde_json::json!({"UserConfig":{"logged_in":true,"steamid":viewer},"renderContext":{"queryData":cache.to_string()}})
        );
        let html = page(&cache, "76561198000000001");
        let achievements = parse_community_achievements(&html, "76561198000000001", 620).unwrap();
        assert_eq!(achievements.len(), 2);
        assert!(achievements[0].unlocked);
        assert_eq!(achievements[0].unlocked_at, Some(1700000000));
        assert!(!achievements[1].unlocked);
        assert!(parse_community_achievements(&html, "76561198000000002", 620).is_err());
        assert!(parse_community_achievements(&html, "76561198000000001", 621).is_err());
        let mut partial = cache.clone();
        partial["queries"][1]["state"]["data"]["achievements"].as_object_mut().unwrap().remove("2");
        assert!(parse_community_achievements(&page(&partial, "76561198000000001"), "76561198000000001", 620).is_err());
        let mut failed = cache.clone();
        failed["queries"][1]["state"]["status"] = "error".into();
        assert!(parse_community_achievements(&page(&failed, "76561198000000001"), "76561198000000001", 620).is_err());
    }

    #[test]
    fn activity_cookie_token_must_match_linked_account() {
        let cookie = "sessionid=abc; steamLoginSecure=76561198000000001%7C%7Cheader.body.sig";
        assert_eq!(token_from_cookie(cookie, "76561198000000001").as_deref(), Some("header.body.sig"));
        assert_eq!(token_from_cookie(cookie, "76561198000000002"), None);
        assert_eq!(token_from_cookie("sessionid=abc", "76561198000000001"), None);
    }

    #[test]
    fn activity_distinguishes_zero_from_missing_and_rejects_partial_responses() {
        assert_eq!(parse_activity(r#"{"response":{"game_count":1,"games":[{"appid":620,"playtime_forever":0,"rtime_last_played":0}]}}"#, 620).unwrap(), (Some(0), None));
        assert_eq!(
            parse_activity(
                r#"{"response":{"game_count":1,"games":[{"appid":620}]}}"#,
                620
            )
            .unwrap(),
            (None, None)
        );
        assert!(parse_activity(r#"{"response":{}}"#, 620).is_err());
        assert!(parse_activity(
            r#"{"response":{"game_count":2,"games":[{"appid":620}]}}"#,
            620
        )
        .is_err());
        assert!(parse_activity(
            r#"{"response":{"game_count":1,"games":[{"appid":400}]}}"#,
            620
        )
        .is_err());
    }

    #[test]
    fn achievements_preserve_unlock_details_and_reject_missing_results() {
        let rows = parse_achievements(r#"{"playerstats":{"success":true,"achievements":[{"apiname":"FIRST","name":"First","description":"Done","achieved":1,"unlocktime":123},{"apiname":"SECRET","achieved":0,"unlocktime":0}]}}"#).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name.as_deref(), Some("First"));
        assert_eq!(rows[0].unlocked_at, Some(123));
        assert!(!rows[1].unlocked);
        assert_eq!(rows[1].unlocked_at, None);
        assert!(parse_achievements(r#"{"playerstats":{"success":false}}"#).is_err());
        assert!(parse_achievements(r#"{"playerstats":{"success":true}}"#).is_err());
        assert!(parse_achievements(
            r#"{"playerstats":{"success":true,"achievements":[{"apiname":"BAD","achieved":2}]}}"#
        )
        .is_err());
    }

    #[test]
    fn parses_steam_get_owned_games_payload() {
        let json = r#"{
            "response": {
                "game_count": 3,
                "games": [
                    { "appid": 620, "name": "Portal 2" },
                    { "appid": 400, "name": "Portal" },
                    { "appid": 620, "name": "Zzz Duplicate AppId" }
                ]
            }
        }"#;
        let games = parse_owned_games_json(json).unwrap();
        assert_eq!(games.len(), 2);
        assert_eq!(games[0].title, "Portal");
        assert_eq!(games[1].store_app_id, "620");
        assert_eq!(games[1].title, "Portal 2");
        assert!(parse_owned_games_json(r#"{"response":{}}"#).is_err());
        assert!(parse_owned_games_json(r#"{"response":{"game_count":1,"games":[]}}"#).is_err());
        assert!(parse_owned_games_json(r#"{"response":{"game_count":0}}"#).unwrap().is_empty());
    }

    #[test]
    fn parses_steam_community_rggames_array_and_session_payload() {
        let raw_rg = r#"[
            {"appid": 730, "name": "Counter-Strike 2"},
            {"appid": 440, "name": "Team Fortress 2"}
        ]"#;
        let parsed = parse_steam_session_payload(
            "76561198000000001",
            Some("Archivist"),
            Some("tok_abc123"),
            Some(raw_rg),
        )
        .unwrap();
        assert_eq!(parsed.steam_id64, "76561198000000001");
        assert_eq!(parsed.persona_name.as_deref(), Some("Archivist"));
        assert_eq!(parsed.access_token.as_deref(), Some("tok_abc123"));
        assert_eq!(parsed.fallback_games.len(), 2);
        assert_eq!(parsed.fallback_games[0].title, "Counter-Strike 2");
        assert_eq!(parsed.fallback_games[1].store_app_id, "440");

        let obj_rg = r#"{"rgGames":[{"appid": 220, "name": "Half-Life 2"}]}"#;
        let parsed_obj = parse_community_games_json(obj_rg).unwrap();
        assert_eq!(parsed_obj.len(), 1);
        assert_eq!(parsed_obj[0].title, "Half-Life 2");
    }

    #[test]
    fn parses_steam_async_config_token_and_html_games_page_fallback() {
        let cfg = r#"{"success":1,"data":{"webapi_token":"eyAidHlwIjogIkpXVCJ9.sample"}}"#;
        assert_eq!(
            parse_steam_async_config_token(cfg).as_deref(),
            Some("eyAidHlwIjogIkpXVCJ9.sample")
        );

        let html_cfg = r#"<html><div id="gameslist_config" data-profile-gameslist="{&quot;rgGames&quot;:[{&quot;appid&quot;:620,&quot;name&quot;:&quot;Portal 2&quot;}]}"></div></html>"#;
        let games = parse_steam_games_page_html(html_cfg).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].store_app_id, "620");
        assert_eq!(games[0].title, "Portal 2");

        let html_script = r#"<script>var rgGames = [{"appid":400,"name":"Portal"}];</script>"#;
        let script_games = parse_steam_games_page_html(html_script).unwrap();
        assert_eq!(script_games.len(), 1);
        assert_eq!(script_games[0].store_app_id, "400");
    }

    #[test]
    fn parse_authenticated_steam_games_page_html_requires_auth_markers() {
        let logged_out_html =
            r#"<html><head><title>Sign In</title></head><body><div>Please log in</div></body></html>"#;
        let err = parse_authenticated_steam_games_page_html(logged_out_html).unwrap_err();
        assert!(err.to_string().contains("Sign In"));

        let empty_authed = r#"<html><div id="gameslist_config" data-profile-gameslist="{&quot;rgGames&quot;:[]}"></div></html>"#;
        let empty_games = parse_authenticated_steam_games_page_html(empty_authed).unwrap();
        assert!(empty_games.is_empty());

        let populated_authed = r#"<html><div id="gameslist_config" data-profile-gameslist="{&quot;rgGames&quot;:[{&quot;appid&quot;:570,&quot;name&quot;:&quot;Dota &#039;Test&#039;&quot;}]}"></div></html>"#;
        let games = parse_authenticated_steam_games_page_html(populated_authed).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].store_app_id, "570");
        assert_eq!(games[0].title, "Dota 'Test'");
    }

    #[test]
    fn build_activity_result_marks_last_played_error_when_activity_fails() {
        let failed = build_activity_result(
            Err(ColdShelfError::AccountError("Steam returned HTTP 401".into())),
            Err(ColdShelfError::AccountError("Steam returned HTTP 403".into())),
        );
        assert_eq!(failed.playtime_minutes, None);
        assert_eq!(failed.last_played, None);
        assert_eq!(
            failed.playtime_error.as_deref(),
            Some("account error: Steam returned HTTP 401")
        );
        assert_eq!(
            failed.last_played_error.as_deref(),
            Some("account error: Steam returned HTTP 401")
        );
        assert_eq!(
            failed.achievements_error.as_deref(),
            Some("account error: Steam returned HTTP 403")
        );

        let ok_never_played = build_activity_result(Ok((Some(0), None)), Ok(Vec::new()));
        assert_eq!(ok_never_played.playtime_minutes, Some(0));
        assert_eq!(ok_never_played.last_played, None);
        assert_eq!(ok_never_played.playtime_error, None);
        assert_eq!(ok_never_played.last_played_error, None);
        assert_eq!(ok_never_played.achievements_error, None);
    }

    #[test]
    fn parse_authenticated_steam_games_page_html_supports_valve_ssr_data() {
        let id = "76561198000000001";
        let ssr_page = |logged_in: bool, viewer: &str, rows: serde_json::Value| -> String {
            let query_data = serde_json::json!({
                "queries": [{
                    "queryKey": ["OwnedGames", id, 0],
                    "state": {
                        "status": "success",
                        "data": rows
                    }
                }]
            })
            .to_string();
            format!(
                "<html><head><title>Steam Topluluğu :: TestUser :: Oyunlar</title></head><script type=\"application/json\" id=\"valve-ssr-data\">{}</script></html>",
                serde_json::json!({
                    "UserConfig": { "logged_in": logged_in, "steamid": viewer },
                    "renderContext": { "queryData": query_data }
                })
            )
        };

        let valid = ssr_page(
            true,
            id,
            serde_json::json!([
                {"appid": 435790, "name": "10 SECOND NINJA X"},
                {"appid": 620, "name": "Portal 2"}
            ]),
        );
        let parsed = parse_authenticated_steam_games_page_html_for_user(&valid, Some(id)).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].title, "10 SECOND NINJA X");
        assert_eq!(parsed[1].title, "Portal 2");

        let unauthed = ssr_page(false, id, serde_json::json!([]));
        let unauthed_err =
            parse_authenticated_steam_games_page_html_for_user(&unauthed, Some(id)).unwrap_err();
        assert!(unauthed_err.to_string().contains("not authenticated"));

        let mismatch_err =
            parse_authenticated_steam_games_page_html_for_user(&valid, Some("76561198000000002"))
                .unwrap_err();
        assert!(mismatch_err.to_string().contains("does not match"));

        let empty_ok =
            parse_authenticated_steam_games_page_html_for_user(&ssr_page(true, id, serde_json::json!([])), Some(id))
                .unwrap();
        assert!(empty_ok.is_empty());
    }
}
