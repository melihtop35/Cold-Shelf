import { ArrowLeft, Box, CheckCircle2, ExternalLink, FolderOpen, Layers, Printer, Save, Sparkles } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { MiniProgressBar } from "../MiniProgressBar";
import {
  cacheRemoteMediaAsset,
  defaultPrintOutputDir,
  deletePrintDesign,
  exportBoxArtPdf,
  exportCaseStl,
  extractBoxArtPalette,
  fetchGameMediaGallery,
  generateQrMatrix,
  listSavedPrintDesigns,
  nextCatalogNumber,
  openPathInOs,
  resolveSingleGameMetadata,
  revealPathInFolder,
  savePrintDesign,
  saveUploadedMediaAsset,
  setGameArtworkSlot,
  type BoxArtDesign,
  type BoxArtExportResult,
  type GameRichMetadata,
  type MediaAssetKind,
  type MediaAssetOption,
  type PaletteMode,
  type QrMatrixDto,
  type SavedPrintDesign,
  type StlExportMode,
  type StlExportResult,
  type UnifiedGameEntry,
} from "../../types/ipc";
import { resolveCachedImageDataUrl } from "../../utils/artworkCache";
import { BoxArtSvgCanvas } from "./BoxArtSvgCanvas";
import { CustomizationInspector, type InspectorTab } from "./CustomizationInspector";
import { GamePickerSidebar } from "./GamePickerSidebar";
import { SavedDesignsGallery } from "./SavedDesignsGallery";
import { galleryKindForSlot } from "./inspector/ArtworkFramingControls";
import {
  buildAutoDesign,
  normalizeBoxArtDesign,
  patchSlotImagePath,
  presetPaletteForMode,
  type ImageSlotId,
} from "./templates";

interface PrintStudioViewProps {
  games: UnifiedGameEntry[];
  defaultOutputDir?: string;
  initialGame?: UnifiedGameEntry | null;
  initialDesignId?: string | null;
  onReturnToShelf?: () => void;
  onDesignsChanged?: () => void;
  onGameMetadataResolved?: (meta: GameRichMetadata) => void;
}

const MAX_HISTORY = 40;

