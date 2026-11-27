import { renderBackGroup, renderFrontGroup, renderSpineGroup } from "./SvgPanels";
import type { CanvasRenderContext } from "./types";

export function CdJewelSvg({ ctx }: { ctx: CanvasRenderContext }) {
  const { design, geom, uid } = ctx;
  const pal = design.palette;
  const y0 = geom.originYMm;
  const frontX = (geom.pageWidthMm - 120) * 0.5;
  const frontY = y0;
  const trayX = (geom.pageWidthMm - 150) * 0.5;
  const trayY = y0 + 134;
  const spine = 6.5;

  return (
    <g>
      <rect x={frontX - 3} y={frontY - 3} width={126} height={126} fill={pal.surface} />
      {renderFrontGroup(ctx, frontX, frontY, 120, 120, `${uid}-cdfront`)}
      <rect x={frontX} y={frontY} width={120} height={120} fill="none" stroke="#5A6270" strokeWidth={0.25} />

      <rect x={trayX - 3} y={trayY - 3} width={156} height={124} fill={pal.surface} />
      {renderSpineGroup(ctx, trayX, trayY, spine, 118, `${uid}-cdspine-l`)}
      {renderBackGroup(ctx, trayX + spine, trayY, 150 - spine * 2, 118, `${uid}-cdback`)}
      {renderSpineGroup(ctx, trayX + 150 - spine, trayY, spine, 118, `${uid}-cdspine-r`)}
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
