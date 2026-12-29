use chrono::Utc;
use coldshelf_core::accounts::{ActivityErrorKind, StoreAchievement, StoreGameActivity};
use coldshelf_core::restore::saves::{SaveSetSummary, SaveRestorePreview, SaveRestoreResult};
use coldshelf_core::save_backups::SaveBackupVersionSummary;
use coldshelf_core::restore::extract::GameRestorePreview;
use coldshelf_core::restore::source::{VolumeDiscoveryIssue, VolumeDiscoveryReport};
use coldshelf_core::save_discovery::{SaveCandidate, SaveDatabaseStatus, SaveDiscoveryReport, SaveDiscoveryWarning};
use coldshelf_app_lib::auth_webview::AccountAuthEventPayload;
use coldshelf_app_lib::application_backup::{
    BackupEncryptionState, BackupPreview, BackupRecoveryRehearsal,
};
use coldshelf_app_lib::application_restore::ApplicationRestoreResult;
use coldshelf_app_lib::scheduled_backup::{
    RetentionPreview, ScheduledBackupEntry, ScheduledBackupStatus,
};
use coldshelf_app_lib::periodic_verification::{
    ArchivePeriodicOutcome, PeriodicVerificationEntry, PeriodicVerificationStatus,
};
use coldshelf_app_lib::restore_journal::{
    RestoreOperation, RestoreOperationStage, RestoreRecoveryOutcome, RestoreRecoveryPreflight,
    RestoreRecoveryStrategy,
};
use coldshelf_app_lib::commands::archive::{ArchiveJobRequest, StagedExtraItemDto};
use coldshelf_app_lib::commands::launcher::StoreHandoff;
use coldshelf_app_lib::commands::library::{ClearMetadataCacheResult, LocalActivitySnapshot, MetadataUpdatedPayload};
use coldshelf_app_lib::commands::media::{ArtworkSlot, CachedMediaAssetDto};
use coldshelf_app_lib::commands::restore::{ArchiveCopyLocation, ArchiveCopySearchResult, ArchiveFolderScanError, RememberedArchiveLocation, RememberedLocationStatus, ExtraPreviewDto, RestoreJobRequest};
use coldshelf_app_lib::commands::vault::VaultArchiveJobRequest;
use coldshelf_app_lib::commands::{
    AppInfo, ConfirmQuitActiveJobPayload, JobErrorPayload, JobFinishedPayload, JobProgressPayload,
    JobStartedDto, TaskProgressPayload, VolumeSwapRequiredPayload,
};
use coldshelf_app_lib::gamepad::{
    GamepadActionPayload, GamepadScrollPayload, GamepadStatePayload,
};
use coldshelf_app_lib::state::{
    AppSettings, ConsoleViewMode, ControllerGlyphStyle, HapticIntensity, LaunchRestoreIntent,
    LibraryViewMode, PeriodicVerificationPolicy, ScheduledBackupRetentionPolicy, UiMode,
};
use coldshelf_app_lib::updater::BetaUpdateCandidate;
use coldshelf_app_lib::watcher::MediaRemovedPayload;
use coldshelf_core::{
    default_physical_specs_catalog, AccountSyncProgress, AccountSyncStatus, ArchiveCopiesSummary,
    ArchiveLocationMetadata, ArchiveManifest, ArchiveManifestSummary, ArchiveSummary,
    ArtworkBundle, BestFitRecommendation, BoxArtDesign, BoxArtExportRequest, BoxArtExportResult,
    BoxArtPalette, BoxArtScene, BoxArtTemplate, BundleScenario, BundleScenarioKind,
    CalibrationRulerSpec, CaseTemplate, CatalogStats, CdJewelLayoutSpec, ChunkEntry,
    ClassifiedStorageVolume, CloudConflictReport, CloudConflictSignal, CloudConflictSignalKind,
    CloudSignalEvidence, CopyStorageKind, CopyVerificationStatus, CoverAspect, CsboxExportResult,
    DeleteShelfArchiveResult, DeviceCandidateEvaluation, EmulatorFolderScanStatus, EmulatorGameInfo,
    EmulatorGameLaunchOverride, EmulatorPreset, EmulatorPresetId, EmulatorProfile,
    EmulatorProfileScanPreview, EmulatorSupportTier, ExtraFileEntry, FrontCoverStyle,
    GameActionLaunchResult, GameCardSpec, GameEntry, GameLaunchAction, GameLibraryStatus,
    GameMetadata, GameRichMetadata, GroupedGameEntry, ImageSlotTransform, ImportedDesignResult,
    LinkedAccountInfo, LocalActivityTrackingConfig, LocalActivityTrackingStatus, LocalGameActivity,
    ManualGameSpec,
    MediaAdvisorReport, MediaAssetKind, MediaAssetOption, MediaHolderKind, MediaHolderSpec,
    MediaPreset, MediaRecommendation, MetadataFieldSources, MetadataSearchCandidate,
    MetadataSourceId, OAuthConfigUrls, OsDriveType,
    PackResult, PaletteMode, PartitionClass, PersonalGameCopy, PersonalGameData, PersonalGamePatch,
    PersonalGameRevision, PersonalPlayStatus, PhysicalCaseSpec, PhysicalSpecsCatalog,
    PlannedGameItem, Platform, PrintCaseRequest, PrintCaseResult, PrintableCase, PrintableCasePart,
    ProcessTrackingMode, QrMatrixDto, ReconcileShelfResult, ResolvedEmulatorLaunch,
    ResolvedGameLaunchAction, RestorePostAction, RestoreResult,
    RestoreTargetCandidate,
    RestoreTargetSuggestion, SavedPrintDesign, SceneBuildOptions, SceneFontRole, SceneImageSlot,
    SceneInteractiveSlot, ScenePanelKind, ScenePanelRegion, ScenePrimitive, SceneRect,
    SceneTextAlign, ShareAssetRef, ShareCodeExportResult, ShelfArchiveRecord, ShelfHealthReport,
    ShelfHealthStatus, ShelfRepairReport, SpineAlignment, StickerSheetSpec, StickerZoneSpec,
    StlExportMode, StlExportRequest, StlExportResult, StorageBusType, StorageEligibility,
    StoreBadgeInfo, StoreCopyStatus, StoreKind, StoreManifestFormat, StoreManifestRef,
    StoreRegistrationStatus, StudioSnapshotResult, SyncBackPlan, SyncBackResult, TemplateGeometry,
    TemplateGeometryCatalog, TriFoldEnvelopeSpec, UnifiedGameEntry, UsbConnectorKind,
    UsbCradleSpec, VaultBundlePlan, VaultGameSummary, VaultPackResult, VaultSummary,
    VerifiedSaveLocation, VerifyReport, VolumeInfo, CURRENT_METADATA_SCHEMA_VERSION,
    AppearanceSettings, CustomTheme, SdkComponentDocument, SdkComponentNode, SdkTextSize,
    SdkTextWeight, SdkTone, ThemeAccent, ThemeAssetEntry, ThemeAssetKind, ThemeBackgroundKind,
    ThemeBackgroundSpec, ThemeComponentDecl, ThemeComponentMode, ThemeComponentSlot,
    ThemeContrastReport, ThemeDensity, ThemeFontFaceDecl, ThemeImportPreview, ThemeMotion,
    ThemePackageImportPreview, ThemePackageIntegrity, ThemePackageMeta,
    ThemePackageRuntimePayload, ThemePackageSignature, ThemePermissions, ThemeRadius,
    ThemeRuntimeBackground, ThemeRuntimeComponent, ThemeRuntimeFontFace, ThemeSdkDataScope,
    ThemeSelection, ThemeStyleSpec, ThemeSurfaceTarget, ThemeTextScale, ThemeTokens,
    ThemeTrustState, ThemeUiScale, TrustedThemeKey,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use ts_rs::TS;

fn render_ipc_ts_file() -> String {
    let decls: Vec<String> = vec![
        StoreKind::decl(),
        Platform::decl(),
        MediaPreset::decl(),
        StoreManifestFormat::decl(),
        StorageBusType::decl(),
        OsDriveType::decl(),
        PartitionClass::decl(),
        StorageEligibility::decl(),
        CoverAspect::decl(),
        CaseTemplate::decl(),
        ShelfHealthStatus::decl(),
        BundleScenarioKind::decl(),
        AppInfo::decl(),
        BetaUpdateCandidate::decl(),
        LaunchRestoreIntent::decl(),
        GamepadStatePayload::decl(),
        GamepadActionPayload::decl(),
        GamepadScrollPayload::decl(),
        ManualGameSpec::decl(),
        PersonalPlayStatus::decl(),
        PersonalGameData::decl(),
        PersonalGameRevision::decl(),
        PersonalGamePatch::decl(),
        PersonalGameCopy::decl(),
        MetadataSourceId::decl(),
        MetadataFieldSources::decl(),
        LocalGameActivity::decl(),
        LocalActivitySnapshot::decl(),
        BackupEncryptionState::decl(),
        BackupPreview::decl(),
        BackupRecoveryRehearsal::decl(),
        ApplicationRestoreResult::decl(),
        ScheduledBackupRetentionPolicy::decl(),
        ScheduledBackupEntry::decl(),
        RetentionPreview::decl(),
        ScheduledBackupStatus::decl(),
        PeriodicVerificationPolicy::decl(),
        ArchivePeriodicOutcome::decl(),
        PeriodicVerificationEntry::decl(),
        PeriodicVerificationStatus::decl(),
        RestoreRecoveryStrategy::decl(),
        RestoreOperationStage::decl(),
        RestoreRecoveryPreflight::decl(),
        RestoreRecoveryOutcome::decl(),
        RestoreOperation::decl(),
        ArchiveCopyLocation::decl(),
        ArchiveFolderScanError::decl(),
        CopyStorageKind::decl(),
        CopyVerificationStatus::decl(),
        ArchiveLocationMetadata::decl(),
        ArchiveCopiesSummary::decl(),
        ArchiveCopySearchResult::decl(),
        RememberedLocationStatus::decl(),
        RememberedArchiveLocation::decl(),
        SaveSetSummary::decl(),
        CloudConflictSignalKind::decl(),
        CloudSignalEvidence::decl(),
        CloudConflictSignal::decl(),
        CloudConflictReport::decl(),
        SaveRestorePreview::decl(),
        SaveBackupVersionSummary::decl(),
        VerifiedSaveLocation::decl(),
        GameRestorePreview::decl(),
        VolumeDiscoveryIssue::decl(),
        VolumeDiscoveryReport::decl(),
        SaveRestoreResult::decl(),
        SaveCandidate::decl(),
        SaveDatabaseStatus::decl(),
        SaveDiscoveryWarning::decl(),
        SaveDiscoveryReport::decl(),
        LinkedAccountInfo::decl(),
        AccountSyncStatus::decl(),
        StoreAchievement::decl(),
        StoreGameActivity::decl(),
        ActivityErrorKind::decl(),
        OAuthConfigUrls::decl(),
        LibraryViewMode::decl(),
        ConsoleViewMode::decl(),
        UiMode::decl(),
        HapticIntensity::decl(),
        ControllerGlyphStyle::decl(),
        AppSettings::decl(),
        ExtraFileEntry::decl(),
        ExtraPreviewDto::decl(),
        CatalogStats::decl(),
        GameEntry::decl(),
        ShelfArchiveRecord::decl(),
        GameLibraryStatus::decl(),
        MediaAssetKind::decl(),
        MediaAssetOption::decl(),
        CachedMediaAssetDto::decl(),
        GameRichMetadata::decl(),
        MetadataSearchCandidate::decl(),
        MetadataUpdatedPayload::decl(),
        ClearMetadataCacheResult::decl(),
        UnifiedGameEntry::decl(),
        StoreCopyStatus::decl(),
        StoreBadgeInfo::decl(),
        GroupedGameEntry::decl(),
        MediaRecommendation::decl(),
        MediaAdvisorReport::decl(),
        ArchiveManifestSummary::decl(),
        VaultGameSummary::decl(),
        VaultSummary::decl(),
        PlannedGameItem::decl(),
        BundleScenario::decl(),
        VaultBundlePlan::decl(),
        VaultArchiveJobRequest::decl(),
        VaultPackResult::decl(),
        ClassifiedStorageVolume::decl(),
        DeviceCandidateEvaluation::decl(),
        BestFitRecommendation::decl(),
        GameMetadata::decl(),
        ArchiveSummary::decl(),
        ChunkEntry::decl(),
        VolumeInfo::decl(),
        StoreManifestRef::decl(),
        ArchiveManifest::decl(),
        VerifyReport::decl(),
        StoreRegistrationStatus::decl(),
        RestorePostAction::decl(),
        RestoreResult::decl(),
        RestoreTargetCandidate::decl(),
        RestoreTargetSuggestion::decl(),
        PackResult::decl(),
        JobProgressPayload::decl(),
        VolumeSwapRequiredPayload::decl(),
        ArchiveJobRequest::decl(),
        StagedExtraItemDto::decl(),
        RestoreJobRequest::decl(),
        ArtworkBundle::decl(),
        PrintCaseRequest::decl(),
        PrintCaseResult::decl(),
        BoxArtTemplate::decl(),
        PaletteMode::decl(),
        FrontCoverStyle::decl(),
        SpineAlignment::decl(),
        BoxArtPalette::decl(),
        TemplateGeometry::decl(),
        ImageSlotTransform::decl(),
        MediaHolderKind::decl(),
        UsbConnectorKind::decl(),
        UsbCradleSpec::decl(),
        StlExportMode::decl(),
        PhysicalCaseSpec::decl(),
        CdJewelLayoutSpec::decl(),
        GameCardSpec::decl(),
        StickerZoneSpec::decl(),
        StickerSheetSpec::decl(),
        CalibrationRulerSpec::decl(),
        TriFoldEnvelopeSpec::decl(),
        MediaHolderSpec::decl(),
        TemplateGeometryCatalog::decl(),
        PhysicalSpecsCatalog::decl(),
        SceneRect::decl(),
        ScenePanelKind::decl(),
        ScenePanelRegion::decl(),
        SceneImageSlot::decl(),
        SceneInteractiveSlot::decl(),
        SceneFontRole::decl(),
        SceneTextAlign::decl(),
        ScenePrimitive::decl(),
        SceneBuildOptions::decl(),
        BoxArtScene::decl(),
        BoxArtDesign::decl(),
        BoxArtExportRequest::decl(),
        BoxArtExportResult::decl(),
        StlExportRequest::decl(),
        StlExportResult::decl(),
        PrintableCasePart::decl(),
        PrintableCase::decl(),
        StudioSnapshotResult::decl(),
        SavedPrintDesign::decl(),
        QrMatrixDto::decl(),
        ShareAssetRef::decl(),
        ShareCodeExportResult::decl(),
        CsboxExportResult::decl(),
        ImportedDesignResult::decl(),
        AccountAuthEventPayload::decl(),
        AccountSyncProgress::decl(),
        SyncBackPlan::decl(),
        SyncBackResult::decl(),
        ShelfHealthReport::decl(),
        ShelfRepairReport::decl(),
        DeleteShelfArchiveResult::decl(),
        ReconcileShelfResult::decl(),
        ArtworkSlot::decl(),
        JobStartedDto::decl(),
        JobFinishedPayload::<ts_rs::Dummy>::decl(),
        JobErrorPayload::decl(),
        ConfirmQuitActiveJobPayload::decl(),
        TaskProgressPayload::decl(),
        MediaRemovedPayload::decl(),
        StoreHandoff::decl(),
        EmulatorPresetId::decl(),
        EmulatorSupportTier::decl(),
        EmulatorPreset::decl(),
        EmulatorProfile::decl(),
        EmulatorGameInfo::decl(),
        EmulatorGameLaunchOverride::decl(),
        ResolvedEmulatorLaunch::decl(),
        EmulatorFolderScanStatus::decl(),
        EmulatorProfileScanPreview::decl(),
        GameLaunchAction::decl(),
        ResolvedGameLaunchAction::decl(),
        GameActionLaunchResult::decl(),
        ProcessTrackingMode::decl(),
        LocalActivityTrackingConfig::decl(),
        LocalActivityTrackingStatus::decl(),
        ThemeDensity::decl(),
        ThemeRadius::decl(),
        ThemeUiScale::decl(),
        ThemeTextScale::decl(),
        ThemeMotion::decl(),
        ThemeAccent::decl(),
        ThemeSelection::decl(),
        ThemeTokens::decl(),
        ThemeSurfaceTarget::decl(),
        ThemePermissions::decl(),
        ThemeAssetKind::decl(),
        ThemeAssetEntry::decl(),
        ThemeFontFaceDecl::decl(),
        ThemeBackgroundKind::decl(),
        ThemeBackgroundSpec::decl(),
        ThemeStyleSpec::decl(),
        ThemeComponentSlot::decl(),
        ThemeComponentMode::decl(),
        ThemeSdkDataScope::decl(),
        ThemeComponentDecl::decl(),
        ThemePackageSignature::decl(),
        ThemePackageIntegrity::decl(),
        ThemeTrustState::decl(),
        TrustedThemeKey::decl(),
        ThemePackageMeta::decl(),
        ThemePackageImportPreview::decl(),
        SdkTone::decl(),
        SdkTextSize::decl(),
        SdkTextWeight::decl(),
        SdkComponentNode::decl(),
        SdkComponentDocument::decl(),
        ThemeRuntimeFontFace::decl(),
        ThemeRuntimeBackground::decl(),
        ThemeRuntimeComponent::decl(),
        ThemePackageRuntimePayload::decl(),
        CustomTheme::decl(),
        AppearanceSettings::decl(),
        ThemeContrastReport::decl(),
        ThemeImportPreview::decl(),
    ];

    let mut out = String::from(
        "// AUTO-GENERATED BY `cargo test -p coldshelf-app --test ipc_contract` via `ts-rs`.\n\
         // Do not edit by hand; run `UPDATE_TS_BINDINGS=1 cargo test -p coldshelf-app --test ipc_contract`.\n\n\
         import physicalSpecsJson from \"./physical-specs.json\";\n\n",
    );

    for decl in decls {
        out.push_str("export ");
        for line in decl.lines() {
            out.push_str(line.trim_end());
            out.push('\n');
        }
        out.push('\n');
    }

    out.push_str(
        "export type JobProgressEvent = JobProgressPayload;\n\
         export type VolumeSwapEvent = VolumeSwapRequiredPayload;\n\
         export type StorageDeviceDto = ClassifiedStorageVolume;\n\
         export type PhysicalSpecsBundle = PhysicalSpecsCatalog;\n\n\
         export const PHYSICAL_SPECS: PhysicalSpecsCatalog = physicalSpecsJson as PhysicalSpecsCatalog;\n",
    );

    out
}

#[test]
fn ts_rs_bindings_match_checked_in_file() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let generated_path = manifest_dir
        .join("..")
        .join("src")
        .join("types")
        .join("generated")
        .join("ipc-types.ts");

    let rendered = render_ipc_ts_file();

    if std::env::var("UPDATE_TS_BINDINGS").as_deref() == Ok("1") {
        if let Some(parent) = generated_path.parent() {
            fs::create_dir_all(parent).expect("create generated types dir");
        }
        fs::write(&generated_path, &rendered).expect("write generated ipc-types.ts");
    }

    let on_disk = fs::read_to_string(&generated_path).unwrap_or_else(|e| {
        panic!(
            "Failed to read '{}': {e}. Run `UPDATE_TS_BINDINGS=1 cargo test -p coldshelf-app --test ipc_contract`.",
            generated_path.display()
        )
    });

    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        rendered.replace("\r\n", "\n"),
        "Generated TypeScript IPC contract drifted from Rust structs! Re-run with UPDATE_TS_BINDINGS=1."
    );
}

