import { Layers, RefreshCw, ShieldCheck, XCircle } from "lucide-react";
import { useTranslation } from "react-i18next";
import {
  formatBytes,
  type BundleScenario,
  type GameEntry,
  type StorageDeviceDto,
  type TaskProgressPayload,
  type VaultBundlePlan,
} from "../../types/ipc";
import { StoreIcon } from "../StoreIcon";
import { formatTaskProgressText, MiniProgressBar } from "../MiniProgressBar";
import { localizeBundleScenario } from "../../utils/i18nFormat";
import {
  computeParityShards,
  effectiveParityPct,
  PARITY_SLIDER_STOPS,
  parityPctToStopIndex,
  stopIndexToParityPct,
} from "./archiveSizing";
import { gameKeyStr } from "./types";

interface CompanionBundleSuggestionsProps {
  companionScenarios: BundleScenario[];
  companionPlan: VaultBundlePlan;
  enableParity: boolean;
  parityPct: number;
  onApplyScenario: (scenario: BundleScenario, targetMount?: string) => void;
}

export function CompanionBundleSuggestions({
  companionScenarios,
  companionPlan,
  enableParity,
  parityPct,
  onApplyScenario,
}: CompanionBundleSuggestionsProps) {
  const { t } = useTranslation();

  return (
    <div className="space-y-3 rounded-sm border border-amber-500/35 bg-amber-500/10 p-4">
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div>
          <h4 className="font-mono text-xs font-bold uppercase tracking-wider text-amber-300">
            {t("views.archive.bundleSuggestionsTitle")}
          </h4>
          <p className="mt-0.5 text-[11px] text-zinc-300">
            {t("views.archive.bundleSuggestionsSubtitle")}
          </p>
        </div>
        {enableParity && (
          <span className="inline-flex items-center gap-1 rounded-sm border border-emerald-500/40 bg-emerald-500/15 px-2 py-0.5 font-mono text-[10px] font-semibold text-emerald-200">
            <ShieldCheck className="h-3 w-3" aria-hidden="true" />
            {t("views.archive.bundleIncludesParityBadge", {
              pct: effectiveParityPct(parityPct).toFixed(1),
            })}
          </span>
        )}
      </div>
      <div className="grid gap-2.5 md:grid-cols-2">
        {companionScenarios.map((sc) => {
          const localized = localizeBundleScenario(t, sc, companionPlan.targetLabel);
          return (
            <div
              key={sc.id}
              className="flex flex-col justify-between space-y-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3 text-xs"
            >
              <div className="space-y-1">
                <div className="flex items-center justify-between gap-2">
                  <span className="inline-flex items-center gap-1.5 font-semibold text-white">
                    {sc.kind === "same_store" && sc.games.length > 0 && (
                      <StoreIcon store={sc.games[0].game.store} size={14} className="text-amber-300" />
                    )}
                    {localized.title}
                  </span>
                  <span className="rounded-sm border border-amber-500/40 bg-amber-500/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-amber-200">
                    {t(`views.archive.scenarioBadges.${sc.kind}`)}
                  </span>
                </div>
                <p className="text-[11px] text-zinc-400">
                  {sc.games.map((g) => g.game.title).join(" + ")}
                </p>
                <p className="font-mono text-[11px] text-emerald-400">
                  {t("views.archive.utilizationLabel", {
                    pct: sc.utilizationPct.toFixed(1),
                    used: formatBytes(sc.totalEstimatedBytes),
                    free: formatBytes(companionPlan.availableFreeBytes),
                  })}
                </p>
              </div>
              <button
                type="button"
                onClick={() => onApplyScenario(sc, companionPlan.targetMountPath)}
                className="rounded-sm bg-amber-500 px-3 py-1.5 text-xs font-bold text-zinc-950 hover:bg-amber-400"
              >
                {t("views.archive.applyBundleButton")} ({sc.games.length})
              </button>
            </div>
          );
        })}
      </div>
    </div>
  );
}

