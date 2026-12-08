import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { discoverSiblingVolumes, lastArchiveVerification, scanShelfHealth, type ShelfArchiveRecord, type ShelfHealthReport, type VolumeDiscoveryReport } from "../types/ipc";
import { formatLocaleDateTime } from "../utils/i18nFormat";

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
  const [parityBusy, setParityBusy] = useState<string | null>(null);
  const generation = useRef(0);

  useEffect(() => {
    generation.current += 1;
    setRows([]);
    setRunning(false);
    setParityBusy(null);
    return () => { generation.current += 1; };
  }, [archives]);

  async function scan() {
    const request = ++generation.current;
    setRows([]);
    setRunning(true);
    for (const archive of archives) {
      const history = await check(() => lastArchiveVerification(archive.archivePath, archive.archiveId));
      if (request !== generation.current) return;
      const volumes = await check(async () => {
        const report = await discoverSiblingVolumes(archive.archivePath);
        if (report.archiveId !== archive.archiveId) throw new Error(t("volumeDiscovery.changed"));
        return report;
      });
      if (request !== generation.current) return;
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
        className="rounded border border-white/20 px-2 py-1 disabled:opacity-50">{t(running ? "archiveDashboard.scanning" : "archiveDashboard.scan")}</button>
      {rows.map(({ archive, history, volumes, parity }) => <div key={`${archive.archiveId}:${archive.archivePath}`} className="space-y-1 border-t border-white/10 pt-2">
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
          className="rounded border border-white/20 px-2 py-1 disabled:opacity-50">{t(parityBusy === `${archive.archiveId}\0${archive.archivePath}` ? "archiveDashboard.parityChecking" : "archiveDashboard.parityCheck")}</button>
        {parity && (!parity.result.ok ? <p role="alert">{t("archiveDashboard.parityError")}: {parity.result.error}</p>
          : <p>{t(`archiveDashboard.${parity.result.value.status}`)} · {formatLocaleDateTime(parity.checkedAt, i18n.language)}</p>)}
      </div>)}
    </div>
  </details>;
}
