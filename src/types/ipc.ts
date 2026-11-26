import { invoke } from "@tauri-apps/api/core";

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

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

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
