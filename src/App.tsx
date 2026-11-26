import { Gamepad2 } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { ArchiveWizard } from "./components/ArchiveWizard";
import { LanguageSwitcher } from "./components/LanguageSwitcher";
import { LibraryView } from "./components/LibraryView";
import { MediaView } from "./components/MediaView";
import { PrintStudioView } from "./components/PrintStudioView";
import { RestoreWizard } from "./components/RestoreWizard";
import { SettingsView } from "./components/SettingsView";
import { Sidebar, type NavSection } from "./components/Sidebar";
import { useGamepad } from "./hooks/useGamepad";
import {
  getAppInfo,
  getSettings,
  getUnifiedLibrary,
  isTauriRuntime,
  listStorageDevices,
  subscribeEvent,
  type AppInfo,
  type AppSettings,
  type GameEntry,
  type StorageDeviceDto,
  type UnifiedGameEntry,
} from "./types/ipc";

const DEFAULT_SETTINGS: AppSettings = {
  language: "en",
  steamPaths: [],
  gogPaths: [],
  epicPaths: [],
  amazonPaths: [],
  manualGames: [],
  tempDir: "",
  defaultCompressionLevel: 6,
  linkedAccounts: [],
};

export function App() {
  const { t } = useTranslation();
  const [activeSection, setActiveSection] = useState<NavSection>("library");
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [unifiedGames, setUnifiedGames] = useState<UnifiedGameEntry[]>([]);
  const [loadingGames, setLoadingGames] = useState(false);
  const [devices, setDevices] = useState<StorageDeviceDto[]>([]);

  const [selectedGameForArchive, setSelectedGameForArchive] = useState<GameEntry | null>(null);
  const [selectedSourceForRestore, setSelectedSourceForRestore] = useState("");
  const gamepad = useGamepad();

  const installedGames = useMemo(
    () =>
      unifiedGames
        .map((u) => u.installedGame)
        .filter((g): g is GameEntry => g !== null),
    [unifiedGames],
  );

  const refreshLibrary = useCallback(async () => {
    setLoadingGames(true);
    try {
      const list = await getUnifiedLibrary();
      setUnifiedGames(list);
    } finally {
      setLoadingGames(false);
    }
  }, []);

  const refreshDevices = useCallback(async () => {
    const list = await listStorageDevices();
    setDevices(list);
  }, []);

  useEffect(() => {
    let mounted = true;
    void (async () => {
      const [info, loadedSettings] = await Promise.all([getAppInfo(), getSettings()]);
      if (!mounted) return;
      setAppInfo(info);
      setSettings(loadedSettings);
      await Promise.all([refreshLibrary(), refreshDevices()]);
    })();

    let unMountedEv: (() => void) | undefined;
    let unRemovedEv: (() => void) | undefined;
    void (async () => {
      unMountedEv = await subscribeEvent("coldshelf://media-mounted", () => {
        void refreshDevices();
      });
      unRemovedEv = await subscribeEvent("coldshelf://media-removed", () => {
        void refreshDevices();
      });
    })();

    return () => {
      mounted = false;
      unMountedEv?.();
      unRemovedEv?.();
    };
  }, [refreshDevices, refreshLibrary]);

  const platformLabel =
    appInfo?.platform === "linux" ? t("app.platformLinux") : t("app.platformWindows");

  return (
    <div className="flex min-h-screen bg-slate-950 text-slate-100">
      <Sidebar activeSection={activeSection} onSelect={setActiveSection} />

      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex flex-wrap items-center justify-between gap-4 border-b border-slate-800/80 bg-slate-950/80 px-6 py-4 backdrop-blur">
          <div className="min-w-0">
            <h1 className="truncate text-lg font-semibold text-white">
              {t(`views.${activeSection}.title`)}
            </h1>
            <p className="truncate text-xs text-slate-400">{t("app.tagline")}</p>
          </div>

          <div className="flex flex-wrap items-center gap-3">
            <span className="inline-flex items-center gap-1.5 rounded-full border border-slate-800 bg-slate-900 px-3 py-1 text-xs text-slate-300">
              <Gamepad2 className="h-3.5 w-3.5 text-sky-400" aria-hidden="true" />
              {gamepad.hasGamepad
                ? t("gamepad.connected", { count: gamepad.connectedCount })
                : t("gamepad.disconnected")}
            </span>

            {appInfo && (
              <span className="rounded-full border border-slate-800 bg-slate-900 px-3 py-1 text-xs text-slate-300">
                {isTauriRuntime() ? t("app.runtimeTauri") : t("app.runtimeBrowser")} ·{" "}
                {platformLabel} · {t("app.specLabel", { version: appInfo.specVersion })} ·{" "}
                {t("app.coreLabel", { version: appInfo.coreVersion })}
              </span>
            )}

            <LanguageSwitcher />
          </div>
        </header>

        <main className="flex-1 space-y-6 p-6">
          <p className="text-sm text-slate-300">{t(`views.${activeSection}.subtitle`)}</p>

          {activeSection === "library" && (
            <LibraryView
              games={unifiedGames}
              loading={loadingGames}
              onRefresh={() => void refreshLibrary()}
              onArchiveGame={(game) => {
                setSelectedGameForArchive(game);
                setActiveSection("archive");
              }}
            />
          )}

          {activeSection === "media" && (
            <MediaView
              devices={devices}
              installedGames={installedGames}
              defaultCompressionLevel={settings.defaultCompressionLevel}
              onRefresh={() => void refreshDevices()}
              onRestorePath={(path) => {
                setSelectedSourceForRestore(path);
                setActiveSection("restore");
              }}
            />
          )}

          {activeSection === "archive" && (
            <ArchiveWizard
              games={installedGames}
              selectedGame={selectedGameForArchive}
              defaultCompressionLevel={settings.defaultCompressionLevel}
              onSelectGame={setSelectedGameForArchive}
              onArchivedSuccess={() => void refreshLibrary()}
            />
          )}

          {activeSection === "restore" && (
            <RestoreWizard initialSourcePath={selectedSourceForRestore} />
          )}

          {activeSection === "print" && (
            <PrintStudioView games={unifiedGames} defaultTempDir={settings.tempDir} />
          )}

          {activeSection === "settings" && (
            <SettingsView
              settings={settings}
              onSettingsSaved={(updated) => {
                setSettings(updated);
                void refreshLibrary();
              }}
              onLibraryChanged={() => void refreshLibrary()}
            />
          )}
        </main>
      </div>
    </div>
  );
}

export default App;
