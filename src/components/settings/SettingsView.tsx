import { RefreshCw, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { normalizeAppLanguage } from "../../i18n";
import {
  getLibraryHeroRotationMode,
  setLibraryHeroRotationMode,
  type LibraryHeroRotationMode,
} from "../../utils/libraryHero";
import {
  DEFAULT_STORE_PRIORITY_ORDER,
  defaultPrintOutputDir,
  defaultSaveBackupsDir,
  getOAuthUrls,
  hasSteamGridDbKey,
  listDedupExclusions,
  resetDedupExclusions,
  saveSettings,
  type AccountSyncProgress,
  type AppInfo,
  type AppSettings,
  type ClearMetadataCacheResult,
  type ControllerGlyphStyle,
  type HapticIntensity,
  type OAuthConfigUrls,
  type StoreKind,
  type UiMode,
} from "../../types/ipc";
import { AccountsSettings } from "./AccountsSettings";
import { AboutSettings } from "./AboutSettings";
import { ArchiveFoldersSettings } from "./ArchiveFoldersSettings";
import { ApplicationBackupSettings } from "./ApplicationBackupSettings";
import { AutostartSettings } from "./AutostartSettings";
import { PeriodicVerificationSettings } from "./PeriodicVerificationSettings";
import { ScheduledBackupSettings } from "./ScheduledBackupSettings";
import { EmulatorProfilesSettings } from "./EmulatorProfilesSettings";
import { AppearanceSettings } from "./AppearanceSettings";
import { GeneralSettings } from "./GeneralSettings";
import { MetadataSettings } from "./MetadataSettings";
import { StorePathsSettings } from "./StorePathsSettings";

interface SettingsViewProps {
  appInfo?: AppInfo | null;
  settings: AppSettings;
  initialTab?: "general" | "accounts";
  accountSyncProgress?: Partial<Record<StoreKind, AccountSyncProgress>>;
  onSettingsSaved: (updated: AppSettings) => void;
  onUiModeChange?: (mode: UiMode) => void;
  onLibraryChanged: () => void;
  onRefreshMetadata?: () => void;
  onClearMetadataCache?: (includeLocked?: boolean) => Promise<ClearMetadataCacheResult | void>;
}

export function SettingsView({
  appInfo,
  settings,
  initialTab,
  accountSyncProgress,
  onSettingsSaved,
  onUiModeChange,
  onLibraryChanged,
  onRefreshMetadata,
  onClearMetadataCache,
}: SettingsViewProps) {
  const { t, i18n } = useTranslation();
  const currentLang = normalizeAppLanguage(i18n.resolvedLanguage ?? i18n.language);
  const [tab, setTab] = useState<"general" | "accounts">(initialTab ?? "general");

  useEffect(() => {
    if (initialTab) {
      setTab(initialTab);
    }
  }, [initialTab]);

  const [steamText, setSteamText] = useState(settings.steamPaths.join("\n"));
  const [gogText, setGogText] = useState(settings.gogPaths.join("\n"));
  const [epicText, setEpicText] = useState(settings.epicPaths.join("\n"));
  const [amazonText, setAmazonText] = useState(settings.amazonPaths.join("\n"));
  const [eaText, setEaText] = useState(settings.eaPaths.join("\n"));
  const [ubisoftText, setUbisoftText] = useState(settings.ubisoftPaths.join("\n"));
  const [tempDir, setTempDir] = useState(settings.tempDir);
  const [printOutputDir, setPrintOutputDir] = useState(settings.printOutputDir ?? "");
  const [saveBackupsDir, setSaveBackupsDir] = useState(settings.saveBackupsDir ?? "");
  const [defaultSaveBackupsDirPath, setDefaultSaveBackupsDirPath] = useState("");
  const [ambientLighting, setAmbientLighting] = useState(settings.dynamicAmbientLighting ?? true);
  const [soundEffects, setSoundEffects] = useState(settings.uiSoundEffects ?? true);
  const [soundVolume, setSoundVolume] = useState(settings.uiSoundVolume ?? 0.65);
  const [hapticsEnabled, setHapticsEnabled] = useState(settings.hapticFeedbackEnabled ?? true);
  const [hapticIntensity, setHapticIntensity] = useState<HapticIntensity>(
    settings.hapticIntensity ?? "balanced",
  );
  const [glyphStyle, setGlyphStyle] = useState<ControllerGlyphStyle>(
    settings.controllerGlyphStyle ?? "auto",
  );
  const [libraryHeroRotationMode, setHeroRotationMode] = useState(
    getLibraryHeroRotationMode,
  );
  const [savedToast, setSavedToast] = useState(false);

  const [oauthUrls, setOauthUrls] = useState<OAuthConfigUrls | null>(null);
  const [steamGridConfigured, setSteamGridConfigured] = useState(false);
  const [accountBusy, setAccountBusy] = useState(false);
  const [accountError, setAccountError] = useState<string | null>(null);
  const [splitOverrideCount, setSplitOverrideCount] = useState(0);
  const [resetNotice, setResetNotice] = useState<string | null>(null);
  const [clearingCache, setClearingCache] = useState(false);
  const [cacheNotice, setCacheNotice] = useState<string | null>(null);
  const [activitySettingsError, setActivitySettingsError] = useState<string | null>(null);

  useEffect(() => {
    setSteamText(settings.steamPaths.join("\n"));
    setGogText(settings.gogPaths.join("\n"));
    setEpicText(settings.epicPaths.join("\n"));
    setAmazonText(settings.amazonPaths.join("\n"));
    setEaText(settings.eaPaths.join("\n"));
    setUbisoftText(settings.ubisoftPaths.join("\n"));
    setTempDir(settings.tempDir);
    if (settings.printOutputDir) {
      setPrintOutputDir(settings.printOutputDir);
    } else {
      void defaultPrintOutputDir().then(setPrintOutputDir);
    }
    setSaveBackupsDir(settings.saveBackupsDir ?? "");
    void defaultSaveBackupsDir().then(setDefaultSaveBackupsDirPath).catch(() => {});
    setAmbientLighting(settings.dynamicAmbientLighting ?? true);
    setSoundEffects(settings.uiSoundEffects ?? true);
    setSoundVolume(settings.uiSoundVolume ?? 0.65);
    setHapticsEnabled(settings.hapticFeedbackEnabled ?? true);
    setHapticIntensity(settings.hapticIntensity ?? "balanced");
    setGlyphStyle(settings.controllerGlyphStyle ?? "auto");
  }, [settings]);

  useEffect(() => {
    void getOAuthUrls().then(setOauthUrls);
    void hasSteamGridDbKey().then(setSteamGridConfigured);
    void listDedupExclusions()
      .then((list) => setSplitOverrideCount(list.length))
      .catch(() => setSplitOverrideCount(0));
  }, []);

  async function persistDedupUpdate(patch: Partial<AppSettings>) {
    const updated = await saveSettings({
      ...settings,
      ...patch,
    });
    onSettingsSaved(updated);
  }

  function handleLibraryHeroRotationModeChange(mode: LibraryHeroRotationMode) {
    setLibraryHeroRotationMode(mode);
    setHeroRotationMode(mode);
  }

  function handleMoveStorePriority(store: StoreKind, direction: -1 | 1) {
    const current = [
      ...(settings.storePriorityOrder ?? DEFAULT_STORE_PRIORITY_ORDER),
      ...DEFAULT_STORE_PRIORITY_ORDER.filter(
        (s) => !(settings.storePriorityOrder ?? DEFAULT_STORE_PRIORITY_ORDER).includes(s),
      ),
    ];
    const idx = current.indexOf(store);
    const nextIdx = idx + direction;
    if (idx < 0 || nextIdx < 0 || nextIdx >= current.length) return;
    const reordered = [...current];
    const [moved] = reordered.splice(idx, 1);
    reordered.splice(nextIdx, 0, moved);
    void persistDedupUpdate({ storePriorityOrder: reordered });
  }

  async function handleResetSplitOverrides() {
    const cleared = await resetDedupExclusions();
    setSplitOverrideCount(0);
    setResetNotice(t("views.settings.resetSplitOverridesDone", { count: cleared }));
    onLibraryChanged();
  }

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
      eaPaths: splitLines(eaText),
      ubisoftPaths: splitLines(ubisoftText),
      tempDir: tempDir.trim() || settings.tempDir,
      printOutputDir: printOutputDir.trim() || null,
      saveBackupsDir: saveBackupsDir.trim() || undefined,
      dynamicAmbientLighting: ambientLighting,
      uiSoundEffects: soundEffects,
      uiSoundVolume: soundVolume,
      hapticFeedbackEnabled: hapticsEnabled,
      hapticIntensity,
      controllerGlyphStyle: glyphStyle,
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

  async function handleClearMetadataCacheAction() {
    if (!onClearMetadataCache || clearingCache) return;
    setClearingCache(true);
    setCacheNotice(null);
    try {
      const res = await onClearMetadataCache(true);
      if (res) {
        setCacheNotice(
          t("views.settings.accounts.clearCacheDone", {
            rows: res.deletedRows,
            files: res.clearedFiles,
          }),
        );
      } else {
        setCacheNotice(
          t("views.settings.accounts.clearCacheDone", { rows: 0, files: 0 }),
        );
      }
    } finally {
      setClearingCache(false);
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
                : "border border-white/10 bg-[color:var(--surface-panel)] text-zinc-300 hover:text-white"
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
                : "border border-white/10 bg-[color:var(--surface-panel)] text-zinc-300 hover:text-white"
            }`}
          >
            {t("views.settings.tabAccounts")}
          </button>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {onClearMetadataCache && (
            <button
              type="button"
              disabled={clearingCache}
              onClick={() => void handleClearMetadataCacheAction()}
              className="inline-flex items-center gap-1.5 rounded-sm border border-amber-500/40 bg-amber-500/10 px-3 py-1.5 text-xs font-semibold text-amber-300 hover:bg-amber-500/20 disabled:opacity-50"
            >
              <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
              {clearingCache
                ? t("views.settings.accounts.clearingCacheLabel")
                : t("views.settings.accounts.clearCacheButton")}
            </button>
          )}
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
      </div>

      {cacheNotice && (
        <p className="rounded-sm border border-emerald-500/35 bg-emerald-500/10 px-3 py-2 text-xs text-emerald-200">
          {cacheNotice}
        </p>
      )}

      {tab === "general" ? (
        <div className="grid items-start gap-6 lg:grid-cols-2">
          <div className="space-y-6">
            <ArchiveFoldersSettings settings={settings} onSettingsSaved={onSettingsSaved} />
            <ApplicationBackupSettings />
            <ScheduledBackupSettings settings={settings} onSettingsSaved={onSettingsSaved} />
            <PeriodicVerificationSettings settings={settings} onSettingsSaved={onSettingsSaved} />
            <EmulatorProfilesSettings
              settings={settings}
              platform={appInfo?.platform}
              onSettingsSaved={onSettingsSaved}
              onLibraryChanged={onLibraryChanged}
            />
            <AutostartSettings />
            <StorePathsSettings
              steamText={steamText}
              setSteamText={setSteamText}
              gogText={gogText}
              setGogText={setGogText}
              epicText={epicText}
              setEpicText={setEpicText}
              amazonText={amazonText}
              setAmazonText={setAmazonText}
              eaText={eaText}
              setEaText={setEaText}
              ubisoftText={ubisoftText}
              setUbisoftText={setUbisoftText}
              tempDir={tempDir}
              setTempDir={setTempDir}
              printOutputDir={printOutputDir}
              setPrintOutputDir={setPrintOutputDir}
              saveBackupsDir={saveBackupsDir}
              setSaveBackupsDir={setSaveBackupsDir}
              defaultSaveBackupsDirPath={defaultSaveBackupsDirPath}
              ambientLighting={ambientLighting}
              setAmbientLighting={setAmbientLighting}
              soundEffects={soundEffects}
              setSoundEffects={setSoundEffects}
              soundVolume={soundVolume}
              setSoundVolume={setSoundVolume}
              hapticsEnabled={hapticsEnabled}
              setHapticsEnabled={setHapticsEnabled}
              hapticIntensity={hapticIntensity}
              setHapticIntensity={setHapticIntensity}
              glyphStyle={glyphStyle}
              setGlyphStyle={setGlyphStyle}
              savedToast={savedToast}
              onSubmit={(e) => void handleSave(e)}
            />
            <AboutSettings appInfo={appInfo} />
          </div>
          <div className="space-y-6">
            <AppearanceSettings settings={settings} onSettingsSaved={onSettingsSaved} />
            <GeneralSettings
              hideDuplicates={settings.hideDuplicates ?? true}
              fuzzyDuplicateMatching={settings.fuzzyDuplicateMatching ?? true}
              includeXboxGamePass={settings.includeXboxGamePass ?? false}
              runInBackground={settings.runInBackground ?? true}
              localPlaytimeTracking={settings.localPlaytimeTracking}
              localActivityError={activitySettingsError}
              onToggleLocalPlaytime={(value) => {
                setActivitySettingsError(null);
                void persistDedupUpdate({ localPlaytimeTracking: value })
                  .catch((error: unknown) => setActivitySettingsError(String(error)));
              }}
              storePriorityOrder={settings.storePriorityOrder ?? DEFAULT_STORE_PRIORITY_ORDER}
              libraryHeroRotationMode={libraryHeroRotationMode}
              uiMode={settings.uiMode ?? "desktop"}
              consoleFullscreen={settings.consoleFullscreen ?? false}
              libraryViewMode={settings.libraryViewMode ?? "grid"}
              splitOverrideCount={splitOverrideCount}
              resetNotice={resetNotice}
              onToggleHideDuplicates={(value) => {
                void persistDedupUpdate({ hideDuplicates: value });
              }}
              onToggleFuzzyMatching={(value) => {
                void persistDedupUpdate({ fuzzyDuplicateMatching: value });
              }}
              onToggleXboxGamePass={(value) => {
                void persistDedupUpdate({ includeXboxGamePass: value });
                onLibraryChanged();
              }}
              onToggleRunInBackground={(value) => {
                void persistDedupUpdate({ runInBackground: value });
              }}
              onUiModeChange={onUiModeChange}
              onToggleConsoleFullscreen={(value) => {
                void persistDedupUpdate({ consoleFullscreen: value });
              }}
              onLibraryViewModeChange={(mode) => {
                void persistDedupUpdate({ libraryViewMode: mode });
              }}
              onLanguageChange={(language) => {
                void persistDedupUpdate({ language });
              }}
              onLibraryHeroRotationModeChange={handleLibraryHeroRotationModeChange}
              onMoveStorePriority={handleMoveStorePriority}
              onResetSplitOverrides={() => void handleResetSplitOverrides()}
            />
          </div>
        </div>
      ) : (
        <AccountsSettings
          settings={settings}
          oauthUrls={oauthUrls}
          accountBusy={accountBusy}
          accountError={accountError}
          syncProgress={accountSyncProgress}
          runAccountAction={runAccountAction}
          onSettingsSaved={onSettingsSaved}
          onLibraryChanged={onLibraryChanged}
          extraSlot={
            <MetadataSettings
              steamGridConfigured={steamGridConfigured}
              onSteamGridConfiguredChange={setSteamGridConfigured}
              accountBusy={accountBusy}
              runAccountAction={runAccountAction}
              onClearMetadataCache={onClearMetadataCache}
              clearingCache={clearingCache}
              onClearCacheClick={() => void handleClearMetadataCacheAction()}
              settings={settings}
              onSettingsSaved={onSettingsSaved}
            />
          }
        />
      )}
    </div>
  );
}
