import {
  Box,
  Eye,
  FlipHorizontal2,
  FlipVertical2,
  ImagePlus,
  Layers,
  Maximize2,
  Move,
  Redo2,
  RotateCcw,
  RotateCw,
  Trash2,
  Undo2,
  Upload,
  ZoomIn,
} from "lucide-react";
import { useId, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  formatBytes,
  type BoxArtDesign,
  type ImageSlotTransform,
  type QrMatrixDto,
} from "../../types/ipc";
import { localizeBuildVersion, localizeMediaLabel } from "../../utils/i18nFormat";
import { BoxArt3DViewer } from "./BoxArt3DViewer";
import {
  CALIBRATION_RULER_SPEC,
  computeBackLayout,
  computeFrontLayout,
  computeSpineLayout,
  computeStickerSlots,
  getCropMarkBoxes,
  wrapPlainLines,
} from "./layoutMetrics";
import {
  DEFAULT_IMAGE_TRANSFORM,
  getSlotImagePath,
  getSlotTransform,
  getTemplateGeometry,
  patchSlotImagePath,
  patchSlotTransform,
  type ImageSlotId,
} from "./templates";

interface BoxArtSvgCanvasProps {
  design: BoxArtDesign;
  activeSlot: ImageSlotId;
  onSelectSlot: (slot: ImageSlotId) => void;
  coverUrl: string | null;
  heroUrl: string | null;
  logoUrl: string | null;
  backBgUrl: string | null;
  spineUrl: string | null;
  discUrl: string | null;
  screenshotUrls: Array<string | null>;
  isLandscapeCover?: boolean;
  qrMatrix: QrMatrixDto | null;
  canUndo: boolean;
  canRedo: boolean;
  onUndo: () => void;
  onRedo: () => void;
  onChangeDesign: (patch: Partial<BoxArtDesign>, commitHistory?: boolean) => void;
  onOpenGalleryForSlot: (slot: ImageSlotId) => void;
  onUploadImageToSlot: (slot: ImageSlotId, file: File) => void;
}

function QrSvgBlock({
  qrMatrix,
  x,
  y,
  size,
}: {
  qrMatrix: QrMatrixDto | null;
  x: number;
  y: number;
  size: number;
}) {
  const pathD = useMemo(() => {
    if (!qrMatrix || qrMatrix.side <= 0) return "";
    const pad = 1.2;
    const inner = Math.max(2, size - pad * 2);
    const cell = inner / qrMatrix.side;
    const parts: string[] = [];
    for (let i = 0; i < qrMatrix.modules.length; i++) {
      if (!qrMatrix.modules[i]) continue;
      const r = Math.floor(i / qrMatrix.side);
      const c = i % qrMatrix.side;
      const mx = (x + pad + c * cell).toFixed(3);
      const my = (y + pad + r * cell).toFixed(3);
      const cw = (cell * 1.03).toFixed(3);
      parts.push(`M${mx} ${my}h${cw}v${cw}h-${cw}z`);
    }
    return parts.join("");
  }, [qrMatrix, x, y, size]);

  if (!qrMatrix || qrMatrix.side <= 0) {
    return (
      <g>
        <rect x={x} y={y} width={size} height={size} fill="#F8FAFC" rx={0.8} />
        <rect x={x + 3} y={y + 3} width={size - 6} height={size - 6} fill="#1E293B" opacity={0.18} />
      </g>
    );
  }

  return (
    <g>
      <rect x={x} y={y} width={size} height={size} fill="#F8FAFC" />
      <path d={pathD} fill="#090A0D" />
    </g>
  );
}

function buildSlotSvgTransform(
  cx: number,
  cy: number,
  t: ImageSlotTransform,
): string | undefined {
  const ops: string[] = [];
  if (Math.abs(t.rotationDeg) > 0.05) {
    ops.push(`rotate(${t.rotationDeg} ${cx} ${cy})`);
  }
  if (t.flipX || t.flipY) {
    ops.push(`translate(${cx} ${cy}) scale(${t.flipX ? -1 : 1} ${t.flipY ? -1 : 1}) translate(${-cx} ${-cy})`);
  }
  return ops.length > 0 ? ops.join(" ") : undefined;
}

