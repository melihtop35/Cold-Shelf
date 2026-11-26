import { Gamepad2 } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { ArchiveWizard } from "./components/ArchiveWizard";
import { LanguageSwitcher } from "./components/LanguageSwitcher";
import { LibraryView } from "./components/LibraryView";
import { MediaRitualOverlay } from "./components/MediaRitualOverlay";
import { MediaView } from "./components/MediaView";
import { PrintStudioView } from "./components/PrintStudioView";
import { RestoreWizard } from "./components/RestoreWizard";
import { SettingsView } from "./components/SettingsView";
import { Sidebar, type NavSection } from "./components/Sidebar";
import { useGamepad } from "./hooks/useGamepad";
import {
  fetchGameArtwork,
  getAppInfo,
  getCatalogStats,
  getSettings,
  getUnifiedLibrary,
  isTauriRuntime,
  listStorageDevices,
  readLocalImageDataUrl,
  subscribeEvent,
  type AppInfo,
  type AppSettings,
  type CatalogStats,
  type GameEntry,
  type StorageDeviceDto,
  type StoreKind,
  type UnifiedGameEntry,
} from "./types/ipc";
import {
  applyAmbientPalette,
  DEFAULT_AMBIENT_PALETTE,
  extractAmbientPalette,
} from "./utils/ambientPalette";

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
  dynamicAmbientLighting: true,
  uiSoundEffects: true,
};

const EMPTY_STATS: CatalogStats = {
  archivedCount: 0,
  totalOriginalBytes: 0,
  totalCompressedBytes: 0,
  totalSavedBytes: 0,
  verifiedOrParityCount: 0,
  healthPct: 100,
};

export function App() {
  const { t } = useTranslation();
  const [activeSection, setActiveSection] = useState<NavSection>("library");
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [unifiedGames, setUnifiedGames] = useState<UnifiedGameEntry[]>([]);
  const [catalogStats, setCatalogStats] = useState<CatalogStats>(EMPTY_STATS);
  const [loadingGames, setLoadingGames] = useState(false);
  const [devices, setDevices] = useState<StorageDeviceDto[]>([]);

  const [selectedGameForArchive, setSelectedGameForArchive] = useState<GameEntry | null>(null);
  const [selectedSourceForRestore, setSelectedSourceForRestore] = useState("");
  const [selectedPrintGame, setSelectedPrintGame] = useState<UnifiedGameEntry | null>(null);
  const [initialInspectPath, setInitialInspectPath] = useState("");
  const [ritualDevice, setRitualDevice] = useState<StorageDeviceDto | null>(null);
  const [focusContext, setFocusContext] = useState<{
    title: string;
    store: StoreKind;
    appId: string;
  } | null>(null);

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
      const [list, stats] = await Promise.all([getUnifiedLibrary(), getCatalogStats()]);
      setUnifiedGames(list);
      setCatalogStats(stats);
    } finally {
      setLoadingGames(false);
    }
  }, []);

  const refreshDevices = useCallback(async () => {
    const list = await listStorageDevices();
    setDevices(list);
  }, []);

  const handleFocusGame = useCallback((title: string, store: StoreKind, appId: string) => {
    setFocusContext({ title, store, appId });
  }, []);

  useEffect(() => {
    if (!settings.dynamicAmbientLighting) {
      applyAmbientPalette(DEFAULT_AMBIENT_PALETTE, false);
      return;
    }
    if (!focusContext) {
      applyAmbientPalette(DEFAULT_AMBIENT_PALETTE, true);
      return;
    }

    let cancelled = false;
    void (async () => {
      const seedPalette = await extractAmbientPalette(null, focusContext.title);
      if (!cancelled) {
        applyAmbientPalette(seedPalette, true);
      }
      if (!isTauriRuntime()) return;
      try {
        const bundle = await fetchGameArtwork(
          focusContext.title,
          focusContext.store,
          focusContext.appId,
        );
        const imgPath = bundle.coverPath ?? bundle.heroPath;
        if (!imgPath || cancelled) return;
        const dataUrl = await readLocalImageDataUrl(imgPath);
        if (!dataUrl || cancelled) return;
        const sampled = await extractAmbientPalette(dataUrl, focusContext.title);
        if (!cancelled) {
          applyAmbientPalette(sampled, true);
        }
      } catch {
        // Keep seeded palette when artwork lookup is offline
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [focusContext, settings.dynamicAmbientLighting]);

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
      unMountedEv = await subscribeEvent<StorageDeviceDto>(
        "coldshelf://media-mounted",
        (dev) => {
          void refreshDevices();
          if (dev && (dev.manifest || (dev.vault && dev.vault.games.length > 0))) {
            setRitualDevice(dev);
          }
        },
      );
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
    <div className="cold-ambient-shell flex min-h-screen bg-slate-950 text-slate-100">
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
              <Gamepad2 className="h-3.5 w-3.5 text-[rgb(var(--ambient-primary))]" aria-hidden="true" />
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
              stats={catalogStats}
              loading={loadingGames}
              soundEnabled={settings.uiSoundEffects}
              onRefresh={() => void refreshLibrary()}
              onArchiveGame={(game) => {
                setSelectedGameForArchive(game);
                handleFocusGame(game.title, game.store, game.storeAppId);
                setActiveSection("archive");
              }}
              onFocusGame={handleFocusGame}
              onRestoreArchivePath={(path) => {
                setSelectedSourceForRestore(path);
                setActiveSection("restore");
              }}
              onPrintBoxArt={(game) => {
                setSelectedPrintGame(game);
                setActiveSection("print");
              }}
              onInspectMediaPath={(path) => {
                setInitialInspectPath(path);
                setActiveSection("media");
              }}
            />
          )}

          {activeSection === "media" && (
            <MediaView
              devices={devices}
              installedGames={installedGames}
              defaultCompressionLevel={settings.defaultCompressionLevel}
              initialInspectPath={initialInspectPath}
              onRefresh={() => void refreshDevices()}
              onRestorePath={(path) => {
                setSelectedSourceForRestore(path);
                setActiveSection("restore");
              }}
              onPreviewRitual={(dev) => setRitualDevice(dev)}
            />
          )}

          {activeSection === "archive" && (
            <ArchiveWizard
              games={installedGames}
              devices={devices}
              selectedGame={selectedGameForArchive}
              defaultCompressionLevel={settings.defaultCompressionLevel}
              onSelectGame={(game) => {
                setSelectedGameForArchive(game);
                if (game) handleFocusGame(game.title, game.store, game.storeAppId);
              }}
              onBackToLibrary={() => setActiveSection("library")}
              onArchivedSuccess={() => void refreshLibrary()}
            />
          )}

          {activeSection === "restore" && (
            <RestoreWizard initialSourcePath={selectedSourceForRestore} />
          )}

          {activeSection === "print" && (
            <PrintStudioView
              games={unifiedGames}
              defaultTempDir={settings.tempDir}
              initialGame={selectedPrintGame}
            />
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

      {ritualDevice && (
        <MediaRitualOverlay
          device={ritualDevice}
          soundEnabled={settings.uiSoundEffects}
          onRestore={(mountPath) => {
            setSelectedSourceForRestore(mountPath);
            setRitualDevice(null);
            setActiveSection("restore");
          }}
          onVerifyHealth={(mountPath) => {
            setInitialInspectPath(mountPath);
            setRitualDevice(null);
            setActiveSection("media");
          }}
          onDismiss={() => setRitualDevice(null)}
        />
      )}
    </div>
  );
}

export default App;
