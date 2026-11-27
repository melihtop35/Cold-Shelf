use super::format_bytes;
use coldshelf_core::{
    advise_media, list_classified_storage_volumes, recommend_best_fit_device, scan_all_games,
    ScanConfig, StorageEligibility, CORE_VERSION, SPEC_VERSION,
};
use std::path::PathBuf;

pub fn handle_info() {
    println!("ColdShelf CLI v{CORE_VERSION} (Archive Spec v{SPEC_VERSION})");
}

pub fn handle_storage(json: bool) -> coldshelf_core::Result<()> {
    let volumes = list_classified_storage_volumes();
    if json {
        println!("{}", serde_json::to_string_pretty(&volumes)?);
    } else {
        for v in volumes {
            println!(
                "{} | Label: {} | FS: {} | Bus: {:?} | Removable: {} | Part: {:?} | Free: {} / {} | Eligibility: {:?} ({})",
                v.mount_path,
                v.label,
                v.file_system,
                v.bus_type,
                v.is_removable_media,
                v.partition_class,
                format_bytes(v.free_bytes),
                format_bytes(v.total_bytes),
                v.eligibility,
                v.eligibility_reason
            );
        }
    }
    Ok(())
}

pub fn handle_recommend(path: PathBuf, level: i32, json: bool) -> coldshelf_core::Result<()> {
    let advisor = advise_media(&path, level)?;
    let volumes = list_classified_storage_volumes();
    let rec = recommend_best_fit_device(advisor, &volumes);
    if json {
        println!("{}", serde_json::to_string_pretty(&rec)?);
    } else {
        println!(
            "Game: {} | Original: {} | Est. Compressed (zstd -{level}): {} ({:.1}%) | Required w/ margin: {}",
            path.display(),
            format_bytes(rec.advisor.original_bytes),
            format_bytes(rec.advisor.estimated_compressed_bytes),
            rec.advisor.estimated_ratio * 100.0,
            format_bytes(rec.required_bytes_with_margin)
        );
        if let (Some(mount), Some(label)) = (&rec.recommended_mount_path, &rec.recommended_label) {
            println!("  BEST-FIT RECOMMENDED: {mount} ({label})");
        } else if let Some(reason) = &rec.fallback_reason {
            println!("  NO SINGLE-MEDIUM FIT: {reason}");
        }
        for cand in rec.candidates {
            let tag = if cand.is_recommended_best_fit {
                "RECOMMENDED"
            } else if cand.volume.eligibility != StorageEligibility::EligibleRemovable {
                "LOCKED"
            } else if cand.fits_single_medium {
                "FITS"
            } else {
                "TOO SMALL"
            };
            println!(
                "    [{tag}] {} ({}) — free {} — {}",
                cand.volume.mount_path,
                cand.volume.label,
                format_bytes(cand.volume.free_bytes),
                cand.volume.eligibility_reason
            );
        }
    }
    Ok(())
}

pub struct ScanArgs {
    pub json: bool,
    pub steam_path: Vec<PathBuf>,
    pub gog_path: Vec<PathBuf>,
    pub epic_path: Vec<PathBuf>,
    pub amazon_path: Vec<PathBuf>,
    pub ea_path: Vec<PathBuf>,
    pub ubisoft_path: Vec<PathBuf>,
}

pub fn handle_scan(args: ScanArgs) -> coldshelf_core::Result<()> {
    let games = scan_all_games(&ScanConfig {
        steam_paths: args.steam_path,
        gog_paths: args.gog_path,
        epic_paths: args.epic_path,
        amazon_paths: args.amazon_path,
        ea_paths: args.ea_path,
        ubisoft_paths: args.ubisoft_path,
        manual_games: Vec::new(),
        include_xbox_game_pass: false,
    });
    if args.json {
        println!("{}", serde_json::to_string_pretty(&games)?);
    } else if games.is_empty() {
        println!("No installed games detected.");
    } else {
        for g in games {
            println!(
                "[{:?}] {} (ID: {}, Build: {}, Size: {}) -> {}",
                g.store,
                g.title,
                g.store_app_id,
                g.build_version,
                format_bytes(g.size_bytes),
                g.install_path.display()
            );
        }
    }
    Ok(())
}

pub fn handle_advise(path: PathBuf, level: i32, json: bool) -> coldshelf_core::Result<()> {
    let report = advise_media(&path, level)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "Original: {} ({} files) | Estimated Compressed (zstd -{level}): {} ({:.1}%)",
            format_bytes(report.original_bytes),
            report.file_count,
            format_bytes(report.estimated_compressed_bytes),
            report.estimated_ratio * 100.0
        );
        for rec in report.recommendations {
            println!(
                "  - {} x {} [{}]",
                rec.units_required,
                rec.label,
                if rec.fits_comfortably {
                    "Recommended"
                } else {
                    "Multi-Disc"
                }
            );
        }
    }
    Ok(())
}
