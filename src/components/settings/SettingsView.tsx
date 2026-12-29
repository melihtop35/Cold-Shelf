import { ArrowRight, Search, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { normalizeAppLanguage } from "../../i18n";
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
  type OAuthConfigUrls,
  type StoreKind,
  type UiMode,
} from "../../types/ipc";
import {
  getLibraryHeroRotationMode,
  setLibraryHeroRotationMode,
  type LibraryHeroRotationMode,
} from "../../utils/libraryHero";
import { AboutSettings } from "./AboutSettings";
import { AccountsSettings } from "./AccountsSettings";
import { AppearanceSettings } from "./AppearanceSettings";
import { ApplicationBackupSettings } from "./ApplicationBackupSettings";
import { ArchiveFoldersSettings } from "./ArchiveFoldersSettings";
import { EmulatorProfilesSettings } from "./EmulatorProfilesSettings";
import { ExperienceSettings } from "./ExperienceSettings";
import { GeneralSettings } from "./GeneralSettings";
import { LibrarySettings } from "./LibrarySettings";
import { MetadataSettings } from "./MetadataSettings";
import { PeriodicVerificationSettings } from "./PeriodicVerificationSettings";
import { ScheduledBackupSettings } from "./ScheduledBackupSettings";
import {
  SETTINGS_CATEGORIES,
  SETTINGS_GROUPS,
  SETTINGS_SEARCH_INDEX,
  type SettingsCategoryId,
} from "./settingsCategories";
import { SettingsCategoryHeader } from "./SettingsPrimitives";
import { StorePathsSettings } from "./StorePathsSettings";

export type { SettingsCategoryId } from "./settingsCategories";

interface SettingsViewProps {
  appInfo?: AppInfo | null;
  settings: AppSettings;
  initialTab?: SettingsCategoryId;
  accountSyncProgress?: Partial<Record<StoreKind, AccountSyncProgress>>;
  onSettingsSaved: (updated: AppSettings) => void;
  onUiModeChange?: (mode: UiMode) => void;
  onLibraryChanged: () => void;
  onRefreshMetadata?: () => void;
  onClearMetadataCache?: (includeLocked?: boolean) => Promise<ClearMetadataCacheResult | void>;
}

const splitLines = (raw: string) =>
  raw
    .split(/\r?\n/)
    .map((s) => s.trim())
    .filter(Boolean);

