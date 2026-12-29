import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppInfo,
  AppSettings,
  ApplicationRestoreResult,
  BackupPreview,
  BackupRecoveryRehearsal,
  ArchiveJobRequest,
  ArchiveCopySearchResult,
  ArchiveManifest,
  ArtworkBundle,
  ArtworkSlot,
  BestFitRecommendation,
  BoxArtDesign,
  BoxArtExportRequest,
  BoxArtExportResult,
  BoxArtPalette,
  BoxArtScene,
  CachedMediaAssetDto,
  CatalogStats,
  ClearMetadataCacheResult,
  CsboxExportResult,
  DeleteShelfArchiveResult,
  EmulatorGameLaunchOverride,
  EmulatorPreset,
  EmulatorProfile,
  EmulatorProfileScanPreview,
  ExtraFileEntry,
  ExtraPreviewDto,
  GameActionLaunchResult,
  GameEntry,
  GameLaunchAction,
  GameRestorePreview,
  GamepadStatePayload,
  GameRichMetadata,
  GroupedGameEntry,
  ImportedDesignResult,
  JobStartedDto,
  LaunchRestoreIntent,
  LinkedAccountInfo,
  LocalActivitySnapshot,
  LocalActivityTrackingConfig,
  LocalActivityTrackingStatus,
  ManualGameSpec,
  MediaAssetKind,
  MediaAssetOption,
  MetadataSearchCandidate,
  OAuthConfigUrls,
  PeriodicVerificationStatus,
  PersonalGameCopy,
  PersonalGameData,
  PersonalGamePatch,
  PersonalGameRevision,
  PhysicalSpecsCatalog,
  PrintableCase,
  PrintCaseRequest,
  PrintCaseResult,
  QrMatrixDto,
  ResolvedEmulatorLaunch,
  ResolvedGameLaunchAction,
  RestoreJobRequest,
  RestoreOperation,
  RestoreRecoveryOutcome,
  RememberedArchiveLocation,
  RestoreTargetSuggestion,
  RetentionPreview,
  SavedPrintDesign,
  ScheduledBackupRetentionPolicy,
  ScheduledBackupStatus,
  SaveDiscoveryReport,
  SaveDatabaseStatus,
  SaveBackupVersionSummary,
  SaveSetSummary,
  SaveRestorePreview,
  SaveRestoreResult,
  SceneBuildOptions,
  ShareCodeExportResult,
  ShelfHealthReport,
  ShelfRepairReport,
  StagedExtraItemDto,
  StlExportRequest,
  StlExportResult,
  StorageDeviceDto,
  StoreHandoff,
  StoreKind,
  StoreGameActivity,
  StudioSnapshotResult,
  SyncBackPlan,
  SyncBackResult,
  ThemeImportPreview,
  ThemePackageImportPreview,
  ThemePackageRuntimePayload,
  ThemeTokens,
  UnifiedGameEntry,
  VaultArchiveJobRequest,
  VaultBundlePlan,
  VaultSummary,
  VerifiedSaveLocation,
  VolumeDiscoveryReport,
  VerifyReport,
} from "./generated/ipc-types";

export { PHYSICAL_SPECS } from "./generated/ipc-types";
export type * from "./generated/ipc-types";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export class IpcBridgeUnavailableError extends Error {
  readonly command: string;

  constructor(command: string) {
    super(`ColdShelf native IPC bridge unavailable for command '${command}'.`);
    this.name = "IpcBridgeUnavailableError";
    this.command = command;
  }
}

async function invokeOrDevMock<T>(
  command: string,
  args: Record<string, unknown> | undefined,
  devFallback: (mock: typeof import("../test/ipcMocks").mockIpc) => T | Promise<T>,
): Promise<T> {
  if (isTauriRuntime()) {
    return invoke<T>(command, args);
  }
  if (import.meta.env.DEV || import.meta.env.MODE === "test") {
    const { mockIpc } = await import("../test/ipcMocks");
    return devFallback(mockIpc);
  }
  throw new IpcBridgeUnavailableError(command);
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
  TASK_PROGRESS: "coldshelf://task-progress",
  CONFIRM_QUIT_ACTIVE_JOB: "coldshelf://confirm-quit-active-job",
  GAMEPAD_STATE: "coldshelf://gamepad-state",
  GAMEPAD_ACTION: "coldshelf://gamepad-action",
  GAMEPAD_SCROLL: "coldshelf://gamepad-scroll",
  LOCAL_ACTIVITY_UPDATED: "coldshelf://local-activity-updated",
  LOCAL_ACTIVITY_STATUS: "coldshelf://local-activity-status",
  INSTALLED_SCAN_PARTIAL: "coldshelf://installed-scan-partial",
  SCHEDULED_BACKUP_STATUS: "coldshelf://scheduled-backup-status",
  PERIODIC_VERIFICATION_STATUS: "coldshelf://periodic-verification-status",
  RESTORE_OPERATIONS_CHANGED: "coldshelf://restore-operations-changed",
} as const;

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

export async function getSteamGameActivity(appId: string, language: string): Promise<StoreGameActivity> {
  return invokeOrDevMock("get_steam_game_activity_cmd", { appId, language }, () => {
    throw new Error("Steam activity requires the desktop application.");
  });
}

export async function getLocalActivity(): Promise<LocalActivitySnapshot> {
  return invokeOrDevMock("get_local_activity_cmd", undefined, () => ({ games: {}, error: null }));
}

export async function getActivityExecutable(gameKey: string): Promise<[string | null, string | null]> {
  return invokeOrDevMock("get_activity_executable_cmd", { gameKey }, () => [null, null]);
}

export async function pickActivityExecutable(gameKey: string): Promise<string | null> {
  return invokeOrDevMock("pick_activity_executable_cmd", { gameKey }, () => {
    throw new Error("Choosing an executable requires the desktop application.");
  });
}

export async function clearActivityExecutable(gameKey: string): Promise<void> {
  return invokeOrDevMock("clear_activity_executable_cmd", { gameKey }, () => {
    throw new Error("Changing the executable requires the desktop application.");
  });
}

export async function getAutostart(): Promise<boolean> {
  return invokeOrDevMock("get_autostart_cmd", undefined, () => false);
}

export async function setAutostart(enabled: boolean): Promise<boolean> {
  return invokeOrDevMock("set_autostart_cmd", { enabled }, () => {
    throw new Error("Automatic startup requires the desktop application.");
  });
}

export async function pickApplicationBackup(save: boolean): Promise<string | null> {
  return invokeOrDevMock("pick_application_backup_cmd", { save }, () => null);
}

export async function createApplicationBackup(path: string): Promise<void> {
  return invokeOrDevMock("create_application_backup_cmd", { path }, () => {
    throw new Error("Application backup requires the desktop application.");
  });
}

