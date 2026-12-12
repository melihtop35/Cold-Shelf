import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  createOriginalSaveDirectory, listSaveSets, pickArchiveOutputDir, previewSaveRestore, restoreSaveSet,
  type SaveSetSummary, type SaveRestorePreview, type SaveRestoreResult,
} from "../types/ipc";
import { CloudConflictPanel } from "./CloudConflictPanel";
import { useTaskProgress } from "../hooks/useTaskProgress";
import { formatTaskProgressText, MiniProgressBar } from "./MiniProgressBar";

export function SaveRestore({ path, disabled, expectedArchiveId, onBusyChange, onPendingChange }: { path: string; disabled: boolean; expectedArchiveId?: string; onBusyChange?: (busy: boolean) => void; onPendingChange?: (pending: boolean) => void }) {
  const { t } = useTranslation();
  const [sets, setSets] = useState<SaveSetSummary[] | null>(null);
  const [index, setIndex] = useState<number | null>(null);
  const [target, setTarget] = useState<string | null>(null);
  const [preview, setPreview] = useState<SaveRestorePreview | null>(null);
  const [cloudReviewed, setCloudReviewed] = useState(false);
  const [result, setResult] = useState<SaveRestoreResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [restoringSet, setRestoringSet] = useState(false);
  const saveRestoreProgress = useTaskProgress("save_restore_action", restoringSet);
  const [restoredSets, setRestoredSets] = useState<Set<number>>(() => new Set());
  const [skipped, setSkipped] = useState(false);

  useEffect(() => {
    onBusyChange?.(busy);
    return () => onBusyChange?.(false);
  }, [busy, onBusyChange]);

  useEffect(() => {
    onPendingChange?.(Boolean(sets && sets.length > restoredSets.size && !skipped));
    return () => onPendingChange?.(false);
  }, [sets, restoredSets, skipped, onPendingChange]);

  useEffect(() => {
    let cancelled = false;
    setBusy(true);
    setError(null);
    setSets(null); setIndex(null); setTarget(null); setPreview(null); setCloudReviewed(false); setResult(null); setRestoredSets(new Set()); setSkipped(false);
    void listSaveSets(path, expectedArchiveId).then((value) => {
      if (!cancelled) setSets(value);
    }).catch((reason: unknown) => {
      if (!cancelled) setError(String(reason));
    }).finally(() => {
      if (!cancelled) setBusy(false);
    });
    return () => { cancelled = true; };
  }, [path, expectedArchiveId]);

  const secondaryButtonClass =
    "inline-flex cursor-pointer items-center justify-center gap-1.5 rounded-sm border border-white/20 bg-[color:var(--surface-plate)] px-3 py-2 text-xs font-semibold text-zinc-100 shadow-xs transition-all duration-150 enabled:hover:border-amber-400/80 enabled:hover:bg-amber-500/15 enabled:hover:text-white enabled:hover:shadow-[0_0_12px_rgba(245,158,11,0.16)] enabled:active:translate-y-px disabled:cursor-not-allowed disabled:opacity-45";

  async function run(action: () => Promise<void>) {
    setBusy(true); setError(null);
    try { await action(); } catch (reason) { setPreview(null); setCloudReviewed(false); setError(String(reason)); } finally { setBusy(false); }
  }
  function markIncomplete(i: number) {
    setSkipped(false);
    setRestoredSets((previous) => { const next = new Set(previous); next.delete(i); return next; });
  }
  return <section className="space-y-3 rounded-md border border-white/10 bg-[color:var(--surface-panel)] p-4">
    <h3 className="text-sm font-semibold text-white">{t("saveProtection.restoreTitle")}</h3>
    <p className="text-xs text-amber-200">{t("integratedSaveRestore.notice")}</p>
    <p className="text-xs text-zinc-400">{t("saveProtection.restoreHint")}</p>
    <button type="button" disabled={busy || disabled} onClick={() => void run(async () => {
      setPreview(null); setCloudReviewed(false); setResult(null); setIndex(null); setTarget(null); setSets(null); setRestoredSets(new Set()); setSkipped(false); setSets(await listSaveSets(path, expectedArchiveId));
    })} className={secondaryButtonClass}>{t("saveProtection.list")}</button>
    {sets && (sets.length === 0 ? <p className="text-xs text-zinc-400">{t("saveProtection.noSets")}</p> : <div className="space-y-2">
      {sets.map((set, i) => <label key={i} className={`flex select-none items-start gap-2 rounded-sm border px-2.5 py-2 text-xs transition-colors ${busy || disabled ? "cursor-not-allowed opacity-60" : "cursor-pointer"} ${index === i ? "border-emerald-400/60 bg-emerald-500/10 text-white" : "border-white/10 bg-[color:var(--surface-base)]/70 text-zinc-300 hover:border-amber-400/50 hover:bg-white/[0.04] hover:text-white"}`}>
        <input type="radio" name="save-set" checked={index === i} disabled={busy || disabled} onChange={() => { setIndex(i); setTarget(null); setPreview(null); setCloudReviewed(false); setResult(null); markIncomplete(i); }} className="mt-0.5 cursor-pointer accent-amber-500 disabled:cursor-not-allowed" />
        <span className="break-all">{set.source} · {t("saveProtection.fileCount", { count: set.fileCount })}{restoredSets.has(i) && ` · ${t("integratedSaveRestore.done")}`}</span>
      </label>)}
      {index !== null && sets[index].isDirectory && expectedArchiveId && <button type="button" disabled={busy || disabled} onClick={() => void run(async () => {
        markIncomplete(index); setTarget(null); setPreview(null); setCloudReviewed(false); setResult(null);
        const selected = await createOriginalSaveDirectory(path, index, expectedArchiveId);
        setTarget(selected);
        setPreview(await previewSaveRestore(path, index, selected));
      })} className={secondaryButtonClass}>{t("integratedSaveRestore.useOriginal")}</button>}
      <button type="button" disabled={busy || disabled || index === null} onClick={() => void run(async () => {
        const selected = await pickArchiveOutputDir(target);
        if (selected && index !== null) { markIncomplete(index); setTarget(selected); setPreview(null); setCloudReviewed(false); setResult(null); setPreview(await previewSaveRestore(path, index, selected)); }
      })} className={secondaryButtonClass}>{t("saveProtection.chooseTarget")}</button>
      {target && !preview && <p className="break-all text-xs">{t("saveProtection.target")}: {target}</p>}
      <button type="button" disabled={busy || disabled || index === null || !target} onClick={() => void run(async () => {
        if (index !== null && target) { markIncomplete(index); setPreview(null); setCloudReviewed(false); setResult(null); setPreview(await previewSaveRestore(path, index, target)); }
      })} className={secondaryButtonClass}>{t("saveProtection.preview")}</button>
    </div>)}
    {preview && (
      <CloudConflictPanel
        preview={preview}
        cloudReviewed={cloudReviewed}
        busy={busy || disabled}
        confirmDisabled={index === null || !target}
        onCloudReviewedChange={setCloudReviewed}
        onChooseSeparateTarget={() => void run(async () => {
          const selected = await pickArchiveOutputDir(target);
          if (selected && index !== null) {
            markIncomplete(index);
            setTarget(selected);
            setPreview(null);
            setCloudReviewed(false);
            setResult(null);
            setPreview(await previewSaveRestore(path, index, selected));
          }
        })}
        onConfirm={() => void run(async () => {
          if (index !== null && target) {
            setRestoringSet(true);
            try {
              setResult(await restoreSaveSet(path, index, target, preview.token));
              setRestoredSets((previous) => new Set(previous).add(index));
              setPreview(null);
              setCloudReviewed(false);
            } finally {
              setRestoringSet(false);
            }
          }
        })}
        onCancel={() => {
          setPreview(null);
          setCloudReviewed(false);
        }}
        secondaryButtonClass={secondaryButtonClass}
      />
    )}
    {restoringSet && (
      <MiniProgressBar
        {...formatTaskProgressText(t, saveRestoreProgress, t("progress.stages.restoring_saves"))}
        tone="emerald"
        size="xs"
      />
    )}
    {result && <p role="status" className="break-all text-xs text-emerald-300">{t("saveProtection.restored", { count: result.restoredFiles })}{result.safetyDirectory && ` · ${t("saveProtection.safety")}: ${result.safetyDirectory}`}</p>}
    {sets && sets.length > restoredSets.size && !skipped && <button type="button" disabled={busy || disabled} onClick={() => {
      setSkipped(true); setIndex(null); setTarget(null); setPreview(null); setCloudReviewed(false); setResult(null);
    }} className={secondaryButtonClass}>{t("integratedSaveRestore.skip")}</button>}
    {error && <p role="alert" className="break-words text-xs text-rose-300">{error}</p>}
  </section>;
}
