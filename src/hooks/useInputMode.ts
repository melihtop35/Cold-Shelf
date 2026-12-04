import { useEffect, useRef, useState } from "react";
import { gamepadEngine } from "../utils/gamepadEngine";

export type InputMode = "desktop" | "gamepad";

const POINTER_MOVE_THRESHOLD_PX = 10;

/**
 * Unifies keyboard & mouse into `"desktop"` mode and automatically switches to
 * `"gamepad"` whenever a controller connects or emits input (XInput or Web Gamepad API).
 * Ignores tiny synthetic pointer jitter so `scrollIntoView` never kicks the user out of gamepad mode.
 */
export function useInputMode(): InputMode {
  const [mode, setMode] = useState<InputMode>(() =>
    gamepadEngine.getState().hasGamepad ? "gamepad" : "desktop",
  );
  const modeRef = useRef<InputMode>(mode);
  modeRef.current = mode;

  useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.dataset.inputMode = mode;
    }
  }, [mode]);

  useEffect(() => {
    let lastHadGamepad: boolean | null = null;
    const unsubState = gamepadEngine.subscribeState((st) => {
      if (st.hasGamepad && lastHadGamepad !== true && modeRef.current !== "gamepad") {
        setMode("gamepad");
      } else if (!st.hasGamepad && lastHadGamepad === true && modeRef.current === "gamepad") {
        setMode("desktop");
      }
      lastHadGamepad = st.hasGamepad;
    });

    const unsubActivity = gamepadEngine.subscribeActivity(() => {
      if (modeRef.current !== "gamepad") {
        setMode("gamepad");
      }
    });

    return () => {
      unsubState();
      unsubActivity();
    };
  }, []);

  useEffect(() => {
    if (mode !== "gamepad") return;
    let lastPointerX: number | null = null;
    let lastPointerY: number | null = null;

    const returnToDesktop = () => {
      if (modeRef.current !== "desktop") {
        setMode("desktop");
      }
    };

    const onPointerMove = (e: PointerEvent) => {
      if (lastPointerX === null || lastPointerY === null) {
        lastPointerX = e.clientX;
        lastPointerY = e.clientY;
        return;
      }
      const dx = Math.abs(e.clientX - lastPointerX);
      const dy = Math.abs(e.clientY - lastPointerY);
      if (dx > POINTER_MOVE_THRESHOLD_PX || dy > POINTER_MOVE_THRESHOLD_PX) {
        returnToDesktop();
      }
    };

    window.addEventListener("keydown", returnToDesktop);
    window.addEventListener("pointerdown", returnToDesktop, { passive: true });
    window.addEventListener("pointermove", onPointerMove, { passive: true });
    return () => {
      window.removeEventListener("keydown", returnToDesktop);
      window.removeEventListener("pointerdown", returnToDesktop);
      window.removeEventListener("pointermove", onPointerMove);
    };
  }, [mode]);

  return mode;
}
