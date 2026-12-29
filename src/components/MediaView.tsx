import { CheckCircle2, Disc3, HardDrive, Layers, Loader2, Lock, RefreshCw, ShieldAlert, ShieldCheck, Sparkles, Trash2, Wrench } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useTaskProgress } from "../hooks/useTaskProgress";
import { formatTaskProgressText, MiniProgressBar } from "./MiniProgressBar";
import {
  deleteArchiveFromStorage,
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
import {
  localizeBuildVersion,
  localizeBusType,
  localizeEligibilityReason,
  localizeHealthMessage,
  localizeRepairMessage,
} from "../utils/i18nFormat";
import { RecoverabilityOverview } from "./RecoverabilityOverview";
import {
  clearSessionVerification,
  getSessionVerification,
  recordSessionVerification,
} from "../utils/recoverability";

interface MediaViewProps {
  devices: StorageDeviceDto[];
  installedGames: GameEntry[];
  defaultCompressionLevel: number;
  initialInspectPath?: string;
  onRefresh: () => void;
  onRestorePath: (path: string) => void;
  onPreviewRitual?: (device: StorageDeviceDto) => void;
  onArchiveDeleted?: () => void;
}

export function MediaView({
  devices,
  installedGames,
  defaultCompressionLevel,
  initialInspectPath,
  onRefresh,
  onRestorePath,
  onPreviewRitual,
  onArchiveDeleted,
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
  const [verifyReport, setVerifyReport] = useState<{ path: string; report: VerifyReport } | null>(null);
  const verifyGeneration = useRef(0);
  const [healthReport, setHealthReport] = useState<ShelfHealthReport | null>(null);
  const [repairReport, setRepairReport] = useState<ShelfRepairReport | null>(null);
  const [syncGameKey, setSyncGameKey] = useState("");
  const [syncPlan, setSyncPlan] = useState<SyncBackPlan | null>(null);
  const [syncResult, setSyncResult] = useState<SyncBackResult | null>(null);
  const [pendingDelete, setPendingDelete] = useState<{
    path: string;
    archiveId: string | null;
    title: string;
  } | null>(null);
  const [deleteNotice, setDeleteNotice] = useState<string | null>(null);
  const [busyAction, setBusyAction] = useState(false);
  const [activeOp, setActiveOp] = useState<
    "inspect" | "verify" | "scan_health" | "repair" | "preview_sync" | "apply_sync" | "delete" | null
  >(null);
  const [error, setError] = useState<string | null>(null);

  const activeTaskName =
    activeOp === "verify"
      ? "verify_archive"
      : activeOp === "scan_health"
        ? "scan_health"
        : activeOp === "repair"
          ? "repair_volume"
          : activeOp === "preview_sync"
            ? "preview_sync_back"
            : activeOp === "apply_sync"
              ? "run_sync_back"
              : activeOp === "delete"
                ? "delete_archive"
                : null;
  const opProgress = useTaskProgress(activeTaskName, activeOp !== null);

  async function handleInspect(e: React.FormEvent) {
    e.preventDefault();
    await inspectArchivePath(inspectPath.trim());
  }

  async function inspectArchivePath(trimmed: string) {
    verifyGeneration.current += 1;
    setError(null);
    setInspected(null);
    setInspectedVault(null);
    setVerifyReport(null);
    setHealthReport(null);
    setRepairReport(null);
    setSyncPlan(null);
    setSyncResult(null);
    setActiveOp("inspect");
    try {
      const m = await inspectColdShelfMedia(trimmed);
      const cached = getSessionVerification(trimmed, m.archive_id);
      setInspected({ path: trimmed, manifest: m });
      if (cached) {
        setVerifyReport({ path: trimmed, report: cached.report });
      }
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
    } finally {
      setActiveOp(null);
    }
  }

  async function handleVerify(path: string) {
    const generation = ++verifyGeneration.current;
    setError(null);
    setVerifyReport(null);
    setActiveOp("verify");
    setBusyAction(true);
    try {
      const report = await verifyArchive(path);
      if (verifyGeneration.current === generation) {
        recordSessionVerification(path, report);
        setVerifyReport({ path, report });
      }
    } catch (err) {
      if (verifyGeneration.current === generation) {
        clearSessionVerification(path);
        setError(err instanceof Error ? err.message : String(err));
      }
    } finally {
      setBusyAction(false);
      setActiveOp(null);
    }
  }

  async function handleScanHealth(path: string) {
    setError(null);
    setRepairReport(null);
    setActiveOp("scan_health");
    setBusyAction(true);
    try {
      const report = await scanShelfHealth(path);
      setHealthReport(report);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(false);
      setActiveOp(null);
    }
  }

  async function handleRepairBitRot(path: string) {
    setError(null);
    setActiveOp("repair");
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
      setActiveOp(null);
    }
  }

  const selectedSyncGame = installedGames.find(
    (g) => `${g.store}:${g.storeAppId}` === syncGameKey,
  );

  async function handlePreviewSync(vol1Path: string) {
    if (!selectedSyncGame) return;
    setError(null);
    setSyncResult(null);
    setActiveOp("preview_sync");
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
      setActiveOp(null);
    }
  }

  async function handleApplySync(vol1Path: string) {
    if (!selectedSyncGame) return;
    setError(null);
    setActiveOp("apply_sync");
    setBusyAction(true);
    try {
      const res = await runSyncBack(selectedSyncGame, vol1Path, defaultCompressionLevel);
      setSyncResult(res);
      setSyncPlan(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(false);
      setActiveOp(null);
    }
  }

  async function handleConfirmDeleteFromStorage() {
    if (!pendingDelete) return;
    const target = pendingDelete;
    setError(null);
    setDeleteNotice(null);
    setActiveOp("delete");
    setBusyAction(true);
    try {
      await deleteArchiveFromStorage(target.path, target.archiveId);
      clearSessionVerification(target.path, target.archiveId ?? undefined);
      setPendingDelete(null);
      if (inspected && inspected.path === target.path) {
        setInspected(null);
        setHealthReport(null);
        setRepairReport(null);
        setSyncPlan(null);
        setSyncResult(null);
      }
      if (inspectedVault) {
        const remaining = inspectedVault.games.filter((g) => g.fullPath !== target.path);
        setInspectedVault(
          remaining.length === 0
            ? null
            : {
                ...inspectedVault,
                gameCount: remaining.length,
                games: remaining,
              },
        );
      }
      setDeleteNotice(t("views.media.deletedFromStorageAndShelf", { title: target.title }));
      onRefresh();
      onArchiveDeleted?.();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(false);
      setActiveOp(null);
    }
  }

  return (
    <div className="space-y-5">
      <form
        onSubmit={handleInspect}
        className="flex flex-wrap items-end gap-3 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-4"
      >
        <label className="flex min-w-64 flex-1 flex-col gap-2 text-xs font-medium text-zinc-200">
          <span data-testid="media-inspect-label">{t("views.media.inspectLabel")}</span>
          <input
            required
            value={inspectPath}
            onChange={(e) => setInspectPath(e.target.value)}
            placeholder={t("views.media.inspectPlaceholder")}
            className="w-full rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-3 py-2 font-mono text-sm text-white placeholder:text-zinc-400"
          />
        </label>
        <button
          type="submit"
          className="rounded-sm bg-amber-500 px-4 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400"
        >
          {t("views.media.inspectButton")}
        </button>
        <button
          type="button"
          onClick={onRefresh}
          className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3.5 py-2 text-xs font-medium text-zinc-200 hover:border-amber-400"
        >
          <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
          {t("common.refresh")}
        </button>
      </form>

      {activeOp && (
        <div className="rounded-md border border-amber-500/35 bg-[color:var(--surface-panel)] p-3.5">
          <MiniProgressBar
            {...formatTaskProgressText(
              t,
              opProgress,
              t(
                activeOp === "inspect"
                  ? "progress.actions.inspectingMedia"
                  : activeOp === "verify"
                    ? "progress.actions.verifyingArchive"
                    : activeOp === "scan_health"
                      ? "progress.actions.scanningHealth"
                      : activeOp === "repair"
                        ? "progress.actions.repairingVolume"
                        : activeOp === "preview_sync"
                          ? "progress.actions.previewingSync"
                          : activeOp === "apply_sync"
                            ? "progress.actions.applyingSync"
                            : "progress.actions.deletingArchive",
              ),
            )}
            formatAsBytes={
              activeOp === "verify" ||
              activeOp === "apply_sync" ||
              activeOp === "scan_health" ||
              activeOp === "repair"
            }
          />
        </div>
      )}

      {error && (
        <div className="rounded-sm border border-rose-500/40 bg-rose-500/10 p-3 text-xs text-rose-300">
          {t("common.errorPrefix")}: {error}
        </div>
      )}

      {deleteNotice && (
        <div className="flex items-center gap-2 rounded-sm border border-emerald-500/40 bg-emerald-500/10 p-3 text-xs text-emerald-200">
          <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" aria-hidden="true" />
          <span>{deleteNotice}</span>
        </div>
      )}

      {pendingDelete && (
        <div
          data-testid="media-delete-confirm"
          className="space-y-2.5 rounded-sm border border-rose-500/45 bg-rose-950/35 p-3.5 text-xs"
        >
          <p className="text-rose-100">
            {t("views.media.deleteConfirmPrompt", {
              title: pendingDelete.title,
              path: pendingDelete.path,
            })}
          </p>
          {activeOp === "delete" && (
            <div className="rounded-sm border border-rose-500/35 bg-[color:var(--surface-base)] p-2.5">
              <MiniProgressBar
                {...formatTaskProgressText(
                  t,
                  opProgress,
                  t("progress.actions.deletingArchive"),
                )}
                tone="rose"
                size="sm"
              />
            </div>
          )}
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              disabled={busyAction}
              onClick={() => void handleConfirmDeleteFromStorage()}
              className="inline-flex items-center gap-1.5 rounded-sm bg-rose-600 px-3 py-1.5 font-bold text-white hover:bg-rose-500 disabled:opacity-50"
            >
              {activeOp === "delete" ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" aria-hidden="true" />
              ) : (
                <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
              )}
              {t(activeOp === "delete" ? "views.shelf.deletingButton" : "views.media.deleteConfirmButton")}
            </button>
            <button
              type="button"
              disabled={busyAction}
              onClick={() => setPendingDelete(null)}
              className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-zinc-200"
            >
              {t("views.media.deleteCancelButton")}
            </button>
          </div>
        </div>
      )}

      {verifyReport && inspected && verifyReport.path === inspected.path
        && verifyReport.report.archiveId === inspected.manifest.archive_id && (
        <div className="flex items-center gap-2 rounded-sm border border-emerald-500/40 bg-emerald-500/10 p-3 font-mono text-xs text-emerald-200">
          <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" aria-hidden="true" />
          <span>
            {t("views.media.verifiedOk", {
              files: verifyReport.report.verifiedFiles,
              volumes: verifyReport.report.volumeCount,
            })}
          </span>
        </div>
      )}

      {inspected && (
        <article className="space-y-4 rounded-md border border-amber-500/40 bg-[color:var(--surface-panel)] p-4">
          <div className="flex flex-wrap items-center justify-between gap-4">
            <div className="space-y-1">
              <h3 className="text-sm font-semibold text-white">{inspected.manifest.game.title}</h3>
              <p className="font-mono text-xs text-zinc-300">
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
                className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-2 text-xs font-medium text-zinc-200"
              >
                <ShieldCheck className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
                {t("views.media.verifyButton")}
              </button>
              {!inspected.path.toLowerCase().endsWith(".iso") && (
                <button
                  type="button"
                  disabled={busyAction}
                  onClick={() => void handleScanHealth(inspected.path)}
                  className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-2 text-xs font-medium text-zinc-200 disabled:opacity-50"
                >
                  {activeOp === "scan_health" ? (
                    <Loader2 className="h-3.5 w-3.5 animate-spin text-amber-400" aria-hidden="true" />
                  ) : (
                    <ShieldAlert className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                  )}
                  {t("views.media.scanHealthButton")}
                </button>
              )}
              <button
                type="button"
                onClick={() => onRestorePath(inspected.path)}
                className="rounded-sm bg-amber-500 px-3.5 py-2 text-xs font-bold text-zinc-950"
              >
                {t("views.media.restoreAction")}
              </button>
              <button
                type="button"
                disabled={busyAction}
                onClick={() =>
                  setPendingDelete({
                    path: inspected.path,
                    archiveId: inspected.manifest.archive_id,
                    title: inspected.manifest.game.title,
                  })
                }
                className="inline-flex items-center gap-1.5 rounded-sm border border-rose-500/35 bg-rose-500/10 px-3 py-2 text-xs font-medium text-rose-300 hover:bg-rose-500/20 disabled:opacity-50"
              >
                <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                {t("views.media.deleteFromStorageButton")}
              </button>
            </div>
          </div>

          {(activeOp === "scan_health" || activeOp === "repair") && (
            <div
              data-testid="media-inspect-progress"
              className="rounded-sm border border-amber-500/35 bg-[color:var(--surface-base)] p-3"
            >
              <MiniProgressBar
                {...formatTaskProgressText(
                  t,
                  opProgress,
                  t(
                    activeOp === "scan_health"
                      ? "progress.actions.scanningHealth"
                      : "progress.actions.repairingVolume",
                  ),
                )}
                formatAsBytes={true}
              />
            </div>
          )}

          <RecoverabilityOverview
            key={inspected.path}
            path={inspected.path}
            archiveId={inspected.manifest.archive_id}
            manifest={inspected.manifest}
            onInspectCopy={(path) => { setInspectPath(path); void inspectArchivePath(path); }}
            disabled={busyAction || activeOp !== null}
            store={inspected.manifest.game.store}
            verified={verifyReport?.path === inspected.path
              && verifyReport.report.archiveId === inspected.manifest.archive_id
              && verifyReport.report.streamBlake3Valid}
          />

          {healthReport && (
            <div className="space-y-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3 text-xs">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="font-semibold text-white">{t("views.media.healthTitle")}</span>
                <span className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2 py-0.5 font-mono text-[11px] text-amber-300">
                  {t(`views.media.healthStatus.${healthReport.status}`)}
                </span>
              </div>
              <p className="text-zinc-300">{localizeHealthMessage(t, healthReport)}</p>
              {healthReport.status === "damaged_repairable" && (
                <button
                  type="button"
                  disabled={busyAction}
                  onClick={() => void handleRepairBitRot(inspected.path)}
                  className="inline-flex items-center gap-1.5 rounded-sm bg-amber-500 px-3 py-1.5 text-xs font-bold text-zinc-950 disabled:opacity-50"
                >
                  <Wrench className="h-3.5 w-3.5" aria-hidden="true" />
                  {t("views.media.repairBitRotButton")}
                </button>
              )}
              {repairReport && (
                <p className="text-emerald-400">{localizeRepairMessage(t, repairReport)}</p>
              )}
            </div>
          )}

          {!inspected.path.toLowerCase().endsWith(".iso") && installedGames.length > 0 && (
            <div className="space-y-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3 text-xs">
              <p className="font-semibold text-white">{t("views.media.syncBackTitle")}</p>
              <div className="flex flex-wrap items-end gap-2">
                <label className="min-w-52 flex-1 space-y-1 text-zinc-300">
                  <span>{t("views.media.syncGameSelect")}</span>
                  <select
                    value={syncGameKey}
                    onChange={(e) => setSyncGameKey(e.target.value)}
                    className="w-full rounded-sm border border-white/15 bg-[color:var(--surface-panel)] px-2.5 py-1.5 text-xs text-white"
                  >
                    <option value="">{t("views.media.syncGamePlaceholder")}</option>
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
                  className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-xs text-zinc-200 disabled:opacity-50"
                >
                  {t("views.media.previewSyncButton")}
                </button>
                <button
                  type="button"
                  disabled={busyAction || !selectedSyncGame}
                  onClick={() => void handleApplySync(inspected.path)}
                  className="rounded-sm bg-emerald-500 px-3 py-1.5 text-xs font-bold text-zinc-950 disabled:opacity-50"
                >
                  {t("views.media.applySyncButton")}
                </button>
              </div>
              {syncPlan && (
                <p className="font-mono text-amber-300">
                  {t("views.media.syncSummary", {
                    oldVer: localizeBuildVersion(t, syncPlan.archiveBuildVersion),
                    newVer: localizeBuildVersion(t, syncPlan.liveBuildVersion),
                    added: syncPlan.addedFiles.length,
                    modified: syncPlan.modifiedFiles.length,
                    deleted: syncPlan.deletedFiles.length,
                    unchanged: syncPlan.unchangedCount,
                  })}
                </p>
              )}
              {syncResult && (
                <p className="font-mono text-emerald-300">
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
        <article className="space-y-3 rounded-md border border-amber-500/40 bg-[color:var(--surface-panel)] p-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h3 className="text-sm font-semibold text-white">{inspectedVault.vaultLabel}</h3>
              <p className="font-mono text-xs text-amber-300">
                {t("views.media.vaultBadge", { count: inspectedVault.gameCount })} ·{" "}
                {formatBytes(inspectedVault.totalCompressedBytes)}
              </p>
            </div>
          </div>
          <div className="space-y-1.5">
            {inspectedVault.games.map((g) => (
              <div
                key={g.archiveId}
                className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 text-xs"
              >
                <div>
                  <p className="font-semibold text-white">{g.title}</p>
                  <p className="font-mono text-[11px] text-zinc-400">
                    {t(`stores.${g.store}`)} · {formatBytes(g.compressedSizeBytes)}
                  </p>
                </div>
                <div className="flex gap-2">
                  <button
                    type="button"
                    onClick={() => {
                      setInspectPath(g.fullPath);
                      void inspectArchivePath(g.fullPath);
                    }}
                    className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2.5 py-1 text-zinc-200"
                  >
                    {t("views.media.inspectArchiveAction")}
                  </button>
                  <button
                    type="button"
                    onClick={() => handleVerify(g.fullPath)}
                    className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2.5 py-1 text-zinc-200"
                  >
                    {t("views.media.verifyButton")}
                  </button>
                  <button
                    type="button"
                    onClick={() => onRestorePath(g.fullPath)}
                    className="rounded-sm bg-amber-500 px-2.5 py-1 font-bold text-zinc-950"
                  >
                    {t("views.media.restoreAction")}
                  </button>
                  <button
                    type="button"
                    disabled={busyAction}
                    onClick={() =>
                      setPendingDelete({
                        path: g.fullPath,
                        archiveId: g.archiveId,
                        title: g.title,
                      })
                    }
                    className="inline-flex items-center gap-1 rounded-sm border border-rose-500/35 bg-rose-500/10 px-2.5 py-1 text-rose-300 hover:bg-rose-500/20"
                  >
                    <Trash2 className="h-3 w-3" aria-hidden="true" />
                    {t("views.media.deleteFromStorageButton")}
                  </button>
                </div>
              </div>
            ))}
          </div>
        </article>
      )}

      {devices.length === 0 ? (
        <div className="rounded-md border border-dashed border-white/15 bg-[color:var(--surface-panel)] p-8 text-center text-xs text-zinc-400">
          {t("views.media.noDevices")}
        </div>
      ) : (
        <div className="grid gap-4 md:grid-cols-2">
          {devices.map((dev) => {
            const eligible = dev.eligibility === "eligible_removable";
            const standaloneArchives =
              dev.manifests && dev.manifests.length > 0
                ? dev.manifests
                : dev.manifest
                  ? [dev.manifest]
                  : [];
            const usedPct =
              dev.totalBytes > 0
                ? Math.min(100, Math.round(((dev.totalBytes - dev.freeBytes) / dev.totalBytes) * 100))
                : 0;
            return (
              <article
                key={dev.mountPath}
                className={`flex flex-col justify-between rounded-md border p-4 ${
                  eligible
                    ? "border-emerald-500/35 bg-[color:var(--surface-panel)]"
                    : "border-white/[0.06] bg-[#0D0F14] opacity-80"
                }`}
              >
                <div className="space-y-3">
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex items-center gap-2.5">
                      {standaloneArchives.length > 0 ? (
                        <Disc3 className="h-5 w-5 text-amber-400" aria-hidden="true" />
                      ) : eligible ? (
                        <HardDrive className="h-5 w-5 text-emerald-400" aria-hidden="true" />
                      ) : (
                        <Lock className="h-5 w-5 text-zinc-500" aria-hidden="true" />
                      )}
                      <div>
                        <h3 className="text-sm font-semibold text-white">{dev.label}</h3>
                        <p className="font-mono text-xs text-zinc-400">
                          {dev.mountPath} · {dev.fileSystem || t("common.unknown")} ·{" "}
                          {t("views.media.busLabel", { bus: localizeBusType(t, dev.busType) })}
                        </p>
                      </div>
                    </div>
                    <span
                      className={`rounded-sm border px-2 py-0.5 font-mono text-[11px] font-medium ${
                        eligible
                          ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-300"
                          : "border-white/10 bg-[color:var(--surface-plate)] text-zinc-400"
                      }`}
                    >
                      {t(`views.media.eligibility.${dev.eligibility}`)}
                    </span>
                  </div>

                  <div>
                    <div className="h-2 w-full overflow-hidden rounded-sm bg-[color:var(--surface-plate)]">
                      <div
                        className={`h-full ${eligible ? "bg-emerald-500" : "bg-zinc-600"}`}
                        style={{ width: `${usedPct}%` }}
                      />
                    </div>
                    <p className="mt-1 font-mono text-xs text-zinc-400">
                      {t("views.media.freeSpace", {
                        free: formatBytes(dev.freeBytes),
                        total: formatBytes(dev.totalBytes),
                      })}
                    </p>
                    <p className="mt-0.5 text-[11px] text-zinc-500">
                      {localizeEligibilityReason(t, dev)}
                    </p>
                  </div>

                  {standaloneArchives.length === 1 && (() => {
                    const arch = standaloneArchives[0];
                    const archiveTargetPath = arch.archivePath ?? dev.mountPath;
                    return (
                    <div className="rounded-sm border border-amber-500/35 bg-amber-500/10 p-3">
                      <div className="flex items-center justify-between gap-2">
                        <p className="text-sm font-semibold text-amber-200">
                          {arch.gameTitle}
                        </p>
                        <span className="font-mono text-xs text-amber-300">
                          {t("views.media.volumeBadge", {
                            index: arch.volumeIndex,
                            total: arch.totalVolumes,
                          })}
                        </span>
                      </div>
                      <div className="mt-3 flex flex-wrap gap-2">
                        <button
                          type="button"
                          onClick={() => {
                            setInspectPath(archiveTargetPath);
                            void inspectArchivePath(archiveTargetPath);
                          }}
                          className="rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-3 py-1.5 text-xs text-zinc-200"
                        >
                          {t("views.media.inspectArchiveAction")}
                        </button>
                        <button
                          type="button"
                          onClick={() => handleVerify(archiveTargetPath)}
                          className="rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-3 py-1.5 text-xs text-zinc-200"
                        >
                          {t("views.media.verifyButton")}
                        </button>
                        <button
                          type="button"
                          onClick={() => onRestorePath(archiveTargetPath)}
                          className="rounded-sm bg-amber-500 px-3 py-1.5 text-xs font-bold text-zinc-950"
                        >
                          {t("views.media.restoreAction")}
                        </button>
                        <button
                          type="button"
                          disabled={busyAction}
                          onClick={() =>
                            setPendingDelete({
                              path: archiveTargetPath,
                              archiveId: arch.archiveId,
                              title: arch.gameTitle,
                            })
                          }
                          className="inline-flex items-center gap-1 rounded-sm border border-rose-500/35 bg-rose-500/10 px-3 py-1.5 text-xs font-medium text-rose-300 hover:bg-rose-500/20"
                        >
                          <Trash2 className="h-3 w-3" aria-hidden="true" />
                          {t("views.media.deleteFromStorageButton")}
                        </button>
                        {onPreviewRitual && (
                          <button
                            type="button"
                            onClick={() => onPreviewRitual(dev)}
                            className="inline-flex items-center gap-1 rounded-sm border border-amber-500/40 bg-[color:var(--surface-base)] px-3 py-1.5 text-xs font-medium text-amber-200"
                          >
                            <Sparkles className="h-3 w-3" aria-hidden="true" />
                            {t("ritual.previewButton")}
                          </button>
                        )}
                      </div>
                    </div>
                    );
                  })()}

                  {standaloneArchives.length > 1 && (
                    <div className="space-y-2 rounded-sm border border-amber-500/35 bg-amber-500/10 p-3">
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-1.5">
                          <Layers className="h-4 w-4 text-amber-400" aria-hidden="true" />
                          <p className="text-sm font-semibold text-amber-100">{dev.label}</p>
                        </div>
                        <span className="font-mono text-xs text-amber-200">
                          {t("ritual.collectionArchiveCount", { count: standaloneArchives.length })}
                        </span>
                      </div>
                      <div className="space-y-1.5">
                        {standaloneArchives.map((arch, idx) => {
                          const archiveTargetPath = arch.archivePath ?? dev.mountPath;
                          const storeLabel = t(`stores.${arch.store}`, { defaultValue: arch.store });
                          return (
                            <div
                              key={`${arch.archiveId}-${archiveTargetPath}-${idx}`}
                              className="flex flex-wrap items-center justify-between gap-2 rounded-sm bg-[color:var(--surface-base)] px-2.5 py-1.5 text-xs"
                            >
                              <div className="min-w-0 flex-1">
                                <p className="truncate font-semibold text-zinc-100">
                                  {arch.gameTitle}
                                </p>
                                <p className="truncate font-mono text-[11px] text-zinc-400">
                                  {storeLabel} · {formatBytes(arch.compressedSizeBytes)}
                                </p>
                              </div>
                              <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                                <button
                                  type="button"
                                  onClick={() => {
                                    setInspectPath(archiveTargetPath);
                                    void inspectArchivePath(archiveTargetPath);
                                  }}
                                  aria-label={`${t("views.media.inspectArchiveAction")} ${arch.gameTitle} (${storeLabel})`}
                                  className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2 py-0.5 text-[11px] text-zinc-200"
                                >
                                  {t("views.media.inspectArchiveAction")}
                                </button>
                                <button
                                  type="button"
                                  onClick={() => handleVerify(archiveTargetPath)}
                                  aria-label={`${t("views.media.verifyButton")} ${arch.gameTitle} (${storeLabel})`}
                                  className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2 py-0.5 text-[11px] text-zinc-200"
                                >
                                  {t("views.media.verifyButton")}
                                </button>
                                <button
                                  type="button"
                                  onClick={() => onRestorePath(archiveTargetPath)}
                                  aria-label={`${t("views.media.restoreAction")} ${arch.gameTitle} (${storeLabel})`}
                                  className="rounded-sm bg-amber-500 px-2 py-0.5 text-[11px] font-bold text-zinc-950"
                                >
                                  {t("views.media.restoreAction")}
                                </button>
                                <button
                                  type="button"
                                  disabled={busyAction}
                                  onClick={() =>
                                    setPendingDelete({
                                      path: archiveTargetPath,
                                      archiveId: arch.archiveId,
                                      title: arch.gameTitle,
                                    })
                                  }
                                  aria-label={`${t("views.media.deleteFromStorageButton")} ${arch.gameTitle} (${storeLabel})`}
                                  className="inline-flex items-center gap-1 rounded-sm border border-rose-500/35 bg-rose-500/10 px-2 py-0.5 text-[11px] text-rose-300 hover:bg-rose-500/20"
                                >
                                  <Trash2 className="h-3 w-3" aria-hidden="true" />
                                  {t("views.media.deleteFromStorageButton")}
                                </button>
                              </div>
                            </div>
                          );
                        })}
                      </div>
                      {onPreviewRitual && (
                        <button
                          type="button"
                          onClick={() => onPreviewRitual(dev)}
                          className="inline-flex items-center gap-1 rounded-sm border border-amber-500/40 bg-[color:var(--surface-base)] px-3 py-1.5 text-xs font-medium text-amber-200"
                        >
                          <Sparkles className="h-3 w-3" aria-hidden="true" />
                          {t("ritual.previewButton")}
                        </button>
                      )}
                    </div>
                  )}

                  {dev.vault && (
                    <div className="space-y-2 rounded-sm border border-amber-500/35 bg-amber-500/10 p-3">
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex items-center gap-1.5">
                          <Layers className="h-4 w-4 text-amber-400" aria-hidden="true" />
                          <p className="text-sm font-semibold text-amber-100">
                            {dev.vault.vaultLabel}
                          </p>
                        </div>
                        <span className="font-mono text-xs text-amber-200">
                          {t("views.media.vaultBadge", { count: dev.vault.gameCount })}
                        </span>
                      </div>
                      <p className="text-[11px] font-medium text-zinc-300">
                        {t("views.media.vaultGamesList")}:
                      </p>
                      <div className="space-y-1">
                        {dev.vault.games.map((g) => (
                          <div
                            key={g.archiveId}
                            className="flex items-center justify-between gap-2 rounded-sm bg-[color:var(--surface-base)] px-2.5 py-1 text-xs"
                          >
                            <span className="truncate text-zinc-100">{g.title}</span>
                            <div className="flex shrink-0 items-center gap-1.5">
                              <button
                                type="button"
                                onClick={() => {
                                  setInspectPath(g.fullPath);
                                  void inspectArchivePath(g.fullPath);
                                }}
                                className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2 py-0.5 text-[11px] text-zinc-200"
                              >
                                {t("views.media.inspectArchiveAction")}
                              </button>
                              <button
                                type="button"
                                onClick={() => onRestorePath(g.fullPath)}
                                className="rounded-sm bg-amber-500 px-2 py-0.5 text-[11px] font-bold text-zinc-950"
                              >
                                {t("views.media.restoreAction")}
                              </button>
                              <button
                                type="button"
                                disabled={busyAction}
                                onClick={() =>
                                  setPendingDelete({
                                    path: g.fullPath,
                                    archiveId: g.archiveId,
                                    title: g.title,
                                  })
                                }
                                aria-label={`${t("views.media.deleteFromStorageButton")} ${g.title}`}
                                className="inline-flex items-center gap-1 rounded-sm border border-rose-500/35 bg-rose-500/10 px-2 py-0.5 text-[11px] text-rose-300 hover:bg-rose-500/20"
                              >
                                <Trash2 className="h-3 w-3" aria-hidden="true" />
                                {t("views.media.deleteFromStorageButton")}
                              </button>
                            </div>
                          </div>
                        ))}
                      </div>
                      {onPreviewRitual && (
                        <button
                          type="button"
                          onClick={() => onPreviewRitual(dev)}
                          className="inline-flex items-center gap-1 rounded-sm border border-amber-500/40 bg-[color:var(--surface-base)] px-3 py-1.5 text-xs font-medium text-amber-200"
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

      {!inspected && !inspectedVault && (
        <section
          data-testid="media-guidance-panel"
          aria-label={t("views.media.guidePanel.title")}
          className="space-y-3 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-4"
        >
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/[0.06] pb-2.5">
            <h2 className="font-mono text-xs font-bold uppercase tracking-wider text-zinc-200">
              {t("views.media.guidePanel.title")}
            </h2>
            <div className="flex flex-wrap items-center gap-2 font-mono text-[11px]">
              <span className="rounded-sm border border-emerald-500/35 bg-emerald-500/10 px-2 py-0.5 text-emerald-200">
                {t("views.media.guidePanel.eligibleCount", {
                  count: devices.filter((d) => d.eligibility === "eligible_removable").length,
                })}
              </span>
              <span className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2 py-0.5 text-zinc-200">
                {t("views.media.guidePanel.lockedCount", {
                  count: devices.filter((d) => d.eligibility !== "eligible_removable").length,
                })}
              </span>
              <span className="rounded-sm border border-amber-500/35 bg-amber-500/10 px-2 py-0.5 text-amber-200">
                {t("views.media.guidePanel.archiveCount", {
                  count: devices.reduce(
                    (acc, d) =>
                      acc +
                      (d.manifests && d.manifests.length > 0
                        ? d.manifests.length
                        : d.manifest
                          ? 1
                          : 0) +
                      (d.vault ? d.vault.gameCount : 0),
                    0,
                  ),
                })}
              </span>
            </div>
          </div>

          <div className="grid gap-3 md:grid-cols-3">
            <div className="rounded-sm border border-white/[0.07] bg-[color:var(--surface-base)] p-3.5">
              <div className="flex items-center gap-2 text-xs font-semibold text-white">
                <HardDrive className="h-4 w-4 text-emerald-400" aria-hidden="true" />
                <span>{t("views.media.guidePanel.policyTitle")}</span>
              </div>
              <p className="mt-1.5 text-xs leading-relaxed text-zinc-300">
                {t("views.media.guidePanel.policyBody")}
              </p>
            </div>
            <div className="rounded-sm border border-white/[0.07] bg-[color:var(--surface-base)] p-3.5">
              <div className="flex items-center gap-2 text-xs font-semibold text-white">
                <ShieldCheck className="h-4 w-4 text-amber-400" aria-hidden="true" />
                <span>{t("views.media.guidePanel.integrityTitle")}</span>
              </div>
              <p className="mt-1.5 text-xs leading-relaxed text-zinc-300">
                {t("views.media.guidePanel.integrityBody")}
              </p>
            </div>
            <div className="rounded-sm border border-white/[0.07] bg-[color:var(--surface-base)] p-3.5">
              <div className="flex items-center gap-2 text-xs font-semibold text-white">
                <Disc3 className="h-4 w-4 text-sky-400" aria-hidden="true" />
                <span>{t("views.media.guidePanel.foldersTitle")}</span>
              </div>
              <p className="mt-1.5 text-xs leading-relaxed text-zinc-300">
                {t("views.media.guidePanel.foldersBody")}
              </p>
            </div>
          </div>
        </section>
      )}
    </div>
  );
}
