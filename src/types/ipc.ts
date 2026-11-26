import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type StoreKind = "steam" | "gog" | "epic" | "amazon" | "manual";

export type Platform = "windows" | "linux";

export type MediaPreset =
  | "single_drive"
  | "cd_700"
  | "dvd5"
  | "dvd9"
  | "bd25"
  | "bd50"
  | "custom";

export type StorageBusType =
  | "usb"
  | "sd"
  | "mmc"
  | "fire_wire1394"
  | "nvme"
  | "sata"
  | "ata"
  | "scsi"
  | "sas"
  | "raid"
  | "virtual"
  | "file_backed_virtual"
  | "spaces"
  | "unknown";

export type StorageEligibility =
  | "eligible_removable"
  | "blocked_internal_fixed"
  | "blocked_optical_read_only"
  | "blocked_network_or_virtual"
  | "filtered_system_boot_or_small";

export interface AppInfo {
  name: string;
  version: string;
  coreVersion: string;
  specVersion: string;
  platform: Platform;
}

export interface ManualGameSpec {
  title: string;
  installPath: string;
  executableRelPath?: string;
  versionTag?: string;
}

export interface LinkedAccountInfo {
  store: StoreKind;
  linked: boolean;
  accountLabel: string | null;
  lastSyncedAt: string | null;
  ownedCount: number;
}

export interface OAuthConfigUrls {
  gogAuthUrl: string;
  epicAuthUrl: string;
}

export interface AppSettings {
  language: string;
  steamPaths: string[];
  gogPaths: string[];
  epicPaths: string[];
  amazonPaths: string[];
  manualGames: ManualGameSpec[];
  tempDir: string;
  defaultCompressionLevel: number;
  linkedAccounts: LinkedAccountInfo[];
  dynamicAmbientLighting: boolean;
  uiSoundEffects: boolean;
}

export interface ExtraFileEntry {
  relativePath: string;
  fileName: string;
  sizeBytes: number;
  mimeType: string;
  blake3: string;
}

export interface ExtraPreviewDto {
  relativePath: string;
  mimeType: string;
  sizeBytes: number;
  textContent: string | null;
  dataUrl: string | null;
}

export interface CatalogStats {
  archivedCount: number;
  totalOriginalBytes: number;
  totalCompressedBytes: number;
  totalSavedBytes: number;
  verifiedOrParityCount: number;
  healthPct: number;
}

export interface GameEntry {
  title: string;
  store: StoreKind;
  storeAppId: string;
  buildVersion: string;
  installPath: string;
  installDirName: string;
  executableRelPath?: string;
  sizeBytes: number;
  platform: Platform;
}

export interface ShelfArchiveRecord {
  archiveId: string;
  store: StoreKind;
  storeAppId: string;
  title: string;
  buildVersion: string;
  mediaLabel: string;
  shelfId: string | null;
  volumeCount: number;
  originalSizeBytes: number;
  compressedSizeBytes: number;
  archivePath: string;
  archivedAt: string;
  vaultId?: string | null;
  vaultLabel?: string | null;
}

export interface GameLibraryStatus {
  installed: boolean;
  archivedOnShelf: boolean;
  ownedCloudOnly: boolean;
}

export interface GameRichMetadata {
  gameKey: string;
  title: string;
  description: string | null;
  developer: string | null;
  publisher: string | null;
  franchise?: string | null;
  releaseYear: string | null;
  genres: string[];
  coverPath: string | null;
  heroPath: string | null;
  logoPath: string | null;
  iconPath: string | null;
  source: string;
  updatedAt: string;
}

export interface MetadataUpdatedPayload {
  gameKey: string;
  metadata: GameRichMetadata;
  completed: number;
  total: number;
}

export interface UnifiedGameEntry {
  title: string;
  store: StoreKind;
  storeAppId: string;
  buildVersion: string;
  installPath: string | null;
  installDirName: string | null;
  executableRelPath: string | null;
  sizeBytes: number;
  platform: Platform;
  status: GameLibraryStatus;
  shelfArchives: ShelfArchiveRecord[];
  installedGame: GameEntry | null;
  metadata?: GameRichMetadata | null;
}

export interface MediaRecommendation {
  preset: MediaPreset;
  label: string;
  unitsRequired: number;
  fitsComfortably: boolean;
  isOptical: boolean;
}

export interface MediaAdvisorReport {
  originalBytes: number;
  fileCount: number;
  estimatedCompressedBytes: number;
  estimatedRatio: number;
  recommendations: MediaRecommendation[];
}

