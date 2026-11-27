import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppInfo,
  AppSettings,
  ArchiveJobRequest,
  ArchiveManifest,
  ArtworkBundle,
  ArtworkSlot,
  BestFitRecommendation,
  BoxArtDesign,
  BoxArtExportRequest,
  BoxArtExportResult,
  BoxArtPalette,
  CachedMediaAssetDto,
  CatalogStats,
  DeleteShelfArchiveResult,
  ExtraFileEntry,
  ExtraPreviewDto,
  GameEntry,
  GameRichMetadata,
  GroupedGameEntry,
  JobStartedDto,
  LinkedAccountInfo,
  ManualGameSpec,
  MediaAssetOption,
  MetadataSearchCandidate,
  OAuthConfigUrls,
  PrintCaseRequest,
  PrintCaseResult,
  QrMatrixDto,
  RestoreJobRequest,
  RestoreTargetSuggestion,
  SavedPrintDesign,
  ShelfHealthReport,
  ShelfRepairReport,
  StlExportRequest,
  StlExportResult,
  StorageDeviceDto,
  StoreKind,
  StudioSnapshotResult,
  SyncBackPlan,
  SyncBackResult,
  UnifiedGameEntry,
  VaultArchiveJobRequest,
  VaultBundlePlan,
  VaultSummary,
  VerifyReport,
} from "./generated/ipc-types";
import { mockIpc } from "./ipcMocks";

export { PHYSICAL_SPECS } from "./generated/ipc-types";
export type * from "./generated/ipc-types";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

// ============================================================================
// Frontend-Only UI Helpers & IPC Event Constants
// ============================================================================

export const IPC_EVENTS = {
  ARCHIVE_PROGRESS: "coldshelf://archive-progress",
  RESTORE_PROGRESS: "coldshelf://restore-progress",
  VOLUME_SWAP_REQUIRED: "coldshelf://volume-swap-required",
  JOB_FINISHED: "coldshelf://job-finished",
  JOB_ERROR: "coldshelf://job-error",
  MEDIA_MOUNTED: "coldshelf://media-mounted",
  MEDIA_REMOVED: "coldshelf://media-removed",
  SHELF_RECONCILED: "coldshelf://shelf-reconciled",
  ACCOUNT_AUTH_RESULT: "coldshelf://account-auth-result",
  ACCOUNT_SYNC_PROGRESS: "coldshelf://account-sync-progress",
  METADATA_UPDATED: "coldshelf://metadata-updated",
} as const;

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

export function isStoreArchivable(store: StoreKind): boolean {
  return store !== "playstation";
}

export function isGameArchivable(game: UnifiedGameEntry): boolean {
  if (!isStoreArchivable(game.store)) return false;
  return !game.archivalBlockedReason;
}