#[test]
fn physical_specs_json_matches_rust_authority() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let specs_path = manifest_dir
        .join("..")
        .join("src")
        .join("types")
        .join("generated")
        .join("physical-specs.json");

    let authority = default_physical_specs_catalog();
    let mut rendered =
        serde_json::to_string_pretty(&authority).expect("serialize PhysicalSpecsCatalog");
    rendered.push('\n');

    if std::env::var("UPDATE_TS_BINDINGS").as_deref() == Ok("1") {
        if let Some(parent) = specs_path.parent() {
            fs::create_dir_all(parent).expect("create generated dir");
        }
        fs::write(&specs_path, &rendered).expect("write generated physical-specs.json");
    }

    let on_disk = fs::read_to_string(&specs_path).unwrap_or_else(|e| {
        panic!(
            "Failed to read '{}': {e}. Run `UPDATE_TS_BINDINGS=1 cargo test -p coldshelf-app --test ipc_contract`.",
            specs_path.display()
        )
    });

    assert_eq!(
        on_disk.replace("\r\n", "\n"),
        rendered.replace("\r\n", "\n"),
        "Generated physical-specs.json drifted from Rust physical_specs.rs! Re-run with UPDATE_TS_BINDINGS=1."
    );

    let parsed: PhysicalSpecsCatalog =
        serde_json::from_str(&on_disk).expect("parse checked-in physical-specs.json");
    assert!(
        (parsed.bluray.outer_width_mm - authority.bluray.outer_width_mm).abs() < 0.01
            && (parsed.dvd.outer_height_mm - authority.dvd.outer_height_mm).abs() < 0.01
            && (parsed.cd_jewel.outer_depth_mm - authority.cd_jewel.outer_depth_mm).abs() < 0.01
            && (parsed.tri_fold.total_width_mm - authority.tri_fold.total_width_mm).abs() < 0.01
            && (parsed.media_holder.usb_clearance_mm - authority.media_holder.usb_clearance_mm).abs()
                < 0.01
    );
}

