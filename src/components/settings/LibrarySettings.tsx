import {
  ArrowDown,
  ArrowUp,
  Database,
  Layers,
  LayoutGrid,
  RefreshCw,
  RotateCcw,
  Trash2,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import {
  DEFAULT_STORE_PRIORITY_ORDER,
  type LibraryViewMode,
  type StoreKind,
} from "../../types/ipc";
import type { LibraryHeroRotationMode } from "../../utils/libraryHero";
import { StoreIcon } from "../StoreIcon";
import {
  SettingsControlRow,
  SettingsSectionCard,
  SettingsToggleRow,
} from "./SettingsPrimitives";

interface LibrarySettingsProps {
  libraryViewMode: LibraryViewMode;
  libraryHeroRotationMode: LibraryHeroRotationMode;
  hideDuplicates: boolean;
  fuzzyDuplicateMatching: boolean;
  includeXboxGamePass: boolean;
  storePriorityOrder: StoreKind[];
  splitOverrideCount: number;
  resetNotice: string | null;
  clearingCache?: boolean;
  cacheNotice?: string | null;
  onLibraryViewModeChange: (mode: LibraryViewMode) => void;
  onLibraryHeroRotationModeChange: (mode: LibraryHeroRotationMode) => void;
  onToggleHideDuplicates: (value: boolean) => void;
  onToggleFuzzyMatching: (value: boolean) => void;
  onToggleXboxGamePass: (value: boolean) => void;
  onMoveStorePriority: (store: StoreKind, direction: -1 | 1) => void;
  onResetSplitOverrides: () => void;
  onRefreshMetadata?: () => void;
  onClearMetadataCacheClick?: () => void;
}

export function LibrarySettings({
  libraryViewMode,
  libraryHeroRotationMode,
  hideDuplicates,
  fuzzyDuplicateMatching,
  includeXboxGamePass,
  storePriorityOrder,
  splitOverrideCount,
  resetNotice,
  clearingCache = false,
  cacheNotice,
  onLibraryViewModeChange,
  onLibraryHeroRotationModeChange,
  onToggleHideDuplicates,
  onToggleFuzzyMatching,
  onToggleXboxGamePass,
  onMoveStorePriority,
  onResetSplitOverrides,
  onRefreshMetadata,
  onClearMetadataCacheClick,
}: LibrarySettingsProps) {
  const { t } = useTranslation();

  const orderedStores: StoreKind[] = [
    ...storePriorityOrder,
    ...DEFAULT_STORE_PRIORITY_ORDER.filter((s) => !storePriorityOrder.includes(s)),
  ];

  return (
    <div className="space-y-5">
      <SettingsSectionCard
        icon={LayoutGrid}
        title={t("views.settings.libraryDisplaySection")}
        description={t("views.settings.libraryDisplayHint")}
      >
        <SettingsControlRow label={t("views.library.viewModes.label")}>
          <div role="radiogroup" aria-label={t("views.library.viewModes.label")} className="flex gap-1.5">
            {(["grid", "card", "list"] as const).map((mode) => (
              <button
                key={mode}
                type="button"
                role="radio"
                aria-checked={libraryViewMode === mode}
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
        </SettingsControlRow>

        <SettingsControlRow
          label={t("views.settings.libraryHeroSection")}
          hint={t("views.settings.libraryHeroHint")}
        >
          <select
            aria-label={t("views.settings.libraryHeroModeLabel")}
            value={libraryHeroRotationMode}
            onChange={(e) => {
              const mode = e.target.value;
              if (mode === "random" || mode === "sequential") {
                onLibraryHeroRotationModeChange(mode);
              }
            }}
            className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-xs text-zinc-200"
          >
            <option value="random">{t("views.settings.libraryHeroRandom")}</option>
            <option value="sequential">{t("views.settings.libraryHeroSequential")}</option>
          </select>
        </SettingsControlRow>
      </SettingsSectionCard>

      <SettingsSectionCard
        icon={Layers}
        title={t("views.settings.dedupSection")}
        description={t("views.settings.dedupHint")}
      >
        <SettingsToggleRow
          label={t("views.settings.hideDuplicatesLabel")}
          hint={t("views.settings.hideDuplicatesHint")}
          checked={hideDuplicates}
          onChange={onToggleHideDuplicates}
        />

        <SettingsToggleRow
          label={t("views.settings.fuzzyMatchingLabel")}
          hint={t("views.settings.fuzzyMatchingHint")}
          checked={fuzzyDuplicateMatching}
          disabled={!hideDuplicates}
          onChange={onToggleFuzzyMatching}
        />

        <div className="space-y-2 rounded-sm border border-white/[0.06] bg-[color:var(--surface-base)] p-3.5">
          <div>
            <p className="text-sm font-medium text-white">
              {t("views.settings.storePriorityLabel")}
            </p>
            <p className="text-xs text-zinc-400">
              {t("views.settings.storePriorityHint")}
            </p>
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

        <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
          <p className="text-xs text-zinc-400">
            {resetNotice ?? t("views.settings.splitOverridesCount", { count: splitOverrideCount })}
          </p>
          <button
            type="button"
            onClick={onResetSplitOverrides}
            className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-xs font-medium text-zinc-200 hover:border-amber-400 hover:text-white"
          >
            <RotateCcw className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
            {t("views.settings.resetSplitOverridesButton")}
          </button>
        </div>
      </SettingsSectionCard>

      <SettingsSectionCard
        icon={Database}
        title={t("views.settings.catalogMetadataSection")}
        description={t("views.settings.catalogMetadataHint")}
      >
        <SettingsToggleRow
          label={t("views.settings.includeXboxGamePassLabel")}
          hint={t("views.settings.includeXboxGamePassHint")}
          checked={includeXboxGamePass}
          onChange={onToggleXboxGamePass}
        />

        {(onRefreshMetadata || onClearMetadataCacheClick) && (
          <div className="flex flex-wrap items-center gap-2 pt-1">
            {onRefreshMetadata && (
              <button
                type="button"
                onClick={onRefreshMetadata}
                className="inline-flex items-center gap-1.5 rounded-sm border border-emerald-500/40 bg-emerald-500/10 px-3 py-2 text-xs font-semibold text-emerald-300 hover:bg-emerald-500/20"
              >
                <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
                {t("views.settings.accounts.refreshMetadataButton")}
              </button>
            )}
            {onClearMetadataCacheClick && (
              <button
                type="button"
                disabled={clearingCache}
                onClick={onClearMetadataCacheClick}
                className="inline-flex items-center gap-1.5 rounded-sm border border-amber-500/40 bg-amber-500/10 px-3 py-2 text-xs font-semibold text-amber-300 hover:bg-amber-500/20 disabled:opacity-50"
              >
                <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                {clearingCache
                  ? t("views.settings.accounts.clearingCacheLabel")
                  : t("views.settings.accounts.clearCacheButton")}
              </button>
            )}
          </div>
        )}

        {cacheNotice && (
          <p
            role="status"
            className="rounded-sm border border-emerald-500/35 bg-emerald-500/10 px-3 py-2 text-xs text-emerald-200"
          >
            {cacheNotice}
          </p>
        )}
      </SettingsSectionCard>
    </div>
  );
}
