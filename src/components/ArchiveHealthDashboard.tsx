import { Loader2, Wrench } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useTaskProgress } from "../hooks/useTaskProgress";
import * as ipc from "../types/ipc";
import type {
  PeriodicVerificationStatus,
  ShelfArchiveRecord,
  ShelfHealthReport,
  ShelfRepairReport,
  VolumeDiscoveryReport,
} from "../types/ipc";
import { formatLocaleDateTime } from "../utils/i18nFormat";
import { formatTaskProgressText, MiniProgressBar } from "./MiniProgressBar";

type Check<T> = { ok: true; value: T } | { ok: false; error: string };
type ArchiveHealthState =
  | "unavailable"
  | "missing_volumes"
  | "repairable"
  | "unrepairable"
  | "verification_failed"
  | "healthy"
  | "verified_no_parity"
  | "unverified";

type HealthFilter = "all" | "attention" | "unverified" | "healthy";

type ResultRow = {
  archive: ShelfArchiveRecord;
  history: Check<string | null>;
  volumes: Check<VolumeDiscoveryReport>;
  parity?: { result: Check<ShelfHealthReport>; checkedAt: string };
  verificationError?: string;
  repair?: { result: Check<ShelfRepairReport>; repairedAt: string };
};

async function check<T>(run: () => Promise<T>): Promise<Check<T>> {
  try {
    return { ok: true, value: await run() };
  } catch (error) {
    return { ok: false, error: String(error) };
  }
}

function rowKeyFor(archive: ShelfArchiveRecord): string {
  return `${archive.archiveId}\0${archive.archivePath}`;
}

function deriveArchiveHealthState(row: ResultRow): ArchiveHealthState {
  if (!row.volumes.ok) return "unavailable";
  if (row.volumes.value.notDiscovered.length > 0) return "missing_volumes";
  if (row.parity?.result.ok) {
    if (row.parity.result.value.status === "damaged_repairable") return "repairable";
    if (row.parity.result.value.status === "damaged_unrepairable") return "unrepairable";
  }
  if (row.verificationError) return "verification_failed";
  if (row.history.ok && row.history.value != null) {
    if (row.parity?.result.ok && row.parity.result.value.status === "healthy") {
      return "healthy";
    }
    return "verified_no_parity";
  }
  return "unverified";
}

function healthBadgeStyle(state: ArchiveHealthState): string {
  switch (state) {
    case "healthy":
      return "border-emerald-400/40 bg-emerald-500/10 text-emerald-200";
    case "verified_no_parity":
      return "border-cyan-400/40 bg-cyan-500/10 text-cyan-200";
    case "repairable":
    case "missing_volumes":
      return "border-amber-400/40 bg-amber-500/10 text-amber-200";
    case "unrepairable":
    case "verification_failed":
      return "border-rose-400/40 bg-rose-500/10 text-rose-200";
    case "unavailable":
    case "unverified":
      return "border-zinc-500/40 bg-zinc-500/10 text-zinc-300";
  }
}

