import type { ArchiveJobController } from "../../types/backgroundJobs";
import type { ArchivePlannerCache } from "../../utils/archivePlannerCache";
import {
  type GameEntry,
  type MediaPreset,
  type PackResult,
  type StorageDeviceDto,
  type VaultPackResult,
} from "../../types/ipc";

export interface ArchiveWizardProps {
  games: GameEntry[];
  devices: StorageDeviceDto[];
  archiveFolders?: string[];
  selectedGame: GameEntry | null;
  defaultCompressionLevel: number;
  onRefreshDevices?: () => Promise<StorageDeviceDto[] | void | null> | void;
  onSelectGame: (game: GameEntry | null) => void;
  onBackToLibrary: () => void;
  onArchivedSuccess: () => void;
  jobController?: ArchiveJobController;
  plannerCache?: ArchivePlannerCache;
  plannerCacheVersion?: number;
}

export const PRESET_ORDER: MediaPreset[] = [
  "single_drive",
  "cd_700",
  "dvd5",
  "dvd9",
  "bd25",
  "bd50",
  "custom",
];

export const OPTICAL_PRESET_ORDER: MediaPreset[] = [
  "cd_700",
  "dvd5",
  "dvd9",
  "bd25",
  "bd50",
  "custom",
];

export function joinArchiveSubdir(mountPath: string, title: string): string {
  const slug = title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  const sep = mountPath.includes("\\") ? "\\" : "/";
  const base = mountPath.endsWith(sep) ? mountPath : `${mountPath}${sep}`;
  return `${base}ColdShelf${sep}${slug || "archive"}`;
}

export function joinVaultRoot(mountPath: string, label: string): string {
  const slug = label
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  const sep = mountPath.includes("\\") ? "\\" : "/";
  const base = mountPath.endsWith(sep) ? mountPath : `${mountPath}${sep}`;
  return `${base}ColdShelfVaults${sep}${slug || "vault"}`;
}

export function gameKeyStr(g: GameEntry): string {
  return `${g.store}:${g.storeAppId}`.toLowerCase();
}

export function isPackResult(val: PackResult | VaultPackResult): val is PackResult {
  return "volumeCount" in val;
}
