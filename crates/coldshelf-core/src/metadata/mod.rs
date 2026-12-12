//! Identity-First Multi-Source Keyless Metadata & Artwork Engine (`coldshelf-core::metadata`).
//!
//! 1. Identity-First Store Locks:
//!    - Steam numeric AppID: NEVER falls back to fuzzy title search; exhausts local flat/hashed
//!      `librarycache`, exact Steam CDN asset chain (`library_600x900_2x` -> `header.jpg`), and `appdetails`.
//!    - Xbox `StoreId`: queries Microsoft DisplayCatalog `bigIds` before cross-store search.
//!    - Epic Games: reads `.item` `CatalogNamespace`/`CatalogItemId` and queries Epic GraphQL first.
//!    - GOG numeric ID: queries `api.gog.com/products/{id}` first.
//!    - Amazon Games: reads local `ProductDetails.sqlite` artwork/details first.
//! 2. Cross-Store Multi-Source Scored Pipeline:
//!    Queries Steam `storesearch`, Epic GraphQL, GOG Catalog, Microsoft DisplayCatalog,
//!    PCGamingWiki Cargo, Wikipedia, and optional SteamGridDB, strictly gated by
//!    `matcher::MIN_MATCH_CONFIDENCE` (`0.65`) to eliminate false-positive covers.

pub mod artwork_io;
pub mod matcher;
pub mod pipeline;
pub mod providers;
pub mod query_filter;
pub mod source_policy;
pub mod steam_local;
pub mod types;

#[cfg(test)]
mod tests;

pub use providers as providers_extended;

pub use artwork_io::{
    build_artwork_http_client, cache_remote_media_asset, cache_remote_media_asset_with_client,
    classify_cover_aspect, embed_artwork_into_archive, inspect_image_dimensions_bytes,
    inspect_image_dimensions_path, is_preferred_portrait, lookup_cached_artwork_url,
    record_cached_artwork_url, save_uploaded_media_asset,
};
pub use matcher::{score_candidate, MIN_MATCH_CONFIDENCE};
pub use pipeline::{
    apply_metadata_candidate, fetch_game_artwork, filter_search_candidates,
    filter_search_candidates_with_filters, harvest_game_media_gallery,
    harvest_game_media_gallery_for_kind, is_metadata_complete, is_metadata_complete_on_disk,
    metadata_missing_fields_count, rank_candidates_for_gaps, resolve_game_metadata,
    resolve_game_metadata_with_policy, search_metadata_candidates,
};
pub use query_filter::{
    parse_search_query, ParsedSearchQuery, ProviderMask, SearchQueryFilters, YearCondition,
};
pub use source_policy::{
    apply_field_level_candidates, native_store_provider, source_matches_provider,
    MetadataFieldSources, MetadataSourceId,
};
pub use providers::{
    has_steamgriddb_api_key, parse_epic_graphql_json, parse_gog_catalog_candidates,
    parse_gog_catalog_json, parse_lutris_search_json, parse_microsoft_displaycatalog_json,
    parse_pcgamingwiki_cargo_json, parse_pcgamingwiki_wikitext_infobox,
    parse_steam_appdetails_json, parse_steam_store_browse_json, parse_steam_storesearch_appid,
    parse_steam_storesearch_candidates, parse_steamcmd_info_json, parse_steamgriddb_asset_url,
    parse_steamgriddb_asset_urls, parse_steamgriddb_search_best_id,
    parse_steamgriddb_search_first_id, save_steamgriddb_api_key, SteamBrowseAssets, SteamCmdAssets,
};
pub use steam_local::{
    resolve_local_store_cache_with_roots, select_steam_exact_id_cover_url,
    steam_exact_id_banner_fallback_urls, steam_exact_id_cover_urls,
    steam_exact_id_portrait_cover_urls,
};
pub use types::{
    fold_unicode_to_ascii, generate_fuzzy_fallback_queries, generate_search_queries,
    metadata_game_key, normalize_title_for_search, ArtworkBundle, GogCatalogMatch,
    MetadataResolveInput, SteamAppDetails,
};
