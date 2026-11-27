import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AccountAuthEventPayload,
  AccountSyncProgress,
  AppInfo,
  AppSettings,
  ArchiveJobRequest,
  ArchiveManifest,
  ArtworkBundle,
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
  StorageDeviceDto,
  StoreKind,
  SyncBackPlan,
  SyncBackResult,
  UnifiedGameEntry,
  VaultArchiveJobRequest,
  VaultBundlePlan,
  VaultSummary,
  VerifyReport,
} from "./generated/ipc-types";

export type * from "./generated/ipc-types";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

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

let mockSettings: AppSettings = {
  language: "en",
  steamPaths: [],
  gogPaths: [],
  epicPaths: [],
  amazonPaths: [],
  eaPaths: [],
  ubisoftPaths: [],
  manualGames: [],
  tempDir: "/tmp/coldshelf",
  defaultCompressionLevel: 6,
  linkedAccounts: [],
  dynamicAmbientLighting: true,
  uiSoundEffects: true,
  printOutputDir: null,
  hideDuplicates: true,
  fuzzyDuplicateMatching: true,
  storePriorityOrder: DEFAULT_STORE_PRIORITY_ORDER,
};

const MOCK_UNIFIED_GAMES: UnifiedGameEntry[] = [
  {
    title: "Sample Title A (Preview)",
    store: "steam",
    storeAppId: "1001",
    buildVersion: "1.0.0",
    installPath: "/games/sample-title-a",
    installDirName: "Sample Title A",
    executableRelPath: "game-a",
    sizeBytes: 12_345_678_901,
    platform: "windows",
    status: { installed: true, archivedOnShelf: true, ownedCloudOnly: false },
    shelfArchives: [
      {
        archiveId: "f47ac10b-58cc-4372-a567-0e02b2c3d479",
        store: "amazon",
        storeAppId: "sample-b",
        title: "Sample Title B (Preview)",
        buildVersion: "1.0",
        mediaLabel: "Removable USB (Preview)",
        shelfId: "SHELF-001",
        volumeCount: 1,
        originalSizeBytes: 185_000_000,
        compressedSizeBytes: 112_000_000,
        archivePath: "/mnt/removable-drive/ColdShelf/sample-title-b",
        archivedAt: "2026-11-26T12:00:00Z",
      },
    ],
    installedGame: {
      title: "Sample Title A (Preview)",
      store: "steam",
      storeAppId: "1001",
      buildVersion: "1.0.0",
      installPath: "/games/sample-title-a",
      installDirName: "Sample Title A",
      executableRelPath: "game-a",
      sizeBytes: 12_345_678_901,
      platform: "windows",
    },
    metadata: {
      gameKey: "steam:1001",
      title: "Sample Title A (Preview)",
      description:
        "Preview item rendered only when running outside the Tauri desktop shell.",
      developer: "Studio Alpha",
      publisher: "Publisher Alpha",
      releaseYear: "2024",
      genres: ["Action", "Puzzle"],
      coverPath: null,
      heroPath: null,
      logoPath: null,
      iconPath: null,
      galleryAssets: [],
      source: "preview",
      matchConfidence: 1,
      userLocked: false,
      schemaVersion: 2,
      updatedAt: "2026-11-26T12:00:00Z",
    },
  },
  {
    title: "Sample Title B (Preview)",
    store: "amazon",
    storeAppId: "sample-b",
    buildVersion: "1.0",
    installPath: "/games/sample-title-b",
    installDirName: "Sample Title B",
    executableRelPath: "game-b",
    sizeBytes: 185_000_000,
    platform: "windows",
    status: { installed: true, archivedOnShelf: true, ownedCloudOnly: false },
    shelfArchives: [
      {
        archiveId: "f47ac10b-58cc-4372-a567-0e02b2c3d479",
        store: "amazon",
        storeAppId: "sample-b",
        title: "Sample Title B (Preview)",
        buildVersion: "1.0",
        mediaLabel: "Removable USB (Preview)",
        shelfId: "SHELF-001",
        volumeCount: 1,
        originalSizeBytes: 185_000_000,
        compressedSizeBytes: 112_000_000,
        archivePath: "/mnt/removable-drive/ColdShelf/sample-title-b",
        archivedAt: "2026-11-26T12:00:00Z",
      },
    ],
    installedGame: {
      title: "Sample Title B (Preview)",
      store: "amazon",
      storeAppId: "sample-b",
      buildVersion: "1.0",
      installPath: "/games/sample-title-b",
      installDirName: "Sample Title B",
      executableRelPath: "game-b",
      sizeBytes: 185_000_000,
      platform: "windows",
    },
  },
];

