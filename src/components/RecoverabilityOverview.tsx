import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  discoverSiblingVolumes,
  findArchiveCopies,
  lastArchiveVerification,
  listSaveSets,
  type ArchiveManifest,
  type SaveSetSummary,
  type StoreKind,
} from "../types/ipc";
import type { ArchiveCopySearchResult, VolumeDiscoveryReport } from "../types/generated/ipc-types";
import { formatLocaleDateTime } from "../utils/i18nFormat";
import {
  analyzeArchiveMetadataCompleteness,
  getStoreDependencyKey,
  getStoreRestoreGuideKey,
  recoverabilityBadgeClasses,
  type OfflineReportUiState,
  type RecoverabilityBadgeTone,
} from "../utils/recoverability";
import { OfflinePlayReport } from "./OfflinePlayReport";
import { RememberedArchiveLocations } from "./RememberedArchiveLocations";

type SaveStatus =
  | { state: "loading" }
  | { state: "loaded"; sets: SaveSetSummary[] }
  | { state: "error"; message: string };

type HistoryStatus =
  | { state: "loading" }
  | { state: "loaded"; timestamp: string | null }
  | { state: "error"; message: string };

type CopiesStatus =
  | { state: "idle" | "loading" }
  | { state: "loaded"; result: ArchiveCopySearchResult }
  | { state: "error"; message: string };

type VolumesStatus =
  | { state: "idle" | "loading" }
  | { state: "loaded"; report: VolumeDiscoveryReport }
  | { state: "error"; message: string };

function SectionBadge({ tone, label }: { tone: RecoverabilityBadgeTone; label: string }) {
  return (
    <span className={`rounded-sm border px-2 py-0.5 font-mono text-[10px] font-semibold uppercase ${recoverabilityBadgeClasses(tone)}`}>
      {label}
    </span>
  );
}

