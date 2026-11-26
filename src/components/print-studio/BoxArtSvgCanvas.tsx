import { Box, Eye, Layers, Move, RotateCcw, ZoomIn } from "lucide-react";
import { useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  formatBytes,
  type BoxArtDesign,
  type QrMatrixDto,
} from "../../types/ipc";
import { localizeBuildVersion, localizeMediaLabel } from "../../utils/i18nFormat";
import { getTemplateGeometry } from "./templates";

interface BoxArtSvgCanvasProps {
  design: BoxArtDesign;
  coverUrl: string | null;
  heroUrl: string | null;
  logoUrl: string | null;
  isLandscapeCover?: boolean;
  qrMatrix: QrMatrixDto | null;
  onChangeDesign: (patch: Partial<BoxArtDesign>) => void;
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
  if (!qrMatrix || qrMatrix.side <= 0) {
    return (
      <g>
        <rect x={x} y={y} width={size} height={size} fill="#F8FAFC" rx={0.8} />
        <rect x={x + 3} y={y + 3} width={size - 6} height={size - 6} fill="#1E293B" opacity={0.18} />
      </g>
    );
  }
  const pad = 1.2;
  const inner = Math.max(2, size - pad * 2);
  const cell = inner / qrMatrix.side;
  return (
    <g>
      <rect x={x} y={y} width={size} height={size} fill="#F8FAFC" />
      {qrMatrix.modules.map((dark, idx) => {
        if (!dark) return null;
        const r = Math.floor(idx / qrMatrix.side);
        const c = idx % qrMatrix.side;
        return (
          <rect
            key={idx}
            x={x + pad + c * cell}
            y={y + pad + r * cell}
            width={cell * 1.03}
            height={cell * 1.03}
            fill="#090A0D"
          />
        );
      })}
    </g>
  );
}

