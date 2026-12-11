import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { getOfflinePlayAttestation, setOfflinePlayAttestation } from "../types/ipc";
import { formatLocaleDateTime } from "../utils/i18nFormat";
import type { OfflineReportUiState } from "../utils/recoverability";

export function OfflinePlayReport({
  path,
  archiveId,
  disabled,
  onStatusChange,
}: {
  path: string;
  archiveId: string;
  disabled: boolean;
  onStatusChange?: (status: OfflineReportUiState) => void;
}) {
  const { t, i18n } = useTranslation();
  const [reportedAt, setReportedAt] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [loaded, setLoaded] = useState(false);
  const [confirmed, setConfirmed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const generation = useRef(0);
  const onStatusChangeRef = useRef(onStatusChange);
  onStatusChangeRef.current = onStatusChange;

  useEffect(() => {
    const request = ++generation.current;
    setLoading(true);
    setLoaded(false);
    setConfirmed(false);
    setError(null);
    onStatusChangeRef.current?.({ state: "loading" });
    void getOfflinePlayAttestation(path, archiveId).then(
      (value) => {
        if (request === generation.current) {
          setReportedAt(value);
          setLoaded(true);
          setLoading(false);
          onStatusChangeRef.current?.({ state: "loaded", reportedAt: value });
        }
      },
      (reason: unknown) => {
        if (request === generation.current) {
          const message = String(reason);
          setError(message);
          setLoading(false);
          onStatusChangeRef.current?.({ state: "error", message });
        }
      },
    );
    return () => { generation.current += 1; };
  }, [path, archiveId]);

  async function update(reported: boolean) {
    const request = ++generation.current;
    setBusy(true);
    setError(null);
    try {
      const value = await setOfflinePlayAttestation(path, archiveId, reported);
      if (reported !== (value !== null)) throw new Error(t("offlineReport.changed"));
      if (request === generation.current) {
        setReportedAt(value);
        setConfirmed(false);
        onStatusChangeRef.current?.({ state: "loaded", reportedAt: value });
      }
    } catch (reason) {
      if (request === generation.current) {
        const message = String(reason);
        setError(message);
        onStatusChangeRef.current?.({ state: "error", message });
      }
    } finally {
      if (request === generation.current) setBusy(false);
    }
  }

  return <div className="space-y-2 border-t border-white/10 pt-2">
    <p>{t("offlineReport.hint")}</p>
    {loading && <p>{t("offlineReport.loading")}</p>}
    {reportedAt && <p>{t("offlineReport.reported", { time: formatLocaleDateTime(reportedAt, i18n.language) })}</p>}
    {error && <p role="alert">{t("offlineReport.error")}: {error}</p>}
    <label className="flex items-start gap-2">
      <input type="checkbox" checked={confirmed} disabled={disabled || !loaded || loading || busy} onChange={(event) => setConfirmed(event.target.checked)} />
      <span>{t("offlineReport.confirm")}</span>
    </label>
    <div className="flex flex-wrap gap-2">
      <button type="button" disabled={disabled || !loaded || loading || busy || !confirmed} onClick={() => void update(true)}
        className="rounded border border-white/20 px-2 py-1 disabled:opacity-50">{t("offlineReport.save")}</button>
      {reportedAt && <button type="button" disabled={disabled || loading || busy} onClick={() => void update(false)}
        className="rounded border border-white/20 px-2 py-1 disabled:opacity-50">{t("offlineReport.clear")}</button>}
    </div>
  </div>;
}
