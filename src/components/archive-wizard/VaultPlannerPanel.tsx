import { Layers, XCircle } from "lucide-react";
import { useTranslation } from "react-i18next";
import {
  formatBytes,
  type BundleScenario,
  type GameEntry,
  type StorageDeviceDto,
  type VaultBundlePlan,
} from "../../types/ipc";
import { StoreIcon } from "../StoreIcon";
import { localizeBundleScenario } from "../../utils/i18nFormat";
import { gameKeyStr } from "./types";

interface CompanionBundleSuggestionsProps {
  companionScenarios: BundleScenario[];
  companionPlan: VaultBundlePlan;
  onApplyScenario: (scenario: BundleScenario, targetMount?: string) => void;
}

export function CompanionBundleSuggestions({
  companionScenarios,
  companionPlan,
  onApplyScenario,
}: CompanionBundleSuggestionsProps) {
  const { t } = useTranslation();

  return (
    <div className="space-y-3 rounded-sm border border-amber-500/35 bg-amber-500/10 p-4">
      <div>
        <h4 className="font-mono text-xs font-bold uppercase tracking-wider text-amber-300">
          {t("views.archive.bundleSuggestionsTitle")}
        </h4>
        <p className="mt-0.5 text-[11px] text-zinc-300">
          {t("views.archive.bundleSuggestionsSubtitle")}
        </p>
      </div>
      <div className="grid gap-2.5 md:grid-cols-2">
        {companionScenarios.map((sc) => {
          const localized = localizeBundleScenario(t, sc, companionPlan.targetLabel);
          return (
            <div
              key={sc.id}
              className="flex flex-col justify-between space-y-2 rounded-sm border border-white/10 bg-[#090A0D] p-3 text-xs"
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
  vaultPlan: VaultBundlePlan | null;
  selectedVaultKeys: string[];
  onToggleVaultKey: (key: string) => void;
  onApplyScenario: (scenario: BundleScenario, targetMount?: string) => void;
  estMap: Map<string, number>;
  activeVaultDrive: StorageDeviceDto | undefined;
  selectedVaultEstBytes: number;
  vaultUtilPct: number;
  selectedVaultGamesCount: number;
  activeJobId: string | null;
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
  vaultPlan,
  selectedVaultKeys,
  onToggleVaultKey,
  onApplyScenario,
  estMap,
  activeVaultDrive,
  selectedVaultEstBytes,
  vaultUtilPct,
  selectedVaultGamesCount,
  activeJobId,
  onStartVault,
  onCancelJob,
}: VaultPlannerPanelProps) {
  const { t } = useTranslation();

  return (
    <div className="space-y-5">
      <form
        onSubmit={onStartVault}
        className="space-y-4 rounded-md border border-white/[0.08] bg-[#111318] p-5"
      >
        <div className="grid gap-4 md:grid-cols-2">
          <label className="space-y-1 text-xs text-zinc-300">
            <span>{t("views.archive.vaultDriveLabel")}</span>
            <select
              value={vaultDriveMount}
              onChange={(e) => onChangeVaultDriveMount(e.target.value)}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 text-sm text-white"
            >
              {eligibleDevices.map((d) => (
                <option key={d.mountPath} value={d.mountPath}>
                  {d.mountPath} ({d.label}) · {formatBytes(d.freeBytes)}
                </option>
              ))}
            </select>
          </label>

          <label className="space-y-1 text-xs text-zinc-300">
            <span>{t("views.archive.vaultNameLabel")}</span>
            <input
              required
              value={vaultLabel}
              onChange={(e) => onChangeVaultLabel(e.target.value)}
              placeholder={t("views.archive.vaultNamePlaceholder")}
              className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 text-sm text-white placeholder:text-zinc-500"
            />
          </label>
        </div>

        {planningBundles && (
          <p className="font-mono text-xs text-amber-300">{t("views.archive.planningBusy")}</p>
        )}

        {vaultPlan && vaultPlan.scenarios.length > 0 ? (
          <div className="grid gap-3 md:grid-cols-2">
            {vaultPlan.scenarios.map((scenario) => {
              const localized = localizeBundleScenario(t, scenario, vaultPlan.targetLabel);
              return (
                <div
                  key={scenario.id}
                  className="flex flex-col justify-between space-y-2 rounded-sm border border-white/10 bg-[#090A0D] p-3.5 text-xs"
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

        <div className="space-y-2 rounded-sm border border-white/10 bg-[#090A0D] p-3">
          <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
            <span className="font-semibold text-white">
              {t("views.archive.customizeSelectionTitle")}
            </span>
            {activeVaultDrive && (
              <span className="font-mono text-emerald-400">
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
                      : "border-white/10 bg-[#111318] text-zinc-300"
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
            disabled={Boolean(activeJobId) || selectedVaultGamesCount === 0 || !vaultDriveMount}
            className="inline-flex items-center gap-2 rounded-sm bg-amber-500 px-5 py-2.5 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400 disabled:opacity-50"
          >
            <Layers className="h-4 w-4" aria-hidden="true" />
            {t("views.archive.vaultStartButton", { count: selectedVaultGamesCount })}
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
    </div>
  );
}