#[test]
fn capabilities_and_tauri_conf_security_and_brand_audit() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let cap_raw = fs::read_to_string(manifest_dir.join("capabilities").join("default.json"))
        .expect("read capabilities/default.json");
    let cap: serde_json::Value =
        serde_json::from_str(&cap_raw).expect("parse capabilities/default.json");

    let windows = cap["windows"]
        .as_array()
        .expect("capabilities.windows array");
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].as_str(), Some("main"));

    let perms: Vec<&str> = cap["permissions"]
        .as_array()
        .expect("capabilities.permissions array")
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    for required in [
        "core:default",
        "core:app:default",
        "core:event:default",
        "core:path:default",
        "core:window:default",
        "core:webview:default",
    ] {
        assert!(
            perms.contains(&required),
            "default.json missing audited permission '{required}'"
        );
    }

    let conf_raw =
        fs::read_to_string(manifest_dir.join("tauri.conf.json")).expect("read tauri.conf.json");
    let conf: serde_json::Value = serde_json::from_str(&conf_raw).expect("parse tauri.conf.json");
    assert_eq!(conf["plugins"]["updater"]["requireSignedVersion"], true);
    assert_eq!(conf["bundle"]["publisher"].as_str(), Some("meganss"));
    assert_eq!(
        conf["bundle"]["homepage"].as_str(),
        Some("https://meganss.com.tr")
    );
    assert!(conf["bundle"]["copyright"]
        .as_str()
        .is_some_and(|c| c.contains("meganss")));
    let scope: Vec<&str> = conf["app"]["security"]["assetProtocol"]["scope"]
        .as_array()
        .expect("assetProtocol.scope array")
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert!(scope.contains(&"$CONFIG/coldshelf/cache/**"));
    assert!(scope.contains(&"$CONFIG/coldshelf/themes/**"));
    assert!(scope.contains(&"$DOCUMENT/ColdShelf/PrintStudio/**"));
    let csp = conf["app"]["security"]["csp"].as_str().expect("csp string");
    assert!(csp.contains("coldshelf-sdk:"), "CSP missing coldshelf-sdk: frame-src");
}

