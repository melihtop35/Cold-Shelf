import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  acknowledgeRestoreOperation,
  IPC_EVENTS,
  listRestoreOperations,
  resumeRestoreOperation,
  rollbackRestoreOperation,
  subscribeEvent,
  type RestoreOperation,
  type RestoreRecoveryOutcome,
} from "../types/ipc";
import { formatLocaleDateTime } from "../utils/i18nFormat";
import { useTaskProgress } from "../hooks/useTaskProgress";
import { formatTaskProgressText, MiniProgressBar } from "./MiniProgressBar";

export function RestoreOperations() {
  const { t, i18n } = useTranslation();
  const [operations, setOperations] = useState<RestoreOperation[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [outcome, setOutcome] = useState<RestoreRecoveryOutcome | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const recoveryProgress = useTaskProgress("restore_recovery_action", busy !== null);
  const generation = useRef(0);

  async function refreshList(activeFlag = true) {
    const request = ++generation.current;
    try {
      const result = await listRestoreOperations();
      if (activeFlag && generation.current === request) {
        setOperations(result);
        setError(null);
      }
    } catch (reason) {
      if (activeFlag && generation.current === request) setError(String(reason));
    }
  }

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
      generation.current += 1;
      stop?.();
    };
  }, []);

  async function acknowledge(id: string) {
    setBusy(id);
    setError(null);
    setOutcome(null);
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

  async function handleRollback(id: string) {
    setBusy(id);
    setError(null);
    setOutcome(null);
    try {
      const res = await rollbackRestoreOperation(id);
      setOutcome(res);
      await refreshList(true);
    } catch (reason) {
      setError(String(reason));
      try {
        const result = await listRestoreOperations();
        setOperations(result);
      } catch {
        // Keep existing recovery error primary
      }
    } finally {
      setBusy(null);
    }
  }

  async function handleResume(id: string) {
    setBusy(id);
    setError(null);
    setOutcome(null);
    try {
      const res = await resumeRestoreOperation(id);
      setOutcome(res);
      await refreshList(true);
    } catch (reason) {
      setError(String(reason));
      try {
        const result = await listRestoreOperations();
        setOperations(result);
      } catch {
        // Keep existing recovery error primary
      }
    } finally {
      setBusy(null);
    }
  }

  if (!error && !outcome && operations.length === 0) return null;

  const secondaryBtnClass =
    "inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-amber-400/45 bg-amber-500/15 px-3 py-1.5 text-xs font-semibold text-amber-100 shadow-xs transition-all duration-150 enabled:hover:border-amber-300 enabled:hover:bg-amber-500/30 enabled:hover:text-white enabled:active:translate-y-px disabled:cursor-not-allowed disabled:opacity-45";

  const primaryBtnClass =
    "inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-emerald-400/50 bg-emerald-500/20 px-3 py-1.5 text-xs font-semibold text-emerald-100 shadow-xs transition-all duration-150 enabled:hover:border-emerald-300 enabled:hover:bg-emerald-500/35 enabled:hover:text-white enabled:active:translate-y-px disabled:cursor-not-allowed disabled:opacity-45";

  return (
    <section className="space-y-2 rounded-sm border border-amber-400/40 bg-amber-500/[0.06] p-3 text-xs text-amber-100">
      <h3 className="font-semibold">{t("restoreOperations.title")}</h3>
      <p>{t("restoreOperations.hint")}</p>

      {outcome && (
        <div
          role="status"
          className="rounded-sm border border-emerald-400/45 bg-emerald-500/15 p-2 text-emerald-100"
        >
          <p className="font-semibold">
            {outcome.action === "rollback"
              ? t("restoreOperations.rollbackSuccess", {
                  restored: outcome.restoredOriginalFiles,
                  removed: outcome.removedNewFiles,
                })
              : t("restoreOperations.resumeSuccess", {
                  installed: outcome.installedFiles,
                })}
          </p>
          <p className="break-all font-mono text-[11px] text-emerald-200/90">
            {outcome.destination}
          </p>
        </div>
      )}

      {error && (
        <p
          role="alert"
          className="rounded-sm border border-rose-500/45 bg-rose-500/15 p-2 text-rose-200"
        >
          {t("restoreOperations.error")}: {error}
        </p>
      )}

      {operations.map((operation) => (
        <div
          key={operation.id}
          className="space-y-1.5 border-t border-amber-400/20 pt-2"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p className="font-medium">
              {t(
                operation.active
                  ? "restoreOperations.active"
                  : "restoreOperations.unresolved",
                {
                  kind: t(`restoreOperations.${operation.kind}`),
                  time: formatLocaleDateTime(operation.startedAt, i18n.language),
                },
              )}
            </p>
            <span className="rounded-sm border border-amber-400/35 bg-[color:var(--surface-base)]/70 px-1.5 py-0.5 font-mono text-[10px] text-amber-200">
              {t("restoreOperations.stageLabel", {
                stage: t(`restoreOperations.stages.${operation.stage}`, {
                  defaultValue: operation.stage,
                }),
              })}
            </span>
          </div>

          <p className="break-all">
            {t("restoreOperations.source")}: {operation.source}
          </p>
          <p className="break-all">
            {t("restoreOperations.target")}: {operation.target}
          </p>

          {(operation.totalFiles > 0 || operation.backedUpFiles > 0) && (
            <p className="font-mono text-[11px] text-amber-200/85">
              {t("restoreOperations.progressCounts", {
                installed: operation.installedFiles,
                total: operation.totalFiles,
                backedUp: operation.backedUpFiles,
              })}
            </p>
          )}

          {operation.safetyDir && (
            <p className="break-all font-mono text-[11px] text-zinc-300">
              {t("saveProtection.safety")}: {operation.safetyDir}
            </p>
          )}

          {operation.lastError && (
            <p className="break-words font-mono text-[11px] text-rose-200">
              {t("restoreOperations.lastError")}: {operation.lastError}
            </p>
          )}

          {!operation.active && !operation.recoverySupported && operation.unsupportedReason && (
            <p className="text-[11px] text-amber-200/90">
              {t("restoreOperations.unsupportedRecovery", {
                reason: operation.unsupportedReason,
              })}
            </p>
          )}

          {!operation.active && (
            <div className="space-y-1.5 pt-1">
              {!operation.canRollback && operation.rollbackReason && (
                <p className="text-[11px] text-zinc-300">
                  {t("restoreOperations.rollbackUnavailable", {
                    reason: operation.rollbackReason,
                  })}
                </p>
              )}
              {!operation.canResume && operation.resumeReason && (
                <p className="text-[11px] text-zinc-300">
                  {t("restoreOperations.resumeUnavailable", {
                    reason: operation.resumeReason,
                  })}
                </p>
              )}
              <div className="flex flex-wrap gap-2">
                {operation.canRollback && (
                  <button
                    type="button"
                    disabled={busy !== null}
                    onClick={() => void handleRollback(operation.id)}
                    className={primaryBtnClass}
                  >
                    {busy === operation.id
                      ? t("restoreOperations.working")
                      : t("restoreOperations.rollbackButton")}
                  </button>
                )}
                {operation.canResume && (
                  <button
                    type="button"
                    disabled={busy !== null}
                    onClick={() => void handleResume(operation.id)}
                    className={primaryBtnClass}
                  >
                    {busy === operation.id
                      ? t("restoreOperations.working")
                      : t("restoreOperations.resumeButton")}
                  </button>
                )}
                <button
                  type="button"
                  disabled={busy !== null}
                  onClick={() => void acknowledge(operation.id)}
                  className={secondaryBtnClass}
                >
                  {t("restoreOperations.acknowledge")}
                </button>
              </div>
              {busy === operation.id && (
                <MiniProgressBar
                  {...formatTaskProgressText(t, recoveryProgress, t("restoreOperations.working"))}
                  size="xs"
                />
              )}
            </div>
          )}
        </div>
      ))}
    </section>
  );
}
