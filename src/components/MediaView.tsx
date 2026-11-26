import { CheckCircle2, Disc3, HardDrive, Layers, Lock, RefreshCw, ShieldAlert, ShieldCheck, Sparkles, Wrench } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  formatBytes,
  inspectColdShelfMedia,
  inspectColdShelfVault,
  previewSyncBack,
  repairShelfVolume,
  runSyncBack,
  scanShelfHealth,
  verifyArchive,
  type ArchiveManifest,
  type GameEntry,
  type ShelfHealthReport,
  type ShelfRepairReport,
  type StorageDeviceDto,
  type SyncBackPlan,
  type SyncBackResult,
  type VaultSummary,
  type VerifyReport,
} from "../types/ipc";

interface MediaViewProps {
  devices: StorageDeviceDto[];
  installedGames: GameEntry[];
  defaultCompressionLevel: number;
  initialInspectPath?: string;
  onRefresh: () => void;
  onRestorePath: (path: string) => void;
  onPreviewRitual?: (device: StorageDeviceDto) => void;
}

export function MediaView({
  devices,
  installedGames,
  defaultCompressionLevel,
  initialInspectPath,
  onRefresh,
  onRestorePath,
  onPreviewRitual,
}: MediaViewProps) {
  const { t } = useTranslation();
  const [inspectPath, setInspectPath] = useState(initialInspectPath ?? "");

  useEffect(() => {
    if (initialInspectPath) {
      setInspectPath(initialInspectPath);
    }
  }, [initialInspectPath]);
  const [inspected, setInspected] = useState<{ path: string; manifest: ArchiveManifest } | null>(
    null,
  );
  const [inspectedVault, setInspectedVault] = useState<VaultSummary | null>(null);
  const [verifyReport, setVerifyReport] = useState<VerifyReport | null>(null);
  const [healthReport, setHealthReport] = useState<ShelfHealthReport | null>(null);
  const [repairReport, setRepairReport] = useState<ShelfRepairReport | null>(null);
  const [syncGameKey, setSyncGameKey] = useState("");
  const [syncPlan, setSyncPlan] = useState<SyncBackPlan | null>(null);
  const [syncResult, setSyncResult] = useState<SyncBackResult | null>(null);
  const [busyAction, setBusyAction] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function handleInspect(e: React.FormEvent) {
    e.preventDefault();
    setError(null);
    setInspected(null);
    setInspectedVault(null);
    setVerifyReport(null);
    setHealthReport(null);
    setRepairReport(null);
    setSyncPlan(null);
    setSyncResult(null);
    const trimmed = inspectPath.trim();
    try {
      const m = await inspectColdShelfMedia(trimmed);
      setInspected({ path: trimmed, manifest: m });
      const matching = installedGames.find(
        (g) => g.store === m.game.store && g.storeAppId === m.game.store_app_id,
      );
      if (matching) {
        setSyncGameKey(`${matching.store}:${matching.storeAppId}`);
      }
    } catch {
      try {
        const v = await inspectColdShelfVault(trimmed);
        setInspectedVault(v);
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      }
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

  async function handleScanHealth(path: string) {
    setError(null);
    setRepairReport(null);
    setBusyAction(true);
    try {
      const report = await scanShelfHealth(path);
      setHealthReport(report);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(false);
    }
  }

  async function handleRepairBitRot(path: string) {
    setError(null);
    setBusyAction(true);
    try {
      const rep = await repairShelfVolume(path);
      setRepairReport(rep);
      const refreshed = await scanShelfHealth(path);
      setHealthReport(refreshed);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(false);
    }
  }

  const selectedSyncGame = installedGames.find(
    (g) => `${g.store}:${g.storeAppId}` === syncGameKey,
  );

  async function handlePreviewSync(vol1Path: string) {
    if (!selectedSyncGame) return;
    setError(null);
    setSyncResult(null);
    setBusyAction(true);
    try {
      const plan = await previewSyncBack(
        selectedSyncGame.installPath,
        vol1Path,
        selectedSyncGame.buildVersion,
      );
      setSyncPlan(plan);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(false);
    }
  }

  async function handleApplySync(vol1Path: string) {
    if (!selectedSyncGame) return;
    setError(null);
    setBusyAction(true);
    try {
      const res = await runSyncBack(selectedSyncGame, vol1Path, defaultCompressionLevel);
      setSyncResult(res);
      setSyncPlan(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(false);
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
        <article className="space-y-4 rounded-2xl border border-sky-500/40 bg-sky-500/10 p-4">
          <div className="flex flex-wrap items-center justify-between gap-4">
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
            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                onClick={() => handleVerify(inspected.path)}
                className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-900 px-3 py-2 text-xs font-medium text-slate-200"
              >
                <ShieldCheck className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
                {t("views.media.verifyButton")}
              </button>
              {!inspected.path.toLowerCase().endsWith(".iso") && (
                <button
                  type="button"
                  disabled={busyAction}
                  onClick={() => void handleScanHealth(inspected.path)}
                  className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-900 px-3 py-2 text-xs font-medium text-slate-200 disabled:opacity-50"
                >
                  <ShieldAlert className="h-3.5 w-3.5 text-sky-400" aria-hidden="true" />
                  {t("views.media.scanHealthButton")}
                </button>
              )}
              <button
                type="button"
                onClick={() => onRestorePath(inspected.path)}
                className="rounded-xl bg-sky-500 px-3.5 py-2 text-xs font-semibold text-slate-950"
              >
                {t("views.media.restoreAction")}
              </button>
            </div>
          </div>

          {healthReport && (
            <div className="space-y-2 rounded-xl border border-slate-700/80 bg-slate-950/80 p-3 text-xs">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="font-semibold text-white">{t("views.media.healthTitle")}</span>
                <span className="rounded-md border border-slate-700 bg-slate-900 px-2 py-0.5 text-[11px] text-sky-300">
                  {t(`views.media.healthStatus.${healthReport.status}`)}
                </span>
              </div>
              <p className="text-slate-300">{healthReport.message}</p>
              {healthReport.status === "damaged_repairable" && (
                <button
                  type="button"
                  disabled={busyAction}
                  onClick={() => void handleRepairBitRot(inspected.path)}
                  className="inline-flex items-center gap-1.5 rounded-lg bg-amber-500 px-3 py-1.5 text-xs font-semibold text-slate-950 disabled:opacity-50"
                >
                  <Wrench className="h-3.5 w-3.5" aria-hidden="true" />
                  {t("views.media.repairBitRotButton")}
                </button>
              )}
              {repairReport && <p className="text-emerald-300">{repairReport.message}</p>}
            </div>
          )}

          {!inspected.path.toLowerCase().endsWith(".iso") && installedGames.length > 0 && (
            <div className="space-y-2 rounded-xl border border-slate-700/80 bg-slate-950/70 p-3 text-xs">
              <p className="font-semibold text-white">{t("views.media.syncBackTitle")}</p>
              <div className="flex flex-wrap items-end gap-2">
                <label className="min-w-52 flex-1 space-y-1 text-slate-300">
                  <span>{t("views.media.syncGameSelect")}</span>
                  <select
                    value={syncGameKey}
                    onChange={(e) => setSyncGameKey(e.target.value)}
                    className="w-full rounded-lg border border-slate-700 bg-slate-900 px-2.5 py-1.5 text-xs text-white"
                  >
                    <option value="">--</option>
                    {installedGames.map((g) => {
                      const k = `${g.store}:${g.storeAppId}`;
                      return (
                        <option key={k} value={k}>
                          {g.title} ({t(`stores.${g.store}`)})
                        </option>
                      );
                    })}
                  </select>
                </label>
                <button
                  type="button"
                  disabled={busyAction || !selectedSyncGame}
                  onClick={() => void handlePreviewSync(inspected.path)}
                  className="rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs text-slate-200 disabled:opacity-50"
                >
                  {t("views.media.previewSyncButton")}
                </button>
                <button
                  type="button"
                  disabled={busyAction || !selectedSyncGame}
                  onClick={() => void handleApplySync(inspected.path)}
                  className="rounded-lg bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-slate-950 disabled:opacity-50"
                >
                  {t("views.media.applySyncButton")}
                </button>
              </div>
              {syncPlan && (
                <p className="text-sky-300">
                  {t("views.media.syncSummary", {
                    oldVer: syncPlan.archiveBuildVersion,
                    newVer: syncPlan.liveBuildVersion,
                    added: syncPlan.addedFiles.length,
                    modified: syncPlan.modifiedFiles.length,
                    deleted: syncPlan.deletedFiles.length,
                    unchanged: syncPlan.unchangedCount,
                  })}
                </p>
              )}
              {syncResult && (
                <p className="text-emerald-300">
                  {t("views.media.syncCompleted", {
                    added: syncResult.addedCount,
                    modified: syncResult.modifiedCount,
                    deleted: syncResult.deletedCount,
                    size: formatBytes(syncResult.newCompressedSizeBytes),
                  })}
                </p>
              )}
            </div>
          )}
        </article>
      )}

      {inspectedVault && (
        <article className="space-y-3 rounded-2xl border border-violet-500/40 bg-violet-500/10 p-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h3 className="text-sm font-semibold text-white">{inspectedVault.vaultLabel}</h3>
              <p className="text-xs text-violet-200">
                {t("views.media.vaultBadge", { count: inspectedVault.gameCount })} ·{" "}
                {formatBytes(inspectedVault.totalCompressedBytes)}
              </p>
            </div>
          </div>
          <div className="space-y-1.5">
            {inspectedVault.games.map((g) => (
              <div
                key={g.archiveId}
                className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-slate-800 bg-slate-950/70 px-3 py-2 text-xs"
              >
                <div>
                  <p className="font-semibold text-white">{g.title}</p>
                  <p className="text-[11px] text-slate-400">
                    {t(`stores.${g.store}`)} · {formatBytes(g.compressedSizeBytes)}
                  </p>
                </div>
                <div className="flex gap-2">
                  <button
                    type="button"
                    onClick={() => handleVerify(g.fullPath)}
                    className="rounded-lg border border-slate-700 bg-slate-900 px-2.5 py-1 text-slate-200"
                  >
                    {t("views.media.verifyButton")}
                  </button>
                  <button
                    type="button"
                    onClick={() => onRestorePath(g.fullPath)}
                    className="rounded-lg bg-sky-500 px-2.5 py-1 font-semibold text-slate-950"
                  >
                    {t("views.media.restoreAction")}
                  </button>
                </div>
              </div>
            ))}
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
            const eligible = dev.eligibility === "eligible_removable";
            const usedPct =
              dev.totalBytes > 0
                ? Math.min(100, Math.round(((dev.totalBytes - dev.freeBytes) / dev.totalBytes) * 100))
                : 0;
            return (
              <article
                key={dev.mountPath}
                className={`flex flex-col justify-between rounded-2xl border p-4 ${
                  eligible
                    ? "border-emerald-500/30 bg-slate-900/70"
                    : "border-slate-800 bg-slate-900/40 opacity-85"
                }`}
              >
                <div className="space-y-3">
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex items-center gap-2.5">
                      {dev.manifest ? (
                        <Disc3 className="h-5 w-5 text-sky-400" aria-hidden="true" />
                      ) : eligible ? (
                        <HardDrive className="h-5 w-5 text-emerald-400" aria-hidden="true" />
                      ) : (
                        <Lock className="h-5 w-5 text-slate-500" aria-hidden="true" />
                      )}
                      <div>
                        <h3 className="text-sm font-semibold text-white">{dev.label}</h3>
                        <p className="text-xs text-slate-400">
                          {dev.mountPath} · {dev.fileSystem || t("common.unknown")} ·{" "}
                          {t("views.media.busLabel", { bus: dev.busType.toUpperCase() })}
                        </p>
                      </div>
                    </div>
                    <span
                      className={`rounded-md border px-2 py-0.5 text-[11px] font-medium ${
                        eligible
                          ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-300"
                          : "border-slate-700 bg-slate-800 text-slate-400"
                      }`}
                    >
                      {t(`views.media.eligibility.${dev.eligibility}`)}
                    </span>
                  </div>

                  <div>
                    <div className="h-2 w-full overflow-hidden rounded-full bg-slate-800">
                      <div
                        className={`h-full rounded-full ${eligible ? "bg-emerald-500" : "bg-slate-600"}`}
                        style={{ width: `${usedPct}%` }}
                      />
                    </div>
                    <p className="mt-1 text-xs text-slate-400">
                      {t("views.media.freeSpace", {
                        free: formatBytes(dev.freeBytes),
                        total: formatBytes(dev.totalBytes),
                      })}
                    </p>
                    <p className="mt-0.5 text-[11px] text-slate-500">{dev.eligibilityReason}</p>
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
                      <div className="mt-3 flex flex-wrap gap-2">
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
                        {onPreviewRitual && (
                          <button
                            type="button"
                            onClick={() => onPreviewRitual(dev)}
                            className="inline-flex items-center gap-1 rounded-lg border border-sky-500/40 bg-sky-500/15 px-3 py-1.5 text-xs font-medium text-sky-200"
                          >
                            <Sparkles className="h-3 w-3" aria-hidden="true" />
                            {t("ritual.previewButton")}
                          </button>
                        )}
                      </div>
                    </div>
                  )}

                  {dev.vault && (
                    <div className="space-y-2 rounded-xl border border-violet-500/35 bg-violet-500/10 p-3">
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-1.5">
                          <Layers className="h-4 w-4 text-violet-300" aria-hidden="true" />
                          <p className="text-sm font-semibold text-violet-100">
                            {dev.vault.vaultLabel}
                          </p>
                        </div>
                        <span className="text-xs text-violet-200">
                          {t("views.media.vaultBadge", { count: dev.vault.gameCount })}
                        </span>
                      </div>
                      <p className="text-[11px] font-medium text-slate-300">
                        {t("views.media.vaultGamesList")}:
                      </p>
                      <div className="space-y-1">
                        {dev.vault.games.map((g) => (
                          <div
                            key={g.archiveId}
                            className="flex items-center justify-between gap-2 rounded-lg bg-slate-950/60 px-2.5 py-1 text-xs"
                          >
                            <span className="truncate text-slate-100">{g.title}</span>
                            <button
                              type="button"
                              onClick={() => onRestorePath(g.fullPath)}
                              className="shrink-0 rounded bg-sky-500 px-2 py-0.5 text-[11px] font-semibold text-slate-950"
                            >
                              {t("views.media.restoreAction")}
                            </button>
                          </div>
                        ))}
                      </div>
                      {onPreviewRitual && (
                        <button
                          type="button"
                          onClick={() => onPreviewRitual(dev)}
                          className="inline-flex items-center gap-1 rounded-lg border border-violet-400/40 bg-violet-500/15 px-3 py-1.5 text-xs font-medium text-violet-100"
                        >
                          <Sparkles className="h-3 w-3" aria-hidden="true" />
                          {t("ritual.previewButton")}
                        </button>
                      )}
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
