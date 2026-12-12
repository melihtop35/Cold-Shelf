import { Check, FolderOpen, Save } from "lucide-react";
import { useTranslation } from "react-i18next";
import { pickArchiveOutputDir, type ControllerGlyphStyle, type HapticIntensity } from "../../types/ipc";
import { configureHaptics, testHapticFeedback, triggerFeedback } from "../../utils/haptics";

interface StorePathsSettingsProps {
  steamText: string;
  setSteamText: (val: string) => void;
  gogText: string;
  setGogText: (val: string) => void;
  epicText: string;
  setEpicText: (val: string) => void;
  amazonText: string;
  setAmazonText: (val: string) => void;
  eaText: string;
  setEaText: (val: string) => void;
  ubisoftText: string;
  setUbisoftText: (val: string) => void;
  tempDir: string;
  setTempDir: (val: string) => void;
  printOutputDir: string;
  setPrintOutputDir: (val: string) => void;
  saveBackupsDir?: string;
  setSaveBackupsDir?: (val: string) => void;
  defaultSaveBackupsDirPath?: string;
  ambientLighting: boolean;
  setAmbientLighting: (val: boolean) => void;
  soundEffects: boolean;
  setSoundEffects: (val: boolean) => void;
  soundVolume?: number;
  setSoundVolume?: (val: number) => void;
  hapticsEnabled?: boolean;
  setHapticsEnabled?: (val: boolean) => void;
  hapticIntensity?: HapticIntensity;
  setHapticIntensity?: (val: HapticIntensity) => void;
  glyphStyle?: ControllerGlyphStyle;
  setGlyphStyle?: (val: ControllerGlyphStyle) => void;
  savedToast: boolean;
  onSubmit: (e: React.FormEvent) => void;
}