/** Merges per-field metadata across all store copies in a Duplicate Hider group, preferring the active copy. */
export function mergeGroupMetadata(
  activeCopy: UnifiedGameEntry,
  copies: UnifiedGameEntry[],
): GameRichMetadata | null {
  const primary = activeCopy.metadata ?? null;
  if (copies.length <= 1) return primary;

  const others = copies
    .filter((c) => !(c.store === activeCopy.store && c.storeAppId === activeCopy.storeAppId))
    .map((c) => c.metadata)
    .filter((m): m is GameRichMetadata => Boolean(m));

  if (others.length === 0) return primary;
  const base = primary ?? others[0];
  const coverSource = [primary, ...others].find((m): m is GameRichMetadata => Boolean(m?.coverPath));

  return {
    ...base,
    description: primary?.description ?? others.find((m) => m.description)?.description ?? null,
    developer: primary?.developer ?? others.find((m) => m.developer)?.developer ?? null,
    publisher: primary?.publisher ?? others.find((m) => m.publisher)?.publisher ?? null,
    franchise: primary?.franchise ?? others.find((m) => m.franchise)?.franchise ?? null,
    canonicalId: primary?.canonicalId ?? others.find((m) => m.canonicalId)?.canonicalId ?? null,
    releaseYear: primary?.releaseYear ?? others.find((m) => m.releaseYear)?.releaseYear ?? null,
    genres:
      primary?.genres && primary.genres.length > 0
        ? primary.genres
        : (others.find((m) => m.genres && m.genres.length > 0)?.genres ?? []),
    coverPath: coverSource?.coverPath ?? null,
    coverAspect: coverSource?.coverAspect ?? base.coverAspect ?? null,
    coverWidth: coverSource?.coverWidth ?? base.coverWidth ?? null,
    coverHeight: coverSource?.coverHeight ?? base.coverHeight ?? null,
    heroPath: primary?.heroPath ?? others.find((m) => m.heroPath)?.heroPath ?? null,
    logoPath: primary?.logoPath ?? others.find((m) => m.logoPath)?.logoPath ?? null,
    iconPath: primary?.iconPath ?? others.find((m) => m.iconPath)?.iconPath ?? null,
    galleryAssets: [
      ...(primary?.galleryAssets ?? []),
      ...others.flatMap((m) => m.galleryAssets ?? []),
    ].filter(
      (item, idx, arr) =>
        arr.findIndex(
          (x) =>
            (item.url && x.url === item.url) ||
            (item.localPath && x.localPath === item.localPath) ||
            x.id === item.id,
        ) === idx,
    ),
  };
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KiB", "MiB", "GiB", "TiB"];
  const exp = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  const val = bytes / Math.pow(1024, exp);
  return `${val >= 100 || exp === 0 ? val.toFixed(0) : val.toFixed(2)} ${units[exp]}`;
}

export const DEFAULT_STORE_PRIORITY_ORDER: StoreKind[] = [
  "gog",
  "steam",
  "epic",
  "amazon",
  "ea",
  "ubisoft",
  "xbox",
  "playstation",
  "manual",
];

// ============================================================================
// Typed Tauri IPC Command Wrappers & Event Subscription
// ============================================================================

export async function getAppInfo(): Promise<AppInfo> {
  return isTauriRuntime() ? invoke<AppInfo>("get_app_info") : mockIpc.getAppInfo();
}

export async function getSettings(): Promise<AppSettings> {
  return isTauriRuntime() ? invoke<AppSettings>("get_settings") : mockIpc.getSettings();
}

export async function saveSettings(settings: AppSettings): Promise<AppSettings> {
  return isTauriRuntime()
    ? invoke<AppSettings>("save_settings", { settings })
    : mockIpc.saveSettings(settings);
}

export async function getUnifiedLibrary(): Promise<UnifiedGameEntry[]> {
  return isTauriRuntime()
    ? invoke<UnifiedGameEntry[]>("get_unified_library")
    : mockIpc.getUnifiedLibrary();
}

export async function getGroupedLibrary(): Promise<GroupedGameEntry[]> {
  return isTauriRuntime()
    ? invoke<GroupedGameEntry[]>("get_grouped_library_cmd")
    : mockIpc.getGroupedLibrary();
}

export async function unmergeDuplicateCopy(gameKey: string): Promise<string[]> {
  return isTauriRuntime()
    ? invoke<string[]>("unmerge_duplicate_copy_cmd", { gameKey })
    : mockIpc.unmergeDuplicateCopy(gameKey);
}

export async function resetDedupExclusions(): Promise<number> {
  return isTauriRuntime()
    ? invoke<number>("reset_dedup_exclusions_cmd")
    : mockIpc.resetDedupExclusions();
}

export async function listDedupExclusions(): Promise<string[]> {
  return isTauriRuntime()
    ? invoke<string[]>("list_dedup_exclusions_cmd")
    : mockIpc.listDedupExclusions();
}

export async function addManualGame(spec: ManualGameSpec): Promise<GameEntry> {
  return isTauriRuntime()
    ? invoke<GameEntry>("add_manual_game", { spec })
    : mockIpc.addManualGame(spec);
}

