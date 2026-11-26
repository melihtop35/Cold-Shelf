import { useEffect, useState } from "react";

export type InputMode = "mouse" | "keyboard" | "gamepad";

/**
 * Automatically tracks whether the user is navigating with Mouse, Keyboard, or Gamepad
 * so the single unified Console UI switches focus affordances and bottom HUD glyphs dynamically.
 */
export function useInputMode(): InputMode {
  const [mode, setMode] = useState<InputMode>("mouse");

  useEffect(() => {
    const onPointer = () => setMode("mouse");
    const onKey = (e: KeyboardEvent) => {
      if (
        [
          "ArrowLeft",
          "ArrowRight",
          "ArrowUp",
          "ArrowDown",
          "Tab",
          "Enter",
          "Escape",
          "q",
          "e",
          "/",
        ].includes(e.key)
      ) {
        setMode("keyboard");
      }
    };
    const onPadConnected = () => setMode("gamepad");

    window.addEventListener("pointerdown", onPointer);
    window.addEventListener("pointermove", onPointer, { passive: true });
    window.addEventListener("keydown", onKey);
    window.addEventListener("gamepadconnected", onPadConnected);

    let rafId = 0;
    const pollGamepadActivity = () => {
      if (typeof navigator !== "undefined" && typeof navigator.getGamepads === "function") {
        const pads = navigator.getGamepads();
        const activePress = pads.some(
          (pad) =>
            pad?.connected &&
            (pad.buttons.some((b) => b.pressed) ||
              pad.axes.some((ax) => Math.abs(ax) > 0.45)),
        );
        if (activePress) {
          setMode("gamepad");
        }
      }
      if (typeof window.requestAnimationFrame === "function") {
        rafId = window.requestAnimationFrame(pollGamepadActivity);
      }
    };

    if (typeof window.requestAnimationFrame === "function") {
      rafId = window.requestAnimationFrame(pollGamepadActivity);
    }

    return () => {
      window.removeEventListener("pointerdown", onPointer);
      window.removeEventListener("pointermove", onPointer);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("gamepadconnected", onPadConnected);
      if (rafId && typeof window.cancelAnimationFrame === "function") {
        window.cancelAnimationFrame(rafId);
      }
    };
  }, []);

  return mode;
}