export interface ArchiveManifestSummary {
  archiveId: string;
  gameTitle: string;
  store: string;
  buildVersion: string;
  volumeIndex: number;
  totalVolumes: number;
  originalSizeBytes: number;
  compressedSizeBytes: number;
}

export interface VaultGameSummary {
  archiveId: string;
  title: string;
  store: StoreKind;
  storeAppId: string;
  buildVersion: string;
  relDir: string;
  fullPath: string;
  originalSizeBytes: number;
  compressedSizeBytes: number;
  archivedAt: string;
}

export interface VaultSummary {
  vaultId: string;
  vaultLabel: string;
  rootPath: string;
  gameCount: number;
  totalOriginalBytes: number;
  totalCompressedBytes: number;
  games: VaultGameSummary[];
}

export type BundleScenarioKind = "franchise" | "best_fit" | "max_count" | "same_store";

export interface PlannedGameItem {
  game: GameEntry;
  estimatedBytes: number;
  isAnchor: boolean;
  affinityTag: string | null;
}

export interface BundleScenario {
  id: string;
  kind: BundleScenarioKind;
  reasonBadge: string;
  title: string;
  description: string;
  suggestedVaultLabel: string;
  games: PlannedGameItem[];
  totalEstimatedBytes: number;
  remainingFreeBytes: number;
  utilizationPct: number;
}

export interface VaultBundlePlan {
  targetMountPath: string;
  targetLabel: string;
  availableFreeBytes: number;
  anchorGameKey: string | null;
  scenarios: BundleScenario[];
  allFittingCandidates: PlannedGameItem[];
}

export interface VaultArchiveJobRequest {
  vaultRoot: string;
  vaultLabel: string;
  games: GameEntry[];
  compressionLevel: number;
  parityRedundancyPct?: number;
}

export interface VaultPackResult {
  vaultId: string;
  vaultLabel: string;
  vaultRoot: string;
  packedGames: VaultGameSummary[];
  totalOriginalBytes: number;
  totalCompressedBytes: number;
  totalGamesInVault: number;
}

export interface StorageDeviceDto {
  mountPath: string;
  label: string;
  fileSystem: string;
  busType: StorageBusType;
  osDriveType: string;
  isRemovableMedia: boolean;
  partitionClass: string;
  freeBytes: number;
  totalBytes: number;
  eligibility: StorageEligibility;
  eligibilityReason: string;
  manifest: ArchiveManifestSummary | null;
  vault: VaultSummary | null;
}

export interface DeviceCandidateEvaluation {
  volume: StorageDeviceDto;
  fitsSingleMedium: boolean;
  isRecommendedBestFit: boolean;
  remainingAfterArchiveBytes: number | null;
}

export interface BestFitRecommendation {
  advisor: MediaAdvisorReport;
  requiredBytesWithMargin: number;
  recommendedMountPath: string | null;
  recommendedLabel: string | null;
  fallbackReason: string | null;
  candidates: DeviceCandidateEvaluation[];
}

export interface ArchiveManifest {
  spec_version: string;
  archive_id: string;
  created_at: string;
  created_by: string;
  game: {
    title: string;
    store: StoreKind;
    store_app_id: string;
    build_version: string;
    executable_rel_path?: string;
    original_install_dir: string;
    platform: Platform;
  };
  archive: {
    original_size_bytes: number;
    compressed_size_bytes: number;
    file_count: number;
    compression_algo: string;
    compression_level: number;
    checksum_algo: string;
    stream_blake3: string;
    read_only: boolean;
  };
  volume: {
    index: number;
    total: number;
    media_preset: MediaPreset;
    chunks: Array<{ path: string; size_bytes: number; blake3: string }>;
  };
}

export interface VerifyReport {
  archiveId: string;
  gameTitle: string;
  volumeCount: number;
  verifiedChunks: number;
  verifiedFiles: number;
  streamBlake3Valid: boolean;
}

export interface RestorePostAction {
  message: string;
  launchUri: string | null;
}

export interface RestoreResult {
  archiveId: string;
  gameTitle: string;
  destinationDir: string;
  restoredFiles: number;
  postAction: RestorePostAction | null;
}

export interface PackResult {
  archiveId: string;
  outputPaths: string[];
  volumeCount: number;
  originalSizeBytes: number;
  compressedSizeBytes: number;
  fileCount: number;
  streamBlake3: string;
  manifest: ArchiveManifest;
}

