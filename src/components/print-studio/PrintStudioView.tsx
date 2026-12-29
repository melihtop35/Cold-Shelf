import { ArrowLeft, Box, CheckCircle2, ExternalLink, FilePlus2, FolderOpen, Layers, Plus, Printer, Save, Share2, Sparkles } from "lucide-react";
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
  type ImportedDesignResult,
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
import { ShareDesignModal } from "./ShareDesignModal";
import { galleryKindForSlot } from "./inspector/ArtworkFramingControls";
import {
  buildAutoDesign,
  extractDesignStylePatch,
  normalizeBoxArtDesign,
  patchSlotImagePath,
  pickBestBackTextureCandidate,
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
  const [shareModalOpen, setShareModalOpen] = useState(false);
  const [slotSourceUrls, setSlotSourceUrls] = useState<Record<string, string>>({});

  const designRef = useRef(design);
  designRef.current = design;
  const savedDesignsRef = useRef<SavedPrintDesign[]>(savedDesigns);
  savedDesignsRef.current = savedDesigns;
  const savedDesignsLoadedRef = useRef(false);
  const centerColRef = useRef<HTMLDivElement | null>(null);
  const [canvasColHeight, setCanvasColHeight] = useState<number | null>(null);

  useEffect(() => {
    const el = centerColRef.current;
    if (!el) return;
    const syncHeight = () => {
      const h = el.getBoundingClientRect().height;
      if (h >= 320) {
        const viewportCap =
          typeof window !== "undefined" && window.innerHeight > 600
            ? window.innerHeight - 250
            : h;
        setCanvasColHeight(Math.round(Math.min(h, Math.max(420, viewportCap))));
      }
    };
    syncHeight();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(syncHeight);
    observer.observe(el);
    window.addEventListener("resize", syncHeight);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", syncHeight);
    };
  }, []);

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
      options?: { preferredDesignId?: string | null; preferSaved?: boolean; preserveHistory?: boolean },
    ) => {
      const key = `${game.store}:${game.storeAppId}`;
      const preferSaved = options?.preferSaved ?? true;
      const preserveHistory = options?.preserveHistory ?? false;
      const gameChanged = selectedGameKeyRef.current !== key;
      selectedGameKeyRef.current = key;
      harvestedGameRef.current = "";
      setSelectedGame(game);
      setGalleryAssets(game.metadata?.galleryAssets ?? []);
      setGalleryLoading(false);
      setHydrating(false);
      setError(null);
      setStatusMessage(null);
      if (gameChanged) {
        setSlotSourceUrls({});
      }
      if (!preserveHistory) {
        setHistoryPast([]);
        setHistoryFuture([]);
      }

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
            } else {
              setLastExport(null);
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

      if (!freshDesign.backBgImagePath) {
        const bgOptions = {
          existingCoverPath: freshDesign.coverImagePath,
          existingHeroPath: freshDesign.heroImagePath,
        };
        let bgCandidate = pickBestBackTextureCandidate(
          enrichedMeta?.galleryAssets ?? [],
          nextTemplate,
          bgOptions,
        );

        if (!bgCandidate) {
          try {
            const harvestedBg = await fetchGameMediaGallery(
              hydratedGame.title,
              hydratedGame.store,
              hydratedGame.storeAppId,
              hydratedGame.installPath,
              "background",
            );
            if (selectedGameKeyRef.current !== key) return;
            if (harvestedBg.length > 0) {
              setGalleryAssets((prev) => {
                const seen = new Set(prev.map((item) => item.url ?? item.localPath ?? item.id));
                const additions = harvestedBg.filter(
                  (item) => !seen.has(item.url ?? item.localPath ?? item.id),
                );
                return additions.length > 0 ? [...prev, ...additions] : prev;
              });
              bgCandidate = pickBestBackTextureCandidate(harvestedBg, nextTemplate, bgOptions);
            }
          } catch {
            // background texture is optional
          }
        }

        if (bgCandidate) {
          let bgLocalPath = bgCandidate.localPath ?? null;
          if (!bgLocalPath && bgCandidate.url) {
            try {
              const cached = await cacheRemoteMediaAsset(key, bgCandidate.url, "back_bg");
              bgLocalPath = cached.localPath;
            } catch {
              // ignore download failures for optional background texture
            }
          }
          if (selectedGameKeyRef.current !== key) return;
          if (bgLocalPath) {
            freshDesign.backBgImagePath = bgLocalPath;
            if (bgCandidate.url) {
              setSlotSourceUrls((prev) => ({ ...prev, back_bg: bgCandidate.url! }));
            }
          }
        }
      }

      if (preserveHistory) {
        setHistoryPast((past) => [...past.slice(-(MAX_HISTORY - 1)), designRef.current]);
        setHistoryFuture([]);
      }
      setLastExport(null);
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
  }, [initialGame, initialDesignId, games[0]?.store, games[0]?.storeAppId]);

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
          if (asset.url) {
            setSlotSourceUrls((prev) => ({ ...prev, [targetSlot]: asset.url! }));
          }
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
        setSlotSourceUrls((prev) => ({ ...prev, [targetSlot]: url }));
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
          setSlotSourceUrls((prev) => {
            const next = { ...prev };
            delete next[slot];
            return next;
          });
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

  async function handleSaveAsNewDesign() {
    setBusy(true);
    setError(null);
    try {
      const saved = await savePrintDesign({ ...design, designId: null }, null);
      setDesign((prev) => ({ ...prev, designId: saved.designId }));
      setLastExport(null);
      setStatusMessage(t("views.print.designSavedAsNewOk"));
      await refreshSavedDesigns();
      onDesignsChanged?.();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  const loadSavedDesignIntoStudio = useCallback(
    (saved: SavedPrintDesign, parsed: BoxArtDesign, pushHistory = false) => {
      const normalized = normalizeBoxArtDesign({ ...parsed, designId: saved.designId });
      const matchedGame = games.find((g) => `${g.store}:${g.storeAppId}` === saved.gameKey);
      if (matchedGame && selectedGameKeyRef.current !== saved.gameKey) {
        selectedGameKeyRef.current = saved.gameKey;
        harvestedGameRef.current = "";
        setSelectedGame(matchedGame);
        setGalleryAssets(matchedGame.metadata?.galleryAssets ?? []);
      }
      setSlotSourceUrls({});

      if (pushHistory) {
        setHistoryPast((past) => [...past.slice(-(MAX_HISTORY - 1)), designRef.current]);
        setHistoryFuture([]);
      } else {
        setHistoryPast([]);
        setHistoryFuture([]);
      }

      setDesign(normalized);
      if (saved.pdfPath) {
        setLastExport({
          designId: saved.designId,
          outputPdfPath: saved.pdfPath,
          template: normalized.template,
          pageWidthMm: 297,
          pageHeightMm: 210,
          bytesWritten: 0,
          embeddedCoverImage: Boolean(normalized.coverImagePath),
          embeddedHeroImage: Boolean(normalized.heroImagePath),
          embeddedLogoImage: Boolean(normalized.logoImagePath),
        });
      } else {
        setLastExport(null);
      }
      return normalized;
    },
    [games],
  );

  const handleStartNewDesignForGame = useCallback(() => {
    setError(null);
    if (selectedGame) {
      void hydrateForGame(selectedGame, true, {
        preferSaved: false,
        preserveHistory: true,
      }).then(() => {
        setStatusMessage(t("views.print.status.newDesignStarted"));
      });
    } else {
      setHistoryPast((past) => [...past.slice(-(MAX_HISTORY - 1)), designRef.current]);
      setHistoryFuture([]);
      setLastExport(null);
      setDesign(buildAutoDesign(null, catalogNumber, designRef.current.template));
      setStatusMessage(t("views.print.status.newDesignStarted"));
    }
  }, [selectedGame, hydrateForGame, catalogNumber, t]);

  const handleApplySavedDesign = useCallback(
    async (saved: SavedPrintDesign, parsed: BoxArtDesign | null) => {
      if (!parsed) return;
      setError(null);
      const normalized = normalizeBoxArtDesign({ ...parsed, designId: saved.designId });
      if (saved.gameKey === designRef.current.gameKey) {
        loadSavedDesignIntoStudio(saved, normalized, true);
        try {
          await savePrintDesign(normalized, saved.pdfPath ?? null);
          await refreshSavedDesigns();
          onDesignsChanged?.();
        } catch {
          // keep loaded even if catalog touch fails
        }
        setStatusMessage(
          t("views.print.status.designApplied", { title: normalized.title }),
        );
      } else {
        applyDesignChange(extractDesignStylePatch(normalized), true);
        setStatusMessage(
          t("views.print.status.styleApplied", {
            source: normalized.title || saved.gameTitle,
            target: designRef.current.title,
          }),
        );
      }
    },
    [loadSavedDesignIntoStudio, refreshSavedDesigns, onDesignsChanged, applyDesignChange, t],
  );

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

  const selectedGameKey = selectedGame
    ? `${selectedGame.store}:${selectedGame.storeAppId}`
    : design.gameKey;
  const gameSavedDesigns = useMemo(
    () => savedDesigns.filter((d) => d.gameKey === selectedGameKey),
    [savedDesigns, selectedGameKey],
  );

  const handleImportedSharedDesign = useCallback(
    (result: ImportedDesignResult) => {
      setError(null);
      setHistoryPast((past) => [...past.slice(-(MAX_HISTORY - 1)), designRef.current]);
      setHistoryFuture([]);
      setLastExport(null);
      setDesign(normalizeBoxArtDesign({ ...result.design, designId: null }));
      const totalAssets = result.embeddedAssetCount + result.downloadedAssetCount;
      if (result.missingSlots.length > 0) {
        setStatusMessage(
          t("views.print.share.importedWithMissing", {
            title: result.design.title,
            assets: totalAssets,
            missing: result.missingSlots.map((s) => t(`views.print.slots.${s}`)).join(", "),
          }),
        );
      } else {
        setStatusMessage(
          t("views.print.share.importedOk", {
            title: result.design.title,
            assets: totalAssets,
          }),
        );
      }
    },
    [t],
  );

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
              className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-3 py-1.5 font-medium text-zinc-200 hover:border-white/30 hover:text-white"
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
      <div className="grid items-start gap-4 lg:grid-cols-[240px_1fr_330px]">
        <GamePickerSidebar
          games={games}
          savedDesigns={savedDesigns}
          selectedGameKey={selectedGame ? `${selectedGame.store}:${selectedGame.storeAppId}` : ""}
          activeTab={sidebarTab}
          onChangeTab={setSidebarTab}
          onSelectGame={(g) => void hydrateForGame(g, true)}
          maxHeightPx={canvasColHeight}
          childrenSavedSlot={
            <SavedDesignsGallery
              designs={savedDesigns}
              activeDesignId={design.designId}
              selectedGameKey={selectedGameKey}
              onOpenPdf={(p) => void handleOpenPath(p)}
              onRevealFolder={(p) => void handleRevealFolder(p)}
              onEditDesign={(saved, parsed) => {
                if (parsed) {
                  loadSavedDesignIntoStudio(saved, parsed, false);
                }
              }}
              onApplyDesign={(saved, parsed) => void handleApplySavedDesign(saved, parsed)}
              onDeleteDesign={(id) =>
                void deletePrintDesign(id).then(() => {
                  if (id === designRef.current.designId) {
                    setDesign((prev) => ({ ...prev, designId: null }));
                    setLastExport(null);
                  }
                  void refreshSavedDesigns();
                  onDesignsChanged?.();
                })
              }
            />
          }
        />

        <div ref={centerColRef} className="min-w-0 space-y-2.5">
          {(selectedGame || gameSavedDesigns.length > 0) && (
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] px-3 py-2 text-xs">
              <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                <span className="font-mono text-[10px] font-bold uppercase tracking-wider text-zinc-400">
                  {t("views.print.variantsBar.label", { count: gameSavedDesigns.length })}
                </span>
                {gameSavedDesigns.map((variant) => {
                  let parsedVariant: BoxArtDesign | null = null;
                  try {
                    parsedVariant = JSON.parse(variant.designJson) as BoxArtDesign;
                  } catch {
                    parsedVariant = null;
                  }
                  const isActive = variant.designId === design.designId;
                  const chipLabel =
                    parsedVariant?.subtitle ||
                    parsedVariant?.title ||
                    t(`views.shelf.templateShort.${variant.templateKind}`, {
                      defaultValue: variant.templateKind,
                    });
                  return (
                    <button
                      key={variant.designId}
                      type="button"
                      onClick={() => {
                        if (parsedVariant) {
                          loadSavedDesignIntoStudio(variant, parsedVariant, true);
                        }
                      }}
                      className={`inline-flex items-center gap-1.5 rounded-sm border px-2 py-1 text-[11px] font-medium transition-colors ${
                        isActive
                          ? "border-amber-400 bg-amber-500/20 text-amber-200"
                          : "border-white/10 bg-[color:var(--surface-base)] text-zinc-300 hover:border-white/25 hover:text-white"
                      }`}
                    >
                      <span
                        className="h-2 w-2 shrink-0 rounded-full"
                        style={{ backgroundColor: parsedVariant?.palette?.accent ?? "#F59E0B" }}
                      />
                      <span className="max-w-[140px] truncate">{chipLabel}</span>
                    </button>
                  );
                })}
                {design.designId === null && (
                  <span className="rounded-sm border border-dashed border-amber-400/50 bg-amber-500/10 px-2 py-1 font-mono text-[10px] text-amber-200">
                    {t("views.print.variantsBar.unsavedDraft")}
                  </span>
                )}
              </div>

              <div className="flex shrink-0 items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => setShareModalOpen(true)}
                  className="inline-flex items-center gap-1 rounded-sm border border-white/15 bg-[color:var(--surface-base)] px-2.5 py-1 text-[11px] font-semibold text-zinc-200 hover:border-amber-400 hover:text-amber-300"
                >
                  <Share2 className="h-3 w-3" aria-hidden="true" />
                  {t("views.print.actions.shareOrImport")}
                </button>
                <button
                  type="button"
                  onClick={handleStartNewDesignForGame}
                  className="inline-flex items-center gap-1 rounded-sm border border-amber-500/40 bg-amber-500/10 px-2.5 py-1 text-[11px] font-semibold text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
                >
                  <Plus className="h-3 w-3" aria-hidden="true" />
                  {t("views.print.actions.newDesignForGame")}
                </button>
              </div>
            </div>
          )}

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
        </div>

        <CustomizationInspector
          key={selectedGame ? `${selectedGame.store}:${selectedGame.storeAppId}` : "none"}
          maxHeightPx={canvasColHeight}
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
              void hydrateForGame(selectedGame, true, {
                preferSaved: false,
                preserveHistory: true,
              });
            } else {
              setDesign(buildAutoDesign(null, catalogNumber, design.template));
            }
          }}
        />
      </div>

      {/* Persistent Export Bar */}
      <form
        onSubmit={(e) => void handleExportPdf(e)}
        className="flex flex-wrap items-end justify-between gap-3 rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)] p-4"
      >
        <label className="min-w-[280px] flex-1 space-y-1 text-xs text-zinc-300">
          <span>{t("views.print.sections.output")}</span>
          <input
            value={outputDir}
            onChange={(e) => setOutputDir(e.target.value)}
            className="w-full rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-3 py-2 font-mono text-xs text-white"
          />
        </label>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleSaveDraft()}
            className="inline-flex items-center gap-1.5 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-3.5 py-2 text-xs font-semibold text-zinc-200 hover:border-amber-400 disabled:opacity-50"
          >
            <Save className="h-3.5 w-3.5 text-amber-400" aria-hidden="true" />
            {t("views.print.actions.saveDraft")}
          </button>

          {design.designId && (
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleSaveAsNewDesign()}
              className="inline-flex items-center gap-1.5 rounded-sm border border-amber-500/40 bg-amber-500/10 px-3.5 py-2 text-xs font-semibold text-amber-200 hover:bg-amber-500 hover:text-zinc-950 disabled:opacity-50"
            >
              <FilePlus2 className="h-3.5 w-3.5" aria-hidden="true" />
              {t("views.print.actions.saveAsNew")}
            </button>
          )}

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
              <div className="inline-flex rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-0.5 text-[11px]">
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
                  <span className="rounded-sm border border-white/10 bg-[color:var(--surface-base)] px-2.5 py-1.5 font-mono text-[11px] text-zinc-300">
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
        <div className="rounded-md border border-amber-500/30 bg-[color:var(--surface-panel)] p-3">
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

      <ShareDesignModal
        open={shareModalOpen}
        onClose={() => setShareModalOpen(false)}
        design={design}
        slotSourceUrls={slotSourceUrls}
        selectedGameKey={selectedGameKey}
        onImportedDesign={handleImportedSharedDesign}
      />
    </div>
  );
}