export function ArchiveHealthDashboard({
  archives,
  onInspect,
}: {
  archives: ShelfArchiveRecord[];
  onInspect: (path: string) => void;
}) {
  const { t, i18n } = useTranslation();
  const [rows, setRows] = useState<ResultRow[]>([]);
  const [running, setRunning] = useState(false);
  const [scanCheckedCount, setScanCheckedCount] = useState(0);
  const [verifyingBusy, setVerifyingBusy] = useState<string | null>(null);
  const [parityBusy, setParityBusy] = useState<string | null>(null);
  const [repairBusy, setRepairBusy] = useState<string | null>(null);
  const [confirmRepairKey, setConfirmRepairKey] = useState<string | null>(null);
  const [filter, setFilter] = useState<HealthFilter>("all");
  const [periodicStatus, setPeriodicStatus] = useState<PeriodicVerificationStatus | null>(null);
  const generation = useRef(0);

  const verifyProgress = useTaskProgress("verify_archive", verifyingBusy !== null);
  const parityProgress = useTaskProgress("scan_health", parityBusy !== null);
  const repairProgress = useTaskProgress("repair_volume", repairBusy !== null);

  useEffect(() => {
    generation.current += 1;
    setRows([]);
    setRunning(false);
    setScanCheckedCount(0);
    setVerifyingBusy(null);
    setParityBusy(null);
    setRepairBusy(null);
    setConfirmRepairKey(null);
    setFilter("all");
    return () => {
      generation.current += 1;
    };
  }, [archives]);

  useEffect(() => {
    let active = true;
    const loader = (ipc as { getPeriodicVerificationStatus?: () => Promise<PeriodicVerificationStatus> })
      .getPeriodicVerificationStatus;
    if (typeof loader !== "function") return () => { active = false; };
    void loader()
      .then((status) => {
        if (active) setPeriodicStatus(status);
      })
      .catch(() => {
        // Non-fatal in overview strip
      });
    return () => {
      active = false;
    };
  }, [archives]);

  const anyBusy =
    running || verifyingBusy !== null || parityBusy !== null || repairBusy !== null;

  const summary = useMemo(() => {
    const counts = {
      healthy: 0,
      verifiedNoParity: 0,
      unverified: 0,
      unavailable: 0,
      missingVolumes: 0,
      repairable: 0,
      unrepairableOrFailed: 0,
    };
    for (const row of rows) {
      const state = deriveArchiveHealthState(row);
      if (state === "healthy") counts.healthy += 1;
      else if (state === "verified_no_parity") counts.verifiedNoParity += 1;
      else if (state === "unverified") counts.unverified += 1;
      else if (state === "unavailable") counts.unavailable += 1;
      else if (state === "missing_volumes") counts.missingVolumes += 1;
      else if (state === "repairable") counts.repairable += 1;
      else counts.unrepairableOrFailed += 1;
    }
    return counts;
  }, [rows]);

  const filteredRows = useMemo(() => {
    if (filter === "all") return rows;
    return rows.filter((row) => {
      const state = deriveArchiveHealthState(row);
      if (filter === "healthy") {
        return state === "healthy" || state === "verified_no_parity";
      }
      if (filter === "unverified") {
        return state === "unverified";
      }
      return (
        state === "unavailable" ||
        state === "missing_volumes" ||
        state === "repairable" ||
        state === "unrepairable" ||
        state === "verification_failed"
      );
    });
  }, [rows, filter]);

  async function scan() {
    const request = ++generation.current;
    setRows([]);
    setScanCheckedCount(0);
    setConfirmRepairKey(null);
    setRunning(true);
    let checked = 0;
    for (const archive of archives) {
      const history = await check(() =>
        ipc.lastArchiveVerification(archive.archivePath, archive.archiveId),
      );
      if (request !== generation.current) return;
      const volumes = await check(async () => {
        const report = await ipc.discoverSiblingVolumes(archive.archivePath);
        if (report.archiveId !== archive.archiveId) throw new Error(t("volumeDiscovery.changed"));
        return report;
      });
      if (request !== generation.current) return;
      checked += 1;
      setScanCheckedCount(checked);
      setRows((current) => [...current, { archive, history, volumes }]);
    }
    if (request === generation.current) setRunning(false);
  }

  async function verifyPayload(archive: ShelfArchiveRecord) {
    const request = generation.current;
    const key = rowKeyFor(archive);
    setVerifyingBusy(key);
    const result = await check(async () => {
      const report = await ipc.verifyArchive(archive.archivePath);
      if (report.archiveId !== archive.archiveId) throw new Error(t("volumeDiscovery.changed"));
      const refreshed = await ipc
        .lastArchiveVerification(archive.archivePath, archive.archiveId)
        .catch(() => null);
      return refreshed ?? new Date().toISOString();
    });
    if (request === generation.current) {
      setRows((current) =>
        current.map((row) => {
          if (rowKeyFor(row.archive) !== key) return row;
          if (result.ok) {
            return {
              ...row,
              history: { ok: true, value: result.value },
              verificationError: undefined,
            };
          }
          return {
            ...row,
            verificationError: result.error,
          };
        }),
      );
      setVerifyingBusy(null);
    }
  }

  async function checkParity(archive: ShelfArchiveRecord) {
    const request = generation.current;
    const key = rowKeyFor(archive);
    setParityBusy(key);
    setConfirmRepairKey(null);
    const result = await check(async () => {
      const report = await ipc.scanShelfHealth(archive.archivePath);
      const volumes = await ipc.discoverSiblingVolumes(archive.archivePath);
      if (volumes.archiveId !== archive.archiveId) throw new Error(t("volumeDiscovery.changed"));
      return report;
    });
    const parity = { result, checkedAt: new Date().toISOString() };
    if (request === generation.current) {
      setRows((current) =>
        current.map((row) => (rowKeyFor(row.archive) === key ? { ...row, parity } : row)),
      );
      setParityBusy(null);
    }
  }

  async function repairVolume(archive: ShelfArchiveRecord) {
    const request = generation.current;
    const key = rowKeyFor(archive);
    setRepairBusy(key);
    setConfirmRepairKey(null);

    const repairResult = await check(async () => {
      const volumes = await ipc.discoverSiblingVolumes(archive.archivePath);
      if (volumes.archiveId !== archive.archiveId) throw new Error(t("volumeDiscovery.changed"));
      return ipc.repairShelfVolume(archive.archivePath);
    });

    let postParity: { result: Check<ShelfHealthReport>; checkedAt: string } | undefined;
    if (repairResult.ok) {
      const rescan = await check(async () => {
        const report = await ipc.scanShelfHealth(archive.archivePath);
        const volumes = await ipc.discoverSiblingVolumes(archive.archivePath);
        if (volumes.archiveId !== archive.archiveId) throw new Error(t("volumeDiscovery.changed"));
        return report;
      });
      postParity = { result: rescan, checkedAt: new Date().toISOString() };
    }

    if (request === generation.current) {
      const repairedAt = new Date().toISOString();
      setRows((current) =>
        current.map((row) => {
          if (rowKeyFor(row.archive) !== key) return row;
          return {
            ...row,
            repair: { result: repairResult, repairedAt },
            parity: postParity ?? row.parity,
          };
        }),
      );
      setRepairBusy(null);
    }
  }

  return (
    <details className="rounded-md border border-white/10 bg-[color:var(--surface-panel)] p-3 text-xs text-zinc-300">
      <summary className="cursor-pointer font-semibold text-white">
        {t("archiveDashboard.title")}
      </summary>
      <div className="mt-3 space-y-3">
        <p>{t("archiveDashboard.hint")}</p>

        {periodicStatus && (periodicStatus.enabled || periodicStatus.lastRunAt != null) && (
          <p className="rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 text-[11px] text-zinc-400">
            {t("archiveDashboard.periodicSummaryLine", {
              state: t(
                periodicStatus.enabled
                  ? "periodicVerification.enabledBadge"
                  : "periodicVerification.disabledBadge",
              ),
              time:
                periodicStatus.lastRunAt != null
                  ? formatLocaleDateTime(
                      new Date(periodicStatus.lastRunAt * 1000).toISOString(),
                      i18n.language,
                    )
                  : t("periodicVerification.neverRun"),
            })}
          </p>
        )}

        <button
          type="button"
          disabled={anyBusy || archives.length === 0}
          onClick={() => void scan()}
          className="inline-flex items-center gap-1.5 rounded border border-white/20 px-2 py-1 disabled:opacity-50"
        >
          {running && <Loader2 className="h-3.5 w-3.5 animate-spin text-amber-400" aria-hidden="true" />}
          {t(running ? "archiveDashboard.scanning" : "archiveDashboard.scan")}
        </button>

        {running && (
          <div data-testid="dashboard-scan-progress" className="rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2">
            <MiniProgressBar
              label={t("archiveDashboard.scanning")}
              current={scanCheckedCount}
              total={archives.length}
              size="xs"
            />
          </div>
        )}

        {rows.length > 0 && (
          <div className="space-y-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2.5">
            <div data-testid="dashboard-health-summary" className="flex flex-wrap gap-2 text-[11px]">
              <span className="rounded-sm border border-emerald-400/30 bg-emerald-500/10 px-2 py-0.5 text-emerald-200">
                {t("archiveDashboard.summary.healthy", { count: summary.healthy })}
              </span>
              <span className="rounded-sm border border-cyan-400/30 bg-cyan-500/10 px-2 py-0.5 text-cyan-200">
                {t("archiveDashboard.summary.verifiedNoParity", { count: summary.verifiedNoParity })}
              </span>
              <span className="rounded-sm border border-zinc-500/40 bg-zinc-500/10 px-2 py-0.5 text-zinc-200">
                {t("archiveDashboard.summary.unverified", { count: summary.unverified })}
              </span>
              <span className="rounded-sm border border-zinc-500/40 bg-zinc-500/10 px-2 py-0.5 text-zinc-300">
                {t("archiveDashboard.summary.unavailable", { count: summary.unavailable })}
              </span>
              <span className="rounded-sm border border-amber-400/40 bg-amber-500/10 px-2 py-0.5 text-amber-200">
                {t("archiveDashboard.summary.missingVolumes", { count: summary.missingVolumes })}
              </span>
              <span className="rounded-sm border border-amber-400/40 bg-amber-500/10 px-2 py-0.5 text-amber-200">
                {t("archiveDashboard.summary.repairable", { count: summary.repairable })}
              </span>
              <span className="rounded-sm border border-rose-400/40 bg-rose-500/10 px-2 py-0.5 text-rose-200">
                {t("archiveDashboard.summary.unrepairableOrFailed", { count: summary.unrepairableOrFailed })}
              </span>
            </div>

            {summary.unverified > 0 && (
              <p className="text-[11px] text-zinc-400">{t("archiveDashboard.unverifiedNotHealthyNote")}</p>
            )}

            <div className="flex flex-wrap gap-1.5 text-[11px]">
              {(["all", "attention", "unverified", "healthy"] as HealthFilter[]).map((key) => (
                <button
                  key={key}
                  type="button"
                  onClick={() => setFilter(key)}
                  className={`rounded-sm border px-2 py-0.5 ${
                    filter === key
                      ? "border-amber-400 bg-amber-500/20 text-amber-200"
                      : "border-white/15 text-zinc-400 hover:text-white"
                  }`}
                >
                  {t(`archiveDashboard.filters.${key}`)}
                </button>
              ))}
            </div>
          </div>
        )}

        {filteredRows.map((row) => {
          const { archive, history, volumes, parity, verificationError, repair } = row;
          const key = rowKeyFor(archive);
          const isIso = archive.archivePath.toLowerCase().endsWith(".iso");
          const isVerifying = verifyingBusy === key;
          const isCheckingParity = parityBusy === key;
          const isRepairing = repairBusy === key;
          const healthState = deriveArchiveHealthState(row);
          const canRepair =
            volumes.ok &&
            !isIso &&
            parity?.result.ok &&
            parity.result.value.status === "damaged_repairable";

          return (
            <div key={`${archive.archiveId}:${archive.archivePath}`} className="space-y-1.5 border-t border-white/10 pt-2">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <p className="font-semibold text-white">{archive.title}</p>
                <span
                  data-testid="archive-health-badge"
                  className={`rounded-sm border px-2 py-0.5 text-[11px] font-semibold ${healthBadgeStyle(healthState)}`}
                >
                  {t(`archiveDashboard.badges.${healthState}`)}
                </span>
              </div>

              <button
                type="button"
                className="break-all text-left text-cyan-300 underline"
                onClick={() => onInspect(archive.archivePath)}
              >
                {archive.archivePath}
              </button>

              <p>
                {!history.ok
                  ? `${t("archiveDashboard.historyError")}: ${history.error}`
                  : history.value
                    ? t("verificationHistory.lastSuccess", {
                        time: formatLocaleDateTime(history.value, i18n.language),
                      })
                    : t("verificationHistory.none")}
              </p>

              {!volumes.ok ? (
                <p role="alert">
                  {t("archiveDashboard.volumesError")}: {volumes.error}
                </p>
              ) : (
                <>
                  <p>
                    {t("volumeDiscovery.summary", {
                      found: volumes.value.total - volumes.value.notDiscovered.length,
                      total: volumes.value.total,
                    })}
                  </p>
                  {volumes.value.notDiscovered.length > 0 && (
                    <p>
                      {t("volumeDiscovery.notDiscovered")}: {volumes.value.notDiscovered.join(", ")}
                    </p>
                  )}
                  {volumes.value.issues.map((issue) => (
                    <p role="alert" key={`${issue.index}:${issue.path}`}>
                      {t("volumeDiscovery.issue", { index: issue.index, path: issue.path })}:{" "}
                      {issue.message}
                    </p>
                  ))}
                </>
              )}

              {isIso && <p>{t("parityRequiresFolder")}</p>}

              <div className="flex flex-wrap gap-2 pt-1">
                <button
                  type="button"
                  disabled={anyBusy || !volumes.ok}
                  onClick={() => void verifyPayload(archive)}
                  className="inline-flex items-center gap-1.5 rounded border border-white/20 px-2 py-1 disabled:opacity-50"
                >
                  {isVerifying && (
                    <Loader2 className="h-3.5 w-3.5 animate-spin text-amber-400" aria-hidden="true" />
                  )}
                  {t(isVerifying ? "archiveDashboard.verifyingPayload" : "archiveDashboard.verifyPayload")}
                </button>

                <button
                  type="button"
                  disabled={anyBusy || !volumes.ok || isIso}
                  onClick={() => void checkParity(archive)}
                  className="inline-flex items-center gap-1.5 rounded border border-white/20 px-2 py-1 disabled:opacity-50"
                >
                  {isCheckingParity && (
                    <Loader2 className="h-3.5 w-3.5 animate-spin text-amber-400" aria-hidden="true" />
                  )}
                  {t(isCheckingParity ? "archiveDashboard.parityChecking" : "archiveDashboard.parityCheck")}
                </button>

                {canRepair && (
                  <button
                    type="button"
                    disabled={anyBusy}
                    onClick={() => setConfirmRepairKey(key)}
                    className="inline-flex items-center gap-1.5 rounded border border-amber-400/50 bg-amber-500/15 px-2 py-1 text-amber-200 disabled:opacity-50"
                  >
                    <Wrench className="h-3.5 w-3.5" aria-hidden="true" />
                    {t(isRepairing ? "archiveDashboard.repairingVolume" : "archiveDashboard.repairVolume")}
                  </button>
                )}
              </div>

              {confirmRepairKey === key && (
                <div className="space-y-2 rounded-sm border border-amber-400/40 bg-[color:var(--surface-base)] p-2.5">
                  <p className="text-amber-100">{t("archiveDashboard.repairConfirmPrompt")}</p>
                  <div className="flex flex-wrap gap-2">
                    <button
                      type="button"
                      disabled={anyBusy}
                      onClick={() => void repairVolume(archive)}
                      className="rounded-sm bg-amber-500 px-2.5 py-1 font-semibold text-black disabled:opacity-50"
                    >
                      {t("archiveDashboard.repairConfirmButton")}
                    </button>
                    <button
                      type="button"
                      disabled={anyBusy}
                      onClick={() => setConfirmRepairKey(null)}
                      className="rounded-sm border border-white/15 px-2.5 py-1 text-zinc-300"
                    >
                      {t("common.cancel")}
                    </button>
                  </div>
                </div>
              )}

              {isVerifying && (
                <div data-testid="dashboard-verify-progress" className="rounded-sm border border-cyan-500/35 bg-[color:var(--surface-base)] p-2.5">
                  <MiniProgressBar
                    {...formatTaskProgressText(
                      t,
                      verifyProgress,
                      t("progress.actions.verifyingArchive"),
                    )}
                    formatAsBytes={true}
                    size="sm"
                  />
                </div>
              )}

              {isCheckingParity && (
                <div data-testid="dashboard-parity-progress" className="rounded-sm border border-amber-500/35 bg-[color:var(--surface-base)] p-2.5">
                  <MiniProgressBar
                    {...formatTaskProgressText(
                      t,
                      parityProgress,
                      t("progress.actions.scanningHealth"),
                    )}
                    formatAsBytes={true}
                    size="sm"
                  />
                </div>
              )}

              {isRepairing && (
                <div data-testid="dashboard-repair-progress" className="rounded-sm border border-amber-500/35 bg-[color:var(--surface-base)] p-2.5">
                  <MiniProgressBar
                    {...formatTaskProgressText(
                      t,
                      repairProgress,
                      t("progress.actions.repairingVolume"),
                    )}
                    formatAsBytes={true}
                    size="sm"
                  />
                </div>
              )}

              {verificationError && (
                <p role="alert" className="text-rose-300">
                  {t("archiveDashboard.verifyError")}: {verificationError}
                </p>
              )}

              {repair &&
                (!repair.result.ok ? (
                  <p role="alert" className="text-rose-300">
                    {t("archiveDashboard.repairError")}: {repair.result.error}
                  </p>
                ) : (
                  <p className="text-emerald-200">
                    {t("archiveDashboard.repairSucceeded", {
                      data: repair.result.value.repairedDataShards,
                      parity: repair.result.value.repairedParityShards,
                    })}{" "}
                    · {formatLocaleDateTime(repair.repairedAt, i18n.language)}
                  </p>
                ))}

              {parity &&
                (!parity.result.ok ? (
                  <p role="alert">
                    {t("archiveDashboard.parityError")}: {parity.result.error}
                  </p>
                ) : (
                  <p>
                    {t(`archiveDashboard.${parity.result.value.status}`)} ·{" "}
                    {formatLocaleDateTime(parity.checkedAt, i18n.language)}
                  </p>
                ))}
            </div>
          );
        })}
      </div>
    </details>
  );
}