interface VaultPlannerPanelProps {
  games: GameEntry[];
  eligibleDevices: StorageDeviceDto[];
  vaultDriveMount: string;
  onChangeVaultDriveMount: (mountPath: string) => void;
  vaultLabel: string;
  onChangeVaultLabel: (label: string) => void;
  planningBundles: boolean;
  planningProgress: TaskProgressPayload | null;
  vaultPlan: VaultBundlePlan | null;
  selectedVaultKeys: string[];
  onToggleVaultKey: (key: string) => void;
  onApplyScenario: (scenario: BundleScenario, targetMount?: string) => void;
  estMap: Map<string, number>;
  activeVaultDrive: StorageDeviceDto | undefined;
  selectedVaultEstBytes: number;
  vaultUtilPct: number;
  selectedVaultGamesCount: number;
  enableParity: boolean;
  onToggleParity: (enabled: boolean) => void;
  parityPct: number;
  setParityPct: (value: number) => void;
  activeJobId: string | null;
  cancelling?: boolean;
  refreshingDrives?: boolean;
  onRefreshDrives?: () => void;
  onStartVault: (e: React.FormEvent) => void;
  onCancelJob: (jobId: string) => void;
}

export function VaultPlannerPanel({
  games,
  eligibleDevices,
  vaultDriveMount,
  onChangeVaultDriveMount,
  vaultLabel,
  onChangeVaultLabel,
  planningBundles,
  planningProgress,
  vaultPlan,
  selectedVaultKeys,
  onToggleVaultKey,
  onApplyScenario,
  estMap,
  activeVaultDrive,
  selectedVaultEstBytes,
  vaultUtilPct,
  selectedVaultGamesCount,
  enableParity,
  onToggleParity,
  parityPct,
  setParityPct,
  activeJobId,
  cancelling = false,
  refreshingDrives = false,
  onRefreshDrives,
  onStartVault,
  onCancelJob,
}: VaultPlannerPanelProps) {
  const { t } = useTranslation();
  const isVaultOverflow = Boolean(
    activeVaultDrive && selectedVaultEstBytes > activeVaultDrive.freeBytes,
  );
  const vaultDeficitBytes =
    isVaultOverflow && activeVaultDrive ? selectedVaultEstBytes - activeVaultDrive.freeBytes : 0;

  return (
    <div className="space-y-5">
      <form
        onSubmit={onStartVault}
        className="space-y-4 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-5"
      >
        <div className="grid gap-4 md:grid-cols-2">
          <div className="space-y-1 text-xs text-zinc-300">
            <div className="flex items-center justify-between gap-2">
              <label htmlFor="vault-drive-select">{t("views.archive.vaultDriveLabel")}</label>
              {onRefreshDrives && (
                <button
                  type="button"
                  disabled={refreshingDrives || Boolean(activeJobId)}
                  onClick={onRefreshDrives}
                  className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2.5 py-1 text-[11px] font-medium text-zinc-200 hover:border-amber-400 hover:text-white disabled:cursor-not-allowed disabled:opacity-50"
                >
                  <RefreshCw
                    className={`h-3 w-3 ${refreshingDrives ? "animate-spin" : ""}`}
                    aria-hidden="true"
                  />
                  {t("views.archive.refreshDrivesButton")}
                </button>
              )}
            </div>
            <select
              id="vault-drive-select"
              value={vaultDriveMount}
              onChange={(e) => onChangeVaultDriveMount(e.target.value)}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 text-sm text-white"
            >
              {eligibleDevices.map((d) => (
                <option key={d.mountPath} value={d.mountPath}>
                  {d.mountPath} ({d.label}) · {formatBytes(d.freeBytes)}
                </option>
              ))}
            </select>
          </div>

          <label className="space-y-1 text-xs text-zinc-300">
            <span>{t("views.archive.vaultNameLabel")}</span>
            <input
              required
              value={vaultLabel}
              onChange={(e) => onChangeVaultLabel(e.target.value)}
              placeholder={t("views.archive.vaultNamePlaceholder")}
              className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 text-sm text-white placeholder:text-zinc-500"
            />
          </label>
        </div>

        {planningBundles && (
          <div className="rounded-sm border border-amber-500/30 bg-[color:var(--surface-base)] p-3">
            <MiniProgressBar
              {...formatTaskProgressText(
                t,
                planningProgress,
                t("views.archive.planningBusy"),
              )}
            />
          </div>
        )}

        {vaultPlan && vaultPlan.scenarios.length > 0 ? (
          <div className="grid gap-3 md:grid-cols-2">
            {vaultPlan.scenarios.map((scenario) => {
              const localized = localizeBundleScenario(t, scenario, vaultPlan.targetLabel);
              return (
                <div
                  key={scenario.id}
                  className="flex flex-col justify-between space-y-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3.5 text-xs"
                >
                  <div className="space-y-1">
                    <div className="flex items-center justify-between gap-2">
                      <span className="inline-flex items-center gap-1.5 font-semibold text-white">
                        {scenario.kind === "same_store" && scenario.games.length > 0 && (
                          <StoreIcon
                            store={scenario.games[0].game.store}
                            size={14}
                            className="text-amber-300"
                          />
                        )}
                        {localized.title}
                      </span>
                      <span className="rounded-sm border border-amber-500/40 bg-amber-500/10 px-2 py-0.5 font-mono text-[10px] font-semibold text-amber-300">
                        {t(`views.archive.scenarioBadges.${scenario.kind}`)}
                      </span>
                    </div>
                    <p className="text-[11px] text-zinc-400">{localized.description}</p>
                    <p className="font-mono text-[11px] text-emerald-400">
                      {t("views.archive.utilizationLabel", {
                        pct: scenario.utilizationPct.toFixed(1),
                        used: formatBytes(scenario.totalEstimatedBytes),
                        free: formatBytes(vaultPlan.availableFreeBytes),
                      })}
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={() => onApplyScenario(scenario, vaultPlan.targetMountPath)}
                    className="rounded-sm border border-amber-500/40 bg-amber-500/15 px-3 py-1.5 text-xs font-semibold text-amber-200 hover:bg-amber-500 hover:text-zinc-950"
                  >
                    {t("views.archive.applyBundleButton")} ({scenario.games.length})
                  </button>
                </div>
              );
            })}
          </div>
        ) : (
          !planningBundles && (
            <p className="text-xs text-zinc-400">{t("views.archive.noScenariosAvailable")}</p>
          )
        )}

        <div
          className={`space-y-2 rounded-sm border p-3 transition-colors ${
            enableParity && isVaultOverflow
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
                className={`mt-0.5 ${enableParity && isVaultOverflow ? "accent-rose-500" : "accent-emerald-500"}`}
              />
              <div className="space-y-0.5">
                <div className="flex flex-wrap items-center gap-2">
                  <ShieldCheck
                    className={`h-3.5 w-3.5 ${enableParity && isVaultOverflow ? "text-rose-400" : "text-emerald-400"}`}
                    aria-hidden="true"
                  />
                  <span className="font-semibold text-zinc-100">
                    {t("views.archive.parityTitle")}
                  </span>
                  <span className="rounded-sm border border-white/10 bg-[color:var(--surface-panel)] px-1.5 py-0.5 font-mono text-[10px] text-zinc-400">
                    {t("views.archive.parityTechTag")}
                  </span>
                </div>
                <p className="text-[11px] text-zinc-400">
                  {t("views.archive.vaultParityDescription")}
                </p>
              </div>
            </label>
          </div>
          {enableParity && (
            <label className="block space-y-1.5 pl-6 text-xs text-zinc-300">
              <span
                className={`font-mono text-[11px] ${
                  isVaultOverflow ? "font-semibold text-rose-300" : "text-emerald-300"
                }`}
              >
                {t("views.archive.parityOverheadDetail", {
                  shards: computeParityShards(parityPct),
                  effectivePct: effectiveParityPct(parityPct).toFixed(1),
                  size: formatBytes(
                    Math.ceil(
                      (selectedVaultEstBytes * computeParityShards(parityPct)) /
                        (16 + computeParityShards(parityPct)),
                    ),
                  ),
                })}
              </span>
              <input
                type="range"
                min={0}
                max={PARITY_SLIDER_STOPS.length - 1}
                step={1}
                value={parityPctToStopIndex(parityPct)}
                onChange={(e) => setParityPct(stopIndexToParityPct(Number(e.target.value)))}
                data-overflow={isVaultOverflow ? "true" : "false"}
                className={`h-2 w-full cursor-pointer rounded-lg ${
                  isVaultOverflow
                    ? "bg-rose-500/30 accent-rose-500"
                    : "bg-emerald-500/20 accent-emerald-500"
                }`}
              />
            </label>
          )}
        </div>

        <div className="space-y-2 rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-3">
          <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
            <span className="font-semibold text-white">
              {t("views.archive.customizeSelectionTitle")}
            </span>
            {activeVaultDrive && (
              <span
                className={`font-mono ${isVaultOverflow ? "font-semibold text-rose-400" : "text-emerald-400"}`}
              >
                {t("views.archive.utilizationLabel", {
                  pct: vaultUtilPct,
                  used: formatBytes(selectedVaultEstBytes),
                  free: formatBytes(activeVaultDrive.freeBytes),
                })}{" "}
                ·{" "}
                {t("views.archive.remainingFreeLabel", {
                  remaining: formatBytes(
                    Math.max(0, activeVaultDrive.freeBytes - selectedVaultEstBytes),
                  ),
                })}
              </span>
            )}
          </div>
          {isVaultOverflow && (
            <p
              role="alert"
              className="rounded-sm border border-rose-500/60 bg-rose-950/35 px-2.5 py-2 text-[11px] font-medium text-rose-200"
            >
              {t("views.archive.vaultOverflowWarning", {
                deficit: formatBytes(vaultDeficitBytes),
              })}
            </p>
          )}
          <div className="grid gap-1.5 sm:grid-cols-2">
            {games.map((g) => {
              const k = gameKeyStr(g);
              const checked = selectedVaultKeys.includes(k);
              const estBytes = estMap.get(k) ?? Math.round(g.sizeBytes * 0.85);
              return (
                <label
                  key={k}
                  className={`flex items-center justify-between gap-2 rounded-sm border px-2.5 py-1.5 text-xs ${
                    checked
                      ? "border-amber-500/50 bg-amber-500/10 text-white"
                      : "border-white/10 bg-[color:var(--surface-panel)] text-zinc-300"
                  }`}
                >
                  <span className="flex items-center gap-2 truncate">
                    <input
                      type="checkbox"
                      checked={checked}
                      onChange={() => onToggleVaultKey(k)}
                      className="accent-amber-500"
                    />
                    <span className="truncate">{g.title}</span>
                  </span>
                  <span className="shrink-0 font-mono text-[11px] text-zinc-400">
                    ~{formatBytes(estBytes)}
                  </span>
                </label>
              );
            })}
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-3">
          <button
            type="submit"
            disabled={
              Boolean(activeJobId) ||
              selectedVaultGamesCount === 0 ||
              !vaultDriveMount ||
              isVaultOverflow
            }
            className="inline-flex items-center gap-2 rounded-sm bg-amber-500 px-5 py-2.5 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400 disabled:cursor-not-allowed disabled:opacity-50"
          >
            <Layers className="h-4 w-4" aria-hidden="true" />
            {t("views.archive.vaultStartButton", { count: selectedVaultGamesCount })}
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
    </div>
  );
}
