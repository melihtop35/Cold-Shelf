import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  getPeriodicVerificationStatus,
  IPC_EVENTS,
  runPeriodicVerificationNow,
  saveSettings,
  subscribeEvent,
  type AppSettings,
  type ArchivePeriodicOutcome,
  type PeriodicVerificationPolicy,
  type PeriodicVerificationStatus,
} from "../../types/ipc";
import { formatLocaleDateTime, getIntlLocale } from "../../utils/i18nFormat";

const DEFAULT_POLICY: PeriodicVerificationPolicy = {
  enabled: false,
  intervalDays: 30,
  maxArchivesPerRun: 3,
  includeParityScan: false,
};

function clampIntInput(raw: string, fallback: number, min: number, max: number): number {
  const parsed = Number.parseInt(raw.trim(), 10);
  if (!Number.isFinite(parsed)) return fallback;
  return Math.max(min, Math.min(max, parsed));
}

function outcomeTone(outcome: ArchivePeriodicOutcome): string {
  switch (outcome) {
    case "healthy":
      return "border-emerald-400/40 bg-emerald-500/10 text-emerald-200";
    case "verified_no_parity":
      return "border-cyan-400/40 bg-cyan-500/10 text-cyan-200";
    case "damaged_repairable":
      return "border-amber-400/40 bg-amber-500/10 text-amber-200";
    case "damaged_unrepairable":
    case "verification_failed":
    case "identity_changed":
      return "border-rose-400/40 bg-rose-500/10 text-rose-200";
    case "missing_volumes":
    case "unavailable_media":
      return "border-zinc-500/40 bg-zinc-500/10 text-zinc-300";
  }
}

