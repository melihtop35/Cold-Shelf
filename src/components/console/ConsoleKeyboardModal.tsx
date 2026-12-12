import { Check, Delete, RotateCcw, Search, Space, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useFocusTrap } from "../../hooks/useFocusTrap";
import { useGamepad } from "../../hooks/useGamepad";
import { useScrollLock } from "../../hooks/useScrollLock";
import type { ControllerGlyphStyle } from "../../types/ipc";
import type { ControllerFamily } from "../../utils/gamepadEngine";
import { triggerFeedback } from "../../utils/haptics";
import { GamepadGlyph } from "./GamepadGlyph";

interface ConsoleKeyboardModalProps {
  open: boolean;
  value: string;
  matchCount?: number;
  title?: string;
  placeholder?: string;
  showFilterChips?: boolean;
  glyphStyle: ControllerGlyphStyle;
  controllerFamily: ControllerFamily;
  onChange: (next: string) => void;
  onClose: () => void;
}

interface KeyboardKeyDef {
  id: string;
  label: string;
  kind: "char" | "chip" | "space" | "bksp" | "clear" | "lang" | "done";
  value?: string;
}

const FILTER_CHIPS: KeyboardKeyDef[] = [
  { id: "chip-year", label: "#year:", kind: "chip", value: "#year:" },
  { id: "chip-tag", label: "#tag:", kind: "chip", value: "#tag:" },
  { id: "chip-store", label: "#store:", kind: "chip", value: "#store:" },
  { id: "chip-dev", label: "#dev:", kind: "chip", value: "#dev:" },
];

function makeCharRow(chars: string[]): KeyboardKeyDef[] {
  return chars.map((ch) => ({
    id: `char-${ch}`,
    label: ch,
    kind: "char",
    value: ch.toLowerCase(),
  }));
}

