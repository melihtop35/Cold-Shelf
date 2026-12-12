import {
  Archive,
  Ban,
  ChevronDown,
  ChevronUp,
  Disc,
  FolderOpen,
  HardDrive,
  Lock,
  Pencil,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  XCircle,
} from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  formatBytes,
  type BestFitRecommendation,
  type BundleScenario,
  type GameEntry,
  type MediaPreset,
  type StagedExtraItemDto,
  type StorageDeviceDto,
  type TaskProgressPayload,
  type VaultBundlePlan,
} from "../../types/ipc";
import { formatTaskProgressText, MiniProgressBar } from "../MiniProgressBar";
import {
  localizeBestFitFallback,
  localizeEligibilityReason,
  localizeMediaRecommendationLabel,
} from "../../utils/i18nFormat";
import {
  computeParityShards,
  effectiveParityPct,
  estimateParityBytes,
  isTightCapacityMargin,
  maxFittingParityPct,
  PARITY_SLIDER_STOPS,
  parityPctToStopIndex,
  stopIndexToParityPct,
  type EffectiveArchiveSizing,
  type MediaFeasibilityTier,
  type SmartParityReason,
} from "./archiveSizing";
import { ExtrasSelector } from "./ExtrasSelector";
import { joinArchiveSubdir, OPTICAL_PRESET_ORDER } from "./types";
import { CompanionBundleSuggestions } from "./VaultPlannerPanel";

interface DriveAndIsoSelectorProps {
  games: GameEntry[];
  selectedGame: GameEntry | null;
  onSelectGame: (game: GameEntry | null) => void;
  advising: boolean;
  advisingProgress: TaskProgressPayload | null;
  onRunAdvisor: () => void;
  bestFit: BestFitRecommendation | null;
  effectiveSizing: EffectiveArchiveSizing | null;
  emitIso: boolean;
  onChangeOutputMode: (isIso: boolean) => void;
  preset: MediaPreset;
  setPreset: (value: MediaPreset) => void;
  customMb: number;
  setCustomMb: (value: number) => void;
  outputDir: string;
  selectedFolder: StorageDeviceDto | null;
  setOutputDir: (value: string) => void;
  onSelectDriveTarget?: (mountPath: string) => void;
  onBrowseOutputDir: () => Promise<void>;
  enableParity: boolean;
  onToggleParity: (enabled: boolean) => void;
  parityPct: number;
  setParityPct: (value: number) => void;
  parityAutoReason: SmartParityReason | null;
  stagedExtras: StagedExtraItemDto[];
  extraNotes: Record<string, string>;
  onChangeExtraNote: (path: string, note: string) => void;
  onAddExtras: (items: StagedExtraItemDto[]) => void;
  onRemoveExtra: (path: string) => void;
  onClearExtras: () => void;
  showAdvancedOptical: boolean;
  setShowAdvancedOptical: (value: boolean) => void;
  companionScenarios: BundleScenario[];
  companionPlan: VaultBundlePlan | null;
  planningCompanion: boolean;
  companionProgress: TaskProgressPayload | null;
  onApplyScenario: (scenario: BundleScenario, targetMount?: string) => void;
  activeJobId: string | null;
  cancelling?: boolean;
  refreshingDrives?: boolean;
  onRefreshDrives?: () => void;
  onStartSingle: (e: React.FormEvent) => void;
  onCancelJob: (jobId: string) => void;
}

function tierCardClasses(tier: MediaFeasibilityTier, isSelected: boolean): string {
  const ring = isSelected ? "ring-2 ring-amber-400/80" : "";
  switch (tier) {
    case "optimal":
      return `border-emerald-400/70 bg-emerald-500/15 text-emerald-100 hover:bg-emerald-500/25 ${ring}`;
    case "ideal":
      return `border-teal-500/50 bg-teal-500/10 text-teal-100 hover:bg-teal-500/20 ${ring}`;
    case "acceptable":
      return `border-lime-500/40 bg-lime-500/10 text-lime-100 hover:bg-lime-500/20 ${ring}`;
    case "caution":
      return `border-amber-500/50 bg-amber-500/10 text-amber-100 hover:bg-amber-500/20 ${ring}`;
    case "impractical":
      return "border-rose-500/30 bg-rose-950/30 text-rose-300/75 opacity-75 cursor-not-allowed";
  }
}