export async function getAppInfo(): Promise<AppInfo> {
  if (isTauriRuntime()) {
    return invoke<AppInfo>("get_app_info");
  }
  return {
    name: "ColdShelf",
    version: "0.1.0",
    coreVersion: "0.1.0",
    specVersion: "1.0",
    platform: navigator.userAgent.toLowerCase().includes("linux") ? "linux" : "windows",
  };
}

export async function getSettings(): Promise<AppSettings> {
  if (isTauriRuntime()) {
    return invoke<AppSettings>("get_settings");
  }
  return mockSettings;
}

export async function saveSettings(settings: AppSettings): Promise<AppSettings> {
  if (isTauriRuntime()) {
    return invoke<AppSettings>("save_settings", { settings });
  }
  mockSettings = settings;
  return settings;
}

let mockDedupExclusions: string[] = [];

export async function getUnifiedLibrary(): Promise<UnifiedGameEntry[]> {
  if (isTauriRuntime()) {
    return invoke<UnifiedGameEntry[]>("get_unified_library");
  }
  return MOCK_UNIFIED_GAMES;
}

export async function getGroupedLibrary(): Promise<GroupedGameEntry[]> {
  if (isTauriRuntime()) {
    return invoke<GroupedGameEntry[]>("get_grouped_library_cmd");
  }
  return MOCK_UNIFIED_GAMES.map((entry) => {
    const key = `${entry.store}:${entry.storeAppId}`;
    const status = entry.status.installed
      ? "installed"
      : entry.status.archivedOnShelf
        ? "archived_on_shelf"
        : "owned_cloud_only";
    return {
      groupId: key,
      primary: entry,
      copies: [entry],
      storeBadges: [{ store: entry.store, gameKey: key, status, isPrimary: true }],
      hasInstalledCopy: entry.status.installed,
      hasArchivedCopy: entry.status.archivedOnShelf,
    };
  });
}

export async function unmergeDuplicateCopy(gameKey: string): Promise<string[]> {
  if (isTauriRuntime()) {
    return invoke<string[]>("unmerge_duplicate_copy_cmd", { gameKey });
  }
  if (!mockDedupExclusions.includes(gameKey)) {
    mockDedupExclusions = [...mockDedupExclusions, gameKey].sort();
  }
  return mockDedupExclusions;
}

export async function resetDedupExclusions(): Promise<number> {
  if (isTauriRuntime()) {
    return invoke<number>("reset_dedup_exclusions_cmd");
  }
  const count = mockDedupExclusions.length;
  mockDedupExclusions = [];
  return count;
}

export async function listDedupExclusions(): Promise<string[]> {
  if (isTauriRuntime()) {
    return invoke<string[]>("list_dedup_exclusions_cmd");
  }
  return mockDedupExclusions;
}

export async function addManualGame(spec: ManualGameSpec): Promise<GameEntry> {
  if (isTauriRuntime()) {
    return invoke<GameEntry>("add_manual_game", { spec });
  }
  const entry: GameEntry = {
    title: spec.title,
    store: "manual",
    storeAppId: `manual-${spec.title.toLowerCase().replace(/[^a-z0-9]+/g, "-")}`,
    buildVersion: spec.versionTag || "1.0",
    installPath: spec.installPath,
    installDirName: spec.title,
    executableRelPath: spec.executableRelPath,
    sizeBytes: 512 * 1024 * 1024,
    platform: "windows",
  };
  return entry;
}

