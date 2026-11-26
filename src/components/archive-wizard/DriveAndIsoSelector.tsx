import { Archive, Disc, HardDrive, Lock, RefreshCw, Sparkles, XCircle } from "lucide-react";
import { useTranslation } from "react-i18next";
import {
  formatBytes,
  type BestFitRecommendation,
  type BundleScenario,
  type GameEntry,
  type MediaPreset,
  type VaultBundlePlan,
} from "../../types/ipc";
import {
  localizeBestFitFallback,
  localizeEligibilityReason,
  localizeMediaRecommendationLabel,
} from "../../utils/i18nFormat";
import { ExtrasSelector } from "./ExtrasSelector";
import { joinArchiveSubdir, PRESET_ORDER } from "./types";
import { CompanionBundleSuggestions } from "./VaultPlannerPanel";

interface DriveAndIsoSelectorProps {
  games: GameEntry[];
  selectedGame: GameEntry | null;
  onSelectGame: (game: GameEntry | null) => void;
  advising: boolean;
  onRunAdvisor: () => void;
  bestFit: BestFitRecommendation | null;
  emitIso: boolean;
  setEmitIso: (value: boolean) => void;
  preset: MediaPreset;
  setPreset: (value: MediaPreset) => void;
  customMb: number;
  setCustomMb: (value: number) => void;
  outputDir: string;
  setOutputDir: (value: string) => void;
  compressionLevel: number;
  setCompressionLevel: (value: number) => void;
  enableParity: boolean;
  setEnableParity: (value: boolean) => void;
  parityPct: number;
  setParityPct: (value: number) => void;
  extraFiles: string[];
  onAddExtra: (file: string) => void;
  onRemoveExtra: (file: string) => void;
  companionScenarios: BundleScenario[];
  companionPlan: VaultBundlePlan | null;
  onApplyScenario: (scenario: BundleScenario, targetMount?: string) => void;
  activeJobId: string | null;
  onStartSingle: (e: React.FormEvent) => void;
  onCancelJob: (jobId: string) => void;
}