#[test]
fn serde_json_contract_round_trip_matches_camel_case_and_manifest_schemas() {
    let game = GameEntry {
        title: "Sample Title".to_owned(),
        store: StoreKind::Steam,
        store_app_id: "100".to_owned(),
        build_version: "1.0".to_owned(),
        install_path: PathBuf::from("/games/sample"),
        install_dir_name: "sample".to_owned(),
        executable_rel_path: Some("game.exe".to_owned()),
        size_bytes: 4096,
        platform: Platform::Windows,
    };
    let game_json = serde_json::to_value(&game).unwrap();
    for key in [
        "title",
        "store",
        "storeAppId",
        "buildVersion",
        "installPath",
        "installDirName",
        "executableRelPath",
        "sizeBytes",
        "platform",
    ] {
        assert!(game_json.get(key).is_some(), "GameEntry missing '{key}'");
    }

    let archive_req_json = serde_json::json!({
        "game": game,
        "outputDir": "/mnt/usb/ColdShelf/sample",
        "mediaPreset": "single_drive",
        "compressionLevel": 6,
        "emitIso": false,
        "parityRedundancyPct": 10
    });
    let parsed_archive_req: ArchiveJobRequest = serde_json::from_value(archive_req_json).unwrap();
    assert_eq!(parsed_archive_req.compression_level, 6);
    assert_eq!(parsed_archive_req.parity_redundancy_pct, Some(10));
    assert!(parsed_archive_req.extra_files.is_none());

    let restore_req_json = serde_json::json!({
        "volumeOnePath": "/mnt/usb/ColdShelf/sample",
        "destinationDir": "/ssd/Games/sample",
        "verifyExtractedFiles": true,
        "registerWithStore": true
    });
    let parsed_restore_req: RestoreJobRequest = serde_json::from_value(restore_req_json).unwrap();
    assert!(parsed_restore_req.verify_extracted_files);

    let vault_req_json = serde_json::json!({
        "vaultRoot": "/mnt/usb/ColdShelfVaults/test",
        "vaultLabel": "Vault #1",
        "games": [game_json],
        "compressionLevel": 6
    });
    let parsed_vault_req: VaultArchiveJobRequest = serde_json::from_value(vault_req_json).unwrap();
    assert_eq!(parsed_vault_req.vault_label, "Vault #1");

    let volume = ClassifiedStorageVolume {
        mount_path: "/mnt/usb".to_owned(),
        label: "USB".to_owned(),
        file_system: "exFAT".to_owned(),
        bus_type: StorageBusType::Usb,
        os_drive_type: OsDriveType::Removable,
        is_removable_media: true,
        partition_class: PartitionClass::StandardData,
        free_bytes: 1024,
        total_bytes: 2048,
        eligibility: StorageEligibility::EligibleRemovable,
        eligibility_reason: "OK".to_owned(),
        manifest: None,
        manifests: Vec::new(),
        vault: None,
    };
    let vol_json = serde_json::to_value(&volume).unwrap();
    for key in [
        "mountPath",
        "label",
        "fileSystem",
        "busType",
        "osDriveType",
        "isRemovableMedia",
        "partitionClass",
        "freeBytes",
        "totalBytes",
        "eligibility",
        "eligibilityReason",
        "manifest",
        "manifests",
        "vault",
    ] {
        assert!(
            vol_json.get(key).is_some(),
            "ClassifiedStorageVolume missing '{key}'"
        );
    }

    let manifest = ArchiveManifest::new(
        Some("arch-1".to_owned()),
        GameMetadata {
            title: "Sample".to_owned(),
            store: StoreKind::Manual,
            store_app_id: "sample".to_owned(),
            build_version: "1.0".to_owned(),
            executable_rel_path: None,
            original_install_dir: "sample".to_owned(),
            platform: Platform::Linux,
        },
        ArchiveSummary {
            original_size_bytes: 100,
            compressed_size_bytes: 50,
            file_count: 1,
            compression_algo: "zstd".to_owned(),
            compression_level: 6,
            checksum_algo: "blake3".to_owned(),
            stream_blake3: "0".repeat(64),
            read_only: true,
        },
        VolumeInfo {
            index: 1,
            total: 1,
            media_preset: MediaPreset::SingleDrive,
            chunks: vec![ChunkEntry {
                path: "payload/data.tar.zst.001".to_owned(),
                size_bytes: 50,
                blake3: "a".repeat(64),
            }],
        },
        StoreManifestRef {
            format: StoreManifestFormat::ManualNone,
            snapshot_files: vec![],
            metadata: BTreeMap::new(),
        },
    );
    let manifest_json = serde_json::to_value(&manifest).unwrap();
    for key in [
        "spec_version",
        "archive_id",
        "created_at",
        "created_by",
        "game",
        "archive",
        "volume",
    ] {
        assert!(
            manifest_json.get(key).is_some(),
            "ArchiveManifest missing '{key}'"
        );
    }

    let info = AppInfo {
        name: "ColdShelf",
        version: "0.1.0",
        core_version: "0.1.0",
        spec_version: "1.0",
        platform: Platform::Windows,
        is_elevated: false,
    };
    let info_json = serde_json::to_value(&info).unwrap();
    assert_eq!(info_json["coreVersion"], "0.1.0");
    assert_eq!(info_json["specVersion"], "1.0");

    let stats = CatalogStats {
        archived_count: 1,
        total_original_bytes: 100,
        total_compressed_bytes: 50,
        total_saved_bytes: 50,
        verified_or_parity_count: 1,
        health_pct: 100,
    };
    let stats_json = serde_json::to_value(&stats).unwrap();
    assert_eq!(stats_json["archivedCount"], 1);
    assert_eq!(stats_json["healthPct"], 100);

    assert_eq!(serde_json::to_value(MediaPreset::Cd700).unwrap(), "cd_700");

    let meta = GameRichMetadata {
        game_key: "steam:100".to_owned(),
        title: "Sample".to_owned(),
        description: None,
        developer: None,
        publisher: None,
        franchise: None,
        canonical_id: None,
        release_year: None,
        genres: vec![],
        cover_path: None,
        cover_aspect: None,
        cover_width: None,
        cover_height: None,
        hero_path: None,
        logo_path: None,
        icon_path: None,
        gallery_assets: vec![],
        source: "local".to_owned(),
        match_confidence: Some(1.0),
        user_locked: false,
        schema_version: CURRENT_METADATA_SCHEMA_VERSION,
        updated_at: Utc::now(),
    };
    let meta_json = serde_json::to_value(&meta).unwrap();
    assert_eq!(meta_json["gameKey"], "steam:100");
    assert!(meta_json.get("canonicalId").is_some());

    let settings_json = serde_json::to_value(AppSettings::default()).unwrap();
    assert_eq!(settings_json["hideDuplicates"], true);
    assert_eq!(settings_json["fuzzyDuplicateMatching"], true);
    assert!(settings_json["storePriorityOrder"].is_array());
    assert_eq!(settings_json["scheduledBackupRetention"]["enabled"], false);
    assert_eq!(
        serde_json::to_value(BackupEncryptionState::Unencrypted).unwrap(),
        "unencrypted"
    );
    let retention_preview_json = serde_json::to_value(RetentionPreview {
        total_scheduled_backups: 4,
        eligible_for_deletion_count: 1,
        retained_count: 3,
        reclaimable_bytes: 512,
    })
    .unwrap();
    assert_eq!(retention_preview_json["totalScheduledBackups"], 4);
    assert_eq!(retention_preview_json["eligibleForDeletionCount"], 1);
    assert_eq!(retention_preview_json["retainedCount"], 3);
    assert_eq!(retention_preview_json["reclaimableBytes"], 512);

    let grouped = GroupedGameEntry {
        group_id: "steam:100".to_owned(),
        primary: UnifiedGameEntry {
            title: game.title.clone(),
            store: game.store,
            store_app_id: game.store_app_id.clone(),
            build_version: game.build_version.clone(),
            install_path: Some(game.install_path.clone()),
            install_dir_name: Some(game.install_dir_name.clone()),
            executable_rel_path: game.executable_rel_path.clone(),
            size_bytes: game.size_bytes,
            platform: game.platform,
            status: GameLibraryStatus {
                installed: true,
                archived_on_shelf: false,
                owned_cloud_only: false,
            },
            game_pass_catalog: None,
            shelf_archives: vec![],
            installed_game: Some(game),
            metadata: Some(meta),
            archival_blocked_reason: None,
            emulator_game: None,
        },
        copies: vec![],
        store_badges: vec![StoreBadgeInfo {
            store: StoreKind::Steam,
            game_key: "steam:100".to_owned(),
            status: StoreCopyStatus::Installed,
            is_primary: true,
        }],
        has_installed_copy: true,
        has_archived_copy: false,
        personal: None,
    };
    let grouped_json = serde_json::to_value(&grouped).unwrap();
    for key in [
        "groupId",
        "primary",
        "copies",
        "storeBadges",
        "hasInstalledCopy",
        "hasArchivedCopy",
    ] {
        assert!(
            grouped_json.get(key).is_some(),
            "GroupedGameEntry missing '{key}'"
        );
    }

    assert_eq!(serde_json::to_value(ArtworkSlot::Cover).unwrap(), "cover");
    let started_json = serde_json::to_value(JobStartedDto {
        job_id: "job-1".to_owned(),
    })
    .unwrap();
    assert_eq!(started_json["jobId"], "job-1");
    let finished_json = serde_json::to_value(JobFinishedPayload {
        job_id: "job-1".to_owned(),
        result: "ok",
    })
    .unwrap();
    assert_eq!(finished_json["jobId"], "job-1");
    assert_eq!(finished_json["result"], "ok");
    let err_json = serde_json::to_value(JobErrorPayload {
        job_id: "job-1".to_owned(),
        error: "boom".to_owned(),
    })
    .unwrap();
    assert_eq!(err_json["jobId"], "job-1");
    assert_eq!(err_json["error"], "boom");
    let confirm_quit_json =
        serde_json::to_value(ConfirmQuitActiveJobPayload { active_job_count: 2 }).unwrap();
    assert_eq!(confirm_quit_json["activeJobCount"], 2);
    let reconcile_json = serde_json::to_value(ReconcileShelfResult {
        pruned_archive_ids: vec![],
        pruned_titles: vec![],
        imported_archive_ids: vec!["arch-1".to_owned()],
        imported_titles: vec!["Game One".to_owned()],
        updated_archive_ids: vec!["arch-2".to_owned()],
    })
    .unwrap();
    assert_eq!(reconcile_json["importedArchiveIds"][0], "arch-1");
    assert_eq!(reconcile_json["updatedArchiveIds"][0], "arch-2");
    let removed_json = serde_json::to_value(MediaRemovedPayload {
        mount_path: "E:\\".to_owned(),
    })
    .unwrap();
    assert_eq!(removed_json["mountPath"], "E:\\");

    assert_eq!(
        serde_json::to_value(MediaHolderKind::ModularUsb).unwrap(),
        "modular_usb"
    );
    assert_eq!(
        serde_json::to_value(StlExportMode::SnapInAdapter).unwrap(),
        "snap_in_adapter"
    );
    let usb_json = serde_json::to_value(UsbCradleSpec::default()).unwrap();
    assert_eq!(usb_json["connector"], "usb_a");
    assert_eq!(usb_json["bodyWidthMm"], 18.0);
    assert_eq!(usb_json["bodyThicknessMm"], 8.0);
    assert_eq!(usb_json["bodyLengthMm"], 45.0);

    assert_eq!(serde_json::to_value(AccountSyncStatus::Complete).unwrap(), "complete");
    assert_eq!(serde_json::to_value(AccountSyncStatus::Partial).unwrap(), "partial");
    assert_eq!(serde_json::to_value(AccountSyncStatus::Failed).unwrap(), "failed");
    assert_eq!(serde_json::to_value(AccountSyncStatus::Expired).unwrap(), "expired");
    assert_eq!(serde_json::to_value(AccountSyncStatus::Unknown).unwrap(), "unknown");
    let linked_json = serde_json::to_value(LinkedAccountInfo {
        store: StoreKind::Steam,
        linked: true,
        account_label: Some("Archivist".to_owned()),
        last_synced_at: Some(Utc::now()),
        owned_count: 42,
        auth_mode: Some("webview_session".to_owned()),
        status_note: None,
        sync_status: AccountSyncStatus::Complete,
        last_sync_attempt_at: Some(Utc::now()),
    })
    .unwrap();
    assert_eq!(linked_json["syncStatus"], "complete");
    assert!(linked_json.get("lastSyncAttemptAt").is_some());
    assert!(linked_json.get("lastSyncedAt").is_some());
    assert!(linked_json.get("statusNote").is_some());

    assert_eq!(
        serde_json::to_value(CopyStorageKind::LocalSyncFolder).unwrap(),
        "local_sync_folder"
    );
    assert_eq!(
        serde_json::to_value(CopyVerificationStatus::StaleHistorical).unwrap(),
        "stale_historical"
    );
    let loc_meta_json = serde_json::to_value(ArchiveLocationMetadata {
        storage_kind: CopyStorageKind::LocalSyncFolder,
        volume_mount: Some("C:\\".to_owned()),
        volume_label: Some("System".to_owned()),
        sync_provider: Some("Nextcloud / ownCloud".to_owned()),
        is_network_path: false,
        remote_verified: false,
    })
    .unwrap();
    assert_eq!(loc_meta_json["storageKind"], "local_sync_folder");
    assert_eq!(loc_meta_json["remoteVerified"], false);
    let summary_json = serde_json::to_value(ArchiveCopiesSummary {
        total_copies: 2,
        distinct_mounted_volumes: 1,
        removable_device_copies: 0,
        local_sync_folder_copies: 1,
        same_volume_copies: 2,
        stale_or_unverified_copies: 1,
        remote_copy_verified: false,
    })
    .unwrap();
    assert_eq!(summary_json["distinctMountedVolumes"], 1);
    assert_eq!(summary_json["remoteCopyVerified"], false);

    assert_eq!(
        serde_json::to_value(ArchivePeriodicOutcome::VerifiedNoParity).unwrap(),
        "verified_no_parity"
    );
    assert_eq!(
        serde_json::to_value(ArchivePeriodicOutcome::MissingVolumes).unwrap(),
        "missing_volumes"
    );
    let periodic_json = serde_json::to_value(PeriodicVerificationStatus {
        enabled: true,
        running: false,
        interval_days: 14,
        max_archives_per_run: 4,
        include_parity_scan: true,
        last_run_at: Some(1_700_000_000),
        last_attempt_at: Some(1_700_000_000),
        next_due_at: Some(1_701_209_600),
        deferred_reason: None,
        checked_count: 1,
        healthy_count: 1,
        verified_no_parity_count: 0,
        unavailable_count: 0,
        missing_volumes_count: 0,
        repairable_count: 0,
        unrepairable_count: 0,
        failed_count: 0,
        deferred_count: 0,
        entries: vec![PeriodicVerificationEntry {
            archive_id: "arch-1".to_owned(),
            title: "Example".to_owned(),
            archive_path: "vol1".to_owned(),
            media_label: "USB".to_owned(),
            outcome: ArchivePeriodicOutcome::Healthy,
            checked_at: 1_700_000_000,
            last_verified_at: Some("2026-12-12T00:00:00Z".to_owned()),
            missing_volumes: Vec::new(),
            detail: None,
        }],
        error: None,
    })
    .unwrap();
    assert_eq!(periodic_json["intervalDays"], 14);
    assert_eq!(periodic_json["maxArchivesPerRun"], 4);
    assert_eq!(periodic_json["includeParityScan"], true);
    assert_eq!(periodic_json["healthyCount"], 1);
    assert_eq!(periodic_json["entries"][0]["outcome"], "healthy");

    assert_eq!(
        serde_json::to_value(StoreHandoff::EmulatorLaunch).unwrap(),
        "emulatorLaunch"
    );
    assert_eq!(
        serde_json::to_value(EmulatorPresetId::Retroarch).unwrap(),
        "retroarch"
    );
    let emu_profile_json = serde_json::to_value(EmulatorProfile {
        id: "dolphin-1".to_owned(),
        name: "Dolphin".to_owned(),
        preset: EmulatorPresetId::Dolphin,
        platform_label: "GameCube / Wii".to_owned(),
        executable_path: PathBuf::from("/emu/dolphin"),
        core_path: None,
        working_dir: None,
        rom_folders: vec![PathBuf::from("/roms/gc")],
        file_extensions: vec!["rvz".to_owned()],
        launch_args: vec!["-b".to_owned(), "-e".to_owned(), "{rom}".to_owned()],
        recursive_scan: true,
        enabled: true,
    })
    .unwrap();
    assert_eq!(emu_profile_json["platformLabel"], "GameCube / Wii");
    assert_eq!(emu_profile_json["executablePath"], "/emu/dolphin");
    assert_eq!(emu_profile_json["recursiveScan"], true);

    let emu_override_json = serde_json::to_value(EmulatorGameLaunchOverride {
        game_key: "manual:emu-dolphin-1234567890ab".to_owned(),
        profile_id: Some("dolphin-1".to_owned()),
        custom_args: Some(vec!["-e".to_owned(), "{rom}".to_owned()]),
        core_path_override: None,
        working_dir_override: None,
        rom_path_override: None,
    })
    .unwrap();
    assert_eq!(emu_override_json["gameKey"], "manual:emu-dolphin-1234567890ab");
    assert_eq!(emu_override_json["profileId"], "dolphin-1");

    let launch_action_json = serde_json::to_value(GameLaunchAction {
        id: "dx12".to_owned(),
        game_key: "steam:100".to_owned(),
        label: "Launch DX12".to_owned(),
        executable_path: PathBuf::from("bin/game.exe"),
        args: vec!["-dx12".to_owned(), "--profile=test".to_owned()],
        working_dir: Some(PathBuf::from("bin")),
        sort_order: 1,
    })
    .unwrap();
    assert_eq!(launch_action_json["gameKey"], "steam:100");
    assert_eq!(launch_action_json["executablePath"], "bin/game.exe");
    assert_eq!(launch_action_json["workingDir"], "bin");
    assert_eq!(launch_action_json["sortOrder"], 1);

    assert_eq!(
        serde_json::to_value(ProcessTrackingMode::LauncherToChild).unwrap(),
        "launcher_to_child"
    );
    let tracking_status_json = serde_json::to_value(LocalActivityTrackingStatus {
        config: LocalActivityTrackingConfig {
            game_key: "steam:100".to_owned(),
            tracking_mode: ProcessTrackingMode::LauncherToChild,
            primary_executable: Some("bin/game.exe".to_owned()),
            additional_executables: vec!["bin/dx12.exe".to_owned()],
            launcher_executable: Some("launcher.exe".to_owned()),
            ignored_executables: vec!["crashhandler.exe".to_owned()],
            allow_external_children: false,
        },
        validation_warnings: vec![],
        poll_interval_seconds: 5,
        max_gap_seconds: 12,
    })
    .unwrap();
    assert_eq!(tracking_status_json["config"]["trackingMode"], "launcher_to_child");
    assert_eq!(tracking_status_json["pollIntervalSeconds"], 5);
    assert_eq!(tracking_status_json["maxGapSeconds"], 12);

    assert_eq!(
        serde_json::to_value(MetadataSourceId::PcGamingWiki).unwrap(),
        "pcgamingwiki"
    );
    let policy_json = serde_json::to_value(MetadataFieldSources {
        description: MetadataSourceId::Wikipedia,
        developer_publisher: MetadataSourceId::PcGamingWiki,
        release_year: MetadataSourceId::NativeStore,
        genres: MetadataSourceId::Gog,
        artwork: MetadataSourceId::Steam,
        preserve_existing_fields_on_refresh: true,
    })
    .unwrap();
    assert_eq!(policy_json["description"], "wikipedia");
    assert_eq!(policy_json["developerPublisher"], "pcgamingwiki");
    assert_eq!(policy_json["releaseYear"], "native_store");
    assert_eq!(policy_json["preserveExistingFieldsOnRefresh"], true);

    let personal_json = serde_json::to_value(PersonalGameData {
        favorite: true,
        play_status: PersonalPlayStatus::Completed,
        tags: vec!["rpg".to_owned()],
        collections: vec!["favorites".to_owned()],
        notes: "note".to_owned(),
        title_override: None,
        description_override: None,
        cover_override: None,
        hero_override: None,
        platform_label: Some("PC / SteamOS".to_owned()),
        edition: Some("Director's Cut".to_owned()),
        rating: Some(5),
    })
    .unwrap();
    assert_eq!(personal_json["platformLabel"], "PC / SteamOS");
    assert_eq!(personal_json["edition"], "Director's Cut");
    assert_eq!(personal_json["rating"], 5);

    let settings_json = serde_json::to_value(AppSettings::default()).unwrap();
    assert_eq!(settings_json["includeBetaUpdates"], false);

    let beta_json = serde_json::to_value(BetaUpdateCandidate {
        version: "0.77.0-beta.1".to_owned(),
        tag: "v0.77.0-beta.1".to_owned(),
        is_prerelease: true,
        signed_in_app_available: false,
        manifest_url: None,
        release_url: "https://github.com/melihtop35/Cold-Shelf/releases/tag/v0.77.0-beta.1"
            .to_owned(),
        asset_download_url: Some(
            "https://github.com/melihtop35/Cold-Shelf/releases/download/v0.77.0-beta.1/ColdShelf_0.77.0_x64-setup.exe"
                .to_owned(),
        ),
        published_at: Some("2026-12-30T00:00:00Z".to_owned()),
        release_name: Some("ColdShelf v0.77.0-beta.1 (Beta)".to_owned()),
    })
    .unwrap();
    for key in [
        "version",
        "tag",
        "isPrerelease",
        "signedInAppAvailable",
        "manifestUrl",
        "releaseUrl",
        "assetDownloadUrl",
        "publishedAt",
        "releaseName",
    ] {
        assert!(
            beta_json.get(key).is_some(),
            "BetaUpdateCandidate missing '{key}'"
        );
    }
    assert_eq!(beta_json["isPrerelease"], true);
    assert_eq!(beta_json["signedInAppAvailable"], false);
}
