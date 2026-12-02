import { useEffect, useRef, useState } from "react";

export interface GamepadState {
  connectedCount: number;
  hasGamepad: boolean;
}

export type GamepadAction =
  | "left"
  | "right"
  | "up"
  | "down"
  | "confirm"
  | "cancel"
  | "lb"
  | "rb"
  | "search";

function countConnectedGamepads(): number {
  if (typeof navigator === "undefined" || typeof navigator.getGamepads !== "function") {
    return 0;
  }
  return navigator
    .getGamepads()
    .filter((pad): pad is Gamepad => pad !== null && pad.connected).length;
}

/**
 * Console-grade Gamepad API + D-pad/shoulder/face-button polling hook.
 * Only runs a requestAnimationFrame loop while at least one gamepad is connected.
 */
export function useGamepad(onAction?: (action: GamepadAction) => void): GamepadState {
  const [connectedCount, setConnectedCount] = useState<number>(countConnectedGamepads);
  const actionRef = useRef(onAction);
  actionRef.current = onAction;

  useEffect(() => {
    if (typeof navigator === "undefined" || typeof navigator.getGamepads !== "function") {
      return;
    }

    const syncCount = () => {
      const next = countConnectedGamepads();
      setConnectedCount((prev) => (prev === next ? prev : next));
    };

    syncCount();
    window.addEventListener("gamepadconnected", syncCount);
    window.addEventListener("gamepaddisconnected", syncCount);

    return () => {
      window.removeEventListener("gamepadconnected", syncCount);
      window.removeEventListener("gamepaddisconnected", syncCount);
    };
  }, []);

  useEffect(() => {
    if (
      connectedCount <= 0 ||
      typeof navigator === "undefined" ||
      typeof navigator.getGamepads !== "function" ||
      typeof window.requestAnimationFrame !== "function"
    ) {
      return;
    }

    let rafId = 0;
    let lastTriggerAt = 0;
    let stopped = false;

    const poll = (ts: number) => {
      if (stopped || (typeof document !== "undefined" && document.visibilityState === "hidden")) {
        rafId = 0;
        return;
      }
      if (actionRef.current && ts - lastTriggerAt > 200) {
        const pads = navigator.getGamepads();
        const pad = pads.find((p): p is Gamepad => p !== null && p.connected);
        if (pad) {
          const axisX = pad.axes[0] ?? 0;
          const axisY = pad.axes[1] ?? 0;
          if (pad.buttons[4]?.pressed) {
            lastTriggerAt = ts;
            actionRef.current("lb");
          } else if (pad.buttons[5]?.pressed) {
            lastTriggerAt = ts;
            actionRef.current("rb");
          } else if (pad.buttons[3]?.pressed) {
            lastTriggerAt = ts;
            actionRef.current("search");
          } else if (pad.buttons[14]?.pressed || axisX < -0.6) {
            lastTriggerAt = ts;
            actionRef.current("left");
          } else if (pad.buttons[15]?.pressed || axisX > 0.6) {
            lastTriggerAt = ts;
            actionRef.current("right");
          } else if (pad.buttons[12]?.pressed || axisY < -0.6) {
            lastTriggerAt = ts;
            actionRef.current("up");
          } else if (pad.buttons[13]?.pressed || axisY > 0.6) {
            lastTriggerAt = ts;
            actionRef.current("down");
          } else if (pad.buttons[0]?.pressed) {
            lastTriggerAt = ts;
            actionRef.current("confirm");
          } else if (pad.buttons[1]?.pressed) {
            lastTriggerAt = ts;
            actionRef.current("cancel");
          }
        }
      }
      rafId = window.requestAnimationFrame(poll);
    };

    const startPolling = () => {
      if (stopped || rafId) return;
      if (typeof document !== "undefined" && document.visibilityState === "hidden") return;
      rafId = window.requestAnimationFrame(poll);
    };

    const onVisibilityChange = () => {
      if (typeof document === "undefined") return;
      if (document.visibilityState === "hidden") {
        if (rafId && typeof window.cancelAnimationFrame === "function") {
          window.cancelAnimationFrame(rafId);
          rafId = 0;
        }
      } else {
        startPolling();
      }
    };

    if (typeof document !== "undefined") {
      document.addEventListener("visibilitychange", onVisibilityChange);
    }
    startPolling();

    return () => {
      stopped = true;
      if (typeof document !== "undefined") {
        document.removeEventListener("visibilitychange", onVisibilityChange);
      }
      if (rafId && typeof window.cancelAnimationFrame === "function") {
        window.cancelAnimationFrame(rafId);
      }
    };
  }, [connectedCount]);

  return {
    connectedCount,
    hasGamepad: connectedCount > 0,
  };
}
