import {
  Gamepad2,
  Globe,
  LayoutGrid,
  Maximize2,
  Monitor,
  Palette,
  RefreshCw,
  Settings2,
  ShieldCheck,
  Sparkles,
  Vibrate,
  Volume2,
} from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useGamepad } from "../../hooks/useGamepad";
import { normalizeAppearance } from "../../theme/appearanceState";
import { saveSettings } from "../../types/ipc";
import type {
  AppInfo,
  AppSettings,
  ConsoleViewMode,
  ControllerGlyphStyle,
  HapticIntensity,
} from "../../types/ipc";
import {
  activateFocusedElement,
  moveSpatialFocus,
  scrollActiveScope,
} from "../../utils/gamepadSpatialNav";
import { configureHaptics, testHapticFeedback, triggerFeedback } from "../../utils/haptics";
import { LanguageSwitcher } from "../LanguageSwitcher";
import { ApplicationBackupSettings } from "../settings/ApplicationBackupSettings";
import { ArchiveFoldersSettings } from "../settings/ArchiveFoldersSettings";
import { AutostartSettings } from "../settings/AutostartSettings";
import { ScheduledBackupSettings } from "../settings/ScheduledBackupSettings";
import { ConsoleThemeSection } from "./ConsoleThemeSection";

type ConsoleSettingsCategory = "experience" | "appearance" | "system" | "backups";

interface ConsoleSettingsViewProps {
  appInfo: AppInfo | null;
  settings: AppSettings;
  gamepadEnabled: boolean;
  onUpdateSettings: (patch: Partial<AppSettings>) => void;
  onSettingsSaved: (settings: AppSettings) => void;
  onToggleFullscreen: () => void;
  onExitConsoleMode: () => void;
  onRefreshLibrary: () => void;
}

const CONSOLE_VIEW_MODES: ConsoleViewMode[] = ["slider", "grid"];
const HAPTIC_LEVELS: HapticIntensity[] = ["subtle", "balanced", "strong"];
const GLYPH_STYLES: ControllerGlyphStyle[] = ["auto", "playstation", "xbox"];
const VOLUME_STEPS = [0, 0.25, 0.5, 0.75, 1];

const CATEGORIES: Array<{
  id: ConsoleSettingsCategory;
  labelKey: string;
  Icon: typeof Gamepad2;
}> = [
  { id: "experience", labelKey: "console.settings.categories.experience", Icon: Gamepad2 },
  { id: "appearance", labelKey: "console.settings.categories.appearance", Icon: Palette },
  { id: "system", labelKey: "console.settings.categories.system", Icon: Settings2 },
  { id: "backups", labelKey: "console.settings.categories.backups", Icon: ShieldCheck },
];

