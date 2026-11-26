import { useEffect, useRef, useState } from "react";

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
 * without running idle 60fps loops or redundant React state churn.
 */
export function useInputMode(): InputMode {
  const [mode, setMode] = useState<InputMode>("mouse");
  const [gamepadConnected, setGamepadConnected] = useState<boolean>(hasConnectedGamepad);
  const modeRef = useRef<InputMode>(mode);
  modeRef.current = mode;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (KEYBOARD_NAV_KEYS.has(e.key) && modeRef.current !== "keyboard") {
        setMode("keyboard");
      }
    };
    const onPadConnected = () => {
      setGamepadConnected((prev) => (prev ? prev : true));
      if (modeRef.current !== "gamepad") {
        setMode("gamepad");
      }
    };
    const onPadDisconnected = () => {
      const next = hasConnectedGamepad();
      setGamepadConnected((prev) => (prev === next ? prev : next));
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
    const onPointer = () => {
      if (modeRef.current !== "mouse") {
        setMode("mouse");
      }
    };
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
      if (modeRef.current !== "gamepad") {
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
