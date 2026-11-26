import { CheckCircle2, ExternalLink, FolderOpen, Printer, Save, Sparkles } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  defaultPrintOutputDir,
  deletePrintDesign,
  exportBoxArtPdf,
  extractBoxArtPalette,
  generateQrMatrix,
  listSavedPrintDesigns,
  nextCatalogNumber,
  openPathInOs,
  readLocalImageDataUrl,
  resolveSingleGameMetadata,
  revealPathInFolder,
  savePrintDesign,
  type BoxArtDesign,
  type BoxArtExportResult,
  type GameRichMetadata,
  type PaletteMode,
  type QrMatrixDto,
  type SavedPrintDesign,
  type UnifiedGameEntry,
} from "../../types/ipc";
import { BoxArtSvgCanvas } from "./BoxArtSvgCanvas";
import { CustomizationInspector } from "./CustomizationInspector";
import { GamePickerSidebar } from "./GamePickerSidebar";
import { SavedDesignsGallery } from "./SavedDesignsGallery";
import { buildAutoDesign, presetPaletteForMode } from "./templates";

interface PrintStudioViewProps {
  games: UnifiedGameEntry[];
  defaultOutputDir?: string;
  initialGame?: UnifiedGameEntry | null;
  onGameMetadataResolved?: (meta: GameRichMetadata) => void;
}

