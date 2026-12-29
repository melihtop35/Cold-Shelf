//! ColdShelf Core preservation library (`coldshelf-core`).
//!
//! Decoupled from all GUI/Tauri dependencies so archives remain verifiable
//! and recoverable decades from now via `coldshelf-cli` or standard tools.

pub mod accounts;
pub mod advisor;
pub mod archive;
pub mod artwork;
pub mod catalog;
pub mod cloud_conflict;
pub mod dedup;
pub mod diag;
pub mod emulators;
pub mod error;
pub mod game_actions;
pub mod iso;
pub mod manifest;
pub mod metadata;
pub mod model;
pub mod parity;
pub mod print_studio;
pub mod restore;
pub mod save_backups;
pub mod save_discovery;
pub mod storage;
pub mod stores;
pub mod syncback;
pub mod themes;
pub mod vault;
pub mod vault_planner;

/// Semantic version of `coldshelf-core`.
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

pub use diag::set_log_sink;

pub use accounts::{AccountSyncProgress, AccountSyncStatus, LinkedAccountInfo, OAuthConfigUrls};
pub use artwork::{
    embed_artwork_into_archive, fetch_game_artwork, has_steamgriddb_api_key,
    save_steamgriddb_api_key, ArtworkBundle,
};
pub use parity::{
    generate_volume_parity, generate_volume_parity_with_known_chunks,
    generate_volume_parity_with_progress, generate_volume_parity_with_progress_and_cancel,
    repair_shelf_volume, repair_shelf_volume_with_progress, scan_shelf_health,
    scan_shelf_health_with_progress, ParityMetadata, ShelfHealthReport, ShelfHealthStatus,
    ShelfRepairReport,
};
pub use print_studio::{
    bluray_case_spec, build_box_art_scene, build_printable_case, calibration_ruler_spec, cd_jewel_case_spec,
    cd_jewel_layout_spec, default_pdf_filename, default_physical_specs_bundle,
    default_physical_specs_catalog, default_print_output_dir, dvd_case_spec,
    encode_design_share_code, encode_design_share_code_with_meta, export_case_stl,
    export_design_csbox, extract_palette_from_image, format_box_art_filename,
    format_snapshot_filename, format_stl_filename, game_card_spec, generate_box_art_pdf,
    generate_case_pdf, generate_qr_matrix, import_design_csbox, import_design_share_code,
    import_design_share_code_with_metadata, media_holder_spec, models_3d_output_dir,
    physical_case_spec, preset_palette, resolve_slot_sources_from_metadata, snapshots_output_dir,
    sticker_sheet_spec, template_geometry,
    template_geometry_catalog, tri_fold_envelope_spec, BoxArtDesign, BoxArtExportRequest,
    BoxArtExportResult, BoxArtPalette, BoxArtScene, BoxArtTemplate, CalibrationRulerSpec,
    CaseTemplate, CdJewelLayoutSpec, CsboxExportResult, FrontCoverStyle, GameCardSpec,
    ImageSlotTransform, ImportedDesignResult, MediaHolderKind, MediaHolderSpec, PaletteMode,
    PhysicalCaseSpec, PhysicalSpecsBundle, PhysicalSpecsCatalog, PrintCaseRequest, PrintCaseResult,
    PrintableCase, PrintableCasePart, QrMatrixDto, SavedPrintDesign, SceneBuildOptions,
    SceneFontRole, SceneImageSlot, SceneInteractiveSlot, ScenePanelKind, ScenePanelRegion,
    ScenePrimitive, SceneRect, SceneTextAlign, ShareAssetRef, ShareCodeExportResult,
    SpineAlignment, StickerSheetSpec, StickerZoneSpec, StlExportMode, StlExportRequest,
    StlExportResult, StudioSnapshotResult, TemplateGeometry, TemplateGeometryCatalog,
    TriFoldEnvelopeSpec, UsbConnectorKind, UsbCradleSpec,
};
pub use syncback::{apply_sync_back, compute_sync_diff, SyncBackPlan, SyncBackResult};
pub use themes::{
    build_sandbox_component_document, extract_verified_theme_package,
    generate_theme_signing_keypair, inspect_theme_package_bytes,
    load_verified_installed_theme_runtime, load_verified_sandbox_component_html,
    pack_theme_directory, sanitize_and_scope_theme_css, scaffold_theme_package_dir,
    sign_manifest_digest, validate_asset_file, validate_background_spec, validate_component_decl,
    validate_declarative_component, validate_font_face_decl, validate_package_rel_path,
    validate_public_key_b64, validate_sandbox_iframe_component, validate_static_svg,
    validate_trusted_theme_key, verify_manifest_signature, AppearanceSettings, CssSanitizeReport,
    CustomTheme, ParsedThemePackage, SdkComponentDocument, SdkComponentNode, SdkTextSize,
    SdkTextWeight, SdkTone, ThemeAccent, ThemeAssetEntry, ThemeAssetKind, ThemeBackgroundKind,
    ThemeBackgroundSpec, ThemeComponentDecl, ThemeComponentMode, ThemeComponentSlot,
    ThemeContrastReport, ThemeDensity, ThemeFontFaceDecl, ThemeImportPreview, ThemeMotion,
    ThemePackageImportPreview, ThemePackageIntegrity, ThemePackageManifest, ThemePackageMeta,
    ThemePackageRuntimePayload, ThemePackageSignature, ThemePackageVerifyReport, ThemePermissions,
    ThemeRadius, ThemeRuntimeBackground, ThemeRuntimeComponent, ThemeRuntimeFontFace,
    ThemeSdkDataScope, ThemeSelection, ThemeSigningKeypair, ThemeStyleSpec, ThemeSurfaceTarget,
    ThemeTextScale, ThemeTokens, ThemeTrustState, ThemeUiScale, TrustedThemeKey, SDK_BRIDGE_JS,
    SDK_IFRAME_CSP_HTTP, SDK_IFRAME_CSP_SRCDOC,
};
pub use vault::{
    find_vault_root_for_archive, inspect_vault, load_vault_manifest, pack_games_into_vault,
    remove_game_from_vault, write_vault_manifest_atomic, VaultGameRecord, VaultGameSummary,
    VaultManifest, VaultPackOptions, VaultPackResult, VaultSummary, VAULT_MANIFEST_FILENAME,
    VAULT_SPEC_VERSION,
};
pub use vault_planner::{
    extract_series_info, game_key, parity_overhead_bytes, plan_vault_bundles,
    plan_vault_bundles_from_candidates, plan_vault_bundles_with_parity,
    plan_vault_bundles_with_progress, prepare_sized_candidates,
    prepare_sized_candidates_with_parity, prepare_sized_candidates_with_progress, BundleScenario,
    BundleScenarioKind, PlannedGameItem, SizedGameCandidate, VaultBundlePlan,
};
pub use advisor::{
    advise_media, advise_media_with_progress, evaluate_archive_capacity,
    parity_overhead_bytes_for_pct, recommend_best_fit_device,
    recommend_best_fit_device_with_parity, BestFitRecommendation, CapacityCheckStatus,
    CapacityPrecheckReport, DeviceCandidateEvaluation, MediaAdvisorReport, MediaRecommendation,
};
pub use archive::{
    pack_archive, pack_archive_with_saves, suggest_archive_output_dir, ArchiveJobOptions,
    PackResult,
};
pub use catalog::{
    delete_archive_from_storage_with_progress, delete_archive_from_storage_with_volumes,
    delete_shelf_archive_with_progress, delete_shelf_archive_with_volumes,
    reconcile_shelf_with_archive_folders, reconcile_shelf_with_mounted_volumes,
    validate_and_normalize_tracking_config, CatalogRehearsalSummary, ColdShelfCatalog,
    DeleteShelfArchiveResult, LocalActivityTrackingConfig, LocalActivityTrackingStatus,
    ProcessTrackingMode, ReconcileShelfResult, VerifiedSaveLocation,
    DEFAULT_ACTIVITY_MAX_GAP_SECONDS, DEFAULT_ACTIVITY_POLL_SECONDS, MAX_ADDITIONAL_EXECUTABLES,
    MAX_IGNORED_EXECUTABLES,
};
pub use cloud_conflict::{
    CloudConflictContext, CloudConflictReport, CloudConflictSignal, CloudConflictSignalKind,
    CloudSignalEvidence,
};
pub use dedup::{
    default_store_priority_order, group_library_entries, normalize_store_priority_order, DedupConfig,
};
pub use emulators::{
    build_emulator_command, clean_rom_title, emulator_preset, is_valid_emulator_executable,
    list_emulator_presets, preview_emulator_profile_scan, resolve_emulator_launch,
    scan_emulator_profile, scan_emulator_profiles, spawn_emulator_launch,
    validate_emulator_profiles, DiscoveredEmulatorGame, EmulatorFolderScanStatus,
    EmulatorGameInfo, EmulatorGameLaunchOverride, EmulatorPreset, EmulatorPresetId,
    EmulatorProfile, EmulatorProfileScanPreview, EmulatorSupportTier, ResolvedEmulatorLaunch,
};
pub use error::{ColdShelfError, Result};
pub use game_actions::{
    build_game_action_command, resolve_game_launch_action, spawn_game_launch_action,
    validate_game_launch_action, GameActionLaunchResult, GameLaunchAction,
    ResolvedGameLaunchAction, MAX_ACTION_ARGS, MAX_ACTION_ARG_LEN, MAX_ACTION_ID_LEN,
    MAX_ACTION_LABEL_LEN, MAX_GAME_LAUNCH_ACTIONS,
};
pub use manifest::{ArchiveManifest, ManifestExtensions, SPEC_VERSION};
pub use model::{
    ArchiveManifestSummary, ArchiveSummary, CatalogStats, ChunkEntry, CoverAspect, ExtraFileEntry,
    GameEntry, GameLibraryStatus, GameMetadata, GameRichMetadata, GroupedGameEntry,
    PersonalGameCopy, PersonalGameData, PersonalGamePatch, PersonalGameRevision, PersonalPlayStatus, LocalGameActivity,
    MediaAssetKind, MediaAssetOption, MediaPreset, MetadataSearchCandidate, OwnedCloudGame,
    Platform, ProgressReporter, ShelfArchiveRecord, StoreBadgeInfo, StoreCopyStatus, StoreKind,
    StoreManifestFormat, StoreManifestRef, UnifiedGameEntry, VolumeInfo,
    CURRENT_METADATA_SCHEMA_VERSION, MAX_CHUNK_BYTES,
};
pub use metadata::{
    apply_field_level_candidates, apply_metadata_candidate, build_artwork_http_client,
    cache_remote_media_asset, cache_remote_media_asset_with_client,
    generate_fuzzy_fallback_queries, harvest_game_media_gallery,
    harvest_game_media_gallery_for_kind, lookup_cached_artwork_url, metadata_game_key,
    normalize_title_for_search, parse_gog_catalog_json, parse_steam_appdetails_json,
    parse_steam_storesearch_appid, record_cached_artwork_url, resolve_game_metadata,
    resolve_game_metadata_with_policy, save_uploaded_media_asset, search_metadata_candidates,
    GogCatalogMatch, MetadataFieldSources, MetadataResolveInput, MetadataSourceId, SteamAppDetails,
};
pub use metadata::providers::inspect_image_dimensions_path;
pub use restore::{
    acknowledge_restore_operation, are_on_same_filesystem, decode_base64, encode_base64,
    free_bytes_for_path, inspect_volume, is_path_writable, list_archive_extras,
    list_restore_operations, preview_game_restore, probe_filesystem_recovery,
    probe_filesystem_recovery_with_override, read_archive_extra_bytes,
    resolve_store_restore_targets, restore_archive, restore_archive_with_recovery,
    resume_restore_operation, resume_restore_operation_with_hook, rollback_restore_operation,
    rollback_restore_operation_with_hook, rollback_restore_operation_with_progress,
    sanitize_install_dir_name, try_free_bytes_for_path,
    verify_archive, BeginRestoreOperation, GameRestorePreview, PendingRestoreOperation,
    RecoveryProbeOverride, RestoreFaultHook, RestoreHookPoint, RestoreJobOptions,
    RestoreOperation, RestoreOperationStage, RestoreRecoveryOutcome, RestoreRecoveryPreflight,
    RestoreRecoveryStrategy, RestoreResult, RestoreTargetCandidate, RestoreTargetSuggestion,
    SiblingOnlyVolumeProvider, VerifyReport, VolumeProvider,
};
pub use storage::{
    assert_eligible_archive_target, assert_removable_archive_target, classify_archive_location,
    classify_verification_status, detect_local_sync_provider, find_archive_locations_on_volumes,
    is_network_or_virtual_path, list_classified_storage_volumes, summarize_archive_copies,
    ArchiveCopiesSummary, ArchiveLocationMetadata, ClassifiedStorageVolume, CopyStorageKind,
    CopyVerificationStatus, OsDriveType, PartitionClass, StorageBusType, StorageEligibility,
    MIN_ELIGIBLE_VOLUME_BYTES, STALE_VERIFICATION_DAYS,
};
pub use stores::{
    discovery::{
        discover_drm_free_games, discover_drm_free_games_excluding, DiscoveredGame,
        DiscoveryConfidence, DiscoveryConfig,
    },
    manual::{ManualAdapter, ManualGameSpec},
    scan_all_games, scan_games_isolated, RestorePostAction, ScanConfig, StoreRegistrationStatus,
};
