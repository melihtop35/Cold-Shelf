import { CheckCircle2, XCircle } from "lucide-react";
import { useTranslation } from "react-i18next";
import {
  formatBytes,
  type JobProgressEvent,
  type PackResult,
  type VaultPackResult,
} from "../../types/ipc";
import { formatDuration, localizeJobPhase } from "../../utils/i18nFormat";
import { MiniProgressBar } from "../MiniProgressBar";

interface ArchiveProgressPanelProps {
  activeJobId: string | null;
  jobLabel?: string | null;
  cancelling?: boolean;
  onCancelJob?: (jobId: string) => void;
  progress: JobProgressEvent | null;
  error: string | null;
  singleResult: PackResult | null;
  vaultResult: VaultPackResult | null;
}

export function ArchiveProgressPanel({
  activeJobId,
  jobLabel,
  cancelling = false,
  onCancelJob,
  progress,
  error,
  singleResult,
  vaultResult,
}: ArchiveProgressPanelProps) {
  const { t } = useTranslation();

  const pct =
    progress && progress.totalBytes > 0
      ? Math.min(100, Math.round((progress.bytesProcessed / progress.totalBytes) * 100))
      : 0;

  const isIndeterminatePhase = Boolean(activeJobId) && (!progress || progress.totalBytes === 0);

  return (
    <>
      {isIndeterminatePhase && activeJobId && (
        <div className="space-y-2.5 rounded-md border border-amber-500/35 bg-[color:var(--surface-panel)] p-4 font-mono">
          {(jobLabel || onCancelJob) && (
            <div className="flex flex-wrap items-center justify-between gap-2">
              {jobLabel && <span className="text-xs font-bold text-white">{jobLabel}</span>}
              {onCancelJob && (
                <button
                  type="button"
                  disabled={cancelling}
                  onClick={() => onCancelJob(activeJobId)}
                  className="inline-flex items-center gap-1.5 rounded-sm border border-rose-500/40 bg-rose-500/10 px-3 py-1 text-[11px] text-rose-200 hover:bg-rose-500/20 disabled:cursor-not-allowed disabled:opacity-60"
                >
                  <XCircle className="h-3.5 w-3.5" aria-hidden="true" />
                  {cancelling ? t("common.cancelling") : t("common.cancel")}
                </button>
              )}
            </div>
          )}
          <MiniProgressBar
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
        <div className="space-y-2 rounded-md border border-amber-500/35 bg-[color:var(--surface-panel)] p-4 font-mono">
          {(jobLabel || onCancelJob) && (
            <div className="flex flex-wrap items-center justify-between gap-2">
              {jobLabel && <span className="text-xs font-bold text-white">{jobLabel}</span>}
              {onCancelJob && (
                <button
                  type="button"
                  disabled={cancelling}
                  onClick={() => onCancelJob(activeJobId)}
                  className="inline-flex items-center gap-1.5 rounded-sm border border-rose-500/40 bg-rose-500/10 px-3 py-1 text-[11px] text-rose-200 hover:bg-rose-500/20 disabled:cursor-not-allowed disabled:opacity-60"
                >
                  <XCircle className="h-3.5 w-3.5" aria-hidden="true" />
                  {cancelling ? t("common.cancelling") : t("common.cancel")}
                </button>
              )}
            </div>
          )}
          <div className="flex justify-between text-xs text-zinc-300">
            <span>
              {t("views.archive.progressPhase", { phase: localizeJobPhase(t, progress.phase) })}
            </span>
            <span>{pct}%</span>
          </div>
          <div className="h-2 w-full overflow-hidden rounded-sm bg-[color:var(--surface-plate)]">
            <div
              className="h-full bg-amber-500 transition-[width] duration-200 cold-progress-shimmer"
              style={{ width: `${pct}%` }}
            />
          </div>
          <p className="truncate text-xs text-zinc-400">
            {t("views.archive.progressStats", {
              processed: formatBytes(progress.bytesProcessed),
              total: formatBytes(progress.totalBytes),
              speed: formatBytes(progress.bytesPerSec),
              eta: formatDuration(t, progress.etaSeconds),
            })}{" "}
            · {progress.currentFile}
          </p>
        </div>
      )}

      {error && (
        <div className="rounded-sm border border-rose-500/40 bg-rose-500/10 p-3 text-xs text-rose-300">
          {t("common.errorPrefix")}: {error}
        </div>
      )}

      {singleResult && (
        <div className="space-y-1 rounded-md border border-emerald-500/40 bg-emerald-500/10 p-4 text-xs text-emerald-200">
          <div className="flex items-center gap-2 font-semibold">
            <CheckCircle2 className="h-4 w-4 text-emerald-400" aria-hidden="true" />
            <span>{t("views.archive.completedTitle")}</span>
          </div>
          <p className="font-mono">
            {t("views.archive.completedBody", {
              volumes: singleResult.volumeCount,
              hash: singleResult.streamBlake3,
            })}
          </p>
          <p>{t("views.archive.selectedCompressionLevel", {
            level: singleResult.manifest.archive.compression_level,
          })}</p>
        </div>
      )}

      {vaultResult && (
        <div className="space-y-1 rounded-md border border-emerald-500/40 bg-emerald-500/10 p-4 text-xs text-emerald-200">
          <div className="flex items-center gap-2 font-semibold">
            <CheckCircle2 className="h-4 w-4 text-emerald-400" aria-hidden="true" />
            <span>{t("views.archive.vaultCompletedTitle")}</span>
          </div>
          <p className="font-mono">
            {t("views.archive.vaultCompletedBody", {
              label: vaultResult.vaultLabel,
              count: vaultResult.totalGamesInVault,
              compressed: formatBytes(vaultResult.totalCompressedBytes),
            })}
          </p>
        </div>
      )}
    </>
  );
}
