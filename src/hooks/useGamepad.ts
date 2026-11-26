import { useEffect, useRef, useState } from "react";

export interface GamepadState {
  connectedCount: number;
  hasGamepad: boolean;
}

export type GamepadAction = "left" | "right" | "confirm" | "cancel";

/**
 * Console-grade Gamepad API + D-pad/face-button polling hook.
 */
export function useGamepad(onAction?: (action: GamepadAction) => void): GamepadState {
  const [connectedCount, setConnectedCount] = useState<number>(0);
  const actionRef = useRef(onAction);
  actionRef.current = onAction;

  useEffect(() => {
    if (typeof navigator === "undefined" || typeof navigator.getGamepads !== "function") {
      return;
    }

    const syncCount = () => {
      const pads = navigator.getGamepads();
      const active = pads.filter((pad): pad is Gamepad => pad !== null && pad.connected).length;
      setConnectedCount(active);
    };

    syncCount();
    window.addEventListener("gamepadconnected", syncCount);
    window.addEventListener("gamepaddisconnected", syncCount);

    let rafId = 0;
    let lastTriggerAt = 0;

    const poll = (ts: number) => {
      if (actionRef.current && ts - lastTriggerAt > 210) {
        const pads = navigator.getGamepads();
        const pad = pads.find((p): p is Gamepad => p !== null && p.connected);
        if (pad) {
          const axisX = pad.axes[0] ?? 0;
          if (pad.buttons[14]?.pressed || axisX < -0.6) {
            lastTriggerAt = ts;
            actionRef.current("left");
          } else if (pad.buttons[15]?.pressed || axisX > 0.6) {
            lastTriggerAt = ts;
            actionRef.current("right");
          } else if (pad.buttons[0]?.pressed) {
            lastTriggerAt = ts;
            actionRef.current("confirm");
          } else if (pad.buttons[1]?.pressed) {
            lastTriggerAt = ts;
            actionRef.current("cancel");
          }
        }
      }
      if (typeof window.requestAnimationFrame === "function") {
        rafId = window.requestAnimationFrame(poll);
      }
    };

    if (typeof window.requestAnimationFrame === "function") {
      rafId = window.requestAnimationFrame(poll);
    }

    return () => {
      window.removeEventListener("gamepadconnected", syncCount);
      window.removeEventListener("gamepaddisconnected", syncCount);
      if (rafId && typeof window.cancelAnimationFrame === "function") {
        window.cancelAnimationFrame(rafId);
      }
    };
  }, []);

  return {
    connectedCount,
    hasGamepad: connectedCount > 0,
  };
}
