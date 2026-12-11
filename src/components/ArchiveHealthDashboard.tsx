import { Loader2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useTaskProgress } from "../hooks/useTaskProgress";
import { discoverSiblingVolumes, lastArchiveVerification, scanShelfHealth, type ShelfArchiveRecord, type ShelfHealthReport, type VolumeDiscoveryReport } from "../types/ipc";
import { formatLocaleDateTime } from "../utils/i18nFormat";
import { formatTaskProgressText, MiniProgressBar } from "./MiniProgressBar";

type Check<T> = { ok: true; value: T } | { ok: false; error: string };
type ResultRow = {
  archive: ShelfArchiveRecord;
  history: Check<string | null>;
  volumes: Check<VolumeDiscoveryReport>;
  parity?: { result: Check<ShelfHealthReport>; checkedAt: string };
};

async function check<T>(run: () => Promise<T>): Promise<Check<T>> {
  try { return { ok: true, value: await run() }; }
  catch (error) { return { ok: false, error: String(error) }; }
}

export function ArchiveHealthDashboard({ archives, onInspect }: {
  archives: ShelfArchiveRecord[];
  onInspect: (path: string) => void;
}) {
  const { t, i18n } = useTranslation();
  const [rows, setRows] = useState<ResultRow[]>([]);
  const [running, setRunning] = useState(false);
  const [scanCheckedCount, setScanCheckedCount] = useState(0);
  const [parityBusy, setParityBusy] = useState<string | null>(null);
  const generation = useRef(0);
  const parityProgress = useTaskProgress("scan_health", parityBusy !== null);

  useEffect(() => {
    generation.current += 1;
    setRows([]);
    setRunning(false);
    setScanCheckedCount(0);
    setParityBusy(null);
    return () => { generation.current += 1; };
  }, [archives]);

  async function scan() {
    const request = ++generation.current;
    setRows([]);
    setScanCheckedCount(0);
    setRunning(true);
    let checked = 0;
    for (const archive of archives) {
      const history = await check(() => lastArchiveVerification(archive.archivePath, archive.archiveId));
      if (request !== generation.current) return;
      const volumes = await check(async () => {
        const report = await discoverSiblingVolumes(archive.archivePath);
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

  async function checkParity(archive: ShelfArchiveRecord) {
    const request = generation.current;
    const key = `${archive.archiveId}\0${archive.archivePath}`;
    setParityBusy(key);
    const result = await check(async () => {
      const report = await scanShelfHealth(archive.archivePath);
      const volumes = await discoverSiblingVolumes(archive.archivePath);
      if (volumes.archiveId !== archive.archiveId) throw new Error(t("volumeDiscovery.changed"));
      return report;
    });
    const parity = { result, checkedAt: new Date().toISOString() };
    if (request === generation.current) {
      setRows((current) => current.map((row) =>
        row.archive.archiveId === archive.archiveId && row.archive.archivePath === archive.archivePath ? { ...row, parity } : row));
      setParityBusy(null);
    }
  }

  return <details className="rounded-md border border-white/10 bg-[#111318] p-3 text-xs text-zinc-300">
    <summary className="cursor-pointer font-semibold text-white">{t("archiveDashboard.title")}</summary>
    <div className="mt-3 space-y-3">
      <p>{t("archiveDashboard.hint")}</p>
      <button type="button" disabled={running || parityBusy !== null || archives.length === 0} onClick={() => void scan()}
        className="inline-flex items-center gap-1.5 rounded border border-white/20 px-2 py-1 disabled:opacity-50">
        {running && <Loader2 className="h-3.5 w-3.5 animate-spin text-amber-400" aria-hidden="true" />}
        {t(running ? "archiveDashboard.scanning" : "archiveDashboard.scan")}
      </button>
      {running && (
        <div data-testid="dashboard-scan-progress" className="rounded-sm border border-white/10 bg-[#090A0D] p-2">
          <MiniProgressBar
            label={t("archiveDashboard.scanning")}
            current={scanCheckedCount}
            total={archives.length}
            size="xs"
          />
        </div>
      )}
      {rows.map(({ archive, history, volumes, parity }) => {
        const rowKey = `${archive.archiveId}\0${archive.archivePath}`;
        const isCheckingParity = parityBusy === rowKey;
        return <div key={`${archive.archiveId}:${archive.archivePath}`} className="space-y-1 border-t border-white/10 pt-2">
          <p className="font-semibold">{archive.title}</p>
          <button type="button" className="break-all text-left text-cyan-300 underline" onClick={() => onInspect(archive.archivePath)}>{archive.archivePath}</button>
          <p>{!history.ok ? `${t("archiveDashboard.historyError")}: ${history.error}` : history.value
            ? t("verificationHistory.lastSuccess", { time: formatLocaleDateTime(history.value, i18n.language) })
            : t("verificationHistory.none")}</p>
          {!volumes.ok ? <p role="alert">{t("archiveDashboard.volumesError")}: {volumes.error}</p> : <>
            <p>{t("volumeDiscovery.summary", { found: volumes.value.total - volumes.value.notDiscovered.length, total: volumes.value.total })}</p>
            {volumes.value.notDiscovered.length > 0 && <p>{t("volumeDiscovery.notDiscovered")}: {volumes.value.notDiscovered.join(", ")}</p>}
            {volumes.value.issues.map((issue) => <p role="alert" key={`${issue.index}:${issue.path}`}>{t("volumeDiscovery.issue", { index: issue.index, path: issue.path })}: {issue.message}</p>)}
          </>}
          {archive.archivePath.toLowerCase().endsWith(".iso") && <p>{t("parityRequiresFolder")}</p>}
          <button type="button" disabled={running || parityBusy !== null || !volumes.ok || archive.archivePath.toLowerCase().endsWith(".iso")} onClick={() => void checkParity(archive)}
            className="inline-flex items-center gap-1.5 rounded border border-white/20 px-2 py-1 disabled:opacity-50">
            {isCheckingParity && <Loader2 className="h-3.5 w-3.5 animate-spin text-amber-400" aria-hidden="true" />}
            {t(isCheckingParity ? "archiveDashboard.parityChecking" : "archiveDashboard.parityCheck")}
          </button>
          {isCheckingParity && (
            <div data-testid="dashboard-parity-progress" className="rounded-sm border border-amber-500/35 bg-[#090A0D] p-2.5">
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
          {parity && (!parity.result.ok ? <p role="alert">{t("archiveDashboard.parityError")}: {parity.result.error}</p>
            : <p>{t(`archiveDashboard.${parity.result.value.status}`)} · {formatLocaleDateTime(parity.checkedAt, i18n.language)}</p>)}
        </div>;
      })}
    </div>
  </details>;
}
