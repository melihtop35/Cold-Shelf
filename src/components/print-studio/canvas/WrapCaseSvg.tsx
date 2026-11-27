import { renderBackGroup, renderFrontGroup, renderSpineGroup } from "./SvgPanels";
import type { CanvasRenderContext } from "./types";

export function WrapCaseSvg({ ctx }: { ctx: CanvasRenderContext }) {
  const { design, geom, uid } = ctx;
  const pal = design.palette;
  const x0 = geom.originXMm;
  const y0 = geom.originYMm;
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
      {renderBackGroup(ctx, x0, y0, geom.backWidthMm, geom.trimHeightMm, `${uid}-back`)}
      {renderSpineGroup(ctx, spineX, y0, geom.spineWidthMm, geom.trimHeightMm, `${uid}-spine`)}
      {renderFrontGroup(ctx, frontX, y0, geom.frontWidthMm, geom.trimHeightMm, `${uid}-front`)}
      {design.showFoldGuides && (
        <g stroke="#F59E0B" strokeWidth={0.35} strokeDasharray="1.5 1.2">
          <line x1={spineX} y1={y0} x2={spineX} y2={y0 + geom.trimHeightMm} />
          <line x1={frontX} y1={y0} x2={frontX} y2={y0 + geom.trimHeightMm} />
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