export async function recommendBestFit(
  gamePath: string,
  compressionLevel: number,
): Promise<BestFitRecommendation> {
  if (isTauriRuntime()) {
    return invoke<BestFitRecommendation>("recommend_best_fit_cmd", {
      gamePath,
      compressionLevel,
    });
  }
  const volumes = await listStorageDevices();
  return {
    advisor: {
      originalBytes: 12_345_678_901,
      fileCount: 1482,
      estimatedCompressedBytes: 7_500_000_000,
      estimatedRatio: 0.607,
      recommendations: [
        {
          preset: "single_drive",
          label: "16 GB USB / MicroSD",
          unitsRequired: 1,
          fitsComfortably: true,
          isOptical: false,
        },
        {
          preset: "dvd9",
          label: "DVD-R DL (8.5 GB)",
          unitsRequired: 1,
          fitsComfortably: true,
          isOptical: true,
        },
      ],
      isMostlyIncompressible: false,
    },
    requiredBytesWithMargin: 7_875_000_000,
    recommendedMountPath: volumes[1]?.mountPath ?? null,
    recommendedLabel: volumes[1]?.label ?? null,
    fallbackReason: null,
    candidates: volumes.map((volume, idx) => ({
      volume,
      fitsSingleMedium: idx === 1,
      isRecommendedBestFit: idx === 1,
      remainingAfterArchiveBytes: idx === 1 ? volume.freeBytes - 7_875_000_000 : null,
    })),
  };
}

export async function listStorageDevices(): Promise<StorageDeviceDto[]> {
  if (isTauriRuntime()) {
    return invoke<StorageDeviceDto[]>("list_storage_devices");
  }
  return [
    {
      mountPath: "/mnt/system-nvme",
      label: "System Fixed (Preview)",
      fileSystem: "NTFS",
      busType: "nvme",
      osDriveType: "fixed",
      isRemovableMedia: false,
      partitionClass: "standard_data",
      freeBytes: 900_000_000_000,
      totalBytes: 2_000_000_000_000,
      eligibility: "blocked_internal_fixed",
      eligibilityReason: "Internal fixed drive (Nvme) — cannot be used for Cold Storage",
      manifest: null,
      vault: null,
    },
    {
      mountPath: "/mnt/removable-drive",
      label: "USB-128GB (Preview)",
      fileSystem: "exFAT",
      busType: "usb",
      osDriveType: "removable",
      isRemovableMedia: true,
      partitionClass: "standard_data",
      freeBytes: 120_000_000_000,
      totalBytes: 124_000_000_000,
      eligibility: "eligible_removable",
      eligibilityReason: "Eligible external removable storage (Usb)",
      manifest: null,
      vault: null,
    },
  ];
}

export async function inspectColdShelfMedia(path: string): Promise<ArchiveManifest> {
  if (isTauriRuntime()) {
    return invoke<ArchiveManifest>("inspect_coldshelf_media", { path });
  }
  return {
    spec_version: "1.0",
    archive_id: "f47ac10b-58cc-4372-a567-0e02b2c3d479",
    created_at: new Date().toISOString(),
    created_by: "coldshelf-core/0.1.0",
    game: {
      title: "Sample Title A (Preview)",
      store: "steam",
      store_app_id: "1001",
      build_version: "1.0.0",
      executable_rel_path: "game-a",
      original_install_dir: "Sample Title A",
      platform: "windows",
    },
    archive: {
      original_size_bytes: 12_345_678_901,
      compressed_size_bytes: 7_516_192_768,
      file_count: 1482,
      compression_algo: "zstd",
      compression_level: 6,
      checksum_algo: "blake3",
      stream_blake3: "0".repeat(64),
      read_only: true,
    },
    volume: {
      index: 1,
      total: 1,
      media_preset: "single_drive",
      chunks: [{ path: "payload/data.tar.zst", size_bytes: 7_516_192_768, blake3: "a".repeat(64) }],
    },
    store_manifest: {
      format: "steam_acf",
      snapshot_files: [],
      metadata: {},
    },
  };
}

export async function verifyArchive(path: string): Promise<VerifyReport> {
  if (isTauriRuntime()) {
    return invoke<VerifyReport>("verify_archive_cmd", { path });
  }
  return {
    archiveId: "f47ac10b-58cc-4372-a567-0e02b2c3d479",
    gameTitle: "Sample Title A (Preview)",
    volumeCount: 1,
    verifiedChunks: 1,
    verifiedFiles: 1482,
    streamBlake3Valid: true,
  };
}

export async function startArchiveJob(request: ArchiveJobRequest): Promise<{ jobId: string }> {
  if (isTauriRuntime()) {
    return invoke<{ jobId: string }>("start_archive_job", { request });
  }
  return { jobId: "preview-archive-job" };
}