export function PrintStudioView({
  games,
  defaultOutputDir,
  initialGame,
  initialDesignId,
  onReturnToShelf,
  onDesignsChanged,
  onGameMetadataResolved,
}: PrintStudioViewProps) {
  const { t } = useTranslation();

  const [sidebarTab, setSidebarTab] = useState<"games" | "saved">("games");
  const [inspectorTab, setInspectorTab] = useState<InspectorTab>("style");
  const [activeSlot, setActiveSlot] = useState<ImageSlotId>("cover");
  const [selectedGame, setSelectedGame] = useState<UnifiedGameEntry | null>(
    initialGame ?? games[0] ?? null,
  );
  const [catalogNumber, setCatalogNumber] = useState("#001");
  const [outputDir, setOutputDir] = useState(defaultOutputDir || "");
  const [design, setDesign] = useState<BoxArtDesign>(() =>
    buildAutoDesign(initialGame ?? games[0] ?? null, "#001"),
  );
  const [historyPast, setHistoryPast] = useState<BoxArtDesign[]>([]);
  const [historyFuture, setHistoryFuture] = useState<BoxArtDesign[]>([]);

  const [savedDesigns, setSavedDesigns] = useState<SavedPrintDesign[]>([]);
  const [slotUrls, setSlotUrls] = useState<Partial<Record<ImageSlotId, string | null>>>({});
  const [isLandscapeCover, setIsLandscapeCover] = useState(false);
  const [qrMatrix, setQrMatrix] = useState<QrMatrixDto | null>(null);

  const [galleryAssets, setGalleryAssets] = useState<MediaAssetOption[]>([]);
  const [galleryLoading, setGalleryLoading] = useState(false);
  const harvestedGameRef = useRef<string>("");
  const selectedGameKeyRef = useRef("");
  selectedGameKeyRef.current = selectedGame ? `${selectedGame.store}:${selectedGame.storeAppId}` : "";

  const [hydrating, setHydrating] = useState(false);
  const [busy, setBusy] = useState(false);
  const [stlMode, setStlMode] = useState<StlExportMode>("snap_in_adapter");
  const [lastStlExport, setLastStlExport] = useState<StlExportResult | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [lastExport, setLastExport] = useState<BoxArtExportResult | null>(null);

  const designRef = useRef(design);
  designRef.current = design;
  const savedDesignsRef = useRef<SavedPrintDesign[]>(savedDesigns);
  savedDesignsRef.current = savedDesigns;
  const savedDesignsLoadedRef = useRef(false);

  const refreshSavedDesigns = useCallback(async () => {
    try {
      const list = await listSavedPrintDesigns();
      savedDesignsLoadedRef.current = true;
      savedDesignsRef.current = list;
      setSavedDesigns(list);
      return list;
    } catch {
      return savedDesignsRef.current;
    }
  }, []);

  useEffect(() => {
    void refreshSavedDesigns();
    void nextCatalogNumber().then((cat) => setCatalogNumber(cat));
    if (defaultOutputDir) {
      setOutputDir(defaultOutputDir);
    } else {
      void defaultPrintOutputDir().then((dir) => setOutputDir(dir));
    }
  }, [defaultOutputDir, refreshSavedDesigns]);

  const applyDesignChange = useCallback(
    (patch: Partial<BoxArtDesign>, commitHistory = true) => {
      setDesign((prev) => {
        const hasKeys = Object.keys(patch).length > 0;
        const next = hasKeys ? { ...prev, ...patch } : prev;
        if (commitHistory && hasKeys) {
          setHistoryPast((past) => [...past.slice(-(MAX_HISTORY - 1)), prev]);
          setHistoryFuture([]);
        }
        return next;
      });
    },
    [],
  );

  const handleUndo = useCallback(() => {
    setHistoryPast((past) => {
      if (past.length === 0) return past;
      const previous = past[past.length - 1];
      setHistoryFuture((fut) => [designRef.current, ...fut.slice(0, MAX_HISTORY - 1)]);
      setDesign(previous);
      return past.slice(0, -1);
    });
  }, []);

  const handleRedo = useCallback(() => {
    setHistoryFuture((fut) => {
      if (fut.length === 0) return fut;
      const next = fut[0];
      setHistoryPast((past) => [...past.slice(-(MAX_HISTORY - 1)), designRef.current]);
      setDesign(next);
      return fut.slice(1);
    });
  }, []);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") {
        e.preventDefault();
        if (e.shiftKey) {
          handleRedo();
        } else {
          handleUndo();
        }
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "y") {
        e.preventDefault();
        handleRedo();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleUndo, handleRedo]);

  const hydrateForGame = useCallback(
    async (
      game: UnifiedGameEntry,
      keepTemplate = true,
      options?: { preferredDesignId?: string | null; preferSaved?: boolean },
    ) => {
      const key = `${game.store}:${game.storeAppId}`;
      const preferSaved = options?.preferSaved ?? true;
      selectedGameKeyRef.current = key;
      harvestedGameRef.current = "";
      setSelectedGame(game);
      setGalleryAssets(game.metadata?.galleryAssets ?? []);
      setGalleryLoading(false);
      setHydrating(false);
      setError(null);
      setStatusMessage(null);
      setHistoryPast([]);
      setHistoryFuture([]);

      let enrichedMeta = game.metadata ?? null;
      const missingCoreInfo =
        !enrichedMeta ||
        !enrichedMeta.coverPath ||
        !enrichedMeta.description ||
        !enrichedMeta.developer;

      let hydratedGame = game;
      if (missingCoreInfo) {
        setHydrating(true);
        try {
          enrichedMeta = await resolveSingleGameMetadata(
            game.title,
            game.store,
            game.storeAppId,
            game.installPath,
          );
          if (selectedGameKeyRef.current !== key) return;
          hydratedGame = { ...game, metadata: enrichedMeta };
          setSelectedGame(hydratedGame);
          onGameMetadataResolved?.(enrichedMeta);
        } catch {
          // keep graceful fallback without blocking user editing
        } finally {
          if (selectedGameKeyRef.current === key) setHydrating(false);
        }
      }

      if (selectedGameKeyRef.current !== key) return;
      if (harvestedGameRef.current !== key) setGalleryAssets(enrichedMeta?.galleryAssets ?? []);

      if (preferSaved) {
        const list = savedDesignsLoadedRef.current
          ? savedDesignsRef.current
          : await refreshSavedDesigns();
        if (selectedGameKeyRef.current !== key) return;
        const matched =
          (options?.preferredDesignId
            ? list.find((d) => d.designId === options.preferredDesignId)
            : undefined) ?? list.find((d) => d.gameKey === key);
        if (matched) {
          try {
            const parsed = JSON.parse(matched.designJson) as Partial<BoxArtDesign>;
            setDesign(normalizeBoxArtDesign({ ...parsed, designId: matched.designId }));
            if (matched.pdfPath) {
              setLastExport({
                designId: matched.designId,
                outputPdfPath: matched.pdfPath,
                template: parsed.template ?? "bluray_case",
                pageWidthMm: 297,
                pageHeightMm: 210,
                bytesWritten: 0,
                embeddedCoverImage: Boolean(parsed.coverImagePath),
                embeddedHeroImage: Boolean(parsed.heroImagePath),
                embeddedLogoImage: Boolean(parsed.logoImagePath),
              });
            }
            return;
          } catch {
            // fall through to auto design
          }
        }
      }

      const nextTemplate = keepTemplate ? designRef.current.template : "bluray_case";
      let autoPal = presetPaletteForMode("tactile_obsidian");
      if (enrichedMeta?.coverPath) {
        try {
          autoPal = await extractBoxArtPalette(enrichedMeta.coverPath);
        } catch {
          // fallback obsidian palette
        }
      }

      if (selectedGameKeyRef.current !== key) return;
      const freshDesign = buildAutoDesign(hydratedGame, catalogNumber, nextTemplate, autoPal);
      freshDesign.paletteMode = enrichedMeta?.coverPath ? "auto_artwork" : "tactile_obsidian";
      setDesign(freshDesign);
    },
    [catalogNumber, onGameMetadataResolved, refreshSavedDesigns],
  );

  useEffect(() => {
    if (initialGame) {
      void hydrateForGame(initialGame, true, {
        preferredDesignId: initialDesignId ?? null,
        preferSaved: true,
      });
    } else if (!selectedGame && games[0]) {
      void hydrateForGame(games[0], true, { preferSaved: true });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initialGame, initialDesignId]);

  const handleHarvestGallery = useCallback(async (kind: MediaAssetKind | null) => {
    const g = selectedGame;
    if (!g) return;
    const key = `${g.store}:${g.storeAppId}`;
    harvestedGameRef.current = key;
    setGalleryLoading(true);
    setError(null);
    try {
      const assets = await fetchGameMediaGallery(g.title, g.store, g.storeAppId, g.installPath, kind);
      if (selectedGameKeyRef.current !== key) return;
      setGalleryAssets(assets);
    } catch (err) {
      if (selectedGameKeyRef.current === key) setError(err instanceof Error ? err.message : String(err));
    } finally {
      if (selectedGameKeyRef.current === key) setGalleryLoading(false);
    }
  }, [selectedGame]);

  useEffect(() => {
    if (inspectorTab === "gallery" && selectedGame) {
      const key = `${selectedGame.store}:${selectedGame.storeAppId}`;
      if (harvestedGameRef.current !== key && !galleryLoading) {
        void handleHarvestGallery(galleryKindForSlot(activeSlot));
      }
    }
  }, [inspectorTab, selectedGame, activeSlot, galleryLoading, handleHarvestGallery]);

  // Resolve data URLs for all image slots in parallel with shared cache
  useEffect(() => {
    let cancelled = false;
    async function loadAllSlots() {
      const [cover, hero, logo, backBg, spine, disc, ss0, ss1, ss2] = await Promise.all([
        resolveCachedImageDataUrl(design.coverImagePath),
        resolveCachedImageDataUrl(design.heroImagePath),
        resolveCachedImageDataUrl(design.logoImagePath),
        resolveCachedImageDataUrl(design.backBgImagePath),
        resolveCachedImageDataUrl(design.spineImagePath),
        resolveCachedImageDataUrl(design.discImagePath),
        resolveCachedImageDataUrl(design.screenshotPaths[0]),
        resolveCachedImageDataUrl(design.screenshotPaths[1]),
        resolveCachedImageDataUrl(design.screenshotPaths[2]),
      ]);
      if (!cancelled) {
        setSlotUrls({
          cover,
          hero: hero ?? cover,
          logo,
          back_bg: backBg,
          spine,
          disc,
          screenshot_0: ss0,
          screenshot_1: ss1,
          screenshot_2: ss2,
        });
      }
    }
    void loadAllSlots();
    return () => {
      cancelled = true;
    };
  }, [
    design.coverImagePath,
    design.heroImagePath,
    design.logoImagePath,
    design.backBgImagePath,
    design.spineImagePath,
    design.discImagePath,
    design.screenshotPaths,
  ]);

  const coverUrl = slotUrls.cover ?? null;
  const heroUrl = slotUrls.hero ?? null;
  const logoUrl = slotUrls.logo ?? null;
  const screenshotUrls = useMemo(
    () => [
      slotUrls.screenshot_0 ?? null,
      slotUrls.screenshot_1 ?? null,
      slotUrls.screenshot_2 ?? null,
    ],
    [slotUrls.screenshot_0, slotUrls.screenshot_1, slotUrls.screenshot_2],
  );

  useEffect(() => {
    if (selectedGame?.metadata?.coverAspect === "landscape") {
      setIsLandscapeCover(true);
      return;
    }
    if (selectedGame?.metadata?.coverAspect === "portrait") {
      setIsLandscapeCover(false);
      return;
    }
    if (!coverUrl || typeof Image === "undefined") {
      setIsLandscapeCover(false);
      return;
    }
    let cancelled = false;
    const img = new Image();
    img.onload = () => {
      if (!cancelled) {
        setIsLandscapeCover(img.naturalWidth > img.naturalHeight * 1.12);
      }
    };
    img.src = coverUrl;
    return () => {
      cancelled = true;
    };
  }, [coverUrl, selectedGame?.metadata?.coverAspect]);

  useEffect(() => {
    let cancelled = false;
    if (!design.showQrCode) {
      setQrMatrix(null);
      return;
    }
    void generateQrMatrix(design.qrPayload)
      .then((m) => {
        if (!cancelled) setQrMatrix(m);
      })
      .catch(() => {
        if (!cancelled) setQrMatrix(null);
      });
    return () => {
      cancelled = true;
    };
  }, [design.qrPayload, design.showQrCode]);

  const handleSelectPaletteMode = useCallback(
    async (mode: PaletteMode, customAccent?: string) => {
      if (mode === "auto_artwork" && design.coverImagePath) {
        try {
          const pal = await extractBoxArtPalette(design.coverImagePath);
          applyDesignChange({ paletteMode: mode, palette: pal });
          return;
        } catch {
          // fallback below
        }
      }
      applyDesignChange({
        paletteMode: mode,
        palette: presetPaletteForMode(mode, customAccent ?? design.palette.accent),
      });
    },
    [design.coverImagePath, design.palette.accent, applyDesignChange],
  );

  const handlePickGalleryAsset = useCallback(
    async (asset: MediaAssetOption, targetSlot: ImageSlotId) => {
      setError(null);
      try {
        let localPath = asset.localPath;
        if (!localPath && asset.url) {
          const cached = await cacheRemoteMediaAsset(design.gameKey, asset.url, targetSlot);
          localPath = cached.localPath;
        }
        if (localPath) {
          applyDesignChange(patchSlotImagePath(designRef.current, targetSlot, localPath));
          setStatusMessage(
            t("views.print.status.slotUpdated", { slot: t(`views.print.slots.${targetSlot}`) }),
          );
        }
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      }
    },
    [design.gameKey, applyDesignChange, t],
  );

  const handleImportImageUrl = useCallback(
    async (url: string, targetSlot: ImageSlotId) => {
      setError(null);
      try {
        const cached = await cacheRemoteMediaAsset(design.gameKey, url, targetSlot);
        applyDesignChange(patchSlotImagePath(designRef.current, targetSlot, cached.localPath));
        setStatusMessage(
          t("views.print.status.slotUpdated", { slot: t(`views.print.slots.${targetSlot}`) }),
        );
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      }
    },
    [design.gameKey, applyDesignChange, t],
  );

  const handleUploadImageToSlot = useCallback(
    (slot: ImageSlotId, file: File) => {
      setError(null);
      const reader = new FileReader();
      reader.onload = async () => {
        try {
          const dataUrl = typeof reader.result === "string" ? reader.result : "";
          const saved = await saveUploadedMediaAsset(design.gameKey, file.name, dataUrl);
          applyDesignChange(patchSlotImagePath(designRef.current, slot, saved.localPath));
          setStatusMessage(
            t("views.print.status.slotUpdated", { slot: t(`views.print.slots.${slot}`) }),
          );
        } catch (err) {
          setError(err instanceof Error ? err.message : String(err));
        }
      };
      reader.readAsDataURL(file);
    },
    [design.gameKey, applyDesignChange, t],
  );

  const handleApplyToDigitalShelf = useCallback(
    async (asset: MediaAssetOption, shelfSlot: "cover" | "hero" | "logo" | "icon") => {
      if (!selectedGame) return;
      setError(null);
      try {
        let localPath = asset.localPath;
        if (!localPath && asset.url) {
          const cached = await cacheRemoteMediaAsset(design.gameKey, asset.url, shelfSlot);
          localPath = cached.localPath;
        }
        if (!localPath) return;
        const updatedMeta = await setGameArtworkSlot(design.gameKey, shelfSlot, localPath);
        onGameMetadataResolved?.(updatedMeta);
        setStatusMessage(t("views.print.status.appliedToShelf"));
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      }
    },
    [selectedGame, design.gameKey, onGameMetadataResolved, t],
  );

  async function handleSaveDraft() {
    setBusy(true);
    setError(null);
    try {
      const saved = await savePrintDesign(design, lastExport?.outputPdfPath ?? null);
      setDesign((prev) => ({ ...prev, designId: saved.designId }));
      setStatusMessage(t("views.print.designSavedOk"));
      await refreshSavedDesigns();
      onDesignsChanged?.();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleSaveAndApplyToShelf() {
    setBusy(true);
    setError(null);
    try {
      const saved = await savePrintDesign(design, lastExport?.outputPdfPath ?? null);
      setDesign((prev) => ({ ...prev, designId: saved.designId }));
      await refreshSavedDesigns();
      onDesignsChanged?.();
      onReturnToShelf?.();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleExportPdf(e?: React.FormEvent) {
    e?.preventDefault();
    setBusy(true);
    setError(null);
    setStatusMessage(null);
    try {
      const result = await exportBoxArtPdf({
        design,
        outputPdfPath: null,
        outputDir: outputDir.trim() || null,
      });
      setLastExport(result);
      setDesign((prev) => ({ ...prev, designId: result.designId }));
      setStatusMessage(t("views.print.exportedTo", { path: result.outputPdfPath }));
      await refreshSavedDesigns();
      onDesignsChanged?.();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleOpenPath(path: string) {
    setError(null);
    try {
      await openPathInOs(path);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  async function handleRevealFolder(path: string) {
    setError(null);
    try {
      await revealPathInFolder(path);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  }

  const supportsFullCaseStl =
    design.template === "bluray_case" ||
    design.template === "dvd_case" ||
    design.template === "cd_jewel";
  const effectiveStlMode: StlExportMode = supportsFullCaseStl ? stlMode : "snap_in_adapter";

  async function handleExportStl() {
    setBusy(true);
    setError(null);
    setStatusMessage(null);
    try {
      const result = await exportCaseStl({
        design,
        mode: effectiveStlMode,
        outputStlPath: null,
        outputDir: outputDir.trim() || null,
      });
      setLastStlExport(result);
      setStatusMessage(
        result.outputStlPaths.length > 1
          ? t("views.print.stl.partsSaved", {
              paths: result.outputStlPaths.join(", "),
              depth: result.outerDepthMm?.toFixed(1),
            })
          : t("views.print.stl.exportedTo", { path: result.outputStlPath }),
      );
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="space-y-4">
      {onReturnToShelf && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-amber-500/35 bg-amber-500/10 px-4 py-2.5 text-xs">
          <div className="flex items-center gap-2 text-amber-200">
            <Layers className="h-4 w-4 shrink-0 text-amber-400" aria-hidden="true" />
            <span>
              {t("views.print.shelfLinkBanner", {
                title: design.title || selectedGame?.title || "",
              })}
            </span>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={onReturnToShelf}
              className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[#090A0D] px-3 py-1.5 font-medium text-zinc-200 hover:border-white/30 hover:text-white"
            >
              <ArrowLeft className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.print.backToShelfAction")}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleSaveAndApplyToShelf()}
              className="inline-flex items-center gap-1.5 rounded-sm bg-amber-500 px-3.5 py-1.5 font-bold text-zinc-950 hover:bg-amber-400 disabled:opacity-50"
            >
              <Save className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.print.saveAndApplyToShelfAction")}
            </button>
          </div>
        </div>
      )}

      {hydrating && (
        <div className="flex items-center justify-end">
          <span className="inline-flex items-center gap-1.5 rounded-sm border border-emerald-500/40 bg-emerald-500/10 px-2.5 py-1 font-mono text-[11px] text-emerald-300">
            <Sparkles className="h-3.5 w-3.5 animate-pulse" aria-hidden="true" />
            {t("views.print.hydratingMetadata")}
          </span>
        </div>
      )}

      {/* 3-Column Split Studio */}
      <div className="grid gap-4 lg:grid-cols-[240px_1fr_330px]">
        <GamePickerSidebar
          games={games}
          savedDesigns={savedDesigns}
          selectedGameKey={selectedGame ? `${selectedGame.store}:${selectedGame.storeAppId}` : ""}
          activeTab={sidebarTab}
          onChangeTab={setSidebarTab}
          onSelectGame={(g) => void hydrateForGame(g, true)}
          childrenSavedSlot={
            <SavedDesignsGallery
              designs={savedDesigns}
              onOpenPdf={(p) => void handleOpenPath(p)}
              onRevealFolder={(p) => void handleRevealFolder(p)}
              onEditDesign={(saved, parsed) => {
                if (parsed) {
                  setDesign(normalizeBoxArtDesign({ ...parsed, designId: saved.designId }));
                  setHistoryPast([]);
                  setHistoryFuture([]);
                  if (saved.pdfPath) {
                    setLastExport({
                      designId: saved.designId,
                      outputPdfPath: saved.pdfPath,
                      template: parsed.template,
                      pageWidthMm: 297,
                      pageHeightMm: 210,
                      bytesWritten: 0,
                      embeddedCoverImage: Boolean(parsed.coverImagePath),
                      embeddedHeroImage: Boolean(parsed.heroImagePath),
                      embeddedLogoImage: Boolean(parsed.logoImagePath),
                    });
                  }
                }
              }}
              onDuplicateDesign={(_saved, parsed) => {
                if (parsed) {
                  setDesign(
                    normalizeBoxArtDesign({
                      ...parsed,
                      designId: null,
                      title: t("views.print.copyTitleFormat", { title: parsed.title }),
                    }),
                  );
                  setHistoryPast([]);
                  setHistoryFuture([]);
                }
              }}
              onDeleteDesign={(id) =>
                void deletePrintDesign(id).then(() => {
                  void refreshSavedDesigns();
                  onDesignsChanged?.();
                })
              }
            />
          }
        />

        <BoxArtSvgCanvas
          design={design}
          activeSlot={activeSlot}
          onSelectSlot={setActiveSlot}
          coverUrl={coverUrl}
          heroUrl={heroUrl}
          logoUrl={logoUrl}
          backBgUrl={slotUrls.back_bg ?? null}
          spineUrl={slotUrls.spine ?? null}
          discUrl={slotUrls.disc ?? null}
          screenshotUrls={screenshotUrls}
          isLandscapeCover={isLandscapeCover}
          qrMatrix={qrMatrix}
          canUndo={historyPast.length > 0}
          canRedo={historyFuture.length > 0}
          onUndo={handleUndo}
          onRedo={handleRedo}
          onChangeDesign={applyDesignChange}
          onOpenGalleryForSlot={(slot) => {
            setActiveSlot(slot);
            setInspectorTab("gallery");
          }}
          onUploadImageToSlot={handleUploadImageToSlot}
          outputDir={outputDir}
          onOpenPath={(p) => void handleOpenPath(p)}
          onRevealFolder={(p) => void handleRevealFolder(p)}
        />

        <CustomizationInspector
          key={selectedGame ? `${selectedGame.store}:${selectedGame.storeAppId}` : "none"}
          design={design}
          activeTab={inspectorTab}
          onChangeTab={setInspectorTab}
          activeSlot={activeSlot}
          onSelectSlot={setActiveSlot}
          slotUrls={slotUrls}
          galleryAssets={galleryAssets}
          galleryLoading={galleryLoading}
          onRefreshGallery={(kind) => void handleHarvestGallery(kind)}
          onPickGalleryAsset={(asset, slot) => void handlePickGalleryAsset(asset, slot)}
          onImportImageUrl={(url, slot) => void handleImportImageUrl(url, slot)}
          onUploadImageToSlot={handleUploadImageToSlot}
          onApplyToDigitalShelf={(asset, shelfSlot) => void handleApplyToDigitalShelf(asset, shelfSlot)}
          onChangeDesign={applyDesignChange}
          onSelectPaletteMode={(mode, acc) => void handleSelectPaletteMode(mode, acc)}
          onAutoDesignReset={() => {
            if (selectedGame) {
              void hydrateForGame(selectedGame, true, { preferSaved: false });
            } else {
              setDesign(buildAutoDesign(null, catalogNumber, design.template));
            }
          }}
        />
      </div>

      {/* Persistent Export Bar */}
      <form
        onSubmit={(e) => void handleExportPdf(e)}
        className="flex flex-wrap items-end justify-between gap-3 rounded-md border border-white/[0.08] bg-[#111318] p-4"
      >
        <label className="min-w-[280px] flex-1 space-y-1 text-xs text-zinc-300">
          <span>{t("views.print.sections.output")}</span>
          <input
            value={outputDir}
            onChange={(e) => setOutputDir(e.target.value)}
            className="w-full rounded-sm border border-white/10 bg-[#090A0D] px-3 py-2 font-mono text-xs text-white"
          />
        </label>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleSaveDraft()}
            className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[#181B22] px-3.5 py-2 text-xs font-semibold text-zinc-200 hover:border-amber-400 disabled:opacity-50"
          >
            <Save className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
            {t("views.print.actions.saveDraft")}
          </button>

          <button
            type="submit"
            disabled={busy}
            className="inline-flex items-center gap-2 rounded-sm bg-amber-500 px-4 py-2 text-xs font-bold uppercase tracking-wider text-zinc-950 hover:bg-amber-400 disabled:opacity-50"
          >
            <Printer className="h-3.5 w-3.5" aria-hidden="true" />
            {t("views.print.actions.exportPdf")}
          </button>

          {lastExport && (
            <>
              <button
                type="button"
                onClick={() => void handleOpenPath(lastExport.outputPdfPath)}
                className="inline-flex items-center gap-1.5 rounded-sm bg-emerald-500 px-3.5 py-2 text-xs font-bold text-zinc-950 hover:bg-emerald-400"
              >
                <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
                {t("views.print.actions.openPdf")}
              </button>
              <button
                type="button"
                onClick={() => void handleRevealFolder(lastExport.outputPdfPath)}
                className="inline-flex items-center gap-1.5 rounded-sm border border-emerald-500/40 bg-emerald-500/10 px-3 py-2 text-xs font-semibold text-emerald-300 hover:bg-emerald-500/20"
              >
                <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
                {t("views.print.actions.showInFolder")}
              </button>
            </>
          )}
        </div>

        {/* 1:1 Millimeter 3D-Printable STL Export Row */}
        {supportsFullCaseStl && (
          <div className="flex w-full flex-wrap items-center justify-between gap-2 border-t border-white/[0.06] pt-3">
            {effectiveStlMode === "full_printable_case" && (
              <p className="w-full text-xs text-zinc-400">
                {t("views.print.stl.printGuide")}
                {design.template === "cd_jewel" && ` ${t("views.print.stl.cdInsertGuide")}`}
              </p>
            )}
            <div className="flex flex-wrap items-center gap-2">
              <span className="font-mono text-[11px] font-semibold uppercase tracking-wider text-zinc-400">
                {t("views.print.stl.sectionTitle")}
              </span>
              <div className="inline-flex rounded-sm border border-white/10 bg-[#090A0D] p-0.5 text-[11px]">
                <button
                  type="button"
                  aria-pressed={effectiveStlMode === "snap_in_adapter"}
                  onClick={() => setStlMode("snap_in_adapter")}
                  className={`rounded-sm px-2.5 py-1 font-medium ${
                    effectiveStlMode === "snap_in_adapter"
                      ? "bg-amber-500 font-bold text-zinc-950"
                      : "text-zinc-300 hover:text-white"
                  }`}
                >
                  {t("views.print.stl.modes.snap_in_adapter")}
                </button>
                <button
                  type="button"
                  disabled={!supportsFullCaseStl}
                  aria-pressed={effectiveStlMode === "full_printable_case"}
                  onClick={() => setStlMode("full_printable_case")}
                  className={`rounded-sm px-2.5 py-1 font-medium disabled:opacity-40 ${
                    effectiveStlMode === "full_printable_case"
                      ? "bg-amber-500 font-bold text-zinc-950"
                      : "text-zinc-300 hover:text-white"
                  }`}
                >
                  {t("views.print.stl.modes.full_printable_case")}
                </button>
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                disabled={busy}
                onClick={() => void handleExportStl()}
                className="inline-flex items-center gap-1.5 rounded-sm border border-cyan-500/40 bg-cyan-500/15 px-3.5 py-2 text-xs font-bold text-cyan-200 hover:bg-cyan-500 hover:text-zinc-950 disabled:opacity-50"
              >
                <Box className="h-3.5 w-3.5" aria-hidden="true" />
                {t("views.print.stl.exportButton")}
              </button>

              {lastStlExport && (
                <>
                  <span className="rounded-sm border border-white/10 bg-[#090A0D] px-2.5 py-1.5 font-mono text-[11px] text-zinc-300">
                    {t("views.print.stl.telemetry", {
                      w: lastStlExport.bboxWidthMm.toFixed(1),
                      d: lastStlExport.bboxDepthMm.toFixed(1),
                      h: lastStlExport.bboxHeightMm.toFixed(1),
                      tris: lastStlExport.triangleCount,
                    })}
                  </span>
                  <button
                    type="button"
                    onClick={() => void handleRevealFolder(lastStlExport.outputStlPath)}
                    className="inline-flex items-center gap-1.5 rounded-sm border border-cyan-500/40 bg-cyan-500/10 px-3 py-2 text-xs font-semibold text-cyan-200 hover:bg-cyan-500/20"
                  >
                    <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
                    {t("views.print.actions.showInFolder")}
                  </button>
                </>
              )}
            </div>
          </div>
        )}
      </form>

      {(busy || galleryLoading || hydrating) && (
        <div className="rounded-md border border-amber-500/30 bg-[#111318] p-3">
          <MiniProgressBar
            label={
              busy
                ? t("progress.actions.exportingPrint")
                : galleryLoading
                  ? t("progress.actions.loadingGallery")
                  : t("progress.actions.loadingArchiveInfo")
            }
            size="xs"
          />
        </div>
      )}

      {error && (
        <p className="text-xs text-rose-400">
          {t("common.errorPrefix")}: {error}
        </p>
      )}
      {statusMessage && (
        <div className="flex items-center gap-2 rounded-sm border border-emerald-500/40 bg-emerald-500/10 p-3 text-xs text-emerald-300">
          <CheckCircle2 className="h-4 w-4 shrink-0" aria-hidden="true" />
          <span>{statusMessage}</span>
        </div>
      )}
    </div>
  );
}