export async function recommendBestFit(
  gamePath: string,
  compressionLevel: number,
): Promise<BestFitRecommendation> {
  return isTauriRuntime()
    ? invoke<BestFitRecommendation>("recommend_best_fit_cmd", { gamePath, compressionLevel })
    : mockIpc.recommendBestFit();
}

export async function listStorageDevices(): Promise<StorageDeviceDto[]> {
  return isTauriRuntime()
    ? invoke<StorageDeviceDto[]>("list_storage_devices")
    : mockIpc.listStorageDevices();
}

export async function inspectColdShelfMedia(path: string): Promise<ArchiveManifest> {
  return isTauriRuntime()
    ? invoke<ArchiveManifest>("inspect_coldshelf_media", { path })
    : mockIpc.inspectColdShelfMedia();
}

export async function verifyArchive(path: string): Promise<VerifyReport> {
  return isTauriRuntime()
    ? invoke<VerifyReport>("verify_archive_cmd", { path })
    : mockIpc.verifyArchive();
}

export async function startArchiveJob(request: ArchiveJobRequest): Promise<JobStartedDto> {
  return isTauriRuntime()
    ? invoke<JobStartedDto>("start_archive_job", { request })
    : mockIpc.startArchiveJob();
}

export async function startRestoreJob(request: RestoreJobRequest): Promise<JobStartedDto> {
  return isTauriRuntime()
    ? invoke<JobStartedDto>("start_restore_job", { request })
    : mockIpc.startRestoreJob();
}

export async function confirmVolumeSwap(jobId: string, volumePath: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("confirm_volume_swap", { jobId, volumePath });
  }
}

export async function cancelJob(jobId: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("cancel_job", { jobId });
  }
}

export async function getOAuthUrls(): Promise<OAuthConfigUrls> {
  return isTauriRuntime() ? invoke<OAuthConfigUrls>("get_oauth_urls") : mockIpc.getOAuthUrls();
}

export async function startStoreWebviewLogin(store: StoreKind): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("start_store_webview_login_cmd", { store });
  }
}

export async function linkSteamAccount(
  steamId64: string,
  apiKey: string,
): Promise<LinkedAccountInfo> {
  return invoke<LinkedAccountInfo>("link_steam_account", { steamId64, apiKey });
}

export async function linkGogAccount(authCode: string): Promise<LinkedAccountInfo> {
  return invoke<LinkedAccountInfo>("link_gog_account", { authCode });
}

export async function linkEpicAccount(authCode: string): Promise<LinkedAccountInfo> {
  return invoke<LinkedAccountInfo>("link_epic_account", { authCode });
}

export async function syncSingleAccount(store: StoreKind): Promise<LinkedAccountInfo> {
  return isTauriRuntime()
    ? invoke<LinkedAccountInfo>("sync_single_account_cmd", { store })
    : mockIpc.syncSingleAccount(store);
}

export async function syncAllAccounts(): Promise<LinkedAccountInfo[]> {
  return isTauriRuntime() ? invoke<LinkedAccountInfo[]>("sync_all_accounts") : [];
}

export async function unlinkAccount(store: StoreKind): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("unlink_account", { store });
  }
}

export async function saveSteamGridDbKey(apiKey: string): Promise<boolean> {
  return isTauriRuntime()
    ? invoke<boolean>("save_steamgriddb_key", { apiKey })
    : Boolean(apiKey.trim());
}

export async function hasSteamGridDbKey(): Promise<boolean> {
  return isTauriRuntime() ? invoke<boolean>("has_steamgriddb_key_cmd") : false;
}

export async function fetchGameArtwork(
  title: string,
  store: StoreKind,
  appId: string,
): Promise<ArtworkBundle> {
  return isTauriRuntime()
    ? invoke<ArtworkBundle>("fetch_game_artwork_cmd", { title, store, appId })
    : mockIpc.fetchGameArtwork(title);
}

