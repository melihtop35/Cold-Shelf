import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Update } from "@tauri-apps/plugin-updater";
import { isTauriRuntime } from "../types/ipc";

export function UpdateNotice() {
  const { t } = useTranslation();
  const [update, setUpdate] = useState<Update | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [installing, setInstalling] = useState(false);
  const [installed, setInstalled] = useState(false);
  const updateRef = useRef<Update | null>(null);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    async function checkForUpdate() {
      try {
        const kind = await invoke<string>("update_installation_kind");
        if (kind === "unsupported") return;
        if (kind !== "windows" && kind !== "appimage") throw new Error("Unknown installation type");
        const { check } = await import("@tauri-apps/plugin-updater");
        const available = await check({ timeout: 15000 });
        if (!available) return;
        if (disposed || !/^\d+\.\d+\.\d+(?:\+[0-9A-Za-z.-]+)?$/.test(available.version)) {
          await available.close();
          return;
        }
        updateRef.current = available;
        setUpdate(available);
      } catch (err) {
        if (!disposed) setError(err instanceof Error ? err.message : String(err));
      }
    }
    void checkForUpdate();
    return () => {
      disposed = true;
      const current = updateRef.current;
      updateRef.current = null;
      if (current) void current.close().catch((err: unknown) => console.error("Update cleanup failed", err));
    };
  }, []);

  async function installUpdate() {
    if (!update || installing) return;
    setInstalling(true);
    setError(null);
    try {
      await update.downloadAndInstall();
      setInstalled(true);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setInstalling(false);
    }
  }

  if (!update && !error) return null;
  return (
    <section role={error ? "alert" : "status"} className="rounded-md border border-amber-500/40 bg-amber-500/10 px-4 py-3 text-sm text-amber-100">
      {update && !installed && (
        <>
          <p>{t("updates.available", { version: update.version })}</p>
          <p className="mt-1 text-xs">{t("updates.finishWork")}</p>
          <button type="button" disabled={installing} onClick={() => void installUpdate()} className="mt-2 rounded-sm bg-amber-500 px-3 py-1.5 text-xs font-bold text-zinc-950 disabled:opacity-50">
            {installing ? t("updates.installing") : t("updates.install")}
          </button>
        </>
      )}
      {installed && <p>{t("updates.restart")}</p>}
      {error && <p>{t("updates.error", { error })}</p>}
    </section>
  );
}
