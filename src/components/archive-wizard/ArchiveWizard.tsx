import { Archive, ArrowLeft, Layers } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useTaskProgress } from "../../hooks/useTaskProgress";
import {
  cancelJob,
  IPC_EVENTS,
  isStoreArchivable,
  listStorageDevices,
  pickArchiveOutputDir,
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
  type StagedExtraItemDto,
  type StorageDeviceDto,
  type VaultBundlePlan,
  type VaultPackResult,
} from "../../types/ipc";
import { localizeBundleScenario } from "../../utils/i18nFormat";
import { ArchiveProgressPanel } from "./ArchiveProgressPanel";
import {
  computeEffectiveArchiveSizing,
  estimateParityBytes,
  evaluateSmartParityDefault,
  mergeLiveDevicesIntoBestFit,
  type SmartParityReason,
} from "./archiveSizing";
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
  onRefreshDevices,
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
  const compressionLevel = 6;
  const [enableParity, setEnableParity] = useState(false);
  const [parityPct, setParityPct] = useState(10);
  const [parityTouchedByUser, setParityTouchedByUser] = useState(false);
  const [parityAutoReason, setParityAutoReason] = useState<SmartParityReason | null>(null);
  const [stagedExtras, setStagedExtras] = useState<StagedExtraItemDto[]>([]);
  const [extraNotes, setExtraNotes] = useState<Record<string, string>>({});
  const [showAdvancedOptical, setShowAdvancedOptical] = useState(false);
  const [bestFit, setBestFit] = useState<BestFitRecommendation | null>(null);
  const [advising, setAdvising] = useState(false);
  const [refreshingDrives, setRefreshingDrives] = useState(false);
  const [liveDevicesOverride, setLiveDevicesOverride] = useState<StorageDeviceDto[] | null>(null);
  const [driveRefreshTick, setDriveRefreshTick] = useState(0);

  useEffect(() => {
    setLiveDevicesOverride(null);
  }, [devices]);

  const effectiveDevices = liveDevicesOverride ?? devices;

  const archivableGames = useMemo(
    () => games.filter((g) => isStoreArchivable(g.store)),
    [games],
  );

  const eligibleDevices = useMemo(
    () => effectiveDevices.filter((d) => d.eligibility === "eligible_removable"),
    [effectiveDevices],
  );
  const [vaultDriveMount, setVaultDriveMount] = useState("");
  const [vaultLabel, setVaultLabel] = useState(() => t("views.archive.vaultNamePlaceholder"));
  const [companionPlan, setCompanionPlan] = useState<VaultBundlePlan | null>(null);
  const [vaultPlan, setVaultPlan] = useState<VaultBundlePlan | null>(null);
  const [planningBundles, setPlanningBundles] = useState(false);
  const [planningCompanion, setPlanningCompanion] = useState(false);
  const [selectedVaultKeys, setSelectedVaultKeys] = useState<string[]>([]);
  const initializedVaultDriveRef = useRef<string | null>(null);

  const advisingProgress = useTaskProgress("advise_media", advising);
  const vaultProgress = useTaskProgress("plan_vault", planningBundles || planningCompanion);

  const [activeJobId, setActiveJobId] = useState<string | null>(null);
  const [cancelling, setCancelling] = useState(false);
  const [progress, setProgress] = useState<JobProgressEvent | null>(null);
  const [singleResult, setSingleResult] = useState<PackResult | null>(null);
  const [vaultResult, setVaultResult] = useState<VaultPackResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!vaultDriveMount && eligibleDevices.length > 0) {
      setVaultDriveMount(eligibleDevices[0].mountPath);
    }
  }, [eligibleDevices, vaultDriveMount]);

  const extrasTotalBytes = useMemo(
    () => stagedExtras.reduce((acc, item) => acc + item.sizeBytes, 0),
    [stagedExtras],
  );

  const effectiveSizing = useMemo(() => {
    if (!bestFit) return null;
    return computeEffectiveArchiveSizing(bestFit, extrasTotalBytes, enableParity, parityPct);
  }, [bestFit, extrasTotalBytes, enableParity, parityPct]);

  useEffect(() => {
    setBestFit(null);
    setCompanionPlan(null);
    setSingleResult(null);
    setError(null);
    setParityTouchedByUser(false);
    setParityAutoReason(null);
    setStagedExtras([]);
    setExtraNotes({});
    setEmitIso(false);
    setPreset("single_drive");
    setShowAdvancedOptical(false);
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
        const decision = evaluateSmartParityDefault(rec, 0, 10);
        setEnableParity(decision.autoEnable);
        setParityAutoReason(decision.reason);
        const recMount = rec.recommendedMountPath;
        if (recMount) {
          setOutputDir(joinArchiveSubdir(recMount, selectedGame.title));
          setVaultDriveMount(recMount);
        } else {
          const firstEligible = rec.candidates.find(
            (c) => c.volume.eligibility === "eligible_removable",
          );
          if (firstEligible) {
            setOutputDir(joinArchiveSubdir(firstEligible.volume.mountPath, selectedGame.title));
          }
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
  }, [selectedGame, compressionLevel, t]);

  useEffect(() => {
    if (!bestFit || parityTouchedByUser) return;
    const decision = evaluateSmartParityDefault(bestFit, extrasTotalBytes, 10);
    setEnableParity(decision.autoEnable);
    setParityAutoReason(decision.reason);
  }, [bestFit, extrasTotalBytes, parityTouchedByUser]);

  useEffect(() => {
    const recMount = effectiveSizing?.recommendedMountPath;
    if (!selectedGame || !recMount) {
      setCompanionPlan(null);
      setPlanningCompanion(false);
      return;
    }
    let cancelled = false;
    setPlanningCompanion(true);
    void planVaultBundles(
      recMount,
      gameKeyStr(selectedGame),
      compressionLevel,
      enableParity ? parityPct : null,
    )
      .then((bp) => {
        if (!cancelled) setCompanionPlan(bp);
      })
      .catch(() => {})
      .finally(() => {
        if (!cancelled) setPlanningCompanion(false);
      });
    return () => {
      cancelled = true;
    };
  }, [
    selectedGame,
    effectiveSizing?.recommendedMountPath,
    compressionLevel,
    enableParity,
    parityPct,
    driveRefreshTick,
  ]);

  useEffect(() => {
    if (wizardMode !== "vault" || !vaultDriveMount) return;
    let cancelled = false;
    setPlanningBundles(true);
    void planVaultBundles(
      vaultDriveMount,
      null,
      compressionLevel,
      enableParity ? parityPct : null,
    )
      .then((bp) => {
        if (cancelled) return;
        setVaultPlan(bp);
        if (bp.scenarios.length > 0 && initializedVaultDriveRef.current !== vaultDriveMount) {
          initializedVaultDriveRef.current = vaultDriveMount;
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
  }, [wizardMode, vaultDriveMount, compressionLevel, enableParity, parityPct, driveRefreshTick, t]);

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
          setCancelling(false);
          setActiveJobId(null);
          onArchivedSuccess();
        }
      },
    );
    void register<JobErrorPayload>(IPC_EVENTS.JOB_ERROR, (ev) => {
      if (ev.jobId === activeJobId) {
        setError(ev.error);
        setCancelling(false);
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

  async function handleRefreshDrives() {
    if (refreshingDrives) return;
    setRefreshingDrives(true);
    setError(null);
    try {
      let freshDevices: StorageDeviceDto[] | null = null;
      if (onRefreshDevices) {
        const res = await onRefreshDevices();
        if (Array.isArray(res)) {
          freshDevices = res;
        }
      }
      if (!freshDevices) {
        freshDevices = await listStorageDevices();
      }
      setLiveDevicesOverride(freshDevices);
      let nextRecMount: string | null = null;
      setBestFit((prev) => {
        if (!prev) return prev;
        const merged = mergeLiveDevicesIntoBestFit(prev, freshDevices);
        nextRecMount = merged.recommendedMountPath;
        return merged;
      });
      if (selectedGame && !emitIso && !outputDir.trim() && nextRecMount) {
        setOutputDir(joinArchiveSubdir(nextRecMount, selectedGame.title));
      }
      if (!vaultDriveMount) {
        const firstEligible = freshDevices.find((d) => d.eligibility === "eligible_removable");
        if (firstEligible) {
          setVaultDriveMount(firstEligible.mountPath);
        }
      }
      setDriveRefreshTick((n) => n + 1);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setRefreshingDrives(false);
    }
  }

  async function handleRunAdvisor() {
    if (!selectedGame) return;
    if (!selectedGame.installPath) {
      setError(t("views.archive.missingInstallPathError"));
      return;
    }
    setAdvising(true);
    setError(null);
    void onRefreshDevices?.();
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

  function handleChangeOutputMode(isIso: boolean) {
    setEmitIso(isIso);
    if (!isIso) {
      setPreset("single_drive");
      return;
    }
    if (preset === "single_drive") {
      const bestOptical = effectiveSizing?.recommendations.find(
        (r) => r.isOptical && !r.disabled,
      );
      setPreset(bestOptical?.preset ?? "bd50");
    }
  }

  async function handleBrowseOutputDir() {
    const picked = await pickArchiveOutputDir(outputDir.trim() || null);
    if (picked) {
      setOutputDir(picked);
    }
  }

  function handleToggleParity(enabled: boolean) {
    setParityTouchedByUser(true);
    setEnableParity(enabled);
  }

  function handleAddExtras(items: StagedExtraItemDto[]) {
    setStagedExtras((prev) => {
      const existing = new Set(prev.map((item) => item.path));
      const next = [...prev];
      for (const item of items) {
        if (!existing.has(item.path)) {
          existing.add(item.path);
          next.push(item);
        }
      }
      return next;
    });
  }

  function handleRemoveExtra(path: string) {
    setStagedExtras((prev) => prev.filter((item) => item.path !== path));
    setExtraNotes((prev) => {
      const next = { ...prev };
      delete next[path];
      return next;
    });
  }

  function handleClearExtras() {
    setStagedExtras([]);
    setExtraNotes({});
  }

  async function handleStartSingle(e: React.FormEvent) {
    e.preventDefault();
    if (!selectedGame || !isStoreArchivable(selectedGame.store)) return;
    const normalizedOut = outputDir.trim().toLowerCase();
    const selectedCand =
      !emitIso && normalizedOut && effectiveSizing
        ? effectiveSizing.candidates.find((c) =>
            normalizedOut.startsWith(c.volume.mountPath.toLowerCase()),
          )
        : undefined;
    if (
      !emitIso &&
      selectedCand &&
      selectedCand.volume.eligibility === "eligible_removable" &&
      !selectedCand.fitsSingleMedium
    ) {
      return;
    }
    setError(null);
    setSingleResult(null);
    setVaultResult(null);
    setProgress(null);
    setCancelling(false);
    const effectivePreset = emitIso ? (preset === "single_drive" ? "dvd5" : preset) : "single_drive";
    try {
      const started = await startArchiveJob({
        game: selectedGame,
        outputDir: outputDir.trim(),
        mediaPreset: effectivePreset,
        customVolumeBytes:
          emitIso && effectivePreset === "custom" ? customMb * 1024 * 1024 : undefined,
        compressionLevel,
        emitIso,
        parityRedundancyPct: enableParity ? parityPct : undefined,
        extraFiles:
          stagedExtras.length > 0 ? stagedExtras.map((item) => item.path) : undefined,
        extraNotes: Object.fromEntries(
          stagedExtras.filter((item) => extraNotes[item.path]?.trim()).map((item) => [item.path, extraNotes[item.path]]),
        ),
      });
      setActiveJobId(started.jobId);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleStartVault(e: React.FormEvent) {
    e.preventDefault();
    const chosenGames = archivableGames.filter((g) => selectedVaultKeys.includes(gameKeyStr(g)));
    const isVaultOverflow = Boolean(
      activeVaultDrive && selectedVaultEstBytes > activeVaultDrive.freeBytes,
    );
    if (chosenGames.length === 0 || !vaultDriveMount || isVaultOverflow) return;
    setError(null);
    setSingleResult(null);
    setVaultResult(null);
    setProgress(null);
    setCancelling(false);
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

  function handleCancelJob(id: string) {
    setCancelling(true);
    void cancelJob(id);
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
  const selectedVaultEstBytes = selectedVaultGames.reduce((acc, g) => {
    const mapped = estMap.get(gameKeyStr(g));
    if (mapped !== undefined) return acc + mapped;
    const baseEst = Math.round(g.sizeBytes * 0.85);
    const parityEst = enableParity ? estimateParityBytes(baseEst, parityPct) : 0;
    return acc + baseEst + parityEst;
  }, 0);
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
            initializedVaultDriveRef.current = null;
            setVaultDriveMount(mount);
            setSelectedVaultKeys([]);
          }}
          vaultLabel={vaultLabel}
          onChangeVaultLabel={setVaultLabel}
          planningBundles={planningBundles}
          planningProgress={vaultProgress}
          vaultPlan={vaultPlan}
          selectedVaultKeys={selectedVaultKeys}
          onToggleVaultKey={toggleVaultKey}
          onApplyScenario={handleApplyScenario}
          estMap={estMap}
          activeVaultDrive={activeVaultDrive}
          selectedVaultEstBytes={selectedVaultEstBytes}
          vaultUtilPct={vaultUtilPct}
          selectedVaultGamesCount={selectedVaultGames.length}
          enableParity={enableParity}
          onToggleParity={handleToggleParity}
          parityPct={parityPct}
          setParityPct={setParityPct}
          activeJobId={activeJobId}
          cancelling={cancelling}
          refreshingDrives={refreshingDrives}
          onRefreshDrives={() => void handleRefreshDrives()}
          onStartVault={handleStartVault}
          onCancelJob={handleCancelJob}
        />
      ) : (
        <DriveAndIsoSelector
          games={archivableGames}
          selectedGame={selectedGame}
          onSelectGame={onSelectGame}
          advising={advising}
          advisingProgress={advisingProgress}
          onRunAdvisor={() => void handleRunAdvisor()}
          bestFit={bestFit}
          effectiveSizing={effectiveSizing}
          emitIso={emitIso}
          onChangeOutputMode={handleChangeOutputMode}
          preset={preset}
          setPreset={setPreset}
          customMb={customMb}
          setCustomMb={setCustomMb}
          outputDir={outputDir}
          setOutputDir={setOutputDir}
          onBrowseOutputDir={handleBrowseOutputDir}
          enableParity={enableParity}
          onToggleParity={handleToggleParity}
          parityPct={parityPct}
          setParityPct={setParityPct}
          parityAutoReason={parityAutoReason}
          stagedExtras={stagedExtras}
          extraNotes={extraNotes}
          onChangeExtraNote={(path, note) => setExtraNotes((prev) => ({ ...prev, [path]: note }))}
          onAddExtras={handleAddExtras}
          onRemoveExtra={handleRemoveExtra}
          onClearExtras={handleClearExtras}
          showAdvancedOptical={showAdvancedOptical}
          setShowAdvancedOptical={setShowAdvancedOptical}
          companionScenarios={companionScenarios}
          companionPlan={companionPlan}
          planningCompanion={planningCompanion}
          companionProgress={vaultProgress}
          onApplyScenario={handleApplyScenario}
          activeJobId={activeJobId}
          cancelling={cancelling}
          refreshingDrives={refreshingDrives}
          onRefreshDrives={() => void handleRefreshDrives()}
          onStartSingle={(e) => void handleStartSingle(e)}
          onCancelJob={handleCancelJob}
        />
      )}

      {wizardMode === "vault" && (
        <p className="text-xs text-zinc-300">{t("views.archive.automaticCompression")}</p>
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
