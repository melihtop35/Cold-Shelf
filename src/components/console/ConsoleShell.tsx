import { X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useFocusTrap } from "../../hooks/useFocusTrap";
import { useGamepad } from "../../hooks/useGamepad";
import { useScrollLock } from "../../hooks/useScrollLock";
import type { BackgroundRestoreJob } from "../../types/backgroundJobs";
import type {
  AppInfo,
  AppSettings,
  ConsoleViewMode,
  GroupedGameEntry,
  PersonalGameCopy,
  StorageDeviceDto,
  StoreKind,
  UnifiedGameEntry,
} from "../../types/ipc";
import type { RestoreJobController } from "../../types/backgroundJobs";
import { activateFocusedElement, focusFirstInScope, moveSpatialFocus, scrollActiveScope } from "../../utils/gamepadSpatialNav";
import { triggerFeedback } from "../../utils/haptics";
import type { LibraryFilters } from "../library/types";
import { RestoreWizard } from "../RestoreWizard";
import { ConsoleActionRail, type ConsoleRailHint } from "./ConsoleActionRail";
import { ConsoleGamesView } from "./ConsoleGamesView";
import { ConsoleMediaView, extractDetectedArchives } from "./ConsoleMediaView";
import { ConsoleQuickDrawer } from "./ConsoleQuickDrawer";
import { ConsoleSettingsView } from "./ConsoleSettingsView";
import { ThemeComponentHost } from "../../theme/ThemeComponentHost";
import {
  CONSOLE_NAV_ORDER,
  ConsoleTopDeck,
  type ConsoleSection,
} from "./ConsoleTopDeck";

interface ConsoleShellProps {
  appInfo: AppInfo | null;
  settings: AppSettings;
  groupedGames: GroupedGameEntry[];
  unifiedGames: UnifiedGameEntry[];
  devices: StorageDeviceDto[];
  loadingGames: boolean;
  filters: LibraryFilters;
  setFilters: React.Dispatch<React.SetStateAction<LibraryFilters>>;
  hasGamepad: boolean;
  controllerFamily: "playstation" | "xbox" | "generic";
  restoreJob: BackgroundRestoreJob | null;
  restoreJobController: RestoreJobController;
  restoreDrawerOpen: boolean;
  restoreSourcePath: string;
  restoreTargetDir: string;
  externalOverlayBlocked: boolean;
  onOpenRestore: (archivePath: string) => void;
  onCloseRestore: () => void;
  onRestoreCompleted: () => void;
  onFocusGame: (
    title: string,
    store: StoreKind,
    appId: string,
    imagePath?: string | null,
  ) => void;
  onRefreshLibrary: () => void;
  onPersonalDataSaved: (copies: PersonalGameCopy[]) => void;
  onRefreshDevices: () => void;
  onUpdateSettings: (patch: Partial<AppSettings>) => void;
  onSettingsSaved: (settings: AppSettings) => void;
  onToggleFullscreen: () => void;
  onExitConsoleMode: () => void;
}

