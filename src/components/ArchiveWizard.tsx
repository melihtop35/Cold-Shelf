import {
  Archive,
  ArrowLeft,
  CheckCircle2,
  Disc,
  FilePlus2,
  HardDrive,
  Layers,
  Lock,
  RefreshCw,
  Sparkles,
  X,
  XCircle,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  cancelJob,
  formatBytes,
  planVaultBundles,
  recommendBestFit,
  startArchiveJob,
  startVaultArchiveJob,
  subscribeEvent,
  type BestFitRecommendation,
  type BundleScenario,
  type GameEntry,
  type JobProgressEvent,
  type MediaPreset,
  type PackResult,
  type StorageDeviceDto,
  type VaultBundlePlan,
  type VaultPackResult,
} from "../types/ipc";

interface ArchiveWizardProps {
  games: GameEntry[];
  devices: StorageDeviceDto[];
  selectedGame: GameEntry | null;
  defaultCompressionLevel: number;
  onSelectGame: (game: GameEntry | null) => void;
  onBackToLibrary: () => void;
  onArchivedSuccess: () => void;
}

const PRESET_ORDER: MediaPreset[] = [
  "single_drive",
  "cd_700",
  "dvd5",
  "dvd9",
  "bd25",
  "bd50",
  "custom",
];

function joinArchiveSubdir(mountPath: string, title: string): string {
  const slug = title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  const sep = mountPath.includes("\\") ? "\\" : "/";
  const base = mountPath.endsWith(sep) ? mountPath : `${mountPath}${sep}`;
  return `${base}ColdShelf${sep}${slug || "archive"}`;
}

function joinVaultRoot(mountPath: string, label: string): string {
  const slug = label
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  const sep = mountPath.includes("\\") ? "\\" : "/";
  const base = mountPath.endsWith(sep) ? mountPath : `${mountPath}${sep}`;
  return `${base}ColdShelfVaults${sep}${slug || "vault"}`;
}

function gameKeyStr(g: GameEntry): string {
  return `${g.store}:${g.storeAppId}`.toLowerCase();
}

function isPackResult(val: PackResult | VaultPackResult): val is PackResult {
  return "volumeCount" in val;
}

