import { useEffect, useState } from "react";

export type InputMode = "mouse" | "keyboard" | "gamepad";

const KEYBOARD_NAV_KEYS = new Set([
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
]);

function hasConnectedGamepad(): boolean {
  if (typeof navigator === "undefined" || typeof navigator.getGamepads !== "function") {
    return false;
  }
  return navigator.getGamepads().some((pad) => Boolean(pad?.connected));
}

/**
 * Automatically tracks whether the user is navigating with Mouse, Keyboard, or Gamepad
 * without running idle 60fps loops or pointermove handlers when not needed.
 */
export function useInputMode(): InputMode {
  const [mode, setMode] = useState<InputMode>("mouse");
  const [gamepadConnected, setGamepadConnected] = useState<boolean>(hasConnectedGamepad);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (KEYBOARD_NAV_KEYS.has(e.key)) {
        setMode("keyboard");
      }
    };
    const onPadConnected = () => {
      setGamepadConnected(true);
      setMode("gamepad");
    };
    const onPadDisconnected = () => {
      setGamepadConnected(hasConnectedGamepad());
    };

    window.addEventListener("keydown", onKey);
    window.addEventListener("gamepadconnected", onPadConnected);
    window.addEventListener("gamepaddisconnected", onPadDisconnected);

    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("gamepadconnected", onPadConnected);
      window.removeEventListener("gamepaddisconnected", onPadDisconnected);
    };
  }, []);

  useEffect(() => {
    if (mode === "mouse") return;
    const onPointer = () => setMode("mouse");
    window.addEventListener("pointerdown", onPointer, { passive: true });
    window.addEventListener("pointermove", onPointer, { passive: true });
    return () => {
      window.removeEventListener("pointerdown", onPointer);
      window.removeEventListener("pointermove", onPointer);
    };
  }, [mode]);

  useEffect(() => {
    if (
      !gamepadConnected ||
      typeof navigator === "undefined" ||
      typeof navigator.getGamepads !== "function" ||
      typeof window.requestAnimationFrame !== "function"
    ) {
      return;
    }

    let rafId = 0;
    const pollGamepadActivity = () => {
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
      rafId = window.requestAnimationFrame(pollGamepadActivity);
    };

    rafId = window.requestAnimationFrame(pollGamepadActivity);

    return () => {
      if (rafId && typeof window.cancelAnimationFrame === "function") {
        window.cancelAnimationFrame(rafId);
      }
    };
  }, [gamepadConnected]);

  return mode;
}
