import { Archive, CheckCircle2, Disc, Sparkles, XCircle } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  adviseMedia,
  cancelJob,
  formatBytes,
  startArchiveJob,
  subscribeEvent,
  type GameEntry,
  type JobProgressEvent,
  type MediaAdvisorReport,
  type MediaPreset,
  type PackResult,
} from "../types/ipc";

interface ArchiveWizardProps {
  games: GameEntry[];
  selectedGame: GameEntry | null;
  defaultCompressionLevel: number;
  onSelectGame: (game: GameEntry) => void;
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

export function ArchiveWizard({
  games,
  selectedGame,
  defaultCompressionLevel,
  onSelectGame,
}: ArchiveWizardProps) {
  const { t } = useTranslation();
  const [outputDir, setOutputDir] = useState("");
  const [emitIso, setEmitIso] = useState(false);
  const [preset, setPreset] = useState<MediaPreset>("single_drive");
  const [customMb, setCustomMb] = useState(4400);
  const [compressionLevel, setCompressionLevel] = useState(defaultCompressionLevel);
  const [advisor, setAdvisor] = useState<MediaAdvisorReport | null>(null);
  const [advising, setAdvising] = useState(false);

  const [activeJobId, setActiveJobId] = useState<string | null>(null);
  const [progress, setProgress] = useState<JobProgressEvent | null>(null);
  const [result, setResult] = useState<PackResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setAdvisor(null);
    setResult(null);
    setError(null);
  }, [selectedGame]);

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
  }, [activeJobId]);

  async function handleRunAdvisor() {
    if (!selectedGame) return;
    setAdvising(true);
    setError(null);
    try {
      const report = await adviseMedia(selectedGame.installPath, compressionLevel);
      setAdvisor(report);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setAdvising(false);
    }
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
          <p className="text-sm text-slate-300">{t("views.archive.selectGamePrompt")}</p>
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
        <section className="flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-sky-500/30 bg-sky-500/10 p-4">
          <div>
            <p className="text-xs font-semibold uppercase tracking-wider text-sky-300">
              {t("views.archive.selectedGame")}
            </p>
            <h2 className="text-base font-bold text-white">{selectedGame.title}</h2>
            <p className="text-xs text-slate-300">
              {t(`stores.${selectedGame.store}`)} · {formatBytes(selectedGame.sizeBytes)} ·{" "}
              {selectedGame.installPath}
            </p>
          </div>
          <button
            type="button"
            disabled={advising}
            onClick={handleRunAdvisor}
            className="inline-flex items-center gap-2 rounded-xl bg-sky-500 px-4 py-2 text-xs font-semibold text-slate-950 disabled:opacity-60"
          >
            <Sparkles className="h-3.5 w-3.5" aria-hidden="true" />
            {t("views.archive.analyzeButton")}
          </button>
        </section>
      )}

      {advisor && (
        <section className="space-y-3 rounded-2xl border border-slate-800 bg-slate-900/70 p-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="text-sm font-semibold text-white">{t("views.archive.advisorTitle")}</h3>
            <span className="text-xs text-slate-400">
              {t("views.archive.fileCount", { count: advisor.fileCount })}
            </span>
          </div>
          <div className="grid gap-3 sm:grid-cols-2">
            <div className="rounded-xl border border-slate-800 bg-slate-950/70 p-3">
              <p className="text-xs text-slate-400">{t("views.archive.originalSize")}</p>
              <p className="text-base font-bold text-white">{formatBytes(advisor.originalBytes)}</p>
            </div>
            <div className="rounded-xl border border-slate-800 bg-slate-950/70 p-3">
              <p className="text-xs text-slate-400">
                {t("views.archive.estimatedSize", {
                  ratio: (advisor.estimatedRatio * 100).toFixed(1),
                })}
              </p>
              <p className="text-base font-bold text-emerald-300">
                {formatBytes(advisor.estimatedCompressedBytes)}
              </p>
            </div>
          </div>
          <div className="flex flex-wrap gap-2">
            {advisor.recommendations.map((rec, idx) => (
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
