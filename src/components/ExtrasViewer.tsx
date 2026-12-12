import { BookOpen, ChevronLeft, ChevronRight, FileText } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  formatBytes,
  readArchiveExtraPreview,
  type ExtraFileEntry,
  type ExtraPreviewDto,
} from "../types/ipc";
import { MiniProgressBar } from "./MiniProgressBar";

interface ExtrasViewerProps {
  volumeOnePath: string;
  extras: ExtraFileEntry[];
}

export function ExtrasViewer({ volumeOnePath, extras }: ExtrasViewerProps) {
  const { t } = useTranslation();
  const [index, setIndex] = useState(0);
  const [preview, setPreview] = useState<ExtraPreviewDto | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const active = extras[index] ?? null;

  useEffect(() => {
    setIndex(0);
  }, [volumeOnePath, extras.length]);

  useEffect(() => {
    if (!active || !volumeOnePath) {
      setPreview(null);
      return;
    }
    let cancelled = false;
    setPreview(null);
    setError(null);
    setLoading(true);
    void readArchiveExtraPreview(volumeOnePath, active.relativePath)
      .then((res) => {
        if (!cancelled) setPreview(res);
      })
      .catch((err) => {
        if (!cancelled) setError(err instanceof Error ? err.message : String(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [volumeOnePath, active]);

  if (extras.length === 0) {
    return (
      <div className="rounded-sm border border-dashed border-white/15 bg-[color:var(--surface-base)] p-4 text-xs text-zinc-400">
        {t("views.restore.extrasEmpty")}
      </div>
    );
  }

  return (
    <div className="space-y-3 rounded-md border border-white/10 bg-[color:var(--surface-panel)] p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2 text-xs font-semibold text-white">
          <BookOpen className="h-4 w-4 text-amber-400" aria-hidden="true" />
          <span>{t("views.restore.extrasTitle")}</span>
          <span className="font-mono text-zinc-400">
            ({index + 1}/{extras.length})
          </span>
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            disabled={index <= 0}
            onClick={() => setIndex((i) => Math.max(0, i - 1))}
            aria-label={t("views.restore.prevExtra")}
            className="inline-flex cursor-pointer items-center justify-center rounded-sm border border-white/20 bg-[color:var(--surface-plate)] px-2.5 py-1.5 text-xs text-zinc-100 shadow-xs transition-all duration-150 enabled:hover:border-amber-400/80 enabled:hover:bg-amber-500/15 enabled:hover:text-white enabled:active:translate-y-px disabled:cursor-not-allowed disabled:opacity-40"
          >
            <ChevronLeft className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
          <button
            type="button"
            disabled={index >= extras.length - 1}
            onClick={() => setIndex((i) => Math.min(extras.length - 1, i + 1))}
            aria-label={t("views.restore.nextExtra")}
            className="inline-flex cursor-pointer items-center justify-center rounded-sm border border-white/20 bg-[color:var(--surface-plate)] px-2.5 py-1.5 text-xs text-zinc-100 shadow-xs transition-all duration-150 enabled:hover:border-amber-400/80 enabled:hover:bg-amber-500/15 enabled:hover:text-white enabled:active:translate-y-px disabled:cursor-not-allowed disabled:opacity-40"
          >
            <ChevronRight className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        </div>
      </div>

      {active && (
        <div className="flex items-center justify-between rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-1.5 font-mono text-xs">
          <span className="truncate font-medium text-amber-300">{active.fileName}</span>
          <span className="shrink-0 text-zinc-400">{formatBytes(active.sizeBytes)}</span>
        </div>
      )}
      {active?.note && (
        <div className="rounded-sm border border-amber-500/30 bg-amber-500/10 p-3 text-xs text-amber-100 whitespace-pre-wrap">
          <strong>{t("views.restore.extraNote")}:</strong> {active.note}
        </div>
      )}

      {loading ? (
        <MiniProgressBar label={t("progress.actions.loadingExtraPreview")} size="xs" />
      ) : error ? (
        <p role="alert" className="rounded-sm border border-rose-500/40 bg-rose-500/10 p-3 text-xs text-rose-200">
          {t("views.restore.extraPreviewError", { error })}
        </p>
      ) : preview?.mimeType.startsWith("image/") && preview.dataUrl ? (
        <img
          src={preview.dataUrl}
          alt={active?.fileName ?? t("views.restore.extraFallback")}
          className="max-h-80 w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] object-contain"
        />
      ) : preview?.mimeType === "application/pdf" && preview.dataUrl ? (
        <div className="space-y-1.5">
          <iframe
            title={active?.fileName ?? t("views.restore.pdfManualFallback")}
            src={preview.dataUrl}
            className="h-80 w-full rounded-sm border border-white/10 bg-white"
          />
          <p className="text-[11px] text-zinc-400">{t("views.restore.pdfPreviewHint")}</p>
        </div>
      ) : preview?.textContent !== null && preview?.textContent !== undefined ? (
        <pre className="max-h-72 overflow-auto rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3 font-mono text-xs whitespace-pre-wrap text-zinc-200">
          {preview.textContent}
        </pre>
      ) : (
        <div className="flex items-center gap-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-4 text-xs text-zinc-300">
          <FileText className="h-4 w-4 text-zinc-400" aria-hidden="true" />
          <span>{active?.mimeType}</span>
        </div>
      )}
    </div>
  );
}
