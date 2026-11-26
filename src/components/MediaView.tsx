import { CheckCircle2, Disc3, HardDrive, RefreshCw, ShieldCheck } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  formatBytes,
  inspectColdShelfMedia,
  verifyArchive,
  type ArchiveManifest,
  type StorageDeviceDto,
  type VerifyReport,
} from "../types/ipc";

interface MediaViewProps {
  devices: StorageDeviceDto[];
  onRefresh: () => void;
  onRestorePath: (path: string) => void;
}

export function MediaView({ devices, onRefresh, onRestorePath }: MediaViewProps) {
  const { t } = useTranslation();
  const [inspectPath, setInspectPath] = useState("");
  const [inspected, setInspected] = useState<{ path: string; manifest: ArchiveManifest } | null>(
    null,
  );
  const [verifyReport, setVerifyReport] = useState<VerifyReport | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function handleInspect(e: React.FormEvent) {
    e.preventDefault();
    setError(null);
    setVerifyReport(null);
    try {
      const m = await inspectColdShelfMedia(inspectPath.trim());
      setInspected({ path: inspectPath.trim(), manifest: m });
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleVerify(path: string) {
    setError(null);
    setVerifyReport(null);
    try {
      const report = await verifyArchive(path);
      setVerifyReport(report);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  return (
    <div className="space-y-5">
      <form
        onSubmit={handleInspect}
        className="flex flex-wrap items-end gap-3 rounded-2xl border border-slate-800 bg-slate-900/60 p-4"
      >
        <label className="min-w-64 flex-1 space-y-1 text-xs text-slate-300">
          <span>{t("views.media.inspectLabel")}</span>
          <input
            required
            value={inspectPath}
            onChange={(e) => setInspectPath(e.target.value)}
            placeholder={t("views.media.inspectPlaceholder")}
            className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white placeholder:text-slate-500"
          />
        </label>
        <button
          type="submit"
          className="rounded-xl bg-sky-500 px-4 py-2 text-xs font-semibold text-slate-950"
        >
          {t("views.media.inspectButton")}
        </button>
        <button
          type="button"
          onClick={onRefresh}
          className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-900 px-3.5 py-2 text-xs font-medium text-slate-200 hover:bg-slate-800"
        >
          <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
          {t("common.refresh")}
        </button>
      </form>

      {error && (
        <div className="rounded-xl border border-rose-500/40 bg-rose-500/10 p-3 text-xs text-rose-300">
          {t("common.errorPrefix")}: {error}
        </div>
      )}

      {verifyReport && (
        <div className="flex items-center gap-2 rounded-xl border border-emerald-500/40 bg-emerald-500/10 p-3 text-xs text-emerald-200">
          <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" aria-hidden="true" />
          <span>
            {t("views.media.verifiedOk", {
              files: verifyReport.verifiedFiles,
              volumes: verifyReport.volumeCount,
            })}
          </span>
        </div>
      )}

      {inspected && (
        <article className="flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-sky-500/40 bg-sky-500/10 p-4">
          <div className="space-y-1">
            <h3 className="text-sm font-semibold text-white">{inspected.manifest.game.title}</h3>
            <p className="text-xs text-slate-300">
              {t(`stores.${inspected.manifest.game.store}`)} ·{" "}
              {t("views.media.volumeBadge", {
                index: inspected.manifest.volume.index,
                total: inspected.manifest.volume.total,
              })}{" "}
              · {formatBytes(inspected.manifest.archive.compressed_size_bytes)}
            </p>
          </div>
          <div className="flex gap-2">
            <button
              type="button"
              onClick={() => handleVerify(inspected.path)}
              className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-900 px-3 py-2 text-xs font-medium text-slate-200"
            >
              <ShieldCheck className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
              {t("views.media.verifyButton")}
            </button>
            <button
              type="button"
              onClick={() => onRestorePath(inspected.path)}
              className="rounded-xl bg-sky-500 px-3.5 py-2 text-xs font-semibold text-slate-950"
            >
              {t("views.media.restoreAction")}
            </button>
          </div>
        </article>
      )}

      {devices.length === 0 ? (
        <div className="rounded-2xl border border-dashed border-slate-800 bg-slate-900/40 p-8 text-center text-xs text-slate-400">
          {t("views.media.noDevices")}
        </div>
      ) : (
        <div className="grid gap-4 md:grid-cols-2">
          {devices.map((dev) => {
            const usedPct =
              dev.totalBytes > 0
                ? Math.min(100, Math.round(((dev.totalBytes - dev.freeBytes) / dev.totalBytes) * 100))
                : 0;
            return (
              <article
                key={dev.mountPath}
                className="flex flex-col justify-between rounded-2xl border border-slate-800 bg-slate-900/70 p-4"
              >
                <div className="space-y-3">
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex items-center gap-2.5">
                      {dev.manifest ? (
                        <Disc3 className="h-5 w-5 text-sky-400" aria-hidden="true" />
                      ) : (
                        <HardDrive className="h-5 w-5 text-slate-400" aria-hidden="true" />
                      )}
                      <div>
                        <h3 className="text-sm font-semibold text-white">{dev.label}</h3>
                        <p className="text-xs text-slate-400">
                          {dev.mountPath} · {dev.fileSystem || t("common.unknown")}
                        </p>
                      </div>
                    </div>
                    <span className="rounded-md border border-slate-700 bg-slate-800 px-2 py-0.5 text-[11px] text-slate-300">
                      {dev.isRemovable
                        ? t("views.media.removableBadge")
                        : t("views.media.fixedBadge")}
                    </span>
                  </div>

                  <div>
                    <div className="h-2 w-full overflow-hidden rounded-full bg-slate-800">
                      <div
                        className="h-full rounded-full bg-sky-500"
                        style={{ width: `${usedPct}%` }}
                      />
                    </div>
                    <p className="mt-1 text-xs text-slate-400">
                      {t("views.media.freeSpace", {
                        free: formatBytes(dev.freeBytes),
                        total: formatBytes(dev.totalBytes),
                      })}
                    </p>
                  </div>

                  {dev.manifest && (
                    <div className="rounded-xl border border-sky-500/30 bg-sky-500/10 p-3">
                      <div className="flex items-center justify-between gap-2">
                        <p className="text-sm font-semibold text-sky-200">
                          {dev.manifest.gameTitle}
                        </p>
                        <span className="text-xs text-sky-300">
                          {t("views.media.volumeBadge", {
                            index: dev.manifest.volumeIndex,
                            total: dev.manifest.totalVolumes,
                          })}
                        </span>
                      </div>
                      <div className="mt-3 flex gap-2">
                        <button
                          type="button"
                          onClick={() => handleVerify(dev.mountPath)}
                          className="rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs text-slate-200"
                        >
                          {t("views.media.verifyButton")}
                        </button>
                        <button
                          type="button"
                          onClick={() => onRestorePath(dev.mountPath)}
                          className="rounded-lg bg-sky-500 px-3 py-1.5 text-xs font-semibold text-slate-950"
                        >
                          {t("views.media.restoreAction")}
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              </article>
            );
          })}
        </div>
      )}
    </div>
  );
}
