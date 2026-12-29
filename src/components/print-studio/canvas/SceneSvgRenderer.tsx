import type { TFunction } from "i18next";
import { useId } from "react";
import type { BoxArtDesign, BoxArtScene, ScenePrimitive } from "../../../types/ipc";
import {
  buildQrPathData,
  buildSlotCssFilter,
  buildSlotSvgTransform,
  computeSlotImageRect,
  resolveSceneFontFamily,
  type NaturalSizeMap,
  type SlotUrlMap,
} from "../boxArtTextureRenderer";
import type { ImageSlotId } from "../templates";

export interface SceneDragPreview {
  slot: ImageSlotId;
  dxMm: number;
  dyMm: number;
}

interface SceneSvgRendererProps {
  scene: BoxArtScene | null;
  design: BoxArtDesign;
  slotUrls: SlotUrlMap;
  naturalSizes: NaturalSizeMap;
  t: TFunction;
  activeSlot?: ImageSlotId;
  snapActive?: { x: boolean; y: boolean };
  dragPreview?: SceneDragPreview | null;
  onStartSlotDrag?: (slot: ImageSlotId, e: React.PointerEvent<SVGElement>) => void;
  onMoveSlotDrag?: (e: React.PointerEvent<SVGElement>) => void;
  onEndSlotDrag?: () => void;
  onWheelSlot?: (slot: ImageSlotId, e: React.WheelEvent<SVGElement>) => void;
  onDoubleClickSlot?: (slot: ImageSlotId) => void;
  onDropOnSlot?: (slot: ImageSlotId, e: React.DragEvent<SVGElement>) => void;
}

function svgTextAnchor(align: "left" | "center" | "right"): "start" | "middle" | "end" {
  switch (align) {
    case "center":
      return "middle";
    case "right":
      return "end";
    default:
      return "start";
  }
}

