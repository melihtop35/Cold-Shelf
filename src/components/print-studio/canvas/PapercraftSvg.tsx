import { PHYSICAL_SPECS } from "../../../types/ipc";
import { renderBackGroup, renderFrontGroup } from "./SvgPanels";
import type { CanvasRenderContext } from "./types";

export function PapercraftSvg({ ctx }: { ctx: CanvasRenderContext }) {
  const { design, geom, uid, t } = ctx;
  const pal = design.palette;
  const tri = PHYSICAL_SPECS.triFold;
  const mh = PHYSICAL_SPECS.mediaHolder;

  const x0 = geom.originXMm;
  const y0 = geom.originYMm;
  const innerW = tri.innerWidthMm;
  const baseW = tri.baseWidthMm;
  const outerW = tri.outerWidthMm;
  const tabW = tri.tuckTabWidthMm;
  const tabH = tri.tuckTabHeightMm;
  const topH = tri.topFlapHeightMm;
  const bodyH = tri.bodyHeightMm;
  const botH = tri.bottomFlapHeightMm;
  const taper = tri.flapTaperMm;

  const bodyY = y0 + topH;
  const centerX = x0 + innerW;
  const outerX = centerX + baseW;
  const tabX = outerX + outerW;
  const centerMid = centerX + baseW * 0.5;
  const tabY0 = bodyY + (bodyH - tabH) * 0.5;
  const tabY1 = tabY0 + tabH;

  const topFlapPoints = `${centerX},${bodyY} ${centerX + taper},${y0} ${centerX + baseW - taper},${y0} ${centerX + baseW},${bodyY}`;
  const botFlapPoints = `${centerX},${bodyY + bodyH} ${centerX + baseW},${bodyY + bodyH} ${centerX + baseW - taper},${bodyY + bodyH + botH} ${centerX + taper},${bodyY + bodyH + botH}`;
  const tabPoints = `${tabX},${tabY0} ${tabX + tabW},${tabY0 + 4.5} ${tabX + tabW},${tabY1 - 4.5} ${tabX},${tabY1}`;

  const renderMediaGuide = () => {
    const cy = bodyY + bodyH * 0.48;
    if (design.mediaHolder === "micro_sd") {
      const sw = mh.microSdPocketWMm;
      const sh = mh.microSdPocketHMm;
      const offsets = design.microSdBackupSlot ? [-10, 10] : [0];
      return (
        <g>
          {offsets.map((dx) => (
            <rect
              key={dx}
              x={centerMid + dx - sw * 0.5}
              y={cy - sh * 0.5}
              width={sw}
              height={sh}
              fill="none"
              stroke={pal.accent}
              strokeWidth={0.38}
              strokeDasharray="1.5 1.2"
            />
          ))}
          <text
            x={centerMid}
            y={cy + sh * 0.5 + 7}
            textAnchor="middle"
            fill={pal.textPrimary}
            fontSize={1.9}
            fontFamily="monospace"
          >
            {`MICROSD (${sw.toFixed(1)}×${sh.toFixed(1)} mm)`}
          </text>
        </g>
      );
    }

    if (design.mediaHolder === "full_sd") {
      const sw = mh.fullSdPocketWMm;
      const sh = mh.fullSdPocketHMm;
      return (
        <g>
          <rect
            x={centerMid - sw * 0.5}
            y={cy - sh * 0.5}
            width={sw}
            height={sh}
            fill="none"
            stroke={pal.accent}
            strokeWidth={0.38}
            strokeDasharray="1.5 1.2"
          />
          <text
            x={centerMid}
            y={cy + sh * 0.5 + 7}
            textAnchor="middle"
            fill={pal.textPrimary}
            fontSize={1.9}
            fontFamily="monospace"
          >
            {`FULL SD (${sw.toFixed(1)}×${sh.toFixed(1)} mm)`}
          </text>
        </g>
      );
    }

    if (design.mediaHolder === "modular_usb") {
      const usb = design.usbCradle;
      const bw = usb.bodyWidthMm + mh.usbClearanceMm;
      const bl = usb.bodyLengthMm + mh.usbClearanceMm;
      const dockW = usb.connector === "usb_c" ? mh.usbCSocketWMm : mh.usbASocketWMm;
      const dockD = usb.connector === "usb_c" ? mh.usbCSocketDMm : mh.usbASocketDMm;
      const topY = bodyY + (bodyH - (bl + dockD)) * 0.5;
      return (
        <g>
          <rect
            x={centerMid - dockW * 0.5}
            y={topY}
            width={dockW}
            height={dockD}
            fill="none"
            stroke={pal.accent}
            strokeWidth={0.38}
            strokeDasharray="1.5 1.2"
          />
          <rect
            x={centerMid - bw * 0.5}
            y={topY + dockD}
            width={bw}
            height={bl}
            fill="none"
            stroke={pal.accent}
            strokeWidth={0.38}
            strokeDasharray="1.5 1.2"
          />
          <text
            x={centerMid}
            y={topY + dockD + bl * 0.5}
            textAnchor="middle"
            fill={pal.textPrimary}
            fontSize={1.8}
            fontFamily="monospace"
          >
            {`USB ${usb.bodyWidthMm}×${usb.bodyThicknessMm}×${usb.bodyLengthMm}mm`}
          </text>
        </g>
      );
    }

    return (
      <g>
        <rect
          x={centerMid - 32}
          y={bodyY + (bodyH - 64) * 0.5}
          width={64}
          height={64}
          fill="none"
          stroke={pal.accent}
          strokeWidth={0.38}
          strokeDasharray="1.5 1.2"
        />
        <text
          x={centerMid}
          y={bodyY + bodyH * 0.5}
          textAnchor="middle"
          fill={pal.textPrimary}
          fontSize={1.9}
          fontFamily="monospace"
        >
          {t("views.print.canvas.papercraft.pocketLabel")}
        </text>
      </g>
    );
  };

  return (
    <g>
      <rect
        x={x0 - geom.bleedMm}
        y={y0 - geom.bleedMm}
        width={geom.trimWidthMm + geom.bleedMm * 2}
        height={geom.trimHeightMm + geom.bleedMm * 2}
        fill={pal.surface}
        opacity={0.14}
      />

      {/* Left Inner Tuck Panel (Back Cover) */}
      {renderBackGroup(ctx, x0, bodyY, innerW, bodyH, `${uid}-pcback`)}

      {/* Center Base Panel + Top/Bottom Envelope Flaps */}
      <rect x={centerX} y={bodyY} width={baseW} height={bodyH} fill={pal.surfaceAlt} />
      <polygon points={topFlapPoints} fill={pal.surfaceAlt} stroke="#5A6270" strokeWidth={0.25} />
      <polygon points={botFlapPoints} fill={pal.surfaceAlt} stroke="#5A6270" strokeWidth={0.25} />

      <text
        x={centerMid}
        y={y0 + topH * 0.6}
        textAnchor="middle"
        fill={pal.textMuted}
        fontSize={1.7}
        fontFamily="monospace"
      >
        {t("views.print.canvas.papercraft.topFlap")}
      </text>
      <text
        x={centerMid}
        y={bodyY + bodyH + botH * 0.55}
        textAnchor="middle"
        fill={pal.textMuted}
        fontSize={1.7}
        fontFamily="monospace"
      >
        {t("views.print.canvas.papercraft.bottomFlap")}
      </text>

      <text
        x={centerMid}
        y={bodyY + 10}
        textAnchor="middle"
        fill={pal.accent}
        fontSize={2.5}
        fontWeight="bold"
        fontFamily="sans-serif"
      >
        {t("views.print.canvas.papercraft.title")}
      </text>
      <text
        x={centerMid}
        y={bodyY + 15}
        textAnchor="middle"
        fill={pal.textMuted}
        fontSize={1.7}
        fontFamily="monospace"
      >
        {`${innerW.toFixed(1)} / ${baseW.toFixed(1)} / ${outerW.toFixed(1)} mm`}
      </text>

      {renderMediaGuide()}

      <text
        x={centerMid}
        y={bodyY + bodyH - 6}
        textAnchor="middle"
        fill={pal.textMuted}
        fontSize={1.85}
        fontFamily="monospace"
      >
        {design.catalogNumber} · VOL {design.volumeIndex}/{design.totalVolumes}
      </text>

      {/* Right Outer Cover Flap (Front Cover) */}
      {renderFrontGroup(ctx, outerX, bodyY, outerW, bodyH, `${uid}-pcfront`)}

      {/* Interlocking Tuck Tab */}
      <polygon points={tabPoints} fill={pal.surfaceAlt} stroke="#5A6270" strokeWidth={0.25} />

      {/* Tuck Slit Cut Line on Left Inner Panel */}
      <line
        x1={x0 + 5}
        y1={tabY0}
        x2={x0 + 5}
        y2={tabY1}
        stroke={pal.accent}
        strokeWidth={0.4}
        strokeDasharray="1.5 1.2"
      />

      {/* Crease Fold Guides */}
      {design.showFoldGuides && (
        <g stroke="#F59E0B" strokeWidth={0.35} strokeDasharray="1.5 1.2">
          <line x1={centerX} y1={bodyY} x2={centerX} y2={bodyY + bodyH} />
          <line x1={outerX} y1={bodyY} x2={outerX} y2={bodyY + bodyH} />
          <line x1={tabX} y1={tabY0} x2={tabX} y2={tabY1} />
          <line x1={centerX} y1={bodyY} x2={centerX + baseW} y2={bodyY} />
          <line x1={centerX} y1={bodyY + bodyH} x2={centerX + baseW} y2={bodyY + bodyH} />
        </g>
      )}

      <rect
        x={x0}
        y={bodyY}
        width={innerW + baseW + outerW}
        height={bodyH}
        fill="none"
        stroke="#5A6270"
        strokeWidth={0.25}
      />
    </g>
  );
}