export async function generateCasePdf(request: PrintCaseRequest): Promise<PrintCaseResult> {
  return isTauriRuntime()
    ? invoke<PrintCaseResult>("generate_case_pdf_cmd", { request })
    : mockIpc.generateCasePdf(request);
}

export async function defaultPrintOutputDir(): Promise<string> {
  return isTauriRuntime()
    ? invoke<string>("default_print_output_dir_cmd")
    : "Documents/ColdShelf/PrintStudio";
}

export async function nextCatalogNumber(): Promise<string> {
  return isTauriRuntime() ? invoke<string>("next_catalog_number_cmd") : "#001";
}

export async function extractBoxArtPalette(imagePath: string): Promise<BoxArtPalette> {
  return isTauriRuntime()
    ? invoke<BoxArtPalette>("extract_box_art_palette_cmd", { imagePath })
    : mockIpc.extractBoxArtPalette();
}

export async function generateQrMatrix(payload: string): Promise<QrMatrixDto> {
  return isTauriRuntime()
    ? invoke<QrMatrixDto>("generate_qr_matrix_cmd", { payload })
    : mockIpc.generateQrMatrix();
}

export async function savePrintDesign(
  design: BoxArtDesign,
  pdfPath?: string | null,
): Promise<SavedPrintDesign> {
  return isTauriRuntime()
    ? invoke<SavedPrintDesign>("save_print_design_cmd", {
        design,
        pdfPath: pdfPath ?? null,
      })
    : mockIpc.savePrintDesign(design, pdfPath);
}

export async function listSavedPrintDesigns(): Promise<SavedPrintDesign[]> {
  return isTauriRuntime() ? invoke<SavedPrintDesign[]>("list_saved_print_designs_cmd") : [];
}

export async function deletePrintDesign(designId: string): Promise<boolean> {
  return isTauriRuntime()
    ? invoke<boolean>("delete_print_design_cmd", { designId })
    : true;
}

export async function exportBoxArtPdf(request: BoxArtExportRequest): Promise<BoxArtExportResult> {
  return isTauriRuntime()
    ? invoke<BoxArtExportResult>("export_box_art_pdf_cmd", { request })
    : mockIpc.exportBoxArtPdf(request);
}

export async function saveStudioSnapshotPng(
  fileName: string,
  pngBase64: string,
  outputDir?: string | null,
): Promise<StudioSnapshotResult> {
  return isTauriRuntime()
    ? invoke<StudioSnapshotResult>("save_studio_snapshot_png_cmd", {
        fileName,
        pngBase64,
        outputDir: outputDir ?? null,
      })
    : mockIpc.saveStudioSnapshotPng(fileName, outputDir);
}

export async function exportCaseStl(request: StlExportRequest): Promise<StlExportResult> {
  return isTauriRuntime()
    ? invoke<StlExportResult>("export_case_stl_cmd", { request })
    : mockIpc.exportCaseStl(request);
}

export async function openPathInOs(path: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("open_path_in_os_cmd", { path });
  }
}

export async function revealPathInFolder(path: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("reveal_path_in_folder_cmd", { path });
  }
}

export async function resolveSingleGameMetadata(
  title: string,
  store: StoreKind,
  storeAppId: string,
  installPath?: string | null,
): Promise<GameRichMetadata> {
  return isTauriRuntime()
    ? invoke<GameRichMetadata>("resolve_single_game_metadata_cmd", {
        title,
        store,
        storeAppId,
        installPath: installPath ?? null,
      })
    : mockIpc.resolveSingleGameMetadata(title, store, storeAppId);
}

export async function previewSyncBack(
  installedDir: string,
  archiveVol1Dir: string,
  liveBuildVersion?: string,
): Promise<SyncBackPlan> {
  return isTauriRuntime()
    ? invoke<SyncBackPlan>("preview_sync_back_cmd", {
        installedDir,
        archiveVol1Dir,
        liveBuildVersion: liveBuildVersion ?? null,
      })
    : mockIpc.previewSyncBack(installedDir, archiveVol1Dir, liveBuildVersion);
}

