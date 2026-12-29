import { Disc3, ExternalLink, FileText, RefreshCw } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  getLogFilePath,
  isTauriRuntime,
  openExternalUrl,
  revealPathInFolder,
  type AppInfo,
  type Platform,
} from "../../types/ipc";
import { UPDATE_CHECK_REQUEST_EVENT, type InstallationKind } from "../../utils/updates";
import { SettingsSectionCard, SettingsToggleRow } from "./SettingsPrimitives";

interface AboutSettingsProps {
  appInfo?: AppInfo | null;
  includeBetaUpdates?: boolean;
  onToggleIncludeBetaUpdates?: (value: boolean) => void;
}

function formatPlatformLabel(platform: Platform): string {
  switch (platform) {
    case "windows":
      return "Windows";
    case "linux":
      return "Linux";
    default:
      return platform;
  }
}

export function AboutSettings({
  appInfo,
  includeBetaUpdates = false,
  onToggleIncludeBetaUpdates,
}: AboutSettingsProps) {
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

  const canCheckUpdates =
    installationKind === "windows" ||
    installationKind === "appimage" ||
    installationKind === "deb";

  return (
    <div className="space-y-5">
      {/* Identity & Build Specs */}
      <section className="@container space-y-5 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-6">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex items-center gap-4">
            <span className="flex h-12 w-12 shrink-0 items-center justify-center rounded-md border border-amber-500/35 bg-amber-500/10 text-amber-400">
              <Disc3 className="h-6 w-6" aria-hidden="true" />
            </span>
            <div className="min-w-0">
              <h3 className="text-base font-bold text-white">
                {t("views.settings.aboutSection")}
              </h3>
              <p className="mt-0.5 font-mono text-xs text-amber-400">
                {t("views.settings.aboutAttribution")}
              </p>
            </div>
          </div>

          {appInfo && (
            <span className="rounded-sm border border-amber-500/35 bg-amber-500/10 px-3 py-1 font-mono text-xs font-semibold text-amber-300">
              v{appInfo.version}
            </span>
          )}
        </div>

        {appInfo && (
          <dl className="grid gap-3 border-t border-white/[0.06] pt-4 @md:grid-cols-2 @2xl:grid-cols-4">
            <div className="rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] px-3.5 py-3">
              <dt className="font-mono text-[10px] font-bold uppercase tracking-wider text-zinc-500">
                {t("views.settings.about.appVersionLabel")}
              </dt>
              <dd className="mt-1 font-mono text-sm font-semibold text-white">
                v{appInfo.version}
              </dd>
            </div>
            <div className="rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] px-3.5 py-3">
              <dt className="font-mono text-[10px] font-bold uppercase tracking-wider text-zinc-500">
                {t("views.settings.about.coreVersionLabel")}
              </dt>
              <dd className="mt-1 font-mono text-sm font-semibold text-white">
                v{appInfo.coreVersion}
              </dd>
            </div>
            <div className="rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] px-3.5 py-3">
              <dt className="font-mono text-[10px] font-bold uppercase tracking-wider text-zinc-500">
                {t("views.settings.about.specVersionLabel")}
              </dt>
              <dd className="mt-1 font-mono text-sm font-semibold text-white">
                v{appInfo.specVersion}
              </dd>
            </div>
            <div className="rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] px-3.5 py-3">
              <dt className="font-mono text-[10px] font-bold uppercase tracking-wider text-zinc-500">
                {t("views.settings.about.platformLabel")}
              </dt>
              <dd className="mt-1 font-mono text-sm font-semibold text-white">
                {formatPlatformLabel(appInfo.platform)}
              </dd>
            </div>
          </dl>
        )}
      </section>

      {/* Software Updates */}
      <SettingsSectionCard
        icon={RefreshCw}
        title={t("views.settings.about.updatesTitle")}
        description={t("views.settings.about.updatesHint")}
        badge={
          includeBetaUpdates ? (
            <span className="rounded-sm border border-amber-500/40 bg-amber-500/15 px-1.5 py-0.5 font-mono text-[10px] font-bold uppercase tracking-wider text-amber-300">
              {t("updates.betaBadge")}
            </span>
          ) : undefined
        }
      >
        <div className="flex flex-col gap-3 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] p-4 @xl:flex-row @xl:items-center @xl:justify-between">
          {installationKind === "unsupported" ? (
            <p className="text-xs leading-relaxed text-zinc-400">
              {t("updates.unsupported")}
            </p>
          ) : canCheckUpdates ? (
            <>
              <div className="flex flex-wrap items-center gap-2.5">
                <p className="text-xs leading-relaxed text-zinc-300">
                  {t("views.settings.about.updatesReadyHint")}
                </p>
                <span className="rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-2 py-0.5 font-mono text-[10px] uppercase tracking-wider text-zinc-300">
                  {installationKind}
                </span>
              </div>
              <button
                type="button"
                onClick={() => window.dispatchEvent(new Event(UPDATE_CHECK_REQUEST_EVENT))}
                className="inline-flex shrink-0 items-center justify-center gap-1.5 rounded-sm border border-amber-500/40 bg-amber-500/10 px-4 py-2 text-xs font-semibold text-amber-300 transition-colors hover:bg-amber-500 hover:text-zinc-950"
              >
                <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
                {t("updates.check")}
              </button>
            </>
          ) : (
            <p className="text-xs leading-relaxed text-zinc-400">
              {t("views.settings.about.updatesDesktopOnlyHint")}
            </p>
          )}
        </div>
        {installationKind !== "unsupported" && (
          <SettingsToggleRow
            label={t("views.settings.about.includeBetaLabel")}
            hint={t("views.settings.about.includeBetaHint")}
            checked={includeBetaUpdates}
            onChange={(checked) => onToggleIncludeBetaUpdates?.(checked)}
          />
        )}
      </SettingsSectionCard>

      {/* Diagnostics & Project Resources */}
      <div className="grid gap-5 @2xl:grid-cols-2">
        <SettingsSectionCard
          icon={FileText}
          title={t("views.settings.about.diagnosticsTitle")}
          description={t("views.settings.about.diagnosticsHint")}
          className="h-full"
        >
          <div className="pt-1">
            <button
              type="button"
              onClick={() => {
                void getLogFilePath().then((path) => revealPathInFolder(path));
              }}
              className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3.5 py-2 text-xs font-medium text-zinc-200 transition-colors hover:border-amber-400 hover:text-white"
            >
              <FileText className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
              {t("views.settings.openLogButton")}
            </button>
          </div>
        </SettingsSectionCard>

        <SettingsSectionCard
          icon={ExternalLink}
          title={t("views.settings.about.resourcesTitle")}
          description={t("views.settings.about.resourcesHint")}
          className="h-full"
        >
          <div className="pt-1">
            <button
              type="button"
              onClick={() => void openExternalUrl("https://meganss.com.tr")}
              className="inline-flex items-center gap-1.5 rounded-sm border border-amber-500/40 bg-amber-500/10 px-3.5 py-2 text-xs font-semibold text-amber-300 transition-colors hover:bg-amber-500 hover:text-zinc-950"
            >
              <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.settings.aboutVisitWebsite")}
            </button>
          </div>
        </SettingsSectionCard>
      </div>
    </div>
  );
}
