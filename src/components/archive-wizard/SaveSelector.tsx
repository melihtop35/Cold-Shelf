import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  discoverSaveCandidates, inspectArchiveExtraPaths, pickArchiveExtraFiles, pickArchiveExtraFolder,
  type GameEntry, type SaveCandidate, type StagedExtraItemDto,
} from "../../types/ipc";

export interface SaveSelection {
  items: StagedExtraItemDto[];
  confirmed: boolean;
}

export function SaveSelector({ game, selection, onChange, disabled }: {
  game: GameEntry;
  selection: SaveSelection;
  onChange: (selection: SaveSelection) => void;
  disabled: boolean;
}) {
  const { t } = useTranslation();
  const [candidates, setCandidates] = useState<SaveCandidate[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function run(action: () => Promise<void>) {
    setBusy(true); setError(null);
    try { await action(); } catch (reason) { setError(String(reason)); } finally { setBusy(false); }
  }
  function add(items: StagedExtraItemDto[]) {
    if (items.length === 0) return;
    const unique = new Map(selection.items.map((item) => [item.path, item]));
    for (const item of items) unique.set(item.path, item);
    onChange({ items: [...unique.values()], confirmed: false });
  }

  return <details className="rounded-md border border-white/10 bg-[#111318] p-3">
    <summary tabIndex={0} className="cursor-pointer text-sm font-semibold text-white">
      {t("saveProtection.title")}: {game.title}
      <span className="ml-2 text-xs font-normal text-amber-200">
        {selection.items.length === 0
          ? t("saveSelectionStatus.none")
          : t(selection.confirmed ? "saveSelectionStatus.confirmed" : "saveSelectionStatus.unconfirmed", { count: selection.items.length })}
      </span>
    </summary>
    <p className="mt-2 text-xs text-zinc-400">{t("saveProtection.selectHint")}</p>
    <div className="mt-2 flex flex-wrap gap-2">
      <button type="button" disabled={busy || disabled} onClick={() => void run(async () => setCandidates(await discoverSaveCandidates(game)))} className="rounded border border-white/15 px-3 py-2 text-xs">{t("saveProtection.discover")}</button>
      <button type="button" disabled={busy || disabled} onClick={() => void run(async () => add(await pickArchiveExtraFiles()))} className="rounded border border-white/15 px-3 py-2 text-xs">{t("saveProtection.files")}</button>
      <button type="button" disabled={busy || disabled} onClick={() => void run(async () => { const item = await pickArchiveExtraFolder(); if (item) add([item]); })} className="rounded border border-white/15 px-3 py-2 text-xs">{t("saveProtection.folder")}</button>
    </div>
    {candidates && (candidates.length === 0 ? <p className="mt-2 text-xs text-zinc-400">{t("saveProtection.none")}</p> : <div className="mt-2 space-y-2">
      <p className="text-xs text-amber-200">{t("saveCandidateHint")}</p>
      {candidates.some((candidate) => candidate.source === "steam_userdata_remote") &&
        <p className="text-xs text-amber-200">{t("saveProtection.candidateHint")}</p>}
      {candidates.map((candidate) => <div key={candidate.path} className="flex flex-wrap items-center gap-2 text-xs">
        <span className="break-all">{candidate.path}</span>
        <button type="button" disabled={busy || disabled} onClick={() => void run(async () => add(await inspectArchiveExtraPaths([candidate.path])))} className="rounded border border-white/15 px-2 py-1">{t("saveProtection.add")}</button>
      </div>)}
    </div>)}
    {selection.items.length > 0 && <div className="mt-3 space-y-2">
      {selection.items.map((item) => <div key={item.path} className="flex items-center justify-between gap-2 text-xs">
        <span className="break-all">{item.path}</span>
        <button type="button" disabled={disabled} onClick={() => onChange({ items: selection.items.filter((value) => value.path !== item.path), confirmed: false })} className="rounded border border-white/15 px-2 py-1">{t("saveProtection.remove")}</button>
      </div>)}
      <label className="flex items-start gap-2 text-xs text-amber-200">
        <input type="checkbox" disabled={disabled} checked={selection.confirmed} onChange={(event) => onChange({ ...selection, confirmed: event.target.checked })} />
        {t("saveProtection.confirmSelection")}
      </label>
    </div>}
    {error && <p role="alert" className="mt-2 break-words text-xs text-rose-300">{error}</p>}
  </details>;
}