export async function runSyncBack(
  game: GameEntry,
  archiveVol1Dir: string,
  compressionLevel: number,
  parityRedundancyPct?: number,
): Promise<SyncBackResult> {
  return isTauriRuntime()
    ? invoke<SyncBackResult>("run_sync_back_cmd", {
        game,
        archiveVol1Dir,
        compressionLevel,
        parityRedundancyPct: parityRedundancyPct ?? null,
      })
    : mockIpc.runSyncBack(archiveVol1Dir);
}

export async function scanShelfHealth(volumeDir: string): Promise<ShelfHealthReport> {
  return isTauriRuntime()
    ? invoke<ShelfHealthReport>("scan_shelf_health_cmd", { volumeDir })
    : mockIpc.scanShelfHealth(volumeDir);
}

export async function repairShelfVolume(volumeDir: string): Promise<ShelfRepairReport> {
  return isTauriRuntime()
    ? invoke<ShelfRepairReport>("repair_shelf_volume_cmd", { volumeDir })
    : mockIpc.repairShelfVolume(volumeDir);
}

export async function getCatalogStats(): Promise<CatalogStats> {
  return isTauriRuntime()
    ? invoke<CatalogStats>("get_catalog_stats_cmd")
    : mockIpc.getCatalogStats();
}

export async function listArchiveExtras(volumeOnePath: string): Promise<ExtraFileEntry[]> {
  return isTauriRuntime()
    ? invoke<ExtraFileEntry[]>("list_archive_extras_cmd", { volumeOnePath })
    : [];
}

export async function readArchiveExtraPreview(
  volumeOnePath: string,
  relativePath: string,
): Promise<ExtraPreviewDto> {
  return isTauriRuntime()
    ? invoke<ExtraPreviewDto>("read_archive_extra_preview_cmd", {
        volumeOnePath,
        relativePath,
      })
    : mockIpc.readArchiveExtraPreview(relativePath);
}

export async function readLocalImageDataUrl(path: string): Promise<string | null> {
  return isTauriRuntime()
    ? invoke<string | null>("read_local_image_data_url_cmd", { path })
    : null;
}

export async function planVaultBundles(
  targetMountPath: string,
  anchorGameKey: string | null,
  compressionLevel: number,
): Promise<VaultBundlePlan> {
  return isTauriRuntime()
    ? invoke<VaultBundlePlan>("plan_vault_bundles_cmd", {
        targetMountPath,
        anchorGameKey,
        compressionLevel,
      })
    : mockIpc.planVaultBundles(targetMountPath, anchorGameKey);
}

export async function startVaultArchiveJob(
  request: VaultArchiveJobRequest,
): Promise<JobStartedDto> {
  return isTauriRuntime()
    ? invoke<JobStartedDto>("start_vault_archive_job", { request })
    : mockIpc.startVaultArchiveJob();
}

export async function inspectColdShelfVault(path: string): Promise<VaultSummary> {
  return isTauriRuntime()
    ? invoke<VaultSummary>("inspect_coldshelf_vault_cmd", { path })
    : mockIpc.inspectColdShelfVault(path);
}

export async function getGameMetadata(gameKey: string): Promise<GameRichMetadata | null> {
  return isTauriRuntime()
    ? invoke<GameRichMetadata | null>("get_game_metadata_cmd", { gameKey })
    : null;
}

export async function startMetadataEnrichment(forceRefresh = false): Promise<number> {
  return isTauriRuntime()
    ? invoke<number>("start_metadata_enrichment_cmd", { forceRefresh })
    : 0;
}

export async function searchMetadataCandidates(
  query: string,
  store?: StoreKind | null,
): Promise<MetadataSearchCandidate[]> {
  return isTauriRuntime()
    ? invoke<MetadataSearchCandidate[]>("search_metadata_candidates_cmd", {
        query,
        store: store ?? null,
      })
    : [];
}

