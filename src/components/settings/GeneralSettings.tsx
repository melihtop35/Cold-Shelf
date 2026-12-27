import { Activity, Globe, Monitor } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { SupportedLanguage } from "../../i18n";
import type { UiMode } from "../../types/ipc";
import { LanguageSwitcher } from "../LanguageSwitcher";
import { AutostartSettings } from "./AutostartSettings";
import {
  SettingsControlRow,
  SettingsSectionCard,
  SettingsToggleRow,
} from "./SettingsPrimitives";

interface GeneralSettingsProps {
  uiMode?: UiMode;
  consoleFullscreen?: boolean;
  runInBackground?: boolean;
  localPlaytimeTracking?: boolean;
  localActivityError?: string | null;
  onLanguageChange?: (language: SupportedLanguage) => void;
  onUiModeChange?: (mode: UiMode) => void;
  onToggleConsoleFullscreen?: (value: boolean) => void;
  onToggleRunInBackground?: (value: boolean) => void;
  onToggleLocalPlaytime?: (value: boolean) => void;
}

export function GeneralSettings({
  uiMode = "desktop",
  consoleFullscreen = false,
  runInBackground = true,
  localPlaytimeTracking = true,
  localActivityError,
  onLanguageChange,
  onUiModeChange,
  onToggleConsoleFullscreen,
  onToggleRunInBackground,
  onToggleLocalPlaytime,
}: GeneralSettingsProps) {
  const { t } = useTranslation();

  return (
    <div className="space-y-5">
      <SettingsSectionCard
        icon={Globe}
        title={t("views.settings.languageSection")}
        description={t("views.settings.languageHint")}
      >
        <div>
          <LanguageSwitcher onLanguageChange={onLanguageChange} />
        </div>
      </SettingsSectionCard>

      <SettingsSectionCard
        icon={Monitor}
        title={t("views.settings.startupSection")}
        description={t("views.settings.startupHint")}
      >
        {onUiModeChange && (
          <SettingsControlRow
            label={t("settingsExperience.uiModeLabel")}
            hint={t("settingsExperience.uiModeHint")}
          >
            <div role="radiogroup" aria-label={t("settingsExperience.uiModeLabel")} className="flex gap-1.5">
              {(["desktop", "console"] as const).map((mode) => (
                <button
                  key={mode}
                  type="button"
                  role="radio"
                  aria-checked={uiMode === mode}
                  onClick={() => onUiModeChange(mode)}
                  className={`rounded-sm px-3 py-1.5 text-xs font-semibold transition-colors ${
                    uiMode === mode
                      ? "bg-amber-500 text-zinc-950"
                      : "border border-white/10 bg-[color:var(--surface-plate)] text-zinc-300 hover:text-white"
                  }`}
                >
                  {t(`settingsExperience.uiModes.${mode}`)}
                </button>
              ))}
            </div>
          </SettingsControlRow>
        )}

        {onToggleConsoleFullscreen && (
          <SettingsToggleRow
            label={t("console.settings.fullscreenLabel")}
            hint={t("console.settings.fullscreenHint")}
            checked={consoleFullscreen}
            onChange={onToggleConsoleFullscreen}
          />
        )}

        <AutostartSettings embedded />

        {onToggleRunInBackground && (
          <SettingsToggleRow
            label={t("views.settings.runInBackgroundLabel")}
            hint={t("views.settings.runInBackgroundHint")}
            checked={runInBackground}
            onChange={onToggleRunInBackground}
          />
        )}
      </SettingsSectionCard>

      {onToggleLocalPlaytime && (
        <SettingsSectionCard
          icon={Activity}
          title={t("views.settings.activitySection")}
        >
          <SettingsToggleRow
            label={t("localActivity.setting")}
            hint={t("localActivity.hint")}
            checked={localPlaytimeTracking}
            error={localActivityError}
            onChange={onToggleLocalPlaytime}
          />
        </SettingsSectionCard>
      )}
    </div>
  );
}