export async function inspectApplicationBackup(path: string): Promise<BackupPreview> {
  return invokeOrDevMock("inspect_application_backup_cmd", { path }, () => {
    throw new Error("Application backup requires the desktop application.");
  });
}

export async function rehearseApplicationBackup(
  path: string,
  outputDir?: string | null,
): Promise<BackupRecoveryRehearsal> {
  return invokeOrDevMock("rehearse_application_backup_cmd", { path, outputDir: outputDir ?? null }, () => {
    throw new Error("Application backup rehearsal requires the desktop application.");
  });
}

export async function scheduleApplicationRestore(path: string, expectedHash: string): Promise<BackupPreview> {
  return invokeOrDevMock("schedule_application_restore_cmd", { path, expectedHash }, () => {
    throw new Error("Application restore requires the desktop application.");
  });
}

export async function scheduledApplicationRestore(): Promise<boolean> {
  return invokeOrDevMock("scheduled_application_restore_cmd", undefined, () => false);
}

export async function cancelScheduledApplicationRestore(): Promise<void> {
  return invokeOrDevMock("cancel_scheduled_application_restore_cmd", undefined, () => {
    throw new Error("Application restore requires the desktop application.");
  });
}

export async function applicationRestoreResult(): Promise<ApplicationRestoreResult | null> {
  return invokeOrDevMock("application_restore_result_cmd", undefined, () => null);
}

export async function clearApplicationRestoreResult(): Promise<void> {
  return invokeOrDevMock("clear_application_restore_result_cmd", undefined, () => {
    throw new Error("Application restore requires the desktop application.");
  });
}

export async function getScheduledBackupStatus(): Promise<ScheduledBackupStatus> {
  return invokeOrDevMock("scheduled_backup_status_cmd", undefined, () => ({
    lastPath: null,
    lastPathExists: false,
    lastAt: null,
    lastAttemptAt: null,
    nextDueAt: null,
    freeBytes: null,
    estimatedBackupBytes: null,
    lowSpaceWarning: false,
    insufficientSpace: false,
    backupCount: 0,
    backupsTotalBytes: 0,
    lastPrunedCount: 0,
    lastPrunedAt: null,
    retentionWarning: null,
    availableBackups: [],
    error: null,
  }));
}

export async function previewScheduledBackupRetention(
  policy: ScheduledBackupRetentionPolicy,
): Promise<RetentionPreview> {
  return invokeOrDevMock("preview_scheduled_backup_retention_cmd", { policy }, () => ({
    totalScheduledBackups: 0,
    eligibleForDeletionCount: 0,
    retainedCount: 0,
    reclaimableBytes: 0,
  }));
}

export async function getPeriodicVerificationStatus(): Promise<PeriodicVerificationStatus> {
  return invokeOrDevMock("get_periodic_verification_status_cmd", undefined, () => ({
    enabled: false,
    running: false,
    intervalDays: 30,
    maxArchivesPerRun: 3,
    includeParityScan: false,
    lastRunAt: null,
    lastAttemptAt: null,
    nextDueAt: null,
    deferredReason: null,
    checkedCount: 0,
    healthyCount: 0,
    verifiedNoParityCount: 0,
    unavailableCount: 0,
    missingVolumesCount: 0,
    repairableCount: 0,
    unrepairableCount: 0,
    failedCount: 0,
    deferredCount: 0,
    entries: [],
    error: null,
  }));
}

export async function runPeriodicVerificationNow(): Promise<PeriodicVerificationStatus> {
  return invokeOrDevMock("run_periodic_verification_now_cmd", undefined, () => {
    throw new Error("Periodic verification requires the desktop application.");
  });
}

export async function listRestoreOperations(): Promise<RestoreOperation[]> {
  return invokeOrDevMock("list_restore_operations_cmd", undefined, () => []);
}

export async function acknowledgeRestoreOperation(id: string): Promise<void> {
  return invokeOrDevMock("acknowledge_restore_operation_cmd", { id }, () => {
    throw new Error("Restore operation acknowledgement requires the desktop application.");
  });
}

export async function rollbackRestoreOperation(id: string): Promise<RestoreRecoveryOutcome> {
  return invokeOrDevMock("rollback_restore_operation_cmd", { id }, () => {
    throw new Error("Restore rollback requires the desktop application.");
  });
}

export async function resumeRestoreOperation(id: string): Promise<RestoreRecoveryOutcome> {
  return invokeOrDevMock("resume_restore_operation_cmd", { id }, () => {
    throw new Error("Restore resume requires the desktop application.");
  });
}

export async function getOfflinePlayAttestation(path: string, archiveId: string): Promise<string | null> {
  return invokeOrDevMock("get_offline_play_attestation_cmd", { path, archiveId }, () => null);
}

export async function setOfflinePlayAttestation(path: string, archiveId: string, reported: boolean): Promise<string | null> {
  return invokeOrDevMock("set_offline_play_attestation_cmd", { path, archiveId, reported }, () => {
    throw new Error("Offline play reports require the desktop application.");
  });
}

export async function listRememberedArchiveLocations(archiveId: string): Promise<RememberedArchiveLocation[]> {
  return invokeOrDevMock("list_remembered_archive_locations_cmd", { archiveId }, () => []);
}

export async function rememberArchiveLocation(path: string, archiveId: string): Promise<void> {
  return invokeOrDevMock("remember_archive_location_cmd", { path, archiveId }, () => {
    throw new Error("Remembering archive locations requires the desktop application.");
  });
}

export async function forgetArchiveLocation(path: string, archiveId: string): Promise<void> {
  return invokeOrDevMock("forget_archive_location_cmd", { path, archiveId }, () => {
    throw new Error("Forgetting archive locations requires the desktop application.");
  });
}

export async function reconcilePersonalGameGroup(keys: string[]): Promise<PersonalGameCopy[]> {
  return invokeOrDevMock("reconcile_personal_game_group_cmd", { keys }, (mock) =>
    mock.reconcilePersonalGameGroup(keys),
  );
}

export async function savePersonalGameGroup(expected: PersonalGameCopy[], data: PersonalGameData): Promise<void> {
  return invokeOrDevMock("save_personal_game_group_cmd", { expected, data }, (mock) =>
    mock.savePersonalGameGroup(expected, data),
  );
}

export async function getPersonalGameHistory(keys: string[]): Promise<PersonalGameRevision[]> {
  return invokeOrDevMock("personal_game_history_cmd", { keys }, (mock) =>
    mock.personalGameHistory(keys),
  );
}

export async function patchPersonalGameGroups(groups: PersonalGameCopy[][], patch: PersonalGamePatch): Promise<PersonalGameCopy[]> {
  return invokeOrDevMock("patch_personal_game_groups_cmd", { groups, patch }, (mock) =>
    mock.patchPersonalGameGroups(groups, patch),
  );
}

