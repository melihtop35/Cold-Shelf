import { ArrowDown, ArrowUp, RotateCcw } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { SupportedLanguage } from "../../i18n";
import {
  DEFAULT_STORE_PRIORITY_ORDER,
  type LibraryViewMode,
  type StoreKind,
  type UiMode,
} from "../../types/ipc";
import type { LibraryHeroRotationMode } from "../../utils/libraryHero";
import { LanguageSwitcher } from "../LanguageSwitcher";
import { StoreIcon } from "../StoreIcon";

interface GeneralSettingsProps {
  hideDuplicates: boolean;
  fuzzyDuplicateMatching: boolean;
  includeXboxGamePass?: boolean;
  runInBackground?: boolean;
  localPlaytimeTracking?: boolean;
  localActivityError?: string | null;
  storePriorityOrder: StoreKind[];
  libraryHeroRotationMode: LibraryHeroRotationMode;
  uiMode?: UiMode;
  consoleFullscreen?: boolean;
  libraryViewMode?: LibraryViewMode;
  splitOverrideCount: number;
  resetNotice: string | null;
  onToggleHideDuplicates: (value: boolean) => void;
  onToggleFuzzyMatching: (value: boolean) => void;
  onToggleXboxGamePass?: (value: boolean) => void;
  onToggleRunInBackground?: (value: boolean) => void;
  onToggleLocalPlaytime?: (value: boolean) => void;
  onUiModeChange?: (mode: UiMode) => void;
  onToggleConsoleFullscreen?: (value: boolean) => void;
  onLibraryViewModeChange?: (mode: LibraryViewMode) => void;
  onLanguageChange?: (language: SupportedLanguage) => void;
  onLibraryHeroRotationModeChange: (mode: LibraryHeroRotationMode) => void;
  onMoveStorePriority: (store: StoreKind, direction: -1 | 1) => void;
  onResetSplitOverrides: () => void;
}

