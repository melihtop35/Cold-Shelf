//! SQLite `print_designs` repository & sequential `#ID` catalog numbering.

use super::ColdShelfCatalog;
use crate::error::Result;
use crate::print_studio::{BoxArtTemplate, SavedPrintDesign};
use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension};
use std::path::PathBuf;

impl ColdShelfCatalog {
    /// Inserts or updates a Print Studio design entry in SQLite.
    pub fn upsert_print_design(&self, design: &SavedPrintDesign) -> Result<()> {
        self.conn.execute(
            "INSERT INTO print_designs (
                design_id, game_key, game_title, template_kind, design_json,
                pdf_path, preview_thumb_path, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(design_id) DO UPDATE SET
                game_key = excluded.game_key,
                game_title = excluded.game_title,
                template_kind = excluded.template_kind,
                design_json = excluded.design_json,
                pdf_path = COALESCE(excluded.pdf_path, print_designs.pdf_path),
                preview_thumb_path = COALESCE(excluded.preview_thumb_path, print_designs.preview_thumb_path),
                updated_at = excluded.updated_at",
            params![
                design.design_id,
                design.game_key,
                design.game_title,
                design.template_kind.as_str(),
                design.design_json,
                design
                    .pdf_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                design
                    .preview_thumb_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned()),
                design.created_at.to_rfc3339(),
                design.updated_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    fn row_to_print_design(row: &rusqlite::Row<'_>) -> rusqlite::Result<SavedPrintDesign> {
        let tpl_s: String = row.get(3)?;
        let pdf_s: Option<String> = row.get(5)?;
        let thumb_s: Option<String> = row.get(6)?;
        let created_s: String = row.get(7)?;
        let updated_s: String = row.get(8)?;
        Ok(SavedPrintDesign {
            design_id: row.get(0)?,
            game_key: row.get(1)?,
            game_title: row.get(2)?,
            template_kind: BoxArtTemplate::from_str_slug(&tpl_s),
            design_json: row.get(4)?,
            pdf_path: pdf_s.map(PathBuf::from),
            preview_thumb_path: thumb_s.map(PathBuf::from),
            created_at: DateTime::parse_from_rfc3339(&created_s)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now()),
            updated_at: DateTime::parse_from_rfc3339(&updated_s)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now()),
        })
    }

    /// Lists all saved Print Studio designs ordered by most recently updated.
    pub fn list_print_designs(&self) -> Result<Vec<SavedPrintDesign>> {
        let mut stmt = self.conn.prepare(
            "SELECT design_id, game_key, game_title, template_kind, design_json,
                    pdf_path, preview_thumb_path, created_at, updated_at
             FROM print_designs ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], Self::row_to_print_design)?;
        let mut list = Vec::new();
        for r in rows {
            list.push(r?);
        }
        Ok(list)
    }

    /// Reads one saved Print Studio design by `design_id`.
    pub fn get_print_design(&self, design_id: &str) -> Result<Option<SavedPrintDesign>> {
        let mut stmt = self.conn.prepare(
            "SELECT design_id, game_key, game_title, template_kind, design_json,
                    pdf_path, preview_thumb_path, created_at, updated_at
             FROM print_designs WHERE design_id = ?1",
        )?;
        let item = stmt
            .query_row(params![design_id], Self::row_to_print_design)
            .optional()?;
        Ok(item)
    }

    /// Deletes a saved Print Studio design record by `design_id`.
    pub fn delete_print_design(&self, design_id: &str) -> Result<bool> {
        let affected = self.conn.execute(
            "DELETE FROM print_designs WHERE design_id = ?1",
            params![design_id],
        )?;
        Ok(affected > 0)
    }

    /// Computes the next available sequential archival catalog number (e.g. `#001`, `#002`).
    pub fn next_catalog_number(&self) -> Result<String> {
        let archives_count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM shelf_archives", [], |r| r.get(0))?;
        let designs_count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM print_designs", [], |r| r.get(0))?;
        let next = archives_count.max(designs_count).max(0) + 1;
        Ok(format!("#{next:03}"))
    }
}
