import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { acknowledgeRestoreOperation, IPC_EVENTS, listRestoreOperations, subscribeEvent, type RestoreOperation } from "../types/ipc";
import { formatLocaleDateTime } from "../utils/i18nFormat";

export function RestoreOperations() {
  const { t, i18n } = useTranslation();
  const [operations, setOperations] = useState<RestoreOperation[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const generation = useRef(0);

  useEffect(() => {
    let active = true;
    let stop: (() => void) | undefined;
    async function refresh() {
      const request = ++generation.current;
      try {
        const result = await listRestoreOperations();
        if (active && generation.current === request) {
          setOperations(result);
          setError(null);
        }
      } catch (reason) {
        if (active && generation.current === request) setError(String(reason));
      }
    }
    void subscribeEvent(IPC_EVENTS.RESTORE_OPERATIONS_CHANGED, () => void refresh())
      .then((unlisten) => { if (active) { stop = unlisten; void refresh(); } else unlisten(); })
      .catch((reason: unknown) => { if (active) setError(String(reason)); });
    return () => { active = false; generation.current += 1; stop?.(); };
  }, []);

  async function acknowledge(id: string) {
    setBusy(id);
    setError(null);
    try {
      await acknowledgeRestoreOperation(id);
      const request = ++generation.current;
      setOperations((current) => current.filter((operation) => operation.id !== id));
      const result = await listRestoreOperations();
      if (request === generation.current) setOperations(result);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(null);
    }
  }

  if (!error && operations.length === 0) return null;
  return <section className="space-y-2 rounded-sm border border-amber-400/40 p-3 text-xs text-amber-100">
    <h3 className="font-semibold">{t("restoreOperations.title")}</h3>
    <p>{t("restoreOperations.hint")}</p>
    {error && <p role="alert">{t("restoreOperations.error")}: {error}</p>}
    {operations.map((operation) => <div key={operation.id} className="space-y-1 border-t border-amber-400/20 pt-2">
      <p>{t(operation.active ? "restoreOperations.active" : "restoreOperations.unresolved", {
        kind: t(`restoreOperations.${operation.kind}`),
        time: formatLocaleDateTime(operation.startedAt, i18n.language),
      })}</p>
      <p className="break-all">{t("restoreOperations.source")}: {operation.source}</p>
      <p className="break-all">{t("restoreOperations.target")}: {operation.target}</p>
      {!operation.active && <button type="button" disabled={busy !== null} onClick={() => void acknowledge(operation.id)}
        className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-amber-400/45 bg-amber-500/15 px-3 py-1.5 text-xs font-semibold text-amber-100 shadow-xs transition-all duration-150 enabled:hover:border-amber-300 enabled:hover:bg-amber-500/30 enabled:hover:text-white enabled:active:translate-y-px disabled:cursor-not-allowed disabled:opacity-45">{t("restoreOperations.acknowledge")}</button>}
    </div>)}
  </section>;
}