export function RecoverabilityOverview({
  path,
  archiveId,
  store,
  verified,
  manifest,
  volumeTotal,
  onInspectCopy,
  disabled = false,
}: {
  path: string;
  archiveId: string;
  store: StoreKind;
  verified: boolean;
  manifest?: Partial<ArchiveManifest> | null;
  volumeTotal?: number;
  onInspectCopy?: (path: string) => void;
  disabled?: boolean;
}) {
  const { t, i18n } = useTranslation();
  const [saves, setSaves] = useState<SaveStatus>({ state: "loading" });
  const [history, setHistory] = useState<HistoryStatus>({ state: "loading" });
  const [copies, setCopies] = useState<CopiesStatus>({ state: "idle" });
  const copySearchGeneration = useRef(0);
  const [volumes, setVolumes] = useState<VolumesStatus>({ state: "idle" });
  const volumeSearchGeneration = useRef(0);
  const [offlineStatus, setOfflineStatus] = useState<OfflineReportUiState>({ state: "loading" });

  const guidanceKey = getStoreRestoreGuideKey(store);
  const dependencyKey = getStoreDependencyKey(store);
  const metadataIssues = useMemo(
    () => analyzeArchiveMetadataCompleteness(manifest),
    [manifest],
  );
  const effectiveVolumeTotal = volumeTotal ?? manifest?.volume?.total ?? 1;

  useEffect(() => {
    let active = true;
    setSaves({ state: "loading" });
    void listSaveSets(path, archiveId).then(
      (sets) => {
        if (active) setSaves({ state: "loaded", sets: Array.isArray(sets) ? sets : [] });
      },
      (reason: unknown) => {
        if (active) setSaves({ state: "error", message: String(reason) });
      },
    );
    return () => { active = false; };
  }, [path, archiveId]);

  useEffect(() => {
    let active = true;
    setHistory({ state: "loading" });
    void lastArchiveVerification(path, archiveId).then(
      (timestamp) => { if (active) setHistory({ state: "loaded", timestamp }); },
      (reason: unknown) => { if (active) setHistory({ state: "error", message: String(reason) }); },
    );
    return () => { active = false; };
  }, [path, archiveId, verified]);

  useEffect(() => {
    setCopies({ state: "idle" });
    setVolumes({ state: "idle" });
    setOfflineStatus({ state: "loading" });
    return () => { copySearchGeneration.current += 1; volumeSearchGeneration.current += 1; };
  }, [path, archiveId]);

  async function searchCopies() {
    const generation = ++copySearchGeneration.current;
    setCopies({ state: "loading" });
    try {
      const result = await findArchiveCopies(archiveId);
      if (generation === copySearchGeneration.current) setCopies({ state: "loaded", result });
    } catch (reason: unknown) {
      if (generation === copySearchGeneration.current) setCopies({ state: "error", message: String(reason) });
    }
  }

  async function searchVolumes() {
    const generation = ++volumeSearchGeneration.current;
    setVolumes({ state: "loading" });
    try {
      const report = await discoverSiblingVolumes(path);
      if (report.archiveId !== archiveId) throw new Error(t("volumeDiscovery.changed"));
      if (generation === volumeSearchGeneration.current) setVolumes({ state: "loaded", report });
    } catch (reason: unknown) {
      if (generation === volumeSearchGeneration.current) setVolumes({ state: "error", message: String(reason) });
    }
  }

  const integrityBadge: { tone: RecoverabilityBadgeTone; label: string } = verified
    ? { tone: "verified", label: t("recoverability.badges.verifiedSession") }
    : history.state === "error"
      ? { tone: "unavailable", label: t("recoverability.badges.unavailable") }
      : history.state === "loaded" && history.timestamp
        ? { tone: "recorded", label: t("recoverability.badges.historicalOnly") }
        : { tone: "unverified", label: t("recoverability.badges.notVerified") };

  const savesBadge: { tone: RecoverabilityBadgeTone; label: string } =
    saves.state === "loading"
      ? { tone: "unverified", label: t("recoverability.badges.loading") }
      : saves.state === "error"
        ? { tone: "unavailable", label: t("recoverability.badges.saveError") }
        : saves.sets.length > 0
          ? { tone: "recorded", label: t("recoverability.badges.savesListed") }
          : { tone: "unverified", label: t("recoverability.badges.noSavesListed") };

  const totalSavedFiles = saves.state === "loaded"
    ? saves.sets.reduce((sum, item) => sum + item.fileCount, 0)
    : 0;

  const dependencyBadge: { tone: RecoverabilityBadgeTone; label: string } =
    store === "playstation"
      ? { tone: "unavailable", label: t("recoverability.badges.catalogOnly") }
      : metadataIssues.length > 0
        ? { tone: "unverified", label: t("recoverability.badges.incompleteMetadata") }
        : { tone: "unverified", label: t("recoverability.badges.unverifiedDependencies") };

  const restoreBadge: { tone: RecoverabilityBadgeTone; label: string } =
    store === "playstation"
      ? { tone: "unavailable", label: t("recoverability.badges.notSupported") }
      : effectiveVolumeTotal > 1
        ? { tone: "recorded", label: t("recoverability.badges.multiVolume") }
        : { tone: "recorded", label: t("recoverability.badges.guidance") };

  const offlineBadge: { tone: RecoverabilityBadgeTone; label: string } =
    offlineStatus.state === "loading"
      ? { tone: "unverified", label: t("recoverability.badges.loading") }
      : offlineStatus.state === "error"
        ? { tone: "unavailable", label: t("recoverability.badges.unavailable") }
        : offlineStatus.reportedAt
          ? { tone: "recorded", label: t("recoverability.badges.userReported") }
          : { tone: "unverified", label: t("recoverability.badges.notVerified") };

  return (
    <section className="space-y-3 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3 text-xs">
      <h4 className="font-semibold text-white">{t("views.media.recoverability.title")}</h4>

      <div data-recoverability-section="integrity" className="space-y-2 rounded-sm border border-white/10 bg-[color:var(--surface-panel)] p-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h5 className="font-semibold text-white">{t("recoverability.sections.integrity")}</h5>
          <SectionBadge tone={integrityBadge.tone} label={integrityBadge.label} />
        </div>
        <p>{t(verified ? "views.media.recoverability.verified" : "views.media.recoverability.unverified")}</p>
        {history.state === "loaded" && (
          <p>
            {history.timestamp
              ? t("verificationHistory.lastSuccess", { time: formatLocaleDateTime(history.timestamp, i18n.language) })
              : t("verificationHistory.none")}
          </p>
        )}
        {history.state === "error" && <p role="alert">{t("verificationHistory.error")}: {history.message}</p>}
        <RememberedArchiveLocations
          key={JSON.stringify(["locations", path, archiveId])}
          path={path}
          archiveId={archiveId}
          discovered={copies.state === "loaded" ? copies.result.copies.map((copy) => copy.path) : []}
          disabled={disabled}
          onInspect={onInspectCopy}
        />
        <div className="space-y-2 border-t border-white/10 pt-2">
          <h5 className="font-semibold text-white">{t("volumeDiscovery.title")}</h5>
          <p>{t("volumeDiscovery.hint")}</p>
          <button
            type="button"
            className="rounded border border-white/20 px-2 py-1 disabled:opacity-50"
            onClick={() => void searchVolumes()}
            disabled={disabled || volumes.state === "loading"}
          >
            {t(volumes.state === "loading" ? "volumeDiscovery.searching" : "volumeDiscovery.search")}
          </button>
          {volumes.state === "error" && <p role="alert">{t("volumeDiscovery.error")}: {volumes.message}</p>}
          {volumes.state === "loaded" && (
            <>
              <p>{t("volumeDiscovery.summary", { found: volumes.report.total - volumes.report.notDiscovered.length, total: volumes.report.total })}</p>
              {volumes.report.notDiscovered.length > 0 && <p>{t("volumeDiscovery.notDiscovered")}: {volumes.report.notDiscovered.join(", ")}</p>}
              {volumes.report.issues.map((issue) => (
                <p role="alert" key={`${issue.index}:${issue.path}`} className="break-all">
                  {t("volumeDiscovery.issue", { index: issue.index, path: issue.path })}: {issue.message}
                </p>
              ))}
            </>
          )}
        </div>
        <div className="space-y-2 border-t border-white/10 pt-2">
          <h5 className="font-semibold text-white">{t("archiveCopies.title")}</h5>
          <p>{t("archiveCopies.hint")}</p>
          <button
            type="button"
            className="rounded border border-white/20 px-2 py-1 disabled:opacity-50"
            onClick={() => void searchCopies()}
            disabled={disabled || copies.state === "loading"}
          >
            {t(copies.state === "loading" ? "archiveCopies.searching" : "archiveCopies.search")}
          </button>
          {copies.state === "error" && <p role="alert">{t("archiveCopies.error")}: {copies.message}</p>}
          {copies.state === "loaded" && (
            <>
              {copies.result.copies.length === 0 && <p>{t("archiveCopies.none")}</p>}
              {copies.result.copies.length > 0 && copies.result.summary && (
                <div className="space-y-1 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2 text-[11px]">
                  <p className="text-zinc-200">
                    {t("archiveCopies.summaryLine", {
                      copies: copies.result.summary.totalCopies,
                      volumes: copies.result.summary.distinctMountedVolumes,
                    })}
                  </p>
                  {copies.result.summary.sameVolumeCopies > 0 && (
                    <p className="text-amber-300">
                      {t("archiveCopies.sameVolumeWarning", {
                        count: copies.result.summary.sameVolumeCopies,
                      })}
                    </p>
                  )}
                  {copies.result.summary.localSyncFolderCopies > 0 && (
                    <p className="text-amber-300">
                      {t("archiveCopies.syncFolderWarning")}
                    </p>
                  )}
                </div>
              )}
              {copies.result.copies.map((copy) => (
                <div key={copy.path} className="space-y-1 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)]/70 p-2 break-all">
                  <div className="flex flex-wrap items-center gap-1.5">
                    {copy.location && (
                      <span className="rounded-sm border border-white/15 bg-white/[0.04] px-1.5 py-0.5 text-[10px] font-semibold text-zinc-200">
                        {t(`copyStorageKind.${copy.location.storageKind}`)}
                      </span>
                    )}
                    {copy.verificationStatus && (
                      <span
                        className={`rounded-sm border px-1.5 py-0.5 text-[10px] font-semibold ${
                          copy.verificationStatus === "stale_historical"
                            ? "border-amber-400/40 bg-amber-500/10 text-amber-200"
                            : copy.verificationStatus === "verified_historical"
                              ? "border-emerald-500/35 bg-emerald-500/10 text-emerald-200"
                              : "border-white/15 bg-white/[0.04] text-zinc-300"
                        }`}
                      >
                        {t(`copyVerification.${copy.verificationStatus}`)}
                      </span>
                    )}
                    {copy.location?.syncProvider && (
                      <span className="text-[10px] text-amber-200">
                        {copy.location.syncProvider}
                      </span>
                    )}
                    {copy.location?.volumeMount && (
                      <span className="text-[10px] text-zinc-400">
                        {copy.location.volumeLabel
                          ? `${copy.location.volumeMount} (${copy.location.volumeLabel})`
                          : copy.location.volumeMount}
                      </span>
                    )}
                  </div>
                  {onInspectCopy
                    ? (
                      <button
                        type="button"
                        className="text-left text-cyan-300 underline disabled:opacity-50"
                        disabled={disabled}
                        onClick={() => onInspectCopy(copy.path)}
                      >
                        {copy.path}
                      </button>
                    )
                    : <span>{copy.path}</span>}
                  <p>
                    {copy.lastVerifiedAt
                      ? t("verificationHistory.lastSuccess", { time: formatLocaleDateTime(copy.lastVerifiedAt, i18n.language) })
                      : t("verificationHistory.none")}
                  </p>
                  {copy.location?.storageKind === "local_sync_folder" && (
                    <p className="text-[11px] text-amber-300">
                      {t("archiveCopies.syncNotRemoteProof")}
                    </p>
                  )}
                  {copy.location?.storageKind === "network_or_virtual" && (
                    <p className="text-[11px] text-amber-300">
                      {t("archiveCopies.networkUnverified")}
                    </p>
                  )}
                </div>
              ))}
              {copies.result.errors.map((error) => (
                <p role="alert" key={error.folder}>{t("archiveCopies.folderError", { folder: error.folder })}: {error.message}</p>
              ))}
            </>
          )}
        </div>
      </div>

      <div data-recoverability-section="saves" className="space-y-1.5 rounded-sm border border-white/10 bg-[color:var(--surface-panel)] p-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h5 className="font-semibold text-white">{t("recoverability.sections.saves")}</h5>
          <SectionBadge tone={savesBadge.tone} label={savesBadge.label} />
        </div>
        {saves.state === "loading" && <p>{t("views.media.recoverability.savesLoading")}</p>}
        {saves.state === "loaded" && (
          <>
            <p>
              {saves.sets.length > 0
                ? t("views.media.recoverability.savesIncluded", { count: saves.sets.length })
                : t("views.media.recoverability.noSaves")}
            </p>
            {saves.sets.length > 0 && (
              <>
                <p className="text-zinc-300">{t("recoverability.saves.fileCount", { files: totalSavedFiles })}</p>
                <ul className="space-y-1 text-[11px] text-zinc-400">
                  {saves.sets.map((set, idx) => (
                    <li key={`${set.source}:${idx}`} className="break-all">
                      {t("recoverability.saves.setItem", { source: set.source, files: set.fileCount })}
                    </li>
                  ))}
                </ul>
              </>
            )}
          </>
        )}
        {saves.state === "error" && <p role="alert">{t("views.media.recoverability.savesError")}: {saves.message}</p>}
      </div>

      <div data-recoverability-section="dependencies" className="space-y-1.5 rounded-sm border border-white/10 bg-[color:var(--surface-panel)] p-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h5 className="font-semibold text-white">{t("recoverability.sections.dependencies")}</h5>
          <SectionBadge tone={dependencyBadge.tone} label={dependencyBadge.label} />
        </div>
        <p>{t("views.media.recoverability.store", { store: t(`stores.${store}`) })}</p>
        <p className="text-zinc-300">{t(dependencyKey)}</p>
        {metadataIssues.length > 0 && (
          <div role="note" className="space-y-1 rounded-sm border border-amber-500/35 bg-amber-500/10 p-2 text-amber-100">
            <p className="font-semibold text-amber-200">{t("recoverability.metadata.incompleteTitle")}</p>
            <ul className="list-disc space-y-0.5 pl-4 text-[11px]">
              {metadataIssues.map((issue) => (
                <li key={issue}>{t(`recoverability.metadata.${issue}`)}</li>
              ))}
            </ul>
          </div>
        )}
        <p className="text-amber-200">{t("views.media.recoverability.limitations")}</p>
      </div>

      <div data-recoverability-section="restore-steps" className="space-y-1.5 rounded-sm border border-white/10 bg-[color:var(--surface-panel)] p-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h5 className="font-semibold text-white">{t("recoverability.sections.restoreSteps")}</h5>
          <SectionBadge tone={restoreBadge.tone} label={restoreBadge.label} />
        </div>
        <p>{t(guidanceKey)}</p>
        {effectiveVolumeTotal > 1 && (
          <p className="text-zinc-300">{t("recoverability.restoreSteps.multiVolume", { total: effectiveVolumeTotal })}</p>
        )}
        {metadataIssues.includes("missingStoreSnapshot") && (
          <p className="text-amber-200">{t("recoverability.restoreSteps.missingSnapshot")}</p>
        )}
      </div>

      <div data-recoverability-section="offline-play" className="space-y-1.5 rounded-sm border border-white/10 bg-[color:var(--surface-panel)] p-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h5 className="font-semibold text-white">{t("recoverability.sections.offlinePlay")}</h5>
          <SectionBadge tone={offlineBadge.tone} label={offlineBadge.label} />
        </div>
        <p>{t("views.media.recoverability.offlineUnknown")}</p>
        <OfflinePlayReport
          key={JSON.stringify(["offline", path, archiveId])}
          path={path}
          archiveId={archiveId}
          disabled={disabled}
          onStatusChange={setOfflineStatus}
        />
      </div>
    </section>
  );
}
