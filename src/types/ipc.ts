import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type StoreKind = "steam" | "gog" | "epic" | "manual";

export type Platform = "windows" | "linux";

export type MediaPreset =
  | "single_drive"
  | "cd_700"
  | "dvd5"
  | "dvd9"
  | "bd25"
  | "bd50"
  | "custom";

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

export interface AppSettings {
  language: string;
  steamPaths: string[];
  gogPaths: string[];
  epicPaths: string[];
  manualGames: ManualGameSpec[];
  tempDir: string;
  defaultCompressionLevel: number;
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

export interface StorageDeviceDto {
  mountPath: string;
  label: string;
  fileSystem: string;
  isRemovable: boolean;
  freeBytes: number;
  totalBytes: number;
  manifest: ArchiveManifestSummary | null;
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
  manualGames: [],
  tempDir: "/tmp/coldshelf",
  defaultCompressionLevel: 6,
};

const MOCK_GAMES: GameEntry[] = [
  {
    title: "Portal 2 (Preview)",
    store: "steam",
    storeAppId: "620",
    buildVersion: "14289103",
    installPath: "C:\\Steam\\steamapps\\common\\Portal 2",
    installDirName: "Portal 2",
    executableRelPath: "portal2.exe",
    sizeBytes: 12_345_678_901,
    platform: "windows",
  },
  {
    title: "Hollow Knight (Preview)",
    store: "gog",
    storeAppId: "1308320804",
    buildVersion: "1.5.78",
    installPath: "C:\\GOG Games\\Hollow Knight",
    installDirName: "Hollow Knight",
    executableRelPath: "hollow_knight.exe",
    sizeBytes: 7_420_000_000,
    platform: "windows",
  },
  {
    title: "Celeste (Preview)",
    store: "epic",
    storeAppId: "Salt",
    buildVersion: "1.4.0.0",
    installPath: "C:\\Epic Games\\Celeste",
    installDirName: "Celeste",
    executableRelPath: "Celeste.exe",
    sizeBytes: 1_250_000_000,
    platform: "windows",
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

export async function scanInstalledGames(): Promise<GameEntry[]> {
  if (isTauriRuntime()) {
    return invoke<GameEntry[]>("scan_installed_games");
  }
  return MOCK_GAMES;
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
  MOCK_GAMES.push(entry);
  return entry;
}

export async function adviseMedia(
  gamePath: string,
  compressionLevel: number,
): Promise<MediaAdvisorReport> {
  if (isTauriRuntime()) {
    return invoke<MediaAdvisorReport>("advise_media_cmd", {
      gamePath,
      compressionLevel,
    });
  }
  return {
    originalBytes: 7_420_000_000,
    fileCount: 842,
    estimatedCompressedBytes: 4_350_000_000,
    estimatedRatio: 0.586,
    recommendations: [
      {
        preset: "single_drive",
        label: "8 GB USB / MicroSD",
        unitsRequired: 1,
        fitsComfortably: true,
        isOptical: false,
      },
      {
        preset: "dvd5",
        label: "DVD-R / DVD+R (4.7 GB)",
        unitsRequired: 1,
        fitsComfortably: true,
        isOptical: true,
      },
      {
        preset: "bd25",
        label: "BD-R (25 GB)",
        unitsRequired: 1,
        fitsComfortably: true,
        isOptical: true,
      },
    ],
  };
}

export async function listStorageDevices(): Promise<StorageDeviceDto[]> {
  if (isTauriRuntime()) {
    return invoke<StorageDeviceDto[]>("list_storage_devices");
  }
  return [
    {
      mountPath: "E:\\",
      label: "COLDSHELF_USB (Preview)",
      fileSystem: "exFAT",
      isRemovable: true,
      freeBytes: 48_000_000_000,
      totalBytes: 64_000_000_000,
      manifest: {
        archiveId: "f47ac10b-58cc-4372-a567-0e02b2c3d479",
        gameTitle: "Portal 2",
        store: "steam",
        buildVersion: "14289103",
        volumeIndex: 1,
        totalVolumes: 1,
        originalSizeBytes: 12_345_678_901,
        compressedSizeBytes: 7_516_192_768,
      },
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
      title: "Portal 2 (Preview)",
      store: "steam",
      store_app_id: "620",
      build_version: "14289103",
      executable_rel_path: "portal2.exe",
      original_install_dir: "Portal 2",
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
    gameTitle: "Portal 2 (Preview)",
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

export async function subscribeEvent<T>(
  eventName: string,
  handler: (payload: T) => void,
): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen<T>(eventName, (event) => handler(event.payload));
  }
  return () => {};
}
