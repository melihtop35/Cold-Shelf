import {
  Box,
  Eye,
  FlipHorizontal2,
  FlipVertical2,
  ImagePlus,
  Layers,
  Move,
  Redo2,
  RotateCcw,
  RotateCw,
  Trash2,
  Undo2,
  Upload,
  ZoomIn,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { buildBoxArtScene, type BoxArtScene } from "../../../types/ipc";
import { papercraftLayout } from "../papercraftLayout";
import { BoxArt3DViewer } from "../BoxArt3DViewer";
import {
  loadHtmlImage,
  type NaturalSizeMap,
  type SlotUrlMap,
} from "../boxArtTextureRenderer";
import {
  DEFAULT_IMAGE_TRANSFORM,
  getSlotImagePath,
  getSlotTransform,
  getTemplateGeometry,
  patchSlotImagePath,
  patchSlotTransform,
  type ImageSlotId,
} from "../templates";
import { SceneSvgRenderer, type SceneDragPreview } from "./SceneSvgRenderer";
import type { BoxArtSvgCanvasProps } from "./types";

export function BoxArtSvgCanvas({
  design,
  activeSlot,
  onSelectSlot,
  coverUrl,
  heroUrl,
  logoUrl,
  backBgUrl,
  spineUrl,
  discUrl,
  screenshotUrls,
  qrMatrix,
  canUndo,
  canRedo,
  onUndo,
  onRedo,
  onChangeDesign,
  onOpenGalleryForSlot,
  onUploadImageToSlot,
  outputDir,
  onOpenPath,
  onRevealFolder,
}: BoxArtSvgCanvasProps) {
  const { t } = useTranslation();
  const geom = getTemplateGeometry(design.template);
  const paperLayout = design.template === "papercraft_insert" ? papercraftLayout(design) : null;
  const [zoom, setZoom] = useState<"fit" | "100" | "200">("fit");
  const [mode3d, setMode3d] = useState(false);
  const [scene, setScene] = useState<BoxArtScene | null>(null);
  const [snapActive, setSnapActive] = useState<{ x: boolean; y: boolean }>({
    x: false,
    y: false,
  });
  const [dragPreview, setDragPreview] = useState<SceneDragPreview | null>(null);
  const [naturalSizes, setNaturalSizes] = useState<NaturalSizeMap>({});
  const uploadInputRef = useRef<HTMLInputElement | null>(null);
  const svgRef = useRef<SVGSVGElement | null>(null);
  const sceneSeqRef = useRef(0);

  useEffect(() => {
    const svg = svgRef.current;
    if (!svg) return;
    const preventSlotScroll = (event: WheelEvent) => {
      if (event.target instanceof Element && event.target.hasAttribute("data-image-slot")) {
        event.preventDefault();
      }
    };
    svg.addEventListener("wheel", preventSlotScroll, { passive: false });
    return () => svg.removeEventListener("wheel", preventSlotScroll);
  }, [mode3d]);

  const ss0Url = screenshotUrls[0] ?? null;
  const ss1Url = screenshotUrls[1] ?? null;
  const ss2Url = screenshotUrls[2] ?? null;

  const slotUrls: SlotUrlMap = useMemo(
    () => ({
      cover: coverUrl,
      hero: heroUrl,
      logo: logoUrl,
      back_bg: backBgUrl,
      spine: spineUrl,
      disc: discUrl,
      screenshot_0: ss0Url,
      screenshot_1: ss1Url,
      screenshot_2: ss2Url,
    }),
    [coverUrl, heroUrl, logoUrl, backBgUrl, spineUrl, discUrl, ss0Url, ss1Url, ss2Url],
  );

  // Fetch Single-Source BoxArtScene from Rust core whenever design or slot image presence changes
  useEffect(() => {
    const seq = ++sceneSeqRef.current;
    let cancelled = false;
    void buildBoxArtScene(design, true, {
      includePrintMarks: true,
      targetDiscOnly: false,
      hasCoverImage: Boolean(coverUrl),
      hasHeroImage: Boolean(heroUrl),
      hasLogoImage: Boolean(logoUrl),
      hasBackBgImage: Boolean(backBgUrl),
      hasSpineImage: Boolean(spineUrl),
      hasDiscImage: Boolean(discUrl),
      screenshotPresence: [Boolean(ss0Url), Boolean(ss1Url), Boolean(ss2Url)],
    })
      .then((nextScene) => {
        if (!cancelled && seq === sceneSeqRef.current) {
          setScene(nextScene);
        }
      })
      .catch(() => {
        // Keep last valid scene frame cleanly
      });
    return () => {
      cancelled = true;
    };
  }, [design, coverUrl, heroUrl, logoUrl, backBgUrl, spineUrl, discUrl, ss0Url, ss1Url, ss2Url]);

  useEffect(() => {
    const urls = [
      coverUrl,
      heroUrl,
      logoUrl,
      backBgUrl,
      spineUrl,
      discUrl,
      ss0Url,
      ss1Url,
      ss2Url,
    ].filter((u): u is string => Boolean(u));
    if (urls.length === 0) return;
    let cancelled = false;
    void Promise.all(
      urls.map(async (u) => {
        const img = await loadHtmlImage(u);
        if (!img) return null;
        const w = img.naturalWidth || img.width;
        const h = img.naturalHeight || img.height;
        return w > 0 && h > 0 ? ([u, { w, h }] as const) : null;
      }),
    ).then((entries) => {
      if (cancelled) return;
      setNaturalSizes((prev) => {
        let changed = false;
        const next = { ...prev };
        for (const item of entries) {
          if (!item) continue;
          const [u, dim] = item;
          const cur = prev[u];
          if (!cur || cur.w !== dim.w || cur.h !== dim.h) {
            next[u] = dim;
            changed = true;
          }
        }
        return changed ? next : prev;
      });
    });
    return () => {
      cancelled = true;
    };
  }, [coverUrl, heroUrl, logoUrl, backBgUrl, spineUrl, discUrl, ss0Url, ss1Url, ss2Url]);

  const dragRef = useRef<{
    active: boolean;
    slot: ImageSlotId;
    startX: number;
    startY: number;
    origOffsetX: number;
    origOffsetY: number;
    rafId: number | null;
    pendingDx: number;
    pendingDy: number;
    lastDx: number;
    lastDy: number;
  }>({
    active: false,
    slot: "cover",
    startX: 0,
    startY: 0,
    origOffsetX: 0,
    origOffsetY: 0,
    rafId: null,
    pendingDx: 0,
    pendingDy: 0,
    lastDx: 0,
    lastDy: 0,
  });

  const activeTransform = getSlotTransform(design, activeSlot);
  const activePath = getSlotImagePath(design, activeSlot);

  const startSlotDrag = (slot: ImageSlotId, e: React.PointerEvent<SVGElement>) => {
    e.stopPropagation();
    onSelectSlot(slot);
    e.currentTarget.setPointerCapture(e.pointerId);
    const curT = getSlotTransform(design, slot);
    dragRef.current = {
      active: true,
      slot,
      startX: e.clientX,
      startY: e.clientY,
      origOffsetX: curT.offsetX,
      origOffsetY: curT.offsetY,
      rafId: null,
      pendingDx: 0,
      pendingDy: 0,
      lastDx: 0,
      lastDy: 0,
    };
  };

  const moveSlotDrag = (e: React.PointerEvent<SVGElement>) => {
    if (!dragRef.current.active) return;
    dragRef.current.pendingDx = (e.clientX - dragRef.current.startX) * 0.35;
    dragRef.current.pendingDy = (e.clientY - dragRef.current.startY) * 0.35;

    if (dragRef.current.rafId !== null) return;
    dragRef.current.rafId = window.requestAnimationFrame(() => {
      dragRef.current.rafId = null;
      const targetX = Math.max(
        -100,
        Math.min(100, dragRef.current.origOffsetX + dragRef.current.pendingDx),
      );
      const targetY = Math.max(
        -100,
        Math.min(100, dragRef.current.origOffsetY + dragRef.current.pendingDy),
      );
      const snapX = Math.abs(targetX) <= 1.5;
      const snapY = Math.abs(targetY) <= 1.5;
      const nextX = snapX ? 0 : targetX;
      const nextY = snapY ? 0 : targetY;
      const dxMm = Number((nextX - dragRef.current.origOffsetX).toFixed(1));
      const dyMm = Number((nextY - dragRef.current.origOffsetY).toFixed(1));
      dragRef.current.lastDx = dxMm;
      dragRef.current.lastDy = dyMm;
      setSnapActive({ x: snapX, y: snapY });
      setDragPreview({ slot: dragRef.current.slot, dxMm, dyMm });
    });
  };

  const endSlotDrag = () => {
    if (!dragRef.current.active) return;
    if (dragRef.current.rafId !== null) {
      window.cancelAnimationFrame(dragRef.current.rafId);
      dragRef.current.rafId = null;
    }
    const { slot, origOffsetX, origOffsetY, lastDx, lastDy } = dragRef.current;
    dragRef.current.active = false;
    setSnapActive({ x: false, y: false });
    setDragPreview(null);
    if (Math.abs(lastDx) > 0.05 || Math.abs(lastDy) > 0.05) {
      onChangeDesign(
        patchSlotTransform(design, slot, {
          offsetX: Number(Math.max(-100, Math.min(100, origOffsetX + lastDx)).toFixed(1)),
          offsetY: Number(Math.max(-100, Math.min(100, origOffsetY + lastDy)).toFixed(1)),
        }),
        true,
      );
    }
  };

  const handleSlotWheel = (slot: ImageSlotId, e: React.WheelEvent<SVGElement>) => {
    if (activeSlot !== slot) return;
    e.stopPropagation();
    const curT = getSlotTransform(design, slot);
    const delta = e.deltaY < 0 ? 0.08 : -0.08;
    const nextZoom = Math.max(
      0.35,
      Math.min(3.5, Number((curT.zoom + delta).toFixed(2))),
    );
    onChangeDesign(patchSlotTransform(design, slot, { zoom: nextZoom }), false);
  };

  const handleSlotDrop = (slot: ImageSlotId, e: React.DragEvent<SVGElement>) => {
    e.preventDefault();
    e.stopPropagation();
    const file = e.dataTransfer.files?.[0];
    if (file && file.type.startsWith("image/")) {
      onSelectSlot(slot);
      onUploadImageToSlot(slot, file);
    }
  };

  return (
    <div className="flex flex-col rounded-md border border-white/[0.08] bg-[color:var(--surface-panel)]">
      {/* Canvas Interactive Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/[0.08] bg-[#0D0F14] px-3 py-2">
        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={() => setMode3d(false)}
            className={`inline-flex items-center gap-1 rounded-sm px-2.5 py-1 text-[11px] font-semibold ${
              !mode3d
                ? "bg-amber-500 text-zinc-950"
                : "border border-white/10 bg-[color:var(--surface-plate)] text-zinc-300"
            }`}
          >
            <Layers className="h-3 w-3" aria-hidden="true" />
            {t("views.print.previewMode2D")}
          </button>
          <button
            type="button"
            onClick={() => setMode3d(true)}
            className={`inline-flex items-center gap-1 rounded-sm px-2.5 py-1 text-[11px] font-semibold ${
              mode3d
                ? "bg-amber-500 text-zinc-950"
                : "border border-white/10 bg-[color:var(--surface-plate)] text-zinc-300"
            }`}
          >
            <Box className="h-3 w-3" aria-hidden="true" />
            {t("views.print.previewMode3D")}
          </button>
          <span className="ml-1 font-mono text-[10px] text-zinc-400">
            {paperLayout ? `${paperLayout.width.toFixed(1)} × ${paperLayout.height.toFixed(1)} mm · ${paperLayout.spine.toFixed(1)}mm` : (
              <>{geom.trimWidthMm} × {geom.trimHeightMm} mm
                {geom.spineWidthMm > 0 ? ` · ${geom.spineWidthMm}mm` : ""}</>
            )}
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            disabled={!canUndo}
            onClick={onUndo}
            title={t("views.print.actions.undo")}
            className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-2 py-1 text-[10px] text-zinc-300 hover:text-white disabled:opacity-40"
          >
            <Undo2 className="h-3 w-3" aria-hidden="true" />
          </button>
          <button
            type="button"
            disabled={!canRedo}
            onClick={onRedo}
            title={t("views.print.actions.redo")}
            className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-2 py-1 text-[10px] text-zinc-300 hover:text-white disabled:opacity-40"
          >
            <Redo2 className="h-3 w-3" aria-hidden="true" />
          </button>

          <button
            type="button"
            onClick={() =>
              onChangeDesign({
                showBleedAndCropMarks: !design.showBleedAndCropMarks,
                showFoldGuides: !design.showFoldGuides,
              })
            }
            className={`inline-flex items-center gap-1 rounded-sm border px-2 py-1 text-[10px] ${
              design.showBleedAndCropMarks
                ? "border-amber-500/40 bg-amber-500/10 text-amber-300"
                : "border-white/10 text-zinc-400"
            }`}
          >
            <Eye className="h-3 w-3" aria-hidden="true" />
            {t("views.print.toggleGuides")}
          </button>

          <button
            type="button"
            onClick={() =>
              onChangeDesign(
                patchSlotTransform(design, activeSlot, DEFAULT_IMAGE_TRANSFORM),
              )
            }
            className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[color:var(--surface-plate)] px-2 py-1 text-[10px] text-zinc-300 hover:text-white"
          >
            <RotateCcw className="h-3 w-3" aria-hidden="true" />
            {t("views.print.resetFraming")}
          </button>

          {!mode3d && (
            <div className="flex items-center rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-0.5 font-mono text-[10px]">
              <ZoomIn className="mx-1 h-3 w-3 text-zinc-500" aria-hidden="true" />
              {(["fit", "100", "200"] as const).map((z) => (
                <button
                  key={z}
                  type="button"
                  onClick={() => setZoom(z)}
                  className={`rounded-sm px-1.5 py-0.5 ${
                    zoom === z
                      ? "bg-amber-500 font-bold text-zinc-950"
                      : "text-zinc-400 hover:text-white"
                  }`}
                >
                  {z === "fit"
                    ? t("views.print.zoomFit")
                    : z === "100"
                      ? t("views.print.zoom100")
                      : t("views.print.zoom200")}
                </button>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* Active Image Slot Quick Action Strip (2D mode) */}
      {!mode3d && (
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/[0.06] bg-[#0B0D12] px-3 py-1.5 text-[11px]">
          <div className="flex items-center gap-1.5">
            <span className="font-mono text-[10px] uppercase tracking-wider text-zinc-500">
              {t("views.print.slotBar.activeSlot")}:
            </span>
            <span className="rounded-sm bg-amber-500/20 px-2 py-0.5 font-mono text-[10px] font-bold text-amber-300">
              {t(`views.print.slots.${activeSlot}`)}
            </span>
          </div>

          <div className="flex flex-wrap items-center gap-1">
            <input
              ref={uploadInputRef}
              type="file"
              accept="image/png,image/jpeg,image/webp,image/gif"
              className="hidden"
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (f) onUploadImageToSlot(activeSlot, f);
                e.target.value = "";
              }}
            />
            <button
              type="button"
              onClick={() => onOpenGalleryForSlot(activeSlot)}
              className="inline-flex items-center gap-1 rounded-sm border border-amber-500/40 bg-amber-500/10 px-2 py-0.5 text-[10px] font-semibold text-amber-300 hover:bg-amber-500 hover:text-zinc-950"
            >
              <ImagePlus className="h-3 w-3" aria-hidden="true" />
              {t("views.print.slotBar.pickGallery")}
            </button>
            <button
              type="button"
              onClick={() => uploadInputRef.current?.click()}
              className="inline-flex items-center gap-1 rounded-sm border border-white/15 bg-[color:var(--surface-plate)] px-2 py-0.5 text-[10px] text-zinc-200 hover:border-amber-400"
            >
              <Upload className="h-3 w-3" aria-hidden="true" />
              {t("views.print.slotBar.upload")}
            </button>
            <div
              role="group"
              className="inline-flex rounded-sm border border-white/10 bg-[color:var(--surface-base)] p-0.5 text-[10px]"
            >
              {(["cover", "contain"] as const).map((mode) => {
                const isActive = (activeTransform.fitMode || "cover") === mode;
                return (
                  <button
                    key={mode}
                    type="button"
                    aria-pressed={isActive}
                    onClick={() =>
                      onChangeDesign(
                        patchSlotTransform(design, activeSlot, { fitMode: mode }),
                      )
                    }
                    className={`rounded-xs px-2 py-0.5 font-medium transition-colors ${
                      isActive
                        ? "bg-amber-500 font-bold text-zinc-950"
                        : "text-zinc-300 hover:text-white"
                    }`}
                  >
                    {mode === "contain"
                      ? t("views.print.slotBar.fitContain")
                      : t("views.print.slotBar.fitCover")}
                  </button>
                );
              })}
            </div>
            <button
              type="button"
              onClick={() =>
                onChangeDesign(
                  patchSlotTransform(design, activeSlot, {
                    rotationDeg:
                      ((activeTransform.rotationDeg - 90 + 540) % 360) - 180,
                  }),
                )
              }
              title={t("views.print.slotBar.rotateLeft")}
              className="rounded-sm border border-white/10 bg-[color:var(--surface-plate)] p-1 text-zinc-300 hover:text-white"
            >
              <RotateCcw className="h-3 w-3" aria-hidden="true" />
            </button>
            <button
              type="button"
              onClick={() =>
                onChangeDesign(
                  patchSlotTransform(design, activeSlot, {
                    rotationDeg:
                      ((activeTransform.rotationDeg + 90 + 540) % 360) - 180,
                  }),
                )
              }
              title={t("views.print.slotBar.rotateRight")}
              className="rounded-sm border border-white/10 bg-[color:var(--surface-plate)] p-1 text-zinc-300 hover:text-white"
            >
              <RotateCw className="h-3 w-3" aria-hidden="true" />
            </button>
            <button
              type="button"
              onClick={() =>
                onChangeDesign(
                  patchSlotTransform(design, activeSlot, {
                    flipX: !activeTransform.flipX,
                  }),
                )
              }
              title={t("views.print.slotBar.flipH")}
              className={`rounded-sm border p-1 ${
                activeTransform.flipX
                  ? "border-amber-400 bg-amber-500/20 text-amber-300"
                  : "border-white/10 bg-[color:var(--surface-plate)] text-zinc-300 hover:text-white"
              }`}
            >
              <FlipHorizontal2 className="h-3 w-3" aria-hidden="true" />
            </button>
            <button
              type="button"
              onClick={() =>
                onChangeDesign(
                  patchSlotTransform(design, activeSlot, {
                    flipY: !activeTransform.flipY,
                  }),
                )
              }
              title={t("views.print.slotBar.flipV")}
              className={`rounded-sm border p-1 ${
                activeTransform.flipY
                  ? "border-amber-400 bg-amber-500/20 text-amber-300"
                  : "border-white/10 bg-[color:var(--surface-plate)] text-zinc-300 hover:text-white"
              }`}
            >
              <FlipVertical2 className="h-3 w-3" aria-hidden="true" />
            </button>
            {activePath && (
              <button
                type="button"
                onClick={() =>
                  onChangeDesign(patchSlotImagePath(design, activeSlot, null))
                }
                title={t("views.print.slotBar.clear")}
                className="rounded-sm border border-rose-500/30 bg-rose-500/10 p-1 text-rose-300 hover:bg-rose-500/20"
              >
                <Trash2 className="h-3 w-3" aria-hidden="true" />
              </button>
            )}
          </div>
        </div>
      )}

      {/* Live Preview Stage */}
      <div className="relative flex min-h-[470px] flex-1 items-center justify-center overflow-auto bg-[color:var(--console-bg)] p-5">
        {mode3d ? (
          <BoxArt3DViewer
            design={design}
            coverUrl={coverUrl}
            heroUrl={heroUrl}
            logoUrl={logoUrl}
            backBgUrl={backBgUrl}
            spineUrl={spineUrl}
            discUrl={discUrl}
            screenshotUrls={screenshotUrls}
            qrMatrix={qrMatrix}
            outputDir={outputDir}
            onOpenPath={onOpenPath}
            onRevealFolder={onRevealFolder}
          />
        ) : (
          <svg
            ref={svgRef}
            viewBox={`0 0 ${scene?.widthMm ?? geom.pageWidthMm} ${scene?.heightMm ?? geom.pageHeightMm}`}
            aria-label={t("views.print.title")}
            className="rounded-sm bg-[#FCFCFA] shadow-2xl"
            style={{
              width:
                zoom === "fit"
                  ? "100%"
                  : zoom === "100"
                    ? `${geom.pageWidthMm * 3}px`
                    : `${geom.pageWidthMm * 5.2}px`,
              maxWidth: zoom === "fit" ? "760px" : undefined,
              height: "auto",
            }}
          >
            <rect
              x={0}
              y={0}
              width={scene?.widthMm ?? geom.pageWidthMm}
              height={scene?.heightMm ?? geom.pageHeightMm}
              fill="#FCFCFA"
            />
            {!scene && (
              <rect
                x={geom.originXMm}
                y={geom.originYMm}
                width={Math.max(20, geom.backWidthMm + geom.spineWidthMm + geom.frontWidthMm)}
                height={Math.max(20, geom.trimHeightMm)}
                rx={1}
                fill="#111318"
                stroke="#F59E0B"
                strokeWidth={0.4}
                strokeOpacity={0.35}
              />
            )}
            <SceneSvgRenderer
              scene={scene}
              design={design}
              slotUrls={slotUrls}
              naturalSizes={naturalSizes}
              t={t}
              activeSlot={activeSlot}
              snapActive={snapActive}
              dragPreview={dragPreview}
              onStartSlotDrag={startSlotDrag}
              onMoveSlotDrag={moveSlotDrag}
              onEndSlotDrag={endSlotDrag}
              onWheelSlot={handleSlotWheel}
              onDoubleClickSlot={onOpenGalleryForSlot}
              onDropOnSlot={handleSlotDrop}
            />
          </svg>
        )}
      </div>

      <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1.5 border-t border-white/[0.06] bg-[#0D0F14] px-3 py-2 font-mono text-[10px] text-zinc-300">
        <span className="inline-flex min-w-0 flex-1 items-center gap-1.5">
          <Move className="h-3 w-3 shrink-0 text-amber-400" aria-hidden="true" />
          <span className="truncate" title={t("views.print.dragToPanHint")}>
            {t("views.print.dragToPanHint")}
          </span>
        </span>
        <span
          data-testid="canvas-framing-status"
          className="shrink-0 whitespace-nowrap rounded-xs border border-white/10 bg-[color:var(--surface-base)] px-2 py-0.5 text-zinc-200"
        >
          {t("views.print.canvas.framingStatus", {
            zoom: activeTransform.zoom.toFixed(2),
            x: dragPreview && dragPreview.slot === activeSlot
              ? Number((activeTransform.offsetX + dragPreview.dxMm).toFixed(1))
              : activeTransform.offsetX,
            y: dragPreview && dragPreview.slot === activeSlot
              ? Number((activeTransform.offsetY + dragPreview.dyMm).toFixed(1))
              : activeTransform.offsetY,
          })}
        </span>
      </div>
    </div>
  );
}