export interface JobProgressEvent {
  jobId: string;
  phase: string;
  currentFile: string;
  bytesProcessed: number;
  totalBytes: number;
  bytesPerSec: number;
  etaSeconds: number | null;
  currentVolume: number;
  totalVolumes: number;
}

export interface VolumeSwapEvent {
  jobId: string;
  archiveId: string;
  gameTitle: string;
  expectedVolumeIndex: number;
  totalVolumes: number;
}

export interface ArchiveJobRequest {
  game: GameEntry;
  outputDir: string;
  mediaPreset: MediaPreset;
  customVolumeBytes?: number;
  compressionLevel: number;
  emitIso: boolean;
  parityRedundancyPct?: number;
  extraFiles?: string[];
}

export type CaseTemplate =
  | "ps4_ps5_bluray"
  | "standard_dvd"
  | "cd_jewel"
  | "media_sticker_sheet";

export interface ArtworkBundle {
  gameTitle: string;
  source: string;
  coverPath: string | null;
  gridPath: string | null;
  heroPath: string | null;
  logoPath: string | null;
  notes: string[];
}

export interface PrintCaseRequest {
  template: CaseTemplate;
  title: string;
  store: string;
  buildVersion: string;
  archiveId?: string | null;
  volumeIndex: number;
  totalVolumes: number;
  coverImagePath?: string | null;
  outputPdfPath: string;
}

export interface PrintCaseResult {
  outputPdfPath: string;
  template: CaseTemplate;
  pageWidthMm: number;
  pageHeightMm: number;
  bytesWritten: number;
  embeddedCoverImage: boolean;
}

export interface SyncBackPlan {
  archiveId: string;
  gameTitle: string;
  installedDir: string;
  archiveVol1Dir: string;
  addedFiles: string[];
  modifiedFiles: string[];
  deletedFiles: string[];
  unchangedCount: number;
  archiveBuildVersion: string;
  liveBuildVersion: string;
}

export interface SyncBackResult {
  archiveId: string;
  archiveVol1Dir: string;
  addedCount: number;
  modifiedCount: number;
  deletedCount: number;
  newCompressedSizeBytes: number;
  parityRegenerated: boolean;
}

export type ShelfHealthStatus =
  | "healthy"
  | "damaged_repairable"
  | "damaged_unrepairable"
  | "no_parity_data";

export interface ShelfHealthReport {
  volumeDir: string;
  status: ShelfHealthStatus;
  redundancyPct: number;
  totalDataShards: number;
  totalParityShards: number;
  damagedDataShards: number[];
  damagedParityShards: number[];
  damagedFiles: string[];
  message: string;
}

export interface ShelfRepairReport {
  volumeDir: string;
  repaired: boolean;
  repairedDataShards: number;
  repairedParityShards: number;
  finalStatus: ShelfHealthStatus;
  message: string;
}

export interface RestoreJobRequest {
  volumeOnePath: string;
  destinationDir: string;
  verifyExtractedFiles: boolean;
  registerWithStore: boolean;
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KiB", "MiB", "GiB", "TiB"];
  const exp = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  const val = bytes / Math.pow(1024, exp);
  return `${val >= 100 || exp === 0 ? val.toFixed(0) : val.toFixed(2)} ${units[exp]}`;
}

let mockSettings: AppSettings = {
  language: "en",
  steamPaths: [],
  gogPaths: [],
  epicPaths: [],
  amazonPaths: [],
  manualGames: [],
  tempDir: "/tmp/coldshelf",
  defaultCompressionLevel: 6,
  linkedAccounts: [],
  dynamicAmbientLighting: true,
  uiSoundEffects: true,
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
      source: "preview",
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

export async function getUnifiedLibrary(): Promise<UnifiedGameEntry[]> {
  if (isTauriRuntime()) {
    return invoke<UnifiedGameEntry[]>("get_unified_library");
  }
  return MOCK_UNIFIED_GAMES;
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

export async function syncAmazonLibrary(): Promise<LinkedAccountInfo> {
  if (isTauriRuntime()) {
    return invoke<LinkedAccountInfo>("sync_amazon_library");
  }
  return {
    store: "amazon",
    linked: true,
    accountLabel: "Local Amazon SQLite",
    lastSyncedAt: new Date().toISOString(),
    ownedCount: 1,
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

export async function subscribeEvent<T>(
  eventName: string,
  handler: (payload: T) => void,
): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen<T>(eventName, (event) => handler(event.payload));
  }
  return () => {};
}
