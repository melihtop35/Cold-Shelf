import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  getScheduledBackupStatus,
  formatBytes,
  inspectApplicationBackup,
  IPC_EVENTS,
  pickArchiveOutputDir,
  saveSettings,
  subscribeEvent,
  type AppSettings,
  type BackupPreview,
  type ScheduledBackupStatus,
} from "../../types/ipc";

export function ScheduledBackupSettings({ settings, onSettingsSaved }: {
  settings: AppSettings;
  onSettingsSaved: (settings: AppSettings) => void;
}) {
  const { t, i18n } = useTranslation();
  const [candidate, setCandidate] = useState<string | null>(null);
  const [status, setStatus] = useState<ScheduledBackupStatus | null>(null);
  const [inspection, setInspection] = useState<{ path: string; preview: BackupPreview } | null>(null);
  const inspectionGeneration = useRef(0);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let active = true;
    let request = 0;
    let stop: (() => void) | undefined;
    setStatus(null);
    async function refresh() {
      const current = ++request;
      try {
        const next = await getScheduledBackupStatus();
        if (active && current === request) setStatus(next);
      } catch (reason) { if (active && current === request) setError(String(reason)); }
    }
    void subscribeEvent(IPC_EVENTS.SCHEDULED_BACKUP_STATUS, () => void refresh())
      .then((unlisten) => { if (active) { stop = unlisten; void refresh(); } else unlisten(); })
      .catch((reason: unknown) => { if (active) setError(String(reason)); });
    return () => { active = false; stop?.(); };
  }, [settings.scheduledBackupDir]);

  useEffect(() => {
    inspectionGeneration.current += 1;
    setInspection(null);
    return () => { inspectionGeneration.current += 1; };
  }, [settings.scheduledBackupDir, status?.lastPath]);

  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError(null);
    try { await action(); }
    catch (reason) { setError(String(reason)); }
    finally { setBusy(false); }
  }

  return <section className="space-y-3 rounded-md border border-white/[0.08] bg-[#111318] p-5">
    <h2 className="text-sm font-semibold text-white">{t("scheduledBackup.title")}</h2>
    <p className="text-xs text-zinc-400">{t("scheduledBackup.hint")}</p>
    {settings.scheduledBackupDir && <p className="break-all text-xs text-zinc-300">{t("scheduledBackup.folder")}: {settings.scheduledBackupDir}</p>}
    <div className="flex flex-wrap gap-2">
      <button type="button" disabled={busy} onClick={() => void run(async () => {
        setCandidate(await pickArchiveOutputDir(settings.scheduledBackupDir));
      })} className="rounded-sm border border-white/15 px-3 py-2 text-xs text-zinc-200 disabled:opacity-50">
        {t(settings.scheduledBackupDir ? "scheduledBackup.change" : "scheduledBackup.enable")}
      </button>
      {settings.scheduledBackupDir && <button type="button" disabled={busy} onClick={() => void run(async () => {
        onSettingsSaved(await saveSettings({ ...settings, scheduledBackupDir: null }));
        setCandidate(null);
      })} className="rounded-sm border border-white/15 px-3 py-2 text-xs text-zinc-200 disabled:opacity-50">{t("scheduledBackup.disable")}</button>}
    </div>
    {candidate && <div className="space-y-2 rounded-sm border border-amber-400/30 p-3 text-xs text-zinc-200">
      <p>{t("scheduledBackup.confirm")}</p><p className="break-all">{candidate}</p>
      <div className="flex gap-2">
        <button type="button" disabled={busy} onClick={() => void run(async () => {
          onSettingsSaved(await saveSettings({ ...settings, scheduledBackupDir: candidate }));
          setCandidate(null);
        })} className="rounded-sm bg-amber-500 px-3 py-2 font-semibold text-black disabled:opacity-50">{t("scheduledBackup.confirmButton")}</button>
        <button type="button" disabled={busy} onClick={() => setCandidate(null)} className="rounded-sm border border-white/15 px-3 py-2">{t("common.cancel")}</button>
      </div>
    </div>}
    {status?.lastPath && <div className="space-y-2 text-xs text-zinc-400">
      <p className="break-all">{t("scheduledBackup.last")}: {status.lastAt != null ? new Date(status.lastAt * 1000).toLocaleString(i18n.resolvedLanguage) : ""} · {status.lastPath}</p>
      <button type="button" disabled={busy} onClick={() => void run(async () => {
        const path = status.lastPath;
        if (!path) throw new Error("Missing scheduled backup path");
        const generation = ++inspectionGeneration.current;
        setInspection(null);
        try {
          const preview = await inspectApplicationBackup(path);
          if (inspectionGeneration.current === generation) setInspection({ path, preview });
        } catch (reason) {
          if (inspectionGeneration.current === generation) throw reason;
        }
      })} className="rounded-sm border border-white/15 px-3 py-2 text-xs text-zinc-200 disabled:opacity-50">{t("scheduledBackupInspect")}</button>
      {inspection?.path === status.lastPath && <div>
        <p>{t("appBackup.preview", { count: inspection.preview.fileCount, bytes: inspection.preview.totalBytes })}</p>
        {inspection.preview.inaccessiblePaths.length > 0 && <div><p>{t("appBackup.missingPaths")}</p>
          <ul className="list-inside list-disc break-all">{inspection.preview.inaccessiblePaths.map((path) => <li key={path}>{path}</li>)}</ul></div>}
      </div>}
    </div>}
    {settings.scheduledBackupDir && status && <p className="text-xs text-zinc-400">
      {status.freeBytes == null ? t("scheduledBackupSpace.unknown") : t("scheduledBackupSpace.available", { space: formatBytes(status.freeBytes) })}
    </p>}
    {settings.scheduledBackupDir && status?.freeBytes != null && status.freeBytes < 1024 ** 3 &&
      <p role="alert" className="text-xs text-amber-300">{t("scheduledBackupSpace.low")}</p>}
    {(error || status?.error) && <p role="alert" className="break-words text-xs text-amber-300">{t("scheduledBackup.error")}: {error || status?.error}</p>}
  </section>;
}
