import { renderBackGroup, renderFrontGroup } from "./SvgPanels";
import type { CanvasRenderContext } from "./types";

export function GameCardSvg({ ctx }: { ctx: CanvasRenderContext }) {
  const { design, geom, uid } = ctx;
  const pal = design.palette;
  const x0 = geom.originXMm;
  const y0 = geom.originYMm;

  return (
    <g>
      <rect
        x={x0 - geom.bleedMm}
        y={y0 - geom.bleedMm}
        width={geom.trimWidthMm + geom.bleedMm * 2}
        height={geom.trimHeightMm + geom.bleedMm * 2}
        fill={pal.surface}
      />
      {renderFrontGroup(ctx, x0, y0, geom.frontWidthMm, geom.trimHeightMm, `${uid}-cardf`)}
      {renderBackGroup(
        ctx,
        x0 + geom.frontWidthMm,
        y0,
        geom.backWidthMm,
        geom.trimHeightMm,
        `${uid}-cardb`,
      )}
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