export async function getStoreGameActivity(store: "xbox" | "playstation" | "epic" | "gog" | "ea" | "ubisoft", appId: string, language: string): Promise<StoreGameActivity> {
  return invokeOrDevMock("get_store_game_activity_cmd", { store, appId, language }, () => {
    throw new Error("Store activity requires the desktop application.");
  });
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
  return invokeOrDevMock("get_app_info", undefined, (m) => m.getAppInfo());
}

export async function getSettings(): Promise<AppSettings> {
  return invokeOrDevMock("get_settings", undefined, (m) => m.getSettingsAsync());
}

export async function saveSettings(settings: AppSettings): Promise<AppSettings> {
  return invokeOrDevMock("save_settings", { settings }, (m) => m.saveSettings(settings));
}

/** Opens a JSON picker and returns a validated, unsaved theme import preview. */
export async function pickThemeImport(): Promise<ThemeImportPreview | null> {
  return invokeOrDevMock("pick_theme_import_cmd", undefined, () => {
    throw new Error("Importing a theme requires the desktop application.");
  });
}

/** Validates tokens and writes a `.coldshelf-theme.json` file chosen by the user. */
export async function exportTheme(
  name: string,
  author: string | null,
  tokens: ThemeTokens,
): Promise<string | null> {
  return invokeOrDevMock("export_theme_cmd", { name, author, tokens }, () => {
    throw new Error("Exporting a theme requires the desktop application.");
  });
}

/** Opens a `.cstheme` v2 picker and returns a validated, not-yet-installed preview. */
export async function pickThemePackageImport(): Promise<ThemePackageImportPreview | null> {
  return invokeOrDevMock("pick_theme_package_import_cmd", undefined, () => {
    throw new Error("Importing a theme package requires the desktop application.");
  });
}

/** Re-validates, extracts atomically, and installs a `.cstheme` v2 package. */
export async function installThemePackage(
  sourcePath: string,
  enableCodeThemes: boolean,
  trustSignerKey: boolean,
  signerLabel: string | null,
  target: "desktop" | "console",
): Promise<AppSettings> {
  return invokeOrDevMock(
    "install_theme_package_cmd",
    {
      sourcePath,
      enableCodeThemes,
      trustSignerKey,
      signerLabel,
      target,
    },
    () => {
      throw new Error("Installing a theme package requires the desktop application.");
    },
  );
}

/** Removes a custom theme package from settings and deletes its installed directory. */
export async function uninstallThemePackage(themeId: string): Promise<AppSettings> {
  return invokeOrDevMock("uninstall_theme_package_cmd", { themeId }, () => {
    throw new Error("Uninstalling a theme package requires the desktop application.");
  });
}

/** Loads and re-verifies the runtime payload for an installed `.cstheme` v2 package. */
export async function loadThemePackageRuntime(
  themeId: string,
): Promise<ThemePackageRuntimePayload | null> {
  return invokeOrDevMock("load_theme_package_runtime_cmd", { themeId }, (m) =>
    m.loadThemePackageRuntime(themeId),
  );
}

/** Scaffolds a ready-to-pack `.cstheme` v2 SDK starter project into a chosen folder. */
export async function exportThemeSdkStarter(
  name?: string,
  author?: string | null,
  withComponent = true,
): Promise<string | null> {
  return invokeOrDevMock(
    "export_theme_sdk_starter_cmd",
    { name: name ?? null, author: author ?? null, withComponent },
    () => {
      throw new Error("Creating an SDK starter requires the desktop application.");
    },
  );
}

/** Removes a pinned Ed25519 publisher signing key from settings. */
export async function removeTrustedThemeKey(keyId: string): Promise<AppSettings> {
  return invokeOrDevMock("remove_trusted_theme_key_cmd", { keyId }, () => {
    throw new Error("Managing trusted theme keys requires the desktop application.");
  });
}

export async function getUnifiedLibrary(): Promise<UnifiedGameEntry[]> {
  return invokeOrDevMock("get_unified_library", undefined, (m) => m.getUnifiedLibrary());
}

export async function getCachedGroupedLibrary(): Promise<GroupedGameEntry[]> {
  return invokeOrDevMock("get_cached_grouped_library_cmd", undefined, (m) =>
    m.getGroupedLibrary(),
  );
}

export async function getGroupedLibrary(forceRefresh = false): Promise<GroupedGameEntry[]> {
  return invokeOrDevMock(
    "get_grouped_library_cmd",
    forceRefresh ? { forceRefresh: true } : undefined,
    (m) => m.getGroupedLibrary(),
  );
}

export async function setWindowVisibility(visible: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await invoke<void>("set_window_visibility_cmd", { visible });
  } catch {
    // Non-critical visibility hint
  }
}

export async function setWindowFullscreen(fullscreen: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await invoke<void>("set_window_fullscreen_cmd", { fullscreen });
  } catch {
    // Non-critical window fullscreen hint
  }
}

export async function triggerGamepadRumble(
  weak: number,
  strong: number,
  durationMs: number,
): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  try {
    return await invoke<boolean>("trigger_gamepad_rumble_cmd", {
      weak,
      strong,
      durationMs,
    });
  } catch {
    return false;
  }
}

export async function unmergeDuplicateCopy(gameKey: string): Promise<string[]> {
  return invokeOrDevMock("unmerge_duplicate_copy_cmd", { gameKey }, (m) =>
    m.unmergeDuplicateCopy(gameKey),
  );
}

export async function resetDedupExclusions(): Promise<number> {
  return invokeOrDevMock("reset_dedup_exclusions_cmd", undefined, (m) =>
    m.resetDedupExclusions(),
  );
}

export async function listDedupExclusions(): Promise<string[]> {
  return invokeOrDevMock("list_dedup_exclusions_cmd", undefined, (m) =>
    m.listDedupExclusions(),
  );
}

export async function addManualGame(spec: ManualGameSpec): Promise<GameEntry> {
  return invokeOrDevMock("add_manual_game", { spec }, (m) => m.addManualGame(spec));
}

export async function recommendBestFit(
  gamePath: string,
  compressionLevel: number,
): Promise<BestFitRecommendation> {
  return invokeOrDevMock(
    "recommend_best_fit_cmd",
    { gamePath, compressionLevel },
    (m) => m.recommendBestFit(),
  );
}

export async function listStorageDevices(): Promise<StorageDeviceDto[]> {
  return invokeOrDevMock("list_storage_devices", undefined, (m) => m.listStorageDevices());
}

export async function inspectArchiveFolder(path: string): Promise<StorageDeviceDto> {
  return invokeOrDevMock("inspect_archive_folder_cmd", { path }, (m) => {
    const volume = m.listStorageDevices()[0];
    if (!volume) throw new Error("No storage device available");
    return { ...volume, mountPath: path };
  });
}

