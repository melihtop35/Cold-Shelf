import { useEffect, useRef, useState } from "react";

export type InputMode = "desktop" | "gamepad";

function hasConnectedGamepad(): boolean {
  if (typeof navigator === "undefined" || typeof navigator.getGamepads !== "function") {
    return false;
  }
  return navigator.getGamepads().some((pad) => Boolean(pad?.connected));
}

/**
 * Unifies keyboard & mouse into a single seamless `"desktop"` mode so hovering,
 * clicking, and keyboard shortcuts never compete or require double-presses,
 * switching to `"gamepad"` only while a controller actively receives input.
 */
export function useInputMode(): InputMode {
  const [mode, setMode] = useState<InputMode>("desktop");
  const [gamepadConnected, setGamepadConnected] = useState<boolean>(hasConnectedGamepad);
  const modeRef = useRef<InputMode>(mode);
  modeRef.current = mode;

  useEffect(() => {
    const onPadConnected = () => {
      setGamepadConnected((prev) => (prev ? prev : true));
      if (modeRef.current !== "gamepad") {
        setMode("gamepad");
      }
    };
    const onPadDisconnected = () => {
      const next = hasConnectedGamepad();
      setGamepadConnected((prev) => (prev === next ? prev : next));
      if (!next && modeRef.current === "gamepad") {
        setMode("desktop");
      }
    };

    window.addEventListener("gamepadconnected", onPadConnected);
    window.addEventListener("gamepaddisconnected", onPadDisconnected);

    return () => {
      window.removeEventListener("gamepadconnected", onPadConnected);
      window.removeEventListener("gamepaddisconnected", onPadDisconnected);
    };
  }, []);

  useEffect(() => {
    if (mode !== "gamepad") return;
    const returnToDesktop = () => {
      if (modeRef.current !== "desktop") {
        setMode("desktop");
      }
    };
    window.addEventListener("keydown", returnToDesktop);
    window.addEventListener("pointerdown", returnToDesktop, { passive: true });
    window.addEventListener("pointermove", returnToDesktop, { passive: true });
    return () => {
      window.removeEventListener("keydown", returnToDesktop);
      window.removeEventListener("pointerdown", returnToDesktop);
      window.removeEventListener("pointermove", returnToDesktop);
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
