import { Archive, ArrowLeft, FolderOpen, Layers } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useTaskProgress } from "../../hooks/useTaskProgress";
import {
  cancelJob,
  IPC_EVENTS,
  isStoreArchivable,
  inspectArchiveFolder,
  listStorageDevices,
  pickArchiveOutputDir,
  planVaultBundles,
  recommendBestFit,
  startArchiveJob,
  startVaultArchiveJob,
  subscribeEvent,
  suggestArchiveOutputDir,
  type BestFitRecommendation,
  type BundleScenario,
  type GameEntry,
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
import {
  buildBestFitCacheKey,
  buildGamesSignature,
  buildStorageSignature,
  buildVaultPlanCacheKey,
  createArchivePlannerCache,
  type ArchivePlannerCache,
} from "../../utils/archivePlannerCache";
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
import { SaveSelector, type SaveSelection } from "./SaveSelector";

export function ArchiveWizard({
  games,
  devices,
  archiveFolders,
  selectedGame,
  onRefreshDevices,
  onSelectGame,
  onBackToLibrary,
  onArchivedSuccess,
  jobController,
  plannerCache,
  plannerCacheVersion = 0,
}: ArchiveWizardProps) {
  const { t } = useTranslation();
  const tRef = useRef(t);
  tRef.current = t;
  const localPlannerCacheRef = useRef<ArchivePlannerCache | null>(null);
  if (!plannerCache && !localPlannerCacheRef.current) {
    localPlannerCacheRef.current = createArchivePlannerCache();
  }
  const activePlannerCache = plannerCache ?? localPlannerCacheRef.current!;

  const [wizardMode, setWizardMode] = useState<"single" | "vault">(
    () => jobController?.job?.kind ?? "single",
  );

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
  const [saveSelections, setSaveSelections] = useState<Record<string, SaveSelection>>({});
  const [showAdvancedOptical, setShowAdvancedOptical] = useState(false);
  const [bestFit, setBestFit] = useState<BestFitRecommendation | null>(null);
  const [advising, setAdvising] = useState(false);
  const [refreshingDrives, setRefreshingDrives] = useState(false);
  const [liveDevicesOverride, setLiveDevicesOverride] = useState<StorageDeviceDto[] | null>(null);
  const [driveRefreshTick, setDriveRefreshTick] = useState(0);
  const [folderTargets, setFolderTargets] = useState<StorageDeviceDto[]>([]);
  const [temporaryFolders, setTemporaryFolders] = useState<StorageDeviceDto[]>([]);
  const [singleFolder, setSingleFolder] = useState<StorageDeviceDto | null>(null);
  const manuallySelectedTarget = useRef(false);
  const targetSuggestionGenRef = useRef(0);
  const prevSelectedGameKeyRef = useRef<string | null>(null);
  const singleFolderRef = useRef<StorageDeviceDto | null>(null);
  singleFolderRef.current = singleFolder;

  function applySuggestedOutputDir(
    baseDir: string,
    game: GameEntry,
    underColdShelfSubdir: boolean,
    isManualSelection: boolean,
  ) {
    const gen = ++targetSuggestionGenRef.current;
    setOutputDir(joinArchiveSubdir(baseDir, game.title, game.store, underColdShelfSubdir));
    void suggestArchiveOutputDir(
      baseDir,
      game.store,
      game.title,
      game.storeAppId,
      underColdShelfSubdir,
    )
      .then((resolved) => {
        if (
          gen === targetSuggestionGenRef.current &&
          typeof resolved === "string" &&
          resolved.trim().length > 0 &&
          (isManualSelection || !manuallySelectedTarget.current)
        ) {
          setOutputDir(resolved);
        }
      })
      .catch(() => {});
  }

  useEffect(() => {
    let active = true;
    void Promise.all((archiveFolders ?? []).map(async (path) => {
      try {
        return await inspectArchiveFolder(path);
      } catch (err) {
        if (active) setLocalError(`${path}: ${err instanceof Error ? err.message : String(err)}`);
        return null;
      }
    })).then((folders) => {
      if (active) setFolderTargets(folders.filter((folder): folder is StorageDeviceDto => folder !== null));
    });
    return () => { active = false; };
  }, [archiveFolders]);

  useEffect(() => {
    setLiveDevicesOverride(null);
  }, [devices]);

  const effectiveDevices = liveDevicesOverride ?? devices;

  const archivableGames = useMemo(
    () => games.filter((g) => isStoreArchivable(g.store)),
    [games],
  );

  const eligibleDevices = useMemo(
    () => [
      ...effectiveDevices.filter((d) => d.eligibility === "eligible_removable"),
      ...folderTargets,
      ...temporaryFolders.filter((folder) => !folderTargets.some((f) => f.mountPath === folder.mountPath)),
    ],
    [effectiveDevices, folderTargets, temporaryFolders],
  );
  const storageSignature = useMemo(
    () => buildStorageSignature(effectiveDevices),
    [effectiveDevices],
  );
  const gamesSignature = useMemo(
    () => buildGamesSignature(archivableGames),
    [archivableGames],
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

  const [localActiveJobId, setLocalActiveJobId] = useState<string | null>(null);
  const [localCancelling, setLocalCancelling] = useState(false);
  const [localProgress, setLocalProgress] = useState<JobProgressEvent | null>(null);
  const [localSingleResult, setLocalSingleResult] = useState<PackResult | null>(null);
  const [localVaultResult, setLocalVaultResult] = useState<VaultPackResult | null>(null);
  const [localError, setLocalError] = useState<string | null>(null);

  const liftedJob = jobController?.job ?? null;
  const activeJobId = jobController
    ? liftedJob?.status === "running"
      ? liftedJob.jobId
      : null
    : localActiveJobId;
  const cancelling = jobController ? Boolean(liftedJob?.cancelling) : localCancelling;
  const progress = jobController ? (liftedJob?.progress ?? null) : localProgress;
  const singleResult = jobController ? (liftedJob?.singleResult ?? null) : localSingleResult;
  const vaultResult = jobController ? (liftedJob?.vaultResult ?? null) : localVaultResult;
  const error = jobController ? (localError ?? liftedJob?.error ?? null) : localError;

  useEffect(() => {
    if (liftedJob?.status === "running" && wizardMode !== liftedJob.kind) {
      setWizardMode(liftedJob.kind);
    }
  }, [liftedJob?.status, liftedJob?.kind, wizardMode]);

  useEffect(() => {
    if (!vaultDriveMount && eligibleDevices.length > 0) {
      setVaultDriveMount(eligibleDevices[0].mountPath);
    }
  }, [eligibleDevices, vaultDriveMount]);

  const extrasTotalBytes = useMemo(
    () => stagedExtras.reduce((acc, item) => acc + item.sizeBytes, 0)
      + (selectedGame ? (saveSelections[gameKeyStr(selectedGame)]?.items ?? []).reduce((acc, item) => acc + item.sizeBytes, 0) : 0),
    [stagedExtras, selectedGame, saveSelections],
  );

  const effectiveSizing = useMemo(() => {
    if (!bestFit) return null;
    return computeEffectiveArchiveSizing(bestFit, extrasTotalBytes, enableParity, parityPct);
  }, [bestFit, extrasTotalBytes, enableParity, parityPct]);

  useEffect(() => {
    setCompanionPlan(null);
    setLocalSingleResult(null);
    setLocalError(null);
    setParityTouchedByUser(false);
    setParityAutoReason(null);
    setStagedExtras([]);
    setExtraNotes({});
    setEmitIso(false);
    setPreset("single_drive");
    setShowAdvancedOptical(false);

    const nextKey = selectedGame ? gameKeyStr(selectedGame) : null;
    const prevKey = prevSelectedGameKeyRef.current;
    prevSelectedGameKeyRef.current = nextKey;
    if (prevKey !== nextKey) {
      targetSuggestionGenRef.current += 1;
      if (!selectedGame) {
        setSingleFolder(null);
        manuallySelectedTarget.current = false;
      } else if (prevKey !== null) {
        if (singleFolderRef.current) {
          applySuggestedOutputDir(singleFolderRef.current.mountPath, selectedGame, false, true);
        } else {
          manuallySelectedTarget.current = false;
        }
      }
    }

    if (!selectedGame) {
      setBestFit(null);
      setAdvising(false);
      return;
    }
    if (!selectedGame.installPath) {
      setBestFit(null);
      setAdvising(false);
      setLocalError(tRef.current("views.archive.missingInstallPathError"));
      return;
    }

    const applyRecommendation = (rec: BestFitRecommendation) => {
      setBestFit(rec);
      const decision = evaluateSmartParityDefault(rec, 0, 10);
      setEnableParity(decision.autoEnable);
      setParityAutoReason(decision.reason);
      const recMount = rec.recommendedMountPath;
      if (recMount && !manuallySelectedTarget.current) {
        applySuggestedOutputDir(recMount, selectedGame, true, false);
        setVaultDriveMount(recMount);
      } else if (!manuallySelectedTarget.current) {
        const firstEligible = rec.candidates.find(
          (c) => c.volume.eligibility === "eligible_removable",
        );
        if (firstEligible) {
          applySuggestedOutputDir(firstEligible.volume.mountPath, selectedGame, true, false);
        }
      }
    };

    const bestFitKey = buildBestFitCacheKey({
      game: selectedGame,
      compressionLevel,
      storageSignature,
    });
    const cached = activePlannerCache.getBestFit(bestFitKey);
    if (cached) {
      setAdvising(false);
      applyRecommendation(cached);
      return;
    }

    let cancelled = false;
    setBestFit(null);
    setAdvising(true);
    void activePlannerCache
      .getOrFetchBestFit(bestFitKey, () =>
        recommendBestFit(selectedGame.installPath, compressionLevel),
      )
      .then((rec) => {
        if (!cancelled) applyRecommendation(rec);
      })
      .catch((err) => {
        if (!cancelled) {
          setLocalError(err instanceof Error ? err.message : String(err));
        }
      })
      .finally(() => {
        if (!cancelled) setAdvising(false);
      });

    return () => {
      cancelled = true;
    };
  }, [selectedGame, compressionLevel, storageSignature, activePlannerCache, plannerCacheVersion]);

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

    const parityParam = enableParity ? parityPct : null;
    const companionKey = buildVaultPlanCacheKey({
      targetMountPath: recMount,
      anchorGameKey: gameKeyStr(selectedGame),
      compressionLevel,
      parityRedundancyPct: parityParam,
      storageSignature,
      gamesSignature,
    });
    const cached = activePlannerCache.getVaultPlan(companionKey);
    if (cached) {
      setCompanionPlan(cached);
      setPlanningCompanion(false);
      return;
    }

    let cancelled = false;
    setPlanningCompanion(true);
    void activePlannerCache
      .getOrFetchVaultPlan(companionKey, () =>
        planVaultBundles(
          recMount,
          gameKeyStr(selectedGame),
          compressionLevel,
          parityParam,
        ),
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
    storageSignature,
    gamesSignature,
    activePlannerCache,
    plannerCacheVersion,
  ]);

  useEffect(() => {
    if (wizardMode !== "vault" || !vaultDriveMount) return;

    const applyVaultPlan = (bp: VaultBundlePlan) => {
      setVaultPlan(bp);
      if (bp.scenarios.length > 0 && initializedVaultDriveRef.current !== vaultDriveMount) {
        initializedVaultDriveRef.current = vaultDriveMount;
        const top = bp.scenarios[0];
        const localized = localizeBundleScenario(tRef.current, top, bp.targetLabel);
        setSelectedVaultKeys(top.games.map((g) => gameKeyStr(g.game)));
        setVaultLabel(localized.suggestedVaultLabel);
      }
    };

    const parityParam = enableParity ? parityPct : null;
    const vaultKey = buildVaultPlanCacheKey({
      targetMountPath: vaultDriveMount,
      anchorGameKey: null,
      compressionLevel,
      parityRedundancyPct: parityParam,
      storageSignature,
      gamesSignature,
    });
    const cached = activePlannerCache.getVaultPlan(vaultKey);
    if (cached) {
      applyVaultPlan(cached);
      setPlanningBundles(false);
      return;
    }

    let cancelled = false;
    setPlanningBundles(true);
    void activePlannerCache
      .getOrFetchVaultPlan(vaultKey, () =>
        planVaultBundles(vaultDriveMount, null, compressionLevel, parityParam),
      )
      .then((bp) => {
        if (!cancelled) applyVaultPlan(bp);
      })
      .catch(() => {})
      .finally(() => {
        if (!cancelled) setPlanningBundles(false);
      });

    return () => {
      cancelled = true;
    };
  }, [
    wizardMode,
    vaultDriveMount,
    compressionLevel,
    enableParity,
    parityPct,
    driveRefreshTick,
    storageSignature,
    gamesSignature,
    activePlannerCache,
    plannerCacheVersion,
  ]);

  useEffect(() => {
    if (jobController || !localActiveJobId) return;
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
      if (ev.jobId === localActiveJobId) setLocalProgress(ev);
    });
    void register<JobFinishedPayload<PackResult | VaultPackResult>>(
      IPC_EVENTS.JOB_FINISHED,
      (ev) => {
        if (ev.jobId === localActiveJobId) {
          if (isPackResult(ev.result)) {
            setLocalSingleResult(ev.result);
          } else {
            setLocalVaultResult(ev.result);
          }
          setLocalCancelling(false);
          setLocalActiveJobId(null);
          onArchivedSuccess();
        }
      },
    );
    void register<JobErrorPayload>(IPC_EVENTS.JOB_ERROR, (ev) => {
      if (ev.jobId === localActiveJobId) {
        setLocalError(ev.error);
        setLocalCancelling(false);
        setLocalActiveJobId(null);
      }
    });

    return () => {
      disposed = true;
      for (const un of unlisteners) {
        un();
      }
    };
  }, [jobController, localActiveJobId, onArchivedSuccess]);

  async function handleRefreshDrives() {
    if (refreshingDrives) return;
    setRefreshingDrives(true);
    setLocalError(null);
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
      const nextStorageSig = buildStorageSignature(freshDevices);
      setLiveDevicesOverride(freshDevices);
      let nextRecMount: string | null = null;
      setBestFit((prev) => {
        if (!prev) return prev;
        const merged = mergeLiveDevicesIntoBestFit(prev, freshDevices);
        nextRecMount = merged.recommendedMountPath;
        if (selectedGame) {
          const nextKey = buildBestFitCacheKey({
            game: selectedGame,
            compressionLevel,
            storageSignature: nextStorageSig,
          });
          activePlannerCache.setBestFit(nextKey, merged);
        }
        return merged;
      });
      if (selectedGame && !emitIso && !outputDir.trim() && nextRecMount) {
        applySuggestedOutputDir(nextRecMount, selectedGame, true, false);
      }
      if (!vaultDriveMount) {
        const firstEligible = freshDevices.find((d) => d.eligibility === "eligible_removable");
        if (firstEligible) {
          setVaultDriveMount(firstEligible.mountPath);
        }
      }
      activePlannerCache.invalidateVaultPlans();
      setDriveRefreshTick((n) => n + 1);
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : String(err));
    } finally {
      setRefreshingDrives(false);
    }
  }

  async function handleRunAdvisor() {
    if (!selectedGame) return;
    if (!selectedGame.installPath) {
      setLocalError(t("views.archive.missingInstallPathError"));
      return;
    }
    setAdvising(true);
    setLocalError(null);
    void onRefreshDevices?.();
    try {
      const bestFitKey = buildBestFitCacheKey({
        game: selectedGame,
        compressionLevel,
        storageSignature,
      });
      const rec = await activePlannerCache.getOrFetchBestFit(
        bestFitKey,
        () => recommendBestFit(selectedGame.installPath, compressionLevel),
        true,
      );
      setBestFit(rec);
      if (rec.recommendedMountPath && !emitIso && !manuallySelectedTarget.current) {
        applySuggestedOutputDir(rec.recommendedMountPath, selectedGame, true, false);
      }
      activePlannerCache.invalidateVaultPlans();
      setDriveRefreshTick((n) => n + 1);
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : String(err));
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
    setLocalVaultResult(null);
    if (jobController && liftedJob?.status !== "running") {
      jobController.onClearFinished();
    }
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
    try {
      const picked = await pickArchiveOutputDir(outputDir.trim() || null);
      if (picked) {
        targetSuggestionGenRef.current += 1;
        if (!emitIso) {
          const folder = await inspectArchiveFolder(picked);
          manuallySelectedTarget.current = true;
          setSingleFolder(folder);
        }
        setOutputDir(picked);
      }
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleBrowseVaultFolder() {
    try {
      const picked = await pickArchiveOutputDir(vaultDriveMount || null);
      if (!picked) return;
      const folder = await inspectArchiveFolder(picked);
      manuallySelectedTarget.current = true;
      setTemporaryFolders((current) => [...current.filter((f) => f.mountPath !== folder.mountPath), folder]);
      initializedVaultDriveRef.current = null;
      setVaultDriveMount(folder.mountPath);
      setSelectedVaultKeys([]);
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : String(err));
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
    const saves = saveSelections[gameKeyStr(selectedGame)];
    if (saves?.items.length && !saves.confirmed) {
      setLocalError(t("saveProtection.confirmRequired"));
      return;
    }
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
    if (!emitIso && singleFolder && effectiveSizing &&
        effectiveSizing.requiredBytesWithMargin > singleFolder.freeBytes) {
      setLocalError(t("views.archive.tooSmallDrive"));
      return;
    }
    setLocalError(null);
    setLocalSingleResult(null);
    setLocalVaultResult(null);
    setLocalProgress(null);
    setLocalCancelling(false);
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
        preserveMissing: !emitIso && singleFolder !== null,
        parityRedundancyPct: enableParity ? parityPct : undefined,
        extraFiles:
          stagedExtras.length > 0 ? stagedExtras.map((item) => item.path) : undefined,
        extraNotes: Object.fromEntries(
          stagedExtras.filter((item) => extraNotes[item.path]?.trim()).map((item) => [item.path, extraNotes[item.path]]),
        ),
        savePaths: saves?.items.map((item) => item.path),
      });
      if (jobController) {
        jobController.onJobStarted({
          jobId: started.jobId,
          kind: "single",
          label: selectedGame.title,
          game: selectedGame,
        });
      } else {
        setLocalActiveJobId(started.jobId);
      }
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleStartVault(e: React.FormEvent) {
    e.preventDefault();
    const chosenGames = archivableGames.filter((g) => selectedVaultKeys.includes(gameKeyStr(g)));
    const isVaultOverflow = Boolean(
      activeVaultDrive && selectedVaultEstBytes > activeVaultDrive.freeBytes,
    );
    if (chosenGames.length === 0 || !vaultDriveMount || isVaultOverflow) return;
    if (chosenGames.some((game) => {
      const selection = saveSelections[gameKeyStr(game)];
      return selection?.items.length && !selection.confirmed;
    })) {
      setLocalError(t("saveProtection.confirmRequired"));
      return;
    }
    setLocalError(null);
    setLocalSingleResult(null);
    setLocalVaultResult(null);
    setLocalProgress(null);
    setLocalCancelling(false);
    const resolvedVaultLabel = vaultLabel.trim() || t("views.archive.defaultVaultLabel");
    try {
      const started = await startVaultArchiveJob({
        vaultRoot: joinVaultRoot(vaultDriveMount, vaultLabel),
        targetBase: vaultDriveMount,
        preserveMissing: [...folderTargets, ...temporaryFolders].some(
          (folder) => folder.mountPath === vaultDriveMount,
        ),
        vaultLabel: resolvedVaultLabel,
        games: chosenGames,
        compressionLevel,
        parityRedundancyPct: enableParity ? parityPct : undefined,
        savePaths: Object.fromEntries(chosenGames.map((game) => [
          gameKeyStr(game), (saveSelections[gameKeyStr(game)]?.items ?? []).map((item) => item.path),
        ])),
      });
      if (jobController) {
        jobController.onJobStarted({
          jobId: started.jobId,
          kind: "vault",
          label: resolvedVaultLabel,
          game: null,
        });
      } else {
        setLocalActiveJobId(started.jobId);
      }
    } catch (err) {
      setLocalError(err instanceof Error ? err.message : String(err));
    }
  }

  function handleCancelJob(id: string) {
    if (jobController) {
      jobController.onCancelJob(id);
    } else {
      setLocalCancelling(true);
      void cancelJob(id);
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
  const selectedVaultEstBytes = selectedVaultGames.reduce((acc, g) => {
    const mapped = estMap.get(gameKeyStr(g));
    const saves = (saveSelections[gameKeyStr(g)]?.items ?? []).reduce((sum, item) => sum + item.sizeBytes, 0);
    if (mapped !== undefined) return acc + mapped + saves;
    const baseEst = Math.round(g.sizeBytes * 0.85);
    const parityEst = enableParity ? estimateParityBytes(baseEst, parityPct) : 0;
    return acc + baseEst + parityEst + saves;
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
        <div className="flex rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-1">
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
          className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-1.5 text-xs font-medium text-zinc-200 hover:border-amber-400"
        >
          <ArrowLeft className="h-3.5 w-3.5" aria-hidden="true" />
          {t("views.archive.backToLibraryButton")}
        </button>
      </div>

      {(activeJobId || singleResult || vaultResult || error) && (
        <ArchiveProgressPanel
          activeJobId={activeJobId}
          jobLabel={liftedJob?.label ?? selectedGame?.title ?? null}
          cancelling={cancelling}
          onCancelJob={handleCancelJob}
          progress={progress}
          error={error}
          singleResult={singleResult}
          vaultResult={vaultResult}
        />
      )}

      {wizardMode === "vault" ? (
        <>
        {selectedVaultGames.map((game) => <SaveSelector key={gameKeyStr(game)} game={game}
          selection={saveSelections[gameKeyStr(game)] ?? { items: [], confirmed: false }}
          onChange={(selection) => setSaveSelections((current) => ({ ...current, [gameKeyStr(game)]: selection }))}
          disabled={Boolean(activeJobId)} />)}
        <button type="button" onClick={() => void handleBrowseVaultFolder()}
          className="rounded border border-amber-500/40 px-3 py-2 text-sm text-amber-200">
          {t("views.archive.chooseFolder")}
        </button>
        <VaultPlannerPanel
          games={archivableGames}
          eligibleDevices={eligibleDevices}
          vaultDriveMount={vaultDriveMount}
          onChangeVaultDriveMount={(mount) => {
            initializedVaultDriveRef.current = null;
            manuallySelectedTarget.current = true;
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
        </>
      ) : (
        <>
        {selectedGame && <SaveSelector key={gameKeyStr(selectedGame)} game={selectedGame}
          selection={saveSelections[gameKeyStr(selectedGame)] ?? { items: [], confirmed: false }}
          onChange={(selection) => setSaveSelections((current) => ({ ...current, [gameKeyStr(selectedGame)]: selection }))}
          disabled={Boolean(activeJobId)} />}
        {folderTargets.length > 0 && (
          <section className="space-y-2 rounded-md border border-white/10 p-4">
            <p className="text-sm text-zinc-300">{t("views.archive.savedFolders")}</p>
            {folderTargets.map((folder) => (
              <button key={folder.mountPath} type="button"
                onClick={() => {
                  manuallySelectedTarget.current = true;
                  setSingleFolder(folder);
                  setEmitIso(false);
                  if (selectedGame) {
                    applySuggestedOutputDir(folder.mountPath, selectedGame, false, true);
                  } else {
                    targetSuggestionGenRef.current += 1;
                    setOutputDir(folder.mountPath);
                  }
                }}
                className="mr-2 mb-1 inline-flex cursor-pointer items-center gap-2 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3 py-2 text-xs text-zinc-200 transition-all duration-150 hover:-translate-y-0.5 hover:border-amber-400 hover:bg-amber-500/10 hover:text-white hover:shadow-lg hover:shadow-amber-500/10 active:translate-y-0 active:scale-95 focus-visible:outline focus-visible:outline-2 focus-visible:outline-amber-400">
                <FolderOpen className="h-4 w-4 text-amber-400" aria-hidden="true" />
                {folder.mountPath}
              </button>
            ))}
          </section>
        )}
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
          selectedFolder={singleFolder}
          setOutputDir={(path) => {
            targetSuggestionGenRef.current += 1;
            manuallySelectedTarget.current = true;
            setSingleFolder(null);
            setOutputDir(path);
          }}
          onSelectDriveTarget={(mountPath) => {
            manuallySelectedTarget.current = true;
            setSingleFolder(null);
            if (selectedGame) {
              applySuggestedOutputDir(mountPath, selectedGame, true, true);
            }
          }}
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
        </>
      )}

      {wizardMode === "vault" && (
        <p className="text-xs text-zinc-300">{t("views.archive.automaticCompression")}</p>
      )}
    </div>
  );
}
