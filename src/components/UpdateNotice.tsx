import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Update } from "@tauri-apps/plugin-updater";
import {
  isTauriRuntime,
  openExternalUrl,
  type BetaUpdateCandidate,
} from "../types/ipc";
import {
  compareSemVer,
  isNewerVersion,
  isStableVersion,
  UPDATE_CHECK_REQUEST_EVENT,
  type InstallationKind,
} from "../utils/updates";

interface UpdateNoticeProps {
  includeBetaUpdates?: boolean;
}

export function UpdateNotice({ includeBetaUpdates = false }: UpdateNoticeProps) {
  const { t } = useTranslation();
  const [update, setUpdate] = useState<Update | null>(null);
  const [betaCandidate, setBetaCandidate] = useState<BetaUpdateCandidate | null>(null);
  const [availableVersion, setAvailableVersion] = useState<string | null>(null);
  const [installationKind, setInstallationKind] = useState<InstallationKind | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [installing, setInstalling] = useState(false);
  const [installed, setInstalled] = useState(false);
  const [checking, setChecking] = useState(false);
  const [upToDate, setUpToDate] = useState(false);
  const updateRef = useRef<Update | null>(null);
  const checkingRef = useRef(false);
  const installingRef = useRef(false);
  const manualCheckRequestedRef = useRef(false);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;

    async function checkForUpdate(manual = false) {
      if (installingRef.current) return;
      if (checkingRef.current) {
        if (manual) manualCheckRequestedRef.current = true;
        return;
      }
      checkingRef.current = true;
      if (manual) {
        setChecking(true);
        setError(null);
        setUpToDate(false);
      }
      try {
        const kind = await invoke<InstallationKind>("update_installation_kind");
        if (
          kind !== "windows" &&
          kind !== "appimage" &&
          kind !== "deb" &&
          kind !== "unsupported"
        ) {
          throw new Error("Unknown installation type");
        }
        if (disposed) return;
        setInstallationKind(kind);
        if (kind === "unsupported") {
          setBetaCandidate(null);
          setAvailableVersion(null);
          if (manual) setUpToDate(true);
          return;
        }

        const previous = updateRef.current;
        updateRef.current = null;
        setUpdate(null);
        setBetaCandidate(null);
        setAvailableVersion(null);
        if (previous) await previous.close();

        if (!includeBetaUpdates) {
          if (kind === "deb") {
            const latestVersion = await invoke<string>("latest_deb_update_version");
            if (!isStableVersion(latestVersion)) {
              throw new Error("The stable update manifest has an invalid version");
            }
            const { getVersion } = await import("@tauri-apps/api/app");
            const currentVersion = await getVersion();
            if (isNewerVersion(latestVersion, currentVersion, false) && !disposed) {
              setAvailableVersion(latestVersion);
            } else if (manual && !disposed) {
              setUpToDate(true);
            }
            return;
          }

          const { check } = await import("@tauri-apps/plugin-updater");
          const available = await check({ timeout: 15000 });
          if (!available) {
            if (manual && !disposed) setUpToDate(true);
            return;
          }
          if (disposed || !isStableVersion(available.version)) {
            await available.close();
            if (manual && !disposed) setUpToDate(true);
            return;
          }
          updateRef.current = available;
          setAvailableVersion(available.version);
          setUpdate(available);
          return;
        }

        // Opt-in beta channel: check both stable and GitHub releases independently.
        let stableVersion: string | null = null;
        let stableUpdate: Update | null = null;
        let stableError: unknown = null;

        try {
          if (kind === "deb") {
            const latestVersion = await invoke<string>("latest_deb_update_version");
            if (isStableVersion(latestVersion)) {
              const { getVersion } = await import("@tauri-apps/api/app");
              const currentVersion = await getVersion();
              if (isNewerVersion(latestVersion, currentVersion, false)) {
                stableVersion = latestVersion;
              }
            }
          } else {
            const { check } = await import("@tauri-apps/plugin-updater");
            const available = await check({ timeout: 15000 });
            if (available) {
              if (!disposed && isStableVersion(available.version)) {
                stableUpdate = available;
                stableVersion = available.version;
              } else {
                await available.close();
              }
            }
          }
        } catch (err) {
          stableError = err;
        }

        let candidate: BetaUpdateCandidate | null = null;
        let betaError: unknown = null;
        try {
          const fetched = await invoke<BetaUpdateCandidate | null>("check_beta_update_cmd");
          if (fetched && compareSemVer(fetched.version, fetched.version) === 0) {
            candidate = fetched;
          }
        } catch (err) {
          betaError = err;
        }

        if (disposed) {
          if (stableUpdate) await stableUpdate.close();
          return;
        }

        const preferBeta =
          candidate !== null &&
          (stableVersion === null ||
            (compareSemVer(candidate.version, stableVersion) ?? -1) > 0);

        if (preferBeta && candidate) {
          if (stableUpdate) await stableUpdate.close();
          setBetaCandidate(candidate);
          setAvailableVersion(candidate.version);
          return;
        }

        if (stableVersion) {
          if (stableUpdate) {
            updateRef.current = stableUpdate;
            setUpdate(stableUpdate);
          }
          setBetaCandidate(null);
          setAvailableVersion(stableVersion);
          return;
        }

        if (stableError && betaError) {
          throw betaError;
        }
        if (stableError && !manual) {
          console.warn("Background stable update check failed", stableError);
        }
        if (betaError && !manual) {
          console.warn("Background beta update check failed", betaError);
        }
        if (manual) {
          if (betaError && !candidate) {
            throw betaError;
          }
          setUpToDate(true);
        }
      } catch (err) {
        if (!disposed) {
          if (manual) {
            setError(err instanceof Error ? err.message : String(err));
          } else {
            console.warn("Background update check failed", err);
          }
        }
      } finally {
        checkingRef.current = false;
        if (manual && !disposed) setChecking(false);
        if (manualCheckRequestedRef.current && !disposed && !installingRef.current) {
          manualCheckRequestedRef.current = false;
          void checkForUpdate(true);
        }
      }
    }

    const handleManualCheck = () => void checkForUpdate(true);
    window.addEventListener(UPDATE_CHECK_REQUEST_EVENT, handleManualCheck);
    void checkForUpdate();
    return () => {
      disposed = true;
      window.removeEventListener(UPDATE_CHECK_REQUEST_EVENT, handleManualCheck);
      const current = updateRef.current;
      updateRef.current = null;
      if (current) {
        void current
          .close()
          .catch((err: unknown) => console.error("Update cleanup failed", err));
      }
    };
  }, [includeBetaUpdates]);

  async function installUpdate() {
    if (!availableVersion || !installationKind || installing) return;

    if (betaCandidate && !(betaCandidate.signedInAppAvailable && betaCandidate.manifestUrl)) {
      setError(null);
      try {
        await openExternalUrl(betaCandidate.releaseUrl);
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      }
      return;
    }

    installingRef.current = true;
    setInstalling(true);
    setError(null);
    try {
      if (betaCandidate && betaCandidate.signedInAppAvailable && betaCandidate.manifestUrl) {
        await invoke<void>("install_signed_beta_update_cmd", {
          manifestUrl: betaCandidate.manifestUrl,
        });
      } else if (installationKind === "deb") {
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
      installingRef.current = false;
      setInstalling(false);
    }
  }

  if (!availableVersion && !error && !checking && !upToDate) return null;

  const isBeta = Boolean(betaCandidate?.isPrerelease);
  const isManualGithubBeta = Boolean(
    betaCandidate && !(betaCandidate.signedInAppAvailable && betaCandidate.manifestUrl),
  );

  return (
    <section
      role={error ? "alert" : "status"}
      className="rounded-md border border-amber-500/40 bg-amber-500/10 px-4 py-3 text-sm text-amber-100"
    >
      {checking && <p>{t("updates.checking")}</p>}
      {upToDate && !availableVersion && <p>{t("updates.upToDate")}</p>}
      {availableVersion && !installed && (
        <>
          <div className="flex flex-wrap items-center gap-2">
            <p>
              {isBeta
                ? t("updates.betaAvailable", { version: availableVersion })
                : t("updates.available", { version: availableVersion })}
            </p>
            {isBeta && (
              <span className="rounded-sm border border-amber-400/50 bg-amber-500/20 px-1.5 py-0.5 font-mono text-[10px] font-bold uppercase tracking-wider text-amber-200">
                {t("updates.betaBadge")}
              </span>
            )}
          </div>
          <p className="mt-1 text-xs">
            {isManualGithubBeta ? t("updates.betaManualHint") : t("updates.finishWork")}
          </p>
          <button
            type="button"
            disabled={installing}
            onClick={() => void installUpdate()}
            className="mt-2 rounded-sm bg-amber-500 px-3 py-1.5 text-xs font-bold text-zinc-950 disabled:opacity-50"
          >
            {isManualGithubBeta
              ? t("updates.openBetaOnGithub")
              : installing
                ? t("updates.installing")
                : t("updates.install")}
          </button>
        </>
      )}
      {installed && <p>{t("updates.restart")}</p>}
      {error && <p>{t("updates.error", { error })}</p>}
    </section>
  );
}
