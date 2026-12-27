import { Gamepad2, Sparkles } from "lucide-react";
import { useTranslation } from "react-i18next";
import type {
  AppSettings,
  ControllerGlyphStyle,
  HapticIntensity,
} from "../../types/ipc";
import { configureHaptics, testHapticFeedback, triggerFeedback } from "../../utils/haptics";
import {
  SettingsControlRow,
  SettingsSectionCard,
  SettingsToggleRow,
} from "./SettingsPrimitives";

const HAPTIC_LEVELS: readonly HapticIntensity[] = ["subtle", "balanced", "strong"];
const GLYPH_STYLES: readonly ControllerGlyphStyle[] = ["auto", "playstation", "xbox"];

interface ExperienceSettingsProps {
  settings: AppSettings;
  onUpdateSettings: (patch: Partial<AppSettings>) => void;
}

export function ExperienceSettings({
  settings,
  onUpdateSettings,
}: ExperienceSettingsProps) {
  const { t } = useTranslation();

  const ambientLighting = settings.dynamicAmbientLighting ?? true;
  const soundEffects = settings.uiSoundEffects ?? true;
  const soundVolume = settings.uiSoundVolume ?? 0.65;
  const hapticsEnabled = settings.hapticFeedbackEnabled ?? true;
  const hapticIntensity = settings.hapticIntensity ?? "balanced";
  const glyphStyle = settings.controllerGlyphStyle ?? "auto";

  return (
    <div className="space-y-5">
      <SettingsSectionCard
        icon={Sparkles}
        title={t("views.settings.atmosphereAudioSection")}
        description={t("views.settings.atmosphereAudioHint")}
      >
        <SettingsToggleRow
          label={t("views.settings.ambientLightingLabel")}
          hint={t("views.settings.ambientLightingHint")}
          checked={ambientLighting}
          onChange={(checked) => onUpdateSettings({ dynamicAmbientLighting: checked })}
        />

        <SettingsToggleRow
          label={t("views.settings.soundEffectsLabel")}
          hint={t("views.settings.soundEffectsHint")}
          checked={soundEffects}
          onChange={(checked) => onUpdateSettings({ uiSoundEffects: checked })}
        />

        <SettingsControlRow label={t("settingsExperience.soundVolumeLabel")}>
          <div className="flex items-center gap-2.5">
            <input
              type="range"
              aria-label={t("settingsExperience.soundVolumeLabel")}
              min={0}
              max={100}
              step={5}
              disabled={!soundEffects}
              value={Math.round(soundVolume * 100)}
              onChange={(e) => {
                const nextVol = Number(e.target.value) / 100;
                configureHaptics({ soundVolume: nextVol });
                onUpdateSettings({ uiSoundVolume: nextVol });
              }}
              className="w-32 accent-amber-500 disabled:opacity-40"
            />
            <span className="w-10 text-end font-mono text-xs text-zinc-300">
              {Math.round(soundVolume * 100)}%
            </span>
          </div>
        </SettingsControlRow>
      </SettingsSectionCard>

      <SettingsSectionCard
        icon={Gamepad2}
        title={t("views.settings.controllerHapticsSection")}
        description={t("views.settings.controllerHapticsHint")}
      >
        <SettingsToggleRow
          label={t("settingsExperience.hapticsEnabledLabel")}
          hint={t("settingsExperience.hapticsEnabledHint")}
          checked={hapticsEnabled}
          onChange={(checked) => {
            onUpdateSettings({ hapticFeedbackEnabled: checked });
            if (checked) triggerFeedback("confirm");
          }}
        />

        <SettingsControlRow label={t("settingsExperience.hapticIntensityLabel")}>
          <div role="radiogroup" aria-label={t("settingsExperience.hapticIntensityLabel")} className="flex flex-wrap items-center gap-1.5">
            {HAPTIC_LEVELS.map((lvl) => (
              <button
                key={lvl}
                type="button"
                role="radio"
                aria-checked={hapticIntensity === lvl}
                disabled={!hapticsEnabled}
                onClick={() => {
                  configureHaptics({ intensity: lvl });
                  onUpdateSettings({ hapticIntensity: lvl });
                  triggerFeedback("confirm");
                }}
                className={`rounded-sm px-3 py-1.5 text-xs font-semibold transition-colors disabled:opacity-40 ${
                  hapticIntensity === lvl
                    ? "bg-amber-500 text-zinc-950"
                    : "border border-white/10 bg-[color:var(--surface-plate)] text-zinc-300 hover:text-white"
                }`}
              >
                {t(`settingsExperience.hapticLevels.${lvl}`)}
              </button>
            ))}
          </div>
          <button
            type="button"
            onClick={() => testHapticFeedback()}
            className="ms-1 rounded-sm border border-emerald-500/40 bg-emerald-500/15 px-3 py-1.5 text-xs font-semibold text-emerald-300 hover:bg-emerald-500 hover:text-zinc-950"
          >
            {t("settingsExperience.testHapticsButton")}
          </button>
        </SettingsControlRow>

        <SettingsControlRow label={t("settingsExperience.glyphStyleLabel")}>
          <div role="radiogroup" aria-label={t("settingsExperience.glyphStyleLabel")} className="flex flex-wrap gap-1.5">
            {GLYPH_STYLES.map((style) => (
              <button
                key={style}
                type="button"
                role="radio"
                aria-checked={glyphStyle === style}
                onClick={() => onUpdateSettings({ controllerGlyphStyle: style })}
                className={`rounded-sm px-3 py-1.5 text-xs font-semibold transition-colors ${
                  glyphStyle === style
                    ? "bg-amber-500 text-zinc-950"
                    : "border border-white/10 bg-[color:var(--surface-plate)] text-zinc-300 hover:text-white"
                }`}
              >
                {t(`settingsExperience.glyphStyles.${style}`)}
              </button>
            ))}
          </div>
        </SettingsControlRow>
      </SettingsSectionCard>
    </div>
  );
}