export function ConsoleKeyboardModal({
  open,
  value,
  matchCount,
  title,
  placeholder,
  showFilterChips = true,
  glyphStyle,
  controllerFamily,
  onChange,
  onClose,
}: ConsoleKeyboardModalProps) {
  const { t, i18n } = useTranslation();
  const dialogRef = useRef<HTMLDivElement | null>(null);
  useScrollLock(open);
  useFocusTrap(dialogRef, open);

  const [turkishLayout, setTurkishLayout] = useState(() => i18n.language === "tr");
  const [cursor, setCursor] = useState<{ row: number; col: number }>({ row: showFilterChips ? 2 : 1, col: 0 });

  useEffect(() => {
    if (open) {
      setTurkishLayout(i18n.language === "tr");
      setCursor({ row: showFilterChips ? 2 : 1, col: 0 });
    }
  }, [open, i18n.language, showFilterChips]);

  const rows = useMemo<KeyboardKeyDef[][]>(() => {
    const row1 = makeCharRow(["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"]);
    const row2 = makeCharRow(
      turkishLayout
        ? ["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P", "Ğ", "Ü"]
        : ["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
    );
    const row3 = makeCharRow(
      turkishLayout
        ? ["A", "S", "D", "F", "G", "H", "J", "K", "L", "Ş", "İ"]
        : ["A", "S", "D", "F", "G", "H", "J", "K", "L"],
    );
    const row4 = makeCharRow(
      turkishLayout
        ? ["Z", "X", "C", "V", "B", "N", "M", "Ö", "Ç", "-", ":", ",", ".", "!", "?"]
        : ["Z", "X", "C", "V", "B", "N", "M", "-", ":", ",", ".", "!", "?"],
    );
    const row5: KeyboardKeyDef[] = [
      { id: "act-lang", label: turkishLayout ? "TR → EN" : "EN → TR", kind: "lang" },
      { id: "act-space", label: t("console.keyboard.space"), kind: "space" },
      { id: "act-bksp", label: t("console.keyboard.backspace"), kind: "bksp" },
      { id: "act-clear", label: t("console.keyboard.clear"), kind: "clear" },
      { id: "act-done", label: t("console.keyboard.done"), kind: "done" },
    ];
    return [...(showFilterChips ? [FILTER_CHIPS] : []), row1, row2, row3, row4, row5];
  }, [turkishLayout, t, showFilterChips]);

  const activateKey = useCallback(
    (keyDef: KeyboardKeyDef) => {
      switch (keyDef.kind) {
        case "char":
          onChange(`${value}${keyDef.value ?? ""}`);
          triggerFeedback("focus_tick");
          break;
        case "chip": {
          const token = keyDef.value ?? "";
          const prefix = value.length > 0 && !value.endsWith(" ") ? " " : "";
          onChange(`${value}${prefix}${token}`);
          triggerFeedback("confirm");
          break;
        }
        case "space":
          onChange(`${value} `);
          triggerFeedback("focus_tick");
          break;
        case "bksp":
          onChange(value.slice(0, -1));
          triggerFeedback("cancel");
          break;
        case "clear":
          onChange("");
          triggerFeedback("cancel");
          break;
        case "lang":
          setTurkishLayout((prev) => !prev);
          triggerFeedback("view_switch");
          break;
        case "done":
          triggerFeedback("confirm");
          onClose();
          break;
      }
    },
    [onChange, onClose, value],
  );

  // Allow direct physical keyboard typing seamlessly while the on-screen keyboard is open
  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" || e.key === "Enter") {
        e.preventDefault();
        triggerFeedback("confirm");
        onClose();
        return;
      }
      if (e.key === "Backspace") {
        e.preventDefault();
        onChange(value.slice(0, -1));
        return;
      }
      if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        onChange(`${value}${e.key}`);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onChange, onClose, value]);

  useGamepad(
    (action) => {
      if (action === "cancel" || action === "menu") {
        triggerFeedback("cancel");
        onClose();
        return true;
      }
      if (action === "secondary") {
        onChange(value.slice(0, -1));
        triggerFeedback("cancel");
        return true;
      }
      if (action === "search") {
        onChange(`${value} `);
        triggerFeedback("focus_tick");
        return true;
      }
      if (action === "confirm") {
        const curRow = rows[cursor.row] ?? rows[2];
        const keyDef = curRow[Math.min(cursor.col, curRow.length - 1)];
        if (keyDef) activateKey(keyDef);
        return true;
      }
      if (action === "left" || action === "right") {
        setCursor((prev) => {
          const curRow = rows[prev.row] ?? rows[2];
          const delta = action === "right" ? 1 : -1;
          const nextCol = (prev.col + delta + curRow.length) % curRow.length;
          return { row: prev.row, col: nextCol };
        });
        triggerFeedback("focus_tick");
        return true;
      }
      if (action === "up" || action === "down") {
        const delta = action === "down" ? 1 : -1;
        const nextRowIdx = cursor.row + delta;
        if (nextRowIdx < 0 || nextRowIdx >= rows.length) {
          triggerFeedback("boundary_bump");
          return true;
        }
        const curLen = rows[cursor.row].length;
        const nextLen = rows[nextRowIdx].length;
        const ratio = curLen > 1 ? cursor.col / (curLen - 1) : 0;
        const nextCol = Math.min(nextLen - 1, Math.round(ratio * (nextLen - 1)));
        setCursor({ row: nextRowIdx, col: nextCol });
        triggerFeedback("focus_tick");
        return true;
      }
      return true;
    },
    { priority: 96, enabled: open },
  );

  if (!open) return null;

  return (
    <div
      ref={dialogRef}
      role="dialog"
      aria-modal="true"
      aria-label={title ?? t("console.keyboard.title")}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/82 p-3 backdrop-blur-sm sm:p-4"
    >
      <div className="console-chamfer max-h-[calc(100dvh-1.5rem)] w-full max-w-3xl overflow-y-auto border border-amber-500/40 bg-[#0B0D13] p-4 shadow-2xl sm:p-6">
        <div className="flex items-center justify-between gap-4 border-b border-white/[0.08] pb-4">
          <div className="flex items-center gap-2.5">
            <Search className="h-4 w-4 text-amber-400" aria-hidden="true" />
            <h2 className="text-base font-black uppercase tracking-wider text-white">
              {title ?? t("console.keyboard.title")}
            </h2>
          </div>
          <div className="flex items-center gap-3">
            {matchCount !== undefined && <span className="rounded-xs border border-amber-500/40 bg-amber-500/15 px-2.5 py-1 font-mono text-xs font-bold text-amber-300">
              {t("console.keyboard.matches", { count: matchCount })}
            </span>}
            <button
              type="button"
              onClick={onClose}
              aria-label={t("drawer.close")}
              className="rounded-sm border border-white/15 bg-[#151822] p-1.5 text-zinc-300 hover:border-amber-400 hover:text-white"
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </button>
          </div>
        </div>

        {/* Live Search Preview Box */}
        <div className="mt-4 flex items-center justify-between gap-3 rounded-md border border-white/15 bg-[color:var(--console-bg)] px-4 py-3">
          <p
            data-testid="console-keyboard-value"
            className="min-h-[1.5rem] flex-1 truncate font-mono text-lg font-bold text-white"
          >
            {value ? (
              <>
                <span>{value}</span>
                <span className="ml-0.5 inline-block h-5 w-0.5 animate-pulse bg-amber-400 align-middle" />
              </>
            ) : (
              <span className="text-sm font-normal text-zinc-500">
                {placeholder ??
                  (showFilterChips
                    ? t("console.keyboard.placeholder")
                    : t("console.keyboard.textPlaceholder"))}
              </span>
            )}
          </p>
          {value && (
            <button
              type="button"
              onClick={() => onChange("")}
              className="rounded-xs border border-white/15 bg-[#151822] px-2.5 py-1 font-mono text-xs text-zinc-300 hover:text-white"
            >
              {t("console.keyboard.clear")}
            </button>
          )}
        </div>

        {/* Key Matrix */}
        <div className="mt-5 space-y-2">
          {rows.map((rowKeys, rowIdx) => (
            <div key={rowIdx} className="flex flex-wrap justify-center gap-1.5">
              {rowKeys.map((keyDef, colIdx) => {
                const selected = cursor.row === rowIdx && cursor.col === colIdx;
                const isDone = keyDef.kind === "done";
                const isAction = keyDef.kind !== "char" && keyDef.kind !== "chip";
                return (
                  <button
                    key={keyDef.id}
                    type="button"
                    data-kb-row={rowIdx}
                    data-kb-col={colIdx}
                    onMouseEnter={() => setCursor({ row: rowIdx, col: colIdx })}
                    onClick={() => {
                      setCursor({ row: rowIdx, col: colIdx });
                      activateKey(keyDef);
                    }}
                    className={`inline-flex h-10 items-center justify-center gap-1.5 rounded-sm font-mono text-xs font-bold transition-transform ${
                      keyDef.kind === "space"
                        ? "min-w-36 px-4"
                        : isAction || keyDef.kind === "chip"
                          ? "px-3.5"
                          : "min-w-10 px-2.5 text-sm"
                    } ${
                      selected
                        ? isDone
                          ? "scale-105 bg-emerald-400 text-zinc-950 ring-2 ring-emerald-200"
                          : "scale-105 bg-amber-400 text-zinc-950 ring-2 ring-amber-200"
                        : isDone
                          ? "border border-emerald-500/45 bg-emerald-500/20 text-emerald-200 hover:bg-emerald-500/35"
                          : keyDef.kind === "chip"
                            ? "border border-amber-500/35 bg-amber-500/12 text-amber-300 hover:bg-amber-500/25"
                            : "border border-white/12 bg-[#141720] text-zinc-100 hover:border-white/30"
                    }`}
                  >
                    {keyDef.kind === "space" && <Space className="h-3.5 w-3.5" aria-hidden="true" />}
                    {keyDef.kind === "bksp" && <Delete className="h-3.5 w-3.5" aria-hidden="true" />}
                    {keyDef.kind === "clear" && <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />}
                    {keyDef.kind === "done" && <Check className="h-3.5 w-3.5" aria-hidden="true" />}
                    <span>{keyDef.label}</span>
                  </button>
                );
              })}
            </div>
          ))}
        </div>

        {/* Bottom Shortcut Prompt Strip */}
        <div className="mt-5 flex flex-wrap items-center justify-center gap-5 border-t border-white/[0.08] pt-3.5 text-xs text-zinc-300">
          <span className="inline-flex items-center gap-1.5">
            <GamepadGlyph button="confirm" glyphStyle={glyphStyle} detectedFamily={controllerFamily} size={16} />
            <span>{t("console.keyboard.hints.type")}</span>
          </span>
          <span className="inline-flex items-center gap-1.5">
            <GamepadGlyph button="secondary" glyphStyle={glyphStyle} detectedFamily={controllerFamily} size={16} />
            <span>{t("console.keyboard.hints.backspace")}</span>
          </span>
          <span className="inline-flex items-center gap-1.5">
            <GamepadGlyph button="search" glyphStyle={glyphStyle} detectedFamily={controllerFamily} size={16} />
            <span>{t("console.keyboard.hints.space")}</span>
          </span>
          <span className="inline-flex items-center gap-1.5">
            <GamepadGlyph button="cancel" glyphStyle={glyphStyle} detectedFamily={controllerFamily} size={16} />
            <span>{t("console.keyboard.hints.close")}</span>
          </span>
        </div>
      </div>
    </div>
  );
}
