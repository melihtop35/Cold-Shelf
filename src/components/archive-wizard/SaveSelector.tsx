import { Check, FilePlus2, FolderPlus, LoaderCircle, Plus, Search, ShieldCheck, Trash2, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  addVerifiedSaveLocation,
  discoverSaveCandidates,
  formatBytes,
  inspectArchiveExtraPaths,
  listVerifiedSaveLocations,
  pickArchiveExtraFiles,
  pickArchiveExtraFolder,
  removeVerifiedSaveLocation,
  updateSaveLocationDatabase,
  type GameEntry,
  type SaveCandidate,
  type SaveDiscoveryReport,
  type StagedExtraItemDto,
  type VerifiedSaveLocation,
} from "../../types/ipc";

export interface SaveSelection {
  items: StagedExtraItemDto[];
  confirmed: boolean;
}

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

export function SaveSelector({ game, selection, onChange, disabled }: {
  game: GameEntry;
  selection: SaveSelection;
  onChange: (selection: SaveSelection) => void;
  disabled: boolean;
}) {
  const { t } = useTranslation();
  const translateRef = useRef(t);
  translateRef.current = t;
  const [report, setReport] = useState<SaveDiscoveryReport | null>(null);
  const [verifiedLocations, setVerifiedLocations] = useState<VerifiedSaveLocation[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const generation = useRef(0);
  const gameRef = useRef(game);
  gameRef.current = game;
  const disabledRef = useRef(disabled);
  disabledRef.current = disabled;
  const gameKey = `${game.store}:${game.storeAppId}`;
  const identity = JSON.stringify([game.title, game.store, game.storeAppId, game.installPath, game.installDirName, game.platform]);
  const previousIdentity = useRef(identity);
  const currentIdentity = useRef(identity);
  currentIdentity.current = identity;

  useEffect(() => {
    const request = ++generation.current;
    if (previousIdentity.current !== identity) {
      previousIdentity.current = identity;
      setReport(null);
      setVerifiedLocations([]);
      setError(null);
    }
    if (disabled) {
      setBusy(false);
      return () => { generation.current++; };
    }
    setBusy(true);
    setError(null);
    void Promise.all([
      discoverSaveCandidates(gameRef.current),
      listVerifiedSaveLocations(gameKey).catch(() => [] as VerifiedSaveLocation[]),
    ]).then(([result, verified]) => {
      if (request === generation.current && currentIdentity.current === identity && !disabledRef.current) {
        setReport(result);
        setVerifiedLocations(Array.isArray(verified) ? verified : []);
      }
    }).catch((reason) => {
      if (request === generation.current && currentIdentity.current === identity && !disabledRef.current) {
        setError(translateRef.current("saveDiscovery.scanError", { error: String(reason) }));
      }
    }).finally(() => {
      if (request === generation.current && currentIdentity.current === identity && !disabledRef.current) setBusy(false);
    });
    return () => { generation.current++; };
  }, [identity, gameKey, disabled]);

  const locked = busy || disabled;
  const candidates = report?.candidates;
  const rows = new Map<string, {
    path: string;
    candidate?: SaveCandidate;
    verified?: VerifiedSaveLocation;
    item?: StagedExtraItemDto;
  }>();
  for (const verified of verifiedLocations) {
    const key = savePathKey(verified.path);
    rows.set(key, { path: verified.path, verified });
  }
  for (const candidate of candidates ?? []) {
    const key = savePathKey(candidate.path);
    const existing = rows.get(key);
    if (!existing) {
      rows.set(key, { path: candidate.path, candidate });
    } else if (!existing.candidate || candidate.source === "ludusavi_manifest") {
      rows.set(key, { ...existing, candidate });
    }
  }
  for (const item of selection.items) {
    const key = savePathKey(item.path);
    rows.set(key, { ...rows.get(key), path: rows.get(key)?.path ?? item.path, item });
  }

  const missingVerifiedCount = verifiedLocations.filter((v) => !v.exists).length;
  const unverifiedCandidateCount = [...rows.values()].filter((r) => r.candidate && !r.verified && !r.item).length;

  const actionClass =
    "inline-flex cursor-pointer items-center justify-center gap-1.5 rounded-sm border border-white/10 bg-white/[0.03] px-2.5 py-1.5 text-xs text-zinc-300 transition-colors hover:border-white/25 hover:bg-white/[0.06] disabled:cursor-not-allowed disabled:opacity-50";

  async function refreshVerified(current: () => boolean) {
    const verified = await listVerifiedSaveLocations(gameKey).catch(() => [] as VerifiedSaveLocation[]);
    if (current()) setVerifiedLocations(Array.isArray(verified) ? verified : []);
  }

  async function run(action: (current: () => boolean) => Promise<void>, errorKey?: string) {
    const request = ++generation.current;
    const current = () => request === generation.current && currentIdentity.current === identity && !disabledRef.current;
    setBusy(true); setError(null);
    try { await action(current); } catch (reason) {
      if (current()) setError(errorKey ? t(errorKey, { error: String(reason) }) : String(reason));
    } finally { if (current()) setBusy(false); }
  }
  async function scan(current: () => boolean) {
    const [result, verified] = await Promise.all([
      discoverSaveCandidates(game),
      listVerifiedSaveLocations(gameKey).catch(() => [] as VerifiedSaveLocation[]),
    ]);
    if (current()) {
      setReport(result);
      setVerifiedLocations(Array.isArray(verified) ? verified : []);
    }
  }
  function add(items: StagedExtraItemDto[]) {
    if (items.length === 0) return;
    const unique = new Map(selection.items.map((item) => [savePathKey(item.path), item]));
    for (const item of items) unique.set(savePathKey(item.path), item);
    onChange({ items: [...unique.values()], confirmed: false });
  }

  return (
    <details className="overflow-hidden rounded-md border border-white/10 bg-[color:var(--surface-panel)]">
      <summary tabIndex={0} className="cursor-pointer px-4 py-3 text-sm font-semibold text-zinc-200">
        {t("saveProtection.title")}: {game.title}
        <span className={`ml-2 inline-block text-[11px] font-normal ${selection.items.length === 0
          ? "text-zinc-500" : selection.confirmed ? "text-emerald-300" : "text-amber-200"}`}>
          {selection.items.length === 0
            ? t("saveSelectionStatus.none")
            : t(selection.confirmed ? "saveSelectionStatus.confirmed" : "saveSelectionStatus.unconfirmed", { count: selection.items.length })}
        </span>
        {missingVerifiedCount > 0 && (
          <span className="ml-2 inline-block rounded-sm border border-rose-400/35 bg-rose-500/10 px-1.5 py-0.5 text-[10px] font-normal text-rose-200">
            {t("saveProtection.summaryMissingVerified", { count: missingVerifiedCount })}
          </span>
        )}
        {missingVerifiedCount === 0 && selection.items.length === 0 && report !== null && unverifiedCandidateCount > 0 && (
          <span className="ml-2 inline-block rounded-sm border border-amber-400/35 bg-amber-500/10 px-1.5 py-0.5 text-[10px] font-normal text-amber-200">
            {t("saveProtection.summaryUnverifiedCandidates", { count: unverifiedCandidateCount })}
          </span>
        )}
        {missingVerifiedCount === 0 && selection.items.length === 0 && report !== null && unverifiedCandidateCount === 0 && verifiedLocations.length === 0 && (
          <span className="ml-2 inline-block rounded-sm border border-zinc-500/35 bg-zinc-500/10 px-1.5 py-0.5 text-[10px] font-normal text-zinc-300">
            {t("saveProtection.summaryNotFound")}
          </span>
        )}
      </summary>
      <div className="space-y-3 px-4 pb-4">
        <p className="text-xs leading-relaxed text-zinc-400">{t("saveProtection.selectHint")}</p>
        <div className="flex flex-wrap gap-2">
          <button type="button" disabled={locked} onClick={() => void run(scan, "saveDiscovery.scanError")} className={actionClass}>
            {busy ? <LoaderCircle className="h-3.5 w-3.5 animate-spin" aria-hidden="true" /> : <Search className="h-3.5 w-3.5" aria-hidden="true" />}
            {t("saveProtection.discover")}
          </button>
          <button type="button" disabled={locked} onClick={() => void run(async (current) => { const items = await pickArchiveExtraFiles(); if (current()) add(items); })} className={actionClass}>
            <FilePlus2 className="h-3.5 w-3.5" aria-hidden="true" />
            {t("saveProtection.files")}
          </button>
          <button type="button" disabled={locked} onClick={() => void run(async (current) => { const item = await pickArchiveExtraFolder(); if (item && current()) add([item]); })} className={actionClass}>
            <FolderPlus className="h-3.5 w-3.5" aria-hidden="true" />
            {t("saveProtection.folder")}
          </button>
          <button type="button" disabled={locked} onClick={() => void run(async (current) => {
            await updateSaveLocationDatabase();
            if (current()) await scan(current);
          }, "saveDiscovery.updateError")} className={actionClass}>
            {t("saveDiscovery.update")}
          </button>
        </div>
        {report && <div className="space-y-1 text-[11px] leading-relaxed text-zinc-400">
          <p>{t("saveDiscovery.database", { origin: t(`saveDiscovery.${report.database.origin === "updated" ? "updated" : "bundled"}`), revision: report.database.revision, count: report.database.gameCount })}</p>
          {report.database.updatedAt && <p>{t("saveDiscovery.updatedAt", { date: report.database.updatedAt })}</p>}
          {report.matchedGame && <p>{t("saveDiscovery.matched", { game: report.matchedGame })}</p>}
          {report.warnings.map((warning) => <p key={warning} className="text-amber-200/80">{t(`saveDiscovery.warnings.${warning}`)}</p>)}
        </div>}
        {candidates && (candidates.length === 0
          ? <p className="text-xs text-zinc-400">{t("saveProtection.none")}</p>
          : <div className="space-y-1 border-l-2 border-amber-400/30 pl-3 text-[11px] leading-relaxed text-amber-200/80">
            <p>{t("saveCandidateHint")}</p>
            {candidates.some((candidate) => candidate.source === "steam_userdata_remote") &&
              <p>{t("saveProtection.candidateHint")}</p>}
          </div>)}
        {rows.size > 0 && (
          <ul className="divide-y divide-white/[0.06] overflow-hidden rounded-sm border border-white/[0.08]">
            {[...rows].map(([key, { path, item, candidate, verified }]) => {
              const missingVerified = Boolean(verified && !verified.exists);
              return (
                <li key={key} className={`grid grid-cols-[minmax(0,1fr)_auto] items-center gap-3 px-3 py-2.5 ${item ? "bg-emerald-400/[0.04]" : missingVerified ? "bg-rose-500/[0.04]" : "bg-black/10"}`}>
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <p className="break-all font-mono text-[11px] leading-relaxed text-zinc-300">{path}</p>
                      {verified && (
                        <span className={`rounded-sm border px-1.5 py-0.5 text-[10px] ${verified.exists ? "border-emerald-400/35 bg-emerald-500/10 text-emerald-300" : "border-rose-400/35 bg-rose-500/10 text-rose-200"}`}>
                          {t(verified.exists ? "saveProtection.verifiedBadge" : "saveProtection.missingOnDiskBadge")}
                        </span>
                      )}
                      {!verified && candidate && (
                        <span className="rounded-sm border border-amber-400/35 bg-amber-500/10 px-1.5 py-0.5 text-[10px] text-amber-200">
                          {t("saveProtection.unverifiedCandidateBadge")}
                        </span>
                      )}
                    </div>
                    {candidate && <p className="mt-0.5 text-[10px] text-zinc-500">
                      {t(candidateSourceKey(candidate.source))}
                    </p>}
                    {verified && verified.exists && !item && (
                      <p className="mt-0.5 text-[10px] text-zinc-500">
                        {t("saveProtection.fileCount", { count: verified.fileCount })} · {formatBytes(verified.sizeBytes)}
                      </p>
                    )}
                    {item && <p className="mt-0.5 text-[10px] text-zinc-500">
                      {t("saveProtection.fileCount", { count: item.fileCount })} · {formatBytes(item.sizeBytes)}
                    </p>}
                  </div>
                  <div className="flex flex-wrap items-center justify-end gap-1.5">
                    {verified ? (
                      <button
                        type="button"
                        disabled={locked}
                        aria-label={`${t("saveProtection.forgetVerified")}: ${path}`}
                        onClick={() => void run(async (current) => {
                          await removeVerifiedSaveLocation(gameKey, path);
                          await refreshVerified(current);
                        })}
                        className={actionClass}
                      >
                        <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                        {t("saveProtection.forgetVerified")}
                      </button>
                    ) : (
                      <button
                        type="button"
                        disabled={locked}
                        aria-label={`${t("saveProtection.rememberVerified")}: ${path}`}
                        onClick={() => void run(async (current) => {
                          await addVerifiedSaveLocation(gameKey, path);
                          await refreshVerified(current);
                        })}
                        className={actionClass}
                      >
                        <ShieldCheck className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
                        {t("saveProtection.rememberVerified")}
                      </button>
                    )}
                    <button
                      type="button"
                      disabled={locked || (missingVerified && !item)}
                      aria-label={`${t(item ? "saveProtection.remove" : "saveProtection.add")}: ${path}`}
                      onClick={() => {
                        if (item) {
                          onChange({ items: selection.items.filter((value) => savePathKey(value.path) !== key), confirmed: false });
                        } else {
                          void run(async (current) => { const items = await inspectArchiveExtraPaths([path]); if (current()) add(items); });
                        }
                      }}
                      className={`${actionClass} group min-w-20 ${item ? "border-emerald-400/20 text-emerald-300 hover:border-rose-400/30 hover:text-rose-300" : ""}`}
                    >
                      {item ? <>
                        <Check className="h-3.5 w-3.5 group-hover:hidden group-focus-visible:hidden" aria-hidden="true" />
                        <X className="hidden h-3.5 w-3.5 group-hover:block group-focus-visible:block" aria-hidden="true" />
                      </> : <Plus className="h-3.5 w-3.5" aria-hidden="true" />}
                      {t(item ? "saveProtection.remove" : "saveProtection.add")}
                    </button>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
        {selection.items.length > 0 && (
          <label className="flex cursor-pointer items-start gap-2 border-t border-white/[0.06] pt-3 text-xs leading-relaxed text-zinc-300">
            <input type="checkbox" disabled={locked} checked={selection.confirmed} onChange={(event) => onChange({ ...selection, confirmed: event.target.checked })} className="mt-0.5 shrink-0 accent-emerald-400" />
            {t("saveProtection.confirmSelection")}
          </label>
        )}
        {error && <p role="alert" className="break-words text-xs text-rose-300">{error}</p>}
      </div>
    </details>
  );
}
