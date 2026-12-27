import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  formatBytes,
  getScheduledBackupStatus,
  inspectApplicationBackup,
  IPC_EVENTS,
  pickArchiveOutputDir,
  previewScheduledBackupRetention,
  rehearseApplicationBackup,
  saveSettings,
  subscribeEvent,
  type AppSettings,
  type BackupPreview,
  type BackupRecoveryRehearsal,
  type RetentionPreview,
  type ScheduledBackupRetentionPolicy,
  type ScheduledBackupStatus,
} from "../../types/ipc";
import { BackupRehearsalPanel } from "./BackupRehearsalPanel";

const DEFAULT_RETENTION: ScheduledBackupRetentionPolicy = {
  enabled: false,
  maxCount: null,
  maxAgeDays: null,
};

function parsePositiveIntInput(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const parsed = Number.parseInt(trimmed, 10);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 0;
}

export function ScheduledBackupSettings({ settings, onSettingsSaved }: {
  settings: AppSettings;
  onSettingsSaved: (settings: AppSettings) => void;
}) {
  const { t, i18n } = useTranslation();
  const [candidate, setCandidate] = useState<string | null>(null);
  const [status, setStatus] = useState<ScheduledBackupStatus | null>(null);
  const [inspection, setInspection] = useState<{ path: string; preview: BackupPreview } | null>(null);
  const [rehearsal, setRehearsal] = useState<{ path: string; result: BackupRecoveryRehearsal } | null>(null);
  const inspectionGeneration = useRef(0);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const savedRetention = settings.scheduledBackupRetention ?? DEFAULT_RETENTION;
  const [editingRetention, setEditingRetention] = useState(false);
  const [draftMaxCount, setDraftMaxCount] = useState<string>(
    savedRetention.maxCount != null ? String(savedRetention.maxCount) : "7",
  );
  const [draftMaxAgeDays, setDraftMaxAgeDays] = useState<string>(
    savedRetention.maxAgeDays != null ? String(savedRetention.maxAgeDays) : "",
  );
  const [retentionPreview, setRetentionPreview] = useState<RetentionPreview | null>(null);
  const [retentionConfirmPending, setRetentionConfirmPending] = useState(false);

  useEffect(() => {
    setDraftMaxCount(savedRetention.maxCount != null ? String(savedRetention.maxCount) : "7");
    setDraftMaxAgeDays(savedRetention.maxAgeDays != null ? String(savedRetention.maxAgeDays) : "");
    setRetentionConfirmPending(false);
    setRetentionPreview(null);
  }, [savedRetention.enabled, savedRetention.maxCount, savedRetention.maxAgeDays]);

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
    setRehearsal(null);
    return () => { inspectionGeneration.current += 1; };
  }, [settings.scheduledBackupDir, status?.lastPath]);

  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError(null);
    try { await action(); }
    catch (reason) { setError(String(reason)); }
    finally { setBusy(false); }
  }

  async function inspectPath(path: string) {
    const generation = ++inspectionGeneration.current;
    setInspection(null);
    setRehearsal(null);
    try {
      const preview = await inspectApplicationBackup(path);
      if (inspectionGeneration.current === generation) {
        setInspection({ path, preview });
      }
    } catch (reason) {
      if (inspectionGeneration.current === generation) throw reason;
    }
  }

  async function rehearsePath(path: string, outputDir: string | null) {
    const generation = ++inspectionGeneration.current;
    setRehearsal(null);
    try {
      const result = await rehearseApplicationBackup(path, outputDir);
      if (inspectionGeneration.current === generation) {
        setRehearsal({ path, result });
      }
    } catch (reason) {
      if (inspectionGeneration.current === generation) throw reason;
    }
  }

  function buildDraftPolicy(): ScheduledBackupRetentionPolicy {
    return {
      enabled: true,
      maxCount: parsePositiveIntInput(draftMaxCount),
      maxAgeDays: parsePositiveIntInput(draftMaxAgeDays),
    };
  }

  const locale = i18n.resolvedLanguage;
  const availableBackups = status?.availableBackups ?? [];
  const lowSpace =
    Boolean(status?.lowSpaceWarning) ||
    (status?.freeBytes != null && status.freeBytes < 1024 ** 3);
  const insufficientSpace = Boolean(status?.insufficientSpace);

  return (
    <section className="@container space-y-3 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-sm font-semibold text-white">{t("scheduledBackup.title")}</h3>
        <span className="rounded-sm border border-amber-400/40 bg-amber-500/10 px-2 py-0.5 text-[11px] font-semibold text-amber-200">
          {t("appBackup.encryption.unencryptedBadge")}
        </span>
      </div>
      <p className="text-xs text-zinc-400">{t("scheduledBackup.hint")}</p>
      <p className="text-[11px] text-zinc-400">{t("scheduledBackup.scopeNote")}</p>
      {settings.scheduledBackupDir && (
        <p className="break-all text-xs text-zinc-300">
          {t("scheduledBackup.folder")}: {settings.scheduledBackupDir}
        </p>
      )}
      <div className="flex flex-wrap gap-2">
        <button type="button" disabled={busy} onClick={() => void run(async () => {
          setCandidate(await pickArchiveOutputDir(settings.scheduledBackupDir));
        })} className="rounded-sm border border-white/15 px-3 py-2 text-xs text-zinc-200 disabled:opacity-50">
          {t(settings.scheduledBackupDir ? "scheduledBackup.change" : "scheduledBackup.enable")}
        </button>
        {settings.scheduledBackupDir && (
          <button type="button" disabled={busy} onClick={() => void run(async () => {
            onSettingsSaved(await saveSettings({ ...settings, scheduledBackupDir: null }));
            setCandidate(null);
            setEditingRetention(false);
            setRetentionConfirmPending(false);
          })} className="rounded-sm border border-white/15 px-3 py-2 text-xs text-zinc-200 disabled:opacity-50">
            {t("scheduledBackup.disable")}
          </button>
        )}
      </div>
      {candidate && (
        <div className="space-y-2 rounded-sm border border-amber-400/30 p-3 text-xs text-zinc-200">
          <p>{t("scheduledBackup.confirm")}</p>
          <p className="break-all">{candidate}</p>
          <div className="flex gap-2">
            <button type="button" disabled={busy} onClick={() => void run(async () => {
              onSettingsSaved(await saveSettings({ ...settings, scheduledBackupDir: candidate }));
              setCandidate(null);
            })} className="rounded-sm bg-amber-500 px-3 py-2 font-semibold text-black disabled:opacity-50">
              {t("scheduledBackup.confirmButton")}
            </button>
            <button type="button" disabled={busy} onClick={() => setCandidate(null)} className="rounded-sm border border-white/15 px-3 py-2">
              {t("common.cancel")}
            </button>
          </div>
        </div>
      )}

      {status?.lastPath && (
        <div className="space-y-2 text-xs text-zinc-400">
          <p className="break-all">
            {t("scheduledBackup.last")}:{" "}
            {status.lastAt != null ? new Date(status.lastAt * 1000).toLocaleString(locale) : ""} · {status.lastPath}
          </p>
          {status.lastPathExists === false && (
            <p className="text-[11px] text-amber-300">
              {t("scheduledBackup.missingLastFile")}
            </p>
          )}
          <div className="flex flex-wrap gap-2">
            <button type="button" disabled={busy} onClick={() => void run(async () => {
              const path = status.lastPath;
              if (!path) throw new Error("Missing scheduled backup path");
              await inspectPath(path);
            })} className="rounded-sm border border-white/15 px-3 py-2 text-xs text-zinc-200 disabled:opacity-50">
              {t("scheduledBackupInspect")}
            </button>
            <button type="button" disabled={busy} onClick={() => void run(async () => {
              const path = status.lastPath;
              if (!path) throw new Error("Missing scheduled backup path");
              await rehearsePath(path, null);
            })} className="rounded-sm border border-emerald-400/40 px-3 py-2 text-xs text-emerald-200 disabled:opacity-50">
              {t("backupRehearsal.rehearse")}
            </button>
          </div>
          {inspection?.path === status.lastPath && (
            <div className="space-y-1">
              <p>{t("appBackup.preview", { count: inspection.preview.fileCount, bytes: inspection.preview.totalBytes })}</p>
              {inspection.preview.inaccessiblePaths.length > 0 && (
                <div>
                  <p>{t("appBackup.missingPaths")}</p>
                  <ul className="list-inside list-disc break-all">
                    {inspection.preview.inaccessiblePaths.map((path) => <li key={path}>{path}</li>)}
                  </ul>
                </div>
              )}
            </div>
          )}
        </div>
      )}

      {status && (status.lastAttemptAt != null || status.nextDueAt != null) && (
        <div className="space-y-1 text-[11px] text-zinc-400">
          {status.lastAttemptAt != null && (
            <p>
              {t("scheduledBackup.lastAttempt")}: {new Date(status.lastAttemptAt * 1000).toLocaleString(locale)}
            </p>
          )}
          {status.nextDueAt != null && (
            <p>
              {t("scheduledBackup.nextDue")}: {new Date(status.nextDueAt * 1000).toLocaleString(locale)}
            </p>
          )}
        </div>
      )}

      {settings.scheduledBackupDir && status && (
        <div className="space-y-1 text-xs text-zinc-400">
          <p>
            {status.freeBytes == null
              ? t("scheduledBackupSpace.unknown")
              : t("scheduledBackupSpace.available", { space: formatBytes(status.freeBytes) })}
          </p>
          {status.estimatedBackupBytes != null && (
            <p className="text-[11px] text-zinc-400">
              {t("scheduledBackupSpace.estimatedNext", { space: formatBytes(status.estimatedBackupBytes) })}
            </p>
          )}
        </div>
      )}

      {settings.scheduledBackupDir && insufficientSpace ? (
        <p role="alert" className="text-xs text-amber-300">
          {t("scheduledBackupSpace.insufficient", {
            free: formatBytes(status?.freeBytes ?? 0),
            required: formatBytes(status?.estimatedBackupBytes ?? 0),
          })}
        </p>
      ) : (
        settings.scheduledBackupDir &&
        lowSpace && (
          <p role="alert" className="text-xs text-amber-300">
            {t("scheduledBackupSpace.low")}
          </p>
        )
      )}

      {settings.scheduledBackupDir && (
        <div className="space-y-2 rounded-sm border border-white/[0.08] bg-[color:var(--surface-base)] p-3 text-xs">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <p className="font-semibold text-zinc-200">{t("scheduledBackupRetention.title")}</p>
              <p className="text-[11px] text-zinc-400">
                {savedRetention.enabled
                  ? t("scheduledBackupRetention.activeSummary", {
                      count: savedRetention.maxCount ?? "—",
                      days: savedRetention.maxAgeDays ?? "—",
                    })
                  : t("scheduledBackupRetention.keepAllLabel")}
              </p>
            </div>
            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                disabled={busy}
                onClick={() => {
                  setEditingRetention((prev) => !prev);
                  setRetentionConfirmPending(false);
                  setRetentionPreview(null);
                }}
                className="rounded-sm border border-white/15 px-2.5 py-1.5 text-[11px] text-zinc-200 disabled:opacity-50"
              >
                {t(editingRetention ? "common.cancel" : "scheduledBackupRetention.configure")}
              </button>
              {savedRetention.enabled && (
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void run(async () => {
                    onSettingsSaved(
                      await saveSettings({
                        ...settings,
                        scheduledBackupRetention: {
                          ...savedRetention,
                          enabled: false,
                        },
                      }),
                    );
                    setEditingRetention(false);
                    setRetentionConfirmPending(false);
                    setRetentionPreview(null);
                  })}
                  className="rounded-sm border border-white/15 px-2.5 py-1.5 text-[11px] text-zinc-200 disabled:opacity-50"
                >
                  {t("scheduledBackupRetention.disable")}
                </button>
              )}
            </div>
          </div>

          <p className="text-[11px] text-zinc-400">
            {t("scheduledBackupRetention.preserveNote")}
          </p>

          {(status?.lastPrunedCount ?? 0) > 0 && status?.lastPrunedAt != null && (
            <p className="text-[11px] text-zinc-400">
              {t("scheduledBackupRetention.lastPruned", {
                count: status.lastPrunedCount,
                time: new Date(status.lastPrunedAt * 1000).toLocaleString(locale),
              })}
            </p>
          )}

          {status?.retentionWarning && (
            <p className="text-[11px] text-amber-300">{status.retentionWarning}</p>
          )}

          {editingRetention && (
            <div className="space-y-2 border-t border-white/[0.08] pt-2">
              <div className="grid gap-2 @lg:grid-cols-2">
                <label className="space-y-1 text-[11px] text-zinc-300">
                  <span>{t("scheduledBackupRetention.maxCountLabel")}</span>
                  <input
                    type="number"
                    min={1}
                    value={draftMaxCount}
                    onChange={(event) => {
                      setDraftMaxCount(event.target.value);
                      setRetentionConfirmPending(false);
                      setRetentionPreview(null);
                    }}
                    className="w-full rounded-sm border border-white/15 bg-[color:var(--surface-panel)] px-2 py-1 text-xs text-white"
                  />
                </label>
                <label className="space-y-1 text-[11px] text-zinc-300">
                  <span>{t("scheduledBackupRetention.maxAgeDaysLabel")}</span>
                  <input
                    type="number"
                    min={1}
                    value={draftMaxAgeDays}
                    onChange={(event) => {
                      setDraftMaxAgeDays(event.target.value);
                      setRetentionConfirmPending(false);
                      setRetentionPreview(null);
                    }}
                    className="w-full rounded-sm border border-white/15 bg-[color:var(--surface-panel)] px-2 py-1 text-xs text-white"
                  />
                </label>
              </div>
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void run(async () => {
                    const policy = buildDraftPolicy();
                    const preview = await previewScheduledBackupRetention(policy);
                    setRetentionPreview(preview);
                    setRetentionConfirmPending(true);
                  })}
                  className="rounded-sm border border-amber-400/40 px-3 py-1.5 text-[11px] font-semibold text-amber-200 disabled:opacity-50"
                >
                  {t("scheduledBackupRetention.reviewButton")}
                </button>
              </div>
              {retentionConfirmPending && retentionPreview && (
                <div className="space-y-2 rounded-sm border border-amber-400/30 p-2.5 text-[11px] text-zinc-200">
                  <p>
                    {t("scheduledBackupRetention.previewSummary", {
                      total: retentionPreview.totalScheduledBackups,
                      keep: retentionPreview.retainedCount,
                      deleteCount: retentionPreview.eligibleForDeletionCount,
                      reclaim: formatBytes(retentionPreview.reclaimableBytes),
                    })}
                  </p>
                  <p className="text-amber-200">{t("scheduledBackupRetention.confirmWarning")}</p>
                  <div className="flex gap-2">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void run(async () => {
                        const policy = buildDraftPolicy();
                        const saved = await saveSettings({
                          ...settings,
                          scheduledBackupRetention: policy,
                        });
                        onSettingsSaved(saved);
                        setEditingRetention(false);
                        setRetentionConfirmPending(false);
                        setRetentionPreview(null);
                      })}
                      className="rounded-sm bg-amber-500 px-3 py-1.5 font-semibold text-black disabled:opacity-50"
                    >
                      {t("scheduledBackupRetention.confirmButton")}
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => {
                        setRetentionConfirmPending(false);
                        setRetentionPreview(null);
                      }}
                      className="rounded-sm border border-white/15 px-3 py-1.5"
                    >
                      {t("common.cancel")}
                    </button>
                  </div>
                </div>
              )}
            </div>
          )}
        </div>
      )}

      {availableBackups.length > 0 && (
        <div className="space-y-2 rounded-sm border border-white/[0.08] bg-[color:var(--surface-base)] p-3 text-xs">
          <p className="font-semibold text-zinc-200">
            {t("scheduledBackup.retainedListTitle", {
              count: status?.backupCount ?? availableBackups.length,
              bytes: formatBytes(status?.backupsTotalBytes ?? 0),
            })}
          </p>
          <ul className="space-y-1.5">
            {availableBackups.map((entry) => (
              <li
                key={entry.path}
                className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-white/[0.05] px-2 py-1.5 text-[11px] text-zinc-300"
              >
                <div className="min-w-0 flex-1">
                  <p className="truncate font-mono text-zinc-200">{entry.fileName}</p>
                  <p className="text-zinc-400">
                    {new Date(entry.createdAt * 1000).toLocaleString(locale)} · {formatBytes(entry.sizeBytes)}
                  </p>
                </div>
                <div className="flex gap-1.5">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void run(async () => inspectPath(entry.path))}
                    className="rounded-sm border border-white/15 px-2 py-1 text-[11px] text-zinc-200 disabled:opacity-50"
                  >
                    {t("appBackup.inspect")}
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void run(async () => rehearsePath(entry.path, null))}
                    className="rounded-sm border border-emerald-400/40 px-2 py-1 text-[11px] text-emerald-200 disabled:opacity-50"
                  >
                    {t("backupRehearsal.rehearse")}
                  </button>
                </div>
              </li>
            ))}
          </ul>
          {inspection && inspection.path !== status?.lastPath && (
            <div className="space-y-1 text-zinc-300">
              <p>{t("appBackup.preview", { count: inspection.preview.fileCount, bytes: inspection.preview.totalBytes })}</p>
              {inspection.preview.inaccessiblePaths.length > 0 && (
                <div>
                  <p>{t("appBackup.missingPaths")}</p>
                  <ul className="list-inside list-disc break-all">
                    {inspection.preview.inaccessiblePaths.map((path) => <li key={path}>{path}</li>)}
                  </ul>
                </div>
              )}
            </div>
          )}
        </div>
      )}

      {rehearsal && <BackupRehearsalPanel rehearsal={rehearsal.result} />}

      {(error || status?.error) && (
        <p role="alert" className="break-words text-xs text-amber-300">
          {t("scheduledBackup.error")}: {error || status?.error}
        </p>
      )}
    </section>
  );
}