export async function applyMetadataMatch(
  gameKey: string,
  candidate: MetadataSearchCandidate,
): Promise<GameRichMetadata> {
  return isTauriRuntime()
    ? invoke<GameRichMetadata>("apply_metadata_match_cmd", { gameKey, candidate })
    : mockIpc.applyMetadataMatch(gameKey, candidate);
}

export async function logFrontendError(
  source: string,
  message: string,
  stack?: string | null,
): Promise<void> {
  if (isTauriRuntime()) {
    try {
      await invoke<void>("log_frontend_error_cmd", {
        source,
        message,
        stack: stack ?? null,
      });
    } catch {
      // Never throw from error logging
    }
  }
}

export async function resolveRestoreTarget(
  store: StoreKind,
  originalInstallDir: string,
  gameTitle: string,
  requiredBytes?: number | null,
): Promise<RestoreTargetSuggestion> {
  return isTauriRuntime()
    ? invoke<RestoreTargetSuggestion>("resolve_restore_target_cmd", {
        store,
        originalInstallDir,
        gameTitle,
        requiredBytes: requiredBytes ?? null,
      })
    : mockIpc.resolveRestoreTarget(store, originalInstallDir, gameTitle);
}

export async function fetchGameMediaGallery(
  title: string,
  store: StoreKind,
  storeAppId: string,
  installPath?: string | null,
): Promise<MediaAssetOption[]> {
  return isTauriRuntime()
    ? invoke<MediaAssetOption[]>("fetch_game_media_gallery_cmd", {
        title,
        store,
        storeAppId,
        installPath: installPath ?? null,
      })
    : [];
}

export async function cacheRemoteMediaAsset(
  gameKey: string,
  url: string,
  slotHint: string,
): Promise<CachedMediaAssetDto> {
  return isTauriRuntime()
    ? invoke<CachedMediaAssetDto>("cache_remote_media_asset_cmd", {
        gameKey,
        url,
        slotHint,
      })
    : mockIpc.cacheRemoteMediaAsset(url);
}

export async function saveUploadedMediaAsset(
  gameKey: string,
  fileName: string,
  base64Data: string,
): Promise<CachedMediaAssetDto> {
  return isTauriRuntime()
    ? invoke<CachedMediaAssetDto>("save_uploaded_media_asset_cmd", {
        gameKey,
        fileName,
        base64Data,
      })
    : mockIpc.saveUploadedMediaAsset(fileName, base64Data);
}

export async function setGameArtworkSlot(
  gameKey: string,
  slot: ArtworkSlot,
  localPath: string,
): Promise<GameRichMetadata> {
  return isTauriRuntime()
    ? invoke<GameRichMetadata>("set_game_artwork_slot_cmd", {
        gameKey,
        slot,
        localPath,
      })
    : mockIpc.setGameArtworkSlot(gameKey, slot, localPath);
}

export async function deleteShelfArchive(
  archiveId: string,
  deleteFilesOnStorage: boolean,
): Promise<DeleteShelfArchiveResult> {
  return isTauriRuntime()
    ? invoke<DeleteShelfArchiveResult>("delete_shelf_archive_cmd", {
        archiveId,
        deleteFilesOnStorage,
      })
    : mockIpc.deleteShelfArchive(archiveId, deleteFilesOnStorage);
}

export async function deleteArchiveFromStorage(
  archivePath: string,
  archiveId?: string | null,
): Promise<DeleteShelfArchiveResult> {
  return isTauriRuntime()
    ? invoke<DeleteShelfArchiveResult>("delete_archive_from_storage_cmd", {
        archivePath,
        archiveId: archiveId ?? null,
      })
    : mockIpc.deleteArchiveFromStorage(archivePath, archiveId);
}

export async function subscribeEvent<T>(
  eventName: string,
  handler: (payload: T) => void,
): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen<T>(eventName, (event) => handler(event.payload));
  }
  return () => {};
}
