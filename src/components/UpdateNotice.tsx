import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Update } from "@tauri-apps/plugin-updater";
import { isTauriRuntime } from "../types/ipc";

type InstallationKind = "windows" | "appimage" | "deb" | "unsupported";

function stableVersionParts(version: string): [number, number, number] | null {
  const match = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:\+[0-9A-Za-z.-]+)?$/.exec(version);
  if (!match) return null;
  const parts = match.slice(1, 4).map(Number);
  if (parts.some((part) => !Number.isSafeInteger(part))) return null;
  return parts as [number, number, number];
}

function isNewerVersion(candidate: string, current: string): boolean {
  const candidateParts = stableVersionParts(candidate);
  const currentParts = stableVersionParts(current);
  if (!candidateParts || !currentParts) return false;
  for (let index = 0; index < candidateParts.length; index += 1) {
    if (candidateParts[index] !== currentParts[index]) {
      return candidateParts[index] > currentParts[index];
    }
  }
  return false;
}

export function UpdateNotice() {
  const { t } = useTranslation();
  const [update, setUpdate] = useState<Update | null>(null);
  const [availableVersion, setAvailableVersion] = useState<string | null>(null);
  const [installationKind, setInstallationKind] = useState<InstallationKind | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [installing, setInstalling] = useState(false);
  const [installed, setInstalled] = useState(false);
  const updateRef = useRef<Update | null>(null);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    async function checkForUpdate() {
      try {
        const kind = await invoke<InstallationKind>("update_installation_kind");
        if (kind !== "windows" && kind !== "appimage" && kind !== "deb" && kind !== "unsupported") {
          throw new Error("Unknown installation type");
        }
        if (disposed) return;
        setInstallationKind(kind);
        if (kind === "unsupported") return;

        if (kind === "deb") {
          const latestVersion = await invoke<string>("latest_deb_update_version");
          if (!stableVersionParts(latestVersion)) {
            throw new Error("The stable update manifest has an invalid version");
          }
          const { getVersion } = await import("@tauri-apps/api/app");
          const currentVersion = await getVersion();
          if (isNewerVersion(latestVersion, currentVersion) && !disposed) {
            setAvailableVersion(latestVersion);
          }
          return;
        }

        const { check } = await import("@tauri-apps/plugin-updater");
        const available = await check({ timeout: 15000 });
        if (!available) return;
        if (disposed || !stableVersionParts(available.version)) {
          await available.close();
          return;
        }
        updateRef.current = available;
        setAvailableVersion(available.version);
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
    if (!availableVersion || !installationKind || installing) return;
    setInstalling(true);
    setError(null);
    try {
      if (installationKind === "deb") {
        await invoke<void>("install_deb_apt_update");
      } else {
        if (!update) return;
        await update.downloadAndInstall();
      }
      setInstalled(true);
      const { relaunch } = await import("@tauri-apps/plugin-process");
      await relaunch();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setInstalling(false);
    }
  }

  if (!availableVersion && !error) return null;
  return (
    <section role={error ? "alert" : "status"} className="rounded-md border border-amber-500/40 bg-amber-500/10 px-4 py-3 text-sm text-amber-100">
      {availableVersion && !installed && (
        <>
          <p>{t("updates.available", { version: availableVersion })}</p>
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
