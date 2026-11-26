import {
  Archive,
  ArrowLeft,
  CheckCircle2,
  Disc,
  FilePlus2,
  HardDrive,
  Lock,
  RefreshCw,
  Sparkles,
  X,
  XCircle,
} from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  cancelJob,
  formatBytes,
  recommendBestFit,
  startArchiveJob,
  subscribeEvent,
  type BestFitRecommendation,
  type GameEntry,
  type JobProgressEvent,
  type MediaPreset,
  type PackResult,
} from "../types/ipc";

interface ArchiveWizardProps {
  games: GameEntry[];
  selectedGame: GameEntry | null;
  defaultCompressionLevel: number;
  onSelectGame: (game: GameEntry | null) => void;
  onBackToLibrary: () => void;
  onArchivedSuccess: () => void;
}

const PRESET_ORDER: MediaPreset[] = [
  "single_drive",
  "cd_700",
  "dvd5",
  "dvd9",
  "bd25",
  "bd50",
  "custom",
];

function joinArchiveSubdir(mountPath: string, title: string): string {
  const slug = title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  const sep = mountPath.includes("\\") ? "\\" : "/";
  const base = mountPath.endsWith(sep) ? mountPath : `${mountPath}${sep}`;
  return `${base}ColdShelf${sep}${slug || "archive"}`;
}

