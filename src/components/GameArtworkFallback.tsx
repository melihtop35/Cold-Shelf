import { memo } from "react";
import { useTranslation } from "react-i18next";
import type { StoreKind } from "../types/ipc";
import { StoreIcon } from "./StoreIcon";

export interface GameArtworkFallbackProps {
  title: string;
  store: StoreKind;
  variant: "poster" | "hero" | "console-slider" | "console-grid" | "showcase";
  showTitle?: boolean;
  metaText?: string | null;
  className?: string;
}

const STORE_ACCENT_RGB: Record<StoreKind, string> = {
  steam: "102 192 244",
  gog: "192 132 252",
  epic: "228 228 231",
  amazon: "56 189 248",
  ea: "248 113 113",
  ubisoft: "96 165 250",
  xbox: "74 222 128",
  playstation: "96 165 250",
  manual: "245 158 11",
};

/**
 * Tactile hardware-vault fallback artwork rendered consistently whenever cover
 * or hero media is missing. Console variants default `showTitle` to `false` so
 * titles are never duplicated inside the image box and the card footer.
 */
export const GameArtworkFallback = memo(function GameArtworkFallback({
  title,
  store,
  variant,
  showTitle,
  metaText,
  className = "",
}: GameArtworkFallbackProps) {
  const { t } = useTranslation();
  const accentRgb = STORE_ACCENT_RGB[store] ?? "245 158 11";
  const shouldShowTitle =
    showTitle ?? (variant === "poster" || variant === "hero");
  const isCompact = variant === "console-slider";
  const isHero = variant === "hero";
  const isShowcase = variant === "showcase";

  const iconSize = isCompact ? 20 : isHero ? 28 : isShowcase ? 22 : 24;

  return (
    <div
      data-testid="game-artwork-fallback"
      data-fallback-variant={variant}
      className={`relative flex h-full w-full flex-col overflow-hidden bg-[color:var(--surface-plate)] ${
        shouldShowTitle ? "justify-between p-3" : "items-center justify-center p-3"
      } ${className}`}
      style={{
        backgroundImage: `radial-gradient(ellipse 85% 70% at 50% 35%, rgb(${accentRgb} / 0.18), transparent 72%), repeating-linear-gradient(0deg, rgba(255,255,255,0.025) 0 1px, transparent 1px 16px), repeating-linear-gradient(90deg, rgba(255,255,255,0.025) 0 1px, transparent 1px 16px), linear-gradient(160deg, #171a23 0%, #0d0f15 60%, #090b10 100%)`,
      }}
    >
      {/* Subtle architectural corner ticks */}
      <span
        aria-hidden="true"
        className="pointer-events-none absolute left-2 top-2 h-2.5 w-2.5 border-l border-t"
        style={{ borderColor: `rgb(${accentRgb} / 0.38)` }}
      />
      <span
        aria-hidden="true"
        className="pointer-events-none absolute right-2 top-2 h-2.5 w-2.5 border-r border-t"
        style={{ borderColor: `rgb(${accentRgb} / 0.38)` }}
      />
      <span
        aria-hidden="true"
        className="pointer-events-none absolute bottom-2 left-2 h-2.5 w-2.5 border-b border-l"
        style={{ borderColor: `rgb(${accentRgb} / 0.25)` }}
      />
      <span
        aria-hidden="true"
        className="pointer-events-none absolute bottom-2 right-2 h-2.5 w-2.5 border-b border-r"
        style={{ borderColor: `rgb(${accentRgb} / 0.25)` }}
      />

      {shouldShowTitle ? (
        <>
          <div className="relative z-10 flex items-center gap-1.5 pr-12">
            <span
              className="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-sm border bg-black/45"
              style={{
                borderColor: `rgb(${accentRgb} / 0.4)`,
                color: `rgb(${accentRgb})`,
              }}
            >
              <StoreIcon store={store} size={13} />
            </span>
            <span className="truncate font-mono text-[10px] font-semibold uppercase tracking-widest text-zinc-300">
              {t(`stores.${store}`)}
            </span>
          </div>

          <div className="relative z-10 my-auto flex flex-col items-center justify-center gap-2.5 py-2 text-center">
            <div
              className="console-chamfer-sm flex h-12 w-12 items-center justify-center border bg-black/40 shadow-inner"
              style={{
                borderColor: `rgb(${accentRgb} / 0.35)`,
                color: `rgb(${accentRgb})`,
              }}
            >
              <StoreIcon store={store} size={iconSize} />
            </div>
            <p
              className={`line-clamp-3 font-extrabold leading-snug tracking-tight text-zinc-100 ${
                isHero ? "text-base" : "text-sm"
              }`}
            >
              {title}
            </p>
          </div>

          <div className="relative z-10 flex items-center justify-between gap-2 pb-5">
            {metaText ? (
              <span className="truncate font-mono text-[10px] text-zinc-300">
                {metaText}
              </span>
            ) : (
              <span className="h-2.5" aria-hidden="true" />
            )}
          </div>
        </>
      ) : (
        <div
          className="console-chamfer-sm relative z-10 flex items-center justify-center border bg-black/45 shadow-inner"
          style={{
            width: isCompact ? 42 : isShowcase ? 48 : 56,
            height: isCompact ? 42 : isShowcase ? 48 : 56,
            borderColor: `rgb(${accentRgb} / 0.42)`,
            color: `rgb(${accentRgb})`,
          }}
        >
          <StoreIcon store={store} size={iconSize} />
        </div>
      )}
    </div>
  );
});
