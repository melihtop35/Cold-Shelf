use super::{format_bytes, CliProgress};
use coldshelf_core::{
    list_classified_storage_volumes, scan_all_games, ColdShelfError, GameEntry, Platform,
    ScanConfig, StoreKind,
};
use std::path::PathBuf;

pub fn handle_plan_vault(
    drive: PathBuf,
    anchor: Option<String>,
    level: i32,
    json: bool,
) -> coldshelf_core::Result<()> {
    let volumes = list_classified_storage_volumes();
    let target_norm = drive
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase();
    let target_vol = volumes
        .iter()
        .find(|v| {
            v.mount_path
                .replace('\\', "/")
                .trim_end_matches('/')
                .to_ascii_lowercase()
                == target_norm
        })
        .ok_or_else(|| {
            ColdShelfError::InvalidPath(format!(
                "Drive '{}' not found among mounted volumes.",
                drive.display()
            ))
        })?;

    let installed = scan_all_games(&ScanConfig::default());
    let metadata_map = coldshelf_core::ColdShelfCatalog::default_catalog_path()
        .filter(|p| p.is_file())
        .and_then(|p| coldshelf_core::ColdShelfCatalog::open(&p).ok())
        .and_then(|c| c.list_all_game_metadata().ok())
        .unwrap_or_default();

    let resolved_anchor = anchor.as_deref().and_then(|q| {
        let ql = q.to_ascii_lowercase();
        installed
            .iter()
            .find(|g| {
                coldshelf_core::game_key(g) == ql
                    || g.store_app_id.to_ascii_lowercase() == ql
                    || g.title.to_ascii_lowercase().contains(&ql)
            })
            .map(coldshelf_core::game_key)
    });

    let plan = coldshelf_core::plan_vault_bundles(
        target_vol,
        &installed,
        &metadata_map,
        resolved_anchor.as_deref(),
        level,
    );

    if json {
        println!("{}", serde_json::to_string_pretty(&plan)?);
    } else {
        println!(
            "Vault Dry-Run Plan -> {} ({}) | Free: {} | Anchor: {}",
            plan.target_mount_path,
            plan.target_label,
            format_bytes(plan.available_free_bytes),
            plan.anchor_game_key.as_deref().unwrap_or("Auto Best-Fit")
        );
        if plan.scenarios.is_empty() {
            println!("  No fitting bundle scenarios found for available free space.");
        }
        for s in &plan.scenarios {
            println!(
                "  [{}] {} — {} game(s) | {} / {} ({:.1}% used, {} free left)",
                s.reason_badge.to_uppercase(),
                s.title,
                s.games.len(),
                format_bytes(s.total_estimated_bytes),
                format_bytes(plan.available_free_bytes),
                s.utilization_pct,
                format_bytes(s.remaining_free_bytes)
            );
            for g in &s.games {
                println!(
                    "      * {} ({:?}, ~{}){}",
                    g.game.title,
                    g.game.store,
                    format_bytes(g.estimated_bytes),
                    if g.is_anchor { " [ANCHOR]" } else { "" }
                );
            }
        }
    }
    Ok(())
}

pub fn handle_pack_vault(
    output: PathBuf,
    label: String,
    sources: Vec<PathBuf>,
    level: i32,
    parity: Option<u8>,
    enforce_removable: bool,
) -> coldshelf_core::Result<()> {
    let output = if enforce_removable && !output.is_absolute() {
        std::env::current_dir()?.join(output)
    } else {
        output
    };
    if enforce_removable {
        coldshelf_core::assert_removable_archive_target(&output)?;
    }
    let discovered = scan_all_games(&ScanConfig::default());
    let mut games = Vec::with_capacity(sources.len());
    for src in sources {
        if let Some(matched) = discovered.iter().find(|g| g.install_path == src) {
            games.push(matched.clone());
        } else {
            let dir_name = src
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Game")
                .to_owned();
            games.push(GameEntry {
                title: dir_name.clone(),
                store: StoreKind::Manual,
                store_app_id: dir_name.clone(),
                build_version: "1.0".to_owned(),
                install_path: src,
                install_dir_name: dir_name,
                executable_rel_path: None,
                size_bytes: 0,
                platform: Platform::current(),
            });
        }
    }
    let progress = CliProgress::new();
    let res = coldshelf_core::pack_games_into_vault(
        &coldshelf_core::VaultPackOptions {
            vault_root: output,
            vault_label: label,
            games,
            compression_level: level,
            parity_redundancy_pct: parity,
            enforce_removable_policy: enforce_removable,
        },
        Some(&progress),
        None,
    )?;
    eprintln!();
    println!(
        "VAULT OK '{}' [{}] -> {} ({} game(s), {} -> {})",
        res.vault_label,
        res.vault_id,
        res.vault_root.display(),
        res.total_games_in_vault,
        format_bytes(res.total_original_bytes),
        format_bytes(res.total_compressed_bytes)
    );
    Ok(())
}