export function ConsoleShell({
  appInfo,
  settings,
  groupedGames,
  unifiedGames,
  devices,
  loadingGames,
  filters,
  setFilters,
  hasGamepad,
  controllerFamily,
  restoreJob,
  restoreJobController,
  restoreDrawerOpen,
  restoreSourcePath,
  restoreTargetDir,
  externalOverlayBlocked,
  onOpenRestore,
  onCloseRestore,
  onRestoreCompleted,
  onFocusGame,
  onRefreshLibrary,
  onPersonalDataSaved,
  onRefreshDevices,
  onUpdateSettings,
  onSettingsSaved,
  onToggleFullscreen,
  onExitConsoleMode,
}: ConsoleShellProps) {
  const { t } = useTranslation();
  const [section, setSection] = useState<ConsoleSection>("games");
  const [quickDrawerOpen, setQuickDrawerOpen] = useState(false);
  const [gamesOverlayOpen, setGamesOverlayOpen] = useState(false);
  const restoreModalRef = useRef<HTMLDivElement | null>(null);
  useScrollLock(restoreDrawerOpen);
  useFocusTrap(restoreModalRef, restoreDrawerOpen);

  const plugPlayCount = useMemo(
    () => extractDetectedArchives(devices, unifiedGames).length,
    [devices, unifiedGames],
  );
  const eligibleDriveCount = useMemo(
    () => devices.filter((d) => d.eligibility === "eligible_removable").length,
    [devices],
  );

  const stepSection = useCallback((delta: number) => {
    setSection((cur) => {
      const idx = CONSOLE_NAV_ORDER.indexOf(cur);
      return CONSOLE_NAV_ORDER[(idx + delta + CONSOLE_NAV_ORDER.length) % CONSOLE_NAV_ORDER.length];
    });
    triggerFeedback("tab_switch");
  }, []);

  useEffect(() => {
    if (restoreDrawerOpen) {
      window.requestAnimationFrame(() => {
        focusFirstInScope(restoreModalRef.current ?? undefined);
      });
    }
  }, [restoreDrawerOpen]);

  // Restore overlay gamepad trap inside Console Mode
  useGamepad(
    (action) => {
      const scope = restoreModalRef.current ?? undefined;
      if (action === "cancel") {
        triggerFeedback("cancel");
        onCloseRestore();
        return true;
      }
      if (action === "up" || action === "down" || action === "left" || action === "right") {
        moveSpatialFocus(action, scope);
        triggerFeedback("focus_tick");
        return true;
      }
      if (action === "confirm") {
        activateFocusedElement(scope);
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
      return true;
    },
    { priority: 92, enabled: restoreDrawerOpen && !externalOverlayBlocked },
  );

  // Global Console Mode gamepad navigation (LB/RB tabs + Options/Menu quick drawer)
  useGamepad(
    (action) => {
      if (action === "menu") {
        setQuickDrawerOpen((prev) => !prev);
        triggerFeedback("view_switch");
        return true;
      }
      if (action === "lb") {
        stepSection(-1);
        return true;
      }
      if (action === "rb") {
        stepSection(1);
        return true;
      }
      return false;
    },
    {
      priority: 10,
      enabled:
        !externalOverlayBlocked &&
        !restoreDrawerOpen &&
        !quickDrawerOpen &&
        !gamesOverlayOpen,
    },
  );

  const railHints = useMemo<ConsoleRailHint[]>(() => {
    if (quickDrawerOpen) {
      return [
        { button: "dpad", label: t("console.hints.navigate") },
        { button: "confirm", label: t("console.hints.select") },
        { button: "cancel", label: t("console.hints.close") },
      ];
    }
    if (restoreDrawerOpen) {
      return [
        { button: "dpad", label: t("console.hints.navigate") },
        { button: "confirm", label: t("console.hints.confirm") },
        { button: "cancel", label: t("console.hints.close") },
      ];
    }
    if (section === "games") {
      return [
        { button: "lstick", label: t("console.hints.navigateGames") },
        { button: "confirm", label: t("console.hints.playOrInstall") },
        { button: "secondary", label: t("console.hints.details") },
        { button: "dpad_lr", label: t("console.hints.filterStore") },
        { button: "dpad_up", label: t("console.hints.toggleSort") },
        { button: "dpad_down", label: t("console.hints.startOrEnd") },
        { button: "lt_rt", label: t("console.hints.filterStatus") },
        { button: "view", label: t("console.hints.switchView") },
        { button: "search", label: t("console.hints.search") },
        { button: "rstick", label: t("console.hints.scroll") },
        { button: "menu", label: t("console.hints.quickCenter") },
      ];
    }
    if (section === "media") {
      return [
        { button: "dpad", label: t("console.hints.navigate") },
        { button: "confirm", label: t("console.hints.installArchive") },
        { button: "secondary", label: t("console.hints.scanDrives") },
        { button: "lb_rb", label: t("console.hints.switchSection") },
        { button: "rstick", label: t("console.hints.scroll") },
        { button: "menu", label: t("console.hints.quickCenter") },
      ];
    }
    return [
      { button: "dpad", label: t("console.hints.navigate") },
      { button: "confirm", label: t("console.hints.toggle") },
      { button: "lb_rb", label: t("console.hints.switchSection") },
      { button: "rstick", label: t("console.hints.scroll") },
      { button: "menu", label: t("console.hints.quickCenter") },
    ];
  }, [quickDrawerOpen, restoreDrawerOpen, section, settings.consoleViewMode, t]);

  const consoleViewMode: ConsoleViewMode = settings.consoleViewMode ?? "slider";
  const glyphStyle = settings.controllerGlyphStyle ?? "auto";
  const childGamepadEnabled =
    !externalOverlayBlocked && !restoreDrawerOpen && !quickDrawerOpen;

  return (
    <div
      data-testid="console-shell"
      data-cs-part="console-shell"
      className="console-root flex h-dvh flex-col overflow-hidden"
    >
      <a
        href="#main-content"
        className="sr-only focus:not-sr-only focus:fixed focus:left-4 focus:top-4 focus:z-[60] focus:rounded-sm focus:border focus:border-amber-400 focus:bg-[color:var(--surface-base)] focus:px-3 focus:py-2 focus:text-xs focus:font-bold focus:text-amber-300"
      >
        {t("a11y.skipToMain")}
      </a>
      <div role="status" aria-live="polite" aria-atomic="true" className="sr-only">
        {t("a11y.sectionChanged", { section: t(`console.nav.${section}`) })}
      </div>
      <ConsoleTopDeck
        activeSection={section}
        onSelectSection={(next) => {
          setSection(next);
          triggerFeedback("tab_switch");
        }}
        plugPlayCount={plugPlayCount}
        eligibleDriveCount={eligibleDriveCount}
        hasGamepad={hasGamepad}
        controllerFamily={controllerFamily}
        glyphStyle={glyphStyle}
        restoreJob={restoreJob}
        onOpenQuickDrawer={() => {
          setQuickDrawerOpen(true);
          triggerFeedback("view_switch");
        }}
        onExitConsoleMode={onExitConsoleMode}
        onOpenRestoreJob={() => onOpenRestore(restoreJob?.sourcePath ?? "")}
      />

      <main id="main-content" data-cs-part="console-main" tabIndex={-1} className="relative z-10 mx-auto flex min-h-0 w-full max-w-[1440px] flex-1 flex-col overflow-y-auto px-3 py-3 focus:outline-none sm:px-6 sm:py-3.5">
        <ThemeComponentHost slot="console_banner" className="mb-4" />
        {section === "games" && (
          <ConsoleGamesView
            groupedGames={groupedGames}
            filters={filters}
            setFilters={setFilters}
            viewMode={consoleViewMode}
            onChangeViewMode={(mode) => onUpdateSettings({ consoleViewMode: mode })}
            dynamicAmbientLighting={settings.dynamicAmbientLighting}
            loading={loadingGames}
            gamepadEnabled={childGamepadEnabled}
            glyphStyle={glyphStyle}
            controllerFamily={controllerFamily}
            onFocusGame={onFocusGame}
            onRestoreArchivePath={onOpenRestore}
            onPersonalDataSaved={onPersonalDataSaved}
            onOverlayChange={setGamesOverlayOpen}
          />
        )}

        {section === "media" && (
          <ConsoleMediaView
            devices={devices}
            unifiedGames={unifiedGames}
            restoreJob={restoreJob}
            gamepadEnabled={childGamepadEnabled}
            glyphStyle={glyphStyle}
            controllerFamily={controllerFamily}
            onRefreshDevices={onRefreshDevices}
            onRestoreArchivePath={onOpenRestore}
            onOpenRestoreJob={() => onOpenRestore(restoreJob?.sourcePath ?? "")}
          />
        )}

        {section === "settings" && (
          <ConsoleSettingsView
            onSettingsSaved={onSettingsSaved}
            appInfo={appInfo}
            settings={settings}
            gamepadEnabled={childGamepadEnabled}
            onUpdateSettings={onUpdateSettings}
            onToggleFullscreen={onToggleFullscreen}
            onExitConsoleMode={onExitConsoleMode}
            onRefreshLibrary={onRefreshLibrary}
          />
        )}
      </main>

      {/* Console Restore Modal (Plug, Extract & Play) */}
      {restoreDrawerOpen && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label={t("views.restore.title")}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-4 backdrop-blur-sm"
        >
          <div
            ref={restoreModalRef}
            className="console-chamfer flex max-h-[90vh] w-full max-w-4xl flex-col overflow-hidden border border-white/15 bg-[#0B0D13] shadow-2xl"
          >
            <div className="flex items-center justify-between border-b border-white/[0.08] bg-[color:var(--console-bg)] px-6 py-4">
              <div>
                <h2 className="text-base font-bold text-white">{t("views.restore.title")}</h2>
                <p className="text-xs text-zinc-400">{t("views.restore.subtitle")}</p>
              </div>
              <button
                type="button"
                onClick={onCloseRestore}
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-white/20 bg-[#151822] px-3 py-1.5 font-mono text-xs font-semibold text-zinc-100 shadow-xs transition-all duration-150 hover:border-amber-400 hover:bg-amber-500/15 hover:text-white active:translate-y-px"
              >
                <X className="h-3.5 w-3.5" aria-hidden="true" />
                {restoreJob?.status === "running"
                  ? t("drawer.minimizeToBackground")
                  : t("drawer.close")}
              </button>
            </div>
            <div className="flex-1 overflow-y-auto p-6">
              <RestoreWizard
                initialSourcePath={restoreSourcePath}
                initialTargetDir={restoreTargetDir}
                isElevated={Boolean(appInfo?.isElevated)}
                platform={appInfo?.platform}
                onRestoreCompleted={onRestoreCompleted}
                jobController={restoreJobController}
              />
            </div>
          </div>
        </div>
      )}

      <ConsoleQuickDrawer
        open={quickDrawerOpen}
        settings={settings}
        devices={devices}
        restoreJob={restoreJob}
        onClose={() => setQuickDrawerOpen(false)}
        onExitConsoleMode={onExitConsoleMode}
        onUpdateSettings={onUpdateSettings}
        onToggleFullscreen={onToggleFullscreen}
        onRefreshAll={() => {
          onRefreshLibrary();
          onRefreshDevices();
        }}
        onOpenRestoreJob={() => onOpenRestore(restoreJob?.sourcePath ?? "")}
      />

      <ConsoleActionRail
        hints={railHints}
        glyphStyle={glyphStyle}
        controllerFamily={controllerFamily}
        version={appInfo?.version}
      />
    </div>
  );
}