export function StorePathsSettings({
  steamText,
  setSteamText,
  gogText,
  setGogText,
  epicText,
  setEpicText,
  amazonText,
  setAmazonText,
  eaText,
  setEaText,
  ubisoftText,
  setUbisoftText,
  tempDir,
  setTempDir,
  printOutputDir,
  setPrintOutputDir,
  saveBackupsDir = "",
  setSaveBackupsDir,
  defaultSaveBackupsDirPath = "",
  ambientLighting,
  setAmbientLighting,
  soundEffects,
  setSoundEffects,
  soundVolume = 0.5,
  setSoundVolume,
  hapticsEnabled = true,
  setHapticsEnabled,
  hapticIntensity = "balanced",
  setHapticIntensity,
  glyphStyle = "auto",
  setGlyphStyle,
  savedToast,
  onSubmit,
}: StorePathsSettingsProps) {
  const { t } = useTranslation();

  return (
    <form
      onSubmit={onSubmit}
      className="space-y-4 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5"
    >
      <h2 className="text-base font-semibold text-white">
        {t("views.settings.pathsSection")}
      </h2>

      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{t("views.settings.steamPathsLabel")}</span>
        <textarea
          rows={2}
          value={steamText}
          onChange={(e) => setSteamText(e.target.value)}
          className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2.5 font-mono text-xs text-white"
        />
      </label>

      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{t("views.settings.gogPathsLabel")}</span>
        <textarea
          rows={2}
          value={gogText}
          onChange={(e) => setGogText(e.target.value)}
          className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2.5 font-mono text-xs text-white"
        />
      </label>

      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{t("views.settings.epicPathsLabel")}</span>
        <textarea
          rows={2}
          value={epicText}
          onChange={(e) => setEpicText(e.target.value)}
          className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2.5 font-mono text-xs text-white"
        />
      </label>

      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{t("views.settings.amazonPathsLabel")}</span>
        <textarea
          rows={2}
          value={amazonText}
          onChange={(e) => setAmazonText(e.target.value)}
          className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2.5 font-mono text-xs text-white"
        />
      </label>

      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{t("views.settings.eaPathsLabel")}</span>
        <textarea
          rows={2}
          value={eaText}
          onChange={(e) => setEaText(e.target.value)}
          className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2.5 font-mono text-xs text-white"
        />
      </label>

      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{t("views.settings.ubisoftPathsLabel")}</span>
        <textarea
          rows={2}
          value={ubisoftText}
          onChange={(e) => setUbisoftText(e.target.value)}
          className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-2.5 font-mono text-xs text-white"
        />
      </label>

      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{t("views.settings.tempDirLabel")}</span>
        <input
          value={tempDir}
          onChange={(e) => setTempDir(e.target.value)}
          className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 font-mono text-xs text-white"
        />
      </label>

      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{t("views.settings.printOutputDirLabel")}</span>
        <input
          value={printOutputDir}
          onChange={(e) => setPrintOutputDir(e.target.value)}
          className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 font-mono text-xs text-white"
        />
        <span className="block text-[11px] text-zinc-500">
          {t("views.settings.printOutputDirHint")}
        </span>
      </label>

      {setSaveBackupsDir && (
        <div className="space-y-1 text-xs text-zinc-300">
          <label className="block space-y-1">
            <span>{t("saveBackups.settingsDirLabel")}</span>
            <div className="flex gap-2">
              <input
                value={saveBackupsDir}
                onChange={(e) => setSaveBackupsDir(e.target.value)}
                placeholder={defaultSaveBackupsDirPath}
                className="min-w-0 flex-1 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 font-mono text-xs text-white placeholder:text-zinc-500"
              />
              <button
                type="button"
                onClick={() => {
                  void pickArchiveOutputDir(saveBackupsDir.trim() || defaultSaveBackupsDirPath || null).then((picked) => {
                    if (picked) setSaveBackupsDir(picked);
                  });
                }}
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-2 text-xs font-medium text-zinc-200 hover:border-amber-400"
              >
                <FolderOpen className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
                {t("saveBackups.browseDir")}
              </button>
            </div>
          </label>
          <span className="block text-[11px] text-zinc-500">
            {t("saveBackups.settingsDirHint", { path: defaultSaveBackupsDirPath || "coldshelf/save_backups" })}
          </span>
        </div>
      )}

      <div className="space-y-3 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3">
        <p className="text-xs font-semibold text-white">
          {t("views.settings.experienceSection")}
        </p>
        <label className="flex items-start gap-2.5 text-xs text-zinc-200">
          <input
            type="checkbox"
            checked={ambientLighting}
            onChange={(e) => setAmbientLighting(e.target.checked)}
            className="mt-0.5 accent-amber-500"
          />
          <span>
            <span className="block font-medium">
              {t("views.settings.ambientLightingLabel")}
            </span>
            <span className="text-[11px] text-zinc-400">
              {t("views.settings.ambientLightingHint")}
            </span>
          </span>
        </label>
        <label className="flex items-start gap-2.5 text-xs text-zinc-200">
          <input
            type="checkbox"
            checked={soundEffects}
            onChange={(e) => setSoundEffects(e.target.checked)}
            className="mt-0.5 accent-amber-500"
          />
          <span>
            <span className="block font-medium">
              {t("views.settings.soundEffectsLabel")}
            </span>
            <span className="text-[11px] text-zinc-400">
              {t("views.settings.soundEffectsHint")}
            </span>
          </span>
        </label>

        {setSoundVolume && (
          <label className="flex items-center justify-between gap-4 pt-1 text-xs text-zinc-200">
            <span className="font-medium">{t("settingsExperience.soundVolumeLabel")}</span>
            <div className="flex items-center gap-2">
              <input
                type="range"
                min={0}
                max={100}
                step={5}
                disabled={!soundEffects}
                value={Math.round(soundVolume * 100)}
                onChange={(e) => {
                  const nextVol = Number(e.target.value) / 100;
                  configureHaptics({ soundVolume: nextVol });
                  setSoundVolume(nextVol);
                }}
                className="w-28 accent-amber-500 disabled:opacity-40"
              />
              <span className="w-9 text-right font-mono text-[11px] text-zinc-400">
                {Math.round(soundVolume * 100)}%
              </span>
            </div>
          </label>
        )}

        {setHapticsEnabled && (
          <label className="flex items-start gap-2.5 text-xs text-zinc-200">
            <input
              type="checkbox"
              checked={hapticsEnabled}
              onChange={(e) => setHapticsEnabled(e.target.checked)}
              className="mt-0.5 accent-amber-500"
            />
            <span>
              <span className="block font-medium">
                {t("settingsExperience.hapticsEnabledLabel")}
              </span>
              <span className="text-[11px] text-zinc-400">
                {t("settingsExperience.hapticsEnabledHint")}
              </span>
            </span>
          </label>
        )}

        {setHapticIntensity && (
          <div className="flex flex-wrap items-center justify-between gap-2 pt-1 text-xs text-zinc-200">
            <span className="font-medium">{t("settingsExperience.hapticIntensityLabel")}</span>
            <div className="flex items-center gap-1.5">
              {(["subtle", "balanced", "strong"] as const).map((lvl) => (
                <button
                  key={lvl}
                  type="button"
                  disabled={!hapticsEnabled}
                  onClick={() => {
                    configureHaptics({ intensity: lvl });
                    setHapticIntensity(lvl);
                    triggerFeedback("confirm");
                  }}
                  className={`rounded-sm px-2 py-1 font-mono text-[10px] font-semibold uppercase disabled:opacity-40 ${
                    hapticIntensity === lvl
                      ? "bg-amber-500 text-zinc-950"
                      : "border border-white/10 bg-[color:var(--surface-plate)] text-zinc-300"
                  }`}
                >
                  {t(`settingsExperience.hapticLevels.${lvl}`)}
                </button>
              ))}
              <button
                type="button"
                onClick={() => testHapticFeedback()}
                className="rounded-sm border border-emerald-500/40 bg-emerald-500/15 px-2 py-1 font-mono text-[10px] font-semibold text-emerald-300 hover:bg-emerald-500 hover:text-zinc-950"
              >
                {t("settingsExperience.testHapticsButton")}
              </button>
            </div>
          </div>
        )}

        {setGlyphStyle && (
          <div className="flex flex-wrap items-center justify-between gap-2 pt-1 text-xs text-zinc-200">
            <span className="font-medium">{t("settingsExperience.glyphStyleLabel")}</span>
            <div className="flex items-center gap-1.5">
              {(["auto", "playstation", "xbox"] as const).map((style) => (
                <button
                  key={style}
                  type="button"
                  onClick={() => setGlyphStyle(style)}
                  className={`rounded-sm px-2 py-1 font-mono text-[10px] font-semibold uppercase ${
                    glyphStyle === style
                      ? "bg-amber-500 text-zinc-950"
                      : "border border-white/10 bg-[color:var(--surface-plate)] text-zinc-300"
                  }`}
                >
                  {t(`settingsExperience.glyphStyles.${style}`)}
                </button>
              ))}
            </div>
          </div>
        )}
      </div>

      <div className="flex items-center gap-3">
        <button
          type="submit"
          className="inline-flex items-center gap-2 rounded-sm bg-amber-500 px-4 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400"
        >
          <Save className="h-3.5 w-3.5" aria-hidden="true" />
          {t("views.settings.saveButton")}
        </button>
        {savedToast && (
          <span className="inline-flex items-center gap-1 text-xs text-emerald-400">
            <Check className="h-3.5 w-3.5" aria-hidden="true" />
            {t("views.settings.savedToast")}
          </span>
        )}
      </div>
    </form>
  );
}
