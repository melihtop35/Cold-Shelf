use super::{CliProgress, StdinVolumeProvider};
use coldshelf_core::{
    restore_archive, verify_archive, RestoreJobOptions, RestoreRecoveryStrategy,
};
use std::path::PathBuf;

pub fn handle_verify(path: PathBuf) -> coldshelf_core::Result<()> {
    let progress = CliProgress::new();
    let report = verify_archive(&path, &StdinVolumeProvider, Some(&progress), None)?;
    eprintln!();
    println!(
        "VERIFIED OK: '{}' [{}] ({} volume(s), {} chunks, {} files)",
        report.game_title,
        report.archive_id,
        report.volume_count,
        report.verified_chunks,
        report.verified_files
    );
    Ok(())
}

pub fn handle_restore(
    source: PathBuf,
    target: PathBuf,
    no_register: bool,
) -> coldshelf_core::Result<()> {
    let progress = CliProgress::new();
    let res = restore_archive(
        &RestoreJobOptions {
            volume_one_path: source,
            destination_dir: target,
            verify_extracted_files: true,
            register_with_store: !no_register,
            recovery_strategy: RestoreRecoveryStrategy::BackupAndRollback,
        },
        &StdinVolumeProvider,
        Some(&progress),
        None,
    )?;
    eprintln!();
    println!(
        "RESTORED OK: '{}' ({} files) -> {}",
        res.game_title,
        res.restored_files,
        res.destination_dir.display()
    );
    if let Some(action) = res.post_action {
        println!("Store Note: {}", action.message);
        if let Some(uri) = action.launch_uri {
            println!("Validation URI: {uri}");
        }
    }
    Ok(())
}
