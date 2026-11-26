import { Check, Save } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { setAppLanguage, type SupportedLanguage } from "../i18n";
import { saveSettings, type AppSettings } from "../types/ipc";

interface SettingsViewProps {
  settings: AppSettings;
  onSettingsSaved: (updated: AppSettings) => void;
}

export function SettingsView({ settings, onSettingsSaved }: SettingsViewProps) {
  const { t, i18n } = useTranslation();
  const currentLang: SupportedLanguage = i18n.language === "tr" ? "tr" : "en";

  const [steamText, setSteamText] = useState(settings.steamPaths.join("\n"));
  const [gogText, setGogText] = useState(settings.gogPaths.join("\n"));
  const [epicText, setEpicText] = useState(settings.epicPaths.join("\n"));
  const [tempDir, setTempDir] = useState(settings.tempDir);
  const [compressionLevel, setCompressionLevel] = useState(settings.defaultCompressionLevel);
  const [savedToast, setSavedToast] = useState(false);

  useEffect(() => {
    setSteamText(settings.steamPaths.join("\n"));
    setGogText(settings.gogPaths.join("\n"));
    setEpicText(settings.epicPaths.join("\n"));
    setTempDir(settings.tempDir);
    setCompressionLevel(settings.defaultCompressionLevel);
  }, [settings]);

  const splitLines = (raw: string) =>
    raw
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter(Boolean);

  async function handleSave(e: React.FormEvent) {
    e.preventDefault();
    const updated = await saveSettings({
      ...settings,
      language: currentLang,
      steamPaths: splitLines(steamText),
      gogPaths: splitLines(gogText),
      epicPaths: splitLines(epicText),
      tempDir: tempDir.trim() || settings.tempDir,
      defaultCompressionLevel: compressionLevel,
    });
    onSettingsSaved(updated);
    setSavedToast(true);
    setTimeout(() => setSavedToast(false), 2500);
  }

  return (
    <div className="grid gap-6 lg:grid-cols-2">
      <section className="rounded-2xl border border-slate-800 bg-slate-900/60 p-5">
        <h2 className="text-base font-semibold text-white">
          {t("views.settings.languageSection")}
        </h2>
        <p className="mt-1 text-sm text-slate-400">{t("views.settings.languageHint")}</p>
        <div className="mt-4 flex gap-3">
          <button
            type="button"
            onClick={() => setAppLanguage("en")}
            className={`rounded-xl border px-4 py-2 text-sm font-medium transition-colors ${
              currentLang === "en"
                ? "border-sky-500 bg-sky-500/15 text-sky-200"
                : "border-slate-700 bg-slate-800/60 text-slate-300 hover:bg-slate-800"
            }`}
          >
            {t("language.englishFull")}
          </button>
          <button
            type="button"
            onClick={() => setAppLanguage("tr")}
            className={`rounded-xl border px-4 py-2 text-sm font-medium transition-colors ${
              currentLang === "tr"
                ? "border-sky-500 bg-sky-500/15 text-sky-200"
                : "border-slate-700 bg-slate-800/60 text-slate-300 hover:bg-slate-800"
            }`}
          >
            {t("language.turkishFull")}
          </button>
        </div>
      </section>

      <form
        onSubmit={handleSave}
        className="space-y-4 rounded-2xl border border-slate-800 bg-slate-900/60 p-5"
      >
        <h2 className="text-base font-semibold text-white">
          {t("views.settings.pathsSection")}
        </h2>

        <label className="block space-y-1 text-xs text-slate-300">
          <span>{t("views.settings.steamPathsLabel")}</span>
          <textarea
            rows={2}
            value={steamText}
            onChange={(e) => setSteamText(e.target.value)}
            className="w-full rounded-xl border border-slate-700 bg-slate-950 p-2.5 text-xs text-white"
          />
        </label>

        <label className="block space-y-1 text-xs text-slate-300">
          <span>{t("views.settings.gogPathsLabel")}</span>
          <textarea
            rows={2}
            value={gogText}
            onChange={(e) => setGogText(e.target.value)}
            className="w-full rounded-xl border border-slate-700 bg-slate-950 p-2.5 text-xs text-white"
          />
        </label>

        <label className="block space-y-1 text-xs text-slate-300">
          <span>{t("views.settings.epicPathsLabel")}</span>
          <textarea
            rows={2}
            value={epicText}
            onChange={(e) => setEpicText(e.target.value)}
            className="w-full rounded-xl border border-slate-700 bg-slate-950 p-2.5 text-xs text-white"
          />
        </label>

        <label className="block space-y-1 text-xs text-slate-300">
          <span>{t("views.settings.tempDirLabel")}</span>
          <input
            value={tempDir}
            onChange={(e) => setTempDir(e.target.value)}
            className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-xs text-white"
          />
        </label>

        <label className="block space-y-1 text-xs text-slate-300">
          <span>{t("views.settings.compressionLabel", { level: compressionLevel })}</span>
          <input
            type="range"
            min={1}
            max={19}
            value={compressionLevel}
            onChange={(e) => setCompressionLevel(Number(e.target.value))}
            className="w-full accent-sky-500"
          />
        </label>

        <div className="flex items-center gap-3">
          <button
            type="submit"
            className="inline-flex items-center gap-2 rounded-xl bg-sky-500 px-4 py-2 text-xs font-semibold text-slate-950"
          >
            <Save className="h-3.5 w-3.5" aria-hidden="true" />
            {t("views.settings.saveButton")}
          </button>
          {savedToast && (
            <span className="inline-flex items-center gap-1 text-xs text-emerald-300">
              <Check className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.settings.savedToast")}
            </span>
          )}
        </div>
      </form>
    </div>
  );
}
