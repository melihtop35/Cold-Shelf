import type {
  ArchiveManifest,
  ShelfArchiveRecord,
  StoreKind,
  UnifiedGameEntry,
  VerifyReport,
} from "../types/ipc";

export type RecoverabilityBadgeTone =
  | "verified"
  | "recorded"
  | "unverified"
  | "unavailable";

export type MetadataCompletenessIssue =
  | "missingTitle"
  | "missingStoreAppId"
  | "missingBuildVersion"
  | "missingInstallDir"
  | "missingManualExecutable"
  | "missingStoreSnapshot"
  | "missingStreamChecksum"
  | "missingRichMetadata"
  | "unconfirmedMetadataMatch";

export type OfflineReportUiState =
  | { state: "loading" }
  | { state: "loaded"; reportedAt: string | null }
  | { state: "error"; message: string };

/** Returns the existing i18n key for post-restore guidance for a store. */
export function getStoreRestoreGuideKey(store: StoreKind): string {
  return store === "steam" || store === "epic" || store === "playstation"
    ? `recoverabilityGuide.${store}`
    : `additionalRestoreGuide.${store}`;
}

/** Returns the i18n key describing launcher/license dependencies for a store. */
export function getStoreDependencyKey(store: StoreKind): string {
  return `recoverability.dependencies.${store}`;
}

/** Returns true when a store normally preserves launcher/registry snapshot metadata. */
export function storeExpectsSnapshot(store: StoreKind): boolean {
  return store !== "manual" && store !== "playstation";
}

function isUnknownOrBlank(value?: string | null): boolean {
  const trimmed = value?.trim() ?? "";
  return trimmed.length === 0 || trimmed.toLowerCase() === "unknown";
}

/** Inspects a full or partial `ArchiveManifest` for missing/incomplete fields. */
export function analyzeArchiveMetadataCompleteness(
  manifest?: Partial<ArchiveManifest> | null,
): MetadataCompletenessIssue[] {
  if (!manifest) return [];
  const issues: MetadataCompletenessIssue[] = [];
  const game = manifest.game;
  if (game !== undefined) {
    if (!game?.title?.trim()) {
      issues.push("missingTitle");
    }
    if (game?.store && game.store !== "manual" && !game.store_app_id?.trim()) {
      issues.push("missingStoreAppId");
    }
    if (isUnknownOrBlank(game?.build_version)) {
      issues.push("missingBuildVersion");
    }
    if (!game?.original_install_dir?.trim()) {
      issues.push("missingInstallDir");
    }
    if (game?.store === "manual" && !game.executable_rel_path?.trim()) {
      issues.push("missingManualExecutable");
    }
    if (
      game?.store &&
      storeExpectsSnapshot(game.store) &&
      (manifest.store_manifest?.snapshot_files?.length ?? 0) === 0
    ) {
      issues.push("missingStoreSnapshot");
    }
  }
  if (manifest.archive !== undefined && !manifest.archive?.stream_blake3?.trim()) {
    issues.push("missingStreamChecksum");
  }
  return issues;
}

/** Inspects a library/shelf game copy and optional selected archive for incomplete/unconfirmed metadata. */
export function analyzeGameMetadataCompleteness(
  game: UnifiedGameEntry,
  selectedArchive?: ShelfArchiveRecord | null,
): MetadataCompletenessIssue[] {
  const issues: MetadataCompletenessIssue[] = [];
  if (game.store !== "manual" && !game.storeAppId?.trim()) {
    issues.push("missingStoreAppId");
  }
  const effectiveVersion = selectedArchive?.buildVersion?.trim()
    ? selectedArchive.buildVersion
    : game.buildVersion;
  if (isUnknownOrBlank(effectiveVersion)) {
    issues.push("missingBuildVersion");
  }
  if (game.store === "manual" && !game.executableRelPath?.trim()) {
    issues.push("missingManualExecutable");
  }
  if (!game.metadata) {
    issues.push("missingRichMetadata");
  } else if (
    !game.metadata.userLocked &&
    game.metadata.matchConfidence != null &&
    game.metadata.matchConfidence < 0.85
  ) {
    issues.push("unconfirmedMetadataMatch");
  }
  return issues;
}

/** Returns consistent tactile hardware badge classes for recoverability status tones. */
export function recoverabilityBadgeClasses(tone: RecoverabilityBadgeTone): string {
  switch (tone) {
    case "verified":
      return "border-emerald-500/40 bg-emerald-500/10 text-emerald-300";
    case "recorded":
      return "border-sky-500/40 bg-sky-500/10 text-sky-200";
    case "unavailable":
      return "border-rose-500/40 bg-rose-500/10 text-rose-300";
    case "unverified":
    default:
      return "border-amber-500/40 bg-amber-500/10 text-amber-200";
  }
}

export interface SessionVerificationRecord {
  report: VerifyReport;
  verifiedAt: string;
}

const sessionVerifications = new Map<string, SessionVerificationRecord>();

function normalizeVerificationPath(path: string): string {
  return path.trim().replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
}

function makeSessionVerificationKey(path: string, archiveId: string): string {
  return `${normalizeVerificationPath(path)}\0${archiveId.trim()}`;
}

/** Records a successful BLAKE3 archive verification for the current app session. */
export function recordSessionVerification(path: string, report: VerifyReport): void {
  if (!path.trim() || !report.archiveId?.trim()) return;
  sessionVerifications.set(makeSessionVerificationKey(path, report.archiveId), {
    report,
    verifiedAt: new Date().toISOString(),
  });
}

/** Looks up whether an archive path + ID pair was already verified in this app session. */
export function getSessionVerification(
  path: string,
  archiveId: string,
): SessionVerificationRecord | null {
  if (!path.trim() || !archiveId.trim()) return null;
  return sessionVerifications.get(makeSessionVerificationKey(path, archiveId)) ?? null;
}

/** Clears cached current-session verification state when verification fails or an archive is deleted. */
export function clearSessionVerification(path: string, archiveId?: string): void {
  const normPath = normalizeVerificationPath(path);
  if (!normPath) return;
  if (archiveId?.trim()) {
    sessionVerifications.delete(makeSessionVerificationKey(path, archiveId));
    return;
  }
  const prefix = `${normPath}\0`;
  for (const key of Array.from(sessionVerifications.keys())) {
    if (key.startsWith(prefix)) {
      sessionVerifications.delete(key);
    }
  }
}

/** Resets all in-memory session verification records (intended for unit tests). */
export function resetSessionVerifications(): void {
  sessionVerifications.clear();
}
