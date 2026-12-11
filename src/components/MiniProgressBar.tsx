import { useTranslation } from "react-i18next";
import { formatBytes, type TaskProgressPayload } from "../types/ipc";

interface MiniProgressBarProps {
  label: string;
  detail?: string | null;
  current?: number;
  total?: number;
  tone?: "amber" | "emerald" | "sky" | "rose";
  size?: "xs" | "sm";
  formatAsBytes?: boolean;
  className?: string;
}

const TONE_FILL: Record<NonNullable<MiniProgressBarProps["tone"]>, string> = {
  amber: "bg-amber-500",
  emerald: "bg-emerald-500",
  sky: "bg-sky-400",
  rose: "bg-rose-500",
};

const TONE_TEXT: Record<NonNullable<MiniProgressBarProps["tone"]>, string> = {
  amber: "text-amber-300",
  emerald: "text-emerald-300",
  sky: "text-sky-200",
  rose: "text-rose-200",
};

export function MiniProgressBar({
  label,
  detail,
  current,
  total,
  tone = "amber",
  size = "sm",
  formatAsBytes = false,
  className = "",
}: MiniProgressBarProps) {
  const isDeterminate =
    typeof total === "number" && total > 0 && typeof current === "number" && current >= 0;
  const pct = isDeterminate ? Math.min(100, Math.max(0, Math.round((current / total) * 100))) : 0;
  const trackHeight = size === "xs" ? "h-1" : "h-1.5";

  const countBadge = isDeterminate
    ? formatAsBytes
      ? `${pct}% · ${formatBytes(current)} / ${formatBytes(total)}`
      : `${pct}% (${current}/${total})`
    : null;

  return (
    <div
      role="progressbar"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={isDeterminate ? pct : undefined}
      className={`space-y-1.5 ${className}`}
    >
      <div className="flex items-center justify-between gap-2 text-[11px]">
        <span className={`truncate font-medium ${TONE_TEXT[tone]}`}>{label}</span>
        {(countBadge || detail) && (
          <span className="shrink-0 truncate font-mono text-[10px] text-zinc-400">
            {countBadge && detail ? `${countBadge} · ${detail}` : countBadge || detail}
          </span>
        )}
      </div>
      <div className={`${trackHeight} w-full overflow-hidden rounded-full bg-white/10`}>
        {isDeterminate ? (
          <div
            className={`h-full rounded-full transition-[width] duration-200 cold-progress-shimmer ${TONE_FILL[tone]}`}
            style={{ width: `${pct}%` }}
          />
        ) : (
          <div className={`h-full rounded-full cold-progress-indeterminate ${TONE_FILL[tone]}`} />
        )}
      </div>
    </div>
  );
}

export function formatTaskProgressText(
  t: ReturnType<typeof useTranslation>["t"],
  ev: TaskProgressPayload | null,
  fallbackLabel: string,
): { label: string; detail: string | null; current?: number; total?: number } {
  if (!ev) {
    return { label: fallbackLabel, detail: null };
  }
  const stageLabel = ev.stage
    ? t(`progress.stages.${ev.stage}`, { defaultValue: fallbackLabel })
    : fallbackLabel;

  let detail: string | null = ev.currentItem ? ev.currentItem : null;
  if (!detail && ev.total === 0 && ev.current > 0 && ev.stage === "scanning_files") {
    detail = t("progress.filesScanned", { count: ev.current });
  }
  return {
    label: stageLabel,
    detail,
    current: ev.total > 0 ? ev.current : undefined,
    total: ev.total > 0 ? ev.total : undefined,
  };
}
