import type { StoreKind } from "../types/ipc";

export interface StoreButtonTheme {
  /** Base hex background used for WCAG contrast guarantees and accent styling. */
  backgroundHex: string;
  /** Base hex foreground text color paired with `backgroundHex`. */
  textHex: string;
  /** Primary brand accent hex for modal highlights and glows. */
  accentHex: string;
  /** Interactive button classes (base, hover, active, focus-visible, disabled). */
  buttonClass: string;
  /** Subtle badge pill classes for headers and secondary store indicators. */
  badgeClass: string;
  /** Focus ring accent color class. */
  focusRingClass: string;
  /** 3px top accent bar gradient across the modal header. */
  topBarClass: string;
  /** Store-tinted outer modal shell border and shadow glow. */
  modalBorderClass: string;
  /** Subtle CSS radial-gradient backdrop wash for the hero banner. */
  heroGlowBackground: string;
  /** Accent border around the vertical cover frame. */
  posterBorderClass: string;
  /** Subtle corner watermark color for the large decorative store glyph. */
  watermarkColorClass: string;
  /** Store-branded active copy tab styling in multi-store switchers. */
  activeTabClass: string;
  /** Left accent stripe and border tint for the telemetry card. */
  telemetryBorderClass: string;
  /** Signature readable accent text color for telemetry & fallback tags. */
  accentTextClass: string;
  /** Store-colored hover border on the Close button. */
  closeButtonHoverClass: string;
}

/**
 * Centralized brand identity theme map for every `StoreKind`.
 * All primary foreground/background pairings meet WCAG AA (>= 4.5:1) contrast.
 */
