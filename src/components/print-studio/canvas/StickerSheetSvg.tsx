import { localizeBuildVersion } from "../../../utils/i18nFormat";
import { computeStickerSlots } from "../layoutMetrics";
import { QrSvgBlock } from "./SvgPrintMarks";
import type { CanvasRenderContext } from "./types";

export function StickerSheetSvg({ ctx }: { ctx: CanvasRenderContext }) {
  const { design, geom, uid, t, coverUrl, qrMatrix } = ctx;
  const pal = design.palette;
  const x0 = geom.originXMm;
  const y0 = geom.originYMm;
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
            <rect
              x={lb.x}
              y={lb.y}
              width={lb.w}
              height={lb.h}
              fill={pal.surface}
              stroke={pal.accent}
              strokeWidth={0.35}
            />
            <rect x={lb.x} y={lb.y} width={3} height={lb.h} fill={pal.accent} />
            {st.coverRect && coverUrl && (
              <g>
                <defs>
                  <clipPath id={`${uid}-stk-${st.index}`}>
                    <rect
                      x={st.coverRect.x}
                      y={st.coverRect.y}
                      width={st.coverRect.w}
                      height={st.coverRect.h}
                    />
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
