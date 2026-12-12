import {
  BookOpen,
  CheckCircle2,
  Disc3,
  ExternalLink,
  FolderOpen,
  FolderSearch,
  HardDrive,
  HardDriveDownload,
  Loader2,
  RefreshCw,
  ShieldAlert,
  XCircle,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { RestoreJobController } from "../types/backgroundJobs";
import {
  cancelJob,
  checkRestoreTargetWritable,
  confirmVolumeSwap,
  formatBytes,
  inspectColdShelfMedia,
  IPC_EVENTS,
  listArchiveExtras,
  openPathInOs,
  openRestoreLaunchUri,
  pickRestoreTargetDir,
  previewGameRestore,
  relaunchAsAdmin,
  resolveRestoreTarget,
  startRestoreJob,
  subscribeEvent,
  type ArchiveManifest,
  type ExtraFileEntry,
  type GameRestorePreview,
  type JobErrorPayload,
  type JobFinishedPayload,
  type JobProgressEvent,
  type RestoreRecoveryStrategy,
  type RestoreResult,
  type RestoreTargetSuggestion,
  type VolumeSwapEvent,
} from "../types/ipc";
import {
  formatJobProgressSummary,
  localizeJobPhase,
  localizeRestorePostAction,
} from "../utils/i18nFormat";
import { useTaskProgress } from "../hooks/useTaskProgress";
import { ExtrasViewer } from "./ExtrasViewer";
import { formatTaskProgressText, MiniProgressBar } from "./MiniProgressBar";
import { SaveRestore } from "./SaveRestore";
import { RestoreOperations } from "./RestoreOperations";

interface RestoreWizardProps {
  initialSourcePath: string;
  initialTargetDir?: string;
  isElevated?: boolean;
  platform?: "windows" | "linux";
  onRestoreCompleted?: () => void;
  jobController?: RestoreJobController;
}

function isPermissionDeniedError(message: string | null): boolean {
  if (!message) return false;
  return /permission denied|os error 5|erişim engellendi|access is denied/i.test(message);
}

function appendGameFolderIfNeeded(pickedDir: string, gameFolderName?: string | null): string {
  const trimmed = pickedDir.trim().replace(/[\\/]+$/, "");
  if (!trimmed) return pickedDir;
  const folder = gameFolderName?.trim();
  if (!folder) return trimmed;
  const lastSegment = trimmed.split(/[\\/]/).filter(Boolean).pop() ?? "";
  if (lastSegment.toLowerCase() === folder.toLowerCase()) {
    return trimmed;
  }
  const sep = trimmed.includes("\\") || /^[A-Za-z]:/.test(trimmed) ? "\\" : "/";
  return `${trimmed}${sep}${folder}`;
}

function launchActionLabelKey(launchUri: string): string {
  if (launchUri.startsWith("uplay://")) return "views.restore.launchUbisoft";
  if (launchUri.startsWith("com.epicgames.launcher://")) return "views.restore.launchEpic";
  if (launchUri.startsWith("goggalaxy://")) return "views.restore.launchGog";
  if (launchUri.startsWith("amazon-games://")) return "views.restore.launchAmazon";
  if (launchUri.startsWith("origin2://")) return "views.restore.launchEa";
  if (launchUri.startsWith("msxbox://")) return "views.restore.launchXbox";
  return "views.restore.launchValidate";
}

export function RestoreWizard({
  initialSourcePath,
  initialTargetDir,
  isElevated = false,
  platform,
  onRestoreCompleted,
  jobController,
}: RestoreWizardProps) {
  const { t } = useTranslation();
  const [sourcePath, setSourcePath] = useState(initialSourcePath);
  const [targetDir, setTargetDir] = useState(initialTargetDir ?? "");
  const [verifyFiles, setVerifyFiles] = useState(true);
  const [registerStore, setRegisterStore] = useState(true);
  const [recoveryStrategy, setRecoveryStrategy] =
    useState<RestoreRecoveryStrategy>("backup_and_rollback");
  const [restoreRiskAccepted, setRestoreRiskAccepted] = useState(false);
  const [gamePreview, setGamePreview] = useState<GameRestorePreview | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const previewProgress = useTaskProgress("game_restore_preview", previewing);
  const previewGeneration = useRef(0);
  const [manifest, setManifest] = useState<ArchiveManifest | null>(null);
  const [manifestSourcePath, setManifestSourcePath] = useState<string | null>(null);
  const [saveBusy, setSaveBusy] = useState(false);
  const [savePending, setSavePending] = useState(false);
  const [startingRestore, setStartingRestore] = useState(false);
  const [targetSuggestion, setTargetSuggestion] = useState<RestoreTargetSuggestion | null>(null);
  const [resolvingTarget, setResolvingTarget] = useState(false);
  const [loadingManifest, setLoadingManifest] = useState(false);
  const manifestGeneration = useRef(0);
  const [slowMediaWait, setSlowMediaWait] = useState(false);
  const [extras, setExtras] = useState<ExtraFileEntry[]>([]);
  const [showExtras, setShowExtras] = useState(false);

  const [localActiveJobId, setLocalActiveJobId] = useState<string | null>(null);
  const [localCancelling, setLocalCancelling] = useState(false);
  const [localProgress, setLocalProgress] = useState<JobProgressEvent | null>(null);
  const [localSwapPrompt, setLocalSwapPrompt] = useState<VolumeSwapEvent | null>(null);
  const [swapPathInput, setSwapPathInput] = useState("");
  const [localResult, setLocalResult] = useState<RestoreResult | null>(null);
  const [localError, setLocalError] = useState<string | null>(null);

  const liftedJob = jobController?.job ?? null;
  const activeJobId = jobController
    ? liftedJob?.status === "running"
      ? liftedJob.jobId
      : null
    : localActiveJobId;
  const cancelling = jobController ? Boolean(liftedJob?.cancelling) : localCancelling;
  const progress = jobController ? (liftedJob?.progress ?? null) : localProgress;
  const swapPrompt = jobController ? (liftedJob?.swapPrompt ?? null) : localSwapPrompt;
  const result = jobController ? (liftedJob?.result ?? null) : localResult;
  const error = jobController ? (localError ?? liftedJob?.error ?? null) : localError;
  const [postActionError, setPostActionError] = useState<string | null>(null);
  const [openingAction, setOpeningAction] = useState<"folder" | "uri" | null>(null);
  const [targetWritable, setTargetWritable] = useState<boolean | null>(null);
  const [elevating, setElevating] = useState(false);
  const [elevationError, setElevationError] = useState<string | null>(null);

  const userEditedTargetRef = useRef(Boolean(initialTargetDir?.trim()));
  const onRestoreCompletedRef = useRef(onRestoreCompleted);
  onRestoreCompletedRef.current = onRestoreCompleted;

  useEffect(() => {
    setRestoreRiskAccepted(false);
    setRecoveryStrategy("backup_and_rollback");
    setGamePreview(null);
    setPreviewError(null);
    setPreviewing(false);
    return () => { previewGeneration.current += 1; };
  }, [sourcePath, targetDir]);

  const detectStoreTargetForManifest = useCallback(
    async (m: ArchiveManifest, forceOverride = false) => {
      setResolvingTarget(true);
      try {
        const suggestion = await resolveRestoreTarget(
          m.game.store,
          m.game.original_install_dir,
          m.game.title,
          m.archive.original_size_bytes,
        );
        setTargetSuggestion(suggestion);
        if (forceOverride || !userEditedTargetRef.current) {
          setTargetDir(suggestion.recommendedDir);
        }
      } catch {
        setTargetSuggestion(null);
      } finally {
        setResolvingTarget(false);
      }
    },
    [],
  );

  const loadManifestFromPath = useCallback(
    async (pathToLoad: string, silentOnError = false) => {
      const trimmed = pathToLoad.trim();
      if (!trimmed) return;
      const generation = ++manifestGeneration.current;
      if (!silentOnError) setLocalError(null);
      setLoadingManifest(true);
      try {
        const m = await inspectColdShelfMedia(trimmed);
        if (manifestGeneration.current !== generation || !m) return;
        const extraList = await listArchiveExtras(trimmed).catch(() => []);
        if (manifestGeneration.current !== generation) return;
        setManifest(m);
        setManifestSourcePath(trimmed);
        setExtras(extraList);
        if (extraList.length > 0) {
          setShowExtras(true);
        }
        await detectStoreTargetForManifest(m, false);
      } catch (err) {
        if (manifestGeneration.current === generation && !silentOnError) {
          setLocalError(err instanceof Error ? err.message : String(err));
        }
      } finally {
        if (manifestGeneration.current === generation) {
          setLoadingManifest(false);
        }
      }
    },
    [detectStoreTargetForManifest],
  );

  useEffect(() => {
    if (!loadingManifest && !previewing) {
      setSlowMediaWait(false);
      return;
    }
    setSlowMediaWait(false);
    const timer = window.setTimeout(() => {
      setSlowMediaWait(true);
    }, 5000);
    return () => {
      window.clearTimeout(timer);
      setSlowMediaWait(false);
    };
  }, [loadingManifest, previewing]);

  useEffect(() => {
    if (initialTargetDir?.trim()) {
      userEditedTargetRef.current = true;
      setTargetDir(initialTargetDir.trim());
    }
  }, [initialTargetDir]);

  useEffect(() => {
    if (initialSourcePath) {
      setSourcePath(initialSourcePath);
      userEditedTargetRef.current = Boolean(initialTargetDir?.trim());
      void loadManifestFromPath(initialSourcePath, false);
    }
    return () => {
      manifestGeneration.current += 1;
    };
  }, [initialSourcePath, initialTargetDir, loadManifestFromPath]);

  useEffect(() => {
    const trimmed = targetDir.trim();
    if (!trimmed) {
      setTargetWritable(null);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      void checkRestoreTargetWritable(trimmed).then((ok) => {
        if (!cancelled) {
          setTargetWritable(ok);
        }
      });
    }, 180);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [targetDir]);

  useEffect(() => {
    if (jobController || !localActiveJobId) return;
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    const register = async <T,>(event: string, cb: (payload: T) => void) => {
      const un = await subscribeEvent<T>(event, (payload) => {
        if (!disposed) cb(payload);
      });
      if (disposed) {
        un();
      } else {
        unlisteners.push(un);
      }
    };

    void register<JobProgressEvent>(IPC_EVENTS.RESTORE_PROGRESS, (ev) => {
      if (ev.jobId === localActiveJobId) setLocalProgress(ev);
    });
    void register<VolumeSwapEvent>(IPC_EVENTS.VOLUME_SWAP_REQUIRED, (ev) => {
      if (ev.jobId === localActiveJobId) {
        setLocalSwapPrompt(ev);
        setSwapPathInput("");
      }
    });
    void register<JobFinishedPayload<RestoreResult>>(IPC_EVENTS.JOB_FINISHED, (ev) => {
      if (ev.jobId === localActiveJobId) {
        setLocalResult(ev.result);
        setLocalSwapPrompt(null);
        setLocalCancelling(false);
        setLocalActiveJobId(null);
        onRestoreCompletedRef.current?.();
      }
    });
    void register<JobErrorPayload>(IPC_EVENTS.JOB_ERROR, (ev) => {
      if (ev.jobId === localActiveJobId) {
        setLocalError(ev.error);
        setLocalSwapPrompt(null);
        setLocalCancelling(false);
        setLocalActiveJobId(null);
      }
    });

    return () => {
      disposed = true;
      for (const un of unlisteners) {
        un();
      }
    };
  }, [jobController, localActiveJobId]);

  async function handleLoadManifest() {
    userEditedTargetRef.current = false;
    await loadManifestFromPath(sourcePath, false);
  }

  async function handleStart(e: React.FormEvent) {
    e.preventDefault();
    if (saveBusy || savePending || startingRestore) return;
    if (!restoreRiskAccepted) {
      setLocalError(t("restoreSafety.required"));
      return;
    }
    setLocalError(null);
    previewGeneration.current += 1;
    setGamePreview(null);
    setPreviewing(false);
    setPostActionError(null);
    setLocalResult(null);
    setLocalProgress(null);
    setLocalCancelling(false);
    const trimmedSource = sourcePath.trim();
    const fallbackLabel =
      trimmedSource.split(/[\\/]/).filter(Boolean).pop() || trimmedSource;
    const jobLabel = manifest?.game.title || fallbackLabel;
    setStartingRestore(true);
    try {
      const started = await startRestoreJob({
        volumeOnePath: trimmedSource,
        destinationDir: targetDir.trim(),
        verifyExtractedFiles: verifyFiles,
        registerWithStore: registerStore,
        recoveryStrategy,
      });
      if (jobController) {
        jobController.onJobStarted({
          jobId: started.jobId,
          label: jobLabel,
          sourcePath: trimmedSource,
        });
      } else {
        setLocalActiveJobId(started.jobId);
      }
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : String(err));
    } finally {
      setStartingRestore(false);
    }
  }

  async function handlePreviewGameRestore() {
    const generation = ++previewGeneration.current;
    setPreviewing(true);
    setGamePreview(null);
    setPreviewError(null);
    try {
      const preview = await previewGameRestore(sourcePath.trim(), targetDir.trim());
      if (previewGeneration.current === generation) {
        setGamePreview(preview);
        if (preview.recovery && !preview.recovery.supportsRollback) {
          setRecoveryStrategy("direct_replace_no_rollback");
        }
      }
    } catch (reason: unknown) {
      if (previewGeneration.current === generation) setPreviewError(String(reason));
    } finally {
      if (previewGeneration.current === generation) setPreviewing(false);
    }
  }

  async function handleOpenInstallFolder(dir: string) {
    setPostActionError(null);
    setOpeningAction("folder");
    try {
      await openPathInOs(dir);
    } catch (err) {
      setPostActionError(err instanceof Error ? err.message : String(err));
    } finally {
      setOpeningAction(null);
    }
  }

  async function handleOpenLaunchUri(uri: string) {
    setPostActionError(null);
    setOpeningAction("uri");
    try {
      await openRestoreLaunchUri(uri);
    } catch (err) {
      setPostActionError(err instanceof Error ? err.message : String(err));
    } finally {
      setOpeningAction(null);
    }
  }

  async function handleConfirmSwap(e: React.FormEvent) {
    e.preventDefault();
    if (!swapPrompt) return;
    await confirmVolumeSwap(swapPrompt.jobId, swapPathInput.trim());
    if (jobController) {
      jobController.onSwapConfirmed();
    } else {
      setLocalSwapPrompt(null);
    }
  }

  function handleCancelRestore(id: string) {
    if (jobController) {
      jobController.onCancelJob(id);
    } else {
      setLocalCancelling(true);
      void cancelJob(id);
    }
  }

  async function handleBrowseTargetDir() {
    setElevationError(null);
    try {
      const picked = await pickRestoreTargetDir(targetDir.trim() || null);
      if (picked) {
        userEditedTargetRef.current = true;
        setLocalError(null);
        setTargetDir(
          appendGameFolderIfNeeded(
            picked,
            targetSuggestion?.gameFolderName ?? manifest?.game.title ?? null,
          ),
        );
      }
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleRestartAsAdmin() {
    setElevationError(null);
    setElevating(true);
    try {
      await relaunchAsAdmin(sourcePath.trim() || null, targetDir.trim() || null);
    } catch (err) {
      setElevationError(err instanceof Error ? err.message : String(err));
    } finally {
      setElevating(false);
    }
  }

  const showPermissionRecovery =
    (!isElevated && targetWritable === false) || isPermissionDeniedError(error);

  const pct =
    progress && progress.totalBytes > 0
      ? Math.min(100, Math.round((progress.bytesProcessed / progress.totalBytes) * 100))
      : 0;

  return (
    <div className="space-y-5">
      <RestoreOperations />
      {activeJobId && (!progress || progress.totalBytes === 0) && (
        <div className="space-y-2.5 rounded-md border border-emerald-500/35 bg-[color:var(--surface-panel)] p-4 font-mono">
          <div className="flex flex-wrap items-center justify-between gap-2">
            {liftedJob?.label && (
              <span className="text-xs font-bold text-white">{liftedJob.label}</span>
            )}
            <button
              type="button"
              disabled={cancelling}
              onClick={() => handleCancelRestore(activeJobId)}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-rose-500/45 bg-rose-500/15 px-3 py-1.5 text-[11px] font-semibold text-rose-200 shadow-xs transition-all duration-150 enabled:hover:border-rose-400 enabled:hover:bg-rose-500/30 enabled:hover:text-white enabled:active:translate-y-px disabled:cursor-not-allowed disabled:opacity-50"
            >
              <XCircle className="h-3.5 w-3.5" aria-hidden="true" />
              {cancelling ? t("common.cancelling") : t("common.cancel")}
            </button>
          </div>
          <MiniProgressBar
            tone="emerald"
            label={
              progress
                ? t("views.archive.progressPhase", { phase: localizeJobPhase(t, progress.phase) })
                : t("progress.actions.preparingJob")
            }
            detail={progress?.currentFile || null}
          />
        </div>
      )}

      {progress && activeJobId && progress.totalBytes > 0 && (
        <div className="space-y-2 rounded-md border border-emerald-500/35 bg-[color:var(--surface-panel)] p-4 font-mono">
          <div className="flex flex-wrap items-center justify-between gap-2">
            {liftedJob?.label && (
              <span className="text-xs font-bold text-white">{liftedJob.label}</span>
            )}
            <button
              type="button"
              disabled={cancelling}
              onClick={() => handleCancelRestore(activeJobId)}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-rose-500/45 bg-rose-500/15 px-3 py-1.5 text-[11px] font-semibold text-rose-200 shadow-xs transition-all duration-150 enabled:hover:border-rose-400 enabled:hover:bg-rose-500/30 enabled:hover:text-white enabled:active:translate-y-px disabled:cursor-not-allowed disabled:opacity-50"
            >
              <XCircle className="h-3.5 w-3.5" aria-hidden="true" />
              {cancelling ? t("common.cancelling") : t("common.cancel")}
            </button>
          </div>
          <div className="flex justify-between text-xs text-zinc-300">
            <span>
              {t("views.archive.progressPhase", { phase: localizeJobPhase(t, progress.phase) })}
            </span>
            <span>{pct}%</span>
          </div>
          <div className="h-2 w-full overflow-hidden rounded-sm bg-[color:var(--surface-plate)]">
            <div
              className="h-full bg-emerald-500 transition-[width] duration-200 cold-progress-shimmer"
              style={{ width: `${pct}%` }}
            />
          </div>
          <p className="truncate text-xs text-zinc-400">
            {formatJobProgressSummary(t, progress)} · {progress.currentFile}
          </p>
        </div>
      )}

      {swapPrompt && (
          <form
          onSubmit={handleConfirmSwap}
          className="space-y-3 rounded-md border border-amber-500/50 bg-amber-500/10 p-5"
        >
          <div className="flex items-center gap-2 text-amber-300">
            <Disc3 className="h-5 w-5 animate-pulse" aria-hidden="true" />
            <h3 className="text-sm font-semibold">{t("views.restore.swapModalTitle")}</h3>
          </div>
          <p className="text-xs text-amber-100">
            {t("views.restore.swapModalBody", {
              expected: swapPrompt.expectedVolumeIndex,
              total: swapPrompt.totalVolumes,
              title: swapPrompt.gameTitle,
            })}
          </p>
          <div className="flex flex-wrap gap-2">
            <input
              required
              value={swapPathInput}
              onChange={(e) => setSwapPathInput(e.target.value)}
              placeholder={t("common.browseHint")}
              className="min-w-64 flex-1 rounded-sm border border-amber-500/40 bg-[color:var(--surface-base)] px-3 py-2 font-mono text-sm text-white"
            />
            <button
              type="submit"
              className="cursor-pointer rounded-sm border border-amber-300/40 bg-amber-500 px-4 py-2 text-xs font-bold text-zinc-950 shadow-sm transition-all duration-150 hover:bg-amber-400 hover:shadow-[0_0_14px_rgba(245,158,11,0.35)] active:translate-y-px"
            >
              {t("views.restore.swapConfirmButton")}
            </button>
          </div>
        </form>
      )}

      {error && (
        <div className="rounded-sm border border-rose-500/40 bg-rose-500/10 p-3 text-xs text-rose-300">
          {t("common.errorPrefix")}: {error}
        </div>
      )}

      {result && (
        <div className="space-y-2 rounded-md border border-emerald-500/40 bg-emerald-500/10 p-4 text-xs text-emerald-200">
          <div className="flex items-center gap-2 font-semibold">
            <CheckCircle2 className="h-4 w-4 text-emerald-400" aria-hidden="true" />
            <span>{t("views.restore.completedTitle")}</span>
          </div>
          <p className="font-mono">
            {t("views.restore.completedBody", {
              files: result.restoredFiles,
              dest: result.destinationDir,
            })}
          </p>
          {result.postAction && (
            <p className="text-emerald-100">
              {localizeRestorePostAction(t, result, manifest?.game.store)}
            </p>
          )}
          <div className="flex flex-wrap items-center gap-2 pt-1">
            <button
              type="button"
              disabled={openingAction !== null}
              onClick={() => void handleOpenInstallFolder(result.destinationDir)}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-emerald-400/45 bg-[#121918] px-3 py-1.5 font-semibold text-emerald-200 shadow-xs transition-all duration-150 enabled:hover:border-emerald-300 enabled:hover:bg-emerald-500/20 enabled:hover:text-white enabled:active:translate-y-px disabled:cursor-not-allowed disabled:opacity-50"
            >
              <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
              <span>{t("views.restore.openInstallFolder")}</span>
            </button>
            {result.postAction?.launchUri && (
              <button
                type="button"
                disabled={openingAction !== null}
                onClick={() => void handleOpenLaunchUri(result.postAction!.launchUri!)}
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-emerald-300/40 bg-emerald-500 px-3 py-1.5 font-semibold text-zinc-950 shadow-sm transition-all duration-150 enabled:hover:bg-emerald-400 enabled:hover:shadow-[0_0_14px_rgba(16,185,129,0.35)] enabled:active:translate-y-px disabled:cursor-not-allowed disabled:opacity-50"
              >
                <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
                <span>
                  {t(launchActionLabelKey(result.postAction.launchUri))}
                </span>
              </button>
            )}
          </div>
          {result.postAction?.registrationStatus === "requires_elevation" &&
            platform !== "linux" &&
            !isElevated && (
              <div className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-amber-500/40 bg-amber-500/10 p-2.5 text-xs text-amber-100">
                <span>{t("views.restore.postActionsElevation.hint")}</span>
                <button
                  type="button"
                  disabled={elevating}
                  onClick={() => void handleRestartAsAdmin()}
                  className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-amber-400/50 bg-amber-500 px-3 py-1 font-semibold text-zinc-950 transition-colors hover:bg-amber-400 disabled:cursor-not-allowed disabled:opacity-50"
                >
                  {elevating
                    ? t("views.restore.restartingAsAdmin")
                    : t("views.restore.restartAsAdminButton")}
                </button>
              </div>
            )}
          {postActionError && (
            <div
              role="alert"
              className="rounded-sm border border-rose-500/40 bg-rose-500/10 p-2 text-xs text-rose-200"
            >
              {t("common.errorPrefix")}: {postActionError}
            </div>
          )}
        </div>
      )}

      {manifest && manifestSourcePath === sourcePath.trim() && <SaveRestore key={`${manifestSourcePath}:${manifest.archive_id}`} path={manifestSourcePath} expectedArchiveId={manifest.archive_id} disabled={Boolean(activeJobId) || startingRestore} onBusyChange={setSaveBusy} onPendingChange={setSavePending} />}

      <form
        onSubmit={handleStart}
        className="space-y-4 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5"
      >
        <div className="flex flex-wrap items-end gap-3">
          <label className="min-w-64 flex-1 space-y-1 text-xs text-zinc-300">
            <span>{t("views.restore.sourceLabel")}</span>
            <input
              required
              value={sourcePath}
              onChange={(e) => {
                setSourcePath(e.target.value);
                userEditedTargetRef.current = false;
              }}
              placeholder={t("views.restore.sourcePlaceholder")}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 font-mono text-sm text-white placeholder:text-zinc-500"
            />
          </label>
          <button
            type="button"
            onClick={handleLoadManifest}
            className="cursor-pointer rounded-sm border border-white/20 bg-[color:var(--surface-plate)] px-4 py-2 text-xs font-semibold text-zinc-100 shadow-xs transition-all duration-150 hover:border-amber-400/80 hover:bg-amber-500/15 hover:text-white hover:shadow-[0_0_12px_rgba(245,158,11,0.16)] active:translate-y-px"
          >
            {t("views.restore.loadManifestButton")}
          </button>
        </div>

        {manifest && (
          <div className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-amber-500/35 bg-amber-500/10 p-3 font-mono text-xs text-zinc-200">
            <div>
              <span className="font-bold text-white">{manifest.game.title}</span> ·{" "}
              {t(`stores.${manifest.game.store}`)} ·{" "}
              {t("views.media.volumeBadge", {
                index: manifest.volume.index,
                total: manifest.volume.total,
              })}{" "}
              · {formatBytes(manifest.archive.original_size_bytes)}
            </div>
            {extras.length > 0 && (
              <button
                type="button"
                onClick={() => setShowExtras((v) => !v)}
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-amber-500/45 bg-[#12141A] px-3 py-1.5 text-xs font-semibold text-amber-300 shadow-xs transition-all duration-150 hover:border-amber-400 hover:bg-amber-500/20 hover:text-amber-100 active:translate-y-px"
              >
                <BookOpen className="h-3.5 w-3.5" aria-hidden="true" />
                {t("views.restore.browseExtrasToggle", { count: extras.length })}
              </button>
            )}
          </div>
        )}

        <div className="space-y-2">
          <div className="flex flex-wrap items-end gap-2">
            <label className="min-w-64 flex-1 space-y-1 text-xs text-zinc-300">
              <span>{t("views.restore.targetLabel")}</span>
              <input
                required
                value={targetDir}
                onChange={(e) => {
                  userEditedTargetRef.current = true;
                  setTargetDir(e.target.value);
                }}
                placeholder={t("views.restore.targetPlaceholder")}
                className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 font-mono text-sm text-white placeholder:text-zinc-500"
              />
            </label>
            <button
              type="button"
              onClick={() => void handleBrowseTargetDir()}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-white/20 bg-[color:var(--surface-plate)] px-3 py-2 text-xs font-semibold text-zinc-100 shadow-xs transition-all duration-150 hover:border-amber-400/80 hover:bg-amber-500/15 hover:text-white hover:shadow-[0_0_12px_rgba(245,158,11,0.16)] active:translate-y-px"
            >
              <FolderOpen className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
              {t("views.restore.browseTargetButton")}
            </button>
            {manifest && (
              <button
                type="button"
                disabled={resolvingTarget}
                onClick={() => {
                  userEditedTargetRef.current = false;
                  void detectStoreTargetForManifest(manifest, true);
                }}
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-white/20 bg-[color:var(--surface-plate)] px-3 py-2 text-xs font-semibold text-zinc-100 shadow-xs transition-all duration-150 enabled:hover:border-emerald-400/80 enabled:hover:bg-emerald-500/15 enabled:hover:text-white enabled:hover:shadow-[0_0_12px_rgba(16,185,129,0.16)] enabled:active:translate-y-px disabled:cursor-not-allowed disabled:opacity-50"
              >
                <RefreshCw
                  className={`h-3.5 w-3.5 text-emerald-400 ${resolvingTarget ? "animate-spin" : ""}`}
                  aria-hidden="true"
                />
                {t("views.restore.redetectTargetButton")}
              </button>
            )}
          </div>

          {showPermissionRecovery && (
            <div
              role="alert"
              className="space-y-2.5 rounded-sm border border-amber-500/45 bg-amber-500/10 p-3 text-xs text-amber-100"
            >
              <div className="flex items-start gap-2.5">
                <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0 text-amber-400" aria-hidden="true" />
                <div className="min-w-0 flex-1 space-y-1">
                  <p className="font-semibold text-amber-200">
                    {t("views.restore.protectedFolderTitle")}
                  </p>
                  <p className="leading-relaxed text-amber-100/90">
                    {t("views.restore.protectedFolderBody")}
                  </p>
                </div>
              </div>
              {elevationError && (
                <p className="rounded-xs border border-rose-500/40 bg-rose-500/10 px-2.5 py-1.5 text-[11px] text-rose-200">
                  {t("common.errorPrefix")}: {elevationError}
                </p>
              )}
              <div className="flex flex-wrap gap-2">
                {platform !== "linux" && !isElevated && (
                  <button
                    type="button"
                    disabled={elevating || Boolean(activeJobId)}
                    onClick={() => void handleRestartAsAdmin()}
                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-amber-300/40 bg-amber-500 px-3 py-1.5 font-semibold text-zinc-950 shadow-sm transition-all duration-150 enabled:hover:bg-amber-400 enabled:hover:shadow-[0_0_14px_rgba(245,158,11,0.35)] enabled:active:translate-y-px disabled:cursor-not-allowed disabled:opacity-50"
                  >
                    <ShieldAlert className="h-3.5 w-3.5" aria-hidden="true" />
                    {elevating
                      ? t("views.restore.restartingAsAdmin")
                      : t("views.restore.restartAsAdminButton")}
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => void handleBrowseTargetDir()}
                  className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-white/20 bg-[color:var(--surface-plate)] px-3 py-1.5 font-semibold text-zinc-100 shadow-xs transition-all duration-150 hover:border-amber-400/80 hover:bg-amber-500/15 hover:text-white active:translate-y-px"
                >
                  <FolderOpen className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                  {t("views.restore.chooseAnotherFolderButton")}
                </button>
              </div>
            </div>
          )}

          {manifest && targetSuggestion && (
            <div className="space-y-2 rounded-sm border border-emerald-500/30 bg-emerald-500/[0.06] p-3 text-xs">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 font-medium text-emerald-300">
                  <FolderSearch className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                  <span>
                    {t("views.restore.detectedStoreBanner", {
                      store: t(`stores.${targetSuggestion.store}`),
                      folder: targetSuggestion.gameFolderName,
                    })}
                  </span>
                </div>
                <span className="font-mono text-[10px] text-zinc-400">
                  {t(`views.restore.targetReasons.${targetSuggestion.reason}`, {
                    store: t(`stores.${targetSuggestion.store}`, {
                      defaultValue: targetSuggestion.store,
                    }),
                    defaultValue: targetSuggestion.reason,
                  })}
                </span>
              </div>

              {targetSuggestion.candidates.length > 0 && (
                <div className="flex flex-wrap gap-1.5">
                  {targetSuggestion.candidates.map((cand) => {
                    const selected = targetDir.trim() === cand.suggestedGameDir;
                    const enoughSpace =
                      cand.freeBytes === 0 ||
                      cand.freeBytes >= manifest.archive.original_size_bytes;
                    return (
                      <button
                        key={cand.suggestedGameDir}
                        type="button"
                        onClick={() => {
                          userEditedTargetRef.current = false;
                          setTargetDir(cand.suggestedGameDir);
                        }}
                        className={`inline-flex cursor-pointer items-center gap-1.5 rounded-sm border px-2.5 py-1.5 font-mono text-[11px] shadow-xs transition-all duration-150 active:translate-y-px ${
                          selected
                            ? "border-emerald-400 bg-emerald-500/20 font-semibold text-white shadow-[0_0_12px_rgba(16,185,129,0.18)] hover:bg-emerald-500/25"
                            : "border-white/15 bg-[color:var(--surface-plate)] text-zinc-200 hover:border-amber-400/80 hover:bg-amber-500/15 hover:text-white"
                        }`}
                      >
                        <HardDrive className="h-3 w-3 text-amber-400" aria-hidden="true" />
                        <span className="max-w-[240px] truncate">{cand.libraryRoot}</span>
                        {cand.freeBytes > 0 && (
                          <span
                            className={`text-[10px] ${
                              enoughSpace ? "text-emerald-300" : "text-amber-300"
                            }`}
                          >
                            ({t("views.restore.candidateFreeSpace", {
                              free: formatBytes(cand.freeBytes),
                            })})
                          </span>
                        )}
                        <span className="rounded-xs bg-white/10 px-1 py-0.5 text-[9px] text-zinc-300">
                          {t(`views.restore.targetSources.${cand.source}`, {
                            defaultValue: cand.source,
                          })}
                        </span>
                        {cand.requiresElevation && !isElevated && (
                          <span className="rounded-xs border border-amber-500/40 bg-amber-500/15 px-1 py-0.5 text-[9px] font-semibold text-amber-300">
                            {t("views.restore.adminRequiredBadge")}
                          </span>
                        )}
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          )}
        </div>

        <div className="space-y-1 text-xs text-zinc-300">
          <label className="flex cursor-pointer select-none items-center gap-2 rounded-sm border border-transparent px-2 py-1.5 -mx-2 transition-colors hover:border-white/10 hover:bg-white/[0.04] hover:text-white">
            <input
              type="checkbox"
              checked={verifyFiles}
              onChange={(e) => setVerifyFiles(e.target.checked)}
              className="cursor-pointer accent-amber-500"
            />
            <span>{t("views.restore.verifyFilesOption")}</span>
          </label>
          <label className="flex cursor-pointer select-none items-center gap-2 rounded-sm border border-transparent px-2 py-1.5 -mx-2 transition-colors hover:border-white/10 hover:bg-white/[0.04] hover:text-white">
            <input
              type="checkbox"
              checked={registerStore}
              onChange={(e) => setRegisterStore(e.target.checked)}
              className="cursor-pointer accent-amber-500"
            />
            <span>{t("views.restore.registerStoreOption")}</span>
          </label>
        </div>

        <div className="space-y-3 rounded-sm border border-amber-500/40 p-3 text-xs text-amber-200">
          <p>
            {t(
              recoveryStrategy === "backup_and_rollback"
                ? "restoreSafety.warningSafe"
                : "restoreSafety.warning",
            )}
          </p>
          <p className="break-all font-mono text-[11px] text-zinc-200">
            {t("gameRestorePreview.destinationLabel")}:{" "}
            {targetDir.trim() || t("views.restore.targetPlaceholder")}
          </p>

          <div className="space-y-1.5 rounded-sm border border-white/10 bg-[color:var(--surface-base)]/70 p-2.5 text-zinc-200">
            <p className="font-semibold text-amber-100">
              {t("gameRestorePreview.recoveryStrategyLabel")}
            </p>
            <label
              className={`-mx-1 flex select-none items-start gap-2 rounded-sm border border-transparent px-2 py-1.5 transition-colors ${
                activeJobId || gamePreview?.recovery?.supportsRollback === false
                  ? "cursor-not-allowed opacity-55"
                  : "cursor-pointer hover:border-amber-400/30 hover:bg-amber-500/10 hover:text-amber-100"
              }`}
            >
              <input
                type="radio"
                name="game-recovery-strategy"
                checked={recoveryStrategy === "backup_and_rollback"}
                disabled={Boolean(activeJobId) || gamePreview?.recovery?.supportsRollback === false}
                onChange={() => setRecoveryStrategy("backup_and_rollback")}
                className="mt-0.5 cursor-pointer accent-amber-500 disabled:cursor-not-allowed"
              />
              <span>{t("gameRestorePreview.strategyBackupAndRollback")}</span>
            </label>
            <label
              className={`-mx-1 flex select-none items-start gap-2 rounded-sm border border-transparent px-2 py-1.5 transition-colors ${
                activeJobId
                  ? "cursor-not-allowed opacity-55"
                  : "cursor-pointer hover:border-amber-400/30 hover:bg-amber-500/10 hover:text-amber-100"
              }`}
            >
              <input
                type="radio"
                name="game-recovery-strategy"
                checked={recoveryStrategy === "direct_replace_no_rollback"}
                disabled={Boolean(activeJobId)}
                onChange={() => setRecoveryStrategy("direct_replace_no_rollback")}
                className="mt-0.5 cursor-pointer accent-amber-500 disabled:cursor-not-allowed"
              />
              <span>{t("gameRestorePreview.strategyDirectReplace")}</span>
            </label>
          </div>

          <button
            type="button"
            disabled={Boolean(activeJobId) || previewing || !sourcePath.trim() || !targetDir.trim()}
            onClick={() => void handlePreviewGameRestore()}
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-amber-400/35 bg-[color:var(--surface-plate)] px-3 py-2 text-xs font-semibold text-amber-100 shadow-xs transition-all duration-150 enabled:hover:border-amber-400 enabled:hover:bg-amber-500/20 enabled:hover:text-white enabled:hover:shadow-[0_0_12px_rgba(245,158,11,0.18)] enabled:active:translate-y-px disabled:cursor-not-allowed disabled:opacity-45"
          >
            {previewing && <Loader2 className="h-3.5 w-3.5 animate-spin" aria-hidden="true" />}
            {t(previewing ? "gameRestorePreview.loading" : "gameRestorePreview.action")}
          </button>
          {previewing && (
            <div className="space-y-1.5">
              <MiniProgressBar
                {...formatTaskProgressText(t, previewProgress, t("gameRestorePreview.loading"))}
                size="xs"
              />
              {slowMediaWait && (
                <p role="status" className="text-[11px] text-amber-300">
                  {t("views.restore.slowMediaHint")}
                </p>
              )}
            </div>
          )}
          {previewError && <p role="alert">{t("gameRestorePreview.error")}: {previewError}</p>}
          {gamePreview && (
            <div className="space-y-1.5">
              <p>{t("gameRestorePreview.summary", { files: gamePreview.fileCount, conflicts: gamePreview.conflictCount })}</p>
              <ul className="max-h-40 list-inside list-disc overflow-auto break-all">{gamePreview.conflicts.map((path) => <li key={path}>{path}</li>)}</ul>
              {gamePreview.conflictCount > gamePreview.conflicts.length && <p>{t("gameRestorePreview.truncated", { count: gamePreview.conflicts.length })}</p>}
              {gamePreview.recovery && (
                <div className="space-y-1 rounded-sm border border-white/10 bg-[color:var(--surface-base)]/70 p-2 text-[11px] text-zinc-200">
                  <p className="font-mono">
                    {t("gameRestorePreview.spaceSummary", {
                      required: formatBytes(gamePreview.recovery.requiredBytes),
                      available:
                        gamePreview.recovery.availableBytes !== null
                          ? formatBytes(gamePreview.recovery.availableBytes)
                          : t("gameRestorePreview.unknownSpace"),
                      fs: gamePreview.recovery.filesystemType || t("gameRestorePreview.unknownFs"),
                    })}
                  </p>
                  {gamePreview.recovery.hasSufficientSpace === false && (
                    <p role="alert" className="font-semibold text-rose-300">
                      {t("gameRestorePreview.insufficientSpace", {
                        required: formatBytes(gamePreview.recovery.requiredBytes),
                        available: formatBytes(gamePreview.recovery.availableBytes ?? 0),
                      })}
                    </p>
                  )}
                  {gamePreview.recovery.supportsRollback ? (
                    <p className="text-emerald-300">{t("gameRestorePreview.recoverySupported")}</p>
                  ) : (
                    <p role="alert" className="text-amber-300">
                      {t("gameRestorePreview.recoveryUnsupported", {
                        reason:
                          gamePreview.recovery.unsupportedReason ||
                          t("gameRestorePreview.unknownFs"),
                      })}
                    </p>
                  )}
                </div>
              )}
              <p>{t("gameRestorePreview.hint")}</p>
            </div>
          )}
          <label
            className={`flex select-none items-start gap-2 rounded-sm border border-transparent px-2 py-1.5 -mx-2 transition-colors ${
              activeJobId
                ? "cursor-not-allowed opacity-60"
                : "cursor-pointer hover:border-amber-400/30 hover:bg-amber-500/10 hover:text-amber-100"
            }`}
          >
            <input
              type="checkbox"
              checked={restoreRiskAccepted}
              disabled={Boolean(activeJobId)}
              onChange={(event) => setRestoreRiskAccepted(event.target.checked)}
              className="mt-0.5 cursor-pointer accent-amber-500 disabled:cursor-not-allowed"
            />
            <span>{t("restoreSafety.confirm")}</span>
          </label>
        </div>

        {(loadingManifest || resolvingTarget) && (
          <div className="space-y-1.5">
            <MiniProgressBar
              label={
                loadingManifest
                  ? t("progress.actions.loadingArchiveInfo")
                  : t("progress.actions.resolvingRestoreTarget")
              }
              size="xs"
            />
            {loadingManifest && slowMediaWait && (
              <p role="status" className="text-[11px] text-amber-300">
                {t("views.restore.slowMediaHint")}
              </p>
            )}
          </div>
        )}

        <div className="flex flex-wrap items-center gap-3">
          {savePending && <p role="status" className="w-full text-xs text-amber-200">{t("integratedSaveRestore.pending")}</p>}
          <button
            type="submit"
            disabled={
              Boolean(activeJobId) ||
              startingRestore ||
              saveBusy ||
              savePending ||
              !restoreRiskAccepted ||
              gamePreview?.recovery?.hasSufficientSpace === false
            }
            className="inline-flex cursor-pointer items-center gap-2 rounded-sm border border-amber-300/40 bg-amber-500 px-5 py-2.5 text-xs font-bold uppercase tracking-wider text-zinc-950 shadow-sm transition-all duration-150 enabled:hover:bg-amber-400 enabled:hover:shadow-[0_0_18px_rgba(245,158,11,0.38)] enabled:active:translate-y-px disabled:cursor-not-allowed disabled:border-white/10 disabled:opacity-45"
          >
            <HardDriveDownload className="h-4 w-4" aria-hidden="true" />
            {t("views.restore.startButton")}
          </button>
        </div>
      </form>

      {showExtras && sourcePath.trim() && (
        <ExtrasViewer volumeOnePath={sourcePath.trim()} extras={extras} />
      )}
    </div>
  );
}