export async function archiveAvailable(path: string): Promise<boolean> {
  return invokeOrDevMock("archive_available_cmd", { path }, () => true);
}

export async function inspectColdShelfMedia(path: string): Promise<ArchiveManifest> {
  return invokeOrDevMock("inspect_coldshelf_media", { path }, (m) => m.inspectColdShelfMedia());
}

export async function verifyArchive(path: string): Promise<VerifyReport> {
  return invokeOrDevMock("verify_archive_cmd", { path }, (m) => m.verifyArchive());
}

export async function lastArchiveVerification(path: string, archiveId: string): Promise<string | null> {
  return invokeOrDevMock("last_archive_verification_cmd", { path, archiveId }, () => null);
}

export async function findArchiveCopies(archiveId: string): Promise<ArchiveCopySearchResult> {
  return invokeOrDevMock("find_archive_copies_cmd", { archiveId }, () => ({
    copies: [],
    errors: [],
    summary: {
      totalCopies: 0,
      distinctMountedVolumes: 0,
      removableDeviceCopies: 0,
      localSyncFolderCopies: 0,
      sameVolumeCopies: 0,
      staleOrUnverifiedCopies: 0,
      remoteCopyVerified: false,
    },
  }));
}

export async function startArchiveJob(request: ArchiveJobRequest): Promise<JobStartedDto> {
  return invokeOrDevMock("start_archive_job", { request }, (m) => m.startArchiveJob());
}

export async function pickArchiveOutputDir(initialDir?: string | null): Promise<string | null> {
  return invokeOrDevMock(
    "pick_archive_output_dir_cmd",
    { initialDir: initialDir ?? null },
    (m) => m.pickArchiveOutputDir(initialDir),
  );
}

export async function suggestArchiveOutputDir(
  baseDir: string,
  store: StoreKind,
  title: string,
  storeAppId: string,
  underColdShelfSubdir = true,
): Promise<string | null> {
  return invokeOrDevMock<string | null>(
    "suggest_archive_output_dir_cmd",
    {
      baseDir,
      store,
      title,
      storeAppId,
      underColdshelfSubdir: underColdShelfSubdir,
    },
    () => null,
  );
}

export async function pickArchiveExtraFiles(): Promise<StagedExtraItemDto[]> {
  return invokeOrDevMock("pick_archive_extra_files_cmd", undefined, (m) =>
    m.pickArchiveExtraFiles(),
  );
}

export async function pickArchiveExtraFolder(): Promise<StagedExtraItemDto | null> {
  return invokeOrDevMock("pick_archive_extra_folder_cmd", undefined, (m) =>
    m.pickArchiveExtraFolder(),
  );
}

export async function inspectArchiveExtraPaths(paths: string[]): Promise<StagedExtraItemDto[]> {
  return invokeOrDevMock("inspect_archive_extra_paths_cmd", { paths }, (m) =>
    m.inspectArchiveExtraPaths(paths),
  );
}

export async function discoverSaveCandidates(game: GameEntry): Promise<SaveDiscoveryReport> {
  return invokeOrDevMock("discover_save_candidates_cmd", { game }, () => ({
    candidates: [],
    database: { origin: "bundled", revision: "preview", gameCount: 0, updatedAt: null },
    matchedGame: null,
    warnings: ["unmatched_game"],
  }));
}

export async function updateSaveLocationDatabase(): Promise<SaveDatabaseStatus> {
  return invokeOrDevMock("update_save_location_database_cmd", undefined, () => {
    throw new Error("Updating the save location database requires the desktop application.");
  });
}

export async function listSaveSets(path: string, expectedArchiveId?: string): Promise<SaveSetSummary[]> {
  return invokeOrDevMock("list_save_sets_cmd", { path, expectedArchiveId }, () => []);
}

export async function createOriginalSaveDirectory(path: string, index: number, expectedArchiveId: string): Promise<string> {
  return invokeOrDevMock("create_original_save_directory_cmd", { path, index, expectedArchiveId }, () => {
    throw new Error("Creating a save destination requires the desktop application.");
  });
}

export async function previewSaveRestore(path: string, index: number, target: string): Promise<SaveRestorePreview> {
  return invokeOrDevMock("preview_save_restore_cmd", { path, index, target }, () => {
    throw new Error("Save restore requires the desktop application.");
  });
}

export async function previewGameRestore(path: string, target: string): Promise<GameRestorePreview> {
  return invokeOrDevMock("preview_game_restore_cmd", { path, target }, () => {
    throw new Error("Game restore preview requires the desktop application.");
  });
}

export async function discoverSiblingVolumes(path: string): Promise<VolumeDiscoveryReport> {
  return invokeOrDevMock("discover_sibling_volumes_cmd", { path }, () => {
    throw new Error("Volume discovery requires the desktop application.");
  });
}

export async function restoreSaveSet(path: string, index: number, target: string, expectedToken: string): Promise<SaveRestoreResult> {
  return invokeOrDevMock("restore_save_set_cmd", { path, index, target, expectedToken }, () => {
    throw new Error("Save restore requires the desktop application.");
  });
}

export async function startRestoreJob(request: RestoreJobRequest): Promise<JobStartedDto> {
  return invokeOrDevMock("start_restore_job", { request }, (m) => m.startRestoreJob());
}

export async function confirmVolumeSwap(jobId: string, volumePath: string): Promise<void> {
  return invokeOrDevMock("confirm_volume_swap", { jobId, volumePath }, () => undefined);
}

export async function cancelJob(jobId: string): Promise<void> {
  return invokeOrDevMock("cancel_job", { jobId }, () => undefined);
}

export async function cancelActiveJobsAndQuit(): Promise<void> {
  return invokeOrDevMock("cancel_active_jobs_and_quit", undefined, () => undefined);
}

export async function getLinkedAccounts(): Promise<LinkedAccountInfo[]> {
  return invokeOrDevMock("get_linked_accounts", undefined, () => []);
}

export async function getOAuthUrls(): Promise<OAuthConfigUrls> {
  return invokeOrDevMock("get_oauth_urls", undefined, (m) => m.getOAuthUrls());
}

export async function startStoreWebviewLogin(store: StoreKind): Promise<void> {
  return invokeOrDevMock("start_store_webview_login_cmd", { store }, () => undefined);
}

export async function linkSteamAccount(
  steamId64: string,
  apiKey: string,
): Promise<LinkedAccountInfo> {
  return invoke<LinkedAccountInfo>("link_steam_account", { steamId64, apiKey });
}

export async function linkEpicAccount(authCode: string): Promise<LinkedAccountInfo> {
  return invoke<LinkedAccountInfo>("link_epic_account", { authCode });
}

