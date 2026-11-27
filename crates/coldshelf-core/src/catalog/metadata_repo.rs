//! SQLite `game_metadata` repository with schema-version invalidation and `user_locked` protection.

use super::ColdShelfCatalog;
use crate::error::Result;
use crate::model::{
    CoverAspect, GameRichMetadata, MediaAssetOption, CURRENT_METADATA_SCHEMA_VERSION,
};
use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension};
use std::collections::HashMap;
use std::path::PathBuf;

impl ColdShelfCatalog {
    /// Clears cached rich metadata rows (`include_locked = true` clears all rows; `false` preserves `user_locked` rows).
    pub fn clear_metadata_cache(&self, include_locked: bool) -> Result<usize> {
        let deleted = if include_locked {
            self.conn.execute("DELETE FROM game_metadata", [])?
        } else {
            self.conn
                .execute("DELETE FROM game_metadata WHERE user_locked = 0", [])?
        };
        Ok(deleted)
    }

    /// Inserts or updates cached rich metadata and local artwork paths for a game key.
    /// Respects `user_locked` rows so background sync never overwrites manual Fix Match locks.
    pub fn upsert_game_metadata(&self, meta: &GameRichMetadata) -> Result<()> {
        self.upsert_game_metadata_with_replace(meta, false)
    }

