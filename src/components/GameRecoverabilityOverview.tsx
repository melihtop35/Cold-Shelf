import { ChevronDown, ChevronRight, ShieldAlert } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  inspectColdShelfMedia,
  lastArchiveVerification,
  listSaveBackups,
  listSaveSets,
  listVerifiedSaveLocations,
  type ArchiveManifest,
  type SaveSetSummary,
  type UnifiedGameEntry,
} from "../types/ipc";
import { formatLocaleDate, formatLocaleDateTime, localizeMediaLabel } from "../utils/i18nFormat";
import {
  analyzeArchiveMetadataCompleteness,
  analyzeGameMetadataCompleteness,
  getSessionVerification,
  getStoreDependencyKey,
  getStoreRestoreGuideKey,
  recoverabilityBadgeClasses,
  type OfflineReportUiState,
  type RecoverabilityBadgeTone,
} from "../utils/recoverability";
import { OfflinePlayReport } from "./OfflinePlayReport";

interface GameRecoverabilityOverviewProps {
  game: UnifiedGameEntry;
  copiesCount?: number;
  otherCopiesHaveArchives?: boolean;
  selectedArchiveId?: string | null;
  defaultExpanded?: boolean;
  onInspectArchivePath?: (path: string) => void;
}

type ArchiveInspectState =
  | { state: "none" }
  | { state: "loading" }
  | { state: "matching"; manifest: ArchiveManifest }
  | { state: "mismatch"; expectedId: string; foundId: string }
  | { state: "unavailable"; message: string };

type HistoryState =
  | { state: "idle" | "loading" }
  | { state: "loaded"; timestamp: string | null }
  | { state: "error"; message: string };

type ArchiveSavesState =
  | { state: "idle" | "loading" }
  | { state: "loaded"; sets: SaveSetSummary[] }
  | { state: "error"; message: string };

type StandaloneSavesState =
  | { state: "idle" | "loading" }
  | {
      state: "loaded";
      backupCount: number | null;
      backupError: string | null;
      verifiedCount: number | null;
      verifiedError: string | null;
    };

function SectionBadge({ tone, label }: { tone: RecoverabilityBadgeTone; label: string }) {
  return (
    <span className={`rounded-sm border px-2 py-0.5 font-mono text-[10px] font-semibold uppercase ${recoverabilityBadgeClasses(tone)}`}>
      {label}
    </span>
  );
}