export function DriveAndIsoSelector({
  games,
  selectedGame,
  onSelectGame,
  advising,
  onRunAdvisor,
  bestFit,
  emitIso,
  setEmitIso,
  preset,
  setPreset,
  customMb,
  setCustomMb,
  outputDir,
  setOutputDir,
  compressionLevel,
  setCompressionLevel,
  enableParity,
  setEnableParity,
  parityPct,
  setParityPct,
  extraFiles,
  onAddExtra,
  onRemoveExtra,
  companionScenarios,
  companionPlan,
  onApplyScenario,
  activeJobId,
  onStartSingle,
  onCancelJob,
}: DriveAndIsoSelectorProps) {
  const { t } = useTranslation();

  return (
    <>
      {!selectedGame ? (
        <section className="space-y-3 rounded-md border border-white/[0.08] bg-[#111318] p-5">
          <p className="text-sm text-zinc-300">{t("views.archive.selectGamePrompt")}</p>
          <div className="flex flex-wrap gap-2">
            {games.map((g) => (
              <button
                key={`${g.store}-${g.storeAppId}`}
                type="button"
                onClick={() => onSelectGame(g)}
                className="rounded-sm border border-white/15 bg-[#090A0D] px-3 py-2 text-xs font-medium text-zinc-200 hover:border-amber-500"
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
                className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[#090A0D] px-3 py-2 text-xs font-medium text-zinc-200 hover:border-amber-400"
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
                className="rounded-sm border border-white/15 bg-[#090A0D] px-2.5 py-1 text-xs text-white"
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

      {bestFit && (
        <section className="space-y-4 rounded-md border border-white/[0.08] bg-[#111318] p-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="text-sm font-semibold text-white">
              {t("views.archive.advisorTitle")}
            </h3>
            <span className="font-mono text-xs text-zinc-400">
              {t("views.archive.fileCount", { count: bestFit.advisor.fileCount })} ·{" "}
              {t("views.archive.requiredMargin", {
                bytes: formatBytes(bestFit.requiredBytesWithMargin),
              })}
            </span>
          </div>

          <div className="grid gap-3 font-mono sm:grid-cols-2">
            <div className="rounded-sm border border-white/10 bg-[#090A0D] p-3">
              <p className="text-xs text-zinc-400">{t("views.archive.originalSize")}</p>
              <p className="text-base font-bold text-white">
                {formatBytes(bestFit.advisor.originalBytes)}
              </p>
            </div>
            <div className="rounded-sm border border-white/10 bg-[#090A0D] p-3">
              <p className="text-xs text-zinc-400">
                {t("views.archive.estimatedSize", {
                  ratio: (bestFit.advisor.estimatedRatio * 100).toFixed(1),
                })}
              </p>
              <p className="text-base font-bold text-emerald-400">
                {formatBytes(bestFit.advisor.estimatedCompressedBytes)}
              </p>
            </div>
          </div>

          {bestFit.advisor.isMostlyIncompressible && (
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-sm border border-amber-500/40 bg-amber-500/10 p-3 text-xs text-amber-200">
              <span>{t("views.archive.incompressibleHint")}</span>
              {compressionLevel > 1 && (
                <button
                  type="button"
                  onClick={() => setCompressionLevel(1)}
                  className="shrink-0 rounded-sm border border-amber-400/60 bg-amber-500 px-2.5 py-1 font-mono text-[11px] font-bold text-zinc-950 hover:bg-amber-400"
                >
                  {t("views.archive.switchZstdFastButton")}
                </button>
              )}
            </div>
          )}

          {bestFit.recommendedMountPath && bestFit.recommendedLabel ? (
            <div className="flex items-center gap-2 rounded-sm border border-emerald-500/40 bg-emerald-500/10 p-3 text-xs font-medium text-emerald-200">
              <Sparkles className="h-4 w-4 shrink-0 text-emerald-400" aria-hidden="true" />
              <span>
                {t("views.archive.recommendedBanner", {
                  label: bestFit.recommendedLabel,
                  mount: bestFit.recommendedMountPath,
                })}
              </span>
            </div>
          ) : (
            bestFit.fallbackReason && (
              <div className="rounded-sm border border-amber-500/40 bg-amber-500/10 p-3 text-xs text-amber-200">
                {localizeBestFitFallback(t, bestFit)}
              </div>
            )
          )}

          {!emitIso && companionScenarios.length > 0 && companionPlan && (
            <CompanionBundleSuggestions
              companionScenarios={companionScenarios}
              companionPlan={companionPlan}
              onApplyScenario={onApplyScenario}
            />
          )}

          <div className="space-y-2">
            <p className="text-xs font-medium text-zinc-300">
              {t("views.archive.connectedDrivesTitle")}
            </p>
            <div className="grid gap-2 sm:grid-cols-2">
              {bestFit.candidates.map((cand) => {
                const eligible = cand.volume.eligibility === "eligible_removable";
                return (
                  <div
                    key={cand.volume.mountPath}
                    className={`flex items-center justify-between gap-2 rounded-sm border p-3 text-xs ${
                      cand.isRecommendedBestFit
                        ? "border-emerald-500 bg-emerald-500/10"
                        : eligible
                          ? "border-white/15 bg-[#090A0D]"
                          : "border-white/[0.06] bg-[#090A0D]/50 opacity-65"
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
                          setEmitIso(false);
                          setPreset("single_drive");
                          setOutputDir(
                            joinArchiveSubdir(cand.volume.mountPath, selectedGame.title),
                          );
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

          <div className="flex flex-wrap gap-2">
            {bestFit.advisor.recommendations.map((rec, idx) => (
              <button
                key={`${rec.preset}-${idx}`}
                type="button"
                onClick={() => {
                  setPreset(rec.preset);
                  setEmitIso(rec.isOptical);
                }}
                className={`rounded-sm border px-3 py-1.5 font-mono text-xs ${
                  rec.fitsComfortably
                    ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-200"
                    : "border-white/15 bg-[#090A0D] text-zinc-300"
                }`}
              >
                {rec.unitsRequired}x {localizeMediaRecommendationLabel(t, rec)}
              </button>
            ))}
          </div>
        </section>
      )}

      {selectedGame && (
        <form
          onSubmit={onStartSingle}
          className="space-y-4 rounded-md border border-white/[0.08] bg-[#111318] p-5"
        >
          <div className="grid gap-4 md:grid-cols-2">
            <div className="space-y-2">
              <span className="text-xs font-medium text-zinc-300">
                {t("views.archive.outputMode")}
              </span>
              <div className="grid gap-2">
                <button
                  type="button"
                  onClick={() => setEmitIso(false)}
                  className={`flex items-center gap-2 rounded-sm border px-3 py-2 text-left text-xs ${
                    !emitIso
                      ? "border-amber-500 bg-amber-500/15 text-amber-200"
                      : "border-white/10 bg-[#090A0D] text-zinc-300"
                  }`}
                >
                  <Archive className="h-4 w-4 shrink-0" aria-hidden="true" />
                  <span>{t("views.archive.modeDrive")}</span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setEmitIso(true);
                    if (preset === "single_drive") setPreset("dvd5");
                  }}
                  className={`flex items-center gap-2 rounded-sm border px-3 py-2 text-left text-xs ${
                    emitIso
                      ? "border-amber-500 bg-amber-500/15 text-amber-200"
                      : "border-white/10 bg-[#090A0D] text-zinc-300"
                  }`}
                >
                  <Disc className="h-4 w-4 shrink-0" aria-hidden="true" />
                  <span>{t("views.archive.modeIso")}</span>
                </button>
              </div>
            </div>

            <div className="space-y-3">
              <label className="block space-y-1 text-xs text-zinc-300">
                <span>{t("views.archive.presetLabel")}</span>
                <select
                  value={preset}
                  onChange={(e) => setPreset(e.target.value as MediaPreset)}
                  className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 text-sm text-white"
                >
                  {PRESET_ORDER.map((p) => (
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
                    className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-sm text-white"
                  />
                </label>
              )}
            </div>
          </div>

          <div className="grid gap-4 md:grid-cols-2">
            <label className="space-y-1 text-xs text-zinc-300">
              <span>{t("views.archive.outputDirLabel")}</span>
              <input
                required
                value={outputDir}
                onChange={(e) => setOutputDir(e.target.value)}
                placeholder={t("views.archive.outputDirPlaceholder")}
                className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-sm text-white placeholder:text-zinc-500"
              />
            </label>

            <label className="space-y-1 text-xs text-zinc-300">
              <span>{t("views.archive.compressionLabel", { level: compressionLevel })}</span>
              <input
                type="range"
                min={1}
                max={19}
                value={compressionLevel}
                onChange={(e) => setCompressionLevel(Number(e.target.value))}
                className="mt-2 w-full accent-amber-500"
              />
            </label>
          </div>

          <div className="space-y-2 rounded-sm border border-white/10 bg-[#090A0D] p-3">
            <label className="flex items-center gap-2 text-xs text-zinc-200">
              <input
                type="checkbox"
                checked={enableParity}
                onChange={(e) => setEnableParity(e.target.checked)}
                className="accent-amber-500"
              />
              <span>{t("views.archive.parityEnable")}</span>
            </label>
            {enableParity && (
              <label className="block space-y-1 text-xs text-zinc-300">
                <span>{t("views.archive.parityPct", { pct: parityPct })}</span>
                <input
                  type="range"
                  min={5}
                  max={50}
                  step={5}
                  value={parityPct}
                  onChange={(e) => setParityPct(Number(e.target.value))}
                  className="w-full accent-amber-500"
                />
              </label>
            )}
          </div>

          <ExtrasSelector
            extraFiles={extraFiles}
            onAddExtra={onAddExtra}
            onRemoveExtra={onRemoveExtra}
          />

          <div className="flex flex-wrap items-center gap-3">
            <button
              type="submit"
              disabled={Boolean(activeJobId)}
              className="rounded-sm bg-amber-500 px-5 py-2.5 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400 disabled:opacity-50"
            >
              {t("views.archive.startButton")}
            </button>
            {activeJobId && (
              <button
                type="button"
                onClick={() => onCancelJob(activeJobId)}
                className="inline-flex items-center gap-1.5 rounded-sm border border-rose-500/40 bg-rose-500/10 px-4 py-2 text-xs text-rose-200"
              >
                <XCircle className="h-3.5 w-3.5" aria-hidden="true" />
                {t("common.cancel")}
              </button>
            )}
          </div>
        </form>
      )}
    </>
  );
}