export async function linkPlaystationNpsso(npsso: string): Promise<LinkedAccountInfo> {
  return invoke<LinkedAccountInfo>("link_playstation_npsso_cmd", { npsso });
}

export async function syncSingleAccount(store: StoreKind): Promise<LinkedAccountInfo> {
  return invokeOrDevMock("sync_single_account_cmd", { store }, (m) => m.syncSingleAccount(store));
}

export async function syncAllAccounts(): Promise<LinkedAccountInfo[]> {
  return invokeOrDevMock("sync_all_accounts", undefined, () => []);
}

export async function unlinkAccount(store: StoreKind): Promise<void> {
  return invokeOrDevMock("unlink_account", { store }, () => undefined);
}

export async function saveSteamGridDbKey(apiKey: string): Promise<boolean> {
  return invokeOrDevMock("save_steamgriddb_key", { apiKey }, () => Boolean(apiKey.trim()));
}

export async function hasSteamGridDbKey(): Promise<boolean> {
  return invokeOrDevMock("has_steamgriddb_key_cmd", undefined, () => false);
}

export async function fetchGameArtwork(
  title: string,
  store: StoreKind,
  appId: string,
): Promise<ArtworkBundle> {
  return invokeOrDevMock("fetch_game_artwork_cmd", { title, store, appId }, (m) =>
    m.fetchGameArtwork(title),
  );
}

export async function generateCasePdf(request: PrintCaseRequest): Promise<PrintCaseResult> {
  return invokeOrDevMock("generate_case_pdf_cmd", { request }, (m) => m.generateCasePdf(request));
}

export async function defaultPrintOutputDir(): Promise<string> {
  return invokeOrDevMock(
    "default_print_output_dir_cmd",
    undefined,
    () => "Documents/ColdShelf/PrintStudio",
  );
}

export async function nextCatalogNumber(): Promise<string> {
  return invokeOrDevMock("next_catalog_number_cmd", undefined, () => "#001");
}

export async function extractBoxArtPalette(imagePath: string): Promise<BoxArtPalette> {
  return invokeOrDevMock("extract_box_art_palette_cmd", { imagePath }, (m) =>
    m.extractBoxArtPalette(),
  );
}

export async function generateQrMatrix(payload: string): Promise<QrMatrixDto> {
  return invokeOrDevMock("generate_qr_matrix_cmd", { payload }, (m) => m.generateQrMatrix());
}

export async function buildBoxArtScene(
  design: BoxArtDesign,
  includePrintMarks: boolean,
  options?: SceneBuildOptions | null,
): Promise<BoxArtScene> {
  return invokeOrDevMock(
    "build_box_art_scene_cmd",
    {
      design,
      includePrintMarks,
      options: options ?? null,
    },
    (m) => m.buildBoxArtScene(design, includePrintMarks, options),
  );
}

export async function getPhysicalSpecs(): Promise<PhysicalSpecsCatalog> {
  return invokeOrDevMock("get_physical_specs_cmd", undefined, (m) => m.getPhysicalSpecs());
}

export async function savePrintDesign(
  design: BoxArtDesign,
  pdfPath?: string | null,
): Promise<SavedPrintDesign> {
  return invokeOrDevMock(
    "save_print_design_cmd",
    {
      design,
      pdfPath: pdfPath ?? null,
    },
    (m) => m.savePrintDesign(design, pdfPath),
  );
}

export async function listSavedPrintDesigns(): Promise<SavedPrintDesign[]> {
  return invokeOrDevMock("list_saved_print_designs_cmd", undefined, () => []);
}

export async function deletePrintDesign(designId: string): Promise<boolean> {
  return invokeOrDevMock("delete_print_design_cmd", { designId }, () => true);
}

export async function exportBoxArtPdf(request: BoxArtExportRequest): Promise<BoxArtExportResult> {
  return invokeOrDevMock("export_box_art_pdf_cmd", { request }, (m) => m.exportBoxArtPdf(request));
}

export async function saveStudioSnapshotPng(
  fileName: string,
  pngBase64: string,
  outputDir?: string | null,
): Promise<StudioSnapshotResult> {
  return invokeOrDevMock(
    "save_studio_snapshot_png_cmd",
    {
      fileName,
      pngBase64,
      outputDir: outputDir ?? null,
    },
    (m) => m.saveStudioSnapshotPng(fileName, outputDir),
  );
}

export async function exportCaseStl(request: StlExportRequest): Promise<StlExportResult> {
  return invokeOrDevMock("export_case_stl_cmd", { request }, (m) => m.exportCaseStl(request));
}

export async function buildPrintableCase(design: BoxArtDesign): Promise<PrintableCase> {
  if (!isTauriRuntime()) throw new IpcBridgeUnavailableError("build_printable_case_cmd");
  return invoke<PrintableCase>("build_printable_case_cmd", { design });
}

export async function openPathInOs(path: string): Promise<void> {
  return invokeOrDevMock("open_path_in_os_cmd", { path }, () => undefined);
}

export async function openGameInStore(
  store: StoreKind,
  appId: string,
  installed: boolean,
  installPath: string | null,
  executableRelPath: string | null = null,
): Promise<StoreHandoff> {
  if (!isTauriRuntime()) throw new IpcBridgeUnavailableError("open_game_in_store_cmd");
  return invoke<StoreHandoff>("open_game_in_store_cmd", {
    store,
    appId,
    installed,
    installPath,
    executableRelPath,
  });
}

export async function openRestoreLaunchUri(uri: string): Promise<void> {
  if (!isTauriRuntime()) throw new IpcBridgeUnavailableError("open_restore_launch_uri_cmd");
  return invoke<void>("open_restore_launch_uri_cmd", { uri });
}

export async function revealPathInFolder(path: string): Promise<void> {
  return invokeOrDevMock("reveal_path_in_folder_cmd", { path }, () => undefined);
}

export async function openExternalUrl(url: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("open_external_url_cmd", { url });
  }
  if (typeof window !== "undefined" && /^https:\/\//i.test(url)) {
    window.open(url, "_blank", "noopener,noreferrer");
  }
}

export async function resolveSingleGameMetadata(
  title: string,
  store: StoreKind,
  storeAppId: string,
  installPath?: string | null,
): Promise<GameRichMetadata> {
  return invokeOrDevMock(
    "resolve_single_game_metadata_cmd",
    {
      title,
      store,
      storeAppId,
      installPath: installPath ?? null,
    },
    (m) => m.resolveSingleGameMetadata(title, store, storeAppId),
  );
}