export async function startRestoreJob(request: RestoreJobRequest): Promise<{ jobId: string }> {
  if (isTauriRuntime()) {
    return invoke<{ jobId: string }>("start_restore_job", { request });
  }
  return { jobId: "preview-restore-job" };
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
  if (isTauriRuntime()) {
    return invoke<OAuthConfigUrls>("get_oauth_urls");
  }
  return {
    gogAuthUrl: "https://auth.gog.com/",
    epicAuthUrl: "https://www.epicgames.com/id/login",
  };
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
  if (isTauriRuntime()) {
    return invoke<LinkedAccountInfo>("sync_single_account_cmd", { store });
  }
  return {
    store,
    linked: true,
    accountLabel: `${store.toUpperCase()} Account`,
    lastSyncedAt: new Date().toISOString(),
    ownedCount: 0,
    authMode: "webview_session",
    statusNote: null,
  };
}

export async function syncAllAccounts(): Promise<LinkedAccountInfo[]> {
  if (isTauriRuntime()) {
    return invoke<LinkedAccountInfo[]>("sync_all_accounts");
  }
  return [];
}

export async function unlinkAccount(store: StoreKind): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("unlink_account", { store });
  }
}

export async function saveSteamGridDbKey(apiKey: string): Promise<boolean> {
  if (isTauriRuntime()) {
    return invoke<boolean>("save_steamgriddb_key", { apiKey });
  }
  return Boolean(apiKey.trim());
}

export async function hasSteamGridDbKey(): Promise<boolean> {
  if (isTauriRuntime()) {
    return invoke<boolean>("has_steamgriddb_key_cmd");
  }
  return false;
}

export async function fetchGameArtwork(
  title: string,
  store: StoreKind,
  appId: string,
): Promise<ArtworkBundle> {
  if (isTauriRuntime()) {
    return invoke<ArtworkBundle>("fetch_game_artwork_cmd", { title, store, appId });
  }
  return {
    gameTitle: title,
    source: "none",
    coverPath: null,
    gridPath: null,
    heroPath: null,
    logoPath: null,
    notes: [],
  };
}

export async function generateCasePdf(request: PrintCaseRequest): Promise<PrintCaseResult> {
  if (isTauriRuntime()) {
    return invoke<PrintCaseResult>("generate_case_pdf_cmd", { request });
  }
  return {
    outputPdfPath: request.outputPdfPath,
    template: request.template,
    pageWidthMm: 297,
    pageHeightMm: 210,
    bytesWritten: 2048,
    embeddedCoverImage: Boolean(request.coverImagePath),
  };
}

export async function defaultPrintOutputDir(): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("default_print_output_dir_cmd");
  }
  return "Documents/ColdShelf/PrintStudio";
}

export async function nextCatalogNumber(): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("next_catalog_number_cmd");
  }
  return "#001";
}

export async function extractBoxArtPalette(imagePath: string): Promise<BoxArtPalette> {
  if (isTauriRuntime()) {
    return invoke<BoxArtPalette>("extract_box_art_palette_cmd", { imagePath });
  }
  return {
    surface: "#090A0D",
    surfaceAlt: "#12151C",
    accent: "#F59E0B",
    textPrimary: "#F3F5F8",
    textMuted: "#9CA3AF",
    badgeBg: "#F59E0B",
    badgeText: "#090A0D",
  };
}

export async function generateQrMatrix(payload: string): Promise<QrMatrixDto> {
  if (isTauriRuntime()) {
    return invoke<QrMatrixDto>("generate_qr_matrix_cmd", { payload });
  }
  return { side: 5, modules: Array(25).fill(false) };
}

export async function savePrintDesign(
  design: BoxArtDesign,
  pdfPath?: string | null,
): Promise<SavedPrintDesign> {
  if (isTauriRuntime()) {
    return invoke<SavedPrintDesign>("save_print_design_cmd", {
      design,
      pdfPath: pdfPath ?? null,
    });
  }
  const now = new Date().toISOString();
  return {
    designId: design.designId ?? "preview-design-1",
    gameKey: design.gameKey,
    gameTitle: design.title,
    templateKind: design.template,
    designJson: JSON.stringify(design),
    pdfPath: pdfPath ?? null,
    previewThumbPath: design.coverImagePath ?? null,
    createdAt: now,
    updatedAt: now,
  };
}

export async function listSavedPrintDesigns(): Promise<SavedPrintDesign[]> {
  if (isTauriRuntime()) {
    return invoke<SavedPrintDesign[]>("list_saved_print_designs_cmd");
  }
  return [];
}