export function ArchiveWizard({
  games,
  devices,
  selectedGame,
  defaultCompressionLevel,
  onSelectGame,
  onBackToLibrary,
  onArchivedSuccess,
}: ArchiveWizardProps) {
  const { t } = useTranslation();
  const [wizardMode, setWizardMode] = useState<"single" | "vault">(
    selectedGame ? "single" : "single",
  );

  // Single Game state
  const [outputDir, setOutputDir] = useState("");
  const [emitIso, setEmitIso] = useState(false);
  const [preset, setPreset] = useState<MediaPreset>("single_drive");
  const [customMb, setCustomMb] = useState(4400);
  const [compressionLevel, setCompressionLevel] = useState(defaultCompressionLevel);
  const [enableParity, setEnableParity] = useState(false);
  const [parityPct, setParityPct] = useState(15);
  const [extraInput, setExtraInput] = useState("");
  const [extraFiles, setExtraFiles] = useState<string[]>([]);
  const [bestFit, setBestFit] = useState<BestFitRecommendation | null>(null);
  const [advising, setAdvising] = useState(false);

  // Multi-Game Vault & Smart Bundle Planner state
  const eligibleDevices = useMemo(
    () => devices.filter((d) => d.eligibility === "eligible_removable"),
    [devices],
  );
  const [vaultDriveMount, setVaultDriveMount] = useState("");
  const [vaultLabel, setVaultLabel] = useState("ColdShelf Vault #01");
  const [companionPlan, setCompanionPlan] = useState<VaultBundlePlan | null>(null);
  const [vaultPlan, setVaultPlan] = useState<VaultBundlePlan | null>(null);
  const [planningBundles, setPlanningBundles] = useState(false);
  const [selectedVaultKeys, setSelectedVaultKeys] = useState<string[]>([]);

  // Job Execution state
  const [activeJobId, setActiveJobId] = useState<string | null>(null);
  const [progress, setProgress] = useState<JobProgressEvent | null>(null);
  const [singleResult, setSingleResult] = useState<PackResult | null>(null);
  const [vaultResult, setVaultResult] = useState<VaultPackResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!vaultDriveMount && eligibleDevices.length > 0) {
      setVaultDriveMount(eligibleDevices[0].mountPath);
    }
  }, [eligibleDevices, vaultDriveMount]);

  useEffect(() => {
    setBestFit(null);
    setCompanionPlan(null);
    setSingleResult(null);
    setError(null);
    if (!selectedGame) return;
    if (!selectedGame.installPath) {
      setError(t("views.archive.missingInstallPathError"));
      return;
    }

    let cancelled = false;
    setAdvising(true);
    void recommendBestFit(selectedGame.installPath, compressionLevel)
      .then((rec) => {
        if (cancelled) return;
        setBestFit(rec);
        const recMount = rec.recommendedMountPath;
        if (recMount && !emitIso) {
          setOutputDir(joinArchiveSubdir(recMount, selectedGame.title));
          setVaultDriveMount(recMount);
          void planVaultBundles(recMount, gameKeyStr(selectedGame), compressionLevel)
            .then((bp) => {
              if (!cancelled) setCompanionPlan(bp);
            })
            .catch(() => {});
        }
      })
      .catch((err) => {
        if (!cancelled) {
          setError(err instanceof Error ? err.message : String(err));
        }
      })
      .finally(() => {
        if (!cancelled) setAdvising(false);
      });

    return () => {
      cancelled = true;
    };
  }, [selectedGame, compressionLevel, emitIso, t]);

  useEffect(() => {
    if (wizardMode !== "vault" || !vaultDriveMount) return;
    let cancelled = false;
    setPlanningBundles(true);
    void planVaultBundles(vaultDriveMount, null, compressionLevel)
      .then((bp) => {
        if (cancelled) return;
        setVaultPlan(bp);
        if (bp.scenarios.length > 0 && selectedVaultKeys.length === 0) {
          const top = bp.scenarios[0];
          setSelectedVaultKeys(top.games.map((g) => gameKeyStr(g.game)));
          setVaultLabel(top.suggestedVaultLabel);
        }
      })
      .catch(() => {})
      .finally(() => {
        if (!cancelled) setPlanningBundles(false);
      });

    return () => {
      cancelled = true;
    };
  }, [wizardMode, vaultDriveMount, compressionLevel, selectedVaultKeys.length]);

  useEffect(() => {
    if (!activeJobId) return;
    let unlistenProgress: (() => void) | undefined;
    let unlistenFinish: (() => void) | undefined;
    let unlistenError: (() => void) | undefined;

    void (async () => {
      unlistenProgress = await subscribeEvent<JobProgressEvent>(
        "coldshelf://archive-progress",
        (ev) => {
          if (ev.jobId === activeJobId) setProgress(ev);
        },
      );
      unlistenFinish = await subscribeEvent<{
        jobId: string;
        result: PackResult | VaultPackResult;
      }>("coldshelf://job-finished", (ev) => {
        if (ev.jobId === activeJobId) {
          if (isPackResult(ev.result)) {
            setSingleResult(ev.result);
          } else {
            setVaultResult(ev.result);
          }
          setActiveJobId(null);
          onArchivedSuccess();
        }
      });
      unlistenError = await subscribeEvent<{ jobId: string; error: string }>(
        "coldshelf://job-error",
        (ev) => {
          if (ev.jobId === activeJobId) {
            setError(ev.error);
            setActiveJobId(null);
          }
        },
      );
    })();

    return () => {
      unlistenProgress?.();
      unlistenFinish?.();
      unlistenError?.();
    };
  }, [activeJobId, onArchivedSuccess]);

  async function handleRunAdvisor() {
    if (!selectedGame) return;
    if (!selectedGame.installPath) {
      setError(t("views.archive.missingInstallPathError"));
      return;
    }
    setAdvising(true);
    setError(null);
    try {
      const rec = await recommendBestFit(selectedGame.installPath, compressionLevel);
      setBestFit(rec);
      if (rec.recommendedMountPath && !emitIso) {
        setOutputDir(joinArchiveSubdir(rec.recommendedMountPath, selectedGame.title));
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setAdvising(false);
    }
  }

  function handleApplyScenario(scenario: BundleScenario, targetMount?: string) {
    setWizardMode("vault");
    if (targetMount) {
      setVaultDriveMount(targetMount);
    }
    setVaultLabel(scenario.suggestedVaultLabel);
    setSelectedVaultKeys(scenario.games.map((g) => gameKeyStr(g.game)));
    setVaultResult(null);
  }

  function toggleVaultKey(key: string) {
    setSelectedVaultKeys((prev) =>
      prev.includes(key) ? prev.filter((k) => k !== key) : [...prev, key],
    );
  }

  function handleAddExtra() {
    const trimmed = extraInput.trim();
    if (!trimmed) return;
    if (!extraFiles.includes(trimmed)) {
      setExtraFiles((prev) => [...prev, trimmed]);
    }
    setExtraInput("");
  }

  async function handleStartSingle(e: React.FormEvent) {
    e.preventDefault();
    if (!selectedGame) return;
    setError(null);
    setSingleResult(null);
    setVaultResult(null);
    setProgress(null);
    try {
      const started = await startArchiveJob({
        game: selectedGame,
        outputDir: outputDir.trim(),
        mediaPreset: preset,
        customVolumeBytes: preset === "custom" ? customMb * 1024 * 1024 : undefined,
        compressionLevel,
        emitIso,
        parityRedundancyPct: enableParity ? parityPct : undefined,
        extraFiles: extraFiles.length > 0 ? extraFiles : undefined,
      });
      setActiveJobId(started.jobId);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleStartVault(e: React.FormEvent) {
    e.preventDefault();
    const chosenGames = games.filter((g) => selectedVaultKeys.includes(gameKeyStr(g)));
    if (chosenGames.length === 0 || !vaultDriveMount) return;
    setError(null);
    setSingleResult(null);
    setVaultResult(null);
    setProgress(null);
    try {
      const started = await startVaultArchiveJob({
        vaultRoot: joinVaultRoot(vaultDriveMount, vaultLabel),
        vaultLabel: vaultLabel.trim() || "ColdShelf Vault",
        games: chosenGames,
        compressionLevel,
        parityRedundancyPct: enableParity ? parityPct : undefined,
      });
      setActiveJobId(started.jobId);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  const companionScenarios = useMemo(
    () => (companionPlan?.scenarios ?? []).filter((s) => s.games.length >= 2),
    [companionPlan],
  );

  const selectedVaultGames = useMemo(
    () => games.filter((g) => selectedVaultKeys.includes(gameKeyStr(g))),
    [games, selectedVaultKeys],
  );

  const estMap = useMemo(() => {
    const map = new Map<string, number>();
    for (const c of vaultPlan?.allFittingCandidates ?? []) {
      map.set(gameKeyStr(c.game), c.estimatedBytes);
    }
    for (const s of vaultPlan?.scenarios ?? []) {
      for (const g of s.games) {
        map.set(gameKeyStr(g.game), g.estimatedBytes);
      }
    }
    for (const s of companionPlan?.scenarios ?? []) {
      for (const g of s.games) {
        map.set(gameKeyStr(g.game), g.estimatedBytes);
      }
    }
    return map;
  }, [vaultPlan, companionPlan]);

  const activeVaultDrive = eligibleDevices.find((d) => d.mountPath === vaultDriveMount);
  const selectedVaultEstBytes = selectedVaultGames.reduce(
    (acc, g) => acc + (estMap.get(gameKeyStr(g)) ?? Math.round(g.sizeBytes * 0.85)),
    0,
  );
  const vaultUtilPct =
    activeVaultDrive && activeVaultDrive.freeBytes > 0
      ? Math.min(
          100,
          Math.round((selectedVaultEstBytes / activeVaultDrive.freeBytes) * 1000) / 10,
        )
      : 0;

  const pct =
    progress && progress.totalBytes > 0
      ? Math.min(100, Math.round((progress.bytesProcessed / progress.totalBytes) * 100))
      : 0;

  return (
    <div className="space-y-5">
      {/* Mode Switch: Single Game vs Multi-Game Vault */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex rounded-xl border border-slate-800 bg-slate-950 p-1">
          <button
            type="button"
            onClick={() => setWizardMode("single")}
            className={`inline-flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-xs font-semibold transition-colors ${
              wizardMode === "single"
                ? "bg-sky-500 text-slate-950"
                : "text-slate-300 hover:text-white"
            }`}
          >
            <Archive className="h-3.5 w-3.5" aria-hidden="true" />
            {t("views.archive.modeSingle")}
          </button>
          <button
            type="button"
            onClick={() => setWizardMode("vault")}
            className={`inline-flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-xs font-semibold transition-colors ${
              wizardMode === "vault"
                ? "bg-sky-500 text-slate-950"
                : "text-slate-300 hover:text-white"
            }`}
          >
            <Layers className="h-3.5 w-3.5" aria-hidden="true" />
            {t("views.archive.modeVault")}
          </button>
        </div>

        <button
          type="button"
          onClick={onBackToLibrary}
          className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-950 px-3 py-1.5 text-xs font-medium text-slate-200 hover:border-sky-500"
        >
          <ArrowLeft className="h-3.5 w-3.5" aria-hidden="true" />
          {t("views.archive.backToLibraryButton")}
        </button>
      </div>

      {wizardMode === "vault" ? (
        <div className="space-y-5">
          <form
            onSubmit={handleStartVault}
            className="space-y-4 rounded-2xl border border-slate-800 bg-slate-900/60 p-5"
          >
            <div className="grid gap-4 md:grid-cols-2">
              <label className="space-y-1 text-xs text-slate-300">
                <span>{t("views.archive.vaultDriveLabel")}</span>
                <select
                  value={vaultDriveMount}
                  onChange={(e) => {
                    setVaultDriveMount(e.target.value);
                    setSelectedVaultKeys([]);
                  }}
                  className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
                >
                  {eligibleDevices.map((d) => (
                    <option key={d.mountPath} value={d.mountPath}>
                      {d.mountPath} ({d.label}) · {formatBytes(d.freeBytes)}
                    </option>
                  ))}
                </select>
              </label>

              <label className="space-y-1 text-xs text-slate-300">
                <span>{t("views.archive.vaultNameLabel")}</span>
                <input
                  required
                  value={vaultLabel}
                  onChange={(e) => setVaultLabel(e.target.value)}
                  placeholder={t("views.archive.vaultNamePlaceholder")}
                  className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white placeholder:text-slate-500"
                />
              </label>
            </div>

            {planningBundles && (
              <p className="text-xs text-sky-300">{t("views.archive.planningBusy")}</p>
            )}

            {vaultPlan && vaultPlan.scenarios.length > 0 ? (
              <div className="grid gap-3 md:grid-cols-2">
                {vaultPlan.scenarios.map((scenario) => (
                  <div
                    key={scenario.id}
                    className="flex flex-col justify-between space-y-2 rounded-xl border border-slate-700/80 bg-slate-950/75 p-3.5 text-xs"
                  >
                    <div className="space-y-1">
                      <div className="flex items-center justify-between gap-2">
                        <span className="font-semibold text-white">{scenario.title}</span>
                        <span className="rounded-md border border-sky-500/40 bg-sky-500/10 px-2 py-0.5 text-[10px] font-semibold text-sky-200">
                          {t(`views.archive.scenarioBadges.${scenario.kind}`)}
                        </span>
                      </div>
                      <p className="text-[11px] text-slate-400">{scenario.description}</p>
                      <p className="text-[11px] text-emerald-300">
                        {t("views.archive.utilizationLabel", {
                          pct: scenario.utilizationPct.toFixed(1),
                          used: formatBytes(scenario.totalEstimatedBytes),
                          free: formatBytes(vaultPlan.availableFreeBytes),
                        })}
                      </p>
                    </div>
                    <button
                      type="button"
                      onClick={() => handleApplyScenario(scenario, vaultPlan.targetMountPath)}
                      className="rounded-lg border border-sky-500/40 bg-sky-500/15 px-3 py-1.5 text-xs font-semibold text-sky-200 hover:bg-sky-500 hover:text-slate-950"
                    >
                      {t("views.archive.applyBundleButton")} ({scenario.games.length})
                    </button>
                  </div>
                ))}
              </div>
            ) : (
              !planningBundles && (
                <p className="text-xs text-slate-400">{t("views.archive.noScenariosAvailable")}</p>
              )
            )}

            {/* Custom Checkboxes + Utilization Bar */}
            <div className="space-y-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3">
              <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                <span className="font-semibold text-white">
                  {t("views.archive.customizeSelectionTitle")}
                </span>
                {activeVaultDrive && (
                  <span className="text-emerald-300">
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
                      className={`flex items-center justify-between gap-2 rounded-lg border px-2.5 py-1.5 text-xs ${
                        checked
                          ? "border-sky-500/50 bg-sky-500/10 text-white"
                          : "border-slate-800 bg-slate-900/60 text-slate-300"
                      }`}
                    >
                      <span className="flex items-center gap-2 truncate">
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() => toggleVaultKey(k)}
                          className="accent-sky-500"
                        />
                        <span className="truncate">{g.title}</span>
                      </span>
                      <span className="shrink-0 text-[11px] text-slate-400">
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
                  Boolean(activeJobId) || selectedVaultGames.length === 0 || !vaultDriveMount
                }
                className="inline-flex items-center gap-2 rounded-xl bg-sky-500 px-5 py-2.5 text-xs font-semibold text-slate-950 disabled:opacity-50"
              >
                <Layers className="h-4 w-4" aria-hidden="true" />
                {t("views.archive.vaultStartButton", { count: selectedVaultGames.length })}
              </button>
              {activeJobId && (
                <button
                  type="button"
                  onClick={() => void cancelJob(activeJobId)}
                  className="inline-flex items-center gap-1.5 rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-2 text-xs text-rose-200"
                >
                  <XCircle className="h-3.5 w-3.5" aria-hidden="true" />
                  {t("common.cancel")}
                </button>
              )}
            </div>
          </form>
        </div>
      ) : (
        <>
          {!selectedGame ? (
            <section className="space-y-3 rounded-2xl border border-slate-800 bg-slate-900/60 p-5">
              <p className="text-sm text-slate-300">{t("views.archive.selectGamePrompt")}</p>
              <div className="flex flex-wrap gap-2">
                {games.map((g) => (
                  <button
                    key={`${g.store}-${g.storeAppId}`}
                    type="button"
                    onClick={() => onSelectGame(g)}
                    className="rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-xs font-medium text-slate-200 hover:border-sky-500"
                  >
                    {g.title} ({formatBytes(g.sizeBytes)})
                  </button>
                ))}
              </div>
            </section>
          ) : (
            <section className="space-y-3 rounded-2xl border border-sky-500/30 bg-sky-500/10 p-4">
              <div className="flex flex-wrap items-center justify-between gap-4">
                <div className="min-w-0">
                  <p className="text-xs font-semibold uppercase tracking-wider text-sky-300">
                    {t("views.archive.selectedGame")}
                  </p>
                  <h2 className="text-base font-bold text-white">{selectedGame.title}</h2>
                  <p className="truncate text-xs text-slate-300">
                    {t(`stores.${selectedGame.store}`)} · {formatBytes(selectedGame.sizeBytes)} ·{" "}
                    {selectedGame.installPath}
                  </p>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    onClick={() => onSelectGame(null)}
                    className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-xs font-medium text-slate-200 hover:border-sky-400"
                  >
                    <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
                    {t("views.archive.changeGameButton")}
                  </button>
                  <button
                    type="button"
                    disabled={advising}
                    onClick={handleRunAdvisor}
                    className="inline-flex items-center gap-2 rounded-xl bg-sky-500 px-4 py-2 text-xs font-semibold text-slate-950 disabled:opacity-60"
                  >
                    <Sparkles className="h-3.5 w-3.5" aria-hidden="true" />
                    {t("views.archive.analyzeButton")}
                  </button>
                </div>
              </div>

              {games.length > 1 && (
                <label className="flex flex-wrap items-center gap-2 text-xs text-slate-300">
                  <span>{t("views.archive.switchGameLabel")}:</span>
                  <select
                    value={`${selectedGame.store}:${selectedGame.storeAppId}`}
                    onChange={(e) => {
                      const found = games.find(
                        (g) => `${g.store}:${g.storeAppId}` === e.target.value,
                      );
                      if (found) onSelectGame(found);
                    }}
                    className="rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-xs text-white"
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
            <section className="space-y-4 rounded-2xl border border-slate-800 bg-slate-900/70 p-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <h3 className="text-sm font-semibold text-white">
                  {t("views.archive.advisorTitle")}
                </h3>
                <span className="text-xs text-slate-400">
                  {t("views.archive.fileCount", { count: bestFit.advisor.fileCount })} ·{" "}
                  {t("views.archive.requiredMargin", {
                    bytes: formatBytes(bestFit.requiredBytesWithMargin),
                  })}
                </span>
              </div>

              <div className="grid gap-3 sm:grid-cols-2">
                <div className="rounded-xl border border-slate-800 bg-slate-950/70 p-3">
                  <p className="text-xs text-slate-400">{t("views.archive.originalSize")}</p>
                  <p className="text-base font-bold text-white">
                    {formatBytes(bestFit.advisor.originalBytes)}
                  </p>
                </div>
                <div className="rounded-xl border border-slate-800 bg-slate-950/70 p-3">
                  <p className="text-xs text-slate-400">
                    {t("views.archive.estimatedSize", {
                      ratio: (bestFit.advisor.estimatedRatio * 100).toFixed(1),
                    })}
                  </p>
                  <p className="text-base font-bold text-emerald-300">
                    {formatBytes(bestFit.advisor.estimatedCompressedBytes)}
                  </p>
                </div>
              </div>

              {bestFit.recommendedMountPath && bestFit.recommendedLabel ? (
                <div className="flex items-center gap-2 rounded-xl border border-emerald-500/40 bg-emerald-500/10 p-3 text-xs font-medium text-emerald-200">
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
                  <div className="rounded-xl border border-amber-500/40 bg-amber-500/10 p-3 text-xs text-amber-200">
                    {bestFit.fallbackReason}
                  </div>
                )
              )}

              {/* Companion Smart Bundle Suggestions when leftover removable drive space exists */}
              {!emitIso && companionScenarios.length > 0 && companionPlan && (
                <div className="space-y-3 rounded-xl border border-violet-500/35 bg-violet-500/10 p-4">
                  <div>
                    <h4 className="text-xs font-bold uppercase tracking-wider text-violet-200">
                      {t("views.archive.bundleSuggestionsTitle")}
                    </h4>
                    <p className="mt-0.5 text-[11px] text-slate-300">
                      {t("views.archive.bundleSuggestionsSubtitle")}
                    </p>
                  </div>
                  <div className="grid gap-2.5 md:grid-cols-2">
                    {companionScenarios.map((sc) => (
                      <div
                        key={sc.id}
                        className="flex flex-col justify-between space-y-2 rounded-xl border border-slate-700/80 bg-slate-950/75 p-3 text-xs"
                      >
                        <div className="space-y-1">
                          <div className="flex items-center justify-between gap-2">
                            <span className="font-semibold text-white">{sc.title}</span>
                            <span className="rounded border border-violet-400/40 bg-violet-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-violet-200">
                              {t(`views.archive.scenarioBadges.${sc.kind}`)}
                            </span>
                          </div>
                          <p className="text-[11px] text-slate-400">
                            {sc.games.map((g) => g.game.title).join(" + ")}
                          </p>
                          <p className="text-[11px] text-emerald-300">
                            {t("views.archive.utilizationLabel", {
                              pct: sc.utilizationPct.toFixed(1),
                              used: formatBytes(sc.totalEstimatedBytes),
                              free: formatBytes(companionPlan.availableFreeBytes),
                            })}
                          </p>
                        </div>
                        <button
                          type="button"
                          onClick={() => handleApplyScenario(sc, companionPlan.targetMountPath)}
                          className="rounded-lg bg-violet-500 px-3 py-1.5 text-xs font-semibold text-white hover:bg-violet-400"
                        >
                          {t("views.archive.applyBundleButton")} ({sc.games.length})
                        </button>
                      </div>
                    ))}
                  </div>
                </div>
              )}

              <div className="space-y-2">
                <p className="text-xs font-medium text-slate-300">
                  {t("views.archive.connectedDrivesTitle")}
                </p>
                <div className="grid gap-2 sm:grid-cols-2">
                  {bestFit.candidates.map((cand) => {
                    const eligible = cand.volume.eligibility === "eligible_removable";
                    return (
                      <div
                        key={cand.volume.mountPath}
                        className={`flex items-center justify-between gap-2 rounded-xl border p-3 text-xs ${
                          cand.isRecommendedBestFit
                            ? "border-emerald-500 bg-emerald-500/10"
                            : eligible
                              ? "border-slate-700 bg-slate-950/70"
                              : "border-slate-800/80 bg-slate-950/40 opacity-65"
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
                              <Lock className="h-3.5 w-3.5 text-slate-500" aria-hidden="true" />
                            )}
                            <span className="truncate font-semibold text-white">
                              {cand.volume.mountPath} ({cand.volume.label})
                            </span>
                            {cand.isRecommendedBestFit && (
                              <span className="rounded bg-emerald-500 px-1.5 py-0.5 text-[10px] font-bold text-slate-950">
                                {t("views.archive.recommendedBadge")}
                              </span>
                            )}
                          </div>
                          <p className="truncate text-[11px] text-slate-400">
                            {eligible
                              ? cand.fitsSingleMedium && cand.remainingAfterArchiveBytes !== null
                                ? t("views.archive.fitsDrive", {
                                    remaining: formatBytes(cand.remainingAfterArchiveBytes),
                                  })
                                : t("views.archive.tooSmallDrive")
                              : cand.volume.eligibility === "blocked_internal_fixed"
                                ? t("views.archive.lockedDriveReason")
                                : cand.volume.eligibilityReason}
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
                            className="shrink-0 rounded-lg border border-sky-500/40 bg-sky-500/15 px-2.5 py-1 text-[11px] font-semibold text-sky-300 hover:bg-sky-500 hover:text-slate-950"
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
                    className={`rounded-xl border px-3 py-1.5 text-xs ${
                      rec.fitsComfortably
                        ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-200"
                        : "border-slate-700 bg-slate-950 text-slate-300"
                    }`}
                  >
                    {rec.unitsRequired}x {rec.label}
                  </button>
                ))}
              </div>
            </section>
          )}

          {selectedGame && (
            <form
              onSubmit={handleStartSingle}
              className="space-y-4 rounded-2xl border border-slate-800 bg-slate-900/60 p-5"
            >
              <div className="grid gap-4 md:grid-cols-2">
                <div className="space-y-2">
                  <span className="text-xs font-medium text-slate-300">
                    {t("views.archive.outputMode")}
                  </span>
                  <div className="grid gap-2">
                    <button
                      type="button"
                      onClick={() => setEmitIso(false)}
                      className={`flex items-center gap-2 rounded-xl border px-3 py-2 text-left text-xs ${
                        !emitIso
                          ? "border-sky-500 bg-sky-500/15 text-sky-200"
                          : "border-slate-800 bg-slate-950 text-slate-300"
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
                      className={`flex items-center gap-2 rounded-xl border px-3 py-2 text-left text-xs ${
                        emitIso
                          ? "border-sky-500 bg-sky-500/15 text-sky-200"
                          : "border-slate-800 bg-slate-950 text-slate-300"
                      }`}
                    >
                      <Disc className="h-4 w-4 shrink-0" aria-hidden="true" />
                      <span>{t("views.archive.modeIso")}</span>
                    </button>
                  </div>
                </div>

                <div className="space-y-3">
                  <label className="block space-y-1 text-xs text-slate-300">
                    <span>{t("views.archive.presetLabel")}</span>
                    <select
                      value={preset}
                      onChange={(e) => setPreset(e.target.value as MediaPreset)}
                      className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
                    >
                      {PRESET_ORDER.map((p) => (
                        <option key={p} value={p}>
                          {t(`views.archive.presets.${p}`)}
                        </option>
                      ))}
                    </select>
                  </label>

                  {preset === "custom" && (
                    <label className="block space-y-1 text-xs text-slate-300">
                      <span>{t("views.archive.customMbLabel")}</span>
                      <input
                        type="number"
                        min={1}
                        value={customMb}
                        onChange={(e) => setCustomMb(Number(e.target.value) || 1)}
                        className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white"
                      />
                    </label>
                  )}
                </div>
              </div>

              <div className="grid gap-4 md:grid-cols-2">
                <label className="space-y-1 text-xs text-slate-300">
                  <span>{t("views.archive.outputDirLabel")}</span>
                  <input
                    required
                    value={outputDir}
                    onChange={(e) => setOutputDir(e.target.value)}
                    placeholder={t("views.archive.outputDirPlaceholder")}
                    className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-white placeholder:text-slate-500"
                  />
                </label>

                <label className="space-y-1 text-xs text-slate-300">
                  <span>{t("views.archive.compressionLabel", { level: compressionLevel })}</span>
                  <input
                    type="range"
                    min={1}
                    max={19}
                    value={compressionLevel}
                    onChange={(e) => setCompressionLevel(Number(e.target.value))}
                    className="mt-2 w-full accent-sky-500"
                  />
                </label>
              </div>

              <div className="space-y-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3">
                <label className="flex items-center gap-2 text-xs text-slate-200">
                  <input
                    type="checkbox"
                    checked={enableParity}
                    onChange={(e) => setEnableParity(e.target.checked)}
                    className="rounded border-slate-600 bg-slate-950 text-sky-500"
                  />
                  <span>{t("views.archive.parityEnable")}</span>
                </label>
                {enableParity && (
                  <label className="block space-y-1 text-xs text-slate-300">
                    <span>{t("views.archive.parityPct", { pct: parityPct })}</span>
                    <input
                      type="range"
                      min={5}
                      max={50}
                      step={5}
                      value={parityPct}
                      onChange={(e) => setParityPct(Number(e.target.value))}
                      className="w-full accent-sky-500"
                    />
                  </label>
                )}
              </div>

              <div className="space-y-2 rounded-xl border border-slate-800 bg-slate-950/60 p-3">
                <p className="text-xs font-medium text-slate-200">
                  {t("views.archive.extrasSectionTitle")}
                </p>
                <div className="flex flex-wrap gap-2">
                  <input
                    value={extraInput}
                    onChange={(e) => setExtraInput(e.target.value)}
                    placeholder={t("views.archive.extrasPlaceholder")}
                    className="min-w-56 flex-1 rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs text-white placeholder:text-slate-500"
                  />
                  <button
                    type="button"
                    onClick={handleAddExtra}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs font-medium text-slate-200 hover:border-sky-500"
                  >
                    <FilePlus2 className="h-3.5 w-3.5 text-sky-400" aria-hidden="true" />
                    {t("views.archive.extrasAddButton")}
                  </button>
                </div>
                {extraFiles.length === 0 ? (
                  <p className="text-[11px] text-slate-500">{t("views.archive.extrasEmpty")}</p>
                ) : (
                  <div className="flex flex-wrap gap-1.5">
                    {extraFiles.map((file) => (
                      <span
                        key={file}
                        className="inline-flex items-center gap-1 rounded-lg border border-sky-500/30 bg-sky-500/10 px-2.5 py-1 text-[11px] text-sky-200"
                      >
                        <span className="max-w-56 truncate">{file}</span>
                        <button
                          type="button"
                          onClick={() => setExtraFiles((prev) => prev.filter((f) => f !== file))}
                          aria-label={file}
                          className="text-sky-300 hover:text-white"
                        >
                          <X className="h-3 w-3" aria-hidden="true" />
                        </button>
                      </span>
                    ))}
                  </div>
                )}
              </div>

              <div className="flex flex-wrap items-center gap-3">
                <button
                  type="submit"
                  disabled={Boolean(activeJobId)}
                  className="rounded-xl bg-sky-500 px-5 py-2.5 text-xs font-semibold text-slate-950 disabled:opacity-50"
                >
                  {t("views.archive.startButton")}
                </button>
                {activeJobId && (
                  <button
                    type="button"
                    onClick={() => void cancelJob(activeJobId)}
                    className="inline-flex items-center gap-1.5 rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-2 text-xs text-rose-200"
                  >
                    <XCircle className="h-3.5 w-3.5" aria-hidden="true" />
                    {t("common.cancel")}
                  </button>
                )}
              </div>
            </form>
          )}
        </>
      )}

      {progress && activeJobId && (
        <div className="space-y-2 rounded-2xl border border-slate-800 bg-slate-900/70 p-4">
          <div className="flex justify-between text-xs text-slate-300">
            <span>{t("views.archive.progressPhase", { phase: progress.phase })}</span>
            <span>{pct}%</span>
          </div>
          <div className="h-2.5 w-full overflow-hidden rounded-full bg-slate-800">
            <div className="h-full bg-sky-500 transition-all" style={{ width: `${pct}%` }} />
          </div>
          <p className="truncate text-xs text-slate-400">
            {t("views.archive.progressStats", {
              processed: formatBytes(progress.bytesProcessed),
              total: formatBytes(progress.totalBytes),
              speed: formatBytes(progress.bytesPerSec),
              eta: progress.etaSeconds ?? 0,
            })}{" "}
            · {progress.currentFile}
          </p>
        </div>
      )}

      {error && (
        <div className="rounded-xl border border-rose-500/40 bg-rose-500/10 p-3 text-xs text-rose-300">
          {t("common.errorPrefix")}: {error}
        </div>
      )}

      {singleResult && (
        <div className="space-y-1 rounded-2xl border border-emerald-500/40 bg-emerald-500/10 p-4 text-xs text-emerald-200">
          <div className="flex items-center gap-2 font-semibold">
            <CheckCircle2 className="h-4 w-4 text-emerald-400" aria-hidden="true" />
            <span>{t("views.archive.completedTitle")}</span>
          </div>
          <p>
            {t("views.archive.completedBody", {
              volumes: singleResult.volumeCount,
              hash: singleResult.streamBlake3,
            })}
          </p>
        </div>
      )}

      {vaultResult && (
        <div className="space-y-1 rounded-2xl border border-emerald-500/40 bg-emerald-500/10 p-4 text-xs text-emerald-200">
          <div className="flex items-center gap-2 font-semibold">
            <CheckCircle2 className="h-4 w-4 text-emerald-400" aria-hidden="true" />
            <span>{t("views.archive.vaultCompletedTitle")}</span>
          </div>
          <p>
            {t("views.archive.vaultCompletedBody", {
              label: vaultResult.vaultLabel,
              count: vaultResult.totalGamesInVault,
              compressed: formatBytes(vaultResult.totalCompressedBytes),
            })}
          </p>
        </div>
      )}
    </div>
  );
}
