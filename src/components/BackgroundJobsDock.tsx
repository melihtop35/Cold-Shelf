import {
  AlertCircle,
  Archive,
  CheckCircle2,
  Disc3,
  HardDriveDownload,
  Layers,
  X,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { formatBytes, type JobProgressEvent } from "../types/ipc";
import type {
  BackgroundArchiveJob,
  BackgroundJobStatus,
  BackgroundRestoreJob,
} from "../types/backgroundJobs";
import { formatDuration, localizeJobPhase } from "../utils/i18nFormat";

interface BackgroundJobsDockProps {
  archiveJob: BackgroundArchiveJob | null;
  restoreJob: BackgroundRestoreJob | null;
  drawerMode: null | "archive" | "restore";
  onOpenArchive: () => void;
  onOpenRestore: () => void;
  onDismissArchive: () => void;
  onDismissRestore: () => void;
}

interface JobCardProps {
  tone: "amber" | "emerald";
  status: BackgroundJobStatus;
  cancelling: boolean;
  isVault: boolean;
  swapRequired: boolean;
  title: string;
  label: string;
  progress: JobProgressEvent | null;
  error: string | null;
  onOpen: () => void;
  onDismiss: () => void;
}

function JobCard({
  tone,
  status,
  cancelling,
  isVault,
  swapRequired,
  title,
  label,
  progress,
  error,
  onOpen,
  onDismiss,
}: JobCardProps) {
  const { t } = useTranslation();

  const totalBytes = progress?.totalBytes ?? 0;
  const pct =
    progress && totalBytes > 0
      ? Math.min(100, Math.round((progress.bytesProcessed / totalBytes) * 100))
      : null;

  const borderClass =
    status === "error"
      ? "border-rose-500/45 bg-[#12151C]/95 hover:border-rose-400"
      : status === "completed"
        ? "border-emerald-500/45 bg-[#12151C]/95 hover:border-emerald-400"
        : swapRequired
          ? "border-amber-400/70 bg-[#12151C]/95 hover:border-amber-300"
          : tone === "amber"
            ? "border-amber-500/45 bg-[#12151C]/95 hover:border-amber-400"
            : "border-emerald-500/45 bg-[#12151C]/95 hover:border-emerald-400";

  const accentTextClass =
    status === "error"
      ? "text-rose-300"
      : status === "completed"
        ? "text-emerald-300"
        : tone === "amber"
          ? "text-amber-300"
          : "text-emerald-300";

  const barBgClass = tone === "amber" ? "bg-amber-950/60" : "bg-emerald-950/60";
  const barFillClass = tone === "amber" ? "bg-amber-400" : "bg-emerald-400";

  const Icon =
    status === "error"
      ? AlertCircle
      : status === "completed"
        ? CheckCircle2
        : swapRequired
          ? Disc3
          : tone === "emerald"
            ? HardDriveDownload
            : isVault
              ? Layers
              : Archive;

  const telemetryLine =
    status === "running"
      ? cancelling
        ? t("backgroundJobs.cancelling")
        : progress && totalBytes > 0
          ? `${localizeJobPhase(t, progress.phase)} · ${
              progress.bytesPerSec > 0
                ? t("views.archive.progressStats", {
                    processed: formatBytes(progress.bytesProcessed),
                    total: formatBytes(totalBytes),
                    speed: formatBytes(progress.bytesPerSec),
                    eta: formatDuration(t, progress.etaSeconds),
                  })
                : `${formatBytes(progress.bytesProcessed)} / ${formatBytes(totalBytes)}`
            }`
          : progress
            ? localizeJobPhase(t, progress.phase)
            : t("progress.actions.preparingJob")
      : status === "error" && error
        ? error
        : t("backgroundJobs.clickToViewDetails");

  return (
    <div
      className={`relative rounded-md border shadow-2xl backdrop-blur-md transition-colors ${borderClass}`}
    >
      <button
        type="button"
        onClick={onOpen}
        className="flex w-full flex-col gap-2 p-3 pr-8 text-left focus:outline-none"
      >
        <div className="flex items-center justify-between gap-2">
          <span className={`inline-flex items-center gap-1.5 font-mono text-[11px] font-semibold ${accentTextClass}`}>
            <Icon
              className={`h-3.5 w-3.5 shrink-0 ${
                status === "running" && swapRequired ? "animate-pulse" : ""
              }`}
              aria-hidden="true"
            />
            <span>{title}</span>
          </span>
          {status === "running" && pct !== null && (
            <span className={`font-mono text-[11px] font-bold ${accentTextClass}`}>
              {pct}%
            </span>
          )}
        </div>

        <p className="truncate text-xs font-bold text-white">{label}</p>

        {status === "running" && (
          <div className={`h-1.5 w-full overflow-hidden rounded-full ${barBgClass}`}>
            {pct !== null ? (
              <div
                className={`h-full rounded-full transition-[width] duration-200 cold-progress-shimmer ${barFillClass}`}
                style={{ width: `${pct}%` }}
              />
            ) : (
              <div className={`h-full rounded-full cold-progress-indeterminate ${barFillClass}`} />
            )}
          </div>
        )}

        <p className="truncate font-mono text-[10px] text-zinc-400">{telemetryLine}</p>
        <p className={`font-mono text-[10px] font-semibold ${accentTextClass}`}>
          {t(status === "running" ? "backgroundJobs.clickToOpen" : "backgroundJobs.clickToViewDetails")}
        </p>
      </button>

      {status !== "running" && (
        <button
          type="button"
          aria-label={t("backgroundJobs.dismiss")}
          onClick={onDismiss}
          className="absolute right-2 top-2 rounded-sm p-1 text-zinc-400 hover:bg-white/10 hover:text-white"
        >
          <X className="h-3.5 w-3.5" aria-hidden="true" />
        </button>
      )}
    </div>
  );
}

export function BackgroundJobsDock({
  archiveJob,
  restoreJob,
  drawerMode,
  onOpenArchive,
  onOpenRestore,
  onDismissArchive,
  onDismissRestore,
}: BackgroundJobsDockProps) {
  const { t } = useTranslation();

  const showArchive = Boolean(archiveJob && drawerMode !== "archive");
  const showRestore = Boolean(restoreJob && drawerMode !== "restore");

  if (!showArchive && !showRestore) {
    return null;
  }

  return (
    <aside
      role="region"
      aria-label={t("backgroundJobs.dockAriaLabel")}
      className="fixed bottom-12 right-5 z-30 flex w-80 max-w-[calc(100vw-2.5rem)] flex-col gap-2.5"
    >
      {showArchive && archiveJob && (
        <JobCard
          tone="amber"
          status={archiveJob.status}
          cancelling={archiveJob.cancelling}
          isVault={archiveJob.kind === "vault"}
          swapRequired={false}
          title={
            archiveJob.status === "completed"
              ? t("backgroundJobs.archiveCompleted")
              : archiveJob.status === "error"
                ? t("backgroundJobs.archiveFailed")
                : archiveJob.kind === "vault"
                  ? t("backgroundJobs.vaultArchiving")
                  : t("backgroundJobs.archiving")
          }
          label={archiveJob.label}
          progress={archiveJob.progress}
          error={archiveJob.error}
          onOpen={onOpenArchive}
          onDismiss={onDismissArchive}
        />
      )}

      {showRestore && restoreJob && (
        <JobCard
          tone="emerald"
          status={restoreJob.status}
          cancelling={restoreJob.cancelling}
          isVault={false}
          swapRequired={Boolean(restoreJob.swapPrompt)}
          title={
            restoreJob.status === "completed"
              ? t("backgroundJobs.restoreCompleted")
              : restoreJob.status === "error"
                ? t("backgroundJobs.restoreFailed")
                : restoreJob.swapPrompt
                  ? t("backgroundJobs.swapRequired")
                  : t("backgroundJobs.restoring")
          }
          label={restoreJob.label}
          progress={restoreJob.progress}
          error={restoreJob.error}
          onOpen={onOpenRestore}
          onDismiss={onDismissRestore}
        />
      )}
    </aside>
  );
}