const joinLines = (items: string[]) => items.join("\n");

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
  const [activeCategory, setActiveCategory] = useState<SettingsCategoryId>(
    initialTab ?? "general",
  );
  const [searchQuery, setSearchQuery] = useState("");

  useEffect(() => {
    if (initialTab) {
      setActiveCategory(initialTab);
    }
  }, [initialTab]);

  // Paths draft state (explicit Save / Discard flow)
  const [steamText, setSteamText] = useState(joinLines(settings.steamPaths));
  const [gogText, setGogText] = useState(joinLines(settings.gogPaths));
  const [epicText, setEpicText] = useState(joinLines(settings.epicPaths));
  const [amazonText, setAmazonText] = useState(joinLines(settings.amazonPaths));
  const [eaText, setEaText] = useState(joinLines(settings.eaPaths));
  const [ubisoftText, setUbisoftText] = useState(joinLines(settings.ubisoftPaths));
  const [tempDir, setTempDir] = useState(settings.tempDir);
  const [printOutputDir, setPrintOutputDir] = useState(settings.printOutputDir ?? "");
  const [defaultPrintDirPath, setDefaultPrintDirPath] = useState("");
  const [saveBackupsDir, setSaveBackupsDir] = useState(settings.saveBackupsDir ?? "");
  const [defaultSaveBackupsDirPath, setDefaultSaveBackupsDirPath] = useState("");
  const [savedToast, setSavedToast] = useState(false);

  // Instant-save UI state
  const [libraryHeroRotationMode, setHeroRotationMode] = useState(
    getLibraryHeroRotationMode,
  );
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
    setSteamText(joinLines(settings.steamPaths));
    setGogText(joinLines(settings.gogPaths));
    setEpicText(joinLines(settings.epicPaths));
    setAmazonText(joinLines(settings.amazonPaths));
    setEaText(joinLines(settings.eaPaths));
    setUbisoftText(joinLines(settings.ubisoftPaths));
    setTempDir(settings.tempDir);
    if (settings.printOutputDir) {
      setPrintOutputDir(settings.printOutputDir);
    } else {
      void defaultPrintOutputDir()
        .then((dir) => {
          const safeDir = dir ?? "";
          setDefaultPrintDirPath(safeDir);
          setPrintOutputDir(safeDir);
        })
        .catch(() => {});
    }
    setSaveBackupsDir(settings.saveBackupsDir ?? "");
    void defaultSaveBackupsDir().then((dir) => setDefaultSaveBackupsDirPath(dir ?? "")).catch(() => {});
  }, [settings]);

  useEffect(() => {
    void getOAuthUrls().then(setOauthUrls);
    void hasSteamGridDbKey().then(setSteamGridConfigured);
    void listDedupExclusions()
      .then((list) => setSplitOverrideCount(list.length))
      .catch(() => setSplitOverrideCount(0));
  }, []);

  const isPathsDirty = useMemo(() => {
    const expectedPrintDir = settings.printOutputDir ?? defaultPrintDirPath;
    return (
      steamText !== joinLines(settings.steamPaths) ||
      gogText !== joinLines(settings.gogPaths) ||
      epicText !== joinLines(settings.epicPaths) ||
      amazonText !== joinLines(settings.amazonPaths) ||
      eaText !== joinLines(settings.eaPaths) ||
      ubisoftText !== joinLines(settings.ubisoftPaths) ||
      (tempDir ?? "").trim() !== (settings.tempDir ?? "").trim() ||
      (printOutputDir ?? "").trim() !== (expectedPrintDir ?? "").trim() ||
      (saveBackupsDir ?? "").trim() !== (settings.saveBackupsDir ?? "").trim()
    );
  }, [
    amazonText,
    defaultPrintDirPath,
    eaText,
    epicText,
    gogText,
    printOutputDir,
    saveBackupsDir,
    settings,
    steamText,
    tempDir,
    ubisoftText,
  ]);

  function handleDiscardPaths() {
    setSteamText(joinLines(settings.steamPaths));
    setGogText(joinLines(settings.gogPaths));
    setEpicText(joinLines(settings.epicPaths));
    setAmazonText(joinLines(settings.amazonPaths));
    setEaText(joinLines(settings.eaPaths));
    setUbisoftText(joinLines(settings.ubisoftPaths));
    setTempDir(settings.tempDir);
    setPrintOutputDir(settings.printOutputDir ?? defaultPrintDirPath);
    setSaveBackupsDir(settings.saveBackupsDir ?? "");
  }

  async function persistSettingsPatch(patch: Partial<AppSettings>) {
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
    void persistSettingsPatch({ storePriorityOrder: reordered });
  }

  async function handleResetSplitOverrides() {
    const cleared = await resetDedupExclusions();
    setSplitOverrideCount(0);
    setResetNotice(t("views.settings.resetSplitOverridesDone", { count: cleared }));
    onLibraryChanged();
  }

  async function handleSavePaths(e: React.FormEvent) {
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

  const trimmedQuery = searchQuery.trim().toLowerCase();
  const searchResults = useMemo(() => {
    if (!trimmedQuery) return [];
    return SETTINGS_SEARCH_INDEX.filter((entry) => {
      const categoryDef = SETTINGS_CATEGORIES.find((c) => c.id === entry.category);
      const haystack = [
        t(entry.titleKey),
        t(entry.descriptionKey),
        categoryDef ? t(categoryDef.labelKey) : "",
        ...(entry.keywordKeys?.map((key) => t(key)) ?? []),
        ...(entry.extraKeywords ?? []),
      ]
        .join(" ")
        .toLowerCase();
      return haystack.includes(trimmedQuery);
    });
  }, [trimmedQuery, t]);

  const linkedCount = settings.linkedAccounts.filter((a) => a?.linked).length;
  const emulatorCount = Array.isArray(settings.emulatorProfiles)
    ? settings.emulatorProfiles.length
    : 0;
  const backupsActive = Boolean(
    settings.scheduledBackupDir || settings.periodicVerification?.enabled,
  );

  const activeCategoryDef =
    SETTINGS_CATEGORIES.find((c) => c.id === activeCategory) ?? SETTINGS_CATEGORIES[0];

  function selectCategory(id: SettingsCategoryId) {
    setActiveCategory(id);
    setSearchQuery("");
  }

  function renderCategoryContent() {
    switch (activeCategory) {
      case "general":
        return (
          <GeneralSettings
            uiMode={settings.uiMode ?? "desktop"}
            consoleFullscreen={settings.consoleFullscreen ?? false}
            runInBackground={settings.runInBackground ?? true}
            localPlaytimeTracking={settings.localPlaytimeTracking}
            localActivityError={activitySettingsError}
            onLanguageChange={(language) => {
              void persistSettingsPatch({ language });
            }}
            onUiModeChange={onUiModeChange}
            onToggleConsoleFullscreen={(value) => {
              void persistSettingsPatch({ consoleFullscreen: value });
            }}
            onToggleRunInBackground={(value) => {
              void persistSettingsPatch({ runInBackground: value });
            }}
            onToggleLocalPlaytime={(value) => {
              setActivitySettingsError(null);
              void persistSettingsPatch({ localPlaytimeTracking: value }).catch(
                (error: unknown) => setActivitySettingsError(String(error)),
              );
            }}
          />
        );

      case "appearance":
        return (
          <div className="space-y-5">
            <AppearanceSettings settings={settings} onSettingsSaved={onSettingsSaved} />
            <ExperienceSettings
              settings={settings}
              onUpdateSettings={(patch) => {
                void persistSettingsPatch(patch);
              }}
            />
          </div>
        );

      case "library":
        return (
          <div className="space-y-5">
            <LibrarySettings
              libraryViewMode={settings.libraryViewMode ?? "grid"}
              libraryHeroRotationMode={libraryHeroRotationMode}
              hideDuplicates={settings.hideDuplicates ?? true}
              fuzzyDuplicateMatching={settings.fuzzyDuplicateMatching ?? true}
              includeXboxGamePass={settings.includeXboxGamePass ?? false}
              storePriorityOrder={settings.storePriorityOrder ?? DEFAULT_STORE_PRIORITY_ORDER}
              splitOverrideCount={splitOverrideCount}
              resetNotice={resetNotice}
              clearingCache={clearingCache}
              cacheNotice={cacheNotice}
              onLibraryViewModeChange={(mode) => {
                void persistSettingsPatch({ libraryViewMode: mode });
              }}
              onLibraryHeroRotationModeChange={handleLibraryHeroRotationModeChange}
              onToggleHideDuplicates={(value) => {
                void persistSettingsPatch({ hideDuplicates: value });
              }}
              onToggleFuzzyMatching={(value) => {
                void persistSettingsPatch({ fuzzyDuplicateMatching: value });
              }}
              onToggleXboxGamePass={(value) => {
                void persistSettingsPatch({ includeXboxGamePass: value });
                onLibraryChanged();
              }}
              onMoveStorePriority={handleMoveStorePriority}
              onResetSplitOverrides={() => void handleResetSplitOverrides()}
              onRefreshMetadata={onRefreshMetadata}
              onClearMetadataCacheClick={
                onClearMetadataCache
                  ? () => void handleClearMetadataCacheAction()
                  : undefined
              }
            />
            <MetadataSettings
              steamGridConfigured={steamGridConfigured}
              onSteamGridConfiguredChange={setSteamGridConfigured}
              accountBusy={accountBusy}
              runAccountAction={runAccountAction}
              settings={settings}
              onSettingsSaved={onSettingsSaved}
            />
          </div>
        );

      case "accounts":
        return (
          <AccountsSettings
            settings={settings}
            oauthUrls={oauthUrls}
            accountBusy={accountBusy}
            accountError={accountError}
            syncProgress={accountSyncProgress}
            runAccountAction={runAccountAction}
            onSettingsSaved={onSettingsSaved}
            onLibraryChanged={onLibraryChanged}
          />
        );

      case "emulators":
        return (
          <EmulatorProfilesSettings
            settings={settings}
            platform={appInfo?.platform}
            onSettingsSaved={onSettingsSaved}
            onLibraryChanged={onLibraryChanged}
          />
        );

      case "paths":
        return (
          <div className="space-y-5">
            <ArchiveFoldersSettings
              settings={settings}
              onSettingsSaved={onSettingsSaved}
            />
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
              isDirty={isPathsDirty}
              savedToast={savedToast}
              onDiscard={handleDiscardPaths}
              onSubmit={(e) => void handleSavePaths(e)}
            />
          </div>
        );

      case "backups":
        return (
          <div className="space-y-5">
            <ApplicationBackupSettings />
            <ScheduledBackupSettings
              settings={settings}
              onSettingsSaved={onSettingsSaved}
            />
            <PeriodicVerificationSettings
              settings={settings}
              onSettingsSaved={onSettingsSaved}
            />
          </div>
        );

      case "about":
        return (
          <AboutSettings
            appInfo={appInfo}
            includeBetaUpdates={settings.includeBetaUpdates ?? false}
            onToggleIncludeBetaUpdates={(value) => {
              void persistSettingsPatch({ includeBetaUpdates: value });
            }}
          />
        );
    }
  }

  return (
    <div className="grid items-start gap-6 lg:grid-cols-[232px_minmax(0,1fr)] xl:grid-cols-[256px_minmax(0,1fr)]">
      {/* Left Sidebar: Search + Grouped Categories */}
      <aside className="space-y-4 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-3.5 lg:sticky lg:top-20">
        <div className="relative">
          <Search
            className="pointer-events-none absolute start-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-zinc-500"
            aria-hidden="true"
          />
          <input
            type="search"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder={t("views.settings.searchPlaceholder")}
            aria-label={t("views.settings.searchPlaceholder")}
            className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] py-2 pe-8 ps-8 text-xs text-white placeholder:text-zinc-500 focus:border-amber-500/60"
          />
          {searchQuery && (
            <button
              type="button"
              onClick={() => setSearchQuery("")}
              aria-label={t("views.settings.searchClear")}
              className="absolute end-2 top-1/2 -translate-y-1/2 rounded-sm p-0.5 text-zinc-400 hover:text-white"
            >
              <X className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          )}
        </div>

        <nav aria-label={t("views.settings.categoriesAriaLabel")} className="space-y-4">
          {SETTINGS_GROUPS.map((group) => {
            const items = SETTINGS_CATEGORIES.filter((c) => c.group === group.id);
            return (
              <div key={group.id} className="space-y-1">
                <p className="px-2 pb-1 font-mono text-[10px] font-bold uppercase tracking-wider text-zinc-500">
                  {t(group.labelKey)}
                </p>
                <div className="flex flex-wrap gap-1.5 lg:flex-col lg:gap-0.5">
                  {items.map((cat) => {
                    const Icon = cat.icon;
                    const active = !trimmedQuery && activeCategory === cat.id;
                    const showCount =
                      cat.id === "accounts" && linkedCount > 0
                        ? linkedCount
                        : cat.id === "emulators" && emulatorCount > 0
                          ? emulatorCount
                          : null;
                    const showBackupDot = cat.id === "backups" && backupsActive;

                    return (
                      <button
                        key={cat.id}
                        type="button"
                        aria-current={active ? "page" : undefined}
                        onClick={() => selectCategory(cat.id)}
                        className={`flex items-center justify-between gap-2 rounded-sm border px-2.5 py-2 text-start text-xs font-medium transition-colors lg:w-full lg:border-0 lg:border-s-2 ${
                          active
                            ? "border-amber-500/50 bg-[color:var(--surface-plate)] font-semibold text-white lg:border-amber-500"
                            : "border-white/10 text-zinc-400 hover:bg-[color:var(--surface-base)]/70 hover:text-zinc-100 lg:border-transparent"
                        }`}
                      >
                        <span className="flex min-w-0 items-center gap-2.5">
                          <Icon
                            className={`h-4 w-4 shrink-0 ${
                              active ? "text-amber-400" : "text-zinc-500"
                            }`}
                            aria-hidden="true"
                          />
                          <span className="truncate">{t(cat.labelKey)}</span>
                        </span>

                        {showCount !== null && (
                          <span className="shrink-0 rounded-full border border-white/10 bg-[color:var(--surface-base)] px-1.5 py-0.5 font-mono text-[10px] text-zinc-300">
                            {showCount}
                          </span>
                        )}
                        {showBackupDot && (
                          <span
                            aria-hidden="true"
                            className="h-2 w-2 shrink-0 rounded-full bg-emerald-400"
                          />
                        )}
                      </button>
                    );
                  })}
                </div>
              </div>
            );
          })}
        </nav>
      </aside>

      {/* Main Content Area */}
      <div className="@container min-w-0 w-full space-y-5">
        {trimmedQuery ? (
          <div className="space-y-4">
            <header className="flex flex-wrap items-center justify-between gap-2 border-b border-white/[0.08] pb-3">
              <div>
                <h2 className="text-lg font-bold tracking-tight text-white">
                  {t("views.settings.searchResultsTitle")}
                </h2>
                <p className="mt-0.5 text-xs text-zinc-400">
                  {t("views.settings.searchResultsCount", { count: searchResults.length })}
                </p>
              </div>
              <button
                type="button"
                onClick={() => setSearchQuery("")}
                className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-xs font-medium text-zinc-200 hover:border-amber-400 hover:text-white"
              >
                {t("views.settings.searchClear")}
              </button>
            </header>

            {searchResults.length === 0 ? (
              <div className="space-y-3 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-6 text-center">
                <p className="text-sm text-zinc-300">
                  {t("views.settings.searchEmpty", { query: searchQuery.trim() })}
                </p>
                <button
                  type="button"
                  onClick={() => setSearchQuery("")}
                  className="rounded-sm bg-amber-500 px-3.5 py-1.5 text-xs font-bold text-zinc-950 hover:bg-amber-400"
                >
                  {t("views.settings.searchClear")}
                </button>
              </div>
            ) : (
              <ul className="space-y-2.5">
                {searchResults.map((entry) => {
                  const categoryDef = SETTINGS_CATEGORIES.find((c) => c.id === entry.category);
                  const categoryLabel = categoryDef ? t(categoryDef.labelKey) : entry.category;
                  const CategoryIcon = categoryDef?.icon;
                  return (
                    <li key={entry.id}>
                      <button
                        type="button"
                        onClick={() => selectCategory(entry.category)}
                        className="flex w-full items-center justify-between gap-4 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-4 text-start transition-colors hover:border-amber-500/45 hover:bg-[color:var(--surface-plate)]"
                      >
                        <div className="min-w-0 space-y-1">
                          <div className="flex flex-wrap items-center gap-2">
                            <span className="text-sm font-semibold text-white">
                              {t(entry.titleKey)}
                            </span>
                            <span className="inline-flex items-center gap-1 rounded-sm border border-amber-500/30 bg-amber-500/10 px-1.5 py-0.5 font-mono text-[10px] text-amber-300">
                              {CategoryIcon && <CategoryIcon className="h-3 w-3" aria-hidden="true" />}
                              {categoryLabel}
                            </span>
                          </div>
                          <p className="text-xs leading-relaxed text-zinc-400">
                            {t(entry.descriptionKey)}
                          </p>
                        </div>
                        <span className="inline-flex shrink-0 items-center gap-1 text-xs font-semibold text-amber-400">
                          <span className="hidden @xl:inline">
                            {t("views.settings.searchOpenCategory", { category: categoryLabel })}
                          </span>
                          <ArrowRight className="h-4 w-4 rtl:rotate-180" aria-hidden="true" />
                        </span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}
          </div>
        ) : (
          <>
            <SettingsCategoryHeader
              icon={activeCategoryDef.icon}
              title={t(activeCategoryDef.labelKey)}
              description={t(activeCategoryDef.descriptionKey)}
            />
            {renderCategoryContent()}
          </>
        )}
      </div>
    </div>
  );
}
