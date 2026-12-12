import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  createApplicationBackup,
  applicationRestoreResult,
  cancelScheduledApplicationRestore,
  clearApplicationRestoreResult,
  inspectApplicationBackup,
  pickApplicationBackup,
  pickArchiveOutputDir,
  rehearseApplicationBackup,
  scheduleApplicationRestore,
  scheduledApplicationRestore,
  type ApplicationRestoreResult,
  type BackupPreview,
  type BackupRecoveryRehearsal,
} from "../../types/ipc";
import { useTaskProgress } from "../../hooks/useTaskProgress";
import { formatTaskProgressText, MiniProgressBar } from "../MiniProgressBar";
import { BackupRehearsalPanel } from "./BackupRehearsalPanel";
import { BackupScopeCard } from "./BackupScopeCard";

export function ApplicationBackupSettings() {
  const { t } = useTranslation();
  const [destination, setDestination] = useState<string | null>(null);
  const [preview, setPreview] = useState<BackupPreview | null>(null);
  const [previewPath, setPreviewPath] = useState<string | null>(null);
  const [rehearsal, setRehearsal] = useState<BackupRecoveryRehearsal | null>(null);
  const [restoreConfirm, setRestoreConfirm] = useState(false);
  const [scheduled, setScheduled] = useState<boolean | null>(null);
  const [restoreResult, setRestoreResult] = useState<ApplicationRestoreResult | null>(null);
  const [busy, setBusy] = useState(false);
  const [progressOp, setProgressOp] = useState<"packing" | "inspecting" | "rehearsing" | null>(null);
  const appBackupProgress = useTaskProgress("app_backup", progressOp !== null);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    void Promise.all([scheduledApplicationRestore(), applicationRestoreResult()])
      .then(([pending, result]) => {
        if (active) { setScheduled(pending); setRestoreResult(result); }
      })
      .catch((reason: unknown) => { if (active) setError(String(reason)); });
    return () => { active = false; };
  }, []);

  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError(null);
    setMessage(null);
    try { await action(); }
    catch (reason) { setError(String(reason)); }
    finally { setBusy(false); }
  }

  async function runRehearsal(path: string, outputDir: string | null) {
    setProgressOp("rehearsing");
    try {
      setRehearsal(await rehearseApplicationBackup(path, outputDir));
    } finally {
      setProgressOp(null);
    }
  }

  return (
    <section className="space-y-3 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5">
      <h2 className="text-base font-semibold text-white">{t("appBackup.title")}</h2>
      <p className="text-xs text-zinc-400">{t("appBackup.hint")}</p>
      <BackupScopeCard />
      <div className="flex flex-wrap gap-2">
        <button type="button" disabled={busy} onClick={() => void run(async () => {
          setPreview(null);
          setPreviewPath(null);
          setRehearsal(null);
          setRestoreConfirm(false);
          setDestination(await pickApplicationBackup(true));
        })} className="rounded-sm border border-white/15 px-3 py-2 text-xs text-zinc-200 disabled:opacity-50">
          {t("appBackup.create")}
        </button>
        <button type="button" disabled={busy} onClick={() => void run(async () => {
          setDestination(null);
          setPreview(null);
          setPreviewPath(null);
          setRehearsal(null);
          setRestoreConfirm(false);
          const path = await pickApplicationBackup(false);
          if (path) {
            setProgressOp("inspecting");
            try {
              setPreview(await inspectApplicationBackup(path));
              setPreviewPath(path);
            } finally {
              setProgressOp(null);
            }
          }
        })} className="rounded-sm border border-white/15 px-3 py-2 text-xs text-zinc-200 disabled:opacity-50">
          {t("appBackup.inspect")}
        </button>
      </div>
      {destination && <div className="space-y-2 rounded-sm border border-amber-400/30 p-3 text-xs text-zinc-200">
        <p>{t("appBackup.confirm")}</p><p className="break-all">{destination}</p>
        <div className="flex gap-2">
          <button type="button" disabled={busy} onClick={() => void run(async () => {
            setProgressOp("packing");
            try {
              await createApplicationBackup(destination);
              setDestination(null);
              setMessage(t("appBackup.saved"));
            } finally {
              setProgressOp(null);
            }
          })} className="rounded-sm bg-amber-500 px-3 py-2 font-semibold text-black disabled:opacity-50">{t("appBackup.confirmButton")}</button>
          <button type="button" disabled={busy} onClick={() => setDestination(null)} className="rounded-sm border border-white/15 px-3 py-2">{t("common.cancel")}</button>
        </div>
      </div>}
      {preview && <div className="space-y-2 text-xs text-zinc-300">
        <div className="flex flex-wrap items-center gap-2">
          <p>{t("appBackup.preview", { count: preview.fileCount, bytes: preview.totalBytes })}</p>
          <span className="rounded-sm border border-amber-400/40 bg-amber-500/10 px-2 py-0.5 text-[11px] font-semibold text-amber-200">
            {t("appBackup.encryption.unencryptedVersionedBadge", {
              version: preview.formatVersion ?? 1,
            })}
          </span>
        </div>
        {(preview.personalArtworkCount ?? 0) > 0 && (
          <p className="text-[11px] text-zinc-400">
            {t("appBackup.artworkCount", { count: preview.personalArtworkCount ?? 0 })}
          </p>
        )}
        {preview.inaccessiblePaths.length > 0 && <div><p>{t("appBackup.missingPaths")}</p>
          <ul className="list-inside list-disc break-all">{preview.inaccessiblePaths.map((path) => <li key={path}>{path}</li>)}</ul></div>}
        <div className="flex flex-wrap gap-2">
          {!restoreConfirm && <button type="button" disabled={busy || scheduled !== false}
            onClick={() => setRestoreConfirm(true)} className="rounded-sm border border-amber-400/40 px-3 py-2 disabled:opacity-50">
            {t("appRestore.restore")}
          </button>}
          <button
            type="button"
            disabled={busy || !previewPath}
            onClick={() => void run(async () => {
              if (!previewPath) throw new Error("Missing backup path");
              await runRehearsal(previewPath, null);
            })}
            className="rounded-sm border border-emerald-400/40 px-3 py-2 text-emerald-200 disabled:opacity-50"
          >
            {t("backupRehearsal.rehearse")}
          </button>
          <button
            type="button"
            disabled={busy || !previewPath}
            onClick={() => void run(async () => {
              if (!previewPath) throw new Error("Missing backup path");
              const outputDir = await pickArchiveOutputDir(null);
              if (outputDir) {
                await runRehearsal(previewPath, outputDir);
              }
            })}
            className="rounded-sm border border-white/15 px-3 py-2 text-zinc-200 disabled:opacity-50"
          >
            {t("backupRehearsal.rehearseToFolder")}
          </button>
        </div>
        {rehearsal && <BackupRehearsalPanel rehearsal={rehearsal} />}
        {restoreConfirm && <div className="space-y-2 rounded-sm border border-amber-400/30 p-3">
          <p>{t("appRestore.warning")}</p>
          <div className="flex gap-2">
            <button type="button" disabled={busy || !previewPath} onClick={() => void run(async () => {
              if (!previewPath) throw new Error("Missing backup path");
              await scheduleApplicationRestore(previewPath, preview.sourceBlake3);
              setScheduled(true);
              setRestoreConfirm(false);
              setPreview(null);
              setPreviewPath(null);
              setRehearsal(null);
              setMessage(t("appRestore.scheduled"));
            })} className="rounded-sm bg-amber-500 px-3 py-2 font-semibold text-black disabled:opacity-50">{t("appRestore.confirm")}</button>
            <button type="button" disabled={busy} onClick={() => setRestoreConfirm(false)} className="rounded-sm border border-white/15 px-3 py-2">{t("common.cancel")}</button>
          </div>
        </div>}
      </div>}
      {scheduled && <div className="space-y-2 text-xs text-amber-200">
        <p>{t("appRestore.scheduled")}</p>
        <button type="button" disabled={busy} onClick={() => void run(async () => {
          await cancelScheduledApplicationRestore();
          setScheduled(false);
          setMessage(t("appRestore.cancelled"));
        })} className="rounded-sm border border-white/15 px-3 py-2 disabled:opacity-50">{t("appRestore.cancel")}</button>
      </div>}
      {restoreResult && <div role={restoreResult.success ? "status" : "alert"} className="space-y-2 text-xs text-zinc-300">
        <p>{t(restoreResult.success ? "appRestore.succeeded" : "appRestore.failed")}: {restoreResult.detail}</p>
        {restoreResult.safetyBackup && <p className="break-all">{t("appRestore.safetyBackup")}: {restoreResult.safetyBackup}</p>}
        <button type="button" disabled={busy} onClick={() => void run(async () => {
          await clearApplicationRestoreResult();
          setRestoreResult(null);
        })} className="rounded-sm border border-white/15 px-3 py-2 disabled:opacity-50">{t("appRestore.dismiss")}</button>
      </div>}
      {progressOp && (
        <MiniProgressBar
          {...formatTaskProgressText(
            t,
            appBackupProgress,
            t(
              progressOp === "packing"
                ? "progress.stages.packing_app_backup"
                : progressOp === "rehearsing"
                  ? "progress.stages.rehearsing_app_backup"
                  : "progress.stages.inspecting_app_backup",
            ),
          )}
          size="xs"
        />
      )}
      {message && <p role="status" className="text-xs text-emerald-300">{message}</p>}
      {error && <p role="alert" className="break-words text-xs text-amber-300">{t("appBackup.error")}: {error}</p>}
    </section>
  );
}
