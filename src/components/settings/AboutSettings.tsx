import { ExternalLink, FileText } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  getLogFilePath,
  openExternalUrl,
  revealPathInFolder,
  type AppInfo,
  isTauriRuntime,
} from "../../types/ipc";
import { UPDATE_CHECK_REQUEST_EVENT, type InstallationKind } from "../../utils/updates";

interface AboutSettingsProps {
  appInfo?: AppInfo | null;
}

export function AboutSettings({ appInfo }: AboutSettingsProps) {
  const { t } = useTranslation();
  const [installationKind, setInstallationKind] = useState<InstallationKind | null>(null);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    void invoke<InstallationKind>("update_installation_kind")
      .then((kind) => {
        if (kind !== "windows" && kind !== "appimage" && kind !== "deb" && kind !== "unsupported") {
          throw new Error("Unknown installation type");
        }
        if (!disposed) setInstallationKind(kind);
      })
      .catch((error: unknown) => {
        if (!disposed) console.warn("Could not determine update installation type", error);
      });
    return () => {
      disposed = true;
    };
  }, []);

  return (
    <section className="space-y-3 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2 className="text-base font-semibold text-white">
            {t("views.settings.aboutSection")}
          </h2>
          <p className="mt-0.5 font-mono text-xs text-amber-400">
            {t("views.settings.aboutAttribution")}
          </p>
        </div>
        {appInfo && (
          <span className="rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1 font-mono text-[11px] text-zinc-300">
            v{appInfo.version} · {t("app.coreLabel", { version: appInfo.coreVersion })}
          </span>
        )}
      </div>
      <div className="pt-1">
        {installationKind === "unsupported" && (
          <p className="mb-3 text-xs text-zinc-400">{t("updates.unsupported")}</p>
        )}
        {(installationKind === "windows" || installationKind === "appimage" || installationKind === "deb") && (
          <button
            type="button"
            onClick={() => window.dispatchEvent(new Event(UPDATE_CHECK_REQUEST_EVENT))}
            className="mb-3 rounded-sm border border-amber-500/40 bg-amber-500/10 px-3 py-1.5 text-xs font-semibold text-amber-300 hover:bg-amber-500/20"
          >
            {t("updates.check")}
          </button>
        )}
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => void openExternalUrl("https://meganss.com.tr")}
            className="inline-flex items-center gap-1.5 rounded-sm border border-amber-500/40 bg-amber-500/10 px-3 py-1.5 text-xs font-semibold text-amber-300 transition-colors hover:bg-amber-500 hover:text-zinc-950"
          >
            <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
            {t("views.settings.aboutVisitWebsite")}
          </button>
          <button
            type="button"
            onClick={() => {
              void getLogFilePath().then((path) => revealPathInFolder(path));
            }}
            className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-xs font-medium text-zinc-200 hover:border-amber-400 hover:text-white"
          >
            <FileText className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
            {t("views.settings.openLogButton")}
          </button>
        </div>
      </div>
    </section>
  );
}
