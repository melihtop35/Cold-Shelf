import { useEffect, useRef, useState } from "react";
import {
  gamepadEngine,
  type GamepadAction,
  type GamepadActionHandler,
  type GamepadState,
} from "../utils/gamepadEngine";

export type { GamepadAction, GamepadActionHandler, GamepadState };

export interface UseGamepadOptions {
  priority?: number;
  enabled?: boolean;
}

/**
 * Console-grade layered Gamepad hook backed by the unified GamepadEngine
 * (Windows native XInput + Web Gamepad API).
 * Higher-priority handlers that return `true` intercept actions before lower layers.
 */
export function useGamepad(
  onAction?: GamepadActionHandler,
  options?: UseGamepadOptions,
): GamepadState {
  const priority = options?.priority ?? 0;
  const enabled = options?.enabled ?? true;
  const [state, setState] = useState<GamepadState>(() => gamepadEngine.getState());
  const actionRef = useRef(onAction);
  actionRef.current = onAction;

  useEffect(() => {
    return gamepadEngine.subscribeState(setState);
  }, []);

  useEffect(() => {
    if (!enabled || !actionRef.current) return;
    return gamepadEngine.subscribeAction((action) => {
      return actionRef.current?.(action);
    }, priority);
  }, [enabled, priority]);

  return state;
}
