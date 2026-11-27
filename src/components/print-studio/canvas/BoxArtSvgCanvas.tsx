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
import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { computeSlotImageRect, loadHtmlImage } from "../boxArtTextureRenderer";
import {
  DEFAULT_IMAGE_TRANSFORM,
  getSlotImagePath,
  getSlotTransform,
  getTemplateGeometry,
  patchSlotImagePath,
  patchSlotTransform,
  type ImageSlotId,
} from "../templates";
import { BoxArt3DViewer } from "../BoxArt3DViewer";
import { CdJewelSvg } from "./CdJewelSvg";
import { GameCardSvg } from "./GameCardSvg";
import { PapercraftSvg } from "./PapercraftSvg";
import { StickerSheetSvg } from "./StickerSheetSvg";
import {
  SvgPrintMarks,
  buildSlotCssFilter,
  buildSlotSvgTransform,
} from "./SvgPrintMarks";
import { WrapCaseSvg } from "./WrapCaseSvg";
import type { BoxArtSvgCanvasProps, CanvasRenderContext } from "./types";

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
  isLandscapeCover = false,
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
  const uid = useId().replace(/[^a-zA-Z0-9]/g, "");
  const geom = getTemplateGeometry(design.template);
  const [zoom, setZoom] = useState<"fit" | "100" | "200">("fit");
  const [mode3d, setMode3d] = useState(false);
  const [snapActive, setSnapActive] = useState<{ x: boolean; y: boolean }>({
    x: false,
    y: false,
  });
  const [naturalSizes, setNaturalSizes] = useState<Record<string, { w: number; h: number }>>({});
  const uploadInputRef = useRef<HTMLInputElement | null>(null);

  const ss0Url = screenshotUrls[0] ?? null;
  const ss1Url = screenshotUrls[1] ?? null;
  const ss2Url = screenshotUrls[2] ?? null;

  useEffect(() => {
    const urls = [coverUrl, heroUrl, logoUrl, backBgUrl, spineUrl, discUrl, ss0Url, ss1Url, ss2Url].filter(
      (u): u is string => Boolean(u),
    );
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
    };
  };

  const moveSlotDrag = (e: React.PointerEvent<SVGElement>) => {
    if (!dragRef.current.active) return;
    const dxMm = (e.clientX - dragRef.current.startX) * 0.35;
    const dyMm = (e.clientY - dragRef.current.startY) * 0.35;
    dragRef.current.pendingDx = dxMm;
    dragRef.current.pendingDy = dyMm;

    if (dragRef.current.rafId !== null) return;
    dragRef.current.rafId = window.requestAnimationFrame(() => {
      dragRef.current.rafId = null;
      let nextX = Math.max(
        -100,
        Math.min(100, dragRef.current.origOffsetX + dragRef.current.pendingDx),
      );
      let nextY = Math.max(
        -100,
        Math.min(100, dragRef.current.origOffsetY + dragRef.current.pendingDy),
      );
      const snapX = Math.abs(nextX) <= 1.5;
      const snapY = Math.abs(nextY) <= 1.5;
      if (snapX) nextX = 0;
      if (snapY) nextY = 0;
      setSnapActive({ x: snapX, y: snapY });
      onChangeDesign(
        patchSlotTransform(design, dragRef.current.slot, {
          offsetX: Number(nextX.toFixed(1)),
          offsetY: Number(nextY.toFixed(1)),
        }),
        false,
      );
    });
  };

  const endSlotDrag = () => {
    if (!dragRef.current.active) return;
    if (dragRef.current.rafId !== null) {
      window.cancelAnimationFrame(dragRef.current.rafId);
      dragRef.current.rafId = null;
    }
    dragRef.current.active = false;
    setSnapActive({ x: false, y: false });
    onChangeDesign({}, true);
  };

  const handleSlotWheel = (slot: ImageSlotId, e: React.WheelEvent<SVGElement>) => {
    if (activeSlot !== slot) return;
    e.preventDefault();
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

  function renderSlotImage(
    slot: ImageSlotId,
    url: string | null,
    x: number,
    y: number,
    w: number,
    h: number,
    clipId: string,
    defaultPreserve: "slice" | "meet" = "slice",
  ) {
    if (!url) return null;
    const tSlot = getSlotTransform(design, slot);
    const effectiveFitMode: "cover" | "contain" =
      tSlot.fitMode === "contain" || (defaultPreserve === "meet" && tSlot.fitMode !== "cover")
        ? "contain"
        : "cover";
    const dim = naturalSizes[url];

    if (dim && dim.w > 0 && dim.h > 0) {
      const rect = computeSlotImageRect(
        dim.w,
        dim.h,
        x,
        y,
        w,
        h,
        { ...tSlot, fitMode: effectiveFitMode },
        1,
      );
      return (
        <g clipPath={`url(#${clipId})`} opacity={tSlot.opacity}>
          <image
            href={url}
            x={rect.drawX}
            y={rect.drawY}
            width={rect.drawW}
            height={rect.drawH}
            preserveAspectRatio="none"
            transform={buildSlotSvgTransform(rect.cx, rect.cy, tSlot)}
            style={{ filter: buildSlotCssFilter(tSlot) }}
          />
        </g>
      );
    }

    const scaledW = w * tSlot.zoom;
    const scaledH = h * tSlot.zoom;
    const imgX = x + (w - scaledW) * 0.5 + tSlot.offsetX;
    const imgY = y + (h - scaledH) * 0.5 + tSlot.offsetY;
    const cx = x + w * 0.5 + tSlot.offsetX;
    const cy = y + h * 0.5 + tSlot.offsetY;
    const preserve = effectiveFitMode === "contain" ? "xMidYMid meet" : "xMidYMid slice";

    return (
      <g clipPath={`url(#${clipId})`} opacity={tSlot.opacity}>
        <image
          href={url}
          x={imgX}
          y={imgY}
          width={scaledW}
          height={scaledH}
          preserveAspectRatio={preserve}
          transform={buildSlotSvgTransform(cx, cy, tSlot)}
          style={{ filter: buildSlotCssFilter(tSlot) }}
        />
      </g>
    );
  }

  function renderInteractiveSlotOverlay(
    slot: ImageSlotId,
    x: number,
    y: number,
    w: number,
    h: number,
    label?: string,
  ) {
    const isSelected = activeSlot === slot;
    return (
      <g>
        {isSelected && (
          <g pointerEvents="none">
            <rect
              x={x + 0.4}
              y={y + 0.4}
              width={Math.max(1, w - 0.8)}
              height={Math.max(1, h - 0.8)}
              fill="none"
              stroke="#F59E0B"
              strokeWidth={0.55}
              strokeDasharray="1.8 1.1"
            />
            {snapActive.x && (
              <line
                x1={x + w * 0.5}
                y1={y}
                x2={x + w * 0.5}
                y2={y + h}
                stroke="#10B981"
                strokeWidth={0.35}
                strokeDasharray="1.2 1"
              />
            )}
            {snapActive.y && (
              <line
                x1={x}
                y1={y + h * 0.5}
                x2={x + w}
                y2={y + h * 0.5}
                stroke="#10B981"
                strokeWidth={0.35}
                strokeDasharray="1.2 1"
              />
            )}
            {label && (
              <g>
                <rect
                  x={x + 1}
                  y={y + 1}
                  width={Math.min(w - 2, label.length * 1.5 + 4)}
                  height={4.2}
                  fill="#F59E0B"
                  rx={0.5}
                />
                <text
                  x={x + 2.2}
                  y={y + 3.8}
                  fill="#090A0D"
                  fontSize={2.1}
                  fontWeight="bold"
                  fontFamily="monospace"
                >
                  {label}
                </text>
              </g>
            )}
          </g>
        )}
        <rect
          x={x}
          y={y}
          width={w}
          height={h}
          fill="transparent"
          className={
            isSelected ? "cursor-grab active:cursor-grabbing" : "cursor-pointer"
          }
          onPointerDown={(e) => startSlotDrag(slot, e)}
          onPointerMove={moveSlotDrag}
          onPointerUp={endSlotDrag}
          onWheel={(e) => handleSlotWheel(slot, e)}
          onDoubleClick={(e) => {
            e.stopPropagation();
            onOpenGalleryForSlot(slot);
          }}
          onDragOver={(e) => e.preventDefault()}
          onDrop={(e) => handleSlotDrop(slot, e)}
        />
      </g>
    );
  }

  const ctx: CanvasRenderContext = {
    design,
    geom,
    uid,
    t,
    activeSlot,
    coverUrl,
    heroUrl,
    logoUrl,
    backBgUrl,
    spineUrl,
    screenshotUrls,
    isLandscapeCover,
    qrMatrix,
    renderSlotImage,
    renderInteractiveSlotOverlay,
  };

  function renderSheetContent() {
    switch (design.template) {
      case "bluray_case":
      case "dvd_case":
        return <WrapCaseSvg ctx={ctx} />;
      case "cd_jewel":
        return <CdJewelSvg ctx={ctx} />;
      case "game_card":
        return <GameCardSvg ctx={ctx} />;
      case "papercraft_insert":
        return <PapercraftSvg ctx={ctx} />;
      case "sticker_sheet":
        return <StickerSheetSvg ctx={ctx} />;
    }
  }

  return (
    <div className="flex flex-col rounded-md border border-white/[0.08] bg-[#111318]">
      {/* Canvas Interactive Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/[0.08] bg-[#0D0F14] px-3 py-2">
        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={() => setMode3d(false)}
            className={`inline-flex items-center gap-1 rounded-sm px-2.5 py-1 text-[11px] font-semibold ${
              !mode3d
                ? "bg-amber-500 text-zinc-950"
                : "border border-white/10 bg-[#181B22] text-zinc-300"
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
                : "border border-white/10 bg-[#181B22] text-zinc-300"
            }`}
          >
            <Box className="h-3 w-3" aria-hidden="true" />
            {t("views.print.previewMode3D")}
          </button>
          <span className="ml-1 font-mono text-[10px] text-zinc-400">
            {geom.trimWidthMm} × {geom.trimHeightMm} mm
            {geom.spineWidthMm > 0 ? ` · ${geom.spineWidthMm}mm` : ""}
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            disabled={!canUndo}
            onClick={onUndo}
            title={t("views.print.actions.undo")}
            className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[#181B22] px-2 py-1 text-[10px] text-zinc-300 hover:text-white disabled:opacity-40"
          >
            <Undo2 className="h-3 w-3" aria-hidden="true" />
          </button>
          <button
            type="button"
            disabled={!canRedo}
            onClick={onRedo}
            title={t("views.print.actions.redo")}
            className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[#181B22] px-2 py-1 text-[10px] text-zinc-300 hover:text-white disabled:opacity-40"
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
            className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[#181B22] px-2 py-1 text-[10px] text-zinc-300 hover:text-white"
          >
            <RotateCcw className="h-3 w-3" aria-hidden="true" />
            {t("views.print.resetFraming")}
          </button>

          {!mode3d && (
            <div className="flex items-center rounded-sm border border-white/10 bg-[#090A0D] p-0.5 font-mono text-[10px]">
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
              className="inline-flex items-center gap-1 rounded-sm border border-white/15 bg-[#181B22] px-2 py-0.5 text-[10px] text-zinc-200 hover:border-amber-400"
            >
              <Upload className="h-3 w-3" aria-hidden="true" />
              {t("views.print.slotBar.upload")}
            </button>
            <div
              role="group"
              className="inline-flex rounded-sm border border-white/10 bg-[#090A0D] p-0.5 text-[10px]"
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
              className="rounded-sm border border-white/10 bg-[#181B22] p-1 text-zinc-300 hover:text-white"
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
              className="rounded-sm border border-white/10 bg-[#181B22] p-1 text-zinc-300 hover:text-white"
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
                  : "border-white/10 bg-[#181B22] text-zinc-300 hover:text-white"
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
                  : "border-white/10 bg-[#181B22] text-zinc-300 hover:text-white"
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
      <div className="relative flex min-h-[470px] flex-1 items-center justify-center overflow-auto bg-[#07080B] p-5">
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
            viewBox={`0 0 ${geom.pageWidthMm} ${geom.pageHeightMm}`}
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
              width={geom.pageWidthMm}
              height={geom.pageHeightMm}
              fill="#FCFCFA"
            />
            {renderSheetContent()}
            <SvgPrintMarks design={design} geom={geom} t={t} />
          </svg>
        )}
      </div>

      <div className="flex items-center justify-between border-t border-white/[0.06] bg-[#0D0F14] px-3 py-1.5 font-mono text-[10px] text-zinc-400">
        <span className="inline-flex items-center gap-1.5">
          <Move className="h-3 w-3 text-amber-400" aria-hidden="true" />
          {t("views.print.dragToPanHint")}
        </span>
        <span>
          {t("views.print.canvas.framingStatus", {
            zoom: activeTransform.zoom.toFixed(2),
            x: activeTransform.offsetX,
            y: activeTransform.offsetY,
          })}
        </span>
      </div>
    </div>
  );
}