export async function previewSyncBack(
  installedDir: string,
  archiveVol1Dir: string,
  liveBuildVersion?: string,
): Promise<SyncBackPlan> {
  return invokeOrDevMock(
    "preview_sync_back_cmd",
    {
      installedDir,
      archiveVol1Dir,
      liveBuildVersion: liveBuildVersion ?? null,
    },
    (m) => m.previewSyncBack(installedDir, archiveVol1Dir, liveBuildVersion),
  );
}

export async function runSyncBack(
  game: GameEntry,
  archiveVol1Dir: string,
  compressionLevel: number,
  parityRedundancyPct?: number,
): Promise<SyncBackResult> {
  return invokeOrDevMock(
    "run_sync_back_cmd",
    {
      game,
      archiveVol1Dir,
      compressionLevel,
      parityRedundancyPct: parityRedundancyPct ?? null,
    },
    (m) => m.runSyncBack(archiveVol1Dir),
  );
}

export async function scanShelfHealth(volumeDir: string): Promise<ShelfHealthReport> {
  return invokeOrDevMock("scan_shelf_health_cmd", { volumeDir }, (m) =>
    m.scanShelfHealth(volumeDir),
  );
}

export async function repairShelfVolume(volumeDir: string): Promise<ShelfRepairReport> {
  return invokeOrDevMock("repair_shelf_volume_cmd", { volumeDir }, (m) =>
    m.repairShelfVolume(volumeDir),
  );
}

export async function getCatalogStats(): Promise<CatalogStats> {
  return invokeOrDevMock("get_catalog_stats_cmd", undefined, (m) => m.getCatalogStats());
}

export async function listArchiveExtras(volumeOnePath: string): Promise<ExtraFileEntry[]> {
  return invokeOrDevMock("list_archive_extras_cmd", { volumeOnePath }, () => []);
}

export async function readArchiveExtraPreview(
  volumeOnePath: string,
  relativePath: string,
): Promise<ExtraPreviewDto> {
  return invokeOrDevMock(
    "read_archive_extra_preview_cmd",
    {
      volumeOnePath,
      relativePath,
    },
    (m) => m.readArchiveExtraPreview(relativePath),
  );
}

export async function readLocalImageDataUrl(path: string): Promise<string | null> {
  return invokeOrDevMock("read_local_image_data_url_cmd", { path }, (mock) => mock.readPersonalArtwork(path));
}

export async function uploadPersonalArtwork(base64Data: string): Promise<string> {
  return invokeOrDevMock("upload_personal_artwork_cmd", { base64Data }, (mock) => mock.uploadPersonalArtwork(base64Data));
}

export async function planVaultBundles(
  targetMountPath: string,
  anchorGameKey: string | null,
  compressionLevel: number,
  parityRedundancyPct?: number | null,
): Promise<VaultBundlePlan> {
  return invokeOrDevMock(
    "plan_vault_bundles_cmd",
    {
      targetMountPath,
      anchorGameKey,
      compressionLevel,
      parityRedundancyPct: parityRedundancyPct ?? null,
    },
    (m) => m.planVaultBundles(targetMountPath, anchorGameKey),
  );
}

export async function startVaultArchiveJob(
  request: VaultArchiveJobRequest,
): Promise<JobStartedDto> {
  return invokeOrDevMock("start_vault_archive_job", { request }, (m) => m.startVaultArchiveJob());
}

export async function inspectColdShelfVault(path: string): Promise<VaultSummary> {
  return invokeOrDevMock("inspect_coldshelf_vault_cmd", { path }, (m) =>
    m.inspectColdShelfVault(path),
  );
}

export async function getGameMetadata(gameKey: string): Promise<GameRichMetadata | null> {
  return invokeOrDevMock("get_game_metadata_cmd", { gameKey }, () => null);
}

export async function startMetadataEnrichment(forceRefresh = false): Promise<number> {
  return invokeOrDevMock("start_metadata_enrichment_cmd", { forceRefresh }, () => 0);
}

export async function clearMetadataCache(
  includeLocked = true,
): Promise<ClearMetadataCacheResult> {
  return invokeOrDevMock(
    "clear_metadata_cache_cmd",
    { includeLocked },
    () => ({ deletedRows: 0, clearedFiles: 0 }),
  );
}

export async function searchMetadataCandidates(
  query: string,
  store?: StoreKind | null,
): Promise<MetadataSearchCandidate[]> {
  return invokeOrDevMock(
    "search_metadata_candidates_cmd",
    {
      query,
      store: store ?? null,
    },
    () => [],
  );
}