export function ArchiveWizard({
  games,
  selectedGame,
  defaultCompressionLevel,
  onSelectGame,
  onBackToLibrary,
  onArchivedSuccess,
}: ArchiveWizardProps) {
  const { t } = useTranslation();
  const [outputDir, setOutputDir] = useState("");
  const [emitIso, setEmitIso] = useState(false);
  const [preset, setPreset] = useState<MediaPreset>("single_drive");
  const [customMb, setCustomMb] = useState(4400);
  const [compressionLevel, setCompressionLevel] = useState(defaultCompressionLevel);
  const [enableParity, setEnableParity] = useState(false);
  const [parityPct, setParityPct] = useState(15);
  const [extraInput, setExtraInput] = useState("");
  const [extraFiles, setExtraFiles] = useState<string[]>([]);
  const [bestFit, setBestFit] = useState<BestFitRecommendation | null>(null);
  const [advising, setAdvising] = useState(false);

  const [activeJobId, setActiveJobId] = useState<string | null>(null);
  const [progress, setProgress] = useState<JobProgressEvent | null>(null);
  const [result, setResult] = useState<PackResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setBestFit(null);
    setResult(null);
    setError(null);
    if (!selectedGame) return;
    if (!selectedGame.installPath) {
      setError(t("views.archive.missingInstallPathError"));
      return;
    }

    let cancelled = false;
    setAdvising(true);
    void recommendBestFit(selectedGame.installPath, compressionLevel)
      .then((rec) => {
        if (cancelled) return;
        setBestFit(rec);
        if (rec.recommendedMountPath && !emitIso) {
          setOutputDir(joinArchiveSubdir(rec.recommendedMountPath, selectedGame.title));
        }
      })
      .catch((err) => {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : String(err));
        }
      })
      .finally(() => {
        if (!cancelled) setAdvising(false);
      });

    return () => {
      cancelled = true;
    };
  }, [selectedGame, compressionLevel, emitIso, t]);

  useEffect(() => {
    if (!activeJobId) return;
    let unlistenProgress: (() => void) | undefined;
    let unlistenFinish: (() => void) | undefined;
    let unlistenError: (() => void) | undefined;

    void (async () => {
      unlistenProgress = await subscribeEvent<JobProgressEvent>(
        "coldshelf://archive-progress",
        (ev) => {
          if (ev.jobId === activeJobId) setProgress(ev);
        },
      );
      unlistenFinish = await subscribeEvent<{ jobId: string; result: PackResult }>(
        "coldshelf://job-finished",
        (ev) => {
          if (ev.jobId === activeJobId) {
            setResult(ev.result);
            setActiveJobId(null);
            onArchivedSuccess();
          }
        },
      );
      unlistenError = await subscribeEvent<{ jobId: string; error: string }>(
        "coldshelf://job-error",
        (ev) => {
          if (ev.jobId === activeJobId) {
            setError(ev.error);
            setActiveJobId(null);
          }
        },
      );
    })();

    return () => {
      unlistenProgress?.();
      unlistenFinish?.();
      unlistenError?.();
    };
  }, [activeJobId, onArchivedSuccess]);

  async function handleRunAdvisor() {
    if (!selectedGame) return;
    if (!selectedGame.installPath) {
      setError(t("views.archive.missingInstallPathError"));
      return;
    }
    setAdvising(true);
    setError(null);
    try {
      const rec = await recommendBestFit(selectedGame.installPath, compressionLevel);
      setBestFit(rec);
      if (rec.recommendedMountPath && !emitIso) {
        setOutputDir(joinArchiveSubdir(rec.recommendedMountPath, selectedGame.title));
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setAdvising(false);
    }
  }

  function handleAddExtra() {
    const trimmed = extraInput.trim();
    if (!trimmed) return;
    if (!extraFiles.includes(trimmed)) {
      setExtraFiles((prev) => [...prev, trimmed]);
    }
    setExtraInput("");
  }

  async function handleStart(e: React.FormEvent) {
    e.preventDefault();
    if (!selectedGame) return;
    setError(null);
    setResult(null);
    setProgress(null);
    try {
      const started = await startArchiveJob({
        game: selectedGame,
        outputDir: outputDir.trim(),
        mediaPreset: preset,
        customVolumeBytes: preset === "custom" ? customMb * 1024 * 1024 : undefined,
        compressionLevel,
        emitIso,
        parityRedundancyPct: enableParity ? parityPct : undefined,
        extraFiles: extraFiles.length > 0 ? extraFiles : undefined,
      });
      setActiveJobId(started.jobId);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  const pct =
    progress && progress.totalBytes > 0
      ? Math.min(100, Math.round((progress.bytesProcessed / progress.totalBytes) * 100))
      : 0;

  return (
    <div className="space-y-5">
      {!selectedGame ? (
        <section className="space-y-3 rounded-2xl border border-slate-800 bg-slate-900/60 p-5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="text-sm text-slate-300">{t("views.archive.selectGamePrompt")}</p>
            <button
              type="button"
              onClick={onBackToLibrary}
              className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs font-medium text-slate-200 hover:border-sky-500"
            >
              <ArrowLeft className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.archive.backToLibraryButton")}
            </button>
          </div>
          <div className="flex flex-wrap gap-2">
            {games.map((g) => (
              <button
                key={`${g.store}-${g.storeAppId}`}
                type="button"
                onClick={() => onSelectGame(g)}
                className="rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-xs font-medium text-slate-200 hover:border-sky-500"
              >
                {g.title} ({formatBytes(g.sizeBytes)})
              </button>
            ))}
          </div>
        </section>
      ) : (
        <section className="space-y-3 rounded-2xl border border-sky-500/30 bg-sky-500/10 p-4">
          <div className="flex flex-wrap items-center justify-between gap-4">
            <div className="min-w-0">
              <p className="text-xs font-semibold uppercase tracking-wider text-sky-300">
                {t("views.archive.selectedGame")}
              </p>
              <h2 className="text-base font-bold text-white">{selectedGame.title}</h2>
              <p className="truncate text-xs text-slate-300">
                {t(`stores.${selectedGame.store}`)} · {formatBytes(selectedGame.sizeBytes)} ·{" "}
                {selectedGame.installPath}
              </p>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={onBackToLibrary}
                className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-xs font-medium text-slate-200 hover:border-sky-400"
              >
                <ArrowLeft className="h-3.5 w-3.5" aria-hidden="true" />
                {t("views.archive.backToLibraryButton")}
              </button>
              <button
                type="button"
                onClick={() => onSelectGame(null)}
                className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-xs font-medium text-slate-200 hover:border-sky-400"
              >
                <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
                {t("views.archive.changeGameButton")}
              </button>
              <button
                type="button"
                disabled={advising}
                onClick={handleRunAdvisor}
                className="inline-flex items-center gap-2 rounded-xl bg-sky-500 px-4 py-2 text-xs font-semibold text-slate-950 disabled:opacity-60"
              >
                <Sparkles className="h-3.5 w-3.5" aria-hidden="true" />
                {t("views.archive.analyzeButton")}
              </button>
            </div>
          </div>

          {games.length > 1 && (
            <label className="flex flex-wrap items-center gap-2 text-xs text-slate-300">
              <span>{t("views.archive.switchGameLabel")}:</span>
              <select
                value={`${selectedGame.store}:${selectedGame.storeAppId}`}
                onChange={(e) => {
                  const found = games.find(
                    (g) => `${g.store}:${g.storeAppId}` === e.target.value,
                  );
                  if (found) onSelectGame(found);
                }}
                className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-xs text-white"
              >
                {games.map((g) => (
                  <option
                    key={`${g.store}:${g.storeAppId}`}
                    value={`${g.store}:${g.storeAppId}`}
                  >
                    {g.title} ({formatBytes(g.sizeBytes)})
                  </option>
                ))}
              </select>
            </label>
          )}
        </section>
      )}

      {bestFit && (
        <section className="space-y-4 rounded-2xl border border-slate-800 bg-slate-900/70 p-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="text-sm font-semibold text-white">{t("views.archive.advisorTitle")}</h3>
            <span className="text-xs text-slate-400">
              {t("views.archive.fileCount", { count: bestFit.advisor.fileCount })} ·{" "}
              {t("views.archive.requiredMargin", {
                bytes: formatBytes(bestFit.requiredBytesWithMargin),
              })}
            </span>
          </div>

          <div className="grid gap-3 sm:grid-cols-2">
            <div className="rounded-xl border border-slate-800 bg-slate-950/70 p-3">
              <p className="text-xs text-slate-400">{t("views.archive.originalSize")}</p>
              <p className="text-base font-bold text-white">
                {formatBytes(bestFit.advisor.originalBytes)}
              </p>
            </div>
            <div className="rounded-xl border border-slate-800 bg-slate-950/70 p-3">
              <p className="text-xs text-slate-400">
                {t("views.archive.estimatedSize", {
                  ratio: (bestFit.advisor.estimatedRatio * 100).toFixed(1),
                })}
              </p>
              <p className="text-base font-bold text-emerald-300">
                {formatBytes(bestFit.advisor.estimatedCompressedBytes)}
              </p>
            </div>
          </div>

          {bestFit.recommendedMountPath && bestFit.recommendedLabel ? (
            <div className="flex items-center gap-2 rounded-xl border border-emerald-500/40 bg-emerald-500/10 p-3 text-xs font-medium text-emerald-200">
              <Sparkles className="h-4 w-4 shrink-0 text-emerald-400" aria-hidden="true" />
              <span>
                {t("views.archive.recommendedBanner", {
                  label: bestFit.recommendedLabel,
                  mount: bestFit.recommendedMountPath,
                })}
              </span>
            </div>
          ) : (
            bestFit.fallbackReason && (
              <div className="rounded-xl border border-amber-500/40 bg-amber-500/10 p-3 text-xs text-amber-200">
                {bestFit.fallbackReason}
              </div>
            )
          )}

          <div className="space-y-2">
            <p className="text-xs font-medium text-slate-300">
              {t("views.archive.connectedDrivesTitle")}
            </p>
            <div className="grid gap-2 sm:grid-cols-2">
              {bestFit.candidates.map((cand) => {
                const eligible = cand.volume.eligibility === "eligible_removable";
                return (
                  <div
                    key={cand.volume.mountPath}
                    className={`flex items-center justify-between gap-2 rounded-xl border p-3 text-xs ${
                      cand.isRecommendedBestFit
                        ? "border-emerald-500 bg-emerald-500/10"
                        : eligible
                          ? "border-slate-700 bg-slate-950/70"
                          : "border-slate-800/80 bg-slate-950/40 opacity-65"
                    }`}
                  >
                    <div className="min-w-0 space-y-0.5">
                      <div className="flex items-center gap-1.5">
                        {eligible ? (
                          <HardDrive className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
                        ) : (
                          <Lock className="h-3.5 w-3.5 text-slate-500" aria-hidden="true" />
                        )}
                        <span className="truncate font-semibold text-white">
                          {cand.volume.mountPath} ({cand.volume.label})
                        </span>
                        {cand.isRecommendedBestFit && (
                          <span className="rounded bg-emerald-500 px-1.5 py-0.5 text-[10px] font-bold text-slate-950">
                            {t("views.archive.recommendedBadge")}
                          </span>
                        )}
                      </div>
                      <p className="truncate text-[11px] text-slate-400">
                        {eligible
                          ? cand.fitsSingleMedium && cand.remainingAfterArchiveBytes !== null
                            ? t("views.archive.fitsDrive", {
                                remaining: formatBytes(cand.remainingAfterArchiveBytes),
                              })
                            : t("views.archive.tooSmallDrive")
                          : cand.volume.eligibility === "blocked_internal_fixed"
                            ? t("views.archive.lockedDriveReason")
                            : cand.volume.eligibilityReason}
                      </p>
                    </div>
                    {eligible && selectedGame && (
                      <button
                        type="button"
                        onClick={() => {
                          setEmitIso(false);
                          setPreset("single_drive");
                          setOutputDir(joinArchiveSubdir(cand.volume.mountPath, selectedGame.title));
                        }}
                        className="shrink-0 rounded-lg border border-sky-500/40 bg-sky-500/15 px-2.5 py-1 text-[11px] font-semibold text-sky-300 hover:bg-sky-500 hover:text-slate-950"
                      >
                        {t("views.archive.selectDriveButton")}
                      </button>
                    )}
                  </div>
                );
              })}
            </div>
          </div>

          <div className="flex flex-wrap gap-2">
            {bestFit.advisor.recommendations.map((rec, idx) => (
              <button
                key={`${rec.preset}-${idx}`}
                type="button"
                onClick={() => {
                  setPreset(rec.preset);
                  setEmitIso(rec.isOptical);
                }}
                className={`rounded-xl border px-3 py-1.5 text-xs ${
                  rec.fitsComfortably
                    ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-200"
                    : "border-slate-700 bg-slate-950 text-slate-300"
                }`}
              >
                {rec.unitsRequired}x {rec.label}
              </button>
            ))}
          </div>
        </section>
      )}

      {selectedGame && (
        <form
          onSubmit={handleStart}
          className="space-y-4 rounded-2xl border border-slate-800 bg-slate-900/60 p-5"
        >
          <div className="grid gap-4 md:grid-cols-2">
            <div className="space-y-2">
              <span className="text-xs font-medium text-slate-300">
                {t("views.archive.outputMode")}
              </span>
              <div className="grid gap-2">
                <button
                  type="button"
                  onClick={() => setEmitIso(false)}
                  className={`flex items-center gap-2 rounded-xl border px-3 py-2 text-left text-xs ${
                    !emitIso
                      ? "border-sky-500 bg-sky-500/15 text-sky-200"
                      : "border-slate-800 bg-slate-950 text-slate-300"
                  }`}
                >
                  <Archive className="h-4 w-4 shrink-0" aria-hidden="true" />
                  <span>{t("views.archive.modeDrive")}</span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setEmitIso(true);
                    if (preset === "single_drive") setPreset("dvd5");
                  }}
                  className={`flex items-center gap-2 rounded-xl border px-3 py-2 text-left text-xs ${
                    emitIso
                      ? "border-sky-500 bg-sky-500/15 text-sky-200"
                      : "border-slate-800 bg-slate-950 text-slate-300"
                  }`}
                >
                  <Disc className="h-4 w-4 shrink-0" aria-hidden="true" />
                  <span>{t("views.archive.modeIso")}</span>
                </button>
              </div>
            </div>

            <div className="space-y-3">
              <label className="block space-y-1 text-xs text-slate-300">
                <span>{t("views.archive.presetLabel")}</span>
                <select
                  value={preset}
                  onChange={(e) => setPreset(e.target.value as MediaPreset)}
                  className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
                >
                  {PRESET_ORDER.map((p) => (
                    <option key={p} value={p}>
                      {t(`views.archive.presets.${p}`)}
                    </option>
                  ))}
                </select>
              </label>

              {preset === "custom" && (
                <label className="block space-y-1 text-xs text-slate-300">
                  <span>{t("views.archive.customMbLabel")}</span>
                  <input
                    type="number"
                    min={1}
                    value={customMb}
                    onChange={(e) => setCustomMb(Number(e.target.value) || 1)}
                    className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
                  />
                </label>
              )}
            </div>
          </div>

          <div className="grid gap-4 md:grid-cols-2">
            <label className="space-y-1 text-xs text-slate-300">
              <span>{t("views.archive.outputDirLabel")}</span>
              <input
                required
                value={outputDir}
                onChange={(e) => setOutputDir(e.target.value)}
                placeholder={t("views.archive.outputDirPlaceholder")}
                className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white placeholder:text-slate-500"
              />
            </label>

            <label className="space-y-1 text-xs text-slate-300">
              <span>{t("views.archive.compressionLabel", { level: compressionLevel })}</span>
              <input
                type="range"
                min={1}
                max={19}
                value={compressionLevel}
                onChange={(e) => setCompressionLevel(Number(e.target.value))}
                className="mt-2 w-full accent-sky-500"
              />
            </label>
          </div>

          <div className="space-y-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3">
            <label className="flex items-center gap-2 text-xs text-slate-200">
              <input
                type="checkbox"
                checked={enableParity}
                onChange={(e) => setEnableParity(e.target.checked)}
                className="rounded border-slate-600 bg-slate-950 text-sky-500"
              />
              <span>{t("views.archive.parityEnable")}</span>
            </label>
            {enableParity && (
              <label className="block space-y-1 text-xs text-slate-300">
                <span>{t("views.archive.parityPct", { pct: parityPct })}</span>
                <input
                  type="range"
                  min={5}
                  max={50}
                  step={5}
                  value={parityPct}
                  onChange={(e) => setParityPct(Number(e.target.value))}
                  className="w-full accent-sky-500"
                />
              </label>
            )}
          </div>

          <div className="space-y-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3">
            <p className="text-xs font-medium text-slate-200">
              {t("views.archive.extrasSectionTitle")}
            </p>
            <div className="flex flex-wrap gap-2">
              <input
                value={extraInput}
                onChange={(e) => setExtraInput(e.target.value)}
                placeholder={t("views.archive.extrasPlaceholder")}
                className="min-w-56 flex-1 rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs text-white placeholder:text-slate-500"
              />
              <button
                type="button"
                onClick={handleAddExtra}
                className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs font-medium text-slate-200 hover:border-sky-500"
              >
                <FilePlus2 className="h-3.5 w-3.5 text-sky-400" aria-hidden="true" />
                {t("views.archive.extrasAddButton")}
              </button>
            </div>
            {extraFiles.length === 0 ? (
              <p className="text-[11px] text-slate-500">{t("views.archive.extrasEmpty")}</p>
            ) : (
              <div className="flex flex-wrap gap-1.5">
                {extraFiles.map((file) => (
                  <span
                    key={file}
                    className="inline-flex items-center gap-1 rounded-lg border border-sky-500/30 bg-sky-500/10 px-2.5 py-1 text-[11px] text-sky-200"
                  >
                    <span className="max-w-56 truncate">{file}</span>
                    <button
                      type="button"
                      onClick={() => setExtraFiles((prev) => prev.filter((f) => f !== file))}
                      aria-label={file}
                      className="text-sky-300 hover:text-white"
                    >
                      <X className="h-3 w-3" aria-hidden="true" />
                    </button>
                  </span>
                ))}
              </div>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-3">
            <button
              type="submit"
              disabled={Boolean(activeJobId)}
              className="rounded-xl bg-sky-500 px-5 py-2.5 text-xs font-semibold text-slate-950 disabled:opacity-50"
            >
              {t("views.archive.startButton")}
            </button>
            {activeJobId && (
              <button
                type="button"
                onClick={() => void cancelJob(activeJobId)}
                className="inline-flex items-center gap-1.5 rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-2 text-xs text-rose-200"
              >
                <XCircle className="h-3.5 w-3.5" aria-hidden="true" />
                {t("common.cancel")}
              </button>
            )}
          </div>
        </form>
      )}

      {progress && activeJobId && (
        <div className="space-y-2 rounded-2xl border border-slate-800 bg-slate-900/70 p-4">
          <div className="flex justify-between text-xs text-slate-300">
            <span>{t("views.archive.progressPhase", { phase: progress.phase })}</span>
            <span>{pct}%</span>
          </div>
          <div className="h-2.5 w-full overflow-hidden rounded-full bg-slate-800">
            <div className="h-full bg-sky-500 transition-all" style={{ width: `${pct}%` }} />
          </div>
          <p className="truncate text-xs text-slate-400">
            {t("views.archive.progressStats", {
              processed: formatBytes(progress.bytesProcessed),
              total: formatBytes(progress.totalBytes),
              speed: formatBytes(progress.bytesPerSec),
              eta: progress.etaSeconds ?? 0,
            })}{" "}
            · {progress.currentFile}
          </p>
        </div>
      )}

      {error && (
        <div className="rounded-xl border border-rose-500/40 bg-rose-500/10 p-3 text-xs text-rose-300">
          {t("common.errorPrefix")}: {error}
        </div>
      )}

      {result && (
        <div className="space-y-1 rounded-2xl border border-emerald-500/40 bg-emerald-500/10 p-4 text-xs text-emerald-200">
          <div className="flex items-center gap-2 font-semibold">
            <CheckCircle2 className="h-4 w-4 text-emerald-400" aria-hidden="true" />
            <span>{t("views.archive.completedTitle")}</span>
          </div>
          <p>
            {t("views.archive.completedBody", {
              volumes: result.volumeCount,
              hash: result.streamBlake3,
            })}
          </p>
        </div>
      )}
    </div>
  );
}