export function SceneSvgRenderer({
  scene,
  design,
  slotUrls,
  naturalSizes,
  t,
  activeSlot,
  snapActive,
  dragPreview,
  onStartSlotDrag,
  onMoveSlotDrag,
  onEndSlotDrag,
  onWheelSlot,
  onDoubleClickSlot,
  onDropOnSlot,
}: SceneSvgRendererProps) {
  const uid = useId().replace(/[^a-zA-Z0-9]/g, "");

  if (!scene) {
    return null;
  }

  function renderPrimitive(prim: ScenePrimitive, idx: number) {
    switch (prim.kind) {
      case "rect":
        return (
          <rect
            key={idx}
            x={prim.x}
            y={prim.y}
            width={prim.w}
            height={prim.h}
            fill={prim.fill ?? "none"}
            fillOpacity={prim.fillOpacity}
            stroke={prim.stroke ?? "none"}
            strokeWidth={prim.strokeWidth}
            strokeOpacity={prim.strokeOpacity}
          />
        );
      case "rounded_rect":
        return (
          <rect
            key={idx}
            x={prim.x}
            y={prim.y}
            width={prim.w}
            height={prim.h}
            rx={prim.rx}
            ry={prim.ry}
            fill={prim.fill ?? "none"}
            fillOpacity={prim.fillOpacity}
            stroke={prim.stroke ?? "none"}
            strokeWidth={prim.strokeWidth}
            strokeOpacity={prim.strokeOpacity}
          />
        );
      case "circle":
        return (
          <circle
            key={idx}
            cx={prim.cx}
            cy={prim.cy}
            r={prim.r}
            fill={prim.fill ?? "none"}
            fillOpacity={prim.fillOpacity}
            stroke={prim.stroke ?? "none"}
            strokeWidth={prim.strokeWidth}
            strokeOpacity={prim.strokeOpacity}
          />
        );
      case "line":
        return (
          <line
            key={idx}
            x1={prim.x1}
            y1={prim.y1}
            x2={prim.x2}
            y2={prim.y2}
            stroke={prim.stroke}
            strokeWidth={prim.strokeWidth}
            strokeOpacity={prim.opacity}
          />
        );
      case "dashed_line":
        return (
          <line
            key={idx}
            x1={prim.x1}
            y1={prim.y1}
            x2={prim.x2}
            y2={prim.y2}
            stroke={prim.stroke}
            strokeWidth={prim.strokeWidth}
            strokeOpacity={prim.opacity}
            strokeDasharray={`${prim.dashMm} ${prim.gapMm}`}
          />
        );
      case "polygon":
        return (
          <polygon
            key={idx}
            points={prim.points.map(([px, py]) => `${px},${py}`).join(" ")}
            fill={prim.fill ?? "none"}
            fillOpacity={prim.fillOpacity}
            stroke={prim.stroke ?? "none"}
            strokeWidth={prim.strokeWidth}
            strokeOpacity={prim.strokeOpacity}
          />
        );
      case "clipped_image": {
        const url = slotUrls[prim.slot];
        if (!url) return null;
        const clipId = `${uid}-${idx}-${prim.clipId}`;
        const effectiveFit: "cover" | "contain" =
          prim.transform.fitMode === "contain" ||
          (prim.defaultFitContain && prim.transform.fitMode !== "cover")
            ? "contain"
            : "cover";
        const dim = naturalSizes[url];
        const previewOffset =
          dragPreview && dragPreview.slot === prim.slot
            ? { dx: dragPreview.dxMm, dy: dragPreview.dyMm }
            : { dx: 0, dy: 0 };

        const effectiveTransform = {
          ...prim.transform,
          fitMode: effectiveFit,
          offsetX: prim.transform.offsetX + previewOffset.dx,
          offsetY: prim.transform.offsetY + previewOffset.dy,
        };

        if (dim && dim.w > 0 && dim.h > 0) {
          const rect = computeSlotImageRect(
            dim.w,
            dim.h,
            prim.x,
            prim.y,
            prim.w,
            prim.h,
            effectiveTransform,
            1,
          );
          return (
            <g key={idx}>
              <defs>
                <clipPath id={clipId}>
                  <rect x={prim.x} y={prim.y} width={prim.w} height={prim.h} />
                </clipPath>
              </defs>
              <g clipPath={`url(#${clipId})`} opacity={prim.transform.opacity}>
                <image
                  href={url}
                  x={rect.drawX}
                  y={rect.drawY}
                  width={rect.drawW}
                  height={rect.drawH}
                  preserveAspectRatio="none"
                  transform={buildSlotSvgTransform(rect.cx, rect.cy, effectiveTransform)}
                  style={{ filter: buildSlotCssFilter(effectiveTransform) }}
                />
              </g>
            </g>
          );
        }

        const scaledW = prim.w * effectiveTransform.zoom;
        const scaledH = prim.h * effectiveTransform.zoom;
        const imgX = prim.x + (prim.w - scaledW) * 0.5 + effectiveTransform.offsetX;
        const imgY = prim.y + (prim.h - scaledH) * 0.5 + effectiveTransform.offsetY;
        const cx = prim.x + prim.w * 0.5 + effectiveTransform.offsetX;
        const cy = prim.y + prim.h * 0.5 + effectiveTransform.offsetY;
        const preserve = effectiveFit === "contain" ? "xMidYMid meet" : "xMidYMid slice";

        return (
          <g key={idx}>
            <defs>
              <clipPath id={clipId}>
                <rect x={prim.x} y={prim.y} width={prim.w} height={prim.h} />
              </clipPath>
            </defs>
            <g clipPath={`url(#${clipId})`} opacity={prim.transform.opacity}>
              <image
                href={url}
                x={imgX}
                y={imgY}
                width={scaledW}
                height={scaledH}
                preserveAspectRatio={preserve}
                transform={buildSlotSvgTransform(cx, cy, effectiveTransform)}
                style={{ filter: buildSlotCssFilter(effectiveTransform) }}
              />
            </g>
          </g>
        );
      }
      case "text_line":
        return (
          <text
            key={idx}
            x={prim.x}
            y={prim.y}
            fill={prim.color}
            fillOpacity={prim.opacity}
            fontSize={prim.sizeMm}
            fontWeight={
              prim.fontRole === "body_bold" || prim.fontRole === "display" ? "bold" : "normal"
            }
            fontFamily={resolveSceneFontFamily(prim.fontRole)}
            textAnchor={svgTextAnchor(prim.align)}
            transform={
              Math.abs(prim.rotationDeg) > 0.05
                ? `rotate(${prim.rotationDeg} ${prim.x} ${prim.y})`
                : undefined
            }
          >
            {prim.text}
          </text>
        );
      case "qr_matrix": {
        const d = buildQrPathData(prim.x, prim.y, prim.size, prim.side, prim.modules);
        return (
          <g key={idx}>
            <rect x={prim.x} y={prim.y} width={prim.size} height={prim.size} fill={prim.bgColor} />
            <path d={d} fill={prim.fgColor} />
          </g>
        );
      }
      case "store_badge":
        return (
          <g key={idx}>
            <rect
              x={prim.x}
              y={prim.y}
              width={prim.w}
              height={prim.h}
              rx={0.6}
              fill={prim.bgColor}
            />
            <text
              x={prim.x + prim.w * 0.5}
              y={prim.y + prim.h * 0.72}
              textAnchor="middle"
              fill={prim.textColor}
              fontSize={prim.fontSizeMm}
              fontWeight="bold"
              fontFamily="system-ui, sans-serif"
            >
              {prim.label}
            </text>
          </g>
        );
      case "calibration_ruler": {
        const ticks: number[] = [];
        for (let tick = 0; tick <= Math.round(prim.lengthMm); tick += 10) {
          ticks.push(tick);
        }
        return (
          <g key={idx}>
            <line
              x1={prim.x}
              y1={prim.y}
              x2={prim.x + prim.lengthMm}
              y2={prim.y}
              stroke={prim.color}
              strokeWidth={0.3}
            />
            {ticks.map((tick) => (
              <g key={tick}>
                <line
                  x1={prim.x + tick}
                  y1={prim.y - (tick % 50 === 0 ? prim.majorTickMm : prim.minorTickMm)}
                  x2={prim.x + tick}
                  y2={prim.y}
                  stroke={prim.color}
                  strokeWidth={0.25}
                />
                <text
                  x={prim.x - 1.2 + tick}
                  y={prim.y + prim.labelOffsetMm}
                  fill={prim.color}
                  fontSize={1.85}
                  fontFamily="monospace"
                >
                  {tick}
                </text>
              </g>
            ))}
            <text
              x={prim.x + prim.lengthMm + 3}
              y={prim.y + 0.6}
              fill={prim.color}
              fontSize={1.95}
              fontFamily="monospace"
            >
              {t("views.print.canvas.calibrationRuler")} ({design.catalogNumber})
            </text>
          </g>
        );
      }
      case "crop_mark":
        return (
          <g key={idx} stroke={prim.color} strokeWidth={prim.strokeWidth}>
            <line
              x1={prim.x + prim.sx * (prim.bleedMm + 1)}
              y1={prim.y}
              x2={prim.x + prim.sx * (prim.bleedMm + 1 + prim.armLenMm)}
              y2={prim.y}
            />
            <line
              x1={prim.x}
              y1={prim.y + prim.sy * (prim.bleedMm + 1)}
              x2={prim.x}
              y2={prim.y + prim.sy * (prim.bleedMm + 1 + prim.armLenMm)}
            />
          </g>
        );
    }
  }

  return (
    <g>
      {scene.primitives.map((prim, idx) => renderPrimitive(prim, idx))}
      {onStartSlotDrag &&
        scene.interactiveSlots.map((islot) => {
          const slotId = islot.slot as ImageSlotId;
          const isSelected = activeSlot === slotId;
          const label = t(`views.print.slots.${slotId}`);
          const { x, y, w, h } = islot.rect;
          return (
            <g key={islot.id}>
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
                  {snapActive?.x && (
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
                  {snapActive?.y && (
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
                  {w >= 8 && (
                    <>
                      <rect
                        x={x + 1}
                        y={y + 1}
                        width={Math.max(4, Math.min(w - 2, label.length * 1.45 + 3.5))}
                        height={4.2}
                        fill="#F59E0B"
                        rx={0.5}
                      />
                      <text
                        x={x + 2.2}
                        y={y + 3.8}
                        fill="#090A0D"
                        fontSize={2.05}
                        fontWeight="bold"
                        fontFamily="monospace"
                      >
                        {label.slice(0, Math.max(4, Math.floor((w - 4) / 1.4)))}
                      </text>
                    </>
                  )}
                </g>
              )}
              <rect
                data-image-slot={slotId}
                x={x}
                y={y}
                width={w}
                height={h}
                fill="transparent"
                className={isSelected ? "cursor-grab active:cursor-grabbing" : "cursor-pointer"}
                onPointerDown={(e) => onStartSlotDrag(slotId, e)}
                onPointerMove={onMoveSlotDrag}
                onPointerUp={onEndSlotDrag}
                onWheel={(e) => onWheelSlot?.(slotId, e)}
                onDoubleClick={(e) => {
                  e.stopPropagation();
                  onDoubleClickSlot?.(slotId);
                }}
                onDragOver={(e) => e.preventDefault()}
                onDrop={(e) => onDropOnSlot?.(slotId, e)}
              />
            </g>
          );
        })}
    </g>
  );
}
