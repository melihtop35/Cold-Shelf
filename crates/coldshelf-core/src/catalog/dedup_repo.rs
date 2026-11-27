//! SQLite `dedup_exclusions` repository and preservation stats aggregation.

use super::ColdShelfCatalog;
use crate::error::Result;
use crate::model::CatalogStats;
use chrono::Utc;
use rusqlite::params;
use std::path::Path;

impl ColdShelfCatalog {
    /// Persists a user "Split / Not a Duplicate" exclusion override for `game_key`.
    pub fn add_dedup_exclusion(&self, game_key: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO dedup_exclusions (game_key, created_at) VALUES (?1, ?2)",
            params![game_key.trim(), Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    /// Lists all persisted Duplicate Hider exclusion keys sorted deterministically.
    pub fn list_dedup_exclusions(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT game_key FROM dedup_exclusions ORDER BY game_key ASC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    /// Clears all persisted Duplicate Hider exclusion overrides and returns the removed row count.
    pub fn clear_dedup_exclusions(&self) -> Result<usize> {
        let removed = self.conn.execute("DELETE FROM dedup_exclusions", [])?;
        Ok(removed)
    }

    /// Aggregates Collector & Preservation Hero Strip telemetry across all archived shelf items.
    pub fn compute_catalog_stats(&self) -> Result<CatalogStats> {
        let archives = self.list_shelf_archives()?;
        let archived_count = archives.len();
        let mut total_original_bytes = 0u64;
        let mut total_compressed_bytes = 0u64;
        let mut verified_or_parity_count = 0usize;

        for rec in &archives {
            total_original_bytes = total_original_bytes.saturating_add(rec.original_size_bytes);
            total_compressed_bytes =
                total_compressed_bytes.saturating_add(rec.compressed_size_bytes);

            let p = Path::new(&rec.archive_path);
            let is_protected_or_verified = p.join(".coldshelf/parity/parity_meta.json").is_file()
                || p.join(".coldshelf/checksums.b3").is_file()
                || p.is_file();
            if is_protected_or_verified {
                verified_or_parity_count += 1;
            }
        }

        let total_saved_bytes = total_original_bytes.saturating_sub(total_compressed_bytes);
        let health_pct = (verified_or_parity_count * 100)
            .checked_div(archived_count)
            .unwrap_or(100)
            .min(100) as u8;

        Ok(CatalogStats {
            archived_count,
            total_original_bytes,
            total_compressed_bytes,
            total_saved_bytes,
            verified_or_parity_count,
            health_pct,
        })
    }
}
