import { useTranslation } from "react-i18next";
import { formatBytes, type SaveRestorePreview } from "../types/ipc";

export interface CloudConflictPanelProps {
  preview: SaveRestorePreview;
  cloudReviewed: boolean;
  busy: boolean;
  confirmDisabled?: boolean;
  onCloudReviewedChange: (checked: boolean) => void;
  onChooseSeparateTarget: () => void;
  onConfirm: () => void;
  onCancel: () => void;
  secondaryButtonClass: string;
}

export function CloudConflictPanel({
  preview,
  cloudReviewed,
  busy,
  confirmDisabled = false,
  onCloudReviewedChange,
  onChooseSeparateTarget,
  onConfirm,
  onCancel,
  secondaryButtonClass,
}: CloudConflictPanelProps) {
  const { t } = useTranslation();
  const report = preview.cloudReport;

  const riskBadgeClass =
    report?.riskLevel === "high"
      ? "border-rose-400/50 bg-rose-500/20 text-rose-200"
      : report?.riskLevel === "medium"
        ? "border-amber-400/50 bg-amber-500/20 text-amber-200"
        : "border-white/20 bg-white/10 text-zinc-200";

  const riskLabelKey =
    report?.riskLevel === "high"
      ? "saveCloudConflict.riskHigh"
      : report?.riskLevel === "medium"
        ? "saveCloudConflict.riskMedium"
        : "saveCloudConflict.riskUnknown";

  const recovery = preview.recovery;
  const recoveryBlocked =
    recovery?.hasSufficientSpace === false ||
    recovery?.supportsHardLinks === false ||
    recovery?.supportsRollback === false;

  return (
    <div className="space-y-2 rounded border border-amber-500/40 p-3 text-xs">
      <p className="text-amber-200">{t("saveProtection.restoreWarning")}</p>
      <p className="break-all font-mono text-[11px] text-zinc-200">
        {t("saveProtection.target")}: {preview.target}
      </p>
      {recovery && (
        <div className="space-y-1 rounded-sm border border-white/10 bg-[color:var(--surface-base)]/70 p-2 text-[11px] text-zinc-200">
          <p className="font-mono">
            {t("gameRestorePreview.spaceSummary", {
              required: formatBytes(recovery.requiredBytes),
              available:
                recovery.availableBytes !== null
                  ? formatBytes(recovery.availableBytes)
                  : t("gameRestorePreview.unknownSpace"),
              fs: recovery.filesystemType || t("gameRestorePreview.unknownFs"),
            })}
          </p>
          {recovery.hasSufficientSpace === false && (
            <p role="alert" className="font-semibold text-rose-300">
              {t("gameRestorePreview.insufficientSpace", {
                required: formatBytes(recovery.requiredBytes),
                available: formatBytes(recovery.availableBytes ?? 0),
              })}
            </p>
          )}
          {recovery.supportsRollback && recovery.supportsHardLinks ? (
            <p className="text-emerald-300">{t("gameRestorePreview.recoverySupported")}</p>
          ) : (
            <p role="alert" className="text-amber-300">
              {t("gameRestorePreview.recoveryUnsupported", {
                reason:
                  recovery.unsupportedReason || t("gameRestorePreview.unknownFs"),
              })}
            </p>
          )}
        </div>
      )}
      <p>{t("saveProtection.filesToRestore")}</p>
      <ul className="max-h-40 list-inside list-disc overflow-auto break-all font-mono text-[11px]">
        {preview.files.map((file) => (
          <li key={file}>{file}</li>
        ))}
      </ul>
      <p>
        {t("saveProtection.conflicts")}: {preview.conflicts.length}
      </p>
      <ul className="max-h-40 list-inside list-disc overflow-auto break-all font-mono text-[11px]">
        {preview.conflicts.map((file) => (
          <li key={file}>{file}</li>
        ))}
      </ul>

      {report && (
        <div
          data-testid="cloud-conflict-report"
          className="space-y-2 rounded-sm border border-amber-400/30 bg-amber-500/[0.06] p-2.5"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-semibold text-amber-100">
              {t("saveCloudConflict.title")}
            </span>
            <span className={`rounded-sm border px-2 py-0.5 text-[10px] font-semibold uppercase ${riskBadgeClass}`}>
              {t(riskLabelKey)}
            </span>
          </div>

          {!report.remoteServerChecked && (
            <p className="text-[11px] text-zinc-300">
              {t("saveCloudConflict.remoteNotChecked")}
            </p>
          )}

          {report.cloudClientRunning && (
            <p className="font-medium text-amber-200">
              {t("saveCloudConflict.runningClient", {
                client: report.cloudClientRunning,
              })}
            </p>
          )}

          {report.signals.length > 0 && (
            <ul className="space-y-1.5">
              {report.signals.map((signal, idx) => (
                <li
                  key={`${signal.kind}-${idx}`}
                  className="rounded-sm border border-white/10 bg-[color:var(--surface-base)]/70 p-2"
                >
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span className="rounded bg-amber-500/20 px-1.5 py-0.5 text-[10px] font-semibold text-amber-200">
                      {signal.storeOrProvider}
                    </span>
                    <span className="font-medium text-zinc-100">
                      {t(signal.summaryKey)}
                    </span>
                  </div>
                  {signal.affectedFiles.length > 0 && (
                    <p className="mt-1 break-all font-mono text-[10px] text-amber-100/90">
                      {t("saveCloudConflict.affectedFiles")}: {signal.affectedFiles.join(", ")}
                    </p>
                  )}
                  {signal.evidence.length > 0 && (
                    <ul className="mt-1 space-y-0.5 text-[10px] text-zinc-400">
                      {signal.evidence.map((ev, evIdx) => (
                        <li key={`${ev.label}-${evIdx}`} className="break-all font-mono">
                          {ev.label}
                          {ev.detail ? ` (${ev.detail})` : ""}
                          {ev.path ? ` — ${ev.path}` : ""}
                        </li>
                      ))}
                    </ul>
                  )}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}

      <p className="text-amber-200">{t("saveCloudRisk.unknown")}</p>
      {preview.steamCloudPath && (
        <p className="text-amber-200">{t("steamCloudPathHint")}</p>
      )}

      <label
        className={`-mx-2 flex select-none items-start gap-2 rounded-sm border border-transparent px-2 py-1.5 transition-colors ${
          busy
            ? "cursor-not-allowed opacity-60"
            : "cursor-pointer hover:border-amber-400/30 hover:bg-amber-500/10 hover:text-amber-100"
        }`}
      >
        <input
          type="checkbox"
          checked={cloudReviewed}
          disabled={busy}
          onChange={(event) => onCloudReviewedChange(event.target.checked)}
          className="mt-0.5 cursor-pointer accent-amber-500 disabled:cursor-not-allowed"
        />
        <span>{t("saveCloudRisk.confirm")}</span>
      </label>

      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          disabled={busy || confirmDisabled || !cloudReviewed || recoveryBlocked}
          onClick={onConfirm}
          className="inline-flex cursor-pointer items-center justify-center gap-1.5 rounded-sm border border-amber-300/40 bg-amber-500 px-3.5 py-2 text-xs font-bold text-zinc-950 shadow-sm transition-all duration-150 enabled:hover:bg-amber-400 enabled:hover:shadow-[0_0_14px_rgba(245,158,11,0.35)] enabled:active:translate-y-px disabled:cursor-not-allowed disabled:border-white/10 disabled:opacity-45"
        >
          {t("saveProtection.restoreConfirm")}
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={onChooseSeparateTarget}
          className={secondaryButtonClass}
        >
          {t("saveCloudConflict.chooseSeparateTarget")}
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={onCancel}
          className={secondaryButtonClass}
        >
          {t("common.cancel")}
        </button>
      </div>
    </div>
  );
}