export function PrintStudioView({
  games,
  defaultOutputDir,
  initialGame,
  onGameMetadataResolved,
}: PrintStudioViewProps) {
  const { t } = useTranslation();

  const [sidebarTab, setSidebarTab] = useState<"games" | "saved">("games");
  const [selectedGame, setSelectedGame] = useState<UnifiedGameEntry | null>(
    initialGame ?? games[0] ?? null,
  );
  const [catalogNumber, setCatalogNumber] = useState("#001");
  const [outputDir, setOutputDir] = useState(defaultOutputDir || "");
  const [design, setDesign] = useState<BoxArtDesign>(() =>
    buildAutoDesign(initialGame ?? games[0] ?? null, "#001"),
  );
  const [savedDesigns, setSavedDesigns] = useState<SavedPrintDesign[]>([]);
  const [coverUrl, setCoverUrl] = useState<string | null>(null);
  const [heroUrl, setHeroUrl] = useState<string | null>(null);
  const [logoUrl, setLogoUrl] = useState<string | null>(null);
  const [isLandscapeCover, setIsLandscapeCover] = useState(false);
  const [qrMatrix, setQrMatrix] = useState<QrMatrixDto | null>(null);

  const [hydrating, setHydrating] = useState(false);
  const [busy, setBusy] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [lastExport, setLastExport] = useState<BoxArtExportResult | null>(null);

  const refreshSavedDesigns = useCallback(async () => {
    try {
      const list = await listSavedPrintDesigns();
      setSavedDesigns(list);
    } catch {
      // ignore in preview fallback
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

  const hydrateForGame = useCallback(
    async (game: UnifiedGameEntry, keepTemplate = true) => {
      setSelectedGame(game);
      setError(null);
      setStatusMessage(null);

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
          hydratedGame = { ...game, metadata: enrichedMeta };
          setSelectedGame(hydratedGame);
          onGameMetadataResolved?.(enrichedMeta);
        } catch {
          // keep graceful fallback without blocking user editing
        } finally {
          setHydrating(false);
        }
      }

      const nextTemplate = keepTemplate ? design.template : "bluray_case";
      let autoPal = presetPaletteForMode("tactile_obsidian");
      if (enrichedMeta?.coverPath) {
        try {
          autoPal = await extractBoxArtPalette(enrichedMeta.coverPath);
        } catch {
          // fallback obsidian palette
        }
      }

      const freshDesign = buildAutoDesign(hydratedGame, catalogNumber, nextTemplate, autoPal);
      freshDesign.paletteMode = enrichedMeta?.coverPath ? "auto_artwork" : "tactile_obsidian";
      setDesign(freshDesign);
    },
    [catalogNumber, design.template, onGameMetadataResolved],
  );

  useEffect(() => {
    if (initialGame) {
      void hydrateForGame(initialGame, true);
    } else if (!selectedGame && games[0]) {
      void hydrateForGame(games[0], true);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initialGame]);

  useEffect(() => {
    let cancelled = false;
    async function loadImages() {
      const [c, h, l] = await Promise.all([
        design.coverImagePath ? readLocalImageDataUrl(design.coverImagePath) : Promise.resolve(null),
        design.heroImagePath ? readLocalImageDataUrl(design.heroImagePath) : Promise.resolve(null),
        design.logoImagePath ? readLocalImageDataUrl(design.logoImagePath) : Promise.resolve(null),
      ]);
      if (!cancelled) {
        setCoverUrl(c);
        setHeroUrl(h ?? c);
        setLogoUrl(l);
      }
    }
    void loadImages();
    return () => {
      cancelled = true;
    };
  }, [design.coverImagePath, design.heroImagePath, design.logoImagePath]);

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

  const patchDesign = useCallback((patch: Partial<BoxArtDesign>) => {
    setDesign((prev) => ({ ...prev, ...patch }));
  }, []);

  const handleSelectPaletteMode = useCallback(
    async (mode: PaletteMode, customAccent?: string) => {
      if (mode === "auto_artwork" && design.coverImagePath) {
        try {
          const pal = await extractBoxArtPalette(design.coverImagePath);
          setDesign((prev) => ({ ...prev, paletteMode: mode, palette: pal }));
          return;
        } catch {
          // fallback below
        }
      }
      setDesign((prev) => ({
        ...prev,
        paletteMode: mode,
        palette: presetPaletteForMode(mode, customAccent ?? prev.palette.accent),
      }));
    },
    [design.coverImagePath],
  );

  async function handleSaveDraft() {
    setBusy(true);
    setError(null);
    try {
      const saved = await savePrintDesign(design, lastExport?.outputPdfPath ?? null);
      setDesign((prev) => ({ ...prev, designId: saved.designId }));
      setStatusMessage(t("views.print.designSavedOk"));
      await refreshSavedDesigns();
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

  return (
    <div className="space-y-4">
      {hydrating && (
        <div className="flex items-center justify-end">
          <span className="inline-flex items-center gap-1.5 rounded-sm border border-emerald-500/40 bg-emerald-500/10 px-2.5 py-1 font-mono text-[11px] text-emerald-300">
            <Sparkles className="h-3.5 w-3.5 animate-pulse" aria-hidden="true" />
            {t("views.print.hydratingMetadata")}
          </span>
        </div>
      )}

      {/* 3-Column Split Studio */}
      <div className="grid gap-4 lg:grid-cols-[260px_1fr_300px]">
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
                  setDesign({ ...parsed, designId: saved.designId });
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
                  setDesign({
                    ...parsed,
                    designId: null,
                    title: t("views.print.copyTitleFormat", { title: parsed.title }),
                  });
                }
              }}
              onDeleteDesign={(id) =>
                void deletePrintDesign(id).then(() => refreshSavedDesigns())
              }
            />
          }
        />

        <BoxArtSvgCanvas
          design={design}
          coverUrl={coverUrl}
          heroUrl={heroUrl}
          logoUrl={logoUrl}
          isLandscapeCover={isLandscapeCover}
          qrMatrix={qrMatrix}
          onChangeDesign={patchDesign}
        />

        <CustomizationInspector
          design={design}
          onChangeDesign={patchDesign}
          onSelectPaletteMode={(mode, acc) => void handleSelectPaletteMode(mode, acc)}
          onAutoDesignReset={() => {
            if (selectedGame) {
              void hydrateForGame(selectedGame, true);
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
      </form>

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
