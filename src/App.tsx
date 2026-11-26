import { X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ArchiveWizard } from "./components/ArchiveWizard";
import { ConsoleHudFooter } from "./components/ConsoleHudFooter";
import { LibraryView } from "./components/LibraryView";
import { MediaRitualOverlay } from "./components/MediaRitualOverlay";
import { MediaView } from "./components/MediaView";
import { PrintStudioView } from "./components/PrintStudioView";
import { RestoreWizard } from "./components/RestoreWizard";
import { SettingsView } from "./components/SettingsView";
import { ShelfView } from "./components/ShelfView";
import { NAV_ORDER, TopConsoleBar, type NavSection } from "./components/TopConsoleBar";
import { useGamepad } from "./hooks/useGamepad";
import { useInputMode } from "./hooks/useInputMode";
import {
  fetchGameArtwork,
  getAppInfo,
  getCatalogStats,
  getSettings,
  getUnifiedLibrary,
  isTauriRuntime,
  listStorageDevices,
  startMetadataEnrichment,
  subscribeEvent,
  type AppInfo,
  type AppSettings,
  type CatalogStats,
  type GameEntry,
  type MetadataUpdatedPayload,
  type StorageDeviceDto,
  type StoreKind,
  type UnifiedGameEntry,
} from "./types/ipc";
import {
  applyAmbientPalette,
  DEFAULT_AMBIENT_PALETTE,
  extractAmbientPalette,
} from "./utils/ambientPalette";
import { resolveCachedImageDataUrl } from "./utils/artworkCache";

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

type DrawerMode = null | "archive" | "restore";

