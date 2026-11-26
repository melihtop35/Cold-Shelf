use super::{StoreArg, TemplateArg};
use coldshelf_core::{fetch_game_artwork, generate_case_pdf, PrintCaseRequest, StoreKind};
use std::path::PathBuf;

pub struct PrintCaseArgs {
    pub template: TemplateArg,
    pub title: String,
    pub store: StoreArg,
    pub app_id: Option<String>,
    pub version_tag: String,
    pub archive_id: Option<String>,
    pub volume: u32,
    pub total_volumes: u32,
    pub cover: Option<PathBuf>,
    pub fetch_art: bool,
    pub output: PathBuf,
}

pub fn handle_print_case(args: PrintCaseArgs) -> coldshelf_core::Result<()> {
    let store_kind: StoreKind = args.store.into();
    let mut cover_path = args.cover;
    if cover_path.is_none() && args.fetch_art {
        let cache_root = std::env::temp_dir().join("coldshelf_art_cache");
        let bundle = fetch_game_artwork(
            &args.title,
            store_kind,
            args.app_id.as_deref().unwrap_or(""),
            &cache_root,
        )?;
        cover_path = bundle.cover_path;
    }
    let res = generate_case_pdf(&PrintCaseRequest {
        template: args.template.into(),
        title: args.title,
        store: format!("{store_kind:?}").to_lowercase(),
        build_version: args.version_tag,
        archive_id: args.archive_id,
        volume_index: args.volume,
        total_volumes: args.total_volumes,
        cover_image_path: cover_path,
        output_pdf_path: args.output,
    })?;
    println!(
        "PDF OK ({}x{} mm, {} bytes, cover={}): {}",
        res.page_width_mm,
        res.page_height_mm,
        res.bytes_written,
        res.embedded_cover_image,
        res.output_pdf_path.display()
    );
    Ok(())
}