export function PeriodicVerificationSettings({
  settings,
  onSettingsSaved,
}: {
  settings: AppSettings;
  onSettingsSaved: (settings: AppSettings) => void;
}) {
  const { t, i18n } = useTranslation();
  const locale = getIntlLocale(i18n.resolvedLanguage ?? i18n.language);
  const savedPolicy = settings.periodicVerification ?? DEFAULT_POLICY;

  const [draftIntervalDays, setDraftIntervalDays] = useState(String(savedPolicy.intervalDays));
  const [draftMaxArchives, setDraftMaxArchives] = useState(String(savedPolicy.maxArchivesPerRun));
  const [draftIncludeParity, setDraftIncludeParity] = useState(savedPolicy.includeParityScan);
  const [confirmEnablePending, setConfirmEnablePending] = useState(false);

  const [status, setStatus] = useState<PeriodicVerificationStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setDraftIntervalDays(String(savedPolicy.intervalDays));
    setDraftMaxArchives(String(savedPolicy.maxArchivesPerRun));
    setDraftIncludeParity(savedPolicy.includeParityScan);
    setConfirmEnablePending(false);
  }, [
    savedPolicy.enabled,
    savedPolicy.intervalDays,
    savedPolicy.maxArchivesPerRun,
    savedPolicy.includeParityScan,
  ]);

  useEffect(() => {
    let active = true;
    let request = 0;
    let stop: (() => void) | undefined;

    async function refresh() {
      const current = ++request;
      try {
        const next = await getPeriodicVerificationStatus();
        if (active && current === request) setStatus(next);
      } catch (reason) {
        if (active && current === request) setError(String(reason));
      }
    }

    void subscribeEvent(IPC_EVENTS.PERIODIC_VERIFICATION_STATUS, (payload) => {
      if (!active) return;
      if (payload && typeof payload === "object" && "entries" in payload) {
        setStatus(payload as PeriodicVerificationStatus);
      } else {
        void refresh();
      }
    })
      .then((unlisten) => {
        if (active) {
          stop = unlisten;
          void refresh();
        } else {
          unlisten();
        }
      })
      .catch((reason: unknown) => {
        if (active) setError(String(reason));
      });

    return () => {
      active = false;
      stop?.();
    };
  }, [
    savedPolicy.enabled,
    savedPolicy.intervalDays,
    savedPolicy.maxArchivesPerRun,
    savedPolicy.includeParityScan,
  ]);

  async function runAction(action: () => Promise<void>) {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  }

  function buildDraftPolicy(enabled: boolean): PeriodicVerificationPolicy {
    return {
      enabled,
      intervalDays: clampIntInput(draftIntervalDays, savedPolicy.intervalDays, 1, 365),
      maxArchivesPerRun: clampIntInput(draftMaxArchives, savedPolicy.maxArchivesPerRun, 1, 50),
      includeParityScan: draftIncludeParity,
    };
  }

  const parsedInterval = Number.parseInt(draftIntervalDays.trim(), 10);
  const parsedBatch = Number.parseInt(draftMaxArchives.trim(), 10);
  const draftValid =
    Number.isFinite(parsedInterval) &&
    parsedInterval >= 1 &&
    parsedInterval <= 365 &&
    Number.isFinite(parsedBatch) &&
    parsedBatch >= 1 &&
    parsedBatch <= 50;

  return (
    <section
      data-testid="periodic-verification-settings"
      className="@container space-y-3 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-sm font-semibold text-white">{t("periodicVerification.title")}</h3>
        <span
          className={`rounded-sm border px-2 py-0.5 text-[11px] font-semibold ${
            savedPolicy.enabled
              ? "border-emerald-400/40 bg-emerald-500/10 text-emerald-200"
              : "border-zinc-500/40 bg-zinc-500/10 text-zinc-300"
          }`}
        >
          {t(savedPolicy.enabled ? "periodicVerification.enabledBadge" : "periodicVerification.disabledBadge")}
        </span>
      </div>

      <p className="text-xs text-zinc-400">{t("periodicVerification.hint")}</p>

      <div className="rounded-sm border border-amber-400/30 bg-amber-500/5 p-3 text-[11px] text-amber-100/90 space-y-1">
        <p className="font-semibold text-amber-200">{t("periodicVerification.expectationsTitle")}</p>
        <p>{t("periodicVerification.expectationsBody")}</p>
      </div>

      <div className="grid gap-3 @lg:grid-cols-2">
        <label className="space-y-1 text-xs text-zinc-300">
          <span className="block">{t("periodicVerification.intervalDaysLabel")}</span>
          <input
            type="number"
            min={1}
            max={365}
            value={draftIntervalDays}
            disabled={busy}
            onChange={(e) => setDraftIntervalDays(e.target.value)}
            className="w-full rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-2.5 py-1.5 text-xs text-white"
          />
        </label>
        <label className="space-y-1 text-xs text-zinc-300">
          <span className="block">{t("periodicVerification.maxArchivesLabel")}</span>
          <input
            type="number"
            min={1}
            max={50}
            value={draftMaxArchives}
            disabled={busy}
            onChange={(e) => setDraftMaxArchives(e.target.value)}
            className="w-full rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-2.5 py-1.5 text-xs text-white"
          />
        </label>
      </div>

      <label className="flex items-start gap-2 text-xs text-zinc-300">
        <input
          type="checkbox"
          checked={draftIncludeParity}
          disabled={busy}
          onChange={(e) => setDraftIncludeParity(e.target.checked)}
          className="mt-0.5 accent-amber-500"
        />
        <span>{t("periodicVerification.includeParityLabel")}</span>
      </label>

      {!draftValid && (
        <p role="alert" className="text-xs text-rose-300">
          {t("periodicVerification.validationError")}
        </p>
      )}

      <div className="flex flex-wrap gap-2">
        {!savedPolicy.enabled ? (
          <button
            type="button"
            disabled={busy || !draftValid}
            onClick={() => setConfirmEnablePending(true)}
            className="rounded-sm border border-amber-400/40 bg-amber-500/10 px-3 py-2 text-xs font-semibold text-amber-200 disabled:opacity-50"
          >
            {t("periodicVerification.enableButton")}
          </button>
        ) : (
          <>
            <button
              type="button"
              disabled={busy || !draftValid}
              onClick={() =>
                void runAction(async () => {
                  const updated = await saveSettings({
                    ...settings,
                    periodicVerification: buildDraftPolicy(true),
                  });
                  onSettingsSaved(updated);
                })
              }
              className="rounded-sm bg-amber-500 px-3 py-2 text-xs font-semibold text-black disabled:opacity-50"
            >
              {t("periodicVerification.saveButton")}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() =>
                void runAction(async () => {
                  const updated = await saveSettings({
                    ...settings,
                    periodicVerification: { ...savedPolicy, enabled: false },
                  });
                  onSettingsSaved(updated);
                  setConfirmEnablePending(false);
                })
              }
              className="rounded-sm border border-white/15 px-3 py-2 text-xs text-zinc-200 disabled:opacity-50"
            >
              {t("periodicVerification.disableButton")}
            </button>
          </>
        )}

        <button
          type="button"
          disabled={busy || Boolean(status?.running)}
          onClick={() =>
            void runAction(async () => {
              const next = await runPeriodicVerificationNow();
              setStatus(next);
            })
          }
          className="rounded-sm border border-cyan-400/40 bg-cyan-500/10 px-3 py-2 text-xs font-semibold text-cyan-200 disabled:opacity-50"
        >
          {t(status?.running ? "periodicVerification.runningNow" : "periodicVerification.runNowButton")}
        </button>
      </div>

      {confirmEnablePending && !savedPolicy.enabled && (
        <div className="space-y-2 rounded-sm border border-amber-400/40 bg-[color:var(--surface-base)] p-3 text-xs text-zinc-200">
          <p>{t("periodicVerification.confirmEnablePrompt")}</p>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              disabled={busy || !draftValid}
              onClick={() =>
                void runAction(async () => {
                  const updated = await saveSettings({
                    ...settings,
                    periodicVerification: buildDraftPolicy(true),
                  });
                  onSettingsSaved(updated);
                  setConfirmEnablePending(false);
                })
              }
              className="rounded-sm bg-amber-500 px-3 py-1.5 font-semibold text-black disabled:opacity-50"
            >
              {t("periodicVerification.confirmEnableButton")}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => setConfirmEnablePending(false)}
              className="rounded-sm border border-white/15 px-3 py-1.5 text-zinc-300"
            >
              {t("common.cancel")}
            </button>
          </div>
        </div>
      )}

      {error && (
        <p role="alert" className="text-xs text-rose-300">
          {error}
        </p>
      )}

      {status && (
        <div className="space-y-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3 text-xs text-zinc-300">
          <div className="flex flex-wrap gap-x-4 gap-y-1 text-[11px] text-zinc-400">
            {status.lastRunAt != null && (
              <span>
                {t("periodicVerification.lastRun")}: {new Date(status.lastRunAt * 1000).toLocaleString(locale)}
              </span>
            )}
            {status.nextDueAt != null && (
              <span>
                {t("periodicVerification.nextDue")}: {new Date(status.nextDueAt * 1000).toLocaleString(locale)}
              </span>
            )}
            {status.lastRunAt == null && <span>{t("periodicVerification.neverRun")}</span>}
          </div>

          {status.deferredReason === "active_jobs" && (
            <p className="text-[11px] text-amber-300">{t("periodicVerification.deferredActiveJobs")}</p>
          )}

          {status.error && (
            <p role="alert" className="text-[11px] text-rose-300">
              {status.error}
            </p>
          )}

          <div className="flex flex-wrap gap-2 text-[11px]">
            <span className="rounded-sm border border-emerald-400/30 bg-emerald-500/10 px-2 py-0.5 text-emerald-200">
              {t("periodicVerification.counts.healthy", { count: status.healthyCount })}
            </span>
            <span className="rounded-sm border border-cyan-400/30 bg-cyan-500/10 px-2 py-0.5 text-cyan-200">
              {t("periodicVerification.counts.verifiedNoParity", { count: status.verifiedNoParityCount })}
            </span>
            <span className="rounded-sm border border-zinc-500/30 bg-zinc-500/10 px-2 py-0.5 text-zinc-300">
              {t("periodicVerification.counts.unavailable", { count: status.unavailableCount })}
            </span>
            <span className="rounded-sm border border-amber-400/30 bg-amber-500/10 px-2 py-0.5 text-amber-200">
              {t("periodicVerification.counts.missingVolumes", { count: status.missingVolumesCount })}
            </span>
            <span className="rounded-sm border border-amber-400/40 bg-amber-500/10 px-2 py-0.5 text-amber-200">
              {t("periodicVerification.counts.repairable", { count: status.repairableCount })}
            </span>
            <span className="rounded-sm border border-rose-400/40 bg-rose-500/10 px-2 py-0.5 text-rose-200">
              {t("periodicVerification.counts.unrepairable", { count: status.unrepairableCount })}
            </span>
            <span className="rounded-sm border border-rose-400/40 bg-rose-500/10 px-2 py-0.5 text-rose-200">
              {t("periodicVerification.counts.failed", { count: status.failedCount })}
            </span>
            {status.deferredCount > 0 && (
              <span className="rounded-sm border border-zinc-500/30 bg-zinc-500/10 px-2 py-0.5 text-zinc-300">
                {t("periodicVerification.counts.deferred", { count: status.deferredCount })}
              </span>
            )}
          </div>

          {status.entries.length > 0 && (
            <ul className="space-y-1.5 border-t border-white/10 pt-2">
              {status.entries.map((entry) => (
                <li
                  key={`${entry.archiveId}:${entry.archivePath}`}
                  className="flex flex-wrap items-start justify-between gap-2 text-[11px]"
                >
                  <div className="min-w-0 flex-1 space-y-0.5">
                    <p className="font-semibold text-zinc-200">
                      {entry.title} · {entry.mediaLabel}
                    </p>
                    <p className="break-all text-zinc-400">{entry.archivePath}</p>
                    {entry.missingVolumes.length > 0 && (
                      <p className="text-amber-300">
                        {t("volumeDiscovery.notDiscovered")}: {entry.missingVolumes.join(", ")}
                      </p>
                    )}
                    {entry.detail && <p className="text-zinc-400">{entry.detail}</p>}
                  </div>
                  <div className="flex flex-col items-end gap-0.5">
                    <span className={`rounded-sm border px-2 py-0.5 font-semibold ${outcomeTone(entry.outcome)}`}>
                      {t(`periodicVerification.outcomes.${entry.outcome}`)}
                    </span>
                    <span className="text-zinc-500">
                      {formatLocaleDateTime(new Date(entry.checkedAt * 1000).toISOString(), i18n.language)}
                    </span>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
    </section>
  );
}
