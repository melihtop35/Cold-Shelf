import { formatBytes } from "../../../types/ipc";
import { localizeBuildVersion, localizeMediaLabel } from "../../../utils/i18nFormat";
import {
  computeBackLayout,
  computeFrontLayout,
  computeSpineLayout,
  wrapPlainLines,
} from "../layoutMetrics";
import { getSlotTransform, type ImageSlotId } from "../templates";
import { buildSlotCssFilter, QrSvgBlock } from "./SvgPrintMarks";
import type { CanvasRenderContext } from "./types";

function renderBorderFrameSvg(ctx: CanvasRenderContext, x: number, y: number, w: number, h: number) {
  const { design } = ctx;
  const pal = design.palette;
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
        <rect
          x={x + 2.2}
          y={y + 2.2}
          width={Math.max(2, w - 4.4)}
          height={Math.max(2, h - 4.4)}
          strokeWidth={0.4}
          opacity={0.85}
        />
        <rect
          x={x + 3.8}
          y={y + 3.8}
          width={Math.max(2, w - 7.6)}
          height={Math.max(2, h - 7.6)}
          strokeWidth={0.2}
          opacity={0.55}
        />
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
              <path
                key={`${ix}-${iy}`}
                d={`M ${cx + sx * l} ${cy} L ${cx} ${cy} L ${cx} ${cy + sy * l}`}
              />
            );
          }),
        )}
      </g>
    );
  }
  return null;
}

export function renderFrontGroup(
  ctx: CanvasRenderContext,
  x: number,
  y: number,
  w: number,
  h: number,
  clipId: string,
) {
  const {
    design,
    t,
    coverUrl,
    logoUrl,
    isLandscapeCover,
    renderSlotImage,
    renderInteractiveSlotOverlay,
  } = ctx;
  const pal = design.palette;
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

      {renderBorderFrameSvg(ctx, x, y, w, h)}
      {renderInteractiveSlotOverlay("cover", x, L.artY, w, L.artH, t("views.print.slots.cover"))}

      {design.showLogo && logoUrl && (
        <g>
          {renderSlotImage("logo", logoUrl, logoBox.x, logoBox.y, logoBox.w, logoBox.h, `${clipId}-logo`, "meet")}
          {renderInteractiveSlotOverlay("logo", logoBox.x, logoBox.y, logoBox.w, logoBox.h, t("views.print.slots.logo"))}
        </g>
      )}
    </g>
  );
}

export function renderSpineGroup(
  ctx: CanvasRenderContext,
  x: number,
  y: number,
  w: number,
  h: number,
  clipId: string,
) {
  const { design, t, spineUrl, renderSlotImage, renderInteractiveSlotOverlay } = ctx;
  const pal = design.palette;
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

function renderBackPatternSvg(ctx: CanvasRenderContext, x: number, y: number, w: number, h: number) {
  const { design } = ctx;
  const pal = design.palette;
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

export function renderBackGroup(
  ctx: CanvasRenderContext,
  x: number,
  y: number,
  w: number,
  h: number,
  clipId: string,
) {
  const {
    design,
    t,
    activeSlot,
    backBgUrl,
    heroUrl,
    screenshotUrls,
    qrMatrix,
    renderSlotImage,
    renderInteractiveSlotOverlay,
  } = ctx;
  const pal = design.palette;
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
  const synopsisText = design.description?.trim() || t("views.print.canvas.defaultSynopsis");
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
        design.mediaLabel ? localizeMediaLabel(t, design.mediaLabel) : t("app.name")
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
      {renderBackPatternSvg(ctx, x, y, w, h)}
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
        <text x={B.metaPos.x} y={B.metaPos.y} fill={pal.accent} fontSize={B.metaPos.font} fontFamily="monospace">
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