export function BoxArtSvgCanvas({
  design,
  coverUrl,
  heroUrl,
  logoUrl,
  isLandscapeCover = false,
  qrMatrix,
  onChangeDesign,
}: BoxArtSvgCanvasProps) {
  const { t } = useTranslation();
  const uid = useId().replace(/[^a-zA-Z0-9]/g, "");
  const geom = getTemplateGeometry(design.template);
  const [zoom, setZoom] = useState<"fit" | "100" | "200">("fit");
  const [mode3d, setMode3d] = useState(false);

  const dragRef = useRef<{
    active: boolean;
    startX: number;
    startY: number;
    origOffsetX: number;
    origOffsetY: number;
  }>({ active: false, startX: 0, startY: 0, origOffsetX: 0, origOffsetY: 0 });

  const handleFrontPointerDown = (e: React.PointerEvent<SVGRectElement>) => {
    e.currentTarget.setPointerCapture(e.pointerId);
    dragRef.current = {
      active: true,
      startX: e.clientX,
      startY: e.clientY,
      origOffsetX: design.coverOffsetX,
      origOffsetY: design.coverOffsetY,
    };
  };

  const handleFrontPointerMove = (e: React.PointerEvent<SVGRectElement>) => {
    if (!dragRef.current.active) return;
    const dxMm = (e.clientX - dragRef.current.startX) * 0.35;
    const dyMm = (e.clientY - dragRef.current.startY) * 0.35;
    onChangeDesign({
      coverOffsetX: Math.max(-45, Math.min(45, Number((dragRef.current.origOffsetX + dxMm).toFixed(1)))),
      coverOffsetY: Math.max(-45, Math.min(45, Number((dragRef.current.origOffsetY + dyMm).toFixed(1)))),
    });
  };

  const handleFrontPointerUp = () => {
    dragRef.current.active = false;
  };

  const pal = design.palette;
  const x0 = geom.originXMm;
  const y0 = geom.originYMm;

  function renderFrontGroup(x: number, y: number, w: number, h: number, clipId: string) {
    const headerH = design.frontStyle === "header_band" ? 11.5 : 0;
    const artY = y + headerH;
    const artH = h - headerH;
    const scaledW = w * design.coverZoom;
    const scaledH = artH * design.coverZoom;
    const imgX = x + (w - scaledW) * 0.5 + design.coverOffsetX;
    const imgY = artY + (artH - scaledH) * 0.5 + design.coverOffsetY;

    return (
      <g>
        <defs>
          <clipPath id={clipId}>
            <rect x={x} y={artY} width={w} height={artH} />
          </clipPath>
        </defs>
        {headerH > 0 && (
          <g>
            <rect x={x} y={y} width={w} height={headerH} fill={pal.surfaceAlt} />
            <rect x={x} y={y + headerH - 0.8} width={w} height={0.8} fill={pal.accent} />
            <text x={x + 5} y={y + 7.4} fill={pal.accent} fontSize={3.1} fontWeight="bold" fontFamily="sans-serif">
              {t("views.print.canvas.headerBand")}
            </text>
            {design.showStoreBadge && (
              <text x={x + w - 28} y={y + 7.4} fill={pal.textPrimary} fontSize={2.6} fontFamily="monospace">
                {t(`stores.${design.store}`).toUpperCase()}
              </text>
            )}
          </g>
        )}

        <rect x={x} y={artY} width={w} height={artH} fill={pal.surface} />
        {coverUrl ? (
          <g clipPath={`url(#${clipId})`}>
            {isLandscapeCover && design.coverZoom === 1 ? (
              <>
                <image
                  href={coverUrl}
                  x={x}
                  y={artY}
                  width={w}
                  height={artH}
                  opacity={0.28}
                  preserveAspectRatio="xMidYMid slice"
                />
                <image
                  href={coverUrl}
                  x={imgX + 4}
                  y={imgY + 4}
                  width={Math.max(10, scaledW - 8)}
                  height={Math.max(10, scaledH - 26)}
                  preserveAspectRatio="xMidYMid meet"
                />
              </>
            ) : (
              <image
                href={coverUrl}
                x={imgX}
                y={imgY}
                width={scaledW}
                height={scaledH}
                preserveAspectRatio="xMidYMid slice"
              />
            )}
            <rect x={x} y={y + h - 22} width={w} height={22} fill="#090A0D" fillOpacity={0.72} />
          </g>
        ) : (
          <g>
            <rect
              x={x + 6}
              y={artY + 8}
              width={w - 12}
              height={artH - 32}
              fill={pal.surfaceAlt}
              stroke={pal.accent}
              strokeOpacity={0.55}
              strokeWidth={0.35}
            />
            <rect x={x + 6} y={artY + 8} width={2.5} height={artH - 32} fill={pal.accent} />
            <text x={x + 12} y={artY + 26} fill={pal.textPrimary} fontSize={6} fontWeight="bold" fontFamily="sans-serif">
              {design.title.slice(0, 22)}
            </text>
            {design.developer && (
              <text x={x + 12} y={artY + 34} fill={pal.textMuted} fontSize={3.2} fontFamily="sans-serif">
                {design.developer.slice(0, 34)}
              </text>
            )}
          </g>
        )}

        {logoUrl && (
          <image
            href={logoUrl}
            x={x + 6}
            y={y + h - 38}
            width={Math.min(w - 14, 68)}
            height={18}
            preserveAspectRatio="xMinYMid meet"
          />
        )}

        {design.showStoreBadge && (
          <g>
            <rect x={x + 5} y={y + h - 16} width={24} height={5.5} fill={pal.badgeBg} />
            <text x={x + 6.8} y={y + h - 12.2} fill={pal.badgeText} fontSize={2.3} fontWeight="bold" fontFamily="sans-serif">
              {t(`stores.${design.store}`).toUpperCase()}
            </text>
          </g>
        )}
        {design.showCatalogNumber && (
          <text x={x + w - 22} y={y + h - 12} fill={pal.accent} fontSize={2.7} fontFamily="monospace">
            {design.catalogNumber}
          </text>
        )}

        <text x={x + 5} y={y + h - 6.5} fill="#F5F7FA" fontSize={3.8} fontWeight="bold" fontFamily="sans-serif">
          {design.title.slice(0, 30)}
        </text>
        {design.subtitle && (
          <text x={x + 5} y={y + h - 2.6} fill="#D1D5DB" fontSize={2.5} fontFamily="sans-serif">
            {design.subtitle.slice(0, 44)}
          </text>
        )}

        {/* Drag-to-pan interactive overlay */}
        <rect
          x={x}
          y={artY}
          width={w}
          height={artH}
          fill="transparent"
          className="cursor-grab active:cursor-grabbing"
          onPointerDown={handleFrontPointerDown}
          onPointerMove={handleFrontPointerMove}
          onPointerUp={handleFrontPointerUp}
        />
      </g>
    );
  }

  function renderSpineGroup(x: number, y: number, w: number, h: number) {
    const textY = design.spineAlignment === "top" ? y + 24 : y + h * 0.27;
    const cx = x + w * 0.5 - 1.2;
    return (
      <g>
        <rect x={x} y={y} width={w} height={h} fill={pal.surfaceAlt} />
        <rect x={x} y={y} width={w} height={2.2} fill={pal.accent} />
        <text x={x + 2.2} y={y + 8.5} fill={pal.accent} fontSize={2.1} fontFamily="monospace">
          CS
        </text>
        {design.showCatalogNumber && (
          <text x={x + 1.8} y={y + 15} fill={pal.textMuted} fontSize={2} fontFamily="monospace">
            {design.catalogNumber.slice(0, 6)}
          </text>
        )}
        <text
          x={cx}
          y={textY}
          transform={`rotate(90 ${cx} ${textY})`}
          fill={pal.textPrimary}
          fontSize={3.1}
          fontWeight={design.spineTitleBold ? "bold" : "normal"}
          fontFamily="sans-serif"
        >
          {design.title.slice(0, 38)}
        </text>
        {design.showStoreBadge && (
          <g>
            <rect x={x + 2} y={y + h - 14} width={w - 4} height={5} fill={pal.badgeBg} />
            <text x={x + 2.6} y={y + h - 10.4} fill={pal.badgeText} fontSize={1.8} fontWeight="bold" fontFamily="sans-serif">
              {t(`stores.${design.store}`).toUpperCase().slice(0, 6)}
            </text>
          </g>
        )}
        <text x={x + 2.2} y={y + h - 3.5} fill={pal.textMuted} fontSize={2} fontFamily="monospace">
          {design.volumeIndex}/{design.totalVolumes}
        </text>
      </g>
    );
  }

  function renderBackGroup(x: number, y: number, w: number, h: number, clipId: string) {
    const pad = 7;
    const innerW = w - pad * 2;
    let cursorY = y + pad;
    const heroH = Math.max(24, Math.min(44, h * 0.25));
    const metaParts = [
      design.releaseYear,
      design.developer,
      design.genres.slice(0, 2).join(" / "),
    ].filter(Boolean);

    const afterHeroY = design.showHeroStrip ? cursorY + heroH + 5 : cursorY + 12;
    const afterMetaY = metaParts.length > 0 ? afterHeroY + 7.5 : afterHeroY;
    const synopsisText =
      design.description?.trim() || t("views.print.canvas.defaultSynopsis");
    const bottomBlockY = y + h - pad - 42;
    const tableY = Math.min(bottomBlockY, Math.max(bottomBlockY - 16, afterMetaY + (design.showDescription ? 24 : 2)));
    const qrSize = design.showQrCode ? 24 : 0;
    const tableW = design.showQrCode ? innerW - qrSize - 4 : innerW;
    const tableH = y + h - pad - tableY;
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
          <clipPath id={clipId}>
            <rect x={x + pad} y={cursorY} width={innerW} height={heroH} />
          </clipPath>
        </defs>
        <rect x={x} y={y} width={w} height={h} fill={pal.surface} />
        {design.showHeroStrip ? (
          <g>
            <rect x={x + pad} y={cursorY} width={innerW} height={heroH} fill={pal.surfaceAlt} />
            {heroUrl && (
              <g clipPath={`url(#${clipId})`}>
                <image
                  href={heroUrl}
                  x={x + pad}
                  y={cursorY}
                  width={innerW}
                  height={heroH}
                  preserveAspectRatio="xMidYMid slice"
                />
                <rect x={x + pad} y={cursorY + heroH - 10} width={innerW} height={10} fill={pal.surface} fillOpacity={0.78} />
              </g>
            )}
            <rect
              x={x + pad}
              y={cursorY}
              width={innerW}
              height={heroH}
              fill="none"
              stroke={pal.accent}
              strokeOpacity={0.55}
              strokeWidth={0.25}
            />
            <text x={x + pad + 3} y={cursorY + heroH - 3} fill={pal.textPrimary} fontSize={3.6} fontWeight="bold" fontFamily="sans-serif">
              {design.title.slice(0, 34)}
            </text>
          </g>
        ) : (
          <text x={x + pad} y={cursorY + 8} fill={pal.textPrimary} fontSize={4.2} fontWeight="bold" fontFamily="sans-serif">
            {design.title.slice(0, 32)}
          </text>
        )}

        {metaParts.length > 0 && (
          <text x={x + pad} y={afterHeroY + 3.5} fill={pal.accent} fontSize={2.5} fontFamily="monospace">
            {metaParts.join(" · ").slice(0, 56)}
          </text>
        )}

        {design.showDescription && (
          <foreignObject x={x + pad} y={afterMetaY} width={innerW} height={24}>
            <div
              style={{
                color: pal.textPrimary,
                fontSize: "2.6px",
                lineHeight: 1.45,
                fontFamily: "sans-serif",
                overflow: "hidden",
              }}
            >
              {synopsisText.slice(0, 260)}
            </div>
          </foreignObject>
        )}

        {design.showSpecsTable && tableH > 10 && (
          <g>
            <rect
              x={x + pad}
              y={tableY}
              width={tableW}
              height={tableH}
              fill={pal.surfaceAlt}
              stroke={pal.accent}
              strokeOpacity={0.5}
              strokeWidth={0.2}
            />
            {rows.map(([k, v], idx) => {
              const ry = tableY + 6 + idx * 5.2;
              if (ry > y + h - pad - 2) return null;
              return (
                <g key={k}>
                  <text x={x + pad + 3} y={ry} fill={pal.accent} fontSize={2.1} fontFamily="monospace">
                    {k}
                  </text>
                  <text x={x + pad + 24} y={ry} fill={pal.textPrimary} fontSize={2.1} fontFamily="monospace">
                    {v.slice(0, 32)}
                  </text>
                </g>
              );
            })}
          </g>
        )}

        {design.showQrCode && (
          <g>
            <QrSvgBlock qrMatrix={qrMatrix} x={x + innerW + pad - qrSize} y={y + h - pad - qrSize - 4} size={qrSize} />
            <text x={x + innerW + pad - qrSize} y={y + h - pad - 0.6} fill={pal.textMuted} fontSize={1.8} fontFamily="monospace">
              {t("views.print.canvas.verifyManifest")}
            </text>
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
          {renderSpineGroup(spineX, y0, geom.spineWidthMm, geom.trimHeightMm)}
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
      const frontY = 18;
      const trayX = (geom.pageWidthMm - 150) * 0.5;
      const trayY = 150;
      const spine = 6.5;
      return (
        <g>
          <rect x={frontX - 3} y={frontY - 3} width={126} height={126} fill={pal.surface} />
          {renderFrontGroup(frontX, frontY, 120, 120, `${uid}-cdfront`)}
          <rect x={frontX} y={frontY} width={120} height={120} fill="none" stroke="#5A6270" strokeWidth={0.25} />

          <rect x={trayX - 3} y={trayY - 3} width={156} height={124} fill={pal.surface} />
          {renderSpineGroup(trayX, trayY, spine, 118)}
          {renderBackGroup(trayX + spine, trayY, 150 - spine * 2, 118, `${uid}-cdback`)}
          {renderSpineGroup(trayX + 150 - spine, trayY, spine, 118)}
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
          <text x={cx + 6} y={y0 + 12} fill={pal.accent} fontSize={3} fontWeight="bold" fontFamily="sans-serif">
            {t("views.print.canvas.papercraft.title")}
          </text>
          <text x={cx + 6} y={y0 + 18} fill={pal.textMuted} fontSize={2.1} fontFamily="monospace">
            {t("views.print.canvas.papercraft.instruction")}
          </text>
          <rect
            x={cx + (cw - 22) * 0.5}
            y={y0 + 28}
            width={22}
            height={22}
            fill="none"
            stroke={pal.accent}
            strokeWidth={0.4}
            strokeDasharray="1.5 1.2"
          />
          <text x={cx + (cw - 22) * 0.5 + 3} y={y0 + 40} fill={pal.textPrimary} fontSize={2.3} fontFamily="monospace">
            {t("views.print.canvas.papercraft.microsd")}
          </text>
          <rect
            x={cx + (cw - 20) * 0.5}
            y={y0 + 62}
            width={20}
            height={56}
            fill="none"
            stroke={pal.accent}
            strokeWidth={0.4}
            strokeDasharray="1.5 1.2"
          />
          <text x={cx + (cw - 20) * 0.5 + 2.5} y={y0 + 91} fill={pal.textPrimary} fontSize={2.3} fontFamily="monospace">
            {t("views.print.canvas.papercraft.usbVault")}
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

    const labels = [
      { kind: t("views.print.canvas.stickers.usbSpineA"), x: x0, y: y0 + 4, w: 82, h: 34 },
      { kind: t("views.print.canvas.stickers.usbSpineB"), x: x0 + 92, y: y0 + 4, w: 82, h: 34 },
      { kind: t("views.print.canvas.stickers.microsdA"), x: x0, y: y0 + 48, w: 52, h: 34 },
      { kind: t("views.print.canvas.stickers.microsdB"), x: x0 + 60, y: y0 + 48, w: 52, h: 34 },
      { kind: t("views.print.canvas.stickers.discSealA"), x: x0, y: y0 + 92, w: 174, h: 60 },
      { kind: t("views.print.canvas.stickers.discSealB"), x: x0, y: y0 + 162, w: 174, h: 60 },
    ];
    return (
      <g>
        <text x={x0} y={y0 - 4} fill="#181B22" fontSize={3.6} fontWeight="bold" fontFamily="sans-serif">
          {t("views.print.canvas.stickers.sheetTitle", {
            title: design.title,
            catalog: design.catalogNumber,
          })}
        </text>
        {labels.map((lb) => (
          <g key={lb.kind}>
            <rect x={lb.x} y={lb.y} width={lb.w} height={lb.h} fill={pal.surface} stroke={pal.accent} strokeWidth={0.35} />
            <rect x={lb.x} y={lb.y} width={3} height={lb.h} fill={pal.accent} />
            <text x={lb.x + 6} y={lb.y + 8} fill={pal.accent} fontSize={2.1} fontFamily="monospace">
              {lb.kind}
            </text>
            <text x={lb.x + 6} y={lb.y + 15.5} fill={pal.textPrimary} fontSize={3.2} fontWeight="bold" fontFamily="sans-serif">
              {design.title.slice(0, lb.w < 70 ? 16 : 32)}
            </text>
            <text x={lb.x + 6} y={lb.y + 22} fill={pal.textMuted} fontSize={2.2} fontFamily="monospace">
              {design.catalogNumber} · {t(`stores.${design.store}`).toUpperCase()} · v{localizeBuildVersion(t, design.buildVersion)}
            </text>
            {lb.w >= 80 && design.showQrCode && (
              <QrSvgBlock qrMatrix={qrMatrix} x={lb.x + lb.w - 28} y={lb.y + 4} size={24} />
            )}
          </g>
        ))}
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
          <span className="ml-2 font-mono text-[10px] text-zinc-400">
            {geom.trimWidthMm} × {geom.trimHeightMm} mm
            {geom.spineWidthMm > 0 ? ` · ${geom.spineWidthMm}mm` : ""}
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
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
            onClick={() => onChangeDesign({ coverZoom: 1, coverOffsetX: 0, coverOffsetY: 0 })}
            className="inline-flex items-center gap-1 rounded-sm border border-white/10 bg-[#181B22] px-2 py-1 text-[10px] text-zinc-300 hover:text-white"
          >
            <RotateCcw className="h-3 w-3" aria-hidden="true" />
            {t("views.print.resetFraming")}
          </button>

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
        </div>
      </div>

      {/* Live Preview Stage */}
      <div className="relative flex min-h-[470px] flex-1 items-center justify-center overflow-auto bg-[#07080B] p-5">
        {mode3d ? (
          <div className="flex flex-col items-center gap-4 py-6" style={{ perspective: "1200px" }}>
            <div
              className="relative flex overflow-hidden rounded-sm border border-white/20 shadow-[0_24px_55px_rgba(0,0,0,0.85)]"
              style={{
                transform: "rotateY(-24deg) rotateX(6deg)",
                transformStyle: "preserve-3d",
                backgroundColor: pal.surface,
              }}
            >
              {/* 3D Spine Edge */}
              <div
                className="flex w-8 flex-col items-center justify-between border-r border-white/20 py-3"
                style={{ backgroundColor: pal.surfaceAlt }}
              >
                <span className="font-mono text-[9px] font-bold" style={{ color: pal.accent }}>
                  CS
                </span>
                <span
                  className="whitespace-nowrap text-[11px] font-bold"
                  style={{
                    color: pal.textPrimary,
                    writingMode: "vertical-rl",
                  }}
                >
                  {design.title}
                </span>
                <span className="font-mono text-[8px]" style={{ color: pal.textMuted }}>
                  {design.catalogNumber}
                </span>
              </div>
              {/* 3D Front Cover */}
              <div className="relative h-[340px] w-[248px] overflow-hidden" style={{ backgroundColor: pal.surface }}>
                {coverUrl ? (
                  isLandscapeCover && design.coverZoom === 1 ? (
                    <>
                      <img
                        src={coverUrl}
                        alt=""
                        aria-hidden="true"
                        className="pointer-events-none absolute inset-0 h-full w-full scale-110 object-cover opacity-45 blur-md"
                      />
                      <img
                        src={coverUrl}
                        alt={design.title}
                        className="relative z-10 h-full w-full object-contain p-2 drop-shadow-xl"
                      />
                    </>
                  ) : (
                    <img
                      src={coverUrl}
                      alt={design.title}
                      className="h-full w-full object-cover"
                      style={{
                        transform: `scale(${design.coverZoom}) translate(${design.coverOffsetX}px, ${design.coverOffsetY}px)`,
                      }}
                    />
                  )
                ) : (
                  <div className="flex h-full flex-col justify-between p-5">
                    <span className="font-mono text-[10px] font-bold" style={{ color: pal.accent }}>
                      {t(`stores.${design.store}`).toUpperCase()}
                    </span>
                    <div className="text-lg font-extrabold" style={{ color: pal.textPrimary }}>
                      {design.title}
                    </div>
                    <span className="font-mono text-[10px]" style={{ color: pal.textMuted }}>
                      {design.catalogNumber}
                    </span>
                  </div>
                )}
                <div className="absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/90 via-black/45 to-transparent p-3">
                  <div className="text-sm font-bold text-white">{design.title}</div>
                  <div className="font-mono text-[10px]" style={{ color: pal.accent }}>
                    {design.catalogNumber} · {t(`stores.${design.store}`).toUpperCase()}
                  </div>
                </div>
              </div>
            </div>
          </div>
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
                {[x0, x0 + geom.trimWidthMm].map((cx, ix) =>
                  [y0, y0 + geom.trimHeightMm].map((cy, iy) => {
                    const sx = ix === 0 ? -1 : 1;
                    const sy = iy === 0 ? -1 : 1;
                    return (
                      <g key={`${ix}-${iy}`}>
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
                )}
              </g>
            )}
            {design.showCalibrationRuler && (
              <g>
                <line
                  x1={12}
                  y1={geom.pageHeightMm - 9}
                  x2={62}
                  y2={geom.pageHeightMm - 9}
                  stroke="#323844"
                  strokeWidth={0.3}
                />
                {[0, 10, 20, 30, 40, 50].map((tick) => (
                  <g key={tick}>
                    <line
                      x1={12 + tick}
                      y1={geom.pageHeightMm - 9 - (tick % 50 === 0 ? 2.8 : 1.8)}
                      x2={12 + tick}
                      y2={geom.pageHeightMm - 9}
                      stroke="#323844"
                      strokeWidth={0.25}
                    />
                    <text x={10.8 + tick} y={geom.pageHeightMm - 5.5} fill="#323844" fontSize={2} fontFamily="monospace">
                      {tick}
                    </text>
                  </g>
                ))}
                <text x={65} y={geom.pageHeightMm - 8} fill="#323844" fontSize={2.1} fontFamily="monospace">
                  {t("views.print.canvas.calibrationRuler")} ({design.catalogNumber})
                </text>
              </g>
            )}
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
            zoom: design.coverZoom.toFixed(2),
            x: design.coverOffsetX,
            y: design.coverOffsetY,
          })}
        </span>
      </div>
    </div>
  );
}
