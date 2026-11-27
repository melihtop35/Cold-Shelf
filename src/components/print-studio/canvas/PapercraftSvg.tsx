import { wrapPlainLines } from "../layoutMetrics";
import { renderBackGroup, renderFrontGroup } from "./SvgPanels";
import type { CanvasRenderContext } from "./types";

export function PapercraftSvg({ ctx }: { ctx: CanvasRenderContext }) {
  const { design, geom, uid, t } = ctx;
  const pal = design.palette;
  const x0 = geom.originXMm;
  const y0 = geom.originYMm;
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
      {renderFrontGroup(ctx, x0, y0, geom.frontWidthMm, geom.trimHeightMm, `${uid}-pcfront`)}
      <rect x={cx} y={y0} width={cw} height={geom.trimHeightMm} fill={pal.surfaceAlt} />
      <text
        x={centerMid}
        y={y0 + 11}
        textAnchor="middle"
        fill={pal.accent}
        fontSize={2.6}
        fontWeight="bold"
        fontFamily="sans-serif"
      >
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
      <text
        x={centerMid}
        y={y0 + 40.5}
        textAnchor="middle"
        fill={pal.textPrimary}
        fontSize={2.2}
        fontFamily="monospace"
      >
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
      <text
        x={centerMid}
        y={y0 + 91.5}
        textAnchor="middle"
        fill={pal.textPrimary}
        fontSize={2.2}
        fontFamily="monospace"
      >
        {t("views.print.canvas.papercraft.usbVault")}
      </text>
      <text
        x={centerMid}
        y={y0 + geom.trimHeightMm - 6}
        textAnchor="middle"
        fill={pal.textMuted}
        fontSize={1.9}
        fontFamily="monospace"
      >
        {design.catalogNumber} · VOL {design.volumeIndex}/{design.totalVolumes}
      </text>
      {renderBackGroup(ctx, cx + cw, y0, geom.backWidthMm, geom.trimHeightMm, `${uid}-pcback`)}
      {design.showFoldGuides && (
        <g stroke="#F59E0B" strokeWidth={0.35} strokeDasharray="1.5 1.2">
          <line x1={cx} y1={y0} x2={cx} y2={y0 + geom.trimHeightMm} />
          <line x1={cx + cw} y1={y0} x2={cx + cw} y2={y0 + geom.trimHeightMm} />
        </g>
      )}
      <rect
        x={x0}
        y={y0}
        width={geom.trimWidthMm}
        height={geom.trimHeightMm}
        fill="none"
        stroke="#5A6270"
        strokeWidth={0.25}
      />
    </g>
  );
}
