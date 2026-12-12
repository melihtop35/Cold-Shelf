import {
  HardDrive,
  HardDriveDownload,
  LayoutGrid,
  Maximize2,
  Minimize2,
  Monitor,
  RefreshCw,
  Volume2,
  VolumeX,
  Vibrate,
  X,
} from "lucide-react";
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { useFocusTrap } from "../../hooks/useFocusTrap";
import { useGamepad } from "../../hooks/useGamepad";
import { useScrollLock } from "../../hooks/useScrollLock";
import type { BackgroundRestoreJob } from "../../types/backgroundJobs";
import type {
  AppSettings,
  ConsoleViewMode,
  HapticIntensity,
  StorageDeviceDto,
} from "../../types/ipc";
import {
  activateFocusedElement,
  focusFirstInScope,
  moveSpatialFocus,
} from "../../utils/gamepadSpatialNav";
import { configureHaptics, testHapticFeedback, triggerFeedback } from "../../utils/haptics";

interface ConsoleQuickDrawerProps {
  open: boolean;
  settings: AppSettings;
  devices: StorageDeviceDto[];
  restoreJob?: BackgroundRestoreJob | null;
  onClose: () => void;
  onExitConsoleMode: () => void;
  onUpdateSettings: (patch: Partial<AppSettings>) => void;
  onToggleFullscreen: () => void;
  onRefreshAll: () => void;
  onOpenRestoreJob?: () => void;
}

const CONSOLE_VIEW_MODES: ConsoleViewMode[] = ["slider", "grid"];
const HAPTIC_LEVELS: HapticIntensity[] = ["subtle", "balanced", "strong"];