function tierBadgeClasses(tier: MediaFeasibilityTier): string {
  switch (tier) {
    case "optimal":
      return "bg-emerald-500 text-zinc-950";
    case "ideal":
      return "border border-teal-400/40 bg-teal-500/20 text-teal-200";
    case "acceptable":
      return "border border-lime-400/35 bg-lime-500/20 text-lime-200";
    case "caution":
      return "border border-amber-400/40 bg-amber-500/20 text-amber-200";
    case "impractical":
      return "border border-rose-500/35 bg-rose-500/20 text-rose-300";
  }
}

export function DriveAndIsoSelector({
  games,
  selectedGame,
  onSelectGame,
  advising,
  advisingProgress,
  onRunAdvisor,
  bestFit,
  effectiveSizing,
  emitIso,
  onChangeOutputMode,
  preset,
  setPreset,
  customMb,
  setCustomMb,
  outputDir,
  selectedFolder,
  setOutputDir,
  onSelectDriveTarget,
  onBrowseOutputDir,
  enableParity,
  onToggleParity,
  parityPct,
  setParityPct,
  parityAutoReason,
  stagedExtras,
  extraNotes,
  onChangeExtraNote,
  onAddExtras,
  onRemoveExtra,
  onClearExtras,
  showAdvancedOptical,
  setShowAdvancedOptical,
  companionScenarios,
  companionPlan,
  planningCompanion,
  companionProgress,
  onApplyScenario,
  activeJobId,
  cancelling = false,
  refreshingDrives = false,
  onRefreshDrives,
  onStartSingle,
  onCancelJob,
}: DriveAndIsoSelectorProps) {
  const { t } = useTranslation();
  const [editingOutputDir, setEditingOutputDir] = useState(false);

  const displayCandidates = effectiveSizing?.candidates ?? bestFit?.candidates ?? [];
  const displayTotalBytes =
    effectiveSizing?.totalEstimatedBytes ?? bestFit?.advisor.estimatedCompressedBytes ?? 0;
  const displayRequiredMarginBytes =
    effectiveSizing?.requiredBytesWithMargin ?? bestFit?.requiredBytesWithMargin ?? 0;
  const displayEffectiveRatio =
    effectiveSizing?.effectiveRatio ?? bestFit?.advisor.estimatedRatio ?? 1;
  const displayRecMount = effectiveSizing
    ? effectiveSizing.recommendedMountPath
    : (bestFit?.recommendedMountPath ?? null);
  const displayRecLabel = effectiveSizing
    ? effectiveSizing.recommendedLabel
    : (bestFit?.recommendedLabel ?? null);

  const normalizedOut = outputDir.trim().toLowerCase();
  const selectedDriveCandidate = normalizedOut
    ? displayCandidates.find((c) => {
        const m = c.volume.mountPath.toLowerCase();
        return normalizedOut.startsWith(m);
      })
    : undefined;
  const selectedFreeBytes = selectedFolder?.freeBytes ??
    (selectedDriveCandidate?.volume.eligibility === "eligible_removable"
      ? selectedDriveCandidate.volume.freeBytes : null);
  const isDriveInsufficient = !emitIso && selectedFreeBytes !== null &&
    displayRequiredMarginBytes > 0 && selectedFreeBytes < displayRequiredMarginBytes;
  const selectedDriveOverflow = enableParity && isDriveInsufficient;
  const driveDeficitBytes =
    isDriveInsufficient && selectedFreeBytes !== null
      ? Math.max(1, displayRequiredMarginBytes - selectedFreeBytes)
      : 0;
  const selectedRemaining = selectedFreeBytes === null ? null : selectedFreeBytes - displayRequiredMarginBytes;
  const isDriveTightMargin =
    !emitIso &&
    selectedFreeBytes !== null &&
    selectedRemaining !== null && selectedRemaining >= 0 &&
    isTightCapacityMargin(
      selectedFreeBytes,
      displayRequiredMarginBytes,
      displayTotalBytes,
    );
  const safeMaxParityPct =
    !emitIso && selectedFreeBytes !== null && bestFit
      ? maxFittingParityPct(
          bestFit.advisor.estimatedCompressedBytes,
          effectiveSizing?.extrasBytes ?? 0,
          selectedFreeBytes,
        )
      : null;

  const estimatedParityOverheadBytes =
    effectiveSizing && effectiveSizing.parityBytes > 0
      ? effectiveSizing.parityBytes
      : bestFit
        ? estimateParityBytes(bestFit.advisor.estimatedCompressedBytes, parityPct)
        : 0;

  return (
    <>
      {!selectedGame ? (
        <section className="space-y-3 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5">
          <p className="text-sm text-zinc-300">{t("views.archive.selectGamePrompt")}</p>
          <div className="flex flex-wrap gap-2">
            {games.map((g) => (
              <button
                key={`${g.store}-${g.storeAppId}`}
                type="button"
                onClick={() => onSelectGame(g)}
                className="rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-3 py-2 text-xs font-medium text-zinc-200 hover:border-amber-500"
              >
                {g.title} ({formatBytes(g.sizeBytes)})
              </button>
            ))}
          </div>
        </section>
      ) : (
        <section className="space-y-3 rounded-md border border-amber-500/35 bg-amber-500/10 p-4">
          <div className="flex flex-wrap items-center justify-between gap-4">
            <div className="min-w-0">
              <p className="font-mono text-xs font-bold uppercase tracking-wider text-amber-400">
                {t("views.archive.selectedGame")}
              </p>
              <h2 className="text-base font-bold text-white">{selectedGame.title}</h2>
              <p className="truncate font-mono text-xs text-zinc-300">
                {t(`stores.${selectedGame.store}`)} · {formatBytes(selectedGame.sizeBytes)} ·{" "}
                {selectedGame.installPath}
              </p>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={() => onSelectGame(null)}
                className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-3 py-2 text-xs font-medium text-zinc-200 hover:border-amber-400"
              >
                <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
                {t("views.archive.changeGameButton")}
              </button>
              <button
                type="button"
                disabled={advising}
                onClick={onRunAdvisor}
                className="inline-flex items-center gap-2 rounded-sm bg-amber-500 px-4 py-2 text-xs font-bold text-zinc-950 disabled:opacity-60"
              >
                <Sparkles className="h-3.5 w-3.5" aria-hidden="true" />
                {t("views.archive.analyzeButton")}
              </button>
            </div>
          </div>

          {games.length > 1 && (
            <label className="flex flex-wrap items-center gap-2 text-xs text-zinc-300">
              <span>{t("views.archive.switchGameLabel")}:</span>
              <select
                value={`${selectedGame.store}:${selectedGame.storeAppId}`}
                onChange={(e) => {
                  const found = games.find(
                    (g) => `${g.store}:${g.storeAppId}` === e.target.value,
                  );
                  if (found) onSelectGame(found);
                }}
                className="rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-2.5 py-1 text-xs text-white"
              >
                {games.map((g) => (
                  <option
                    key={`${g.store}:${g.storeAppId}`}
                    value={`${g.store}:${g.storeAppId}`}
                  >
                    {g.title} ({formatBytes(g.sizeBytes)})
                  </option>
                ))}
              </select>
            </label>
          )}
        </section>
      )}

      {advising && (
        <div className="rounded-md border border-amber-500/30 bg-[color:var(--surface-panel)] p-3.5">
          <MiniProgressBar
            {...formatTaskProgressText(
              t,
              advisingProgress,
              t("progress.actions.advisingMedia"),
            )}
          />
        </div>
      )}

      {bestFit && (
        <section className="space-y-4 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="text-sm font-semibold text-white">
              {t("views.archive.advisorTitle")}
            </h3>
            <span className="font-mono text-xs text-zinc-400">
              {t("views.archive.fileCount", { count: bestFit.advisor.fileCount })} ·{" "}
              {t("views.archive.requiredMargin", {
                bytes: formatBytes(displayRequiredMarginBytes),
              })}
            </span>
          </div>

          <div className="grid gap-3 font-mono sm:grid-cols-2">
            <div className="rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3">
              <p className="text-xs text-zinc-400">{t("views.archive.originalSize")}</p>
              <p className="text-base font-bold text-white">
                {formatBytes(bestFit.advisor.originalBytes)}
              </p>
            </div>
            <div className="rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3">
              <p className="text-xs text-zinc-400">
                {t("views.archive.estimatedSize", {
                  ratio: (displayEffectiveRatio * 100).toFixed(1),
                })}
              </p>
              <p className="text-base font-bold text-emerald-400" data-testid="estimated-total-size">
                {formatBytes(displayTotalBytes)}
              </p>
              {effectiveSizing &&
                (effectiveSizing.extrasBytes > 0 || effectiveSizing.parityBytes > 0) && (
                  <p className="mt-1 text-[11px] text-zinc-400">
                    {t("views.archive.estimatedBreakdown", {
                      game: formatBytes(effectiveSizing.baseCompressedBytes),
                      extras: formatBytes(effectiveSizing.extrasBytes),
                      parity: formatBytes(effectiveSizing.parityBytes),
                    })}
                  </p>
                )}
            </div>
          </div>

          {bestFit.advisor.isMostlyIncompressible && (
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-amber-500/40 bg-amber-500/10 p-3 text-xs text-amber-200">
              <span>{t("views.archive.incompressibleHint")}</span>
            </div>
          )}

          {displayRecMount && displayRecLabel ? (
            <div className="flex items-center gap-2 rounded-sm border border-emerald-500/40 bg-emerald-500/10 p-3 text-xs font-medium text-emerald-200">
              <Sparkles className="h-4 w-4 shrink-0 text-emerald-400" aria-hidden="true" />
              <span>
                {t("views.archive.recommendedBanner", {
                  label: displayRecLabel,
                  mount: displayRecMount,
                })}
              </span>
            </div>
          ) : (
            <div className="rounded-sm border border-amber-500/40 bg-amber-500/10 p-3 text-xs text-amber-200">
              {localizeBestFitFallback(t, {
                candidates: displayCandidates,
                fallbackReason: bestFit.fallbackReason ?? "fallback",
              })}
            </div>
          )}

          {!emitIso && planningCompanion && !companionScenarios.length && (
            <div className="rounded-sm border border-amber-500/30 bg-amber-500/5 p-3">
              <MiniProgressBar
                {...formatTaskProgressText(
                  t,
                  companionProgress,
                  t("progress.actions.planningBundles"),
                )}
                size="xs"
              />
            </div>
          )}

          {!emitIso && companionScenarios.length > 0 && companionPlan && (
            <CompanionBundleSuggestions
              companionScenarios={companionScenarios}
              companionPlan={companionPlan}
              enableParity={enableParity}
              parityPct={parityPct}
              onApplyScenario={onApplyScenario}
            />
          )}

          <div className="space-y-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <p className="text-xs font-medium text-zinc-300">
                {t("views.archive.connectedDrivesTitle")}
              </p>
              {onRefreshDrives && (
                <button
                  type="button"
                  disabled={refreshingDrives || Boolean(activeJobId)}
                  onClick={onRefreshDrives}
                  className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2.5 py-1 text-xs font-medium text-zinc-200 hover:border-amber-400 hover:text-white disabled:cursor-not-allowed disabled:opacity-50"
                >
                  <RefreshCw
                    className={`h-3.5 w-3.5 ${refreshingDrives ? "animate-spin" : ""}`}
                    aria-hidden="true"
                  />
                  {t("views.archive.refreshDrivesButton")}
                </button>
              )}
            </div>
            <div className="grid gap-2 sm:grid-cols-2">
              {displayCandidates.map((cand) => {
                const eligible = cand.volume.eligibility === "eligible_removable";
                return (
                  <div
                    key={cand.volume.mountPath}
                    className={`flex items-center justify-between gap-2 rounded-sm border p-3 text-xs ${
                      cand.isRecommendedBestFit
                        ? "border-emerald-500 bg-emerald-500/10"
                        : eligible
                          ? "border-white/15 bg-[color:var(--surface-base)]"
                          : "border-white/[0.06] bg-[color:var(--surface-base)]/50 opacity-65"
                    }`}
                  >
                    <div className="min-w-0 space-y-0.5">
                      <div className="flex items-center gap-1.5">
                        {eligible ? (
                          <HardDrive
                            className="h-3.5 w-3.5 text-emerald-400"
                            aria-hidden="true"
                          />
                        ) : (
                          <Lock className="h-3.5 w-3.5 text-zinc-500" aria-hidden="true" />
                        )}
                        <span className="truncate font-semibold text-white">
                          {cand.volume.mountPath} ({cand.volume.label})
                        </span>
                        {cand.isRecommendedBestFit && (
                          <span className="rounded-sm bg-emerald-500 px-1.5 py-0.5 font-mono text-[10px] font-bold text-zinc-950">
                            {t("views.archive.recommendedBadge")}
                          </span>
                        )}
                      </div>
                      <p className="truncate font-mono text-[11px] text-zinc-400">
                        {eligible
                          ? cand.fitsSingleMedium && cand.remainingAfterArchiveBytes !== null
                            ? t("views.archive.fitsDrive", {
                                remaining: formatBytes(cand.remainingAfterArchiveBytes),
                              })
                            : t("views.archive.tooSmallDrive")
                          : cand.volume.eligibility === "blocked_internal_fixed"
                            ? t("views.archive.lockedDriveReason")
                            : localizeEligibilityReason(t, cand.volume)}
                      </p>
                    </div>
                    {eligible && selectedGame && (
                      <button
                        type="button"
                        onClick={() => {
                          onChangeOutputMode(false);
                          if (onSelectDriveTarget) {
                            onSelectDriveTarget(cand.volume.mountPath);
                          } else {
                            setOutputDir(
                              joinArchiveSubdir(cand.volume.mountPath, selectedGame.title, selectedGame.store),
                            );
                          }
                        }}
                        className="shrink-0 rounded-sm border border-amber-500/40 bg-amber-500/15 px-2.5 py-1 text-[11px] font-semibold text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
                      >
                        {t("views.archive.selectDriveButton")}
                      </button>
                    )}
                  </div>
                );
              })}
            </div>
          </div>

          {effectiveSizing && effectiveSizing.recommendations.length > 0 && (
            <div className="space-y-2">
              <div>
                <p className="text-xs font-medium text-zinc-200">
                  {t("views.archive.advisorSizesTitle")}
                </p>
                <p className="text-[11px] text-zinc-400">
                  {t("views.archive.advisorSizesSubtitle")}
                </p>
              </div>
              <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
                {effectiveSizing.recommendations.map((rec, idx) => {
                  const isSelected =
                    (!rec.isOptical && !emitIso) ||
                    (rec.isOptical && emitIso && preset === rec.preset);
                  const hint = t(`views.archive.tierHints.${rec.tier}`, {
                    count: rec.unitsRequired,
                  });
                  return (
                    <button
                      key={`${rec.preset}-${idx}`}
                      type="button"
                      disabled={rec.disabled}
                      aria-disabled={rec.disabled}
                      title={hint}
                      onClick={() => {
                        if (rec.disabled) return;
                        if (rec.isOptical) {
                          onChangeOutputMode(true);
                          setPreset(rec.preset);
                          setShowAdvancedOptical(true);
                        } else {
                          onChangeOutputMode(false);
                        }
                      }}
                      className={`flex flex-col items-start gap-1 rounded-sm border px-3 py-2 text-left transition-colors ${tierCardClasses(
                        rec.tier,
                        isSelected,
                      )}`}
                    >
                      <div className="flex w-full items-center justify-between gap-2">
                        <span className="inline-flex items-center gap-1.5 font-mono text-xs font-semibold">
                          {rec.disabled && <Ban className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />}
                          {rec.unitsRequired}x {localizeMediaRecommendationLabel(t, rec)}
                        </span>
                        <span
                          className={`shrink-0 rounded-sm px-1.5 py-0.5 font-mono text-[10px] font-bold ${tierBadgeClasses(
                            rec.tier,
                          )}`}
                        >
                          {t(`views.archive.tierBadges.${rec.tier}`)}
                        </span>
                      </div>
                      <span className="text-[11px] opacity-85">{hint}</span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}
        </section>
      )}

      {selectedGame && (
        <form
          onSubmit={onStartSingle}
          className="space-y-4 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5"
        >
          {/* Destination Folder — always visible on main form */}
          <div className="space-y-1.5">
            <div className="flex items-center justify-between gap-2">
              <span className="text-xs font-medium text-zinc-300">
                {t("views.archive.outputDirLabel")}
              </span>
              <span className="text-[11px] text-zinc-400">
                {t("views.archive.automaticCompression")}
              </span>
            </div>

            {editingOutputDir || !outputDir.trim() ? (
              <div className="flex flex-wrap items-center gap-2">
                <input
                  required
                  value={outputDir}
                  onChange={(e) => setOutputDir(e.target.value)}
                  placeholder={t("views.archive.outputDirPlaceholder")}
                  className="min-w-60 flex-1 rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-3 py-2 font-mono text-xs text-white placeholder:text-zinc-500"
                />
                <button
                  type="button"
                  onClick={() => void onBrowseOutputDir()}
                  className="inline-flex items-center gap-1.5 rounded-sm border border-amber-500/40 bg-amber-500/15 px-3 py-2 text-xs font-semibold text-amber-200 hover:bg-amber-500 hover:text-zinc-950"
                >
                  <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
                  {t("views.archive.changeOutputDirButton")}
                </button>
                {outputDir.trim() && (
                  <button
                    type="button"
                    onClick={() => setEditingOutputDir(false)}
                    className="rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-2 text-xs font-medium text-zinc-200 hover:border-amber-400"
                  >
                    {t("views.archive.doneEditOutputDirButton")}
                  </button>
                )}
              </div>
            ) : (
              <div className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2">
                <span className="min-w-0 flex-1 truncate font-mono text-xs text-zinc-200" title={outputDir}>
                  {outputDir}
                </span>
                <div className="flex shrink-0 items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => void onBrowseOutputDir()}
                    className="inline-flex items-center gap-1.5 rounded-sm border border-amber-500/40 bg-amber-500/15 px-2.5 py-1 text-xs font-semibold text-amber-200 hover:bg-amber-500 hover:text-zinc-950"
                  >
                    <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
                    {t("views.archive.changeOutputDirButton")}
                  </button>
                  <button
                    type="button"
                    onClick={() => setEditingOutputDir(true)}
                    className="inline-flex items-center gap-1 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2.5 py-1 text-xs font-medium text-zinc-300 hover:border-amber-400 hover:text-white"
                  >
                    <Pencil className="h-3 w-3" aria-hidden="true" />
                    {t("views.archive.editOutputDirInlineButton")}
                  </button>
                </div>
              </div>
            )}
          </div>

          {/* Smart Bit-Rot Recovery Protection */}
          <div
            className={`space-y-2.5 rounded-sm border p-3.5 transition-colors ${
              selectedDriveOverflow
                ? "border-rose-500/60 bg-rose-950/25"
                : "border-white/10 bg-[color:var(--surface-base)]"
            }`}
          >
            <div className="flex flex-wrap items-start justify-between gap-2">
              <label className="flex cursor-pointer items-start gap-2.5 text-xs">
                <input
                  type="checkbox"
                  checked={enableParity}
                  onChange={(e) => onToggleParity(e.target.checked)}
                  className={`mt-0.5 ${selectedDriveOverflow ? "accent-rose-500" : "accent-emerald-500"}`}
                />
                <div className="space-y-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <ShieldCheck
                      className={`h-3.5 w-3.5 ${selectedDriveOverflow ? "text-rose-400" : "text-emerald-400"}`}
                      aria-hidden="true"
                    />
                    <span className="font-semibold text-zinc-100">
                      {t("views.archive.parityTitle")}
                    </span>
                    <span className="rounded-sm border border-white/10 bg-[color:var(--surface-panel)] px-1.5 py-0.5 font-mono text-[10px] text-zinc-400">
                      {t("views.archive.parityTechTag")}
                    </span>
                  </div>
                  <p className="text-[11px] leading-relaxed text-zinc-400">
                    {t("views.archive.parityDescription", {
                      overhead: `+${effectiveParityPct(parityPct).toFixed(1)}%`,
                    })}
                  </p>
                </div>
              </label>

              {parityAutoReason && (
                <span
                  className={`shrink-0 rounded-sm px-2 py-0.5 font-mono text-[10px] font-semibold ${
                    parityAutoReason === "auto_enabled"
                      ? "border border-emerald-500/40 bg-emerald-500/15 text-emerald-200"
                      : parityAutoReason === "tight_space"
                        ? "border border-amber-500/40 bg-amber-500/15 text-amber-200"
                        : "border border-white/10 bg-[color:var(--surface-panel)] text-zinc-400"
                  }`}
                >
                  {parityAutoReason === "auto_enabled"
                    ? t("views.archive.parityAutoEnabledBadge", {
                        size: formatBytes(estimatedParityOverheadBytes),
                      })
                    : parityAutoReason === "tight_space"
                      ? t("views.archive.parityTightSpaceBadge", {
                          size: formatBytes(estimatedParityOverheadBytes),
                        })
                      : t("views.archive.parityNoDriveBadge", {
                          size: formatBytes(estimatedParityOverheadBytes),
                        })}
                </span>
              )}
            </div>

            {enableParity && (
              <label className="block space-y-1.5 pl-6 text-xs text-zinc-300">
                <span
                  className={`font-mono text-[11px] ${
                    selectedDriveOverflow ? "font-semibold text-rose-300" : "text-emerald-300"
                  }`}
                >
                  {t("views.archive.parityOverheadDetail", {
                    shards: computeParityShards(parityPct),
                    effectivePct: effectiveParityPct(parityPct).toFixed(1),
                    size: formatBytes(estimatedParityOverheadBytes),
                  })}
                </span>
                <input
                  type="range"
                  min={0}
                  max={PARITY_SLIDER_STOPS.length - 1}
                  step={1}
                  value={parityPctToStopIndex(parityPct)}
                  onChange={(e) => setParityPct(stopIndexToParityPct(Number(e.target.value)))}
                  data-overflow={selectedDriveOverflow ? "true" : "false"}
                  className={`h-2 w-full cursor-pointer rounded-lg ${
                    selectedDriveOverflow
                      ? "bg-rose-500/30 accent-rose-500"
                      : "bg-emerald-500/20 accent-emerald-500"
                  }`}
                />
              </label>
            )}

            {selectedDriveOverflow && (
              <div className="space-y-1 rounded-sm border border-rose-500/50 bg-rose-500/10 px-3 py-2 text-[11px] text-rose-200">
                <p className="font-semibold">{t("views.archive.parityOverflowWarning")}</p>
                <p>
                  {safeMaxParityPct !== null
                    ? t("views.archive.paritySafeMaxHint", {
                        pct: effectiveParityPct(safeMaxParityPct).toFixed(1),
                        shards: computeParityShards(safeMaxParityPct),
                      })
                    : t("views.archive.parityCannotFitDriveHint")}
                </p>
              </div>
            )}
          </div>

          {/* Extras Selector */}
          <ExtrasSelector
            extras={stagedExtras}
            notes={extraNotes}
            onChangeNote={onChangeExtraNote}
            onAddExtras={onAddExtras}
            onRemoveExtra={onRemoveExtra}
            onClearExtras={onClearExtras}
          />

          {/* Collapsible Advanced Options: Optical Disc / Split ISO */}
          <div className="rounded-sm border border-white/10 bg-[color:var(--surface-base)]">
            <button
              type="button"
              aria-expanded={showAdvancedOptical}
              onClick={() => setShowAdvancedOptical(!showAdvancedOptical)}
              className="flex w-full items-center justify-between gap-3 px-3.5 py-2.5 text-left hover:bg-white/[0.03]"
            >
              <div className="flex flex-wrap items-center gap-2">
                <Disc className="h-4 w-4 shrink-0 text-zinc-400" aria-hidden="true" />
                <span className="text-xs font-semibold text-zinc-200">
                  {t("views.archive.advancedOpticalTitle")}
                </span>
                {emitIso && (
                  <span className="rounded-sm border border-amber-500/40 bg-amber-500/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-amber-200">
                    {t("views.archive.advancedOpticalActiveBadge")}
                  </span>
                )}
              </div>
              {showAdvancedOptical ? (
                <ChevronUp className="h-4 w-4 shrink-0 text-zinc-400" aria-hidden="true" />
              ) : (
                <ChevronDown className="h-4 w-4 shrink-0 text-zinc-400" aria-hidden="true" />
              )}
            </button>

            {showAdvancedOptical && (
              <div className="space-y-4 border-t border-white/[0.08] p-3.5">
                <p className="text-[11px] text-zinc-400">
                  {t("views.archive.advancedOpticalSubtitle")}
                </p>

                <div className="grid gap-4 md:grid-cols-2">
                  <div className="space-y-2">
                    <span className="text-xs font-medium text-zinc-300">
                      {t("views.archive.outputMode")}
                    </span>
                    <div className="grid gap-2">
                      <button
                        type="button"
                        onClick={() => onChangeOutputMode(false)}
                        className={`flex items-center gap-2 rounded-sm border px-3 py-2 text-left text-xs ${
                          !emitIso
                            ? "border-amber-500 bg-amber-500/15 text-amber-200"
                            : "border-white/10 bg-[color:var(--surface-panel)] text-zinc-300"
                        }`}
                      >
                        <Archive className="h-4 w-4 shrink-0" aria-hidden="true" />
                        <span>{t("views.archive.modeDrive")}</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => onChangeOutputMode(true)}
                        className={`flex items-center gap-2 rounded-sm border px-3 py-2 text-left text-xs ${
                          emitIso
                            ? "border-amber-500 bg-amber-500/15 text-amber-200"
                            : "border-white/10 bg-[color:var(--surface-panel)] text-zinc-300"
                        }`}
                      >
                        <Disc className="h-4 w-4 shrink-0" aria-hidden="true" />
                        <span>{t("views.archive.modeIso")}</span>
                      </button>
                    </div>
                  </div>

                  {emitIso && (
                    <div className="space-y-3">
                      <label className="block space-y-1 text-xs text-zinc-300">
                        <span>{t("views.archive.presetLabel")}</span>
                        <select
                          value={preset === "single_drive" ? "dvd5" : preset}
                          onChange={(e) => setPreset(e.target.value as MediaPreset)}
                          className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-panel)] px-3 py-2 text-sm text-white"
                        >
                          {OPTICAL_PRESET_ORDER.map((p) => (
                            <option key={p} value={p}>
                              {t(`views.archive.presets.${p}`)}
                            </option>
                          ))}
                        </select>
                      </label>

                      {preset === "custom" && (
                        <label className="block space-y-1 text-xs text-zinc-300">
                          <span>{t("views.archive.customMbLabel")}</span>
                          <input
                            type="number"
                            min={1}
                            value={customMb}
                            onChange={(e) => setCustomMb(Number(e.target.value) || 1)}
                            className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-panel)] px-3 py-2 font-mono text-sm text-white"
                          />
                        </label>
                      )}
                    </div>
                  )}
                </div>
              </div>
            )}
          </div>

          {isDriveInsufficient && (
            <div
              role="alert"
              className="rounded-sm border border-rose-500/60 bg-rose-950/35 px-3.5 py-2.5 text-xs font-medium text-rose-200"
            >
              {t("views.archive.startBlockedInsufficientSpace", {
                deficit: formatBytes(driveDeficitBytes),
              })}
            </div>
          )}

          {isDriveTightMargin && selectedRemaining !== null && (
              <div
                role="status"
                className="rounded-sm border border-amber-500/50 bg-amber-950/30 px-3.5 py-2.5 text-xs font-medium text-amber-200"
              >
                {t("views.archive.tightCapacityWarning", {
                  remaining: formatBytes(selectedRemaining),
                })}
              </div>
            )}

          <div className="flex flex-wrap items-center gap-3">
            <button
              type="submit"
              disabled={Boolean(activeJobId) || isDriveInsufficient}
              className="rounded-sm bg-amber-500 px-5 py-2.5 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400 disabled:cursor-not-allowed disabled:opacity-50"
            >
              {t("views.archive.startButton")}
            </button>
            {activeJobId && (
              <button
                type="button"
                disabled={cancelling}
                onClick={() => onCancelJob(activeJobId)}
                className="inline-flex items-center gap-1.5 rounded-sm border border-rose-500/40 bg-rose-500/10 px-4 py-2 text-xs text-rose-200 disabled:cursor-not-allowed disabled:opacity-60"
              >
                <XCircle className="h-3.5 w-3.5" aria-hidden="true" />
                {cancelling ? t("common.cancelling") : t("common.cancel")}
              </button>
            )}
          </div>
        </form>
      )}
    </>
  );
}
