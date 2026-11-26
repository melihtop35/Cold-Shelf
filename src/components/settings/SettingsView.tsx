import { RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { type SupportedLanguage } from "../../i18n";
import {
  getOAuthUrls,
  hasSteamGridDbKey,
  saveSettings,
  type AppSettings,
  type OAuthConfigUrls,
} from "../../types/ipc";
import { AccountsSettings } from "./AccountsSettings";
import { GeneralSettings } from "./GeneralSettings";
import { MetadataSettings } from "./MetadataSettings";
import { StorePathsSettings } from "./StorePathsSettings";

interface SettingsViewProps {
  settings: AppSettings;
  onSettingsSaved: (updated: AppSettings) => void;
  onLibraryChanged: () => void;
  onRefreshMetadata?: () => void;
}

export function SettingsView({
  settings,
  onSettingsSaved,
  onLibraryChanged,
  onRefreshMetadata,
}: SettingsViewProps) {
  const { t, i18n } = useTranslation();
  const currentLang: SupportedLanguage = i18n.language === "tr" ? "tr" : "en";
  const [tab, setTab] = useState<"general" | "accounts">("general");

  const [steamText, setSteamText] = useState(settings.steamPaths.join("\n"));
  const [gogText, setGogText] = useState(settings.gogPaths.join("\n"));
  const [epicText, setEpicText] = useState(settings.epicPaths.join("\n"));
  const [amazonText, setAmazonText] = useState(settings.amazonPaths.join("\n"));
  const [tempDir, setTempDir] = useState(settings.tempDir);
  const [compressionLevel, setCompressionLevel] = useState(settings.defaultCompressionLevel);
  const [ambientLighting, setAmbientLighting] = useState(settings.dynamicAmbientLighting ?? true);
  const [soundEffects, setSoundEffects] = useState(settings.uiSoundEffects ?? true);
  const [savedToast, setSavedToast] = useState(false);

  const [oauthUrls, setOauthUrls] = useState<OAuthConfigUrls | null>(null);
  const [steamGridConfigured, setSteamGridConfigured] = useState(false);
  const [accountBusy, setAccountBusy] = useState(false);
  const [accountError, setAccountError] = useState<string | null>(null);

  useEffect(() => {
    setSteamText(settings.steamPaths.join("\n"));
    setGogText(settings.gogPaths.join("\n"));
    setEpicText(settings.epicPaths.join("\n"));
    setAmazonText(settings.amazonPaths.join("\n"));
    setTempDir(settings.tempDir);
    setCompressionLevel(settings.defaultCompressionLevel);
    setAmbientLighting(settings.dynamicAmbientLighting ?? true);
    setSoundEffects(settings.uiSoundEffects ?? true);
  }, [settings]);

  useEffect(() => {
    void getOAuthUrls().then(setOauthUrls);
    void hasSteamGridDbKey().then(setSteamGridConfigured);
  }, []);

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
      amazonPaths: splitLines(amazonText),
      tempDir: tempDir.trim() || settings.tempDir,
      defaultCompressionLevel: compressionLevel,
      dynamicAmbientLighting: ambientLighting,
      uiSoundEffects: soundEffects,
    });
    onSettingsSaved(updated);
    setSavedToast(true);
    setTimeout(() => setSavedToast(false), 2500);
  }

  async function runAccountAction(fn: () => Promise<void>) {
    setAccountBusy(true);
    setAccountError(null);
    try {
      await fn();
      onLibraryChanged();
    } catch (err) {
      setAccountError(err instanceof Error ? err.message : String(err));
    } finally {
      setAccountBusy(false);
    }
  }

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex gap-1.5">
          <button
            type="button"
            onClick={() => setTab("general")}
            className={`rounded-sm px-4 py-2 text-xs font-bold uppercase tracking-wider ${
              tab === "general"
                ? "bg-amber-500 text-zinc-950"
                : "border border-white/10 bg-[#111318] text-zinc-300 hover:text-white"
            }`}
          >
            {t("views.settings.tabGeneral")}
          </button>
          <button
            type="button"
            onClick={() => setTab("accounts")}
            className={`rounded-sm px-4 py-2 text-xs font-bold uppercase tracking-wider ${
              tab === "accounts"
                ? "bg-amber-500 text-zinc-950"
                : "border border-white/10 bg-[#111318] text-zinc-300 hover:text-white"
            }`}
          >
            {t("views.settings.tabAccounts")}
          </button>
        </div>

        {onRefreshMetadata && (
          <button
            type="button"
            onClick={onRefreshMetadata}
            className="inline-flex items-center gap-1.5 rounded-sm border border-emerald-500/40 bg-emerald-500/10 px-3 py-1.5 text-xs font-semibold text-emerald-300 hover:bg-emerald-500/20"
          >
            <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
            {t("views.settings.accounts.refreshMetadataButton")}
          </button>
        )}
      </div>

      {tab === "general" ? (
        <div className="grid gap-6 lg:grid-cols-2">
          <GeneralSettings currentLang={currentLang} />
          <StorePathsSettings
            steamText={steamText}
            setSteamText={setSteamText}
            gogText={gogText}
            setGogText={setGogText}
            epicText={epicText}
            setEpicText={setEpicText}
            amazonText={amazonText}
            setAmazonText={setAmazonText}
            tempDir={tempDir}
            setTempDir={setTempDir}
            compressionLevel={compressionLevel}
            setCompressionLevel={setCompressionLevel}
            ambientLighting={ambientLighting}
            setAmbientLighting={setAmbientLighting}
            soundEffects={soundEffects}
            setSoundEffects={setSoundEffects}
            savedToast={savedToast}
            onSubmit={(e) => void handleSave(e)}
          />
        </div>
      ) : (
        <AccountsSettings
          settings={settings}
          oauthUrls={oauthUrls}
          accountBusy={accountBusy}
          accountError={accountError}
          runAccountAction={runAccountAction}
          onSettingsSaved={onSettingsSaved}
          extraSlot={
            <MetadataSettings
              steamGridConfigured={steamGridConfigured}
              onSteamGridConfiguredChange={setSteamGridConfigured}
              accountBusy={accountBusy}
              runAccountAction={runAccountAction}
            />
          }
        />
      )}
    </div>
  );
}
