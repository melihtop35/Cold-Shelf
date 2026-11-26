import { useEffect, useState } from "react";

export interface GamepadState {
  connectedCount: number;
  hasGamepad: boolean;
}

/**
 * Foundational Gamepad API + keyboard readiness hook for console-style navigation.
 * Phase 1 extends this with D-pad/face-button focus traversal across game cards.
 */
export function useGamepad(): GamepadState {
  const [connectedCount, setConnectedCount] = useState<number>(0);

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

    return () => {
      window.removeEventListener("gamepadconnected", syncCount);
      window.removeEventListener("gamepaddisconnected", syncCount);
    };
  }, []);

  return {
    connectedCount,
    hasGamepad: connectedCount > 0,
  };
}
