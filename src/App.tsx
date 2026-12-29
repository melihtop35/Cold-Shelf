import { AlertTriangle, X } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ArchiveWizard, isPackResult } from "./components/archive-wizard";
import { BackgroundJobsDock } from "./components/BackgroundJobsDock";
import { ConsoleShell } from "./components/console";
import { ConsoleHudFooter } from "./components/ConsoleHudFooter";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { LibraryView } from "./components/LibraryView";
import { DEFAULT_LIBRARY_FILTERS } from "./components/library/types";
import { MediaRitualOverlay } from "./components/MediaRitualOverlay";
import { MediaView } from "./components/MediaView";
import { PrintStudioView } from "./components/PrintStudioView";
import { RestoreWizard } from "./components/RestoreWizard";
import { SettingsView, type SettingsCategoryId } from "./components/settings";
import { UpdateNotice } from "./components/UpdateNotice";
import { ShelfView } from "./components/ShelfView";
import { NAV_ORDER, TopConsoleBar, type NavSection } from "./components/TopConsoleBar";
import { useFocusTrap } from "./hooks/useFocusTrap";
import { useGamepad } from "./hooks/useGamepad";
import { useInputMode } from "./hooks/useInputMode";
import { useScrollLock } from "./hooks/useScrollLock";
import { useScreenshotPrefetch } from "./hooks/useScreenshotPrefetch";
import {
  cancelActiveJobsAndQuit,
  cancelJob,
  clearMetadataCache,
  consumeLaunchRestoreIntent,
  DEFAULT_STORE_PRIORITY_ORDER,
  fetchGameArtwork,
  getAppInfo,
  getCachedGroupedLibrary,
  getCatalogStats,
  getGroupedLibrary,
  getNativeGamepadState,
  getSettings,
  IPC_EVENTS,
  isGameArchivable,
  isStoreArchivable,
  isTauriRuntime,
  listStorageDevices,
  loadThemePackageRuntime,
  saveSettings,
  setWindowFullscreen,
  setWindowVisibility,
  startMetadataEnrichment,
  subscribeEvent,
  unmergeDuplicateCopy,
  type AccountSyncProgress,
  type AppInfo,
  type AppSettings,
  type CatalogStats,
  type ClearMetadataCacheResult,
  type ConfirmQuitActiveJobPayload,
  type GameEntry,
  type GamepadActionPayload,
  type GamepadScrollPayload,
  type GamepadStatePayload,
  type GameRichMetadata,
  type GroupedGameEntry,
  type JobErrorPayload,
  type JobFinishedPayload,
  type JobProgressEvent,
  type MediaRemovedPayload,
  type MetadataUpdatedPayload,
  type PackResult,
  type ReconcileShelfResult,
  type RestoreResult,
  type StorageDeviceDto,
  type StoreKind,
  type ThemePackageRuntimePayload,
  type UiMode,
  type UnifiedGameEntry,
  type VaultPackResult,
  type VolumeSwapEvent,
} from "./types/ipc";
import type {
  ArchiveJobController,
  BackgroundArchiveJob,
  BackgroundRestoreJob,
  RestoreJobController,
} from "./types/backgroundJobs";
import {
  applyAmbientPalette,
  clearAmbientPaletteCache,
  DEFAULT_AMBIENT_PALETTE,
  extractAmbientPalette,
  getCachedAmbientPalette,
  invalidateAmbientPalettePaths,
} from "./utils/ambientPalette";
import { applyAppearance } from "./theme/applyTheme";
import { applyThemePackageRuntime, clearThemePackageRuntime } from "./theme/packageRuntime";
import { DEFAULT_APPEARANCE, resolveTheme, selectionForMode } from "./theme/presets";
import { ThemeBackgroundLayer } from "./theme/ThemeBackgroundLayer";
import { ThemeRuntimeContext } from "./theme/ThemeRuntimeContext";
import type { ThemeSdkContext } from "./theme/sdkContext";
import {
  clearArtworkCache,
  invalidateArtworkPaths,
  resolveCachedImageDataUrl,
} from "./utils/artworkCache";
import {
  createArchivePlannerCache,
} from "./utils/archivePlannerCache";
import { clearConsoleScreenshotCache } from "./utils/consoleScreenshots";
import { configureHaptics, triggerFeedback } from "./utils/haptics";
import { gamepadEngine } from "./utils/gamepadEngine";
import { normalizeAppLanguage, setAppLanguage } from "./i18n";
import {
  activateFocusedElement,
  focusFirstInScope,
  moveSpatialFocus,
  scrollActiveScope,
} from "./utils/gamepadSpatialNav";
import {
  mergeGroupedLibraryDiff,
  patchGroupedMetadataDiff,
  patchGroupedPersonalData,
} from "./utils/libraryDiff";

