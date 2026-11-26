//! Artwork compatibility facade backed by the unified `coldshelf-core::metadata` pipeline.

pub use crate::metadata::{
    embed_artwork_into_archive, fetch_game_artwork, has_steamgriddb_api_key,
    parse_steamgriddb_asset_url, parse_steamgriddb_search_first_id, save_steamgriddb_api_key,
    ArtworkBundle,
};