export async function applyMetadataMatch(
  gameKey: string,
  candidate: MetadataSearchCandidate,
): Promise<GameRichMetadata> {
  return invokeOrDevMock(
    "apply_metadata_match_cmd",
    { gameKey, candidate },
    (m) => m.applyMetadataMatch(gameKey, candidate),
  );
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

export async function getLogFilePath(): Promise<string> {
  return invokeOrDevMock("get_log_file_path_cmd", undefined, () => "coldshelf.log");
}

export async function resolveRestoreTarget(
  store: StoreKind,
  originalInstallDir: string,
  gameTitle: string,
  requiredBytes?: number | null,
): Promise<RestoreTargetSuggestion> {
  return invokeOrDevMock(
    "resolve_restore_target_cmd",
    {
      store,
      originalInstallDir,
      gameTitle,
      requiredBytes: requiredBytes ?? null,
    },
    (m) => m.resolveRestoreTarget(store, originalInstallDir, gameTitle),
  );
}

export async function pickRestoreTargetDir(initialDir?: string | null): Promise<string | null> {
  return invokeOrDevMock(
    "pick_restore_target_dir_cmd",
    { initialDir: initialDir ?? null },
    (m) => m.pickRestoreTargetDir(initialDir),
  );
}

export async function checkRestoreTargetWritable(destinationDir: string): Promise<boolean> {
  try {
    const result = await invokeOrDevMock(
      "check_restore_target_writable_cmd",
      { destinationDir },
      (m) => m.checkRestoreTargetWritable(destinationDir),
    );
    return typeof result === "boolean" ? result : true;
  } catch {
    return true;
  }
}

export async function relaunchAsAdmin(
  restoreSource?: string | null,
  restoreDest?: string | null,
): Promise<void> {
  return invokeOrDevMock(
    "relaunch_as_admin_cmd",
    {
      restoreSource: restoreSource ?? null,
      restoreDest: restoreDest ?? null,
    },
    (m) => m.relaunchAsAdmin(restoreSource, restoreDest),
  );
}

export async function consumeLaunchRestoreIntent(): Promise<LaunchRestoreIntent | null> {
  try {
    const result = await invokeOrDevMock(
      "consume_launch_restore_intent_cmd",
      undefined,
      (m) => m.consumeLaunchRestoreIntent(),
    );
    return result ?? null;
  } catch {
    return null;
  }
}

export async function getNativeGamepadState(): Promise<GamepadStatePayload> {
  try {
    const result = await invokeOrDevMock(
      "get_native_gamepad_state_cmd",
      undefined,
      (m) => m.getNativeGamepadState(),
    );
    return result ?? { connectedCount: 0, source: "xinput" };
  } catch {
    return { connectedCount: 0, source: "xinput" };
  }
}

export async function fetchGameMediaGallery(
  title: string,
  store: StoreKind,
  storeAppId: string,
  installPath?: string | null,
  preferredKind?: MediaAssetKind | null,
): Promise<MediaAssetOption[]> {
  return invokeOrDevMock(
    "fetch_game_media_gallery_cmd",
    {
      title,
      store,
      storeAppId,
      installPath: installPath ?? null,
      preferredKind: preferredKind ?? null,
    },
    () => [],
  );
}

export async function fetchConsoleScreenshots(
  title: string,
  store: StoreKind,
  storeAppId: string,
  installPath?: string | null,
): Promise<MediaAssetOption[]> {
  return invokeOrDevMock(
    "fetch_console_screenshots_cmd",
    { title, store, storeAppId, installPath: installPath ?? null },
    () => [],
  );
}

export async function cacheRemoteMediaAsset(
  gameKey: string,
  url: string,
  slotHint: string,
): Promise<CachedMediaAssetDto> {
  return invokeOrDevMock(
    "cache_remote_media_asset_cmd",
    {
      gameKey,
      url,
      slotHint,
    },
    (m) => m.cacheRemoteMediaAsset(url),
  );
}

export async function saveUploadedMediaAsset(
  gameKey: string,
  fileName: string,
  base64Data: string,
): Promise<CachedMediaAssetDto> {
  return invokeOrDevMock(
    "save_uploaded_media_asset_cmd",
    {
      gameKey,
      fileName,
      base64Data,
    },
    (m) => m.saveUploadedMediaAsset(fileName, base64Data),
  );
}

export async function setGameArtworkSlot(
  gameKey: string,
  slot: ArtworkSlot,
  localPath: string,
): Promise<GameRichMetadata> {
  return invokeOrDevMock(
    "set_game_artwork_slot_cmd",
    {
      gameKey,
      slot,
      localPath,
    },
    (m) => m.setGameArtworkSlot(gameKey, slot, localPath),
  );
}

export async function deleteShelfArchive(
  archiveId: string,
  deleteFilesOnStorage: boolean,
): Promise<DeleteShelfArchiveResult> {
  return invokeOrDevMock(
    "delete_shelf_archive_cmd",
    {
      archiveId,
      deleteFilesOnStorage,
    },
    (m) => m.deleteShelfArchive(archiveId, deleteFilesOnStorage),
  );
}

export async function deleteArchiveFromStorage(
  archivePath: string,
  archiveId?: string | null,
): Promise<DeleteShelfArchiveResult> {
  return invokeOrDevMock(
    "delete_archive_from_storage_cmd",
    {
      archivePath,
      archiveId: archiveId ?? null,
    },
    (m) => m.deleteArchiveFromStorage(archivePath, archiveId),
  );
}

export async function exportDesignShareCode(
  design: BoxArtDesign,
  slotUrls?: Record<string, string>,
): Promise<ShareCodeExportResult> {
  return invokeOrDevMock(
    "export_design_share_code_cmd",
    { design, slotUrls: slotUrls ?? null },
    () => ({
      code: "CS1-MOCK",
      codeLength: 8,
      hasLocalOnlyAssets: false,
      localOnlySlots: [],
      remoteAssetCount: 0,
    }),
  );
}

export async function importDesignShareCode(
  code: string,
  targetGameKey?: string | null,
): Promise<ImportedDesignResult> {
  return invokeOrDevMock(
    "import_design_share_code_cmd",
    { code, targetGameKey: targetGameKey ?? null },
    () => {
      throw new Error("Share code import requires Tauri backend");
    },
  );
}

export async function exportDesignCsbox(
  design: BoxArtDesign,
  slotUrls?: Record<string, string>,
  outputPath?: string | null,
): Promise<CsboxExportResult | null> {
  return invokeOrDevMock(
    "export_design_csbox_cmd",
    { design, slotUrls: slotUrls ?? null, outputPath: outputPath ?? null },
    () => null,
  );
}

export async function importDesignCsbox(
  packagePath?: string | null,
  targetGameKey?: string | null,
): Promise<ImportedDesignResult | null> {
  return invokeOrDevMock(
    "import_design_csbox_cmd",
    { packagePath: packagePath ?? null, targetGameKey: targetGameKey ?? null },
    () => null,
  );
}

export async function defaultSaveBackupsDir(): Promise<string> {
  return invokeOrDevMock("default_save_backups_dir_cmd", undefined, () => "");
}

export async function listVerifiedSaveLocations(gameKey: string): Promise<VerifiedSaveLocation[]> {
  return invokeOrDevMock("list_verified_save_locations_cmd", { gameKey }, () => []);
}

export async function addVerifiedSaveLocation(
  gameKey: string,
  path: string,
): Promise<VerifiedSaveLocation> {
  return invokeOrDevMock("add_verified_save_location_cmd", { gameKey, path }, () => {
    throw new Error("Verifying save locations requires the desktop application.");
  });
}

export async function removeVerifiedSaveLocation(
  gameKey: string,
  path: string,
): Promise<boolean> {
  return invokeOrDevMock("remove_verified_save_location_cmd", { gameKey, path }, () => {
    throw new Error("Forgetting save locations requires the desktop application.");
  });
}

export async function createSaveBackup(
  game: GameEntry,
  savePaths: string[],
  label?: string | null,
  backupRoot?: string | null,
): Promise<SaveBackupVersionSummary> {
  return invokeOrDevMock(
    "create_save_backup_cmd",
    { game, savePaths, label: label ?? null, backupRoot: backupRoot ?? null },
    () => {
      throw new Error("Creating save backups requires the desktop application.");
    },
  );
}

export async function listSaveBackups(
  gameKey?: string | null,
  backupRoot?: string | null,
): Promise<SaveBackupVersionSummary[]> {
  return invokeOrDevMock(
    "list_save_backups_cmd",
    { gameKey: gameKey ?? null, backupRoot: backupRoot ?? null },
    () => [],
  );
}

export async function createOriginalSaveBackupDirectory(
  backupPath: string,
  index: number,
  expectedBackupId: string,
): Promise<string> {
  return invokeOrDevMock(
    "create_original_save_backup_directory_cmd",
    { backupPath, index, expectedBackupId },
    () => {
      throw new Error("Preparing save restore requires the desktop application.");
    },
  );
}

export async function previewSaveBackupRestore(
  backupPath: string,
  index: number,
  target: string,
): Promise<SaveRestorePreview> {
  return invokeOrDevMock(
    "preview_save_backup_restore_cmd",
    { backupPath, index, target },
    () => {
      throw new Error("Previewing save backup restore requires the desktop application.");
    },
  );
}

export async function restoreSaveBackup(
  backupPath: string,
  index: number,
  target: string,
  expectedToken: string,
): Promise<SaveRestoreResult> {
  return invokeOrDevMock(
    "restore_save_backup_cmd",
    { backupPath, index, target, expectedToken },
    () => {
      throw new Error("Restoring save backups requires the desktop application.");
    },
  );
}

export async function deleteSaveBackup(
  backupPath: string,
  expectedBackupId: string,
  backupRoot?: string | null,
): Promise<void> {
  return invokeOrDevMock(
    "delete_save_backup_cmd",
    { backupPath, expectedBackupId, backupRoot: backupRoot ?? null },
    () => {
      throw new Error("Deleting save backups requires the desktop application.");
    },
  );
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

export async function listEmulatorPresets(): Promise<EmulatorPreset[]> {
  return invokeOrDevMock("list_emulator_presets_cmd", undefined, (mock) =>
    mock.listEmulatorPresets(),
  );
}

export async function previewEmulatorProfileScan(
  profile: EmulatorProfile,
): Promise<EmulatorProfileScanPreview> {
  return invokeOrDevMock("preview_emulator_profile_scan_cmd", { profile }, (mock) =>
    mock.previewEmulatorProfileScan(profile),
  );
}

export async function pickEmulatorExecutable(
  initialDir?: string | null,
): Promise<string | null> {
  return invokeOrDevMock(
    "pick_emulator_executable_cmd",
    { initialDir: initialDir ?? null },
    () => null,
  );
}

export async function pickEmulatorCore(
  initialDir?: string | null,
): Promise<string | null> {
  return invokeOrDevMock(
    "pick_emulator_core_cmd",
    { initialDir: initialDir ?? null },
    () => null,
  );
}

export async function pickEmulatorRomFile(
  initialDir?: string | null,
): Promise<string | null> {
  return invokeOrDevMock(
    "pick_emulator_rom_file_cmd",
    { initialDir: initialDir ?? null },
    () => null,
  );
}

export async function getEmulatorGameConfig(
  gameKey: string,
): Promise<EmulatorGameLaunchOverride | null> {
  return invokeOrDevMock("get_emulator_game_config_cmd", { gameKey }, (mock) =>
    mock.getEmulatorGameConfig(gameKey),
  );
}

export async function saveEmulatorGameConfig(
  config: EmulatorGameLaunchOverride,
): Promise<EmulatorGameLaunchOverride> {
  return invokeOrDevMock("save_emulator_game_config_cmd", { config }, (mock) =>
    mock.saveEmulatorGameConfig(config),
  );
}

export async function clearEmulatorGameConfig(gameKey: string): Promise<boolean> {
  return invokeOrDevMock("clear_emulator_game_config_cmd", { gameKey }, (mock) =>
    mock.clearEmulatorGameConfig(gameKey),
  );
}

export async function previewEmulatorLaunch(
  gameKey: string,
  installPath?: string | null,
  draftOverride?: EmulatorGameLaunchOverride | null,
): Promise<ResolvedEmulatorLaunch> {
  return invokeOrDevMock(
    "preview_emulator_launch_cmd",
    {
      gameKey,
      installPath: installPath ?? null,
      draftOverride: draftOverride ?? null,
    },
    (mock) => mock.previewEmulatorLaunch(gameKey, installPath, draftOverride),
  );
}

export async function listGameLaunchActions(gameKey: string): Promise<GameLaunchAction[]> {
  return invokeOrDevMock("list_game_launch_actions_cmd", { gameKey }, (mock) =>
    mock.listGameLaunchActions(gameKey),
  );
}

export async function saveGameLaunchAction(action: GameLaunchAction): Promise<GameLaunchAction[]> {
  return invokeOrDevMock("save_game_launch_action_cmd", { action }, (mock) =>
    mock.saveGameLaunchAction(action),
  );
}

export async function deleteGameLaunchAction(
  gameKey: string,
  actionId: string,
): Promise<GameLaunchAction[]> {
  return invokeOrDevMock("delete_game_launch_action_cmd", { gameKey, actionId }, (mock) =>
    mock.deleteGameLaunchAction(gameKey, actionId),
  );
}

export async function previewGameLaunchAction(
  gameKey: string,
  actionId: string,
  installPath?: string | null,
): Promise<ResolvedGameLaunchAction> {
  return invokeOrDevMock(
    "preview_game_launch_action_cmd",
    { gameKey, actionId, installPath: installPath ?? null },
    (mock) => mock.previewGameLaunchAction(gameKey, actionId, installPath),
  );
}

export async function runGameLaunchAction(
  gameKey: string,
  actionId: string,
  installPath?: string | null,
): Promise<GameActionLaunchResult> {
  return invokeOrDevMock(
    "run_game_launch_action_cmd",
    { gameKey, actionId, installPath: installPath ?? null },
    (mock) => mock.runGameLaunchAction(gameKey, actionId, installPath),
  );
}

export async function pickGameActionExecutable(
  initialDir?: string | null,
): Promise<string | null> {
  return invokeOrDevMock(
    "pick_game_action_executable_cmd",
    { initialDir: initialDir ?? null },
    () => null,
  );
}

export async function pickGameActionWorkingDir(
  initialDir?: string | null,
): Promise<string | null> {
  return invokeOrDevMock(
    "pick_game_action_working_dir_cmd",
    { initialDir: initialDir ?? null },
    () => null,
  );
}

export async function getActivityTrackingConfig(
  gameKey: string,
): Promise<LocalActivityTrackingStatus> {
  return invokeOrDevMock("get_activity_tracking_config_cmd", { gameKey }, (mock) =>
    mock.getActivityTrackingConfig(gameKey),
  );
}

export async function saveActivityTrackingConfig(
  config: LocalActivityTrackingConfig,
): Promise<LocalActivityTrackingStatus> {
  return invokeOrDevMock("save_activity_tracking_config_cmd", { config }, (mock) =>
    mock.saveActivityTrackingConfig(config),
  );
}

export async function clearActivityTrackingConfig(
  gameKey: string,
): Promise<LocalActivityTrackingStatus> {
  return invokeOrDevMock("clear_activity_tracking_config_cmd", { gameKey }, (mock) =>
    mock.clearActivityTrackingConfig(gameKey),
  );
}

export async function pickActivityRelativeExecutable(
  gameKey: string,
  allowLauncher: boolean,
): Promise<string | null> {
  return invokeOrDevMock(
    "pick_activity_relative_executable_cmd",
    { gameKey, allowLauncher },
    () => null,
  );
}