export function ConsoleSettingsView({
  appInfo,
  settings,
  gamepadEnabled,
  onUpdateSettings,
  onSettingsSaved,
  onToggleFullscreen,
  onExitConsoleMode,
  onRefreshLibrary,
}: ConsoleSettingsViewProps) {
  const { t } = useTranslation();
  const gamepadState = useGamepad();
  const [category, setCategory] = useState<ConsoleSettingsCategory>("experience");
  const [activityError, setActivityError] = useState<string | null>(null);
  const [activitySaving, setActivitySaving] = useState(false);

  useGamepad(
    (action) => {
      if (action === "scroll_up") {
        scrollActiveScope(-110);
        return true;
      }
      if (action === "scroll_down") {
        scrollActiveScope(110);
        return true;
      }
      if (action === "up" || action === "down" || action === "left" || action === "right") {
        moveSpatialFocus(action);
        triggerFeedback("focus_tick");
        return true;
      }
      if (action === "confirm") {
        return activateFocusedElement();
      }
      return false;
    },
    { priority: 55, enabled: gamepadEnabled },
  );

  const consoleViewMode: ConsoleViewMode = settings.consoleViewMode ?? "slider";
  const hapticEnabled = settings.hapticFeedbackEnabled ?? true;
  const hapticIntensity = settings.hapticIntensity ?? "balanced";
  const soundEnabled = settings.uiSoundEffects ?? true;
  const soundVolume = settings.uiSoundVolume ?? 0.5;
  const glyphStyle = settings.controllerGlyphStyle ?? "auto";

  return (
    <div className="@container mx-auto w-full max-w-5xl space-y-5">
      {/* Category Selector */}
      <nav
        aria-label={t("console.settings.categoriesAriaLabel")}
        className="flex flex-wrap gap-2 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-2"
      >
        {CATEGORIES.map(({ id, labelKey, Icon }) => {
          const active = category === id;
          return (
            <button
              key={id}
              type="button"
              aria-current={active ? "page" : undefined}
              onClick={() => {
                setCategory(id);
                triggerFeedback("view_switch");
              }}
              className={`inline-flex flex-1 items-center justify-center gap-2 rounded-sm px-4 py-2.5 text-xs font-bold uppercase tracking-wider transition-colors sm:flex-initial ${
                active
                  ? "bg-amber-500 text-zinc-950"
                  : "border border-white/10 bg-[color:var(--surface-plate)] text-zinc-300 hover:text-white"
              }`}
            >
              <Icon className="h-4 w-4 shrink-0" aria-hidden="true" />
              <span>{t(labelKey)}</span>
            </button>
          );
        })}
      </nav>

      {category === "experience" && (
        <div className="space-y-5">
          {/* Desktop Mode Return Banner */}
          <div className="console-chamfer flex flex-wrap items-center justify-between gap-4 border border-amber-500/35 bg-[color:var(--surface-panel)] p-6">
            <div className="max-w-xl">
              <h2 className="text-lg font-extrabold text-white">
                {t("console.settings.desktopSwitchTitle")}
              </h2>
              <p className="mt-1 text-sm text-zinc-400">
                {t("console.settings.desktopSwitchHint")}
              </p>
            </div>
            <button
              type="button"
              onClick={onExitConsoleMode}
              className="console-chamfer-sm inline-flex items-center gap-2 bg-amber-500 px-5 py-2.5 text-xs font-black uppercase tracking-wider text-zinc-950 hover:bg-amber-400"
            >
              <Monitor className="h-4 w-4" aria-hidden="true" />
              <span>{t("console.exitToDesktop")}</span>
            </button>
          </div>

          {/* Display & Library Layout */}
          <section className="space-y-3 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5">
            <h3 className="font-mono text-xs font-bold uppercase tracking-wider text-amber-400">
              {t("console.settings.displayGroup")}
            </h3>

            <div className="flex flex-wrap items-center justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--console-bg)] px-4 py-3">
              <div className="flex items-center gap-3">
                <LayoutGrid className="h-4 w-4 text-amber-400" aria-hidden="true" />
                <span className="text-sm font-semibold text-white">
                  {t("console.viewModes.label")}
                </span>
              </div>
              <div className="flex gap-1.5">
                {CONSOLE_VIEW_MODES.map((mode) => (
                  <button
                    key={mode}
                    type="button"
                    onClick={() => {
                      onUpdateSettings({ consoleViewMode: mode });
                      triggerFeedback("view_switch");
                    }}
                    className={`rounded-sm px-3 py-1.5 text-xs font-bold uppercase ${
                      consoleViewMode === mode
                        ? "bg-amber-500 text-zinc-950"
                        : "border border-white/10 bg-[color:var(--surface-plate)] text-zinc-300 hover:text-white"
                    }`}
                  >
                    {t(`console.viewModes.${mode}`)}
                  </button>
                ))}
              </div>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--console-bg)] px-4 py-3">
              <div className="flex items-center gap-3">
                <Maximize2 className="h-4 w-4 text-amber-400" aria-hidden="true" />
                <div>
                  <p className="text-sm font-semibold text-white">
                    {t("console.settings.fullscreenLabel")}
                  </p>
                  <p className="text-xs text-zinc-400">{t("console.settings.fullscreenHint")}</p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => {
                  onToggleFullscreen();
                  triggerFeedback("view_switch");
                }}
                className={`rounded-sm px-4 py-1.5 font-mono text-xs font-bold uppercase ${
                  settings.consoleFullscreen
                    ? "bg-emerald-500 text-zinc-950"
                    : "border border-white/15 bg-[color:var(--surface-plate)] text-zinc-300"
                }`}
              >
                {settings.consoleFullscreen ? t("console.quickDrawer.on") : t("console.quickDrawer.off")}
              </button>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--console-bg)] px-4 py-3">
              <div className="flex items-center gap-3">
                <Sparkles className="h-4 w-4 text-amber-400" aria-hidden="true" />
                <span className="text-sm font-semibold text-white">
                  {t("views.settings.ambientLightingLabel")}
                </span>
              </div>
              <button
                type="button"
                onClick={() => {
                  onUpdateSettings({ dynamicAmbientLighting: !settings.dynamicAmbientLighting });
                  triggerFeedback("confirm");
                }}
                className={`rounded-sm px-4 py-1.5 font-mono text-xs font-bold uppercase ${
                  settings.dynamicAmbientLighting
                    ? "bg-emerald-500 text-zinc-950"
                    : "border border-white/15 bg-[color:var(--surface-plate)] text-zinc-300"
                }`}
              >
                {settings.dynamicAmbientLighting
                  ? t("console.quickDrawer.on")
                  : t("console.quickDrawer.off")}
              </button>
            </div>
          </section>

          {/* Haptics, Audio & Controller Glyphs */}
          <section className="space-y-3 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5">
            <h3 className="font-mono text-xs font-bold uppercase tracking-wider text-amber-400">
              {t("console.settings.hapticsGroup")}
            </h3>

            <div className="flex flex-wrap items-center justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--console-bg)] px-4 py-3">
              <div className="flex items-center gap-3">
                <Vibrate className="h-4 w-4 text-amber-400" aria-hidden="true" />
                <div>
                  <p className="text-sm font-semibold text-white">
                    {t("settingsExperience.hapticsEnabledLabel")}
                  </p>
                  <p className="text-xs text-zinc-400">{t("settingsExperience.hapticsEnabledHint")}</p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => {
                  onUpdateSettings({ hapticFeedbackEnabled: !hapticEnabled });
                  triggerFeedback("confirm");
                }}
                className={`rounded-sm px-4 py-1.5 font-mono text-xs font-bold uppercase ${
                  hapticEnabled
                    ? "bg-emerald-500 text-zinc-950"
                    : "border border-white/15 bg-[color:var(--surface-plate)] text-zinc-300"
                }`}
              >
                {hapticEnabled ? t("console.quickDrawer.on") : t("console.quickDrawer.off")}
              </button>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--console-bg)] px-4 py-3">
              <span className="text-sm font-semibold text-white">
                {t("settingsExperience.hapticIntensityLabel")}
              </span>
              <div className="flex flex-wrap items-center gap-1.5">
                {HAPTIC_LEVELS.map((lvl) => (
                  <button
                    key={lvl}
                    type="button"
                    disabled={!hapticEnabled}
                    onClick={() => {
                      configureHaptics({ intensity: lvl });
                      onUpdateSettings({ hapticIntensity: lvl });
                      triggerFeedback("confirm");
                    }}
                    className={`rounded-sm px-3 py-1.5 text-xs font-bold uppercase disabled:opacity-40 ${
                      hapticIntensity === lvl
                        ? "bg-amber-500 text-zinc-950"
                        : "border border-white/10 bg-[color:var(--surface-plate)] text-zinc-300 hover:text-white"
                    }`}
                  >
                    {t(`settingsExperience.hapticLevels.${lvl}`)}
                  </button>
                ))}
                <button
                  type="button"
                  onClick={() => testHapticFeedback()}
                  className="ms-2 rounded-sm border border-emerald-500/45 bg-emerald-500/15 px-3 py-1.5 text-xs font-bold text-emerald-300 hover:bg-emerald-500 hover:text-zinc-950"
                >
                  {t("settingsExperience.testHapticsButton")}
                </button>
              </div>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--console-bg)] px-4 py-3">
              <div className="flex items-center gap-3">
                <Volume2 className="h-4 w-4 text-amber-400" aria-hidden="true" />
                <span className="text-sm font-semibold text-white">
                  {t("settingsExperience.soundVolumeLabel")}
                </span>
              </div>
              <div className="flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => {
                    onUpdateSettings({ uiSoundEffects: !soundEnabled });
                    triggerFeedback("confirm", { skipSound: soundEnabled });
                  }}
                  className={`me-1 rounded-sm px-3 py-1.5 font-mono text-xs font-bold uppercase ${
                    soundEnabled
                      ? "bg-emerald-500 text-zinc-950"
                      : "border border-white/15 bg-[color:var(--surface-plate)] text-zinc-300"
                  }`}
                >
                  {soundEnabled ? t("console.quickDrawer.on") : t("console.quickDrawer.off")}
                </button>
                {VOLUME_STEPS.map((vol) => {
                  const active = Math.abs(soundVolume - vol) < 0.06;
                  return (
                    <button
                      key={vol}
                      type="button"
                      disabled={!soundEnabled}
                      onClick={() => {
                        configureHaptics({ soundVolume: vol });
                        onUpdateSettings({ uiSoundVolume: vol });
                        triggerFeedback("focus_tick");
                      }}
                      className={`rounded-sm px-2 py-1 font-mono text-[11px] font-bold disabled:opacity-40 ${
                        active
                          ? "bg-amber-500 text-zinc-950"
                          : "border border-white/10 bg-[color:var(--surface-plate)] text-zinc-300"
                      }`}
                    >
                      {Math.round(vol * 100)}%
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--console-bg)] px-4 py-3">
              <div className="flex items-center gap-3">
                <Gamepad2 className="h-4 w-4 text-amber-400" aria-hidden="true" />
                <span className="text-sm font-semibold text-white">
                  {t("settingsExperience.glyphStyleLabel")}
                </span>
              </div>
              <div className="flex gap-1.5">
                {GLYPH_STYLES.map((style) => (
                  <button
                    key={style}
                    type="button"
                    onClick={() => {
                      onUpdateSettings({ controllerGlyphStyle: style });
                      triggerFeedback("confirm");
                    }}
                    className={`rounded-sm px-3 py-1.5 text-xs font-bold uppercase ${
                      glyphStyle === style
                        ? "bg-amber-500 text-zinc-950"
                        : "border border-white/10 bg-[color:var(--surface-plate)] text-zinc-300 hover:text-white"
                    }`}
                  >
                    {t(`settingsExperience.glyphStyles.${style}`)}
                  </button>
                ))}
              </div>
            </div>

            <div className="space-y-2 rounded-sm border border-white/[0.06] bg-[color:var(--console-bg)] px-4 py-3">
              <div className="flex flex-wrap items-center justify-between gap-4">
                <span className="text-sm font-semibold text-white">
                  {t("console.settings.controllerStatusLabel")}
                </span>
                <span className="font-mono text-xs text-zinc-300">
                  {gamepadState.hasGamepad
                    ? t("console.settings.controllerConnected", {
                        name: gamepadState.controllerLabel ?? "Gamepad",
                        family: t(`console.settings.controllerFamilies.${gamepadState.controllerFamily}`),
                      })
                    : t("console.settings.controllerNone")}
                </span>
              </div>
              {gamepadState.hasNonStandardMapping && (
                <p role="status" className="text-xs text-amber-300">
                  {t("console.settings.controllerNonStandardWarning")}
                </p>
              )}
            </div>
          </section>
        </div>
      )}

      {category === "appearance" && (
        <ConsoleThemeSection
          appearance={normalizeAppearance(settings.appearance)}
          onChange={(appearance) => {
            onUpdateSettings({ appearance });
            triggerFeedback("confirm");
          }}
        />
      )}

      {category === "system" && (
        <div className="space-y-5">
          {/* Language & Library Refresh */}
          <section className="flex flex-wrap items-center justify-between gap-4 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5">
            <div className="flex items-center gap-3">
              <Globe className="h-4 w-4 text-amber-400" aria-hidden="true" />
              <LanguageSwitcher
                className="border-white/10 bg-[color:var(--surface-plate)]"
                onLanguageChange={(language) => {
                  onUpdateSettings({ language });
                  triggerFeedback("confirm");
                }}
              />
            </div>

            <div className="flex items-center gap-3">
              {appInfo && (
                <span className="font-mono text-xs text-zinc-400">
                  v{appInfo.version}
                </span>
              )}
              <button
                type="button"
                onClick={() => {
                  onRefreshLibrary();
                  triggerFeedback("confirm");
                }}
                className="inline-flex items-center gap-2 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-4 py-2 text-xs font-bold uppercase tracking-wider text-zinc-200 hover:border-amber-400 hover:text-white"
              >
                <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
                <span>{t("common.refresh")}</span>
              </button>
            </div>
          </section>

          <AutostartSettings />

          <div className="flex flex-wrap items-center justify-between gap-4 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5">
            <div>
              <p className="text-sm font-semibold text-white">{t("localActivity.setting")}</p>
              <p className="text-xs text-zinc-400">{t("localActivity.hint")}</p>
              {activityError && (
                <p role="alert" className="text-xs text-amber-300">
                  {activityError}
                </p>
              )}
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={settings.localPlaytimeTracking}
              disabled={activitySaving}
              onClick={() => {
                setActivitySaving(true);
                setActivityError(null);
                void saveSettings({ ...settings, localPlaytimeTracking: !settings.localPlaytimeTracking })
                  .then(onSettingsSaved)
                  .catch((error: unknown) => setActivityError(String(error)))
                  .finally(() => setActivitySaving(false));
              }}
              className={`rounded-sm px-4 py-1.5 font-mono text-xs font-bold uppercase disabled:opacity-50 ${
                settings.localPlaytimeTracking
                  ? "bg-emerald-500 text-zinc-950"
                  : "border border-white/15 bg-[color:var(--surface-plate)] text-zinc-300"
              }`}
            >
              {settings.localPlaytimeTracking
                ? t("console.quickDrawer.on")
                : t("console.quickDrawer.off")}
            </button>
          </div>
        </div>
      )}

      {category === "backups" && (
        <div className="space-y-5">
          <ArchiveFoldersSettings settings={settings} onSettingsSaved={onSettingsSaved} />
          <ApplicationBackupSettings />
          <ScheduledBackupSettings settings={settings} onSettingsSaved={onSettingsSaved} />
        </div>
      )}
    </div>
  );
}