export function GeneralSettings({
  hideDuplicates,
  fuzzyDuplicateMatching,
  includeXboxGamePass = false,
  runInBackground = true,
  localPlaytimeTracking = true,
  localActivityError,
  storePriorityOrder,
  libraryHeroRotationMode,
  uiMode = "desktop",
  consoleFullscreen = false,
  libraryViewMode = "grid",
  splitOverrideCount,
  resetNotice,
  onToggleHideDuplicates,
  onToggleFuzzyMatching,
  onToggleXboxGamePass = () => {},
  onToggleRunInBackground = () => {},
  onToggleLocalPlaytime,
  onUiModeChange,
  onToggleConsoleFullscreen,
  onLibraryViewModeChange,
  onLanguageChange,
  onLibraryHeroRotationModeChange,
  onMoveStorePriority,
  onResetSplitOverrides,
}: GeneralSettingsProps) {
  const { t } = useTranslation();

  const orderedStores: StoreKind[] = [
    ...storePriorityOrder,
    ...DEFAULT_STORE_PRIORITY_ORDER.filter((s) => !storePriorityOrder.includes(s)),
  ];

  return (
    <div className="space-y-6">
      <section className="rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5">
        <h2 className="text-base font-semibold text-white">
          {t("views.settings.languageSection")}
        </h2>
        <p className="mt-1 text-sm text-zinc-400">{t("views.settings.languageHint")}</p>
        <div className="mt-4">
          <LanguageSwitcher onLanguageChange={onLanguageChange} />
        </div>
      </section>

      <section className="space-y-4 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5">
        {onToggleLocalPlaytime && <label className="flex items-start justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] p-3">
          <div><span className="block text-sm font-medium text-white">{t("localActivity.setting")}</span>
            <span className="text-xs text-zinc-400">{t("localActivity.hint")}</span>
            {localActivityError && <span role="alert" className="block text-xs text-amber-300">{localActivityError}</span>}</div>
          <input type="checkbox" role="switch" checked={localPlaytimeTracking}
            aria-label={t("localActivity.setting")} onChange={(e) => onToggleLocalPlaytime(e.target.checked)}
            className="mt-1 h-4 w-4 accent-amber-500" />
        </label>}
        <div>
          <h2 className="text-base font-semibold text-white">
            {t("views.settings.libraryHeroSection")}
          </h2>
          <p className="mt-1 text-xs text-zinc-400">
            {t("views.settings.libraryHeroHint")}
          </p>
        </div>
        <label className="flex items-center justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] p-3">
          <span className="text-sm font-medium text-white">
            {t("views.settings.libraryHeroModeLabel")}
          </span>
          <select
            aria-label={t("views.settings.libraryHeroModeLabel")}
            value={libraryHeroRotationMode}
            onChange={(e) => {
              const mode = e.target.value;
              if (mode === "random" || mode === "sequential") {
                onLibraryHeroRotationModeChange(mode);
              }
            }}
            className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-2 text-sm text-zinc-200"
          >
            <option value="random">{t("views.settings.libraryHeroRandom")}</option>
            <option value="sequential">{t("views.settings.libraryHeroSequential")}</option>
          </select>
        </label>

        {onLibraryViewModeChange && (
          <div className="flex flex-wrap items-center justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] p-3">
            <span className="text-sm font-medium text-white">
              {t("views.library.viewModes.label")}
            </span>
            <div className="flex gap-1.5">
              {(["grid", "card", "list"] as const).map((mode) => (
                <button
                  key={mode}
                  type="button"
                  onClick={() => onLibraryViewModeChange(mode)}
                  className={`rounded-sm px-3 py-1.5 text-xs font-semibold transition-colors ${
                    libraryViewMode === mode
                      ? "bg-amber-500 text-zinc-950"
                      : "border border-white/10 bg-[color:var(--surface-plate)] text-zinc-300 hover:text-white"
                  }`}
                >
                  {t(`views.library.viewModes.${mode}`)}
                </button>
              ))}
            </div>
          </div>
        )}

        {onUiModeChange && (
          <div className="flex flex-wrap items-center justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] p-3">
            <div>
              <span className="block text-sm font-medium text-white">
                {t("settingsExperience.uiModeLabel")}
              </span>
              <span className="text-xs text-zinc-400">
                {t("settingsExperience.uiModeHint")}
              </span>
            </div>
            <div className="flex gap-1.5">
              {(["desktop", "console"] as const).map((mode) => (
                <button
                  key={mode}
                  type="button"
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
          </div>
        )}

        {onToggleConsoleFullscreen && (
          <label className="flex items-start justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] p-3">
            <div>
              <span className="block text-sm font-medium text-white">
                {t("console.settings.fullscreenLabel")}
              </span>
              <span className="text-xs text-zinc-400">
                {t("console.settings.fullscreenHint")}
              </span>
            </div>
            <input
              type="checkbox"
              role="switch"
              aria-label={t("console.settings.fullscreenLabel")}
              checked={consoleFullscreen}
              onChange={(e) => onToggleConsoleFullscreen(e.target.checked)}
              className="mt-1 h-4 w-4 accent-amber-500"
            />
          </label>
        )}
      </section>

      <section className="space-y-4 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5">
        <div>
          <h2 className="text-base font-semibold text-white">
            {t("views.settings.dedupSection")}
          </h2>
          <p className="mt-1 text-xs text-zinc-400">{t("views.settings.dedupHint")}</p>
        </div>

        <label className="flex items-start justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] p-3">
          <div>
            <span className="block text-sm font-medium text-white">
              {t("views.settings.hideDuplicatesLabel")}
            </span>
            <span className="text-xs text-zinc-400">
              {t("views.settings.hideDuplicatesHint")}
            </span>
          </div>
          <input
            type="checkbox"
            role="switch"
            aria-label={t("views.settings.hideDuplicatesLabel")}
            checked={hideDuplicates}
            onChange={(e) => onToggleHideDuplicates(e.target.checked)}
            className="mt-1 h-4 w-4 accent-amber-500"
          />
        </label>

        <label className="flex items-start justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] p-3">
          <div>
            <span className="block text-sm font-medium text-white">
              {t("views.settings.fuzzyMatchingLabel")}
            </span>
            <span className="text-xs text-zinc-400">
              {t("views.settings.fuzzyMatchingHint")}
            </span>
          </div>
          <input
            type="checkbox"
            role="switch"
            aria-label={t("views.settings.fuzzyMatchingLabel")}
            checked={fuzzyDuplicateMatching}
            disabled={!hideDuplicates}
            onChange={(e) => onToggleFuzzyMatching(e.target.checked)}
            className="mt-1 h-4 w-4 accent-amber-500 disabled:opacity-40"
          />
        </label>

        <div className="space-y-2 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] p-3">
          <div>
            <span className="block text-sm font-medium text-white">
              {t("views.settings.storePriorityLabel")}
            </span>
            <span className="text-xs text-zinc-400">
              {t("views.settings.storePriorityHint")}
            </span>
          </div>
          <ul className="space-y-1.5 pt-1">
            {orderedStores.map((store, idx) => (
              <li
                key={store}
                className="flex items-center justify-between rounded-sm border border-white/[0.06] bg-[color:var(--surface-panel)] px-2.5 py-1.5 text-xs"
              >
                <div className="flex items-center gap-2 text-zinc-200">
                  <span className="w-4 font-mono text-[10px] text-zinc-500">{idx + 1}.</span>
                  <StoreIcon store={store} size={14} className="text-amber-300" />
                  <span>{t(`stores.${store}`)}</span>
                </div>
                <div className="flex items-center gap-1">
                  <button
                    type="button"
                    disabled={idx === 0}
                    onClick={() => onMoveStorePriority(store, -1)}
                    aria-label={`${t("views.settings.moveUp")}: ${t(`stores.${store}`)}`}
                    className="rounded-sm border border-white/10 p-1 text-zinc-300 hover:border-amber-400 hover:text-white disabled:opacity-30"
                  >
                    <ArrowUp className="h-3 w-3" aria-hidden="true" />
                  </button>
                  <button
                    type="button"
                    disabled={idx === orderedStores.length - 1}
                    onClick={() => onMoveStorePriority(store, 1)}
                    aria-label={`${t("views.settings.moveDown")}: ${t(`stores.${store}`)}`}
                    className="rounded-sm border border-white/10 p-1 text-zinc-300 hover:border-amber-400 hover:text-white disabled:opacity-30"
                  >
                    <ArrowDown className="h-3 w-3" aria-hidden="true" />
                  </button>
                </div>
              </li>
            ))}
          </ul>
        </div>

        <label className="flex items-start justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] p-3">
          <div>
            <span className="block text-sm font-medium text-white">
              {t("views.settings.includeXboxGamePassLabel")}
            </span>
            <span className="text-xs text-zinc-400">
              {t("views.settings.includeXboxGamePassHint")}
            </span>
          </div>
          <input
            type="checkbox"
            role="switch"
            aria-label={t("views.settings.includeXboxGamePassLabel")}
            checked={includeXboxGamePass}
            onChange={(e) => onToggleXboxGamePass(e.target.checked)}
            className="mt-1 h-4 w-4 accent-amber-500"
          />
        </label>

        <label className="flex items-start justify-between gap-4 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] p-3">
          <div>
            <span className="block text-sm font-medium text-white">
              {t("views.settings.runInBackgroundLabel")}
            </span>
            <span className="text-xs text-zinc-400">
              {t("views.settings.runInBackgroundHint")}
            </span>
          </div>
          <input
            type="checkbox"
            role="switch"
            aria-label={t("views.settings.runInBackgroundLabel")}
            checked={runInBackground}
            onChange={(e) => onToggleRunInBackground(e.target.checked)}
            className="mt-1 h-4 w-4 accent-amber-500"
          />
        </label>

        <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
          <div className="text-xs text-zinc-400">
            {resetNotice ?? t("views.settings.splitOverridesCount", { count: splitOverrideCount })}
          </div>
          <button
            type="button"
            onClick={onResetSplitOverrides}
            className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-xs font-medium text-zinc-200 hover:border-amber-400 hover:text-white"
          >
            <RotateCcw className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
            {t("views.settings.resetSplitOverridesButton")}
          </button>
        </div>
      </section>

    </div>
  );
}