    /// Inserts or updates cached rich metadata; when `force_replace` is `true` and the existing row is unlocked,
    /// replaces previously cached fields cleanly instead of retaining stale non-null values.
    pub fn upsert_game_metadata_with_replace(
        &self,
        meta: &GameRichMetadata,
        force_replace: bool,
    ) -> Result<()> {
        if !meta.user_locked {
            let locked: Option<i64> = self
                .conn
                .query_row(
                    "SELECT user_locked FROM game_metadata WHERE game_key = ?1",
                    params![meta.game_key],
                    |r| r.get(0),
                )
                .optional()?;
            if locked == Some(1) {
                return Ok(());
            }
        }

        let genres_json =
            serde_json::to_string(&meta.genres).unwrap_or_else(|_| "[]".to_owned());
        let gallery_assets_json =
            serde_json::to_string(&meta.gallery_assets).unwrap_or_else(|_| "[]".to_owned());
        let schema_version = if meta.schema_version == 0 {
            CURRENT_METADATA_SCHEMA_VERSION
        } else {
            meta.schema_version
        };
        let user_locked_int: i64 = if meta.user_locked { 1 } else { 0 };
        let force_int: i64 = if force_replace { 1 } else { 0 };

        self.conn.execute(
            "INSERT INTO game_metadata (
                game_key, title, description, developer, publisher, franchise, canonical_id, release_year,
                genres_json, cover_path, cover_aspect, cover_width, cover_height,
                hero_path, logo_path, icon_path, gallery_assets_json, source,
                match_confidence, schema_version, user_locked, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)
             ON CONFLICT(game_key) DO UPDATE SET
                title = excluded.title,
                description = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version OR ?23 = 1 THEN excluded.description
                    ELSE COALESCE(excluded.description, game_metadata.description)
                END,
                developer = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version OR ?23 = 1 THEN excluded.developer
                    ELSE COALESCE(excluded.developer, game_metadata.developer)
                END,
                publisher = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version OR ?23 = 1 THEN excluded.publisher
                    ELSE COALESCE(excluded.publisher, game_metadata.publisher)
                END,
                franchise = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version OR ?23 = 1 THEN excluded.franchise
                    ELSE COALESCE(excluded.franchise, game_metadata.franchise)
                END,
                canonical_id = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version OR ?23 = 1 THEN excluded.canonical_id
                    ELSE COALESCE(excluded.canonical_id, game_metadata.canonical_id)
                END,
                release_year = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version OR ?23 = 1 THEN excluded.release_year
                    ELSE COALESCE(excluded.release_year, game_metadata.release_year)
                END,
                genres_json = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version OR ?23 = 1 THEN excluded.genres_json
                    WHEN excluded.genres_json != '[]' THEN excluded.genres_json
                    ELSE game_metadata.genres_json
                END,
                cover_path = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version OR ?23 = 1 THEN excluded.cover_path
                    ELSE COALESCE(excluded.cover_path, game_metadata.cover_path)
                END,
                cover_aspect = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version OR ?23 = 1 THEN excluded.cover_aspect
                    ELSE COALESCE(excluded.cover_aspect, game_metadata.cover_aspect)
                END,
                cover_width = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version OR ?23 = 1 THEN excluded.cover_width
                    ELSE COALESCE(excluded.cover_width, game_metadata.cover_width)
                END,
                cover_height = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version OR ?23 = 1 THEN excluded.cover_height
                    ELSE COALESCE(excluded.cover_height, game_metadata.cover_height)
                END,
                hero_path = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version OR ?23 = 1 THEN excluded.hero_path
                    ELSE COALESCE(excluded.hero_path, game_metadata.hero_path)
                END,
                logo_path = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version OR ?23 = 1 THEN excluded.logo_path
                    ELSE COALESCE(excluded.logo_path, game_metadata.logo_path)
                END,
                icon_path = CASE
                    WHEN excluded.user_locked = 1 OR excluded.schema_version > game_metadata.schema_version OR ?23 = 1 THEN excluded.icon_path
                    ELSE COALESCE(excluded.icon_path, game_metadata.icon_path)
                END,
                gallery_assets_json = CASE
                    WHEN ?23 = 1 THEN excluded.gallery_assets_json
                    WHEN excluded.gallery_assets_json != '[]' THEN excluded.gallery_assets_json
                    ELSE game_metadata.gallery_assets_json
                END,
                source = excluded.source,
                match_confidence = excluded.match_confidence,
                schema_version = excluded.schema_version,
                user_locked = excluded.user_locked,
                updated_at = excluded.updated_at",
            params![
                meta.game_key,
                meta.title,
                meta.description,
                meta.developer,
                meta.publisher,
                meta.franchise,
                meta.canonical_id,
                meta.release_year,
                genres_json,
                meta.cover_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                meta.cover_aspect.map(|a| a.as_str().to_owned()),
                meta.cover_width.map(i64::from),
                meta.cover_height.map(i64::from),
                meta.hero_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                meta.logo_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                meta.icon_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                gallery_assets_json,
                meta.source,
                meta.match_confidence,
                schema_version,
                user_locked_int,
                meta.updated_at.to_rfc3339(),
                force_int,
            ],
        )?;
        Ok(())
    }

    fn row_to_game_metadata(row: &rusqlite::Row<'_>) -> rusqlite::Result<GameRichMetadata> {
        let genres_raw: String = row.get(8)?;
        let genres: Vec<String> = serde_json::from_str(&genres_raw).unwrap_or_default();
        let cover_s: Option<String> = row.get(9)?;
        let cover_aspect_s: Option<String> = row.get(10)?;
        let cover_width: Option<u32> =
            row.get::<_, Option<i64>>(11)?.and_then(|v| u32::try_from(v).ok());
        let cover_height: Option<u32> =
            row.get::<_, Option<i64>>(12)?.and_then(|v| u32::try_from(v).ok());
        let hero_s: Option<String> = row.get(13)?;
        let logo_s: Option<String> = row.get(14)?;
        let icon_s: Option<String> = row.get(15)?;
        let gallery_raw: Option<String> = row.get(16)?;
        let gallery_assets: Vec<MediaAssetOption> = gallery_raw
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        let match_confidence: Option<f64> = row.get(18)?;
        let schema_version: u32 = row.get::<_, Option<u32>>(19)?.unwrap_or(1);
        let user_locked: bool = row.get::<_, Option<i64>>(20)?.unwrap_or(0) != 0;
        let ts_s: String = row.get(21)?;
        let updated_at = DateTime::parse_from_rfc3339(&ts_s)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());

        Ok(GameRichMetadata {
            game_key: row.get(0)?,
            title: row.get(1)?,
            description: row.get(2)?,
            developer: row.get(3)?,
            publisher: row.get(4)?,
            franchise: row.get(5)?,
            canonical_id: row.get(6)?,
            release_year: row.get(7)?,
            genres,
            cover_path: cover_s.map(PathBuf::from),
            cover_aspect: cover_aspect_s.as_deref().and_then(CoverAspect::from_str_opt),
            cover_width,
            cover_height,
            hero_path: hero_s.map(PathBuf::from),
            logo_path: logo_s.map(PathBuf::from),
            icon_path: icon_s.map(PathBuf::from),
            gallery_assets,
            source: row.get(17)?,
            match_confidence,
            user_locked,
            schema_version,
            updated_at,
        })
    }

    /// Reads cached rich metadata for a single `{store}:{store_app_id}` key.
    pub fn get_game_metadata(&self, game_key: &str) -> Result<Option<GameRichMetadata>> {
        let mut stmt = self.conn.prepare(
            "SELECT game_key, title, description, developer, publisher, franchise, canonical_id, release_year,
                    genres_json, cover_path, cover_aspect, cover_width, cover_height,
                    hero_path, logo_path, icon_path, gallery_assets_json, source,
                    match_confidence, schema_version, user_locked, updated_at
             FROM game_metadata WHERE game_key = ?1",
        )?;
        let item = stmt
            .query_row(params![game_key], Self::row_to_game_metadata)
            .optional()?;
        Ok(item)
    }

    /// Loads all cached rich metadata keyed by `{store}:{store_app_id}`.
    pub fn list_all_game_metadata(&self) -> Result<HashMap<String, GameRichMetadata>> {
        let mut stmt = self.conn.prepare(
            "SELECT game_key, title, description, developer, publisher, franchise, canonical_id, release_year,
                    genres_json, cover_path, cover_aspect, cover_width, cover_height,
                    hero_path, logo_path, icon_path, gallery_assets_json, source,
                    match_confidence, schema_version, user_locked, updated_at
             FROM game_metadata",
        )?;
        let rows = stmt.query_map([], Self::row_to_game_metadata)?;
        let mut map = HashMap::new();
        for r in rows {
            let item = r?;
            map.insert(item.game_key.clone(), item);
        }
        Ok(map)
    }
}
