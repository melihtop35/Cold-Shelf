import {
  BookOpen,
  CheckCircle2,
  Disc3,
  ExternalLink,
  FolderOpen,
  FolderSearch,
  HardDrive,
  HardDriveDownload,
  RefreshCw,
  XCircle,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { RestoreJobController } from "../types/backgroundJobs";
import {
  cancelJob,
  confirmVolumeSwap,
  formatBytes,
  inspectColdShelfMedia,
  IPC_EVENTS,
  listArchiveExtras,
  openPathInOs,
  openRestoreLaunchUri,
  resolveRestoreTarget,
  startRestoreJob,
  subscribeEvent,
  type ArchiveManifest,
  type ExtraFileEntry,
  type JobErrorPayload,
  type JobFinishedPayload,
  type JobProgressEvent,
  type RestoreResult,
  type RestoreTargetSuggestion,
  type VolumeSwapEvent,
} from "../types/ipc";
import { formatDuration, localizeJobPhase, localizeRestorePostAction } from "../utils/i18nFormat";
import { ExtrasViewer } from "./ExtrasViewer";
import { MiniProgressBar } from "./MiniProgressBar";

interface RestoreWizardProps {
  initialSourcePath: string;
  onRestoreCompleted?: () => void;
  jobController?: RestoreJobController;
}

export function RestoreWizard({
  initialSourcePath,
  onRestoreCompleted,
  jobController,
}: RestoreWizardProps) {
  const { t } = useTranslation();
  const [sourcePath, setSourcePath] = useState(initialSourcePath);
  const [targetDir, setTargetDir] = useState("");
  const [verifyFiles, setVerifyFiles] = useState(true);
  const [registerStore, setRegisterStore] = useState(true);
  const [manifest, setManifest] = useState<ArchiveManifest | null>(null);
  const [targetSuggestion, setTargetSuggestion] = useState<RestoreTargetSuggestion | null>(null);
  const [resolvingTarget, setResolvingTarget] = useState(false);
  const [loadingManifest, setLoadingManifest] = useState(false);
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

  const userEditedTargetRef = useRef(false);
  const onRestoreCompletedRef = useRef(onRestoreCompleted);
  onRestoreCompletedRef.current = onRestoreCompleted;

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
      if (!silentOnError) setLocalError(null);
      setLoadingManifest(true);
      try {
        const [m, extraList] = await Promise.all([
          inspectColdShelfMedia(trimmed),
          listArchiveExtras(trimmed).catch(() => []),
        ]);
        setManifest(m);
        setExtras(extraList);
        if (extraList.length > 0) {
          setShowExtras(true);
        }
        await detectStoreTargetForManifest(m, false);
      } catch (err) {
        if (!silentOnError) {
          setLocalError(err instanceof Error ? err.message : String(err));
        }
      } finally {
        setLoadingManifest(false);
      }
    },
    [detectStoreTargetForManifest],
  );

  useEffect(() => {
    if (initialSourcePath) {
      setSourcePath(initialSourcePath);
      userEditedTargetRef.current = false;
      void loadManifestFromPath(initialSourcePath, true);
    }
  }, [initialSourcePath, loadManifestFromPath]);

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
    setLocalError(null);
    setPostActionError(null);
    setLocalResult(null);
    setLocalProgress(null);
    setLocalCancelling(false);
    const trimmedSource = sourcePath.trim();
    const fallbackLabel =
      trimmedSource.split(/[\\/]/).filter(Boolean).pop() || trimmedSource;
    const jobLabel = manifest?.game.title || fallbackLabel;
    try {
      const started = await startRestoreJob({
        volumeOnePath: trimmedSource,
        destinationDir: targetDir.trim(),
        verifyExtractedFiles: verifyFiles,
        registerWithStore: registerStore,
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

  const pct =
    progress && progress.totalBytes > 0
      ? Math.min(100, Math.round((progress.bytesProcessed / progress.totalBytes) * 100))
      : 0;

  return (
    <div className="space-y-5">
      {activeJobId && (!progress || progress.totalBytes === 0) && (
        <div className="space-y-2.5 rounded-md border border-emerald-500/35 bg-[#111318] p-4 font-mono">
          <div className="flex flex-wrap items-center justify-between gap-2">
            {liftedJob?.label && (
              <span className="text-xs font-bold text-white">{liftedJob.label}</span>
            )}
            <button
              type="button"
              disabled={cancelling}
              onClick={() => handleCancelRestore(activeJobId)}
              className="inline-flex items-center gap-1.5 rounded-sm border border-rose-500/40 bg-rose-500/10 px-3 py-1 text-[11px] text-rose-200 hover:bg-rose-500/20 disabled:cursor-not-allowed disabled:opacity-60"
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
        <div className="space-y-2 rounded-md border border-emerald-500/35 bg-[#111318] p-4 font-mono">
          <div className="flex flex-wrap items-center justify-between gap-2">
            {liftedJob?.label && (
              <span className="text-xs font-bold text-white">{liftedJob.label}</span>
            )}
            <button
              type="button"
              disabled={cancelling}
              onClick={() => handleCancelRestore(activeJobId)}
              className="inline-flex items-center gap-1.5 rounded-sm border border-rose-500/40 bg-rose-500/10 px-3 py-1 text-[11px] text-rose-200 hover:bg-rose-500/20 disabled:cursor-not-allowed disabled:opacity-60"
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
          <div className="h-2 w-full overflow-hidden rounded-sm bg-[#181B22]">
            <div
              className="h-full bg-emerald-500 transition-[width] duration-200 cold-progress-shimmer"
              style={{ width: `${pct}%` }}
            />
          </div>
          <p className="truncate text-xs text-zinc-400">
            {progress.bytesPerSec > 0
              ? t("views.archive.progressStats", {
                  processed: formatBytes(progress.bytesProcessed),
                  total: formatBytes(progress.totalBytes),
                  speed: formatBytes(progress.bytesPerSec),
                  eta: formatDuration(t, progress.etaSeconds),
                })
              : `${formatBytes(progress.bytesProcessed)} / ${formatBytes(progress.totalBytes)}`}{" "}
            · {progress.currentFile}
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
              className="min-w-64 flex-1 rounded-sm border border-amber-500/40 bg-[#090A0D] px-3 py-2 font-mono text-sm text-white"
            />
            <button
              type="submit"
              className="rounded-sm bg-amber-500 px-4 py-2 text-xs font-bold text-zinc-950"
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
              className="inline-flex items-center gap-1.5 rounded-sm border border-emerald-400/40 bg-[#090A0D]/70 px-3 py-1.5 font-semibold text-emerald-200 hover:border-emerald-300 hover:text-white disabled:opacity-50"
            >
              <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
              <span>{t("views.restore.openInstallFolder")}</span>
            </button>
            {result.postAction?.launchUri && (
              <button
                type="button"
                disabled={openingAction !== null}
                onClick={() => void handleOpenLaunchUri(result.postAction!.launchUri!)}
                className="inline-flex items-center gap-1.5 rounded-sm bg-emerald-500 px-3 py-1.5 font-semibold text-zinc-950 hover:bg-emerald-400 disabled:opacity-50"
              >
                <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
                <span>
                  {result.postAction.launchUri.startsWith("uplay://")
                    ? t("views.restore.launchUbisoft")
                    : t("views.restore.launchValidate")}
                </span>
              </button>
            )}
          </div>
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

      <form
        onSubmit={handleStart}
        className="space-y-4 rounded-md border border-white/[0.08] bg-[#111318] p-5"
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
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-sm text-white placeholder:text-zinc-500"
            />
          </label>
          <button
            type="button"
            onClick={handleLoadManifest}
            className="rounded-sm border border-white/15 bg-[#181B22] px-4 py-2 text-xs font-medium text-zinc-200 hover:border-amber-400"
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
                className="inline-flex items-center gap-1.5 rounded-sm border border-amber-500/40 bg-[#090A0D] px-3 py-1 text-xs font-semibold text-amber-300 hover:bg-amber-500/20"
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
                className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-sm text-white placeholder:text-zinc-500"
              />
            </label>
            {manifest && (
              <button
                type="button"
                disabled={resolvingTarget}
                onClick={() => {
                  userEditedTargetRef.current = false;
                  void detectStoreTargetForManifest(manifest, true);
                }}
                className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[#181B22] px-3 py-2 text-xs font-medium text-zinc-200 hover:border-emerald-400 disabled:opacity-50"
              >
                <RefreshCw
                  className={`h-3.5 w-3.5 text-emerald-400 ${resolvingTarget ? "animate-spin" : ""}`}
                  aria-hidden="true"
                />
                {t("views.restore.redetectTargetButton")}
              </button>
            )}
          </div>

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
                        className={`inline-flex items-center gap-1.5 rounded-sm border px-2.5 py-1 font-mono text-[11px] transition-colors ${
                          selected
                            ? "border-emerald-400 bg-emerald-500/20 font-semibold text-white"
                            : "border-white/10 bg-[#090A0D] text-zinc-300 hover:border-amber-400/60"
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
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          )}
        </div>

        <div className="space-y-2 text-xs text-zinc-300">
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={verifyFiles}
              onChange={(e) => setVerifyFiles(e.target.checked)}
              className="accent-amber-500"
            />
            <span>{t("views.restore.verifyFilesOption")}</span>
          </label>
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={registerStore}
              onChange={(e) => setRegisterStore(e.target.checked)}
              className="accent-amber-500"
            />
            <span>{t("views.restore.registerStoreOption")}</span>
          </label>
        </div>

        {(loadingManifest || resolvingTarget) && (
          <MiniProgressBar
            label={
              loadingManifest
                ? t("progress.actions.loadingArchiveInfo")
                : t("progress.actions.resolvingRestoreTarget")
            }
            size="xs"
          />
        )}

        <div className="flex flex-wrap items-center gap-3">
          <button
            type="submit"
            disabled={Boolean(activeJobId)}
            className="inline-flex items-center gap-2 rounded-sm bg-amber-500 px-5 py-2.5 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400 disabled:opacity-50"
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