export const STORE_THEME: Record<StoreKind, StoreButtonTheme> = {
  steam: {
    backgroundHex: "#1b2838",
    textHex: "#e6f4ff",
    accentHex: "#66c0f4",
    buttonClass:
      "border border-[#66c0f4]/60 bg-[#1b2838] text-[#e6f4ff] hover:bg-[#2a475e] hover:border-[#66c0f4] active:bg-[#141f2d] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#66c0f4] focus-visible:ring-offset-2 focus-visible:ring-offset-[color:var(--surface-base)] disabled:opacity-50 disabled:pointer-events-none",
    badgeClass: "border-[#66c0f4]/35 bg-[#1b2838]/90 text-[#c7e6ff]",
    focusRingClass: "focus-visible:ring-[#66c0f4]",
    topBarClass: "bg-gradient-to-r from-[#1b2838] via-[#66c0f4] to-[#2a475e]",
    modalBorderClass: "border-[#66c0f4]/30 shadow-[0_24px_64px_-16px_rgba(26,159,255,0.26)]",
    heroGlowBackground:
      "radial-gradient(560px circle at 88% 14%, rgba(102, 192, 244, 0.20), transparent 65%), radial-gradient(380px circle at 12% 90%, rgba(42, 71, 94, 0.28), transparent 68%)",
    posterBorderClass: "border-[#66c0f4]/35",
    watermarkColorClass: "text-[#66c0f4]",
    activeTabClass: "border-[#66c0f4]/75 bg-[#1b2838] text-[#e6f4ff]",
    telemetryBorderClass: "border-[#66c0f4]/20 border-l-2 border-l-[#66c0f4]/75",
    accentTextClass: "text-[#66c0f4]",
    closeButtonHoverClass: "hover:border-[#66c0f4]",
  },
  gog: {
    backgroundHex: "#7e22ce",
    textHex: "#ffffff",
    accentHex: "#c084fc",
    buttonClass:
      "border border-[#c084fc]/55 bg-[#7e22ce] text-white hover:bg-[#9333ea] active:bg-[#6b21a8] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#c084fc] focus-visible:ring-offset-2 focus-visible:ring-offset-[color:var(--surface-base)] disabled:opacity-50 disabled:pointer-events-none",
    badgeClass: "border-[#a855f7]/40 bg-[#7e22ce]/25 text-[#e9d5ff]",
    focusRingClass: "focus-visible:ring-[#c084fc]",
    topBarClass: "bg-gradient-to-r from-[#6b21a8] via-[#c084fc] to-[#7e22ce]",
    modalBorderClass: "border-[#c084fc]/30 shadow-[0_24px_64px_-16px_rgba(147,51,234,0.28)]",
    heroGlowBackground:
      "radial-gradient(560px circle at 88% 14%, rgba(168, 85, 247, 0.22), transparent 65%), radial-gradient(380px circle at 12% 90%, rgba(126, 34, 206, 0.24), transparent 68%)",
    posterBorderClass: "border-[#c084fc]/35",
    watermarkColorClass: "text-[#c084fc]",
    activeTabClass: "border-[#c084fc]/75 bg-[#7e22ce]/25 text-[#f3e8ff]",
    telemetryBorderClass: "border-[#c084fc]/20 border-l-2 border-l-[#c084fc]/75",
    accentTextClass: "text-[#d8b4fe]",
    closeButtonHoverClass: "hover:border-[#c084fc]",
  },
  epic: {
    backgroundHex: "#202020",
    textHex: "#ffffff",
    accentHex: "#e4e4e7",
    buttonClass:
      "border border-white/40 bg-[#202020] text-white hover:bg-[#2f2f2f] hover:border-white/65 active:bg-[#171717] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/80 focus-visible:ring-offset-2 focus-visible:ring-offset-[color:var(--surface-base)] disabled:opacity-50 disabled:pointer-events-none",
    badgeClass: "border-white/25 bg-[#202020]/90 text-zinc-100",
    focusRingClass: "focus-visible:ring-white/80",
    topBarClass: "bg-gradient-to-r from-zinc-600 via-white to-zinc-500",
    modalBorderClass: "border-white/25 shadow-[0_24px_64px_-16px_rgba(255,255,255,0.14)]",
    heroGlowBackground:
      "radial-gradient(560px circle at 88% 14%, rgba(255, 255, 255, 0.13), transparent 65%), radial-gradient(380px circle at 12% 90%, rgba(161, 161, 170, 0.12), transparent 68%)",
    posterBorderClass: "border-white/30",
    watermarkColorClass: "text-white",
    activeTabClass: "border-white/65 bg-white/10 text-white",
    telemetryBorderClass: "border-white/15 border-l-2 border-l-white/70",
    accentTextClass: "text-zinc-100",
    closeButtonHoverClass: "hover:border-white",
  },
  ea: {
    backgroundHex: "#ff4747",
    textHex: "#180404",
    accentHex: "#ff4747",
    buttonClass:
      "border border-[#ff8585]/60 bg-[#ff4747] text-[#180404] hover:bg-[#ff6666] active:bg-[#e63939] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#ff7070] focus-visible:ring-offset-2 focus-visible:ring-offset-[color:var(--surface-base)] disabled:opacity-50 disabled:pointer-events-none",
    badgeClass: "border-[#ff4747]/40 bg-[#ff4747]/15 text-[#ff9a9a]",
    focusRingClass: "focus-visible:ring-[#ff7070]",
    topBarClass: "bg-gradient-to-r from-[#b91c1c] via-[#ff4747] to-[#fb7185]",
    modalBorderClass: "border-[#ff4747]/30 shadow-[0_24px_64px_-16px_rgba(255,71,71,0.26)]",
    heroGlowBackground:
      "radial-gradient(560px circle at 88% 14%, rgba(255, 71, 71, 0.20), transparent 65%), radial-gradient(380px circle at 12% 90%, rgba(220, 38, 38, 0.20), transparent 68%)",
    posterBorderClass: "border-[#ff4747]/40",
    watermarkColorClass: "text-[#ff4747]",
    activeTabClass: "border-[#ff4747]/75 bg-[#ff4747]/15 text-[#ffd4d4]",
    telemetryBorderClass: "border-[#ff4747]/20 border-l-2 border-l-[#ff4747]/80",
    accentTextClass: "text-[#ff8a8a]",
    closeButtonHoverClass: "hover:border-[#ff4747]",
  },
  ubisoft: {
    backgroundHex: "#0066eb",
    textHex: "#ffffff",
    accentHex: "#60a5fa",
    buttonClass:
      "border border-[#60a5fa]/55 bg-[#0066eb] text-white hover:bg-[#0052cc] active:bg-[#0041a8] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#60a5fa] focus-visible:ring-offset-2 focus-visible:ring-offset-[color:var(--surface-base)] disabled:opacity-50 disabled:pointer-events-none",
    badgeClass: "border-[#0070ff]/40 bg-[#0070ff]/20 text-[#93c5fd]",
    focusRingClass: "focus-visible:ring-[#60a5fa]",
    topBarClass: "bg-gradient-to-r from-[#0041a8] via-[#0070ff] to-[#60a5fa]",
    modalBorderClass: "border-[#0070ff]/35 shadow-[0_24px_64px_-16px_rgba(0,112,255,0.28)]",
    heroGlowBackground:
      "radial-gradient(560px circle at 88% 14%, rgba(0, 112, 255, 0.22), transparent 65%), radial-gradient(380px circle at 12% 90%, rgba(96, 165, 250, 0.16), transparent 68%)",
    posterBorderClass: "border-[#60a5fa]/35",
    watermarkColorClass: "text-[#60a5fa]",
    activeTabClass: "border-[#60a5fa]/75 bg-[#0070ff]/20 text-[#dbeafe]",
    telemetryBorderClass: "border-[#0070ff]/20 border-l-2 border-l-[#3b82f6]/85",
    accentTextClass: "text-[#93c5fd]",
    closeButtonHoverClass: "hover:border-[#60a5fa]",
  },
  amazon: {
    backgroundHex: "#ff9900",
    textHex: "#160d00",
    accentHex: "#ff9900",
    buttonClass:
      "border border-[#ffd27d]/60 bg-[#ff9900] text-[#160d00] hover:bg-[#ffad33] active:bg-[#e08600] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#ffb84d] focus-visible:ring-offset-2 focus-visible:ring-offset-[color:var(--surface-base)] disabled:opacity-50 disabled:pointer-events-none",
    badgeClass: "border-[#ff9900]/40 bg-[#ff9900]/15 text-[#ffd180]",
    focusRingClass: "focus-visible:ring-[#ffb84d]",
    topBarClass: "bg-gradient-to-r from-[#b45309] via-[#ff9900] to-[#00a8e1]",
    modalBorderClass: "border-[#ff9900]/30 shadow-[0_24px_64px_-16px_rgba(255,153,0,0.24)]",
    heroGlowBackground:
      "radial-gradient(560px circle at 88% 14%, rgba(255, 153, 0, 0.20), transparent 65%), radial-gradient(380px circle at 12% 90%, rgba(0, 168, 225, 0.14), transparent 68%)",
    posterBorderClass: "border-[#ff9900]/40",
    watermarkColorClass: "text-[#ff9900]",
    activeTabClass: "border-[#ff9900]/75 bg-[#ff9900]/15 text-[#ffe3b3]",
    telemetryBorderClass: "border-[#ff9900]/20 border-l-2 border-l-[#ff9900]/80",
    accentTextClass: "text-[#ffc266]",
    closeButtonHoverClass: "hover:border-[#ff9900]",
  },
  xbox: {
    backgroundHex: "#107c10",
    textHex: "#ffffff",
    accentHex: "#4ade80",
    buttonClass:
      "border border-[#4ade80]/45 bg-[#107c10] text-white hover:bg-[#128712] active:bg-[#0b5a0b] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#4ade80] focus-visible:ring-offset-2 focus-visible:ring-offset-[color:var(--surface-base)] disabled:opacity-50 disabled:pointer-events-none",
    badgeClass: "border-[#22c55e]/35 bg-[#107c10]/25 text-[#bbf7d0]",
    focusRingClass: "focus-visible:ring-[#4ade80]",
    topBarClass: "bg-gradient-to-r from-[#0b5a0b] via-[#107c10] to-[#4ade80]",
    modalBorderClass: "border-[#22c55e]/30 shadow-[0_24px_64px_-16px_rgba(16,124,16,0.30)]",
    heroGlowBackground:
      "radial-gradient(560px circle at 88% 14%, rgba(16, 124, 16, 0.28), transparent 65%), radial-gradient(380px circle at 12% 90%, rgba(74, 222, 128, 0.14), transparent 68%)",
    posterBorderClass: "border-[#4ade80]/35",
    watermarkColorClass: "text-[#4ade80]",
    activeTabClass: "border-[#4ade80]/70 bg-[#107c10]/30 text-[#dcfce7]",
    telemetryBorderClass: "border-[#22c55e]/20 border-l-2 border-l-[#4ade80]/75",
    accentTextClass: "text-[#86efac]",
    closeButtonHoverClass: "hover:border-[#4ade80]",
  },
  playstation: {
    backgroundHex: "#003791",
    textHex: "#ffffff",
    accentHex: "#38bdf8",
    buttonClass:
      "border border-[#38bdf8]/45 bg-[#003791] text-white hover:bg-[#0070d1] active:bg-[#002b73] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#38bdf8] focus-visible:ring-offset-2 focus-visible:ring-offset-[color:var(--surface-base)] disabled:opacity-50 disabled:pointer-events-none",
    badgeClass: "border-[#0070d1]/40 bg-[#003791]/35 text-[#bae6fd]",
    focusRingClass: "focus-visible:ring-[#38bdf8]",
    topBarClass: "bg-gradient-to-r from-[#003791] via-[#0070d1] to-[#38bdf8]",
    modalBorderClass: "border-[#0070d1]/35 shadow-[0_24px_64px_-16px_rgba(0,112,209,0.32)]",
    heroGlowBackground:
      "radial-gradient(560px circle at 88% 14%, rgba(0, 112, 209, 0.26), transparent 65%), radial-gradient(380px circle at 12% 90%, rgba(0, 55, 145, 0.30), transparent 68%)",
    posterBorderClass: "border-[#38bdf8]/35",
    watermarkColorClass: "text-[#38bdf8]",
    activeTabClass: "border-[#38bdf8]/70 bg-[#003791]/45 text-[#e0f2fe]",
    telemetryBorderClass: "border-[#0070d1]/25 border-l-2 border-l-[#38bdf8]/80",
    accentTextClass: "text-[#7dd3fc]",
    closeButtonHoverClass: "hover:border-[#38bdf8]",
  },
  manual: {
    backgroundHex: "#f59e0b",
    textHex: "#181204",
    accentHex: "#fbbf24",
    buttonClass:
      "border border-[#fde68a]/60 bg-[#f59e0b] text-[#181204] hover:bg-[#fbbf24] active:bg-[#d97706] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[#fbbf24] focus-visible:ring-offset-2 focus-visible:ring-offset-[color:var(--surface-base)] disabled:opacity-50 disabled:pointer-events-none",
    badgeClass: "border-amber-400/40 bg-amber-500/15 text-amber-200",
    focusRingClass: "focus-visible:ring-[#fbbf24]",
    topBarClass: "bg-gradient-to-r from-amber-700 via-amber-400 to-amber-500",
    modalBorderClass: "border-amber-500/30 shadow-[0_24px_64px_-16px_rgba(245,158,11,0.24)]",
    heroGlowBackground:
      "radial-gradient(560px circle at 88% 14%, rgba(245, 158, 11, 0.18), transparent 65%), radial-gradient(380px circle at 12% 90%, rgba(217, 119, 6, 0.18), transparent 68%)",
    posterBorderClass: "border-amber-400/35",
    watermarkColorClass: "text-amber-400",
    activeTabClass: "border-amber-400/75 bg-amber-500/15 text-amber-100",
    telemetryBorderClass: "border-amber-500/20 border-l-2 border-l-amber-400/80",
    accentTextClass: "text-amber-300",
    closeButtonHoverClass: "hover:border-amber-400",
  },
};

export function getStoreButtonTheme(store: StoreKind): StoreButtonTheme {
  return STORE_THEME[store] ?? STORE_THEME.manual;
}