export async function deletePrintDesign(designId: string): Promise<boolean> {
  if (isTauriRuntime()) {
    return invoke<boolean>("delete_print_design_cmd", { designId });
  }
  return true;
}

export async function exportBoxArtPdf(request: BoxArtExportRequest): Promise<BoxArtExportResult> {
  if (isTauriRuntime()) {
    return invoke<BoxArtExportResult>("export_box_art_pdf_cmd", { request });
  }
  return {
    designId: request.design.designId ?? "preview-design-1",
    outputPdfPath:
      request.outputPdfPath ??
      `${request.outputDir ?? "Documents/ColdShelf/PrintStudio"}/ColdShelf_001_Preview_Bluray_A4.pdf`,
    template: request.design.template,
    pageWidthMm: 297,
    pageHeightMm: 210,
    bytesWritten: 24_576,
    embeddedCoverImage: Boolean(request.design.coverImagePath),
    embeddedHeroImage: Boolean(request.design.heroImagePath),
    embeddedLogoImage: Boolean(request.design.logoImagePath),
  };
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
  if (isTauriRuntime()) {
    return invoke<GameRichMetadata>("resolve_single_game_metadata_cmd", {
      title,
      store,
      storeAppId,
      installPath: installPath ?? null,
    });
  }
  return {
    gameKey: `${store}:${storeAppId}`,
    title,
    description: null,
    developer: null,
    publisher: null,
    franchise: null,
    releaseYear: null,
    genres: [],
    coverPath: null,
    heroPath: null,
    logoPath: null,
    iconPath: null,
    galleryAssets: [],
    source: "preview",
    matchConfidence: 1,
    userLocked: false,
    schemaVersion: 2,
    updatedAt: new Date().toISOString(),
  };
}

export type { AccountAuthEventPayload, AccountSyncProgress };

export async function previewSyncBack(
  installedDir: string,
  archiveVol1Dir: string,
  liveBuildVersion?: string,
): Promise<SyncBackPlan> {
  if (isTauriRuntime()) {
    return invoke<SyncBackPlan>("preview_sync_back_cmd", {
      installedDir,
      archiveVol1Dir,
      liveBuildVersion: liveBuildVersion ?? null,
    });
  }
  return {
    archiveId: "preview-id",
    gameTitle: "Preview Game",
    installedDir,
    archiveVol1Dir,
    addedFiles: [],
    modifiedFiles: [],
    deletedFiles: [],
    unchangedCount: 0,
    archiveBuildVersion: "1.0",
    liveBuildVersion: liveBuildVersion ?? "1.0",
  };
}

export async function runSyncBack(
  game: GameEntry,
  archiveVol1Dir: string,
  compressionLevel: number,
  parityRedundancyPct?: number,
): Promise<SyncBackResult> {
  if (isTauriRuntime()) {
    return invoke<SyncBackResult>("run_sync_back_cmd", {
      game,
      archiveVol1Dir,
      compressionLevel,
      parityRedundancyPct: parityRedundancyPct ?? null,
    });
  }
  return {
    archiveId: "preview-id",
    archiveVol1Dir,
    addedCount: 0,
    modifiedCount: 0,
    deletedCount: 0,
    newCompressedSizeBytes: 0,
    parityRegenerated: false,
  };
}

export async function scanShelfHealth(volumeDir: string): Promise<ShelfHealthReport> {
  if (isTauriRuntime()) {
    return invoke<ShelfHealthReport>("scan_shelf_health_cmd", { volumeDir });
  }
  return {
    volumeDir,
    status: "no_parity_data",
    redundancyPct: 0,
    totalDataShards: 0,
    totalParityShards: 0,
    damagedDataShards: [],
    damagedParityShards: [],
    damagedFiles: [],
    message: "Preview mode",
  };
}

export async function repairShelfVolume(volumeDir: string): Promise<ShelfRepairReport> {
  if (isTauriRuntime()) {
    return invoke<ShelfRepairReport>("repair_shelf_volume_cmd", { volumeDir });
  }
  return {
    volumeDir,
    repaired: false,
    repairedDataShards: 0,
    repairedParityShards: 0,
    finalStatus: "no_parity_data",
    message: "Preview mode",
  };
}

