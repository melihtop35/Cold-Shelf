import { FilePlus2, FolderPlus, History, LoaderCircle, Search, ShieldCheck, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  addVerifiedSaveLocation,
  createOriginalSaveBackupDirectory,
  createSaveBackup,
  deleteSaveBackup,
  discoverSaveCandidates,
  formatBytes,
  listSaveBackups,
  listVerifiedSaveLocations,
  pickArchiveExtraFiles,
  pickArchiveExtraFolder,
  pickArchiveOutputDir,
  previewSaveBackupRestore,
  removeVerifiedSaveLocation,
  restoreSaveBackup,
  type GameEntry,
  type SaveBackupVersionSummary,
  type SaveCandidate,
  type SaveDiscoveryReport,
  type SaveRestorePreview,
  type SaveRestoreResult,
  type UnifiedGameEntry,
  type VerifiedSaveLocation,
} from "../types/ipc";
import { CloudConflictPanel } from "./CloudConflictPanel";
import { useTaskProgress } from "../hooks/useTaskProgress";
import { formatTaskProgressText, MiniProgressBar } from "./MiniProgressBar";

function savePathKey(path: string): string {
  if (/^[a-z]:[\\/]/i.test(path) || path.startsWith("\\\\")) {
    return path.replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
  }
  return path.replace(/\/+$/, "") || "/";
}

function candidateSourceKey(source: string): string {
  switch (source) {
    case "ludusavi_manifest":
      return "saveDiscovery.databaseSource";
    case "ubisoft_savegames":
      return "saveDiscovery.sources.ubisoft_savegames";
    case "gog_galaxy_storage":
      return "saveDiscovery.sources.gog_galaxy_storage";
    case "xbox_wgs":
      return "saveDiscovery.sources.xbox_wgs";
    case "xbox_roaming_state":
      return "saveDiscovery.sources.xbox_roaming_state";
    case "documents_ea":
      return "saveDiscovery.sources.documents_ea";
    case "documents_bioware":
      return "saveDiscovery.sources.documents_bioware";
    case "epic_launcher_saves":
      return "saveDiscovery.sources.epic_launcher_saves";
    case "saved_games":
      return "saveDiscovery.sources.saved_games";
    case "documents_game":
      return "saveDiscovery.sources.documents_game";
    case "documents_my_games":
      return "saveDiscovery.sources.documents_my_games";
    case "roaming_appdata":
      return "saveDiscovery.sources.roaming_appdata";
    case "local_data_savegames":
      return "saveDiscovery.sources.local_data_savegames";
    case "local_low":
      return "saveDiscovery.sources.local_low";
    case "local_low_developer":
      return "saveDiscovery.sources.local_low_developer";
    case "xdg_data":
      return "saveDiscovery.sources.xdg_data";
    case "xdg_config":
      return "saveDiscovery.sources.xdg_config";
    case "game_directory":
      return "saveDiscovery.sources.game_directory";
    case "steam_userdata_remote":
      return "saveDiscovery.sources.steam_userdata_remote";
    default:
      return "saveDiscovery.heuristicSource";
  }
}

function toGameEntry(game: UnifiedGameEntry): GameEntry {
  if (game.installedGame) return game.installedGame;
  return {
    title: game.title,
    store: game.store,
    storeAppId: game.storeAppId,
    buildVersion: game.buildVersion,
    installPath: game.installPath ?? "",
    installDirName: game.installDirName ?? game.title,
    executableRelPath: game.executableRelPath ?? undefined,
    sizeBytes: game.sizeBytes,
    platform: game.platform,
  };
}