export function ConsoleQuickDrawer({
  open,
  settings,
  devices,
  restoreJob,
  onClose,
  onExitConsoleMode,
  onUpdateSettings,
  onToggleFullscreen,
  onRefreshAll,
  onOpenRestoreJob,
}: ConsoleQuickDrawerProps) {
  const { t } = useTranslation();
  const drawerRef = useRef<HTMLDivElement | null>(null);
  useScrollLock(open);
  useFocusTrap(drawerRef, open);

  useEffect(() => {
    if (open) {
      window.requestAnimationFrame(() => {
        focusFirstInScope(drawerRef.current ?? undefined);
      });
    }
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  useGamepad(
    (action) => {
      const scope = drawerRef.current ?? undefined;
      if (action === "cancel" || action === "menu") {
        triggerFeedback("cancel");
        onClose();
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
      return true;
    },
    { priority: 95, enabled: open },
  );

  if (!open) return null;

  const viewMode: ConsoleViewMode = settings.consoleViewMode ?? "slider";
  const hapticIntensity = settings.hapticIntensity ?? "balanced";
  const hapticEnabled = settings.hapticFeedbackEnabled ?? true;
  const soundEnabled = settings.uiSoundEffects ?? true;
  const eligibleDrives = devices.filter((d) => d.eligibility === "eligible_removable").length;

  function cycleViewMode() {
    const idx = CONSOLE_VIEW_MODES.indexOf(viewMode);
    const next = CONSOLE_VIEW_MODES[(idx + 1) % CONSOLE_VIEW_MODES.length];
    onUpdateSettings({ consoleViewMode: next });
    triggerFeedback("view_switch");
  }

  function cycleHapticIntensity() {
    const idx = HAPTIC_LEVELS.indexOf(hapticIntensity);
    const next = HAPTIC_LEVELS[(idx + 1) % HAPTIC_LEVELS.length];
    configureHaptics({ intensity: next, hapticEnabled: true });
    onUpdateSettings({ hapticIntensity: next, hapticFeedbackEnabled: true });
    triggerFeedback("confirm");
  }

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={t("console.quickDrawer.title")}
      className="fixed inset-0 z-50 flex justify-end bg-black/75 backdrop-blur-xs"
    >
      <div
        ref={drawerRef}
        className="flex h-full w-full max-w-md flex-col border-l border-white/15 bg-[#0B0D13] p-6 shadow-2xl"
      >
        <div className="flex items-center justify-between border-b border-white/[0.08] pb-4">
          <div>
            <p className="font-mono text-[10px] uppercase tracking-[0.2em] text-amber-400">
              {t("console.badge")}
            </p>
            <h2 className="mt-0.5 text-lg font-bold text-white">
              {t("console.quickDrawer.title")}
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-sm border border-white/15 bg-[#151822] p-2 text-zinc-300 hover:border-amber-400 hover:text-white"
            aria-label={t("drawer.close")}
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>
        </div>

        <div className="mt-5 flex-1 space-y-3 overflow-y-auto pr-1">
          {restoreJob?.status === "running" && (
            <button
              type="button"
              onClick={() => {
                onClose();
                onOpenRestoreJob?.();
              }}
              className="flex w-full items-center justify-between rounded-md border border-emerald-500/40 bg-emerald-500/12 p-3.5 text-left"
            >
              <div className="flex items-center gap-3">
                <HardDriveDownload className="h-5 w-5 text-emerald-400" aria-hidden="true" />
                <div>
                  <p className="text-xs font-bold uppercase tracking-wider text-emerald-300">
                    {t("console.quickDrawer.activeRestore")}
                  </p>
                  <p className="mt-0.5 text-sm font-semibold text-white">{restoreJob.label}</p>
                </div>
              </div>
              <span className="font-mono text-xs text-emerald-200">
                {restoreJob.progress && restoreJob.progress.totalBytes > 0
                  ? `${Math.round((restoreJob.progress.bytesProcessed / restoreJob.progress.totalBytes) * 100)}%`
                  : "..."}
              </span>
            </button>
          )}

          <div className="flex items-center justify-between rounded-md border border-white/[0.08] bg-[#12151E] px-4 py-3">
            <div className="flex items-center gap-3">
              <HardDrive className="h-4 w-4 text-amber-400" aria-hidden="true" />
              <span className="text-sm font-medium text-zinc-200">
                {t("console.quickDrawer.connectedDrives")}
              </span>
            </div>
            <span className="font-mono text-sm font-bold text-white">{eligibleDrives}</span>
          </div>

          <button
            type="button"
            onClick={cycleViewMode}
            className="flex w-full items-center justify-between rounded-md border border-white/[0.08] bg-[#12151E] px-4 py-3.5 text-left hover:border-amber-400/50"
          >
            <div className="flex items-center gap-3">
              <LayoutGrid className="h-4 w-4 text-amber-400" aria-hidden="true" />
              <span className="text-sm font-semibold text-white">
                {t("console.quickDrawer.libraryLayout")}
              </span>
            </div>
            <span className="rounded-xs border border-amber-500/40 bg-amber-500/15 px-2.5 py-1 font-mono text-xs font-bold uppercase text-amber-300">
              {t(`console.viewModes.${viewMode}`)}
            </span>
          </button>

          <button
            type="button"
            onClick={cycleHapticIntensity}
            className="flex w-full items-center justify-between rounded-md border border-white/[0.08] bg-[#12151E] px-4 py-3.5 text-left hover:border-amber-400/50"
          >
            <div className="flex items-center gap-3">
              <Vibrate className="h-4 w-4 text-amber-400" aria-hidden="true" />
              <div>
                <p className="text-sm font-semibold text-white">
                  {t("console.quickDrawer.hapticProfile")}
                </p>
                <p className="text-xs text-zinc-400">
                  {hapticEnabled
                    ? t(`settingsExperience.hapticLevels.${hapticIntensity}`)
                    : t("console.quickDrawer.disabled")}
                </p>
              </div>
            </div>
            <span className="font-mono text-xs text-zinc-300">
              {t("console.quickDrawer.cycleLabel")}
            </span>
          </button>

          <button
            type="button"
            onClick={() => testHapticFeedback()}
            className="flex w-full items-center justify-between rounded-md border border-white/[0.08] bg-[#12151E] px-4 py-3 text-left hover:border-emerald-400/50"
          >
            <span className="text-sm font-semibold text-zinc-200">
              {t("settingsExperience.testHapticsButton")}
            </span>
            <span className="font-mono text-xs text-emerald-300">
              {t("console.quickDrawer.pulseLabel")}
            </span>
          </button>

          <button
            type="button"
            onClick={() => {
              onUpdateSettings({ uiSoundEffects: !soundEnabled });
              triggerFeedback("confirm", { skipSound: soundEnabled });
            }}
            className="flex w-full items-center justify-between rounded-md border border-white/[0.08] bg-[#12151E] px-4 py-3.5 text-left hover:border-amber-400/50"
          >
            <div className="flex items-center gap-3">
              {soundEnabled ? (
                <Volume2 className="h-4 w-4 text-emerald-400" aria-hidden="true" />
              ) : (
                <VolumeX className="h-4 w-4 text-zinc-500" aria-hidden="true" />
              )}
              <span className="text-sm font-semibold text-white">
                {t("views.settings.soundEffectsLabel")}
              </span>
            </div>
            <span className="font-mono text-xs text-zinc-300">
              {soundEnabled ? t("console.quickDrawer.on") : t("console.quickDrawer.off")}
            </span>
          </button>

          <button
            type="button"
            onClick={() => {
              onToggleFullscreen();
              triggerFeedback("view_switch");
            }}
            className="flex w-full items-center justify-between rounded-md border border-white/[0.08] bg-[#12151E] px-4 py-3.5 text-left hover:border-amber-400/50"
          >
            <div className="flex items-center gap-3">
              {settings.consoleFullscreen ? (
                <Minimize2 className="h-4 w-4 text-amber-400" aria-hidden="true" />
              ) : (
                <Maximize2 className="h-4 w-4 text-amber-400" aria-hidden="true" />
              )}
              <span className="text-sm font-semibold text-white">
                {t("console.settings.fullscreenLabel")}
              </span>
            </div>
            <span className="font-mono text-xs text-zinc-300">
              {settings.consoleFullscreen ? t("console.quickDrawer.on") : t("console.quickDrawer.off")}
            </span>
          </button>

          <button
            type="button"
            onClick={() => {
              onRefreshAll();
              triggerFeedback("confirm");
              onClose();
            }}
            className="flex w-full items-center justify-between rounded-md border border-white/[0.08] bg-[#12151E] px-4 py-3.5 text-left hover:border-amber-400/50"
          >
            <div className="flex items-center gap-3">
              <RefreshCw className="h-4 w-4 text-sky-400" aria-hidden="true" />
              <span className="text-sm font-semibold text-white">
                {t("console.quickDrawer.rescanAll")}
              </span>
            </div>
          </button>
        </div>

        <div className="mt-4 border-t border-white/[0.08] pt-4">
          <button
            type="button"
            onClick={() => {
              onClose();
              onExitConsoleMode();
            }}
            className="console-chamfer-sm flex w-full items-center justify-center gap-2 bg-amber-500 px-4 py-3 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400"
          >
            <Monitor className="h-4 w-4" aria-hidden="true" />
            <span>{t("console.exitToDesktop")}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
