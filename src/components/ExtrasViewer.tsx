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
    setLoading(true);
    void readArchiveExtraPreview(volumeOnePath, active.relativePath)
      .then((res) => {
        if (!cancelled) setPreview(res);
      })
      .catch(() => {
        if (!cancelled) setPreview(null);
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
      <div className="rounded-sm border border-dashed border-white/15 bg-[#090A0D] p-4 text-xs text-zinc-400">
        {t("views.restore.extrasEmpty")}
      </div>
    );
  }

  return (
    <div className="space-y-3 rounded-md border border-white/10 bg-[#111318] p-4">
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
            className="rounded-sm border border-white/15 bg-[#090A0D] px-2 py-1 text-xs text-zinc-200 disabled:opacity-40"
          >
            <ChevronLeft className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
          <button
            type="button"
            disabled={index >= extras.length - 1}
            onClick={() => setIndex((i) => Math.min(extras.length - 1, i + 1))}
            aria-label={t("views.restore.nextExtra")}
            className="rounded-sm border border-white/15 bg-[#090A0D] px-2 py-1 text-xs text-zinc-200 disabled:opacity-40"
          >
            <ChevronRight className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        </div>
      </div>

      {active && (
        <div className="flex items-center justify-between rounded-sm border border-white/10 bg-[#090A0D] px-3 py-1.5 font-mono text-xs">
          <span className="truncate font-medium text-amber-300">{active.fileName}</span>
          <span className="shrink-0 text-zinc-400">{formatBytes(active.sizeBytes)}</span>
        </div>
      )}

      {loading ? (
        <MiniProgressBar label={t("progress.actions.loadingExtraPreview")} size="xs" />
      ) : preview?.mimeType.startsWith("image/") && preview.dataUrl ? (
        <img
          src={preview.dataUrl}
          alt={active?.fileName ?? t("views.restore.extraFallback")}
          className="max-h-80 w-full rounded-sm border border-white/10 bg-[#090A0D] object-contain"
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
        <pre className="max-h-72 overflow-auto rounded-sm border border-white/10 bg-[#090A0D] p-3 font-mono text-xs whitespace-pre-wrap text-zinc-200">
          {preview.textContent}
        </pre>
      ) : (
        <div className="flex items-center gap-2 rounded-sm border border-white/10 bg-[#090A0D] p-4 text-xs text-zinc-300">
          <FileText className="h-4 w-4 text-zinc-400" aria-hidden="true" />
          <span>{active?.mimeType}</span>
        </div>
      )}
    </div>
  );
}
