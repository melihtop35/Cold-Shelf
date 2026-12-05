use super::{format_bytes, CliProgress, PresetArg, StoreArg};
use coldshelf_core::stores::adapter_for;
use coldshelf_core::{
    apply_sync_back, compute_sync_diff, pack_archive, repair_shelf_volume, scan_shelf_health,
    ArchiveJobOptions, ColdShelfError, GameEntry, Platform, ShelfHealthStatus, StoreKind,
};
use std::path::PathBuf;

pub struct PackArgs {
    pub source: PathBuf,
    pub output: PathBuf,
    pub title: Option<String>,
    pub store: StoreArg,
    pub app_id: Option<String>,
    pub version_tag: Option<String>,
    pub preset: PresetArg,
    pub custom_mb: Option<u64>,
    pub level: i32,
    pub iso: bool,
    pub parity: Option<u8>,
    pub extra_files: Vec<PathBuf>,
}

pub fn handle_pack(args: PackArgs) -> coldshelf_core::Result<()> {
    let store_kind: StoreKind = args.store.into();
    let dir_name = args
        .source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Game")
        .to_owned();
    let resolved_title = args.title.clone().unwrap_or_else(|| dir_name.clone());
    let mut game = GameEntry {
        title: resolved_title,
        store: store_kind,
        store_app_id: args.app_id.clone().unwrap_or_else(|| dir_name.clone()),
        build_version: args.version_tag.clone().unwrap_or_else(|| "1.0".to_owned()),
        install_path: args.source.clone(),
        install_dir_name: dir_name,
        executable_rel_path: None,
        size_bytes: 0,
        platform: Platform::current(),
    };
    if let Ok(found) = adapter_for(store_kind).scan_games(std::slice::from_ref(&args.source)) {
        if let Some(mut matched) = found.into_iter().find(|g| g.install_path == args.source) {
            if let Some(t) = args.title {
                matched.title = t;
            }
            if let Some(id) = args.app_id {
                matched.store_app_id = id;
            }
            if let Some(v) = args.version_tag {
                matched.build_version = v;
            }
            game = matched;
        }
    }

    let progress = CliProgress::new();
    let res = pack_archive(
        &game,
        &ArchiveJobOptions {
            source_dir: args.source,
            output_dir: args.output,
            media_preset: args.preset.into(),
            custom_volume_bytes: args.custom_mb.map(|mb| mb * 1024 * 1024),
            max_chunk_bytes: None,
            compression_level: args.level,
            emit_iso: args.iso,
            parity_redundancy_pct: args.parity,
            extra_files: args.extra_files,
            extra_notes: Default::default(),
        },
        Some(&progress),
        None,
    )?;
    eprintln!();
    println!(
        "Archived '{}' ({} volume(s), {} -> {}, stream BLAKE3: {})",
        res.manifest.game.title,
        res.volume_count,
        format_bytes(res.original_size_bytes),
        format_bytes(res.compressed_size_bytes),
        res.stream_blake3
    );
    for p in res.output_paths {
        println!("  -> {}", p.display());
    }
    Ok(())
}

pub struct SyncBackArgs {
    pub source: PathBuf,
    pub archive_vol1: PathBuf,
    pub title: Option<String>,
    pub store: StoreArg,
    pub version_tag: String,
    pub level: i32,
    pub parity: Option<u8>,
    pub dry_run: bool,
    pub enforce_removable: bool,
}

pub fn handle_sync_back(args: SyncBackArgs) -> coldshelf_core::Result<()> {
    if args.dry_run {
        let diff = compute_sync_diff(&args.source, &args.archive_vol1, Some(&args.version_tag))?;
        println!(
            "SYNC DIFF '{}' [{}]: +{} added, ~{} modified, -{} deleted, {} unchanged",
            diff.game_title,
            diff.archive_id,
            diff.added_files.len(),
            diff.modified_files.len(),
            diff.deleted_files.len(),
            diff.unchanged_count
        );
    } else {
        let archive_vol1 = if args.enforce_removable && !args.archive_vol1.is_absolute() {
            std::env::current_dir()?.join(&args.archive_vol1)
        } else {
            args.archive_vol1.clone()
        };
        if args.enforce_removable {
            coldshelf_core::assert_removable_archive_target(&archive_vol1)?;
        }
        let dir_name = args
            .source
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Game")
            .to_owned();
        let store_kind: StoreKind = args.store.into();
        let game = GameEntry {
            title: args.title.unwrap_or_else(|| dir_name.clone()),
            store: store_kind,
            store_app_id: dir_name.clone(),
            build_version: args.version_tag,
            install_path: args.source,
            install_dir_name: dir_name,
            executable_rel_path: None,
            size_bytes: 0,
            platform: Platform::current(),
        };
        let progress = CliProgress::new();
        let res = apply_sync_back(
            &game,
            &archive_vol1,
            args.level,
            args.parity,
            args.enforce_removable,
            Some(&progress),
            None,
        )?;
        eprintln!();
        println!(
            "SYNC-BACK OK [{}]: +{} added, ~{} modified, -{} deleted (new size {}, parity_regenerated={})",
            res.archive_id,
            res.added_count,
            res.modified_count,
            res.deleted_count,
            format_bytes(res.new_compressed_size_bytes),
            res.parity_regenerated
        );
    }
    Ok(())
}

pub fn handle_health(volume_dir: PathBuf, repair: bool, json: bool) -> coldshelf_core::Result<()> {
    if repair {
        let res = repair_shelf_volume(&volume_dir)?;
        if json {
            println!("{}", serde_json::to_string_pretty(&res)?);
        } else {
            println!(
                "REPAIR ({:?}): repaired={} data_shards={} parity_shards={} — {}",
                res.final_status,
                res.repaired,
                res.repaired_data_shards,
                res.repaired_parity_shards,
                res.message
            );
        }
    } else {
        let report = scan_shelf_health(&volume_dir)?;
        if json {
            println!("{}", serde_json::to_string_pretty(&report)?);
        } else {
            println!(
                "HEALTH [{:?}] ({}% parity: {} data / {} parity): {}",
                report.status,
                report.redundancy_pct,
                report.total_data_shards,
                report.total_parity_shards,
                report.message
            );
        }
        if report.status == ShelfHealthStatus::DamagedUnrepairable {
            return Err(ColdShelfError::IsoFormat(report.message));
        }
    }
    Ok(())
}
