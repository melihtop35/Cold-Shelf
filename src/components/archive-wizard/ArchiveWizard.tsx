import { Archive, ArrowLeft, Layers } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  cancelJob,
  IPC_EVENTS,
  isStoreArchivable,
  planVaultBundles,
  recommendBestFit,
  startArchiveJob,
  startVaultArchiveJob,
  subscribeEvent,
  type BestFitRecommendation,
  type BundleScenario,
  type JobErrorPayload,
  type JobFinishedPayload,
  type JobProgressEvent,
  type MediaPreset,
  type PackResult,
  type VaultBundlePlan,
  type VaultPackResult,
} from "../../types/ipc";
import { localizeBundleScenario } from "../../utils/i18nFormat";
import { ArchiveProgressPanel } from "./ArchiveProgressPanel";
import { DriveAndIsoSelector } from "./DriveAndIsoSelector";
import {
  gameKeyStr,
  isPackResult,
  joinArchiveSubdir,
  joinVaultRoot,
  type ArchiveWizardProps,
} from "./types";
import { VaultPlannerPanel } from "./VaultPlannerPanel";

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
  const [wizardMode, setWizardMode] = useState<"single" | "vault">("single");

  const [outputDir, setOutputDir] = useState("");
  const [emitIso, setEmitIso] = useState(false);
  const [preset, setPreset] = useState<MediaPreset>("single_drive");
  const [customMb, setCustomMb] = useState(4400);
  const [compressionLevel, setCompressionLevel] = useState(defaultCompressionLevel);
  const [enableParity, setEnableParity] = useState(false);
  const [parityPct, setParityPct] = useState(15);
  const [extraFiles, setExtraFiles] = useState<string[]>([]);
  const [bestFit, setBestFit] = useState<BestFitRecommendation | null>(null);
  const [advising, setAdvising] = useState(false);

  const archivableGames = useMemo(
    () => games.filter((g) => isStoreArchivable(g.store)),
    [games],
  );

  const eligibleDevices = useMemo(
    () => devices.filter((d) => d.eligibility === "eligible_removable"),
    [devices],
  );
  const [vaultDriveMount, setVaultDriveMount] = useState("");
  const [vaultLabel, setVaultLabel] = useState(() => t("views.archive.vaultNamePlaceholder"));
  const [companionPlan, setCompanionPlan] = useState<VaultBundlePlan | null>(null);
  const [vaultPlan, setVaultPlan] = useState<VaultBundlePlan | null>(null);
  const [planningBundles, setPlanningBundles] = useState(false);
  const [selectedVaultKeys, setSelectedVaultKeys] = useState<string[]>([]);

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
          const localized = localizeBundleScenario(t, top, bp.targetLabel);
          setSelectedVaultKeys(top.games.map((g) => gameKeyStr(g.game)));
          setVaultLabel(localized.suggestedVaultLabel);
        }
      })
      .catch(() => {})
      .finally(() => {
        if (!cancelled) setPlanningBundles(false);
      });

    return () => {
      cancelled = true;
    };
  }, [wizardMode, vaultDriveMount, compressionLevel, selectedVaultKeys.length, t]);

  useEffect(() => {
    if (!activeJobId) return;
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    const register = async <T,>(event: string, cb: (payload: T) => void) => {
      const un = await subscribeEvent<T>(event, (payload) => {
        if (!disposed) cb(payload);
      });
      if (disposed) {
        un();
      } else {
        unlisteners.push(un);
      }
    };

    void register<JobProgressEvent>(IPC_EVENTS.ARCHIVE_PROGRESS, (ev) => {
      if (ev.jobId === activeJobId) setProgress(ev);
    });
    void register<JobFinishedPayload<PackResult | VaultPackResult>>(
      IPC_EVENTS.JOB_FINISHED,
      (ev) => {
        if (ev.jobId === activeJobId) {
          if (isPackResult(ev.result)) {
            setSingleResult(ev.result);
          } else {
            setVaultResult(ev.result);
          }
          setActiveJobId(null);
          onArchivedSuccess();
        }
      },
    );
    void register<JobErrorPayload>(IPC_EVENTS.JOB_ERROR, (ev) => {
      if (ev.jobId === activeJobId) {
        setError(ev.error);
        setActiveJobId(null);
      }
    });

    return () => {
      disposed = true;
      for (const un of unlisteners) {
        un();
      }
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
    const localized = localizeBundleScenario(t, scenario, vaultPlan?.targetLabel);
    setVaultLabel(localized.suggestedVaultLabel);
    setSelectedVaultKeys(scenario.games.map((g) => gameKeyStr(g.game)));
    setVaultResult(null);
  }

  function toggleVaultKey(key: string) {
    setSelectedVaultKeys((prev) =>
      prev.includes(key) ? prev.filter((k) => k !== key) : [...prev, key],
    );
  }

  async function handleStartSingle(e: React.FormEvent) {
    e.preventDefault();
    if (!selectedGame || !isStoreArchivable(selectedGame.store)) return;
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
    const chosenGames = archivableGames.filter((g) => selectedVaultKeys.includes(gameKeyStr(g)));
    if (chosenGames.length === 0 || !vaultDriveMount) return;
    setError(null);
    setSingleResult(null);
    setVaultResult(null);
    setProgress(null);
    try {
      const started = await startVaultArchiveJob({
        vaultRoot: joinVaultRoot(vaultDriveMount, vaultLabel),
        vaultLabel: vaultLabel.trim() || t("views.archive.defaultVaultLabel"),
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
    () => archivableGames.filter((g) => selectedVaultKeys.includes(gameKeyStr(g))),
    [archivableGames, selectedVaultKeys],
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

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex rounded-sm border border-white/10 bg-[#090A0D] p-1">
          <button
            type="button"
            onClick={() => setWizardMode("single")}
            className={`inline-flex items-center gap-1.5 rounded-sm px-3.5 py-1.5 text-xs font-bold transition-colors ${
              wizardMode === "single"
                ? "bg-amber-500 text-zinc-950"
                : "text-zinc-400 hover:text-white"
            }`}
          >
            <Archive className="h-3.5 w-3.5" aria-hidden="true" />
            {t("views.archive.modeSingle")}
          </button>
          <button
            type="button"
            onClick={() => setWizardMode("vault")}
            className={`inline-flex items-center gap-1.5 rounded-sm px-3.5 py-1.5 text-xs font-bold transition-colors ${
              wizardMode === "vault"
                ? "bg-amber-500 text-zinc-950"
                : "text-zinc-400 hover:text-white"
            }`}
          >
            <Layers className="h-3.5 w-3.5" aria-hidden="true" />
            {t("views.archive.modeVault")}
          </button>
        </div>

        <button
          type="button"
          onClick={onBackToLibrary}
          className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[#181B22] px-3 py-1.5 text-xs font-medium text-zinc-200 hover:border-amber-400"
        >
          <ArrowLeft className="h-3.5 w-3.5" aria-hidden="true" />
          {t("views.archive.backToLibraryButton")}
        </button>
      </div>

      {wizardMode === "vault" ? (
        <VaultPlannerPanel
          games={archivableGames}
          eligibleDevices={eligibleDevices}
          vaultDriveMount={vaultDriveMount}
          onChangeVaultDriveMount={(mount) => {
            setVaultDriveMount(mount);
            setSelectedVaultKeys([]);
          }}
          vaultLabel={vaultLabel}
          onChangeVaultLabel={setVaultLabel}
          planningBundles={planningBundles}
          vaultPlan={vaultPlan}
          selectedVaultKeys={selectedVaultKeys}
          onToggleVaultKey={toggleVaultKey}
          onApplyScenario={handleApplyScenario}
          estMap={estMap}
          activeVaultDrive={activeVaultDrive}
          selectedVaultEstBytes={selectedVaultEstBytes}
          vaultUtilPct={vaultUtilPct}
          selectedVaultGamesCount={selectedVaultGames.length}
          activeJobId={activeJobId}
          onStartVault={handleStartVault}
          onCancelJob={(id) => void cancelJob(id)}
        />
      ) : (
        <DriveAndIsoSelector
          games={archivableGames}
          selectedGame={selectedGame}
          onSelectGame={onSelectGame}
          advising={advising}
          onRunAdvisor={() => void handleRunAdvisor()}
          bestFit={bestFit}
          emitIso={emitIso}
          setEmitIso={setEmitIso}
          preset={preset}
          setPreset={setPreset}
          customMb={customMb}
          setCustomMb={setCustomMb}
          outputDir={outputDir}
          setOutputDir={setOutputDir}
          compressionLevel={compressionLevel}
          setCompressionLevel={setCompressionLevel}
          enableParity={enableParity}
          setEnableParity={setEnableParity}
          parityPct={parityPct}
          setParityPct={setParityPct}
          extraFiles={extraFiles}
          onAddExtra={(file) =>
            setExtraFiles((prev) => (prev.includes(file) ? prev : [...prev, file]))
          }
          onRemoveExtra={(file) =>
            setExtraFiles((prev) => prev.filter((f) => f !== file))
          }
          companionScenarios={companionScenarios}
          companionPlan={companionPlan}
          onApplyScenario={handleApplyScenario}
          activeJobId={activeJobId}
          onStartSingle={(e) => void handleStartSingle(e)}
          onCancelJob={(id) => void cancelJob(id)}
        />
      )}

      <ArchiveProgressPanel
        activeJobId={activeJobId}
        progress={progress}
        error={error}
        singleResult={singleResult}
        vaultResult={vaultResult}
      />
    </div>
  );
}
