import type { TFunction } from "i18next";
import { useMemo } from "react";
import type {
  BoxArtDesign,
  ImageSlotTransform,
  QrMatrixDto,
  TemplateGeometry,
} from "../../../types/ipc";
import { CALIBRATION_RULER_SPEC, getCropMarkBoxes } from "../layoutMetrics";

export function QrSvgBlock({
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

export function buildSlotSvgTransform(
  cx: number,
  cy: number,
  t: ImageSlotTransform,
): string | undefined {
  const ops: string[] = [];
  if (Math.abs(t.rotationDeg) > 0.05) {
    ops.push(`rotate(${t.rotationDeg} ${cx} ${cy})`);
  }
  if (t.flipX || t.flipY) {
    ops.push(
      `translate(${cx} ${cy}) scale(${t.flipX ? -1 : 1} ${t.flipY ? -1 : 1}) translate(${-cx} ${-cy})`,
    );
  }
  return ops.length > 0 ? ops.join(" ") : undefined;
}

export function buildSlotCssFilter(t: ImageSlotTransform): string | undefined {
  const b = t.brightness ?? 1;
  const c = t.contrast ?? 1;
  const s = t.saturation ?? 1;
  if (Math.abs(b - 1) < 0.01 && Math.abs(c - 1) < 0.01 && Math.abs(s - 1) < 0.01) {
    return undefined;
  }
  return `brightness(${b}) contrast(${c}) saturate(${s})`;
}

export function SvgPrintMarks({
  design,
  geom,
  t,
}: {
  design: BoxArtDesign;
  geom: TemplateGeometry;
  t: TFunction;
}) {
  const rx = CALIBRATION_RULER_SPEC.xMm;
  const ry = geom.pageHeightMm - CALIBRATION_RULER_SPEC.bottomOffsetMm;

  return (
    <>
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
      {design.showCalibrationRuler && (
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
                y1={
                  ry -
                  (tick % 50 === 0
                    ? CALIBRATION_RULER_SPEC.majorTickMm
                    : CALIBRATION_RULER_SPEC.minorTickMm)
                }
                x2={rx + tick}
                y2={ry}
                stroke="#323844"
                strokeWidth={0.25}
              />
              <text
                x={rx - 1.2 + tick}
                y={ry + CALIBRATION_RULER_SPEC.labelOffsetBelowLineMm}
                fill="#323844"
                fontSize={1.85}
                fontFamily="monospace"
              >
                {tick}
              </text>
            </g>
          ))}
          <text
            x={rx + CALIBRATION_RULER_SPEC.lengthMm + 3}
            y={ry + 0.6}
            fill="#323844"
            fontSize={1.95}
            fontFamily="monospace"
          >
            {t("views.print.canvas.calibrationRuler")} ({design.catalogNumber})
          </text>
        </g>
      )}
    </>
  );
}
