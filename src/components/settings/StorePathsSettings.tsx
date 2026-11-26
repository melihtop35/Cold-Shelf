import { Check, Save } from "lucide-react";
import { useTranslation } from "react-i18next";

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
  compressionLevel: number;
  setCompressionLevel: (val: number) => void;
  ambientLighting: boolean;
  setAmbientLighting: (val: boolean) => void;
  soundEffects: boolean;
  setSoundEffects: (val: boolean) => void;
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
  compressionLevel,
  setCompressionLevel,
  ambientLighting,
  setAmbientLighting,
  soundEffects,
  setSoundEffects,
  savedToast,
  onSubmit,
}: StorePathsSettingsProps) {
  const { t } = useTranslation();

  return (
    <form
      onSubmit={onSubmit}
      className="space-y-4 rounded-md border border-white/[0.08] bg-[#111318] p-5"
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
          className="w-full rounded-sm border border-white/10 bg-[#090A0D] p-2.5 font-mono text-xs text-white"
        />
      </label>

      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{t("views.settings.gogPathsLabel")}</span>
        <textarea
          rows={2}
          value={gogText}
          onChange={(e) => setGogText(e.target.value)}
          className="w-full rounded-sm border border-white/10 bg-[#090A0D] p-2.5 font-mono text-xs text-white"
        />
      </label>

      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{t("views.settings.epicPathsLabel")}</span>
        <textarea
          rows={2}
          value={epicText}
          onChange={(e) => setEpicText(e.target.value)}
          className="w-full rounded-sm border border-white/10 bg-[#090A0D] p-2.5 font-mono text-xs text-white"
        />
      </label>

      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{t("views.settings.amazonPathsLabel")}</span>
        <textarea
          rows={2}
          value={amazonText}
          onChange={(e) => setAmazonText(e.target.value)}
          className="w-full rounded-sm border border-white/10 bg-[#090A0D] p-2.5 font-mono text-xs text-white"
        />
      </label>

      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{t("views.settings.eaPathsLabel")}</span>
        <textarea
          rows={2}
          value={eaText}
          onChange={(e) => setEaText(e.target.value)}
          className="w-full rounded-sm border border-white/10 bg-[#090A0D] p-2.5 font-mono text-xs text-white"
        />
      </label>

      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{t("views.settings.ubisoftPathsLabel")}</span>
        <textarea
          rows={2}
          value={ubisoftText}
          onChange={(e) => setUbisoftText(e.target.value)}
          className="w-full rounded-sm border border-white/10 bg-[#090A0D] p-2.5 font-mono text-xs text-white"
        />
      </label>

      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{t("views.settings.tempDirLabel")}</span>
        <input
          value={tempDir}
          onChange={(e) => setTempDir(e.target.value)}
          className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-xs text-white"
        />
      </label>

      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{t("views.settings.printOutputDirLabel")}</span>
        <input
          value={printOutputDir}
          onChange={(e) => setPrintOutputDir(e.target.value)}
          className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-xs text-white"
        />
        <span className="block text-[11px] text-zinc-500">
          {t("views.settings.printOutputDirHint")}
        </span>
      </label>

      <label className="block space-y-1 text-xs text-zinc-300">
        <span>{t("views.settings.compressionLabel", { level: compressionLevel })}</span>
        <input
          type="range"
          min={1}
          max={19}
          value={compressionLevel}
          onChange={(e) => setCompressionLevel(Number(e.target.value))}
          className="w-full accent-amber-500"
        />
      </label>

      <div className="space-y-3 rounded-sm border border-white/10 bg-[#090A0D] p-3">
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
