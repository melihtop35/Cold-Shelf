import { memo } from "react";
import type { ControllerGlyphStyle } from "../../types/ipc";
import type { ControllerFamily } from "../../utils/gamepadEngine";

export type GlyphButton =
  | "confirm"
  | "cancel"
  | "secondary"
  | "search"
  | "lb"
  | "rb"
  | "lt"
  | "rt"
  | "lb_rb"
  | "lt_rt"
  | "lstick"
  | "rstick"
  | "menu"
  | "view"
  | "dpad"
  | "dpad_lr"
  | "dpad_up"
  | "dpad_down";

interface GamepadGlyphProps {
  button: GlyphButton;
  glyphStyle?: ControllerGlyphStyle;
  detectedFamily?: ControllerFamily;
  size?: number;
  className?: string;
}

export function resolveGlyphFamily(
  glyphStyle: ControllerGlyphStyle = "auto",
  detectedFamily: ControllerFamily = "xbox",
): "playstation" | "xbox" {
  if (glyphStyle === "playstation") return "playstation";
  if (glyphStyle === "xbox") return "xbox";
  return detectedFamily === "playstation" ? "playstation" : "xbox";
}

export const GamepadGlyph = memo(function GamepadGlyph({
  button,
  glyphStyle = "auto",
  detectedFamily = "xbox",
  size = 20,
  className = "",
}: GamepadGlyphProps) {
  const family = resolveGlyphFamily(glyphStyle, detectedFamily);

  if (button === "dpad" || button === "dpad_lr" || button === "dpad_up" || button === "dpad_down") {
    const upFill = button === "dpad_up" ? "#F59E0B" : "#161922";
    const downFill = button === "dpad_down" ? "#F59E0B" : "#161922";
    const lrFill = button === "dpad_lr" ? "#F59E0B" : "#161922";
    return (
      <svg
        width={size}
        height={size}
        viewBox="0 0 24 24"
        fill="none"
        aria-hidden="true"
        className={`shrink-0 ${className}`}
      >
        <path
          d="M9.5 3.5H14.5V9.5H20.5V14.5H14.5V20.5H9.5V14.5H3.5V9.5H9.5V3.5Z"
          fill="#161922"
          stroke="#9CA3AF"
          strokeWidth="1.5"
          strokeLinejoin="round"
        />
        {button === "dpad_up" && (
          <path d="M10.2 4.3H13.8V9.2H10.2V4.3Z" fill={upFill} />
        )}
        {button === "dpad_down" && (
          <path d="M10.2 14.8H13.8V19.7H10.2V14.8Z" fill={downFill} />
        )}
        {button === "dpad_lr" && (
          <>
            <path d="M4.3 10.2H9.2V13.8H4.3V10.2Z" fill={lrFill} />
            <path d="M14.8 10.2H19.7V13.8H14.8V10.2Z" fill={lrFill} />
          </>
        )}
        <circle cx="12" cy="12" r="1.5" fill="#F59E0B" />
      </svg>
    );
  }

  if (button === "lstick" || button === "rstick") {
    const isLeft = button === "lstick";
    const label = family === "playstation" ? (isLeft ? "L3" : "R3") : isLeft ? "LS" : "RS";
    return (
      <svg
        width={size}
        height={size}
        viewBox="0 0 24 24"
        fill="none"
        aria-hidden="true"
        className={`shrink-0 ${className}`}
      >
        <circle cx="12" cy="12" r="10" fill="#13161E" stroke="#9CA3AF" strokeOpacity="0.65" strokeWidth="1.5" />
        <circle cx="12" cy="12" r="7" fill="#1B1F2B" stroke="#F59E0B" strokeOpacity="0.55" strokeWidth="1.1" />
        <text
          x="12"
          y="15"
          textAnchor="middle"
          fill="#E5E7EB"
          fontSize="8.5"
          fontWeight="800"
          fontFamily="ui-monospace, SFMono-Regular, Menlo, monospace"
        >
          {label}
        </text>
      </svg>
    );
  }

  if (button === "lb_rb" || button === "lt_rt") {
    const label =
      family === "playstation"
        ? button === "lb_rb"
          ? "L1/R1"
          : "L2/R2"
        : button === "lb_rb"
          ? "LB/RB"
          : "LT/RT";
    const isTrigger = button === "lt_rt";
    return (
      <span
        aria-hidden="true"
        className={`inline-flex h-5 items-center justify-center border border-zinc-400/40 bg-[#181B23] px-1.5 font-mono text-[10px] font-bold tracking-wider text-zinc-100 ${
          isTrigger ? "rounded-b-md rounded-t-xs" : "rounded-t-md rounded-b-xs"
        } ${className}`}
      >
        {label}
      </span>
    );
  }

  if (button === "lb" || button === "rb" || button === "lt" || button === "rt") {
    const labelMap: Record<"playstation" | "xbox", Record<"lb" | "rb" | "lt" | "rt", string>> = {
      playstation: { lb: "L1", rb: "R1", lt: "L2", rt: "R2" },
      xbox: { lb: "LB", rb: "RB", lt: "LT", rt: "RT" },
    };
    const isTrigger = button === "lt" || button === "rt";
    return (
      <span
        aria-hidden="true"
        className={`inline-flex h-5 min-w-7 items-center justify-center border border-zinc-400/40 bg-[#181B23] px-1.5 font-mono text-[10px] font-bold tracking-wider text-zinc-100 ${
          isTrigger ? "rounded-b-md rounded-t-xs" : "rounded-t-md rounded-b-xs"
        } ${className}`}
      >
        {labelMap[family][button]}
      </span>
    );
  }

  if (button === "menu" || button === "view") {
    const label =
      family === "playstation"
        ? button === "menu"
          ? "OPT"
          : "SHARE"
        : button === "menu"
          ? "MENU"
          : "VIEW";
    return (
      <span
        aria-hidden="true"
        className={`inline-flex h-5 items-center justify-center rounded-full border border-zinc-400/40 bg-[#181B23] px-2 font-mono text-[9px] font-bold tracking-widest text-zinc-200 ${className}`}
      >
        {label}
      </span>
    );
  }

  if (family === "playstation") {
    const psColor: Record<"confirm" | "cancel" | "secondary" | "search", string> = {
      confirm: "#7DD3FC",
      cancel: "#FB7185",
      secondary: "#F472B6",
      search: "#34D399",
    };
    const stroke = psColor[button];
    return (
      <svg
        width={size}
        height={size}
        viewBox="0 0 24 24"
        fill="none"
        aria-hidden="true"
        className={`shrink-0 ${className}`}
      >
        <circle cx="12" cy="12" r="10" fill="#13161E" stroke={stroke} strokeOpacity="0.7" strokeWidth="1.5" />
        {button === "confirm" && (
          <path d="M8.5 8.5L15.5 15.5M15.5 8.5L8.5 15.5" stroke={stroke} strokeWidth="2" strokeLinecap="round" />
        )}
        {button === "cancel" && (
          <circle cx="12" cy="12" r="4.3" stroke={stroke} strokeWidth="2" />
        )}
        {button === "secondary" && (
          <rect x="8" y="8" width="8" height="8" rx="1" stroke={stroke} strokeWidth="2" />
        )}
        {button === "search" && (
          <path d="M12 7.5L16.5 15.5H7.5L12 7.5Z" stroke={stroke} strokeWidth="2" strokeLinejoin="round" />
        )}
      </svg>
    );
  }

  const xboxSpec: Record<"confirm" | "cancel" | "secondary" | "search", { letter: string; color: string }> = {
    confirm: { letter: "A", color: "#34D399" },
    cancel: { letter: "B", color: "#FB7185" },
    secondary: { letter: "X", color: "#60A5FA" },
    search: { letter: "Y", color: "#FBBF24" },
  };
  const { letter, color } = xboxSpec[button];
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      aria-hidden="true"
      className={`shrink-0 ${className}`}
    >
      <circle cx="12" cy="12" r="10" fill="#13161E" stroke={color} strokeOpacity="0.75" strokeWidth="1.5" />
      <text
        x="12"
        y="15.8"
        textAnchor="middle"
        fill={color}
        fontSize="11.5"
        fontWeight="800"
        fontFamily="ui-monospace, SFMono-Regular, Menlo, monospace"
      >
        {letter}
      </text>
    </svg>
  );
});