export async function getCatalogStats(): Promise<CatalogStats> {
  if (isTauriRuntime()) {
    return invoke<CatalogStats>("get_catalog_stats_cmd");
  }
  return {
    archivedCount: 0,
    totalOriginalBytes: 0,
    totalCompressedBytes: 0,
    totalSavedBytes: 0,
    verifiedOrParityCount: 0,
    healthPct: 100,
  };
}

export async function listArchiveExtras(volumeOnePath: string): Promise<ExtraFileEntry[]> {
  if (isTauriRuntime()) {
    return invoke<ExtraFileEntry[]>("list_archive_extras_cmd", { volumeOnePath });
  }
  return [];
}

export async function readArchiveExtraPreview(
  volumeOnePath: string,
  relativePath: string,
): Promise<ExtraPreviewDto> {
  if (isTauriRuntime()) {
    return invoke<ExtraPreviewDto>("read_archive_extra_preview_cmd", {
      volumeOnePath,
      relativePath,
    });
  }
  return {
    relativePath,
    mimeType: "text/plain; charset=utf-8",
    sizeBytes: 0,
    textContent: "",
    dataUrl: null,
  };
}

export async function readLocalImageDataUrl(path: string): Promise<string | null> {
  if (isTauriRuntime()) {
    return invoke<string | null>("read_local_image_data_url_cmd", { path });
  }
  return null;
}

export async function planVaultBundles(
  targetMountPath: string,
  anchorGameKey: string | null,
  compressionLevel: number,
): Promise<VaultBundlePlan> {
  if (isTauriRuntime()) {
    return invoke<VaultBundlePlan>("plan_vault_bundles_cmd", {
      targetMountPath,
      anchorGameKey,
      compressionLevel,
    });
  }
  return {
    targetMountPath,
    targetLabel: "Preview USB",
    availableFreeBytes: 120_000_000_000,
    anchorGameKey,
    scenarios: [],
    allFittingCandidates: [],
  };
}

export async function startVaultArchiveJob(
  request: VaultArchiveJobRequest,
): Promise<{ jobId: string }> {
  if (isTauriRuntime()) {
    return invoke<{ jobId: string }>("start_vault_archive_job", { request });
  }
  return { jobId: "preview-vault-job" };
}

export async function inspectColdShelfVault(path: string): Promise<VaultSummary> {
  if (isTauriRuntime()) {
    return invoke<VaultSummary>("inspect_coldshelf_vault_cmd", { path });
  }
  return {
    vaultId: "preview-vault",
    vaultLabel: "Preview Vault",
    rootPath: path,
    gameCount: 0,
    totalOriginalBytes: 0,
    totalCompressedBytes: 0,
    games: [],
  };
}

export async function getGameMetadata(gameKey: string): Promise<GameRichMetadata | null> {
  if (isTauriRuntime()) {
    return invoke<GameRichMetadata | null>("get_game_metadata_cmd", { gameKey });
  }
  return null;
}

export async function startMetadataEnrichment(forceRefresh = false): Promise<number> {
  if (isTauriRuntime()) {
    return invoke<number>("start_metadata_enrichment_cmd", { forceRefresh });
  }
  return 0;
}

export async function searchMetadataCandidates(
  query: string,
  store?: StoreKind | null,
): Promise<MetadataSearchCandidate[]> {
  if (isTauriRuntime()) {
    return invoke<MetadataSearchCandidate[]>("search_metadata_candidates_cmd", {
      query,
      store: store ?? null,
    });
  }
  return [];
}

export async function applyMetadataMatch(
  gameKey: string,
  candidate: MetadataSearchCandidate,
): Promise<GameRichMetadata> {
  if (isTauriRuntime()) {
    return invoke<GameRichMetadata>("apply_metadata_match_cmd", { gameKey, candidate });
  }
  return {
    gameKey,
    title: candidate.title,
    description: candidate.description,
    developer: candidate.developer,
    publisher: candidate.publisher,
    franchise: null,
    releaseYear: candidate.releaseYear,
    genres: candidate.genres,
    coverPath: null,
    heroPath: null,
    logoPath: null,
    iconPath: null,
    galleryAssets: [],
    source: `user_locked:${candidate.provider}`,
    matchConfidence: candidate.confidence,
    userLocked: true,
    schemaVersion: 2,
    updatedAt: new Date().toISOString(),
  };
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
  if (isTauriRuntime()) {
    return invoke<RestoreTargetSuggestion>("resolve_restore_target_cmd", {
      store,
      originalInstallDir,
      gameTitle,
      requiredBytes: requiredBytes ?? null,
    });
  }
  const folderName = originalInstallDir.split(/[\\/]/).filter(Boolean).pop() || gameTitle || "RestoredGame";
  const root = store === "steam" ? "D:\\SteamLibrary" : `D:\\${store.toUpperCase()}Games`;
  const recommendedDir = store === "steam" ? `${root}\\steamapps\\common\\${folderName}` : `${root}\\${folderName}`;
  return {
    store,
    gameFolderName: folderName,
    recommendedDir,
    candidates: [
      {
        libraryRoot: root,
        suggestedGameDir: recommendedDir,
        source: store === "steam" ? "steam_vdf" : "fixed_drive_scan",
        exists: true,
        freeBytes: 256_000_000_000,
        isRecommended: true,
      },
    ],
    reason: "store_library_found",
  };
}