export function GameRecoverabilityOverview({
  game,
  copiesCount = 1,
  otherCopiesHaveArchives = false,
  selectedArchiveId,
  defaultExpanded = false,
  onInspectArchivePath,
}: GameRecoverabilityOverviewProps) {
  const { t, i18n } = useTranslation();
  const gameKey = `${game.store}:${game.storeAppId}`;
  const [open, setOpen] = useState(defaultExpanded);
  const [localArchiveId, setLocalArchiveId] = useState<string>(
    () => game.shelfArchives[0]?.archiveId ?? "",
  );
  const [archiveCheck, setArchiveCheck] = useState<ArchiveInspectState>({ state: "none" });
  const [history, setHistory] = useState<HistoryState>({ state: "idle" });
  const [archiveSaves, setArchiveSaves] = useState<ArchiveSavesState>({ state: "idle" });
  const [standaloneSaves, setStandaloneSaves] = useState<StandaloneSavesState>({ state: "idle" });
  const [offlineStatus, setOfflineStatus] = useState<OfflineReportUiState>({ state: "loading" });
  const generationRef = useRef(0);

  useEffect(() => {
    setLocalArchiveId(game.shelfArchives[0]?.archiveId ?? "");
  }, [gameKey, game.shelfArchives]);

  const effectiveArchiveId = selectedArchiveId !== undefined ? selectedArchiveId : localArchiveId;
  const activeArchive = useMemo(
    () =>
      game.shelfArchives.find((archive) => archive.archiveId === effectiveArchiveId) ??
      game.shelfArchives[0] ??
      null,
    [game.shelfArchives, effectiveArchiveId],
  );

  useEffect(() => {
    if (!open) return;
    const generation = ++generationRef.current;

    setStandaloneSaves({ state: "loading" });
    void Promise.allSettled([
      listSaveBackups(gameKey),
      listVerifiedSaveLocations(gameKey),
    ]).then(([backupsRes, verifiedRes]) => {
      if (generation !== generationRef.current) return;
      setStandaloneSaves({
        state: "loaded",
        backupCount:
          backupsRes.status === "fulfilled"
            ? (Array.isArray(backupsRes.value) ? backupsRes.value.length : 0)
            : null,
        backupError: backupsRes.status === "rejected" ? String(backupsRes.reason) : null,
        verifiedCount:
          verifiedRes.status === "fulfilled"
            ? (Array.isArray(verifiedRes.value) ? verifiedRes.value.length : 0)
            : null,
        verifiedError: verifiedRes.status === "rejected" ? String(verifiedRes.reason) : null,
      });
    });

    if (!activeArchive) {
      setArchiveCheck({ state: "none" });
      setHistory({ state: "idle" });
      setArchiveSaves({ state: "idle" });
      setOfflineStatus({ state: "loaded", reportedAt: null });
      return () => {
        generationRef.current += 1;
      };
    }

    setArchiveCheck({ state: "loading" });
    setHistory({ state: "loading" });
    setArchiveSaves({ state: "loading" });
    setOfflineStatus({ state: "loading" });

    void inspectColdShelfMedia(activeArchive.archivePath).then(
      (manifest) => {
        if (generation !== generationRef.current) return;
        if (!manifest || manifest.archive_id !== activeArchive.archiveId) {
          setArchiveCheck({
            state: "mismatch",
            expectedId: activeArchive.archiveId,
            foundId: manifest?.archive_id ?? "",
          });
          setHistory({ state: "idle" });
          setArchiveSaves({ state: "idle" });
          return;
        }
        setArchiveCheck({ state: "matching", manifest });

        void lastArchiveVerification(activeArchive.archivePath, activeArchive.archiveId).then(
          (timestamp) => {
            if (generation === generationRef.current) {
              setHistory({ state: "loaded", timestamp });
            }
          },
          (reason: unknown) => {
            if (generation === generationRef.current) {
              setHistory({ state: "error", message: String(reason) });
            }
          },
        );

        void listSaveSets(activeArchive.archivePath, activeArchive.archiveId).then(
          (sets) => {
            if (generation === generationRef.current) {
              setArchiveSaves({ state: "loaded", sets: Array.isArray(sets) ? sets : [] });
            }
          },
          (reason: unknown) => {
            if (generation === generationRef.current) {
              setArchiveSaves({ state: "error", message: String(reason) });
            }
          },
        );
      },
      (reason: unknown) => {
        if (generation !== generationRef.current) return;
        setArchiveCheck({ state: "unavailable", message: String(reason) });
        setHistory({ state: "idle" });
        setArchiveSaves({ state: "idle" });
      },
    );

    return () => {
      generationRef.current += 1;
    };
  }, [open, gameKey, activeArchive?.archiveId, activeArchive?.archivePath]);

  const matchingManifest = archiveCheck.state === "matching" ? archiveCheck.manifest : null;
  const metadataIssues = useMemo(() => {
    const gameIssues = analyzeGameMetadataCompleteness(game, activeArchive);
    const archiveIssues = matchingManifest
      ? analyzeArchiveMetadataCompleteness(matchingManifest)
      : [];
    return Array.from(new Set([...gameIssues, ...archiveIssues]));
  }, [game, activeArchive, matchingManifest]);

  const effectiveVolumeTotal =
    matchingManifest?.volume?.total ?? activeArchive?.volumeCount ?? 1;
  const isProtectedXbox = game.archivalBlockedReason === "protected_xbox_package";
  const isNotArchivable = game.store === "playstation" || isProtectedXbox;

  const sessionVerified = Boolean(
    activeArchive &&
      archiveCheck.state === "matching" &&
      getSessionVerification(activeArchive.archivePath, activeArchive.archiveId),
  );
  const collapsedSessionVerified = Boolean(
    activeArchive &&
      getSessionVerification(activeArchive.archivePath, activeArchive.archiveId),
  );

  const integrityBadge: { tone: RecoverabilityBadgeTone; label: string } = !activeArchive
    ? { tone: "unverified", label: t("recoverability.badges.noArchive") }
    : archiveCheck.state === "loading"
      ? { tone: "unverified", label: t("recoverability.badges.loading") }
      : archiveCheck.state === "unavailable"
        ? { tone: "unavailable", label: t("recoverability.badges.unavailable") }
        : archiveCheck.state === "mismatch"
          ? { tone: "unavailable", label: t("recoverability.badges.mismatch") }
          : sessionVerified
            ? { tone: "verified", label: t("recoverability.badges.verifiedSession") }
            : history.state === "loaded" && history.timestamp
              ? { tone: "recorded", label: t("recoverability.badges.historicalOnly") }
              : { tone: "unverified", label: t("recoverability.badges.notVerified") };

  const totalSavedFiles =
    archiveSaves.state === "loaded"
      ? archiveSaves.sets.reduce((sum, item) => sum + item.fileCount, 0)
      : 0;

  const savesBadge: { tone: RecoverabilityBadgeTone; label: string } =
    activeArchive && archiveCheck.state === "loading"
      ? { tone: "unverified", label: t("recoverability.badges.loading") }
      : activeArchive &&
          (archiveCheck.state === "unavailable" || archiveCheck.state === "mismatch")
        ? { tone: "unavailable", label: t("recoverability.badges.unavailable") }
        : activeArchive && archiveSaves.state === "loading"
          ? { tone: "unverified", label: t("recoverability.badges.loading") }
          : activeArchive && archiveSaves.state === "error"
            ? { tone: "unavailable", label: t("recoverability.badges.saveError") }
            : (activeArchive &&
                  archiveSaves.state === "loaded" &&
                  archiveSaves.sets.length > 0) ||
                (standaloneSaves.state === "loaded" &&
                  (standaloneSaves.backupCount ?? 0) > 0)
              ? { tone: "recorded", label: t("recoverability.badges.savesListed") }
              : { tone: "unverified", label: t("recoverability.badges.noSavesListed") };

  const dependencyBadge: { tone: RecoverabilityBadgeTone; label: string } =
    game.store === "playstation"
      ? { tone: "unavailable", label: t("recoverability.badges.catalogOnly") }
      : metadataIssues.length > 0
        ? { tone: "unverified", label: t("recoverability.badges.incompleteMetadata") }
        : { tone: "unverified", label: t("recoverability.badges.unverifiedDependencies") };

  const restoreBadge: { tone: RecoverabilityBadgeTone; label: string } = isNotArchivable
    ? { tone: "unavailable", label: t("recoverability.badges.notSupported") }
    : !activeArchive
      ? { tone: "unverified", label: t("recoverability.badges.noArchive") }
      : effectiveVolumeTotal > 1
        ? { tone: "recorded", label: t("recoverability.badges.multiVolume") }
        : { tone: "recorded", label: t("recoverability.badges.guidance") };

  const offlineBadge: { tone: RecoverabilityBadgeTone; label: string } = !activeArchive
    ? { tone: "unverified", label: t("recoverability.badges.notVerified") }
    : archiveCheck.state === "loading"
      ? { tone: "unverified", label: t("recoverability.badges.loading") }
      : archiveCheck.state === "unavailable" || archiveCheck.state === "mismatch"
        ? { tone: "unavailable", label: t("recoverability.badges.unavailable") }
        : offlineStatus.state === "loading"
          ? { tone: "unverified", label: t("recoverability.badges.loading") }
          : offlineStatus.state === "error"
            ? { tone: "unavailable", label: t("recoverability.badges.unavailable") }
            : offlineStatus.reportedAt
              ? { tone: "recorded", label: t("recoverability.badges.userReported") }
              : { tone: "unverified", label: t("recoverability.badges.notVerified") };

  return (
    <section
      aria-label={t("recoverability.panelTitle")}
      className="space-y-3 rounded-sm border border-white/10 bg-[color:var(--surface-panel)] p-3.5 text-xs text-zinc-200"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="space-y-0.5">
          <div className="flex flex-wrap items-center gap-2">
            <ShieldAlert className="h-4 w-4 text-amber-400" aria-hidden="true" />
            <h3 className="text-sm font-semibold text-white">{t("recoverability.panelTitle")}</h3>
          </div>
          <p className="text-[11px] text-zinc-400">
            {t("recoverability.panelSummary", {
              store: t(`stores.${game.store}`),
              archives: game.shelfArchives.length,
            })}
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          {!open && (
            <>
              <SectionBadge
                tone={game.shelfArchives.length > 0 ? "recorded" : "unverified"}
                label={t(
                  game.shelfArchives.length > 0
                    ? "recoverability.badges.archiveCataloged"
                    : "recoverability.badges.noArchive",
                )}
              />
              <SectionBadge tone={dependencyBadge.tone} label={dependencyBadge.label} />
              <SectionBadge
                tone={collapsedSessionVerified ? "verified" : "unverified"}
                label={t(
                  collapsedSessionVerified
                    ? "recoverability.badges.verifiedSession"
                    : "recoverability.badges.notVerified",
                )}
              />
            </>
          )}
          <button
            type="button"
            aria-expanded={open}
            onClick={() => setOpen((current) => !current)}
            className="inline-flex items-center gap-1 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2.5 py-1 text-[11px] font-medium text-zinc-200 hover:border-amber-400"
          >
            {open
              ? <ChevronDown className="h-3.5 w-3.5" aria-hidden="true" />
              : <ChevronRight className="h-3.5 w-3.5" aria-hidden="true" />}
            {t(open ? "recoverability.collapse" : "recoverability.expand")}
          </button>
        </div>
      </div>

      {open && (
        <div className="space-y-3 border-t border-white/10 pt-3">
          {copiesCount > 1 && (
            <p className="text-[11px] text-zinc-400">
              {t("recoverability.scopeMultiCopy", {
                store: t(`stores.${game.store}`),
                appId: game.storeAppId,
              })}
            </p>
          )}
          {game.shelfArchives.length === 0 && otherCopiesHaveArchives && (
            <p className="rounded-sm border border-sky-500/30 bg-sky-500/10 p-2 text-[11px] text-sky-200">
              {t("recoverability.otherCopyHasArchives")}
            </p>
          )}

          {selectedArchiveId === undefined && game.shelfArchives.length > 1 && (
            <label className="block text-xs text-zinc-300">
              <span>{t("recoverability.selectArchive")}</span>
              <select
                value={activeArchive?.archiveId ?? ""}
                onChange={(event) => setLocalArchiveId(event.target.value)}
                className="mt-1 block w-full rounded-sm border border-white/15 bg-[color:var(--surface-base)] p-1.5 font-mono text-xs text-zinc-200"
              >
                {game.shelfArchives.map((archive) => (
                  <option key={archive.archiveId} value={archive.archiveId}>
                    {formatLocaleDate(archive.archivedAt, i18n.language)} ·{" "}
                    {localizeMediaLabel(t, archive.mediaLabel)} · {archive.archivePath}
                  </option>
                ))}
              </select>
            </label>
          )}

          {/* 1. Archive integrity */}
          <div
            data-recoverability-section="integrity"
            className="space-y-1.5 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2.5"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h4 className="font-semibold text-white">{t("recoverability.sections.integrity")}</h4>
              <SectionBadge tone={integrityBadge.tone} label={integrityBadge.label} />
            </div>
            {!activeArchive && (
              <p className="text-zinc-300">{t("recoverability.noArchivesForCopy")}</p>
            )}
            {activeArchive && archiveCheck.state === "loading" && (
              <p className="text-zinc-400">{t("recoverability.checkingArchive")}</p>
            )}
            {activeArchive && archiveCheck.state === "unavailable" && (
              <p className="text-rose-300">
                {t("recoverability.archiveUnavailable", { path: activeArchive.archivePath })}:{" "}
                {archiveCheck.message}
              </p>
            )}
            {activeArchive && archiveCheck.state === "mismatch" && (
              <p role="alert" className="text-rose-300">
                {t("recoverability.archiveMismatch", {
                  expected: archiveCheck.expectedId,
                  found: archiveCheck.foundId || t("common.unknown"),
                })}
              </p>
            )}
            {activeArchive && archiveCheck.state === "matching" && (
              <>
                <p className="break-all font-mono text-[11px] text-zinc-400">
                  {activeArchive.archivePath}
                </p>
                <p>
                  {t(
                    sessionVerified
                      ? "views.media.recoverability.verified"
                      : "views.media.recoverability.unverified",
                  )}
                </p>
                {history.state === "loaded" && (
                  <p>
                    {history.timestamp
                      ? t("verificationHistory.lastSuccess", {
                          time: formatLocaleDateTime(history.timestamp, i18n.language),
                        })
                      : t("verificationHistory.none")}
                  </p>
                )}
                {history.state === "error" && (
                  <p role="alert">{t("verificationHistory.error")}: {history.message}</p>
                )}
              </>
            )}
            {activeArchive && onInspectArchivePath && (
              <button
                type="button"
                onClick={() => onInspectArchivePath(activeArchive.archivePath)}
                className="rounded-sm border border-white/20 bg-[color:var(--surface-plate)] px-2.5 py-1 text-[11px] font-medium text-amber-200 hover:border-amber-400"
              >
                {t("recoverability.openInMediaButton")}
              </button>
            )}
          </div>

          {/* 2. Save inclusion */}
          <div
            data-recoverability-section="saves"
            className="space-y-1.5 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2.5"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h4 className="font-semibold text-white">{t("recoverability.sections.saves")}</h4>
              <SectionBadge tone={savesBadge.tone} label={savesBadge.label} />
            </div>
            {!activeArchive && (
              <p className="text-zinc-300">{t("recoverability.saves.noArchiveSets")}</p>
            )}
            {activeArchive && archiveCheck.state === "loading" && (
              <p className="text-zinc-400">{t("views.media.recoverability.savesLoading")}</p>
            )}
            {activeArchive &&
              (archiveCheck.state === "unavailable" || archiveCheck.state === "mismatch") && (
                <p className="text-zinc-400">{t("recoverability.saves.archiveSetsUnavailable")}</p>
              )}
            {activeArchive && archiveCheck.state === "matching" && (
              <>
                {archiveSaves.state === "loading" && (
                  <p>{t("views.media.recoverability.savesLoading")}</p>
                )}
                {archiveSaves.state === "loaded" && (
                  <>
                    <p>
                      {archiveSaves.sets.length > 0
                        ? t("views.media.recoverability.savesIncluded", {
                            count: archiveSaves.sets.length,
                          })
                        : t("views.media.recoverability.noSaves")}
                    </p>
                    {archiveSaves.sets.length > 0 && (
                      <>
                        <p className="text-zinc-300">
                          {t("recoverability.saves.fileCount", { files: totalSavedFiles })}
                        </p>
                        <ul className="space-y-1 text-[11px] text-zinc-400">
                          {archiveSaves.sets.map((set, idx) => (
                            <li key={`${set.source}:${idx}`} className="break-all">
                              {t("recoverability.saves.setItem", {
                                source: set.source,
                                files: set.fileCount,
                              })}
                            </li>
                          ))}
                        </ul>
                      </>
                    )}
                  </>
                )}
                {archiveSaves.state === "error" && (
                  <p role="alert">
                    {t("views.media.recoverability.savesError")}: {archiveSaves.message}
                  </p>
                )}
              </>
            )}

            <div className="space-y-1 border-t border-white/10 pt-2 text-[11px] text-zinc-300">
              {standaloneSaves.state === "loading" && (
                <p>{t("recoverability.saves.loadingStandalone")}</p>
              )}
              {standaloneSaves.state === "loaded" && (
                <>
                  <p>
                    {standaloneSaves.backupError
                      ? `${t("recoverability.saves.standaloneError")}: ${standaloneSaves.backupError}`
                      : (standaloneSaves.backupCount ?? 0) > 0
                        ? t("recoverability.saves.standaloneBackups", {
                            count: standaloneSaves.backupCount,
                          })
                        : t("recoverability.saves.noStandaloneBackups")}
                  </p>
                  <p>
                    {standaloneSaves.verifiedError
                      ? `${t("recoverability.saves.verifiedError")}: ${standaloneSaves.verifiedError}`
                      : (standaloneSaves.verifiedCount ?? 0) > 0
                        ? t("recoverability.saves.verifiedLocations", {
                            count: standaloneSaves.verifiedCount,
                          })
                        : t("recoverability.saves.noVerifiedLocations")}
                  </p>
                </>
              )}
              <p className="text-zinc-400">{t("recoverability.saves.coverageNote")}</p>
            </div>
          </div>

          {/* 3. Launcher and license dependencies */}
          <div
            data-recoverability-section="dependencies"
            className="space-y-1.5 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2.5"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h4 className="font-semibold text-white">
                {t("recoverability.sections.dependencies")}
              </h4>
              <SectionBadge tone={dependencyBadge.tone} label={dependencyBadge.label} />
            </div>
            <p>{t("views.media.recoverability.store", { store: t(`stores.${game.store}`) })}</p>
            <p className="text-zinc-300">{t(getStoreDependencyKey(game.store))}</p>
            {isProtectedXbox && (
              <p className="text-amber-200">{t("recoverability.dependencies.protectedXbox")}</p>
            )}
            {game.gamePassCatalog && !game.status.ownedCloudOnly && (
              <p className="text-amber-200">{t("recoverability.dependencies.gamePass")}</p>
            )}
            {metadataIssues.length > 0 && (
              <div
                role="note"
                className="space-y-1 rounded-sm border border-amber-500/35 bg-amber-500/10 p-2 text-amber-100"
              >
                <p className="font-semibold text-amber-200">
                  {t("recoverability.metadata.incompleteTitle")}
                </p>
                <ul className="list-disc space-y-0.5 pl-4 text-[11px]">
                  {metadataIssues.map((issue) => (
                    <li key={issue}>{t(`recoverability.metadata.${issue}`)}</li>
                  ))}
                </ul>
              </div>
            )}
            <p className="text-amber-200">{t("views.media.recoverability.limitations")}</p>
          </div>

          {/* 4. Known restore steps */}
          <div
            data-recoverability-section="restore-steps"
            className="space-y-1.5 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2.5"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h4 className="font-semibold text-white">
                {t("recoverability.sections.restoreSteps")}
              </h4>
              <SectionBadge tone={restoreBadge.tone} label={restoreBadge.label} />
            </div>
            <p>{t(getStoreRestoreGuideKey(game.store))}</p>
            {isNotArchivable && (
              <p className="text-amber-200">{t("recoverability.restoreSteps.notSupported")}</p>
            )}
            {!isNotArchivable && !activeArchive && (
              <p className="text-zinc-400">{t("recoverability.restoreSteps.noArchiveYet")}</p>
            )}
            {activeArchive && effectiveVolumeTotal > 1 && (
              <p className="text-zinc-300">
                {t("recoverability.restoreSteps.multiVolume", { total: effectiveVolumeTotal })}
              </p>
            )}
            {metadataIssues.includes("missingStoreSnapshot") && (
              <p className="text-amber-200">{t("recoverability.restoreSteps.missingSnapshot")}</p>
            )}
          </div>

          {/* 5. Offline-play verification */}
          <div
            data-recoverability-section="offline-play"
            className="space-y-1.5 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2.5"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h4 className="font-semibold text-white">
                {t("recoverability.sections.offlinePlay")}
              </h4>
              <SectionBadge tone={offlineBadge.tone} label={offlineBadge.label} />
            </div>
            <p>{t("views.media.recoverability.offlineUnknown")}</p>
            {!activeArchive && (
              <p className="text-zinc-400">{t("recoverability.offlinePlay.requiresArchive")}</p>
            )}
            {activeArchive &&
              (archiveCheck.state === "unavailable" || archiveCheck.state === "mismatch") && (
                <p className="text-zinc-400">{t("recoverability.offlinePlay.unavailable")}</p>
              )}
            {activeArchive && archiveCheck.state === "matching" && (
              <OfflinePlayReport
                key={JSON.stringify([
                  "game-offline",
                  activeArchive.archivePath,
                  activeArchive.archiveId,
                ])}
                path={activeArchive.archivePath}
                archiveId={activeArchive.archiveId}
                disabled={false}
                onStatusChange={setOfflineStatus}
              />
            )}
          </div>
        </div>
      )}
    </section>
  );
}
