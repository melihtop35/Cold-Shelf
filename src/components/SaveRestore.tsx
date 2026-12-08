import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  listSaveSets, pickArchiveOutputDir, previewSaveRestore, restoreSaveSet,
  type SaveSetSummary, type SaveRestorePreview, type SaveRestoreResult,
} from "../types/ipc";

export function SaveRestore({ path, disabled }: { path: string; disabled: boolean }) {
  const { t } = useTranslation();
  const [sets, setSets] = useState<SaveSetSummary[] | null>(null);
  const [index, setIndex] = useState<number | null>(null);
  const [target, setTarget] = useState<string | null>(null);
  const [preview, setPreview] = useState<SaveRestorePreview | null>(null);
  const [cloudReviewed, setCloudReviewed] = useState(false);
  const [result, setResult] = useState<SaveRestoreResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function run(action: () => Promise<void>) {
    setBusy(true); setError(null);
    try { await action(); } catch (reason) { setPreview(null); setCloudReviewed(false); setError(String(reason)); } finally { setBusy(false); }
  }
  return <section className="space-y-3 rounded-md border border-white/10 bg-[#111318] p-4">
    <h3 className="text-sm font-semibold text-white">{t("saveProtection.restoreTitle")}</h3>
    <p className="text-xs text-zinc-400">{t("saveProtection.restoreHint")}</p>
    <button type="button" disabled={busy || disabled} onClick={() => void run(async () => {
      setPreview(null); setCloudReviewed(false); setResult(null); setIndex(null); setTarget(null); setSets(await listSaveSets(path));
    })} className="rounded border border-white/15 px-3 py-2 text-xs">{t("saveProtection.list")}</button>
    {sets && (sets.length === 0 ? <p className="text-xs text-zinc-400">{t("saveProtection.noSets")}</p> : <div className="space-y-2">
      {sets.map((set, i) => <label key={i} className="flex items-start gap-2 text-xs">
        <input type="radio" name="save-set" checked={index === i} disabled={busy || disabled} onChange={() => { setIndex(i); setPreview(null); setCloudReviewed(false); setResult(null); }} />
        <span className="break-all">{set.source} · {t("saveProtection.fileCount", { count: set.fileCount })}</span>
      </label>)}
      <button type="button" disabled={busy || disabled || index === null} onClick={() => void run(async () => {
        const selected = await pickArchiveOutputDir(target);
        if (selected) { setTarget(selected); setPreview(null); setCloudReviewed(false); setResult(null); }
      })} className="rounded border border-white/15 px-3 py-2 text-xs">{t("saveProtection.chooseTarget")}</button>
      {target && <p className="break-all text-xs">{t("saveProtection.target")}: {target}</p>}
      <button type="button" disabled={busy || disabled || index === null || !target} onClick={() => void run(async () => {
        if (index !== null && target) { setPreview(null); setCloudReviewed(false); setResult(null); setPreview(await previewSaveRestore(path, index, target)); }
      })} className="rounded border border-white/15 px-3 py-2 text-xs">{t("saveProtection.preview")}</button>
    </div>)}
    {preview && <div className="space-y-2 rounded border border-amber-500/40 p-3 text-xs">
      <p className="text-amber-200">{t("saveProtection.restoreWarning")}</p>
      <p>{t("saveProtection.filesToRestore")}</p>
      <ul className="max-h-40 list-inside list-disc overflow-auto break-all">{preview.files.map((file) => <li key={file}>{file}</li>)}</ul>
      <p>{t("saveProtection.conflicts")}: {preview.conflicts.length}</p>
      <ul className="max-h-40 list-inside list-disc overflow-auto break-all">{preview.conflicts.map((file) => <li key={file}>{file}</li>)}</ul>
      <p className="text-amber-200">{t("saveCloudRisk.unknown")}</p>
      {preview.steamCloudPath && <p className="text-amber-200">{t("steamCloudPathHint")}</p>}
      <label className="flex items-start gap-2">
        <input type="checkbox" checked={cloudReviewed} disabled={busy || disabled} onChange={(event) => setCloudReviewed(event.target.checked)} />
        <span>{t("saveCloudRisk.confirm")}</span>
      </label>
      <button type="button" disabled={busy || disabled || index === null || !target || !cloudReviewed} onClick={() => void run(async () => {
        if (index !== null && target) {
          setResult(await restoreSaveSet(path, index, target, preview.token));
          setPreview(null);
          setCloudReviewed(false);
        }
      })} className="rounded bg-amber-500 px-3 py-2 font-semibold text-black disabled:opacity-50">{t("saveProtection.restoreConfirm")}</button>
      <button type="button" disabled={busy} onClick={() => { setPreview(null); setCloudReviewed(false); }} className="ml-2 rounded border border-white/15 px-3 py-2">{t("common.cancel")}</button>
    </div>}
    {result && <p role="status" className="break-all text-xs text-emerald-300">{t("saveProtection.restored", { count: result.restoredFiles })}{result.safetyDirectory && ` · ${t("saveProtection.safety")}: ${result.safetyDirectory}`}</p>}
    {error && <p role="alert" className="break-words text-xs text-rose-300">{error}</p>}
  </section>;
}