function buildSlotCssFilter(t: ImageSlotTransform): string | undefined {
  const b = t.brightness ?? 1;
  const c = t.contrast ?? 1;
  const s = t.saturation ?? 1;
  if (Math.abs(b - 1) < 0.01 && Math.abs(c - 1) < 0.01 && Math.abs(s - 1) < 0.01) {
    return undefined;
  }
  return `brightness(${b}) contrast(${c}) saturate(${s})`;
}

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
}: BoxArtSvgCanvasProps) {
  const { t } = useTranslation();
  const uid = useId().replace(/[^a-zA-Z0-9]/g, "");
  const geom = getTemplateGeometry(design.template);
  const [zoom, setZoom] = useState<"fit" | "100" | "200">("fit");
  const [mode3d, setMode3d] = useState(false);
  const [snapActive, setSnapActive] = useState<{ x: boolean; y: boolean }>({ x: false, y: false });
  const uploadInputRef = useRef<HTMLInputElement | null>(null);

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
      let nextX = Math.max(-50, Math.min(50, dragRef.current.origOffsetX + dragRef.current.pendingDx));
      let nextY = Math.max(-50, Math.min(50, dragRef.current.origOffsetY + dragRef.current.pendingDy));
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
    const nextZoom = Math.max(0.4, Math.min(3.0, Number((curT.zoom + delta).toFixed(2))));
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
    const scaledW = w * tSlot.zoom;
    const scaledH = h * tSlot.zoom;
    const imgX = x + (w - scaledW) * 0.5 + tSlot.offsetX;
    const imgY = y + (h - scaledH) * 0.5 + tSlot.offsetY;
    const cx = x + w * 0.5 + tSlot.offsetX;
    const cy = y + h * 0.5 + tSlot.offsetY;
    const preserve =
      tSlot.fitMode === "contain"
        ? "xMidYMid meet"
        : defaultPreserve === "meet"
          ? "xMidYMid meet"
          : "xMidYMid slice";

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
                <rect x={x + 1} y={y + 1} width={Math.min(w - 2, label.length * 1.5 + 4)} height={4.2} fill="#F59E0B" rx={0.5} />
                <text x={x + 2.2} y={y + 3.8} fill="#090A0D" fontSize={2.1} fontWeight="bold" fontFamily="monospace">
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
          className={isSelected ? "cursor-grab active:cursor-grabbing" : "cursor-pointer"}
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

  const pal = design.palette;
  const x0 = geom.originXMm;
  const y0 = geom.originYMm;

  function renderBorderFrameSvg(x: number, y: number, w: number, h: number) {
    if (design.borderFrame === "thin") {
      return (
        <rect
          x={x + 2.5}
          y={y + 2.5}
          width={Math.max(2, w - 5)}
          height={Math.max(2, h - 5)}
          fill="none"
          stroke={pal.accent}
          strokeWidth={0.35}
          opacity={0.85}
        />
      );
    }
    if (design.borderFrame === "double") {
      return (
        <g fill="none" stroke={pal.accent}>
          <rect x={x + 2.2} y={y + 2.2} width={Math.max(2, w - 4.4)} height={Math.max(2, h - 4.4)} strokeWidth={0.4} opacity={0.85} />
          <rect x={x + 3.8} y={y + 3.8} width={Math.max(2, w - 7.6)} height={Math.max(2, h - 7.6)} strokeWidth={0.2} opacity={0.55} />
        </g>
      );
    }
    if (design.borderFrame === "retro_corner") {
      const m = 2.6;
      const l = 8;
      return (
        <g stroke={pal.accent} strokeWidth={0.55} fill="none">
          {[x + m, x + w - m].map((cx, ix) =>
            [y + m, y + h - m].map((cy, iy) => {
              const sx = ix === 0 ? 1 : -1;
              const sy = iy === 0 ? 1 : -1;
              return (
                <path key={`${ix}-${iy}`} d={`M ${cx + sx * l} ${cy} L ${cx} ${cy} L ${cx} ${cy + sy * l}`} />
              );
            }),
          )}
        </g>
      );
    }
    return null;
  }

  function renderFrontGroup(x: number, y: number, w: number, h: number, clipId: string) {
    const storeText = t(`stores.${design.store}`);
    const L = computeFrontLayout(w, h, design, storeText, x, y);
    const coverT = getSlotTransform(design, "cover");
    const fontFamilyCss =
      design.fontFamily === "mono" ? "monospace" : design.fontFamily === "serif" ? "serif" : "sans-serif";
    const ovAlpha = Math.max(0, Math.min(1, design.frontOverlayOpacity ?? 0.72));
    const logoBox = L.logoBox;

    return (
      <g>
        <defs>
          <clipPath id={clipId}>
            <rect x={x} y={L.artY} width={w} height={L.artH} />
          </clipPath>
          <clipPath id={`${clipId}-logo`}>
            <rect x={logoBox.x} y={logoBox.y} width={logoBox.w} height={logoBox.h} />
          </clipPath>
        </defs>
        {L.headerH > 0 && (
          <g>
            <rect x={x} y={y} width={w} height={L.headerH} fill={pal.surfaceAlt} />
            <rect x={x} y={y + L.headerH - 0.7} width={w} height={0.7} fill={pal.accent} />
            <text
              x={x + L.pad}
              y={y + L.headerH * 0.66}
              fill={pal.accent}
              fontSize={L.headerFont}
              fontWeight="bold"
              fontFamily={fontFamilyCss}
            >
              {L.headerCompact ? "COLDSHELF" : t("views.print.canvas.headerBand")}
            </text>
            {design.showStoreBadge && (
              <text
                x={x + w - L.pad}
                y={y + L.headerH * 0.66}
                textAnchor="end"
                fill={pal.textPrimary}
                fontSize={L.headerStoreFont}
                fontFamily="monospace"
              >
                {storeText.toUpperCase()}
              </text>
            )}
          </g>
        )}

        <rect x={x} y={L.artY} width={w} height={L.artH} fill={pal.surface} />
        {coverUrl ? (
          <g clipPath={`url(#${clipId})`}>
            {isLandscapeCover && coverT.zoom === 1 && coverT.rotationDeg === 0 && coverT.fitMode === "cover" ? (
              <>
                <image
                  href={coverUrl}
                  x={x}
                  y={L.artY}
                  width={w}
                  height={L.artH}
                  opacity={0.28}
                  preserveAspectRatio="xMidYMid slice"
                />
                <image
                  href={coverUrl}
                  x={x + L.pad + coverT.offsetX}
                  y={L.artY + L.pad + coverT.offsetY}
                  width={Math.max(10, w - L.pad * 2)}
                  height={Math.max(10, L.artH - L.footerH - L.pad * 2)}
                  preserveAspectRatio="xMidYMid meet"
                  style={{ filter: buildSlotCssFilter(coverT) }}
                />
              </>
            ) : (
              renderSlotImage("cover", coverUrl, x, L.artY, w, L.artH, clipId)
            )}
            {design.frontOverlayStyle === "minimal" && (
              <rect x={x} y={y + h - L.overlayH} width={w} height={L.overlayH} fill="#090A0D" fillOpacity={ovAlpha * 0.72} />
            )}
            {design.frontOverlayStyle === "solid_bar" && (
              <>
                <rect x={x} y={y + h - L.overlayH} width={w} height={L.overlayH} fill={pal.surfaceAlt} fillOpacity={Math.max(0.88, ovAlpha)} />
                <rect x={x} y={y + h - L.overlayH - 0.5} width={w} height={0.5} fill={pal.accent} />
              </>
            )}
            {(design.frontOverlayStyle === "gradient" || !design.frontOverlayStyle) && (
              <rect x={x} y={y + h - L.overlayH} width={w} height={L.overlayH} fill="#090A0D" fillOpacity={ovAlpha} />
            )}
          </g>
        ) : (
          <g>
            <rect
              x={L.placeholderBox.x}
              y={L.placeholderBox.y}
              width={L.placeholderBox.w}
              height={L.placeholderBox.h}
              fill={pal.surfaceAlt}
              stroke={pal.accent}
              strokeOpacity={0.55}
              strokeWidth={0.35}
            />
            <rect x={L.placeholderBox.x} y={L.placeholderBox.y} width={Math.max(1.5, 2.4 * L.u)} height={L.placeholderBox.h} fill={pal.accent} />
            <text
              x={L.placeholderBox.x + L.pad + 1.5}
              y={L.placeholderBox.y + Math.min(18, L.placeholderBox.h * 0.35)}
              fill={pal.textPrimary}
              fontSize={Math.max(3.2, 5.6 * L.u)}
              fontWeight="bold"
              fontFamily={fontFamilyCss}
            >
              {design.title.slice(0, L.maxTitleChars)}
            </text>
            {design.developer && (
              <text
                x={L.placeholderBox.x + L.pad + 1.5}
                y={L.placeholderBox.y + Math.min(25, L.placeholderBox.h * 0.35 + 6.5 * L.u)}
                fill={pal.textMuted}
                fontSize={Math.max(2.0, 3.0 * L.u)}
                fontFamily={fontFamilyCss}
              >
                {design.developer.slice(0, L.maxSubChars)}
              </text>
            )}
          </g>
        )}

        {L.editionBadgeRect && design.editionBadge?.trim() && (
          <g>
            <rect
              x={L.editionBadgeRect.x}
              y={L.editionBadgeRect.y}
              width={L.editionBadgeRect.w}
              height={L.editionBadgeRect.h}
              fill={pal.badgeBg}
              opacity={0.95}
            />
            <text
              x={L.editionBadgeRect.x + L.editionBadgeRect.w * 0.5}
              y={L.editionBadgeRect.y + L.editionBadgeRect.h * 0.7}
              textAnchor="middle"
              fill={pal.badgeText}
              fontSize={L.editionBadgeFont}
              fontWeight="bold"
              fontFamily={fontFamilyCss}
            >
              {design.editionBadge.trim().toUpperCase().slice(0, 24)}
            </text>
          </g>
        )}

        {L.ageRatingRect && design.ageRating?.trim() && (
          <g>
            <rect
              x={L.ageRatingRect.x}
              y={L.ageRatingRect.y}
              width={L.ageRatingRect.w}
              height={L.ageRatingRect.h}
              fill="#0F1116"
              fillOpacity={0.92}
              stroke={pal.accent}
              strokeWidth={0.24}
            />
            <text
              x={L.ageRatingRect.x + L.ageRatingRect.w * 0.5}
              y={L.ageRatingRect.y + L.ageRatingRect.h * 0.7}
              textAnchor="middle"
              fill="#F5F7FA"
              fontSize={L.ageRatingFont}
              fontWeight="bold"
              fontFamily="monospace"
            >
              {design.ageRating.trim().slice(0, 10)}
            </text>
          </g>
        )}

        {L.storeBadgeRect && (
          <g>
            <rect x={L.storeBadgeRect.x} y={L.storeBadgeRect.y} width={L.storeBadgeRect.w} height={L.storeBadgeRect.h} fill={pal.badgeBg} />
            <text
              x={L.storeBadgeRect.x + L.storeBadgeRect.w * 0.5}
              y={L.storeBadgeRect.y + L.storeBadgeRect.h * 0.72}
              textAnchor="middle"
              fill={pal.badgeText}
              fontSize={L.badgeFont}
              fontWeight="bold"
              fontFamily={fontFamilyCss}
            >
              {storeText.toUpperCase()}
            </text>
          </g>
        )}
        {L.catalogPos && (
          <text x={L.catalogPos.x} y={L.catalogPos.y} fill={pal.accent} fontSize={L.badgeFont} fontFamily="monospace">
            {design.catalogNumber}
          </text>
        )}

        <text x={x + L.pad} y={L.titleY} fill="#F5F7FA" fontSize={L.titleFont} fontWeight="bold" fontFamily={fontFamilyCss}>
          {design.title.slice(0, L.maxTitleChars)}
        </text>
        {design.subtitle && (
          <text x={x + L.pad} y={L.subY} fill="#D1D5DB" fontSize={L.subFont} fontFamily={fontFamilyCss}>
            {design.subtitle.slice(0, L.maxSubChars)}
          </text>
        )}

        {renderBorderFrameSvg(x, y, w, h)}

        {/* Front Cover interactive layer */}
        {renderInteractiveSlotOverlay("cover", x, L.artY, w, L.artH, t("views.print.slots.cover"))}

        {/* Logo rendered & interactive ABOVE front cover */}
        {design.showLogo && logoUrl && (
          <g>
            {renderSlotImage("logo", logoUrl, logoBox.x, logoBox.y, logoBox.w, logoBox.h, `${clipId}-logo`, "meet")}
            {renderInteractiveSlotOverlay("logo", logoBox.x, logoBox.y, logoBox.w, logoBox.h, t("views.print.slots.logo"))}
          </g>
        )}
      </g>
    );
  }

  function renderSpineGroup(x: number, y: number, w: number, h: number, clipId: string) {
    const storeText = t(`stores.${design.store}`).toUpperCase();
    const S = computeSpineLayout(w, h, design, storeText, x, y);
    const fontFamilyCss =
      design.fontFamily === "mono" ? "monospace" : design.fontFamily === "serif" ? "serif" : "sans-serif";
    return (
      <g>
        <defs>
          <clipPath id={clipId}>
            <rect x={x} y={y} width={w} height={h} />
          </clipPath>
        </defs>
        <rect x={x} y={y} width={w} height={h} fill={pal.surfaceAlt} />
        {spineUrl && (
          <g>
            {renderSlotImage("spine", spineUrl, x, y, w, h, clipId)}
            <rect x={x} y={y} width={w} height={h} fill={pal.surfaceAlt} fillOpacity={0.45} />
          </g>
        )}
        <rect x={x} y={y} width={w} height={S.topAccentH} fill={pal.accent} />
        <text x={S.cx} y={S.csY} textAnchor="middle" fill={pal.accent} fontSize={S.csFont} fontWeight="bold" fontFamily="monospace">
          CS
        </text>
        {S.catalogY !== null && (
          <text x={S.cx} y={S.catalogY} textAnchor="middle" fill={pal.textMuted} fontSize={S.catalogFont} fontFamily="monospace">
            {design.catalogNumber.slice(0, 6)}
          </text>
        )}
        <text
          x={S.cx}
          y={S.titleAnchorY}
          dominantBaseline="central"
          textAnchor={S.titleCentered ? "middle" : "start"}
          transform={`rotate(90 ${S.cx} ${S.titleAnchorY})`}
          fill={pal.textPrimary}
          fontSize={S.titleFont}
          fontWeight={design.spineTitleBold ? "bold" : "normal"}
          fontFamily={fontFamilyCss}
        >
          {S.titleText}
        </text>
        {S.storeBadgeRect && (
          <g>
            <rect
              x={S.storeBadgeRect.x}
              y={S.storeBadgeRect.y}
              width={S.storeBadgeRect.w}
              height={S.storeBadgeRect.h}
              fill={pal.badgeBg}
            />
            <text
              x={S.cx}
              y={S.storeBadgeRect.y + S.storeBadgeRect.h * 0.72}
              textAnchor="middle"
              fill={pal.badgeText}
              fontSize={S.storeFont}
              fontWeight="bold"
              fontFamily={fontFamilyCss}
            >
              {storeText.slice(0, S.storeMaxChars)}
            </text>
          </g>
        )}
        <text x={S.cx} y={S.volumeY} textAnchor="middle" fill={pal.textMuted} fontSize={S.volumeFont} fontFamily="monospace">
          {design.volumeIndex}/{design.totalVolumes}
        </text>
        {renderInteractiveSlotOverlay("spine", x, y, w, h, t("views.print.slots.spine"))}
      </g>
    );
  }

  function renderBackPatternSvg(x: number, y: number, w: number, h: number) {
    if (design.backPattern === "grid") {
      const lines: string[] = [];
      for (let gx = x + 8; gx < x + w - 2; gx += 8) lines.push(`M${gx} ${y}V${y + h}`);
      for (let gy = y + 8; gy < y + h - 2; gy += 8) lines.push(`M${x} ${gy}H${x + w}`);
      return <path d={lines.join("")} stroke={pal.accent} strokeWidth={0.14} opacity={0.16} fill="none" />;
    }
    if (design.backPattern === "scanlines") {
      const lines: string[] = [];
      for (let gy = y + 3; gy < y + h - 2; gy += 3) lines.push(`M${x} ${gy}H${x + w}`);
      return <path d={lines.join("")} stroke={pal.accent} strokeWidth={0.16} opacity={0.14} fill="none" />;
    }
    if (design.backPattern === "dots") {
      const dots: string[] = [];
      for (let gy = y + 6; gy < y + h - 4; gy += 7) {
        for (let gx = x + 6; gx < x + w - 4; gx += 7) {
          dots.push(`M${gx} ${gy}h0.6v0.6h-0.6z`);
        }
      }
      return <path d={dots.join("")} fill={pal.accent} opacity={0.2} />;
    }
    return null;
  }

  function renderBackGroup(x: number, y: number, w: number, h: number, clipId: string) {
    const fontFamilyCss =
      design.fontFamily === "mono" ? "monospace" : design.fontFamily === "serif" ? "serif" : "sans-serif";
    const metaParts = [
      design.releaseYear,
      design.developer,
      design.genres.slice(0, 2).join(" / "),
    ].filter(Boolean);

    const activeShotSlots: Array<{ slot: ImageSlotId; url: string | null; idx: number }> = (
      ["screenshot_0", "screenshot_1", "screenshot_2"] as const
    ).map((slot, idx) => ({ slot, url: screenshotUrls[idx] ?? null, idx }));
    const candidateShots = activeShotSlots.filter((s) => Boolean(s.url) || activeSlot === s.slot);

    const B = computeBackLayout(w, h, design, candidateShots.length, metaParts.length > 0, x, y);
    const visibleShots = B.shotsBox ? candidateShots : [];
    const synopsisText =
      design.description?.trim() || t("views.print.canvas.defaultSynopsis");
    const descLines =
      B.descBox && B.descMaxLines > 0
        ? wrapPlainLines(synopsisText, B.descMaxCharsPerLine, B.descMaxLines)
        : [];

    const rows: Array<[string, string]> = [
      [t("views.print.canvas.specs.catalog"), design.catalogNumber],
      [t("views.print.canvas.specs.store"), t(`stores.${design.store}`).toUpperCase()],
      [t("views.print.canvas.specs.build"), localizeBuildVersion(t, design.buildVersion)],
      [
        t("views.print.canvas.specs.volume"),
        `${design.volumeIndex}/${design.totalVolumes} (${
          design.mediaLabel
            ? localizeMediaLabel(t, design.mediaLabel)
            : t("app.name")
        })`,
      ],
      [
        t("views.print.canvas.specs.payload"),
        `${formatBytes(design.originalSizeBytes)} / ${formatBytes(design.compressedSizeBytes)}`,
      ],
      [
        t("views.print.canvas.specs.archive"),
        design.archiveId ?? t("views.print.canvas.pendingArchive"),
      ],
    ];

    return (
      <g>
        <defs>
          <clipPath id={`${clipId}-bg`}>
            <rect x={x} y={y} width={w} height={h} />
          </clipPath>
          {B.heroRect && (
            <clipPath id={clipId}>
              <rect x={B.heroRect.x} y={B.heroRect.y} width={B.heroRect.w} height={B.heroRect.h} />
            </clipPath>
          )}
          {visibleShots.map((s) => (
            <clipPath key={s.slot} id={`${clipId}-${s.slot}`}>
              <rect x={x} y={y} width={w} height={h} />
            </clipPath>
          ))}
        </defs>
        <rect x={x} y={y} width={w} height={h} fill={pal.surface} />
        {backBgUrl && (
          <g>
            {renderSlotImage("back_bg", backBgUrl, x, y, w, h, `${clipId}-bg`)}
            <rect x={x} y={y} width={w} height={h} fill={pal.surface} fillOpacity={0.72} />
          </g>
        )}
        {renderBackPatternSvg(x, y, w, h)}
        {renderInteractiveSlotOverlay("back_bg", x, y, w, h, t("views.print.slots.back_bg"))}

        {B.heroRect ? (
          <g>
            <rect x={B.heroRect.x} y={B.heroRect.y} width={B.heroRect.w} height={B.heroRect.h} fill={pal.surfaceAlt} />
            {heroUrl && (
              <g clipPath={`url(#${clipId})`}>
                {renderSlotImage("hero", heroUrl, B.heroRect.x, B.heroRect.y, B.heroRect.w, B.heroRect.h, clipId)}
                <rect
                  x={B.heroRect.x}
                  y={B.heroRect.y + B.heroRect.h - Math.min(9, B.heroRect.h * 0.42)}
                  width={B.heroRect.w}
                  height={Math.min(9, B.heroRect.h * 0.42)}
                  fill={pal.surface}
                  fillOpacity={0.8}
                />
              </g>
            )}
            <rect
              x={B.heroRect.x}
              y={B.heroRect.y}
              width={B.heroRect.w}
              height={B.heroRect.h}
              fill="none"
              stroke={pal.accent}
              strokeOpacity={0.55}
              strokeWidth={0.25}
            />
            <text
              x={B.heroRect.x + 2.5}
              y={B.heroRect.y + B.heroRect.h - 2.2}
              fill={pal.textPrimary}
              fontSize={B.heroTitleFont}
              fontWeight="bold"
              fontFamily={fontFamilyCss}
            >
              {design.title.slice(0, B.heroMaxChars)}
            </text>
            {renderInteractiveSlotOverlay("hero", B.heroRect.x, B.heroRect.y, B.heroRect.w, B.heroRect.h, t("views.print.slots.hero"))}
          </g>
        ) : (
          B.plainTitlePos && (
            <text
              x={B.plainTitlePos.x}
              y={B.plainTitlePos.y}
              fill={pal.textPrimary}
              fontSize={B.plainTitlePos.font}
              fontWeight="bold"
              fontFamily={fontFamilyCss}
            >
              {design.title.slice(0, B.plainTitlePos.maxChars)}
            </text>
          )
        )}

        {B.metaPos && metaParts.length > 0 && (
          <text
            x={B.metaPos.x}
            y={B.metaPos.y}
            fill={pal.accent}
            fontSize={B.metaPos.font}
            fontFamily="monospace"
          >
            {metaParts.join(" · ").slice(0, B.metaPos.maxChars)}
          </text>
        )}

        {B.descBox && descLines.length > 0 && (
          <g>
            {descLines.map((line, li) => (
              <text
                key={li}
                x={B.descBox!.x}
                y={B.descBox!.y + (li + 0.85) * B.descLineH}
                fill={pal.textPrimary}
                fontSize={B.descFont}
                fontFamily={fontFamilyCss}
              >
                {line}
              </text>
            ))}
          </g>
        )}

        {B.shotsBox && visibleShots.length > 0 && (
          <g>
            {visibleShots.map((s, pos) => {
              const sx = x + B.pad + pos * (B.shotsBox!.shotW + B.shotsBox!.gap);
              const sy = B.shotsBox!.y;
              return (
                <g key={s.slot}>
                  <defs>
                    <clipPath id={`${clipId}-shot-${s.idx}`}>
                      <rect x={sx} y={sy} width={B.shotsBox!.shotW} height={B.shotsBox!.shotH} />
                    </clipPath>
                  </defs>
                  <rect
                    x={sx}
                    y={sy}
                    width={B.shotsBox!.shotW}
                    height={B.shotsBox!.shotH}
                    fill={pal.surfaceAlt}
                    stroke={pal.accent}
                    strokeOpacity={0.55}
                    strokeWidth={0.22}
                  />
                  {s.url && renderSlotImage(s.slot, s.url, sx, sy, B.shotsBox!.shotW, B.shotsBox!.shotH, `${clipId}-shot-${s.idx}`)}
                  {renderInteractiveSlotOverlay(s.slot, sx, sy, B.shotsBox!.shotW, B.shotsBox!.shotH, `SS ${s.idx + 1}`)}
                </g>
              );
            })}
          </g>
        )}

        {B.tagsY !== null && (
          <g>
            {(() => {
              let tx = x + B.pad;
              return design.featureTags.slice(0, 4).map((rawTag) => {
                const tag = rawTag.trim().toUpperCase().slice(0, 14);
                if (!tag) return null;
                const tw = Math.max(11, Math.min(34, tag.length * B.tagFont * 0.82 + 3.2));
                if (tx + tw > x + w - B.pad) return null;
                const curX = tx;
                tx += tw + 1.8;
                return (
                  <g key={tag}>
                    <rect
                      x={curX}
                      y={B.tagsY!}
                      width={tw}
                      height={B.tagH}
                      fill={pal.surfaceAlt}
                      stroke={pal.accent}
                      strokeOpacity={0.7}
                      strokeWidth={0.18}
                    />
                    <text
                      x={curX + tw * 0.5}
                      y={B.tagsY! + B.tagH * 0.7}
                      textAnchor="middle"
                      fill={pal.accent}
                      fontSize={B.tagFont}
                      fontFamily="monospace"
                    >
                      {tag}
                    </text>
                  </g>
                );
              });
            })()}
          </g>
        )}

        {B.tableRect && (
          <g>
            <rect
              x={B.tableRect.x}
              y={B.tableRect.y}
              width={B.tableRect.w}
              height={B.tableRect.h}
              fill={pal.surfaceAlt}
              stroke={pal.accent}
              strokeOpacity={0.5}
              strokeWidth={0.2}
            />
            {rows.slice(0, B.maxRows).map(([k, v], idx) => {
              const ry = B.tableRect!.y + 3.8 + idx * B.rowStep;
              if (ry > B.tableRect!.y + B.tableRect!.h - 1.4) return null;
              return (
                <g key={k}>
                  <text x={B.tableRect!.x + 2.2} y={ry} fill={pal.accent} fontSize={B.specFont} fontFamily="monospace">
                    {k}
                  </text>
                  <text x={B.valColX} y={ry} fill={pal.textPrimary} fontSize={B.specFont} fontFamily="monospace">
                    {v.slice(0, B.maxValChars)}
                  </text>
                </g>
              );
            })}
          </g>
        )}

        {B.qrRect && (
          <g>
            <QrSvgBlock qrMatrix={qrMatrix} x={B.qrRect.x} y={B.qrRect.y} size={B.qrRect.w} />
            {B.verifyLabelPos && (
              <text
                x={B.verifyLabelPos.x}
                y={B.verifyLabelPos.y}
                fill={pal.textMuted}
                fontSize={B.verifyLabelPos.font}
                fontFamily="monospace"
              >
                {t("views.print.canvas.verifyManifest").slice(0, B.verifyLabelPos.maxChars)}
              </text>
            )}
          </g>
        )}
      </g>
    );
  }

  function renderSheetContent() {
    if (design.template === "bluray_case" || design.template === "dvd_case") {
      const spineX = x0 + geom.backWidthMm;
      const frontX = spineX + geom.spineWidthMm;
      return (
        <g>
          <rect
            x={x0 - geom.bleedMm}
            y={y0 - geom.bleedMm}
            width={geom.trimWidthMm + geom.bleedMm * 2}
            height={geom.trimHeightMm + geom.bleedMm * 2}
            fill={pal.surface}
          />
          {renderBackGroup(x0, y0, geom.backWidthMm, geom.trimHeightMm, `${uid}-back`)}
          {renderSpineGroup(spineX, y0, geom.spineWidthMm, geom.trimHeightMm, `${uid}-spine`)}
          {renderFrontGroup(frontX, y0, geom.frontWidthMm, geom.trimHeightMm, `${uid}-front`)}
          {design.showFoldGuides && (
            <g stroke="#F59E0B" strokeWidth={0.35} strokeDasharray="1.5 1.2">
              <line x1={spineX} y1={y0} x2={spineX} y2={y0 + geom.trimHeightMm} />
              <line x1={frontX} y1={y0} x2={frontX} y2={y0 + geom.trimHeightMm} />
            </g>
          )}
          <rect x={x0} y={y0} width={geom.trimWidthMm} height={geom.trimHeightMm} fill="none" stroke="#5A6270" strokeWidth={0.25} />
        </g>
      );
    }

    if (design.template === "cd_jewel") {
      const frontX = (geom.pageWidthMm - 120) * 0.5;
      const frontY = y0;
      const trayX = (geom.pageWidthMm - 150) * 0.5;
      const trayY = y0 + 134;
      const spine = 6.5;
      return (
        <g>
          <rect x={frontX - 3} y={frontY - 3} width={126} height={126} fill={pal.surface} />
          {renderFrontGroup(frontX, frontY, 120, 120, `${uid}-cdfront`)}
          <rect x={frontX} y={frontY} width={120} height={120} fill="none" stroke="#5A6270" strokeWidth={0.25} />

          <rect x={trayX - 3} y={trayY - 3} width={156} height={124} fill={pal.surface} />
          {renderSpineGroup(trayX, trayY, spine, 118, `${uid}-cdspine-l`)}
          {renderBackGroup(trayX + spine, trayY, 150 - spine * 2, 118, `${uid}-cdback`)}
          {renderSpineGroup(trayX + 150 - spine, trayY, spine, 118, `${uid}-cdspine-r`)}
          {design.showFoldGuides && (
            <g stroke="#F59E0B" strokeWidth={0.35} strokeDasharray="1.5 1.2">
              <line x1={trayX + spine} y1={trayY} x2={trayX + spine} y2={trayY + 118} />
              <line x1={trayX + 150 - spine} y1={trayY} x2={trayX + 150 - spine} y2={trayY + 118} />
            </g>
          )}
          <rect x={trayX} y={trayY} width={150} height={118} fill="none" stroke="#5A6270" strokeWidth={0.25} />
        </g>
      );
    }

    if (design.template === "game_card") {
      return (
        <g>
          <rect
            x={x0 - geom.bleedMm}
            y={y0 - geom.bleedMm}
            width={geom.trimWidthMm + geom.bleedMm * 2}
            height={geom.trimHeightMm + geom.bleedMm * 2}
            fill={pal.surface}
          />
          {renderFrontGroup(x0, y0, geom.frontWidthMm, geom.trimHeightMm, `${uid}-cardf`)}
          {renderBackGroup(x0 + geom.frontWidthMm, y0, geom.backWidthMm, geom.trimHeightMm, `${uid}-cardb`)}
          {design.showFoldGuides && (
            <line
              x1={x0 + geom.frontWidthMm}
              y1={y0}
              x2={x0 + geom.frontWidthMm}
              y2={y0 + geom.trimHeightMm}
              stroke="#F59E0B"
              strokeWidth={0.35}
              strokeDasharray="1.5 1.2"
            />
          )}
          <rect x={x0} y={y0} width={geom.trimWidthMm} height={geom.trimHeightMm} fill="none" stroke="#5A6270" strokeWidth={0.25} />
        </g>
      );
    }

    if (design.template === "papercraft_insert") {
      const cx = x0 + geom.frontWidthMm;
      const cw = geom.spineWidthMm;
      const centerMid = cx + cw * 0.5;
      const trayInstrLines = wrapPlainLines(t("views.print.canvas.papercraft.instruction"), 26, 2);
      return (
        <g>
          <rect
            x={x0 - geom.bleedMm}
            y={y0 - geom.bleedMm}
            width={geom.trimWidthMm + geom.bleedMm * 2}
            height={geom.trimHeightMm + geom.bleedMm * 2}
            fill={pal.surface}
          />
          {renderFrontGroup(x0, y0, geom.frontWidthMm, geom.trimHeightMm, `${uid}-pcfront`)}
          <rect x={cx} y={y0} width={cw} height={geom.trimHeightMm} fill={pal.surfaceAlt} />
          <text x={centerMid} y={y0 + 11} textAnchor="middle" fill={pal.accent} fontSize={2.6} fontWeight="bold" fontFamily="sans-serif">
            {t("views.print.canvas.papercraft.title")}
          </text>
          {trayInstrLines.map((line, i) => (
            <text
              key={i}
              x={centerMid}
              y={y0 + 16.5 + i * 3.2}
              textAnchor="middle"
              fill={pal.textMuted}
              fontSize={1.8}
              fontFamily="monospace"
            >
              {line}
            </text>
          ))}
          <rect
            x={centerMid - 12}
            y={y0 + 28}
            width={24}
            height={24}
            fill="none"
            stroke={pal.accent}
            strokeWidth={0.4}
            strokeDasharray="1.5 1.2"
          />
          <text x={centerMid} y={y0 + 40.5} textAnchor="middle" fill={pal.textPrimary} fontSize={2.2} fontFamily="monospace">
            {t("views.print.canvas.papercraft.microsd")}
          </text>
          <rect
            x={centerMid - 11}
            y={y0 + 62}
            width={22}
            height={58}
            fill="none"
            stroke={pal.accent}
            strokeWidth={0.4}
            strokeDasharray="1.5 1.2"
          />
          <text x={centerMid} y={y0 + 91.5} textAnchor="middle" fill={pal.textPrimary} fontSize={2.2} fontFamily="monospace">
            {t("views.print.canvas.papercraft.usbVault")}
          </text>
          <text x={centerMid} y={y0 + geom.trimHeightMm - 6} textAnchor="middle" fill={pal.textMuted} fontSize={1.9} fontFamily="monospace">
            {design.catalogNumber} · VOL {design.volumeIndex}/{design.totalVolumes}
          </text>
          {renderBackGroup(cx + cw, y0, geom.backWidthMm, geom.trimHeightMm, `${uid}-pcback`)}
          {design.showFoldGuides && (
            <g stroke="#F59E0B" strokeWidth={0.35} strokeDasharray="1.5 1.2">
              <line x1={cx} y1={y0} x2={cx} y2={y0 + geom.trimHeightMm} />
              <line x1={cx + cw} y1={y0} x2={cx + cw} y2={y0 + geom.trimHeightMm} />
            </g>
          )}
          <rect x={x0} y={y0} width={geom.trimWidthMm} height={geom.trimHeightMm} fill="none" stroke="#5A6270" strokeWidth={0.25} />
        </g>
      );
    }

    const stickers = computeStickerSlots(x0, y0, design, Boolean(coverUrl));
    const storeText = t(`stores.${design.store}`).toUpperCase();
    return (
      <g>
        <text x={x0} y={y0 - 7} fill="#181B22" fontSize={3.4} fontWeight="bold" fontFamily="sans-serif">
          {t("views.print.canvas.stickers.sheetTitle", {
            title: design.title.slice(0, 38),
            catalog: design.catalogNumber,
          })}
        </text>
        {stickers.map((st) => {
          const lb = st.rect;
          const kindLabel = t(st.kindKey);
          const metaLine = `${design.catalogNumber} · ${storeText} · v${localizeBuildVersion(t, design.buildVersion)}`;
          return (
            <g key={st.index}>
              <rect x={lb.x} y={lb.y} width={lb.w} height={lb.h} fill={pal.surface} stroke={pal.accent} strokeWidth={0.35} />
              <rect x={lb.x} y={lb.y} width={3} height={lb.h} fill={pal.accent} />
              {st.coverRect && coverUrl && (
                <g>
                  <defs>
                    <clipPath id={`${uid}-stk-${st.index}`}>
                      <rect x={st.coverRect.x} y={st.coverRect.y} width={st.coverRect.w} height={st.coverRect.h} />
                    </clipPath>
                  </defs>
                  <rect
                    x={st.coverRect.x}
                    y={st.coverRect.y}
                    width={st.coverRect.w}
                    height={st.coverRect.h}
                    fill={pal.surfaceAlt}
                    stroke={pal.accent}
                    strokeWidth={0.2}
                  />
                  <image
                    href={coverUrl}
                    x={st.coverRect.x}
                    y={st.coverRect.y}
                    width={st.coverRect.w}
                    height={st.coverRect.h}
                    preserveAspectRatio="xMidYMid slice"
                    clipPath={`url(#${uid}-stk-${st.index})`}
                  />
                </g>
              )}
              <text
                x={st.textStartX}
                y={lb.y + (lb.h >= 55 ? 12 : 8.5)}
                fill={pal.accent}
                fontSize={st.kindFont}
                fontWeight="bold"
                fontFamily="monospace"
              >
                {kindLabel.slice(0, st.kindMaxChars)}
              </text>
              <text
                x={st.textStartX}
                y={lb.y + (lb.h >= 55 ? 23 : 16.5)}
                fill={pal.textPrimary}
                fontSize={st.titleFont}
                fontWeight="bold"
                fontFamily="sans-serif"
              >
                {design.title.slice(0, st.titleMaxChars)}
              </text>
              <text
                x={st.textStartX}
                y={lb.y + (lb.h >= 55 ? 32 : 24)}
                fill={pal.textMuted}
                fontSize={st.metaFont}
                fontFamily="monospace"
              >
                {metaLine.slice(0, st.metaMaxChars)}
              </text>
              {lb.h >= 55 && design.developer && (
                <text
                  x={st.textStartX}
                  y={lb.y + 40}
                  fill={pal.textMuted}
                  fontSize={st.metaFont}
                  fontFamily="monospace"
                >
                  {design.developer.slice(0, st.metaMaxChars)}
                </text>
              )}
              {st.qrRect && (
                <QrSvgBlock qrMatrix={qrMatrix} x={st.qrRect.x} y={st.qrRect.y} size={st.qrRect.w} />
              )}
            </g>
          );
        })}
      </g>
    );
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
              !mode3d ? "bg-amber-500 text-zinc-950" : "border border-white/10 bg-[#181B22] text-zinc-300"
            }`}
          >
            <Layers className="h-3 w-3" aria-hidden="true" />
            {t("views.print.previewMode2D")}
          </button>
          <button
            type="button"
            onClick={() => setMode3d(true)}
            className={`inline-flex items-center gap-1 rounded-sm px-2.5 py-1 text-[11px] font-semibold ${
              mode3d ? "bg-amber-500 text-zinc-950" : "border border-white/10 bg-[#181B22] text-zinc-300"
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
            onClick={() => onChangeDesign(patchSlotTransform(design, activeSlot, DEFAULT_IMAGE_TRANSFORM))}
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
                    zoom === z ? "bg-amber-500 font-bold text-zinc-950" : "text-zinc-400 hover:text-white"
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
            <button
              type="button"
              onClick={() =>
                onChangeDesign(
                  patchSlotTransform(design, activeSlot, {
                    fitMode: activeTransform.fitMode === "contain" ? "cover" : "contain",
                  }),
                )
              }
              className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[#181B22] px-2 py-0.5 text-[10px] text-zinc-300 hover:text-white"
            >
              <Maximize2 className="h-3 w-3" aria-hidden="true" />
              {activeTransform.fitMode === "contain"
                ? t("views.print.slotBar.fitContain")
                : t("views.print.slotBar.fitCover")}
            </button>
            <button
              type="button"
              onClick={() =>
                onChangeDesign(
                  patchSlotTransform(design, activeSlot, {
                    rotationDeg: ((activeTransform.rotationDeg - 90 + 540) % 360) - 180,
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
                    rotationDeg: ((activeTransform.rotationDeg + 90 + 540) % 360) - 180,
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
                  patchSlotTransform(design, activeSlot, { flipX: !activeTransform.flipX }),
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
                  patchSlotTransform(design, activeSlot, { flipY: !activeTransform.flipY }),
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
                onClick={() => onChangeDesign(patchSlotImagePath(design, activeSlot, null))}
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
          />
        ) : (
          <svg
            viewBox={`0 0 ${geom.pageWidthMm} ${geom.pageHeightMm}`}
            aria-label={t("views.print.title")}
            className="rounded-sm bg-[#FCFCFA] shadow-2xl"
            style={{
              width: zoom === "fit" ? "100%" : zoom === "100" ? `${geom.pageWidthMm * 3}px` : `${geom.pageWidthMm * 5.2}px`,
              maxWidth: zoom === "fit" ? "760px" : undefined,
              height: "auto",
            }}
          >
            <rect x={0} y={0} width={geom.pageWidthMm} height={geom.pageHeightMm} fill="#FCFCFA" />
            {renderSheetContent()}
            {design.showBleedAndCropMarks && (
              <g stroke="#323844" strokeWidth={0.25}>
                {getCropMarkBoxes(geom).map((box, bIdx) =>
                  [box.x, box.x + box.w].map((cx, ix) =>
                    [box.y, box.y + box.h].map((cy, iy) => {
                      const sx = ix === 0 ? -1 : 1;
                      const sy = iy === 0 ? -1 : 1;
                      return (
                        <g key={`${bIdx}-${ix}-${iy}`}>
                          <line
                            x1={cx + sx * (geom.bleedMm + 1)}
                            y1={cy}
                            x2={cx + sx * (geom.bleedMm + 5.5)}
                            y2={cy}
                          />
                          <line
                            x1={cx}
                            y1={cy + sy * (geom.bleedMm + 1)}
                            x2={cx}
                            y2={cy + sy * (geom.bleedMm + 5.5)}
                          />
                        </g>
                      );
                    }),
                  ),
                )}
              </g>
            )}
            {design.showCalibrationRuler && (() => {
              const rx = CALIBRATION_RULER_SPEC.xMm;
              const ry = geom.pageHeightMm - CALIBRATION_RULER_SPEC.bottomOffsetMm;
              return (
                <g>
                  <line
                    x1={rx}
                    y1={ry}
                    x2={rx + CALIBRATION_RULER_SPEC.lengthMm}
                    y2={ry}
                    stroke="#323844"
                    strokeWidth={0.3}
                  />
                  {[0, 10, 20, 30, 40, 50].map((tick) => (
                    <g key={tick}>
                      <line
                        x1={rx + tick}
                        y1={ry - (tick % 50 === 0 ? CALIBRATION_RULER_SPEC.majorTickMm : CALIBRATION_RULER_SPEC.minorTickMm)}
                        x2={rx + tick}
                        y2={ry}
                        stroke="#323844"
                        strokeWidth={0.25}
                      />
                      <text x={rx - 1.2 + tick} y={ry + CALIBRATION_RULER_SPEC.labelOffsetBelowLineMm} fill="#323844" fontSize={1.85} fontFamily="monospace">
                        {tick}
                      </text>
                    </g>
                  ))}
                  <text x={rx + CALIBRATION_RULER_SPEC.lengthMm + 3} y={ry + 0.6} fill="#323844" fontSize={1.95} fontFamily="monospace">
                    {t("views.print.canvas.calibrationRuler")} ({design.catalogNumber})
                  </text>
                </g>
              );
            })()}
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
