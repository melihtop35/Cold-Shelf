import type {
  GameEntry,
  JobProgressEvent,
  PackResult,
  RestoreResult,
  VaultPackResult,
  VolumeSwapEvent,
} from "./ipc";

export type BackgroundJobStatus = "running" | "completed" | "error";

export interface BackgroundArchiveJob {
  jobId: string;
  kind: "single" | "vault";
  label: string;
  game: GameEntry | null;
  status: BackgroundJobStatus;
  cancelling: boolean;
  progress: JobProgressEvent | null;
  singleResult: PackResult | null;
  vaultResult: VaultPackResult | null;
  error: string | null;
}

export interface BackgroundRestoreJob {
  jobId: string;
  label: string;
  sourcePath: string;
  status: BackgroundJobStatus;
  cancelling: boolean;
  progress: JobProgressEvent | null;
  swapPrompt: VolumeSwapEvent | null;
  result: RestoreResult | null;
  error: string | null;
}

export interface ArchiveJobController {
  job: BackgroundArchiveJob | null;
  onJobStarted: (info: {
    jobId: string;
    kind: "single" | "vault";
    label: string;
    game: GameEntry | null;
  }) => void;
  onCancelJob: (jobId: string) => void;
  onClearFinished: () => void;
}

export interface RestoreJobController {
  job: BackgroundRestoreJob | null;
  onJobStarted: (info: {
    jobId: string;
    label: string;
    sourcePath: string;
  }) => void;
  onCancelJob: (jobId: string) => void;
  onSwapConfirmed: () => void;
  onClearFinished: () => void;
}