export function App() {
  const { t } = useTranslation();
  const [activeSection, setActiveSection] = useState<NavSection>("library");
  const [drawerMode, setDrawerMode] = useState<DrawerMode>(null);
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [unifiedGames, setUnifiedGames] = useState<UnifiedGameEntry[]>([]);
  const [catalogStats, setCatalogStats] = useState<CatalogStats>(EMPTY_STATS);
  const [loadingGames, setLoadingGames] = useState(false);
  const [devices, setDevices] = useState<StorageDeviceDto[]>([]);
  const [metadataSync, setMetadataSync] = useState({ syncing: false, completed: 0, total: 0 });

  const [selectedGameForArchive, setSelectedGameForArchive] = useState<GameEntry | null>(null);
  const [selectedSourceForRestore, setSelectedSourceForRestore] = useState("");
  const [selectedPrintGame, setSelectedPrintGame] = useState<UnifiedGameEntry | null>(null);
  const [initialInspectPath, setInitialInspectPath] = useState("");
  const [ritualDevice, setRitualDevice] = useState<StorageDeviceDto | null>(null);
  const [focusContext, setFocusContext] = useState<{
    title: string;
    store: StoreKind;
    appId: string;
    imagePath?: string | null;
  } | null>(null);

  const enrichedOnceRef = useRef(false);
  const inputMode = useInputMode();

  const installedGames = useMemo(
    () =>
      unifiedGames
        .map((u) => u.installedGame)
        .filter((g): g is GameEntry => g !== null),
    [unifiedGames],
  );

  const eligibleDriveCount = useMemo(
    () => devices.filter((d) => d.eligibility === "eligible_removable").length,
    [devices],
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

  const triggerMetadataSync = useCallback(async (forceRefresh = false) => {
    if (!isTauriRuntime()) return;
    try {
      const queued = await startMetadataEnrichment(forceRefresh);
      if (queued > 0) {
        setMetadataSync({ syncing: true, completed: 0, total: queued });
      }
    } catch {
      // Ignore offline/enrichment trigger failures cleanly
    }
  }, []);

  const handleFocusGame = useCallback(
    (title: string, store: StoreKind, appId: string, imagePath?: string | null) => {
      setFocusContext({ title, store, appId, imagePath });
    },
    [],
  );

  const gamepad = useGamepad((action) => {
    if (ritualDevice) return;
    if (action === "cancel" && drawerMode) {
      setDrawerMode(null);
      return;
    }
    if (!drawerMode) {
      if (action === "lb") {
        setActiveSection((cur) => {
          const idx = NAV_ORDER.indexOf(cur);
          return NAV_ORDER[(idx - 1 + NAV_ORDER.length) % NAV_ORDER.length];
        });
      } else if (action === "rb") {
        setActiveSection((cur) => {
          const idx = NAV_ORDER.indexOf(cur);
          return NAV_ORDER[(idx + 1) % NAV_ORDER.length];
        });
      }
    }
  });

  // Global desktop Q/E tab switching + Esc drawer dismissal
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const isTyping =
        target?.tagName === "INPUT" ||
        target?.tagName === "TEXTAREA" ||
        target?.tagName === "SELECT";
      if (e.key === "Escape" && drawerMode) {
        e.preventDefault();
        setDrawerMode(null);
        return;
      }
      if (isTyping || drawerMode || ritualDevice) return;
      if (e.key === "q" || e.key === "Q") {
        e.preventDefault();
        setActiveSection((cur) => {
          const idx = NAV_ORDER.indexOf(cur);
          return NAV_ORDER[(idx - 1 + NAV_ORDER.length) % NAV_ORDER.length];
        });
      } else if (e.key === "e" || e.key === "E") {
        e.preventDefault();
        setActiveSection((cur) => {
          const idx = NAV_ORDER.indexOf(cur);
          return NAV_ORDER[(idx + 1) % NAV_ORDER.length];
        });
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [drawerMode, ritualDevice]);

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
        let imgPath = focusContext.imagePath ?? null;
        if (!imgPath) {
          const bundle = await fetchGameArtwork(
            focusContext.title,
            focusContext.store,
            focusContext.appId,
          );
          imgPath = bundle.coverPath ?? bundle.heroPath;
        }
        if (!imgPath || cancelled) return;
        const dataUrl = await resolveCachedImageDataUrl(imgPath);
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
      if (mounted && !enrichedOnceRef.current) {
        enrichedOnceRef.current = true;
        void triggerMetadataSync(false);
      }
    })();

    let unMountedEv: (() => void) | undefined;
    let unRemovedEv: (() => void) | undefined;
    let unMetaEv: (() => void) | undefined;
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
      unMetaEv = await subscribeEvent<MetadataUpdatedPayload>(
        "coldshelf://metadata-updated",
        (ev) => {
          setMetadataSync({
            syncing: ev.completed < ev.total,
            completed: ev.completed,
            total: ev.total,
          });
          setUnifiedGames((prev) =>
            prev.map((item) => {
              const itemKey = `${item.store}:${item.storeAppId}`;
              if (itemKey === ev.gameKey) {
                return { ...item, metadata: ev.metadata };
              }
              return item;
            }),
          );
        },
      );
    })();

    return () => {
      mounted = false;
      unMountedEv?.();
      unRemovedEv?.();
      unMetaEv?.();
    };
  }, [refreshDevices, refreshLibrary, triggerMetadataSync]);

  return (
    <div className="cold-ambient-shell flex min-h-screen flex-col bg-[#090A0D] text-[#E6E8EE]">
      <TopConsoleBar
        activeSection={activeSection}
        onSelect={setActiveSection}
        eligibleDriveCount={eligibleDriveCount}
        metadataSync={metadataSync}
      />

      <main className="mx-auto w-full max-w-7xl flex-1 space-y-5 px-5 pb-16 pt-5">
        <div className="flex flex-wrap items-baseline justify-between gap-2 border-b border-white/[0.06] pb-3">
          <h1 className="text-lg font-bold tracking-tight text-white">
            {t(`views.${activeSection}.title`)}
          </h1>
          <p className="text-xs text-zinc-400">{t(`views.${activeSection}.subtitle`)}</p>
        </div>

        {activeSection === "library" && (
          <LibraryView
            games={unifiedGames}
            stats={catalogStats}
            loading={loadingGames}
            soundEnabled={settings.uiSoundEffects}
            metadataSyncing={metadataSync.syncing}
            onRefresh={() => void refreshLibrary()}
            onSyncMetadata={() => void triggerMetadataSync(true)}
            onArchiveGame={(game) => {
              setSelectedGameForArchive(game);
              handleFocusGame(game.title, game.store, game.storeAppId);
              setDrawerMode("archive");
            }}
            onOpenArchiveDrawer={() => setDrawerMode("archive")}
            onFocusGame={handleFocusGame}
            onRestoreArchivePath={(path) => {
              setSelectedSourceForRestore(path);
              setDrawerMode("restore");
            }}
            onPrintBoxArt={(game) => {
              setSelectedPrintGame(game);
              setActiveSection("print");
            }}
          />
        )}

        {activeSection === "shelf" && (
          <ShelfView
            games={unifiedGames}
            soundEnabled={settings.uiSoundEffects}
            onFocusGame={handleFocusGame}
            onRestoreArchivePath={(path) => {
              setSelectedSourceForRestore(path);
              setDrawerMode("restore");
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
              setDrawerMode("restore");
            }}
            onPreviewRitual={(dev) => setRitualDevice(dev)}
          />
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
            onRefreshMetadata={() => void triggerMetadataSync(true)}
          />
        )}
      </main>

      {/* Slide-Over Hardware Drawer for ArchiveWizard / RestoreWizard */}
      {drawerMode && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label={
            drawerMode === "archive" ? t("drawer.archiveTitle") : t("drawer.restoreTitle")
          }
          className="fixed inset-0 z-40 flex justify-end bg-black/75 backdrop-blur-xs"
        >
          <div className="flex h-full w-full max-w-4xl flex-col border-l border-white/15 bg-[#0D0F14] shadow-2xl">
            <div className="flex items-center justify-between gap-4 border-b border-white/[0.08] bg-[#090A0D] px-6 py-4">
              <div>
                <h2 className="text-base font-bold text-white">
                  {drawerMode === "archive"
                    ? t("views.archive.title")
                    : t("views.restore.title")}
                </h2>
                <p className="text-xs text-zinc-400">
                  {drawerMode === "archive"
                    ? t("views.archive.subtitle")
                    : t("views.restore.subtitle")}
                </p>
              </div>
              <button
                type="button"
                onClick={() => setDrawerMode(null)}
                className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[#181B22] px-3 py-1.5 font-mono text-xs font-semibold text-zinc-200 hover:border-amber-400 hover:text-white"
              >
                <X className="h-3.5 w-3.5" aria-hidden="true" />
                {t("drawer.close")}
              </button>
            </div>

            <div className="flex-1 overflow-y-auto p-6 pb-16">
              {drawerMode === "archive" ? (
                <ArchiveWizard
                  games={installedGames}
                  devices={devices}
                  selectedGame={selectedGameForArchive}
                  defaultCompressionLevel={settings.defaultCompressionLevel}
                  onSelectGame={(game) => {
                    setSelectedGameForArchive(game);
                    if (game) handleFocusGame(game.title, game.store, game.storeAppId);
                  }}
                  onBackToLibrary={() => {
                    setDrawerMode(null);
                    setActiveSection("library");
                  }}
                  onArchivedSuccess={() => void refreshLibrary()}
                />
              ) : (
                <RestoreWizard initialSourcePath={selectedSourceForRestore} />
              )}
            </div>
          </div>
        </div>
      )}

      {ritualDevice && (
        <MediaRitualOverlay
          device={ritualDevice}
          soundEnabled={settings.uiSoundEffects}
          onRestore={(mountPath) => {
            setSelectedSourceForRestore(mountPath);
            setRitualDevice(null);
            setDrawerMode("restore");
          }}
          onVerifyHealth={(mountPath) => {
            setInitialInspectPath(mountPath);
            setRitualDevice(null);
            setActiveSection("media");
          }}
          onDismiss={() => setRitualDevice(null)}
        />
      )}

      <ConsoleHudFooter
        inputMode={inputMode}
        hasGamepad={gamepad.hasGamepad}
        appInfo={appInfo}
      />
    </div>
  );
}

export default App;