export async function fetchGameMediaGallery(
  title: string,
  store: StoreKind,
  storeAppId: string,
  installPath?: string | null,
): Promise<MediaAssetOption[]> {
  if (isTauriRuntime()) {
    return invoke<MediaAssetOption[]>("fetch_game_media_gallery_cmd", {
      title,
      store,
      storeAppId,
      installPath: installPath ?? null,
    });
  }
  return [];
}

export async function cacheRemoteMediaAsset(
  gameKey: string,
  url: string,
  slotHint: string,
): Promise<CachedMediaAssetDto> {
  if (isTauriRuntime()) {
    return invoke<CachedMediaAssetDto>("cache_remote_media_asset_cmd", {
      gameKey,
      url,
      slotHint,
    });
  }
  return { localPath: url, dataUrl: url };
}

export async function saveUploadedMediaAsset(
  gameKey: string,
  fileName: string,
  base64Data: string,
): Promise<CachedMediaAssetDto> {
  if (isTauriRuntime()) {
    return invoke<CachedMediaAssetDto>("save_uploaded_media_asset_cmd", {
      gameKey,
      fileName,
      base64Data,
    });
  }
  return { localPath: `uploaded:${fileName}`, dataUrl: base64Data };
}

export async function setGameArtworkSlot(
  gameKey: string,
  slot: "cover" | "hero" | "logo" | "icon",
  localPath: string,
): Promise<GameRichMetadata> {
  if (isTauriRuntime()) {
    return invoke<GameRichMetadata>("set_game_artwork_slot_cmd", {
      gameKey,
      slot,
      localPath,
    });
  }
  return {
    gameKey,
    title: gameKey,
    description: null,
    developer: null,
    publisher: null,
    franchise: null,
    canonicalId: null,
    releaseYear: null,
    genres: [],
    coverPath: slot === "cover" ? localPath : null,
    coverAspect: null,
    coverWidth: null,
    coverHeight: null,
    heroPath: slot === "hero" ? localPath : null,
    logoPath: slot === "logo" ? localPath : null,
    iconPath: slot === "icon" ? localPath : null,
    galleryAssets: [],
    source: "user_custom_artwork",
    matchConfidence: 1,
    userLocked: true,
    schemaVersion: 4,
    updatedAt: new Date().toISOString(),
  };
}

export async function deleteShelfArchive(
  archiveId: string,
  deleteFilesOnStorage: boolean,
): Promise<DeleteShelfArchiveResult> {
  if (isTauriRuntime()) {
    return invoke<DeleteShelfArchiveResult>("delete_shelf_archive_cmd", {
      archiveId,
      deleteFilesOnStorage,
    });
  }
  return {
    archiveId,
    removedFromCatalog: true,
    deletedFromStorage: deleteFilesOnStorage,
    storageWasOffline: false,
    deletedPaths: [],
    updatedVault: false,
  };
}

export async function deleteArchiveFromStorage(
  archivePath: string,
  archiveId?: string | null,
): Promise<DeleteShelfArchiveResult> {
  if (isTauriRuntime()) {
    return invoke<DeleteShelfArchiveResult>("delete_archive_from_storage_cmd", {
      archivePath,
      archiveId: archiveId ?? null,
    });
  }
  return {
    archiveId: archiveId ?? "",
    removedFromCatalog: true,
    deletedFromStorage: true,
    storageWasOffline: false,
    deletedPaths: [archivePath],
    updatedVault: false,
  };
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