const DEFAULT_SETTINGS: AppSettings = {
  language: "en",
  steamPaths: [],
  gogPaths: [],
  epicPaths: [],
  amazonPaths: [],
  eaPaths: [],
  ubisoftPaths: [],
  manualGames: [],
  emulatorProfiles: [],
  tempDir: "",
  archiveFolders: [],
  defaultCompressionLevel: 6,
  linkedAccounts: [],
  dynamicAmbientLighting: true,
  uiSoundEffects: true,
  printOutputDir: null,
  hideDuplicates: true,
  fuzzyDuplicateMatching: true,
  storePriorityOrder: DEFAULT_STORE_PRIORITY_ORDER,
  includeXboxGamePass: false,
  includeBetaUpdates: false,
  runInBackground: true,
  localPlaytimeTracking: true,
  scheduledBackupDir: null,
  scheduledBackupRetention: { enabled: false, maxCount: null, maxAgeDays: null },
  periodicVerification: { enabled: false, intervalDays: 30, maxArchivesPerRun: 3, includeParityScan: false },
  libraryViewMode: "grid",
  consoleViewMode: "slider",
  uiMode: "desktop",
  consoleFullscreen: false,
  hapticFeedbackEnabled: true,
  hapticIntensity: "balanced",
  uiSoundVolume: 0.5,
  controllerGlyphStyle: "auto",
  appearance: DEFAULT_APPEARANCE,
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

interface FocusGameTarget {
  title: string;
  store: StoreKind;
  appId: string;
  imagePath?: string | null;
}

export function App() {
  const { t } = useTranslation();
  const [activeSection, setActiveSection] = useState<NavSection>(() => {
    if (import.meta.env.DEV && typeof window !== "undefined") {
      const params = new URLSearchParams(window.location.search);
      const tab = params.get("tab") as NavSection | null;
      if (params.get("qa") === "1" && tab && NAV_ORDER.includes(tab)) {
        return tab;
      }
    }
    return "library";
  });
  const [libraryFilters, setLibraryFilters] = useState(DEFAULT_LIBRARY_FILTERS);
  const [drawerMode, setDrawerMode] = useState<DrawerMode>(null);
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [groupedGames, setGroupedGames] = useState<GroupedGameEntry[]>([]);
  const [catalogStats, setCatalogStats] = useState<CatalogStats>(EMPTY_STATS);
  const [loadingGames, setLoadingGames] = useState(true);
  const [devices, setDevices] = useState<StorageDeviceDto[]>([]);
  const [metadataSync, setMetadataSync] = useState({ syncing: false, completed: 0, total: 0 });
  const [accountSyncProgress, setAccountSyncProgress] = useState<
    Partial<Record<StoreKind, AccountSyncProgress>>
  >({});
  const [libraryOverlayOpen, setLibraryOverlayOpen] = useState(false);
  const [gamepadTriggerSeq, setGamepadTriggerSeq] = useState(0);
  const [gamepadBackSeq, setGamepadBackSeq] = useState(0);

  const [selectedGameForArchive, setSelectedGameForArchive] = useState<GameEntry | null>(null);
  const [selectedSourceForRestore, setSelectedSourceForRestore] = useState("");
  const [selectedTargetForRestore, setSelectedTargetForRestore] = useState("");
  const [selectedPrintGame, setSelectedPrintGame] = useState<UnifiedGameEntry | null>(null);
  const [selectedPrintDesignId, setSelectedPrintDesignId] = useState<string | null>(null);
  const [printStudioOrigin, setPrintStudioOrigin] = useState<"shelf" | "other">("other");
  const [shelfDesignVersion, setShelfDesignVersion] = useState(0);
  const [settingsTab, setSettingsTab] = useState<SettingsCategoryId>("general");
  const [initialInspectPath, setInitialInspectPath] = useState("");
  const [ritualDevice, setRitualDevice] = useState<StorageDeviceDto | null>(null);
  const [quitConfirmJobs, setQuitConfirmJobs] = useState<number | null>(null);
  const [cancellingForQuit, setCancellingForQuit] = useState(false);
  const [archiveJob, setArchiveJob] = useState<BackgroundArchiveJob | null>(null);
  const [restoreJob, setRestoreJob] = useState<BackgroundRestoreJob | null>(null);
  const [plannerCache] = useState(() => createArchivePlannerCache());
  const [plannerCacheVersion, setPlannerCacheVersion] = useState(0);
  const [ipcError, setIpcError] = useState<string | null>(null);
  const [themePackageRuntime, setThemePackageRuntime] = useState<ThemePackageRuntimePayload | null>(null);
  const [focusedGameKey, setFocusedGameKey] = useState<string | null>(null);

  const invalidatePlannerCache = useCallback(() => {
    plannerCache.invalidateAll();
    setPlannerCacheVersion((v) => v + 1);
  }, [plannerCache]);

  const archiveJobRef = useRef<BackgroundArchiveJob | null>(null);
  archiveJobRef.current = archiveJob;
  const restoreJobRef = useRef<BackgroundRestoreJob | null>(null);
  restoreJobRef.current = restoreJob;
  const drawerRef = useRef<HTMLDivElement | null>(null);
  const quitDialogRef = useRef<HTMLDivElement | null>(null);

  const libraryRefreshInFlightRef = useRef(false);
  const libraryRefreshSequenceRef = useRef(0);
  const cachedPrefetchStartedRef = useRef(false);
  const enrichedOnceRef = useRef(false);
  const dynamicAmbientRef = useRef(settings.dynamicAmbientLighting);
  const lastFocusRef = useRef<FocusGameTarget | null>(null);
  const ambientSeqRef = useRef(0);
  const focusDebounceRef = useRef<number | null>(null);
  const pendingMetaRef = useRef<Map<string, GameRichMetadata>>(new Map());
  const pendingSyncRef = useRef<{ syncing: boolean; completed: number; total: number } | null>(null);
  const metaFlushTimerRef = useRef<number | null>(null);
  const artworkLookupCacheRef = useRef(new Map<string, string | null>());
  const activeSectionRef = useRef<NavSection>(activeSection);
  const sectionScrollRef = useRef<Partial<Record<NavSection, number>>>({});
  const suppressScrollSaveRef = useRef(false);
  const isOverlayLockedRef = useRef(false);
  isOverlayLockedRef.current = Boolean(
    drawerMode || libraryOverlayOpen || ritualDevice || quitConfirmJobs !== null,
  );

  useScrollLock(Boolean(drawerMode || quitConfirmJobs !== null));
  const inputMode = useInputMode();
  const uiMode: UiMode = settings.uiMode ?? "desktop";
  useFocusTrap(drawerRef, uiMode === "desktop" && Boolean(drawerMode));
  useFocusTrap(quitDialogRef, quitConfirmJobs !== null);
  const settingsRef = useRef(settings);
  settingsRef.current = settings;

  useEffect(() => {
    configureHaptics({
      hapticEnabled: settings.hapticFeedbackEnabled ?? true,
      intensity: settings.hapticIntensity ?? "balanced",
      soundEnabled: settings.uiSoundEffects ?? true,
      soundVolume: settings.uiSoundVolume ?? 0.5,
    });
  }, [
    settings.hapticFeedbackEnabled,
    settings.hapticIntensity,
    settings.uiSoundEffects,
    settings.uiSoundVolume,
  ]);

  useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.dataset.uiMode = uiMode;
    }
  }, [uiMode]);

  useLayoutEffect(() => {
    if (typeof document === "undefined") return;
    applyAppearance(document.documentElement, settings.appearance ?? DEFAULT_APPEARANCE, uiMode);
  }, [settings.appearance, uiMode]);

  const activeAppearance = settings.appearance ?? DEFAULT_APPEARANCE;
  const activeThemeSelection = selectionForMode(activeAppearance, uiMode);
  const activeThemeIsPackage = useMemo(
    () =>
      activeAppearance.customThemes.some(
        (theme) => theme.id === activeThemeSelection.themeId && Boolean(theme.package),
      ),
    [activeAppearance.customThemes, activeThemeSelection.themeId],
  );

  useEffect(() => {
    let cancelled = false;
    if (
      !activeAppearance.codeThemesEnabled ||
      activeAppearance.themeSafeMode ||
      !activeThemeIsPackage
    ) {
      setThemePackageRuntime(null);
      return;
    }
    void loadThemePackageRuntime(activeThemeSelection.themeId)
      .then((payload) => {
        if (!cancelled) setThemePackageRuntime(payload);
      })
      .catch(() => {
        if (!cancelled) setThemePackageRuntime(null);
      });
    return () => {
      cancelled = true;
    };
  }, [
    activeAppearance.codeThemesEnabled,
    activeAppearance.themeSafeMode,
    activeThemeIsPackage,
    activeThemeSelection.themeId,
  ]);

  useLayoutEffect(() => {
    if (typeof document === "undefined") return;
    applyThemePackageRuntime(document.documentElement, themePackageRuntime, {
      enabled: activeAppearance.codeThemesEnabled,
      safeMode: activeAppearance.themeSafeMode,
      expectedThemeId: activeThemeSelection.themeId,
    });
    return () => {
      clearThemePackageRuntime(document.documentElement);
    };
  }, [
    themePackageRuntime,
    activeAppearance.codeThemesEnabled,
    activeAppearance.themeSafeMode,
    activeThemeSelection.themeId,
  ]);

  const themeSdkContext = useMemo<ThemeSdkContext>(() => {
    const resolved = resolveTheme(activeThemeSelection, activeAppearance.customThemes);
    const customMatch = activeAppearance.customThemes.find((th) => th.id === resolved.themeId);
    const themeName = customMatch ? customMatch.name : resolved.themeId;
    let installedCount = 0;
    let archivedCount = 0;
    let cloudCount = 0;
    for (const g of groupedGames) {
      if (g.hasInstalledCopy) installedCount += 1;
      if (g.hasArchivedCopy) archivedCount += 1;
      if (!g.hasInstalledCopy && !g.hasArchivedCopy) cloudCount += 1;
    }
    const focusedEntry = focusedGameKey
      ? groupedGames
          .flatMap((g) => g.copies)
          .find((c) => `${c.store}:${c.storeAppId}` === focusedGameKey) ?? null
      : null;
    const focusedStatus = focusedEntry
      ? focusedEntry.status.installed
        ? "installed"
        : focusedEntry.status.archivedOnShelf
          ? "archived"
          : "cloud"
      : "";
    return {
      theme: {
        id: resolved.themeId,
        name: themeName,
        mode: uiMode,
        accent: resolved.tokens.accent,
      },
      library: {
        totalGames: groupedGames.length,
        installedCount,
        archivedCount,
        cloudCount,
        filteredCount: groupedGames.length,
      },
      focused: focusedEntry
        ? {
            title: focusedEntry.title,
            store: focusedEntry.store,
            releaseYear: focusedEntry.metadata?.releaseYear
              ? String(focusedEntry.metadata.releaseYear)
              : "",
            genres: (focusedEntry.metadata?.genres ?? []).slice(0, 3).join(", "),
            status: focusedStatus,
          }
        : null,
    };
  }, [activeThemeSelection, activeAppearance.customThemes, uiMode, groupedGames, focusedGameKey]);

  const themeRuntimeContextValue = useMemo(
    () => ({
      runtime: themePackageRuntime,
      enabled: activeAppearance.codeThemesEnabled,
      safeMode: activeAppearance.themeSafeMode,
      motion: activeThemeSelection.motion,
      context: themeSdkContext,
    }),
    [
      themePackageRuntime,
      activeAppearance.codeThemesEnabled,
      activeAppearance.themeSafeMode,
      activeThemeSelection.motion,
      themeSdkContext,
    ],
  );

  const persistSettingsPatch = useCallback((patch: Partial<AppSettings>) => {
    const next = { ...settingsRef.current, ...patch };
    setSettings(next);
    void saveSettings(next)
      .then((saved) => setSettings(saved))
      .catch(() => {});
  }, []);

  const handleSetUiMode = useCallback(
    (nextMode: UiMode) => {
      if (nextMode === (settingsRef.current.uiMode ?? "desktop")) return;
      triggerFeedback(nextMode === "console" ? "console_enter" : "console_exit");
      persistSettingsPatch({ uiMode: nextMode });
      void setWindowFullscreen(
        nextMode === "console" ? Boolean(settingsRef.current.consoleFullscreen) : false,
      );
    },
    [persistSettingsPatch],
  );

  const handleToggleConsoleFullscreen = useCallback(() => {
    const nextFs = !Boolean(settingsRef.current.consoleFullscreen);
    persistSettingsPatch({ consoleFullscreen: nextFs });
    if ((settingsRef.current.uiMode ?? "desktop") === "console") {
      void setWindowFullscreen(nextFs);
    }
  }, [persistSettingsPatch]);

  const navigateToSection = useCallback(
    (next: NavSection | ((cur: NavSection) => NavSection)) => {
      if (!isOverlayLockedRef.current) {
        sectionScrollRef.current[activeSectionRef.current] = window.scrollY;
      }
      suppressScrollSaveRef.current = true;
      setActiveSection(next);
    },
    [],
  );

  useEffect(() => {
    const onScroll = () => {
      if (suppressScrollSaveRef.current || isOverlayLockedRef.current) return;
      sectionScrollRef.current[activeSectionRef.current] = window.scrollY;
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => window.removeEventListener("scroll", onScroll);
  }, []);

  useLayoutEffect(() => {
    activeSectionRef.current = activeSection;
    const targetY = sectionScrollRef.current[activeSection] ?? 0;
    if (typeof window.scrollTo === "function") {
      try {
        window.scrollTo(0, targetY);
      } catch {
        // jsdom does not implement window.scrollTo
      }
    }
    const rafId = window.requestAnimationFrame(() => {
      suppressScrollSaveRef.current = false;
    });
    return () => window.cancelAnimationFrame(rafId);
  }, [activeSection]);

  const unifiedGames = useMemo(
    () => groupedGames.flatMap((g) => g.copies),
    [groupedGames],
  );
  const { pause: pauseScreenshots, resume: resumeScreenshots } = useScreenshotPrefetch(unifiedGames);

  const installedGames = useMemo(
    () =>
      unifiedGames
        .filter((u) => isGameArchivable(u))
        .map((u) => u.installedGame)
        .filter((g): g is GameEntry => g !== null),
    [unifiedGames],
  );

  const archivableInstalledGames = useMemo(
    () => installedGames.filter((g) => isStoreArchivable(g.store)),
    [installedGames],
  );

  const eligibleDriveCount = useMemo(
    () => devices.filter((d) => d.eligibility === "eligible_removable").length,
    [devices],
  );

  const refreshLibrary = useCallback(async (forceRefresh = false) => {
    if (libraryRefreshInFlightRef.current) return;
    libraryRefreshInFlightRef.current = true;
    libraryRefreshSequenceRef.current += 1;
    setLoadingGames(true);
    try {
      const [list, stats] = await Promise.all([
        getGroupedLibrary(forceRefresh),
        getCatalogStats(),
      ]);
      setGroupedGames((prev) => mergeGroupedLibraryDiff(prev, list));
      setCatalogStats(stats);
      setIpcError(null);
    } catch (err) {
      setIpcError(err instanceof Error ? err.message : String(err));
    } finally {
      libraryRefreshInFlightRef.current = false;
      setLoadingGames(false);
    }
  }, []);

  const refreshDevices = useCallback(async (): Promise<StorageDeviceDto[] | null> => {
    try {
      const list = await listStorageDevices();
      setDevices(list);
      return list;
    } catch (err) {
      setIpcError(err instanceof Error ? err.message : String(err));
      return null;
    }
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

  const applyFocusAmbient = useCallback(async (focus: FocusGameTarget | null) => {
    const seq = ++ambientSeqRef.current;
    if (!dynamicAmbientRef.current) {
      applyAmbientPalette(DEFAULT_AMBIENT_PALETTE, false);
      return;
    }
    if (!focus) {
      applyAmbientPalette(DEFAULT_AMBIENT_PALETTE, true);
      return;
    }

    const initialPath = focus.imagePath ?? null;
    const cachedPalette = getCachedAmbientPalette(initialPath);
    if (cachedPalette) {
      applyAmbientPalette(cachedPalette, true);
      return;
    }

    let imgPath = initialPath;
    if (!imgPath && isTauriRuntime()) {
      const lookupKey = `${focus.store}:${focus.appId}`;
      if (artworkLookupCacheRef.current.has(lookupKey)) {
        imgPath = artworkLookupCacheRef.current.get(lookupKey) ?? null;
      } else {
        try {
          const bundle = await fetchGameArtwork(focus.title, focus.store, focus.appId);
          imgPath = bundle.coverPath ?? bundle.heroPath ?? null;
          artworkLookupCacheRef.current.set(lookupKey, imgPath);
        } catch {
          imgPath = null;
        }
      }
    }

    if (seq !== ambientSeqRef.current) return;
    if (!imgPath) {
      applyAmbientPalette(DEFAULT_AMBIENT_PALETTE, true);
      return;
    }

    const cachedAfterLookup = getCachedAmbientPalette(imgPath);
    if (cachedAfterLookup) {
      applyAmbientPalette(cachedAfterLookup, true);
      return;
    }

    try {
      const dataUrl = await resolveCachedImageDataUrl(imgPath);
      if (seq !== ambientSeqRef.current) return;
      if (!dataUrl) {
        applyAmbientPalette(DEFAULT_AMBIENT_PALETTE, true);
        return;
      }
      const sampled = await extractAmbientPalette(dataUrl, imgPath);
      if (seq === ambientSeqRef.current) {
        applyAmbientPalette(sampled, true);
      }
    } catch {
      if (seq === ambientSeqRef.current) {
        applyAmbientPalette(DEFAULT_AMBIENT_PALETTE, true);
      }
    }
  }, []);

  const handleFocusGame = useCallback(
    (title: string, store: StoreKind, appId: string, imagePath?: string | null) => {
      const nextFocus: FocusGameTarget = { title, store, appId, imagePath };
      lastFocusRef.current = nextFocus;
      const nextKey = `${store}:${appId}`;
      setFocusedGameKey((prev) => (prev === nextKey ? prev : nextKey));
      if (focusDebounceRef.current !== null) {
        window.clearTimeout(focusDebounceRef.current);
      }
      focusDebounceRef.current = window.setTimeout(() => {
        focusDebounceRef.current = null;
        void applyFocusAmbient(nextFocus);
      }, 90);
    },
    [applyFocusAmbient],
  );

  useEffect(() => {
    return () => {
      if (focusDebounceRef.current !== null) {
        window.clearTimeout(focusDebounceRef.current);
      }
    };
  }, []);

  const gamepad = useGamepad(
    (action) => {
      if (ritualDevice) return false;

      if (quitConfirmJobs !== null) {
        if (action === "cancel" && !cancellingForQuit) {
          setQuitConfirmJobs(null);
          return true;
        }
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          moveSpatialFocus(action);
          return true;
        }
        if (action === "confirm") {
          activateFocusedElement();
          return true;
        }
        return true;
      }

      if (action === "scroll_up") {
        scrollActiveScope(-110);
        return true;
      }
      if (action === "scroll_down") {
        scrollActiveScope(110);
        return true;
      }

      if (drawerMode) {
        if (action === "cancel") {
          const activeEl =
            typeof document !== "undefined" && document.activeElement instanceof HTMLElement
              ? document.activeElement
              : null;
          if (
            activeEl &&
            (activeEl.tagName === "INPUT" ||
              activeEl.tagName === "TEXTAREA" ||
              activeEl.tagName === "SELECT")
          ) {
            activeEl.blur();
            return true;
          }
          setDrawerMode(null);
          return true;
        }
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          moveSpatialFocus(action);
          return true;
        }
        if (action === "confirm") {
          activateFocusedElement();
          return true;
        }
        return true;
      }

      if (action === "cancel") {
        if (activeSection === "library" && libraryOverlayOpen) {
          setGamepadBackSeq((s) => s + 1);
          return true;
        }
        return false;
      }
      if (action === "confirm" && activeSection === "library" && !libraryOverlayOpen) {
        setGamepadTriggerSeq((s) => s + 1);
        return true;
      }
      if (!libraryOverlayOpen) {
        if (action === "lb") {
          navigateToSection((cur) => {
            const idx = NAV_ORDER.indexOf(cur);
            return NAV_ORDER[(idx - 1 + NAV_ORDER.length) % NAV_ORDER.length];
          });
          return true;
        }
        if (action === "rb") {
          navigateToSection((cur) => {
            const idx = NAV_ORDER.indexOf(cur);
            return NAV_ORDER[(idx + 1) % NAV_ORDER.length];
          });
          return true;
        }
        if (action === "search") {
          const input = document.querySelector<HTMLInputElement>(
            'main input[type="search"], main input[type="text"]',
          );
          if (input) {
            input.focus({ preventScroll: true });
            return true;
          }
          return false;
        }
        if (action === "up" || action === "down" || action === "left" || action === "right") {
          moveSpatialFocus(action);
          return true;
        }
        if (action === "confirm") {
          return activateFocusedElement();
        }
      }
      return false;
    },
    { priority: 0, enabled: uiMode === "desktop" },
  );

  useEffect(() => {
    if (
      (drawerMode || quitConfirmJobs !== null) &&
      typeof document !== "undefined" &&
      document.documentElement.dataset.inputMode === "gamepad"
    ) {
      window.requestAnimationFrame(() => {
        focusFirstInScope();
      });
    }
  }, [drawerMode, quitConfirmJobs]);

  // Global Ctrl+Shift+M mode toggle + desktop Q/E tab switching + Esc drawer dismissal
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.shiftKey && (e.key === "M" || e.key === "m")) {
        e.preventDefault();
        handleSetUiMode(uiMode === "console" ? "desktop" : "console");
        return;
      }
      if (uiMode !== "desktop") return;
      const target = e.target as HTMLElement | null;
      const isTyping =
        target?.tagName === "INPUT" ||
        target?.tagName === "TEXTAREA" ||
        target?.tagName === "SELECT";
      if (e.key === "Escape" && quitConfirmJobs !== null && !cancellingForQuit) {
        e.preventDefault();
        setQuitConfirmJobs(null);
        return;
      }
      if (e.key === "Escape" && drawerMode && quitConfirmJobs === null) {
        e.preventDefault();
        setDrawerMode(null);
        return;
      }
      if (isTyping || drawerMode || ritualDevice || libraryOverlayOpen || quitConfirmJobs !== null) {
        return;
      }
      if (e.key === "q" || e.key === "Q") {
        e.preventDefault();
        navigateToSection((cur) => {
          const idx = NAV_ORDER.indexOf(cur);
          return NAV_ORDER[(idx - 1 + NAV_ORDER.length) % NAV_ORDER.length];
        });
      } else if (e.key === "e" || e.key === "E") {
        e.preventDefault();
        navigateToSection((cur) => {
          const idx = NAV_ORDER.indexOf(cur);
          return NAV_ORDER[(idx + 1) % NAV_ORDER.length];
        });
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    uiMode,
    handleSetUiMode,
    drawerMode,
    ritualDevice,
    libraryOverlayOpen,
    quitConfirmJobs,
    cancellingForQuit,
    navigateToSection,
  ]);

  useEffect(() => {
    dynamicAmbientRef.current = settings.dynamicAmbientLighting;
    if (!settings.dynamicAmbientLighting) {
      ambientSeqRef.current += 1;
      applyAmbientPalette(DEFAULT_AMBIENT_PALETTE, false);
      return;
    }
    void applyFocusAmbient(lastFocusRef.current);
  }, [settings.dynamicAmbientLighting, applyFocusAmbient]);

  const staggerEnrichTimerRef = useRef<number | null>(null);

  const bootstrapApp = useCallback(async () => {
    try {
      setIpcError(null);
      if (!cachedPrefetchStartedRef.current) {
        cachedPrefetchStartedRef.current = true;
        void getCachedGroupedLibrary()
          .then((cached) => {
            if (Array.isArray(cached) && cached.length > 0) {
              setGroupedGames((prev) => (prev.length === 0 ? cached : prev));
            }
          })
          .catch(() => {});
      }
      const refreshPromise = refreshLibrary(false);
      const devicesPromise = refreshDevices();
      const [info, loadedSettings, launchRestore] = await Promise.all([
        getAppInfo(),
        getSettings(),
        consumeLaunchRestoreIntent(),
      ]);
      setAppInfo(info);
      setAppLanguage(normalizeAppLanguage(loadedSettings.language));
      setSettings(loadedSettings);
      void getNativeGamepadState()
        .then((st) => gamepadEngine.setNativeState(st))
        .catch(() => {});
      if (launchRestore?.sourcePath) {
        setSelectedSourceForRestore(launchRestore.sourcePath);
        setSelectedTargetForRestore(launchRestore.destinationDir ?? "");
        setDrawerMode("restore");
      }
      await Promise.all([refreshPromise, devicesPromise]);
      if (!enrichedOnceRef.current) {
        enrichedOnceRef.current = true;
        staggerEnrichTimerRef.current = window.setTimeout(() => {
          staggerEnrichTimerRef.current = null;
          void triggerMetadataSync(false);
        }, 1500);
      }
    } catch (err) {
      if (!libraryRefreshInFlightRef.current) {
        setLoadingGames(false);
      }
      setIpcError(err instanceof Error ? err.message : String(err));
    }
  }, [refreshDevices, refreshLibrary, triggerMetadataSync]);

  useEffect(() => {
    let mounted = true;
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    const flushPendingMetadata = () => {
      metaFlushTimerRef.current = null;
      if (disposed) return;
      const syncState = pendingSyncRef.current;
      if (syncState) {
        pendingSyncRef.current = null;
        setMetadataSync(syncState);
      }
      if (pendingMetaRef.current.size > 0) {
        const batch = new Map(pendingMetaRef.current);
        pendingMetaRef.current.clear();
        const invalidatedPaths: Array<string | null | undefined> = [];
        for (const [k, nextMeta] of batch.entries()) {
          artworkLookupCacheRef.current.delete(k);
          invalidatedPaths.push(
            nextMeta.coverPath,
            nextMeta.heroPath,
            nextMeta.logoPath,
            nextMeta.iconPath,
          );
        }
        invalidateArtworkPaths(invalidatedPaths);
        invalidateAmbientPalettePaths(invalidatedPaths);
        setGroupedGames((prev) => patchGroupedMetadataDiff(prev, batch));
        if (!syncState || !syncState.syncing) {
          invalidatePlannerCache();
        }
      }
    };

    const register = async <T,>(event: string, cb: (payload: T) => void) => {
      const un = await subscribeEvent<T>(event, (payload) => {
        if (!disposed) cb(payload);
      });
      if (disposed) {
        if (typeof un === "function") un();
      } else if (typeof un === "function") {
        unlisteners.push(un);
      }
    };

    void (async () => {
      let timeout: ReturnType<typeof setTimeout> | undefined;
      try {
        const subscription = register(IPC_EVENTS.INSTALLED_SCAN_PARTIAL, () => {
          if (!libraryRefreshInFlightRef.current) return;
          const sequence = libraryRefreshSequenceRef.current;
          void getGroupedLibrary(false).then((groups) => {
            if (!disposed && libraryRefreshInFlightRef.current && sequence === libraryRefreshSequenceRef.current) {
              setGroupedGames((previous) => mergeGroupedLibraryDiff(previous, groups));
            }
          }).catch((error) => {
            if (!disposed && libraryRefreshInFlightRef.current && sequence === libraryRefreshSequenceRef.current) {
              setIpcError(error instanceof Error ? error.message : String(error));
            }
          });
        }).catch((error) => {
          console.error("Could not subscribe to installed game scan progress:", error);
        });
        await Promise.race([
          subscription,
          new Promise<void>((resolve) => { timeout = setTimeout(resolve, 250); }),
        ]);
      } finally {
        if (timeout !== undefined) clearTimeout(timeout);
      }
      if (mounted) await bootstrapApp();
    })();

    void register<StorageDeviceDto>(IPC_EVENTS.MEDIA_MOUNTED, (dev) => {
      plannerCache.invalidateAll();
      void refreshDevices().then(() => {
        setPlannerCacheVersion((v) => v + 1);
      });
      if (
        dev &&
        (dev.manifest ||
          (dev.manifests && dev.manifests.length > 0) ||
          (dev.vault && dev.vault.games.length > 0))
      ) {
        triggerFeedback("media_lock_in", { skipSound: true });
        setRitualDevice(dev);
      }
    });
    void register<MediaRemovedPayload>(IPC_EVENTS.MEDIA_REMOVED, () => {
      plannerCache.invalidateAll();
      void refreshDevices().then(() => {
        setPlannerCacheVersion((v) => v + 1);
      });
    });
    void register<ReconcileShelfResult>(IPC_EVENTS.SHELF_RECONCILED, () => {
      plannerCache.invalidateAll();
      void Promise.all([refreshLibrary(), refreshDevices()]).then(() => {
        setPlannerCacheVersion((v) => v + 1);
      });
    });
    void register<ConfirmQuitActiveJobPayload>(
      IPC_EVENTS.CONFIRM_QUIT_ACTIVE_JOB,
      (payload) => {
        setCancellingForQuit(false);
        setQuitConfirmJobs(Math.max(1, payload?.activeJobCount ?? 1));
      },
    );
    void register<JobProgressEvent>(IPC_EVENTS.ARCHIVE_PROGRESS, (ev) => {
      setArchiveJob((prev) =>
        prev && prev.jobId === ev.jobId ? { ...prev, progress: ev } : prev,
      );
    });
    void register<JobProgressEvent>(IPC_EVENTS.RESTORE_PROGRESS, (ev) => {
      setRestoreJob((prev) =>
        prev && prev.jobId === ev.jobId ? { ...prev, progress: ev } : prev,
      );
    });
    void register<VolumeSwapEvent>(IPC_EVENTS.VOLUME_SWAP_REQUIRED, (ev) => {
      setRestoreJob((prev) =>
        prev && prev.jobId === ev.jobId ? { ...prev, swapPrompt: ev } : prev,
      );
    });
    void register<JobFinishedPayload<PackResult | VaultPackResult | RestoreResult>>(
      IPC_EVENTS.JOB_FINISHED,
      (ev) => {
        if (archiveJobRef.current?.jobId === ev.jobId) {
          const payload = ev.result as PackResult | VaultPackResult;
          const isSingle = isPackResult(payload);
          setArchiveJob((prev) =>
            prev && prev.jobId === ev.jobId
              ? {
                  ...prev,
                  status: "completed",
                  cancelling: false,
                  singleResult: isSingle ? payload : null,
                  vaultResult: isSingle ? null : payload,
                }
              : prev,
          );
          plannerCache.invalidateAll();
          triggerFeedback("action_complete");
          void Promise.all([refreshLibrary(), refreshDevices()]).then(() => {
            setPlannerCacheVersion((v) => v + 1);
          });
          return;
        }
        if (restoreJobRef.current?.jobId === ev.jobId) {
          const res = ev.result as RestoreResult;
          setRestoreJob((prev) =>
            prev && prev.jobId === ev.jobId
              ? {
                  ...prev,
                  status: "completed",
                  cancelling: false,
                  swapPrompt: null,
                  result: res,
                }
              : prev,
          );
          plannerCache.invalidateAll();
          triggerFeedback("action_complete");
          void Promise.all([
            getSettings().then(setSettings).catch(() => {}),
            refreshLibrary(true),
          ]).then(() => {
            setPlannerCacheVersion((v) => v + 1);
          });
        }
      },
    );
    void register<JobErrorPayload>(IPC_EVENTS.JOB_ERROR, (ev) => {
      // User-initiated cancellation is not an error: just dismiss the job.
      if (/^operation cancelled$/i.test(ev.error.trim())) {
        if (archiveJobRef.current?.jobId === ev.jobId) {
          setArchiveJob(null);
        } else if (restoreJobRef.current?.jobId === ev.jobId) {
          setRestoreJob(null);
        }
        return;
      }
      if (archiveJobRef.current?.jobId === ev.jobId) {
        setArchiveJob((prev) =>
          prev && prev.jobId === ev.jobId
            ? { ...prev, status: "error", cancelling: false, error: ev.error }
            : prev,
        );
        return;
      }
      if (restoreJobRef.current?.jobId === ev.jobId) {
        setRestoreJob((prev) =>
          prev && prev.jobId === ev.jobId
            ? {
                ...prev,
                status: "error",
                cancelling: false,
                swapPrompt: null,
                error: ev.error,
              }
            : prev,
        );
      }
    });
    void register<AccountSyncProgress>(IPC_EVENTS.ACCOUNT_SYNC_PROGRESS, (ev) => {
      setAccountSyncProgress((prev) => {
        if (ev.stage === "done" || ev.stage === "error") {
          const next = { ...prev };
          delete next[ev.store];
          return next;
        }
        return { ...prev, [ev.store]: ev };
      });
    });
    void register<MetadataUpdatedPayload>(IPC_EVENTS.METADATA_UPDATED, (ev) => {
      pendingMetaRef.current.set(ev.gameKey, ev.metadata);
      pendingSyncRef.current = {
        syncing: ev.completed < ev.total,
        completed: ev.completed,
        total: ev.total,
      };
      if (ev.completed >= ev.total) {
        if (metaFlushTimerRef.current !== null) {
          window.clearTimeout(metaFlushTimerRef.current);
        }
        flushPendingMetadata();
      } else if (metaFlushTimerRef.current === null) {
        metaFlushTimerRef.current = window.setTimeout(flushPendingMetadata, 200);
      }
    });
    void register<GamepadStatePayload>(IPC_EVENTS.GAMEPAD_STATE, (payload) => {
      gamepadEngine.setNativeState(payload);
    });
    void register<GamepadActionPayload>(IPC_EVENTS.GAMEPAD_ACTION, (payload) => {
      gamepadEngine.handleNativeAction(payload);
    });
    void register<GamepadScrollPayload>(IPC_EVENTS.GAMEPAD_SCROLL, (payload) => {
      gamepadEngine.handleNativeScroll(payload);
    });

      return () => {
        mounted = false;
        disposed = true;
        if (staggerEnrichTimerRef.current !== null) {
          window.clearTimeout(staggerEnrichTimerRef.current);
          staggerEnrichTimerRef.current = null;
          enrichedOnceRef.current = false;
        }
        if (metaFlushTimerRef.current !== null) {
          window.clearTimeout(metaFlushTimerRef.current);
          metaFlushTimerRef.current = null;
        }
        for (const un of unlisteners) {
          un();
        }
      };
    }, [bootstrapApp, invalidatePlannerCache, plannerCache, refreshDevices, refreshLibrary]);

  useEffect(() => {
    if (typeof document === "undefined") return;
    let wasHidden = document.visibilityState === "hidden";
    void setWindowVisibility(!wasHidden);

    const onVisibilityChange = () => {
      const visible = document.visibilityState === "visible";
      void setWindowVisibility(visible);
      if (visible && wasHidden && isTauriRuntime()) {
        void refreshDevices();
      }
      wasHidden = !visible;
    };

    document.addEventListener("visibilitychange", onVisibilityChange);
    return () => {
      document.removeEventListener("visibilitychange", onVisibilityChange);
    };
  }, [refreshDevices]);

  const handleRefreshLibrary = useCallback(() => {
    invalidatePlannerCache();
    void refreshLibrary(true);
  }, [invalidatePlannerCache, refreshLibrary]);

  const handleSyncMetadata = useCallback(() => {
    void triggerMetadataSync(true);
  }, [triggerMetadataSync]);

  const handleClearMetadataCache = useCallback(
    async (includeLocked = true): Promise<ClearMetadataCacheResult> => {
      await pauseScreenshots();
      let cleared = false;
      try {
        const res = await clearMetadataCache(includeLocked);
        cleared = true;
        clearConsoleScreenshotCache();
        clearArtworkCache();
        clearAmbientPaletteCache();
        artworkLookupCacheRef.current.clear();
        invalidatePlannerCache();
        await refreshLibrary();
        void triggerMetadataSync(true);
        return res;
      } finally {
        resumeScreenshots(cleared);
      }
    },
    [invalidatePlannerCache, refreshLibrary, triggerMetadataSync, pauseScreenshots, resumeScreenshots],
  );

  const handleArchiveGame = useCallback(
    (game: GameEntry) => {
      if (!isStoreArchivable(game.store)) return;
      if (archiveJobRef.current && archiveJobRef.current.status !== "running") {
        setArchiveJob(null);
      }
      setSelectedGameForArchive(game);
      handleFocusGame(game.title, game.store, game.storeAppId);
      setDrawerMode("archive");
    },
    [handleFocusGame],
  );

  const handleOpenArchiveDrawer = useCallback(() => {
    if (archiveJobRef.current && archiveJobRef.current.status !== "running") {
      setArchiveJob(null);
    }
    setDrawerMode("archive");
  }, []);

  const handleRestoreArchivePath = useCallback((path: string) => {
    if (restoreJobRef.current && restoreJobRef.current.status !== "running") {
      setRestoreJob(null);
    }
    setSelectedSourceForRestore(path);
    setSelectedTargetForRestore("");
    setDrawerMode("restore");
  }, []);

  const handleOpenBackgroundArchive = useCallback(() => {
    const cur = archiveJobRef.current;
    if (cur?.kind === "single" && cur.game) {
      setSelectedGameForArchive(cur.game);
    }
    setDrawerMode("archive");
  }, []);

  const handleOpenBackgroundRestore = useCallback(() => {
    const cur = restoreJobRef.current;
    if (cur?.sourcePath) {
      setSelectedSourceForRestore(cur.sourcePath);
    }
    setDrawerMode("restore");
  }, []);

  const archiveJobController = useMemo<ArchiveJobController>(
    () => ({
      job: archiveJob,
      onJobStarted: ({ jobId, kind, label, game }) => {
        setArchiveJob({
          jobId,
          kind,
          label,
          game,
          status: "running",
          cancelling: false,
          progress: null,
          singleResult: null,
          vaultResult: null,
          error: null,
        });
      },
      onCancelJob: (jobId) => {
        setArchiveJob((prev) =>
          prev && prev.jobId === jobId ? { ...prev, cancelling: true } : prev,
        );
        void cancelJob(jobId);
      },
      onClearFinished: () => {
        setArchiveJob((prev) => (prev?.status === "running" ? prev : null));
      },
    }),
    [archiveJob],
  );

  const restoreJobController = useMemo<RestoreJobController>(
    () => ({
      job: restoreJob,
      onJobStarted: ({ jobId, label, sourcePath }) => {
        setRestoreJob({
          jobId,
          label,
          sourcePath,
          status: "running",
          cancelling: false,
          progress: null,
          swapPrompt: null,
          result: null,
          error: null,
        });
      },
      onCancelJob: (jobId) => {
        setRestoreJob((prev) =>
          prev && prev.jobId === jobId ? { ...prev, cancelling: true } : prev,
        );
        void cancelJob(jobId);
      },
      onSwapConfirmed: () => {
        setRestoreJob((prev) => (prev ? { ...prev, swapPrompt: null } : prev));
      },
      onClearFinished: () => {
        setRestoreJob((prev) => (prev?.status === "running" ? prev : null));
      },
    }),
    [restoreJob],
  );

  const handleMetadataUpdated = useCallback((meta: GameRichMetadata) => {
    artworkLookupCacheRef.current.delete(meta.gameKey);
    const paths = [meta.coverPath, meta.heroPath, meta.logoPath, meta.iconPath];
    invalidateArtworkPaths(paths);
    invalidateAmbientPalettePaths(paths);
    const batch = new Map([[meta.gameKey, meta]]);
    setGroupedGames((prev) => patchGroupedMetadataDiff(prev, batch));
    invalidatePlannerCache();
  }, [invalidatePlannerCache]);

  const handleSplitDuplicateCopy = useCallback(
    async (gameKey: string) => {
      await unmergeDuplicateCopy(gameKey);
      await refreshLibrary();
    },
    [refreshLibrary],
  );

  const handlePrintBoxArt = useCallback(
    (game: UnifiedGameEntry, existingDesignId?: string | null) => {
      setSelectedPrintGame(game);
      setSelectedPrintDesignId(existingDesignId ?? null);
      setPrintStudioOrigin(activeSectionRef.current === "shelf" ? "shelf" : "other");
      navigateToSection("print");
    },
    [navigateToSection],
  );

  const activeAccountSync = useMemo(() => {
    const vals = Object.values(accountSyncProgress).filter(
      (v): v is AccountSyncProgress => Boolean(v && v.stage !== "done" && v.stage !== "error"),
    );
    return vals[0] ?? null;
  }, [accountSyncProgress]);

  return (
    <ThemeRuntimeContext.Provider value={themeRuntimeContextValue}>
      <ThemeBackgroundLayer
        runtime={themePackageRuntime}
        surface={uiMode}
        enabled={activeAppearance.codeThemesEnabled}
        safeMode={activeAppearance.themeSafeMode}
        motion={activeThemeSelection.motion}
      />
      {uiMode === "console" ? (
        <ConsoleShell
          appInfo={appInfo}
          settings={settings}
          groupedGames={groupedGames}
          unifiedGames={unifiedGames}
          devices={devices}
          loadingGames={loadingGames}
          filters={libraryFilters}
          setFilters={setLibraryFilters}
          hasGamepad={gamepad.hasGamepad}
          controllerFamily={gamepad.controllerFamily}
          restoreJob={restoreJob}
          restoreJobController={restoreJobController}
          restoreDrawerOpen={drawerMode === "restore"}
          restoreSourcePath={selectedSourceForRestore}
          restoreTargetDir={selectedTargetForRestore}
          externalOverlayBlocked={Boolean(ritualDevice || quitConfirmJobs !== null)}
          onOpenRestore={handleRestoreArchivePath}
          onCloseRestore={() => setDrawerMode(null)}
          onRestoreCompleted={() => {
            void getSettings().then(setSettings).catch(() => {});
            void refreshLibrary(true);
          }}
          onFocusGame={handleFocusGame}
          onRefreshLibrary={handleRefreshLibrary}
          onPersonalDataSaved={(copies) => setGroupedGames((previous) => patchGroupedPersonalData(previous, copies))}
          onRefreshDevices={() => void refreshDevices()}
          onUpdateSettings={persistSettingsPatch}
          onSettingsSaved={(updated) => {
            setSettings(updated);
            void refreshDevices();
            void refreshLibrary();
          }}
          onToggleFullscreen={handleToggleConsoleFullscreen}
          onExitConsoleMode={() => handleSetUiMode("desktop")}
        />
      ) : (
        <div data-cs-part="shell" className="cold-ambient-shell flex min-h-screen flex-col bg-[color:var(--surface-base)] text-[color:var(--text-primary)]">
          <a
            href="#main-content"
            className="sr-only focus:not-sr-only focus:fixed focus:left-4 focus:top-4 focus:z-[60] focus:rounded-sm focus:border focus:border-amber-400 focus:bg-[color:var(--surface-base)] focus:px-3 focus:py-2 focus:text-xs focus:font-bold focus:text-amber-300"
          >
            {t("a11y.skipToMain")}
          </a>
          <div role="status" aria-live="polite" aria-atomic="true" className="sr-only">
            {t("a11y.sectionChanged", { section: t(`nav.${activeSection}`) })}
          </div>
          <div
            aria-hidden="true"
            className="cold-ambient-wash pointer-events-none fixed inset-x-0 top-0 z-0 h-72"
          />

          <TopConsoleBar
            activeSection={activeSection}
            onSelect={navigateToSection}
            eligibleDriveCount={eligibleDriveCount}
            metadataSync={metadataSync}
            accountSync={activeAccountSync}
            archiveJob={archiveJob}
            restoreJob={restoreJob}
            onOpenArchiveJob={handleOpenBackgroundArchive}
            onOpenRestoreJob={handleOpenBackgroundRestore}
            onEnterConsoleMode={() => handleSetUiMode("console")}
            appInfo={appInfo}
          />

          <main id="main-content" data-cs-part="main" tabIndex={-1} className={`relative mx-auto w-full max-w-7xl flex-1 space-y-5 px-5 pb-16 pt-5 focus:outline-none ${libraryOverlayOpen ? "z-40" : "z-10"}`}>
            <UpdateNotice includeBetaUpdates={settings.includeBetaUpdates ?? false} />
            {ipcError && (
              <div
                role="alert"
                className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-rose-500/40 bg-rose-500/10 px-4 py-3 text-xs text-rose-200"
              >
                <div>
                  <p className="font-semibold text-rose-100">{t("common.ipcBridgeError")}</p>
                  <p className="mt-0.5 font-mono text-[11px] text-rose-300/90">{ipcError}</p>
                </div>
                <button
                  type="button"
                  onClick={() => void bootstrapApp()}
                  className="rounded-sm border border-rose-400/50 bg-rose-500/20 px-3 py-1.5 font-semibold text-rose-100 hover:bg-rose-500/30"
                >
                  {t("common.retry")}
                </button>
              </div>
            )}
            <div data-cs-part="section-banner" className="flex flex-wrap items-baseline justify-between gap-2 border-b border-white/[0.06] pb-3">
              <h1 className="text-lg font-bold tracking-tight text-white">
                {t(`views.${activeSection}.title`)}
              </h1>
              <p className="text-xs text-zinc-400">{t(`views.${activeSection}.subtitle`)}</p>
            </div>

            {activeSection === "library" && (
              <ErrorBoundary key="library" viewName={t("nav.library")}>
                <LibraryView
                  filters={libraryFilters}
                  setFilters={setLibraryFilters}
                  groupedGames={groupedGames}
                  viewMode={settings.libraryViewMode ?? "grid"}
                  onChangeViewMode={(mode) => persistSettingsPatch({ libraryViewMode: mode })}
                  platform={appInfo?.platform}
                  stats={catalogStats}
                  loading={loadingGames}
                  soundEnabled={settings.uiSoundEffects}
                  dynamicAmbientLighting={settings.dynamicAmbientLighting}
                  metadataSyncing={metadataSync.syncing}
                  linkedAccountsCount={settings.linkedAccounts.filter((a) => a.linked).length}
                  onOpenAccountsSettings={() => {
                    setSettingsTab("accounts");
                    navigateToSection("settings");
                  }}
                  onRefresh={handleRefreshLibrary}
                  onSyncMetadata={handleSyncMetadata}
                  onArchiveGame={handleArchiveGame}
                  onOpenArchiveDrawer={handleOpenArchiveDrawer}
                  onFocusGame={handleFocusGame}
                  onRestoreArchivePath={handleRestoreArchivePath}
                  onInspectMediaPath={(path) => {
                    setInitialInspectPath(path);
                    navigateToSection("media");
                  }}
                  onPrintBoxArt={handlePrintBoxArt}
                  onMetadataMatched={handleMetadataUpdated}
                  onPersonalDataSaved={(copies) => setGroupedGames((previous) => patchGroupedPersonalData(previous, copies))}
                  onSplitDuplicateCopy={handleSplitDuplicateCopy}
                  gamepadTriggerSeq={gamepadTriggerSeq}
                  gamepadBackSeq={gamepadBackSeq}
                  gamepadEnabled={!drawerMode && !ritualDevice && quitConfirmJobs === null}
                  onDetailOpenChange={setLibraryOverlayOpen}
                />
              </ErrorBoundary>
            )}

            {activeSection === "shelf" && (
              <ErrorBoundary key="shelf" viewName={t("nav.shelf")}>
                <ShelfView
                  games={unifiedGames}
                  soundEnabled={settings.uiSoundEffects}
                  dynamicAmbientLighting={settings.dynamicAmbientLighting}
                  designsVersion={shelfDesignVersion}
                  onFocusGame={handleFocusGame}
                  onRestoreArchivePath={handleRestoreArchivePath}
                  onPrintBoxArt={handlePrintBoxArt}
                  onInspectMediaPath={(path) => {
                    setInitialInspectPath(path);
                    navigateToSection("media");
                  }}
                  onShelfChanged={() => {
                    invalidatePlannerCache();
                    void refreshLibrary();
                    void refreshDevices();
                  }}
                  gamepadEnabled={!drawerMode && !ritualDevice && quitConfirmJobs === null}
                />
              </ErrorBoundary>
            )}

            {activeSection === "media" && (
              <ErrorBoundary key="media" viewName={t("nav.media")}>
                <MediaView
                  devices={devices}
                  installedGames={archivableInstalledGames}
                  defaultCompressionLevel={settings.defaultCompressionLevel}
                  initialInspectPath={initialInspectPath}
                  onRefresh={() => void refreshDevices()}
                  onRestorePath={handleRestoreArchivePath}
                  onPreviewRitual={(dev) => setRitualDevice(dev)}
                  onArchiveDeleted={() => {
                    invalidatePlannerCache();
                    void refreshDevices();
                    void refreshLibrary();
                  }}
                />
              </ErrorBoundary>
            )}

            {activeSection === "print" && (
              <ErrorBoundary key="print" viewName={t("nav.print")}>
                <PrintStudioView
                  games={unifiedGames}
                  defaultOutputDir={settings.printOutputDir ?? ""}
                  initialGame={selectedPrintGame}
                  initialDesignId={selectedPrintDesignId}
                  onReturnToShelf={
                    printStudioOrigin === "shelf"
                      ? () => {
                          setPrintStudioOrigin("other");
                          navigateToSection("shelf");
                        }
                      : undefined
                  }
                  onDesignsChanged={() => setShelfDesignVersion((v) => v + 1)}
                  onGameMetadataResolved={handleMetadataUpdated}
                />
              </ErrorBoundary>
            )}

            {activeSection === "settings" && (
              <ErrorBoundary key="settings" viewName={t("nav.settings")}>
                <SettingsView
                  appInfo={appInfo}
                  settings={settings}
                  initialTab={settingsTab}
                  accountSyncProgress={accountSyncProgress}
                  onSettingsSaved={(updated) => {
                    setSettings(updated);
                    invalidatePlannerCache();
                    void refreshDevices();
                    void refreshLibrary();
                  }}
                  onUiModeChange={handleSetUiMode}
                  onLibraryChanged={() => {
                    invalidatePlannerCache();
                    void refreshLibrary();
                  }}
                  onRefreshMetadata={() => void triggerMetadataSync(true)}
                  onClearMetadataCache={handleClearMetadataCache}
                />
              </ErrorBoundary>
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
              className="fixed inset-0 z-40 flex justify-end overscroll-contain bg-black/75"
            >
              <div ref={drawerRef} className="flex h-full w-full max-w-4xl flex-col border-l border-white/15 bg-[#0D0F14] shadow-2xl">
                <div className="flex items-center justify-between gap-4 border-b border-white/[0.08] bg-[color:var(--surface-base)] px-6 py-4">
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
                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-white/20 bg-[color:var(--surface-plate)] px-3 py-1.5 font-mono text-xs font-semibold text-zinc-100 shadow-xs transition-all duration-150 hover:border-amber-400 hover:bg-amber-500/15 hover:text-white active:translate-y-px"
                  >
                    <X className="h-3.5 w-3.5" aria-hidden="true" />
                    {(drawerMode === "archive" && archiveJob?.status === "running") ||
                    (drawerMode === "restore" && restoreJob?.status === "running")
                      ? t("drawer.minimizeToBackground")
                      : t("drawer.close")}
                  </button>
                </div>

                <div className="flex-1 overflow-y-auto overscroll-contain p-6 pb-16">
                  <ErrorBoundary
                    key={drawerMode}
                    viewName={drawerMode === "archive" ? t("views.archive.title") : t("views.restore.title")}
                  >
                    {drawerMode === "archive" ? (
                      <ArchiveWizard
                        games={archivableInstalledGames}
                        devices={devices}
                        archiveFolders={settings.archiveFolders}
                        selectedGame={selectedGameForArchive}
                        defaultCompressionLevel={settings.defaultCompressionLevel}
                        onRefreshDevices={refreshDevices}
                        onSelectGame={(game) => {
                          setSelectedGameForArchive(game);
                          if (game) handleFocusGame(game.title, game.store, game.storeAppId);
                        }}
                        onBackToLibrary={() => {
                          setDrawerMode(null);
                          navigateToSection("library");
                        }}
                        onArchivedSuccess={() => {
                          invalidatePlannerCache();
                          void refreshLibrary();
                        }}
                        jobController={archiveJobController}
                        plannerCache={plannerCache}
                        plannerCacheVersion={plannerCacheVersion}
                      />
                    ) : (
                      <RestoreWizard
                        initialSourcePath={selectedSourceForRestore}
                        initialTargetDir={selectedTargetForRestore}
                        isElevated={Boolean(appInfo?.isElevated)}
                        platform={appInfo?.platform}
                        onRestoreCompleted={() => {
                          void getSettings().then(setSettings).catch(() => {});
                          void refreshLibrary(true);
                        }}
                        jobController={restoreJobController}
                      />
                    )}
                  </ErrorBoundary>
                </div>
              </div>
            </div>
          )}

          <BackgroundJobsDock
            archiveJob={archiveJob}
            restoreJob={restoreJob}
            drawerMode={drawerMode}
            onOpenArchive={handleOpenBackgroundArchive}
            onOpenRestore={handleOpenBackgroundRestore}
            onDismissArchive={() => setArchiveJob(null)}
            onDismissRestore={() => setRestoreJob(null)}
          />

          <ConsoleHudFooter
            inputMode={inputMode}
            hasGamepad={gamepad.hasGamepad}
            appInfo={appInfo}
          />
        </div>
      )}

      {ritualDevice && (
        <MediaRitualOverlay
          device={ritualDevice}
          games={unifiedGames}
          soundEnabled={settings.uiSoundEffects}
          onRestore={(mountPath) => {
            setSelectedSourceForRestore(mountPath);
            setSelectedTargetForRestore("");
            setRitualDevice(null);
            setDrawerMode("restore");
          }}
          onVerifyHealth={(mountPath) => {
            setInitialInspectPath(mountPath);
            setRitualDevice(null);
            if (uiMode === "console") {
              handleSetUiMode("desktop");
            }
            navigateToSection("media");
          }}
          onDismiss={() => setRitualDevice(null)}
        />
      )}

      {quitConfirmJobs !== null && (
        <div
          role="alertdialog"
          aria-modal="true"
          data-coldshelf-protected="true"
          aria-labelledby="quit-guard-title"
          aria-describedby="quit-guard-desc"
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-4 backdrop-blur-xs"
        >
          <div ref={quitDialogRef} className="w-full max-w-md rounded-md border border-amber-500/40 bg-[#12151C] p-6 shadow-2xl">
            <div className="flex items-start gap-3">
              <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-md border border-amber-500/40 bg-amber-500/15 text-amber-400">
                <AlertTriangle className="h-5 w-5" aria-hidden="true" />
              </div>
              <div className="min-w-0 flex-1">
                <h2 id="quit-guard-title" className="text-base font-bold text-white">
                  {t("quitGuard.title")}
                </h2>
                <p className="mt-1 inline-flex items-center rounded-sm border border-amber-500/30 bg-amber-500/10 px-2 py-0.5 font-mono text-[11px] font-semibold text-amber-300">
                  {t("quitGuard.activeCount", { count: quitConfirmJobs })}
                </p>
                <p id="quit-guard-desc" className="mt-3 text-sm leading-relaxed text-zinc-300">
                  {t("quitGuard.message")}
                </p>
              </div>
            </div>
            <div className="mt-6 flex flex-wrap justify-end gap-2.5">
              <button
                type="button"
                disabled={cancellingForQuit}
                onClick={() => setQuitConfirmJobs(null)}
                className="rounded-sm border border-white/15 bg-[#1B1F2A] px-4 py-2 text-xs font-semibold text-zinc-200 hover:border-amber-400 hover:text-white disabled:opacity-50"
              >
                {t("quitGuard.keepRunning")}
              </button>
              <button
                type="button"
                disabled={cancellingForQuit}
                onClick={() => {
                  setCancellingForQuit(true);
                  void cancelActiveJobsAndQuit().catch(() => {
                    setCancellingForQuit(false);
                  });
                }}
                className="rounded-sm border border-rose-500/60 bg-rose-600/85 px-4 py-2 text-xs font-semibold text-white hover:bg-rose-500 disabled:opacity-50"
              >
                {cancellingForQuit ? t("quitGuard.cancelling") : t("quitGuard.cancelAndQuit")}
              </button>
            </div>
          </div>
        </div>
      )}
    </ThemeRuntimeContext.Provider>
  );
}

export default App;