export function GameSaveBackups({ game }: { game: UnifiedGameEntry }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [loaded, setLoaded] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [report, setReport] = useState<SaveDiscoveryReport | null>(null);
  const [verified, setVerified] = useState<VerifiedSaveLocation[]>([]);
  const [selectedPaths, setSelectedPaths] = useState<string[]>([]);
  const [backupConfirmed, setBackupConfirmed] = useState(false);
  const [label, setLabel] = useState("");
  const [backups, setBackups] = useState<SaveBackupVersionSummary[]>([]);
  const [selectedBackupPath, setSelectedBackupPath] = useState<string | null>(null);
  const [selectedSetIndex, setSelectedSetIndex] = useState<number>(0);
  const [target, setTarget] = useState<string | null>(null);
  const [preview, setPreview] = useState<SaveRestorePreview | null>(null);
  const [cloudReviewed, setCloudReviewed] = useState(false);
  const [restoreResult, setRestoreResult] = useState<SaveRestoreResult | null>(null);
  const [deleteConfirmId, setDeleteConfirmId] = useState<string | null>(null);
  const [activeProgressOp, setActiveProgressOp] = useState<"backup" | "restore" | null>(null);
  const saveBackupProgress = useTaskProgress("save_backup_action", activeProgressOp !== null);

  const gameKey = `${game.store}:${game.storeAppId}`;
  const gameEntry = toGameEntry(game);
  const identityRef = useRef(gameKey);
  identityRef.current = gameKey;
  const generation = useRef(0);

  useEffect(() => {
    generation.current += 1;
    setOpen(false);
    setLoaded(false);
    setReport(null);
    setVerified([]);
    setSelectedPaths([]);
    setBackupConfirmed(false);
    setLabel("");
    setBackups([]);
    setSelectedBackupPath(null);
    setSelectedSetIndex(0);
    setTarget(null);
    setPreview(null);
    setCloudReviewed(false);
    setRestoreResult(null);
    setDeleteConfirmId(null);
    setError(null);
  }, [gameKey, game.installPath]);

  async function refreshAll(runDiscovery = true) {
    const req = ++generation.current;
    const expectedKey = gameKey;
    setBusy(true);
    setError(null);
    try {
      const [verifiedList, backupList, discovery] = await Promise.all([
        listVerifiedSaveLocations(gameKey),
        listSaveBackups(gameKey),
        runDiscovery ? discoverSaveCandidates(gameEntry) : Promise.resolve(report),
      ]);
      if (req !== generation.current || identityRef.current !== expectedKey) return;
      const safeVerified = Array.isArray(verifiedList) ? verifiedList : [];
      const safeBackups = Array.isArray(backupList) ? backupList : [];
      setVerified(safeVerified);
      setBackups(safeBackups);
      if (discovery !== undefined) setReport(discovery);
      setSelectedPaths((prev) => prev.filter((p) =>
        safeVerified.some((v) => v.exists && savePathKey(v.path) === savePathKey(p)),
      ));
      setLoaded(true);
    } catch (reason) {
      if (req === generation.current && identityRef.current === expectedKey) {
        setError(reason instanceof Error ? reason.message : String(reason));
      }
    } finally {
      if (req === generation.current && identityRef.current === expectedKey) {
        setBusy(false);
      }
    }
  }

  useEffect(() => {
    if (open && !loaded) {
      void refreshAll(true);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, loaded, gameKey]);

  const selectedBackup = backups.find((b) => b.backupPath === selectedBackupPath) ?? null;

  const mergedRows = new Map<string, { path: string; verified?: VerifiedSaveLocation; candidate?: SaveCandidate }>();
  for (const v of verified) {
    mergedRows.set(savePathKey(v.path), { path: v.path, verified: v });
  }
  for (const c of report?.candidates ?? []) {
    const key = savePathKey(c.path);
    const existing = mergedRows.get(key);
    if (!existing) {
      mergedRows.set(key, { path: c.path, candidate: c });
    } else if (!existing.candidate || c.source === "ludusavi_manifest") {
      mergedRows.set(key, { ...existing, candidate: c });
    }
  }

  async function runAction(action: () => Promise<void>) {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(false);
    }
  }

  function toggleSelectedPath(path: string) {
    const key = savePathKey(path);
    setBackupConfirmed(false);
    setSelectedPaths((prev) =>
      prev.some((p) => savePathKey(p) === key)
        ? prev.filter((p) => savePathKey(p) !== key)
        : [...prev, path],
    );
  }

  const buttonClass =
    "inline-flex cursor-pointer items-center justify-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2.5 py-1.5 text-xs font-medium text-zinc-200 transition-colors hover:border-amber-400/70 hover:text-white disabled:cursor-not-allowed disabled:opacity-50";

  return (
    <details
      open={open}
      onToggle={(event) => setOpen(event.currentTarget.open)}
      className="rounded-sm border border-white/10 bg-[color:var(--surface-panel)]"
    >
      <summary className="flex cursor-pointer items-center justify-between gap-2 px-4 py-3 text-xs font-semibold text-zinc-200">
        <span className="inline-flex items-center gap-2">
          <History className="h-4 w-4 text-amber-400" aria-hidden="true" />
          {t("saveBackups.sectionTitle")}
        </span>
        <span className="font-mono text-[11px] font-normal text-zinc-400">
          {loaded
            ? t("saveBackups.versionCount", { count: backups.length })
            : t("saveBackups.expandHint")}
        </span>
      </summary>

      <div className="space-y-4 border-t border-white/[0.06] px-4 py-4 text-xs">
        <p className="text-zinc-400">{t("saveBackups.sectionHint")}</p>

        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={() => void refreshAll(true)}
            className={buttonClass}
          >
            {busy ? <LoaderCircle className="h-3.5 w-3.5 animate-spin" aria-hidden="true" /> : <Search className="h-3.5 w-3.5" aria-hidden="true" />}
            {t("saveProtection.discover")}
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void runAction(async () => {
              const item = await pickArchiveExtraFolder();
              if (item) {
                await addVerifiedSaveLocation(gameKey, item.path);
                await refreshAll(false);
              }
            })}
            className={buttonClass}
          >
            <FolderPlus className="h-3.5 w-3.5" aria-hidden="true" />
            {t("saveProtection.folder")}
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void runAction(async () => {
              const items = await pickArchiveExtraFiles();
              for (const item of items) {
                await addVerifiedSaveLocation(gameKey, item.path);
              }
              if (items.length > 0) await refreshAll(false);
            })}
            className={buttonClass}
          >
            <FilePlus2 className="h-3.5 w-3.5" aria-hidden="true" />
            {t("saveProtection.files")}
          </button>
        </div>

        {report && report.warnings.length > 0 && (
          <div className="space-y-1 text-[11px] text-amber-200/80">
            {report.warnings.map((warning) => (
              <p key={warning}>{t(`saveDiscovery.warnings.${warning}`)}</p>
            ))}
          </div>
        )}

        {mergedRows.size > 0 ? (
          <ul className="divide-y divide-white/[0.06] rounded-sm border border-white/[0.08]">
            {[...mergedRows.entries()].map(([key, { path, verified: ver, candidate }]) => {
              const missing = Boolean(ver && !ver.exists);
              const checked = selectedPaths.some((p) => savePathKey(p) === key);
              return (
                <li
                  key={key}
                  className={`grid grid-cols-[minmax(0,1fr)_auto] items-center gap-3 px-3 py-2.5 ${missing ? "bg-rose-500/[0.04]" : checked ? "bg-emerald-500/[0.05]" : "bg-black/15"}`}
                >
                  <div className="min-w-0 space-y-0.5">
                    <div className="flex flex-wrap items-center gap-1.5">
                      {ver && ver.exists && (
                        <input
                          type="checkbox"
                          checked={checked}
                          disabled={busy}
                          aria-label={`${t("saveBackups.selectForBackup")}: ${path}`}
                          onChange={() => toggleSelectedPath(path)}
                          className="accent-emerald-400"
                        />
                      )}
                      <span className="break-all font-mono text-[11px] text-zinc-200">{path}</span>
                      {ver ? (
                        <span className={`rounded-sm border px-1.5 py-0.5 text-[10px] ${ver.exists ? "border-emerald-400/35 bg-emerald-500/10 text-emerald-300" : "border-rose-400/35 bg-rose-500/10 text-rose-200"}`}>
                          {t(ver.exists ? "saveProtection.verifiedBadge" : "saveProtection.missingOnDiskBadge")}
                        </span>
                      ) : (
                        <span className="rounded-sm border border-amber-400/35 bg-amber-500/10 px-1.5 py-0.5 text-[10px] text-amber-200">
                          {t("saveProtection.unverifiedCandidateBadge")}
                        </span>
                      )}
                    </div>
                    {candidate && (
                      <p className="text-[10px] text-zinc-500">{t(candidateSourceKey(candidate.source))}</p>
                    )}
                    {ver && ver.exists && (
                      <p className="text-[10px] text-zinc-500">
                        {t("saveProtection.fileCount", { count: ver.fileCount })} · {formatBytes(ver.sizeBytes)}
                      </p>
                    )}
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5">
                    {ver ? (
                      <button
                        type="button"
                        disabled={busy}
                        aria-label={`${t("saveProtection.forgetVerified")}: ${path}`}
                        onClick={() => void runAction(async () => {
                          await removeVerifiedSaveLocation(gameKey, path);
                          await refreshAll(false);
                        })}
                        className={buttonClass}
                      >
                        <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                        {t("saveProtection.forgetVerified")}
                      </button>
                    ) : (
                      <button
                        type="button"
                        disabled={busy}
                        aria-label={`${t("saveProtection.rememberVerified")}: ${path}`}
                        onClick={() => void runAction(async () => {
                          await addVerifiedSaveLocation(gameKey, path);
                          await refreshAll(false);
                        })}
                        className={buttonClass}
                      >
                        <ShieldCheck className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
                        {t("saveProtection.rememberVerified")}
                      </button>
                    )}
                  </div>
                </li>
              );
            })}
          </ul>
        ) : loaded ? (
          <p className="text-zinc-400">{t("saveProtection.none")}</p>
        ) : null}

        {selectedPaths.length > 0 && (
          <div className="space-y-2.5 rounded-sm border border-emerald-500/30 bg-emerald-500/[0.05] p-3">
            <label className="block space-y-1">
              <span className="text-zinc-300">{t("saveBackups.labelField")}</span>
              <input
                value={label}
                onChange={(e) => setLabel(e.target.value)}
                placeholder={t("saveBackups.labelPlaceholder")}
                className="w-full rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-3 py-1.5 text-xs text-white placeholder:text-zinc-500"
              />
            </label>
            <label className="flex cursor-pointer items-start gap-2 text-zinc-200">
              <input
                type="checkbox"
                checked={backupConfirmed}
                disabled={busy}
                onChange={(e) => setBackupConfirmed(e.target.checked)}
                className="mt-0.5 accent-emerald-400"
              />
              <span>{t("saveBackups.confirmBackupSelection")}</span>
            </label>
            <button
              type="button"
              disabled={busy || !backupConfirmed}
              onClick={() => void runAction(async () => {
                setActiveProgressOp("backup");
                try {
                  const created = await createSaveBackup(gameEntry, selectedPaths, label.trim() || null);
                  setLabel("");
                  setBackupConfirmed(false);
                  setSelectedBackupPath(created.backupPath);
                  setSelectedSetIndex(0);
                  setTarget(null);
                  setPreview(null);
                  setCloudReviewed(false);
                  await refreshAll(false);
                } finally {
                  setActiveProgressOp(null);
                }
              })}
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm bg-emerald-500 px-3 py-1.5 text-xs font-bold text-zinc-950 hover:bg-emerald-400 disabled:cursor-not-allowed disabled:opacity-45"
            >
              {t("saveBackups.createButton")}
            </button>
            {activeProgressOp === "backup" && (
              <MiniProgressBar
                {...formatTaskProgressText(t, saveBackupProgress, t("progress.stages.backing_up_saves"))}
                tone="emerald"
                size="xs"
              />
            )}
          </div>
        )}

        <div className="space-y-2 border-t border-white/[0.06] pt-3">
          <h4 className="font-semibold text-zinc-200">{t("saveBackups.historyTitle")}</h4>
          {backups.length === 0 ? (
            <p className="text-zinc-400">{t("saveBackups.emptyHistory")}</p>
          ) : (
            <ul className="space-y-2">
              {backups.map((backup) => {
                const active = selectedBackup?.backupPath === backup.backupPath;
                return (
                  <li
                    key={backup.backupId}
                    className={`rounded-sm border p-3 ${active ? "border-amber-400/60 bg-amber-500/[0.08]" : "border-white/10 bg-[color:var(--surface-base)]/70"}`}
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <label className="flex cursor-pointer items-start gap-2">
                        <input
                          type="radio"
                          name="save-backup-version"
                          checked={active}
                          disabled={busy}
                          onChange={() => {
                            setSelectedBackupPath(backup.backupPath);
                            setSelectedSetIndex(0);
                            setTarget(null);
                            setPreview(null);
                            setCloudReviewed(false);
                            setRestoreResult(null);
                          }}
                          className="mt-0.5 accent-amber-500"
                        />
                        <span>
                          <span className="block font-semibold text-white">
                            {backup.label || t("saveBackups.unlabeledVersion")}
                          </span>
                          <span className="block font-mono text-[10px] text-zinc-400">
                            {backup.createdAt} · {t("saveProtection.fileCount", { count: backup.totalFiles })} · {formatBytes(backup.totalBytes)}
                          </span>
                        </span>
                      </label>
                      {deleteConfirmId === backup.backupId ? (
                        <div className="flex items-center gap-1.5">
                          <button
                            type="button"
                            disabled={busy}
                            onClick={() => void runAction(async () => {
                              await deleteSaveBackup(backup.backupPath, backup.backupId);
                              setDeleteConfirmId(null);
                              if (selectedBackupPath === backup.backupPath) {
                                setSelectedBackupPath(null);
                                setTarget(null);
                                setPreview(null);
                                setCloudReviewed(false);
                              }
                              await refreshAll(false);
                            })}
                            className="cursor-pointer rounded-sm border border-rose-400/60 bg-rose-500/20 px-2 py-1 text-[11px] font-semibold text-rose-200 hover:bg-rose-500/35"
                          >
                            {t("saveBackups.confirmDeleteVersion")}
                          </button>
                          <button
                            type="button"
                            disabled={busy}
                            onClick={() => setDeleteConfirmId(null)}
                            className={buttonClass}
                          >
                            {t("common.cancel")}
                          </button>
                        </div>
                      ) : (
                        <button
                          type="button"
                          disabled={busy}
                          onClick={() => setDeleteConfirmId(backup.backupId)}
                          className={buttonClass}
                        >
                          <Trash2 className="h-3.5 w-3.5 text-rose-300" aria-hidden="true" />
                          {t("saveBackups.deleteVersion")}
                        </button>
                      )}
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
        </div>

        {selectedBackup && (
          <div className="space-y-3 rounded-sm border border-white/10 bg-[color:var(--surface-base)]/70 p-3">
            <p className="font-semibold text-zinc-200">{t("saveBackups.restoreSelectedTitle")}</p>
            {selectedBackup.saveSets.map((set, idx) => (
              <label key={idx} className="flex cursor-pointer items-start gap-2 rounded-sm border border-white/10 px-2.5 py-2">
                <input
                  type="radio"
                  name="backup-save-set"
                  checked={selectedSetIndex === idx}
                  disabled={busy}
                  onChange={() => {
                    setSelectedSetIndex(idx);
                    setTarget(null);
                    setPreview(null);
                    setCloudReviewed(false);
                    setRestoreResult(null);
                  }}
                  className="mt-0.5 accent-amber-500"
                />
                <span className="break-all font-mono text-[11px] text-zinc-300">
                  {set.source} · {t("saveProtection.fileCount", { count: set.fileCount })}
                </span>
              </label>
            ))}

            <div className="flex flex-wrap gap-2">
              {selectedBackup.saveSets[selectedSetIndex]?.isDirectory && (
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void runAction(async () => {
                    setTarget(null);
                    setPreview(null);
                    setCloudReviewed(false);
                    setRestoreResult(null);
                    const original = await createOriginalSaveBackupDirectory(
                      selectedBackup.backupPath,
                      selectedSetIndex,
                      selectedBackup.backupId,
                    );
                    setTarget(original);
                    setPreview(await previewSaveBackupRestore(selectedBackup.backupPath, selectedSetIndex, original));
                  })}
                  className={buttonClass}
                >
                  {t("integratedSaveRestore.useOriginal")}
                </button>
              )}
              <button
                type="button"
                disabled={busy}
                onClick={() => void runAction(async () => {
                  const picked = await pickArchiveOutputDir(target);
                  if (picked) {
                    setTarget(picked);
                    setPreview(null);
                    setCloudReviewed(false);
                    setRestoreResult(null);
                    setPreview(await previewSaveBackupRestore(selectedBackup.backupPath, selectedSetIndex, picked));
                  }
                })}
                className={buttonClass}
              >
                {t("saveProtection.chooseTarget")}
              </button>
              {target && (
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void runAction(async () => {
                    setPreview(null);
                    setCloudReviewed(false);
                    setRestoreResult(null);
                    setPreview(await previewSaveBackupRestore(selectedBackup.backupPath, selectedSetIndex, target));
                  })}
                  className={buttonClass}
                >
                  {t("saveProtection.preview")}
                </button>
              )}
            </div>

            {target && !preview && (
              <p className="break-all font-mono text-[11px] text-zinc-300">
                {t("saveProtection.target")}: {target}
              </p>
            )}

            {preview && (
              <CloudConflictPanel
                preview={preview}
                cloudReviewed={cloudReviewed}
                busy={busy}
                confirmDisabled={!target}
                onCloudReviewedChange={setCloudReviewed}
                onChooseSeparateTarget={() => void runAction(async () => {
                  const chosen = await pickArchiveOutputDir(target);
                  if (!chosen) return;
                  setTarget(chosen);
                  setPreview(null);
                  setCloudReviewed(false);
                  setRestoreResult(null);
                  setPreview(
                    await previewSaveBackupRestore(
                      selectedBackup.backupPath,
                      selectedSetIndex,
                      chosen,
                    ),
                  );
                })}
                onConfirm={() => void runAction(async () => {
                  if (!target) return;
                  setActiveProgressOp("restore");
                  try {
                    const res = await restoreSaveBackup(
                      selectedBackup.backupPath,
                      selectedSetIndex,
                      target,
                      preview.token,
                    );
                    setRestoreResult(res);
                    setPreview(null);
                    setCloudReviewed(false);
                  } finally {
                    setActiveProgressOp(null);
                  }
                })}
                onCancel={() => {
                  setPreview(null);
                  setCloudReviewed(false);
                }}
                secondaryButtonClass={buttonClass}
              />
            )}

            {activeProgressOp === "restore" && (
              <MiniProgressBar
                {...formatTaskProgressText(t, saveBackupProgress, t("progress.stages.restoring_saves"))}
                tone="emerald"
                size="xs"
              />
            )}

            {restoreResult && (
              <p role="status" className="break-all text-emerald-300">
                {t("saveProtection.restored", { count: restoreResult.restoredFiles })}
                {restoreResult.safetyDirectory && ` · ${t("saveProtection.safety")}: ${restoreResult.safetyDirectory}`}
              </p>
            )}
          </div>
        )}

        {error && <p role="alert" className="break-words text-rose-300">{error}</p>}
      </div>
    </details>
  );
}
