//! Unified metadata & artwork providers (Steam, GOG, Epic, Xbox/Microsoft, Amazon,
//! PCGamingWiki, Lutris, Wikipedia, and optional SteamGridDB keyring override).

pub mod epic;
pub mod gog;
pub mod open_sources;
pub mod steam;
pub mod xbox;

use crate::accounts::keyring_store::{delete_secret, load_secret, store_secret};
use crate::error::Result;

const STEAMGRIDDB_API_KEY_SECRET: &str = "coldshelf:steamgriddb_api_key";

/// Saves (or clears when empty) the user's SteamGridDB API key in the OS credential vault.
pub fn save_steamgriddb_api_key(api_key: &str) -> Result<()> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        return delete_secret(STEAMGRIDDB_API_KEY_SECRET);
    }
    store_secret(STEAMGRIDDB_API_KEY_SECRET, trimmed)
}

/// Returns `true` if a SteamGridDB API key is stored in the OS credential vault.
pub fn has_steamgriddb_api_key() -> Result<bool> {
    Ok(load_secret(STEAMGRIDDB_API_KEY_SECRET)?
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false))
}

pub(crate) fn load_steamgriddb_api_key() -> Result<Option<String>> {
    Ok(load_secret(STEAMGRIDDB_API_KEY_SECRET)?
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty()))
}

// Backward-compatible re-exports so callers referencing `metadata::providers::*` keep compiling cleanly.
pub use crate::metadata::artwork_io::{
    classify_cover_aspect, inspect_image_dimensions_bytes, inspect_image_dimensions_path,
    is_preferred_portrait,
};
pub use crate::metadata::steam_local::resolve_local_store_cache_with_roots;
pub(crate) use crate::metadata::types::percent_encode;
pub use crate::metadata::types::{
    normalize_title_for_search, AmazonLocalMeta, ArtworkBundle, GogCatalogMatch,
    MetadataResolveInput, SteamAppDetails,
};

pub use epic::{parse_epic_graphql_json, search_epic_store_catalog};
pub use gog::{fetch_gog_product_by_id, parse_gog_catalog_candidates, parse_gog_catalog_json};
pub use open_sources::{
    parse_lutris_search_json, parse_pcgamingwiki_cargo_json, parse_pcgamingwiki_wikitext_infobox,
    parse_steamgriddb_asset_url, parse_steamgriddb_asset_urls, parse_steamgriddb_search_best_id,
    parse_steamgriddb_search_first_id, resolve_amazon_local_metadata, search_lutris,
    search_pcgamingwiki, search_wikipedia_fallback,
};
pub use steam::{
    fetch_steam_store_browse_items, fetch_steamcmd_library_assets, parse_steam_appdetails_json,
    parse_steam_store_browse_json, parse_steam_storesearch_appid,
    parse_steam_storesearch_candidates, parse_steamcmd_info_json, SteamBrowseAssets,
    SteamCmdAssets,
};
pub use xbox::{
    fetch_microsoft_store_by_id, parse_microsoft_displaycatalog_json, search_microsoft_store,
};
