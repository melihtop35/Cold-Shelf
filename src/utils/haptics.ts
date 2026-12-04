import { isTauriRuntime, triggerGamepadRumble, type HapticIntensity } from "../types/ipc";
import { gamepadEngine } from "./gamepadEngine";
import { playUiSound, type UiSoundCue } from "./soundFx";

export type HapticCue = UiSoundCue;

export interface HapticPulseStep {
  delayMs: number;
  durationMs: number;
  weak: number;
  strong: number;
}

const HAPTIC_PROFILES: Record<HapticCue, HapticPulseStep[]> = {
  focus_tick: [{ delayMs: 0, durationMs: 14, weak: 0.08, strong: 0 }],
  tab_switch: [{ delayMs: 0, durationMs: 26, weak: 0.14, strong: 0.05 }],
  confirm: [{ delayMs: 0, durationMs: 32, weak: 0.22, strong: 0.12 }],
  cancel: [{ delayMs: 0, durationMs: 20, weak: 0.11, strong: 0.04 }],
  view_switch: [{ delayMs: 0, durationMs: 36, weak: 0.2, strong: 0.14 }],
  boundary_bump: [{ delayMs: 0, durationMs: 18, weak: 0.04, strong: 0.12 }],
  console_enter: [
    { delayMs: 0, durationMs: 28, weak: 0.16, strong: 0.08 },
    { delayMs: 85, durationMs: 38, weak: 0.22, strong: 0.14 },
  ],
  console_exit: [{ delayMs: 0, durationMs: 24, weak: 0.12, strong: 0.06 }],
  action_complete: [
    { delayMs: 0, durationMs: 24, weak: 0.18, strong: 0.1 },
    { delayMs: 90, durationMs: 44, weak: 0.28, strong: 0.18 },
  ],
  media_lock_in: [
    { delayMs: 0, durationMs: 26, weak: 0.2, strong: 0.12 },
    { delayMs: 85, durationMs: 42, weak: 0.28, strong: 0.16 },
  ],
  warning: [
    { delayMs: 0, durationMs: 22, weak: 0.12, strong: 0.16 },
    { delayMs: 75, durationMs: 24, weak: 0.12, strong: 0.16 },
  ],
};

const INTENSITY_MULTIPLIER: Record<HapticIntensity, number> = {
  subtle: 0.55,
  balanced: 1.0,
  strong: 1.45,
};

const FOCUS_COOLDOWN_MS = 45;
const RAPID_SOFTEN_WINDOW_MS = 145;
const MAX_WEAK_MAGNITUDE = 0.62;
const MAX_STRONG_MAGNITUDE = 0.55;

interface HapticsConfig {
  hapticEnabled: boolean;
  intensity: HapticIntensity;
  soundEnabled: boolean;
  soundVolume: number;
}

let currentConfig: HapticsConfig = {
  hapticEnabled: true,
  intensity: "balanced",
  soundEnabled: true,
  soundVolume: 0.65,
};

let lastFocusTickAt = -Infinity;
const activeTimers = new Set<number>();

export function configureHaptics(next: Partial<HapticsConfig>): void {
  currentConfig = {
    ...currentConfig,
    ...next,
  };
}

export function getHapticsConfig(): HapticsConfig {
  return { ...currentConfig };
}

function nowMs(): number {
  return typeof performance !== "undefined" ? performance.now() : Date.now();
}

function dispatchSinglePulse(weak: number, strong: number, durationMs: number): void {
  if (weak <= 0.005 && strong <= 0.005) return;

  if (isTauriRuntime()) {
    void triggerGamepadRumble(weak, strong, durationMs);
  }

  const webPads = gamepadEngine.getWebRumblePads();
  for (const pad of webPads) {
    const actuator = (
      pad as Gamepad & {
        vibrationActuator?: {
          playEffect?: (
            type: string,
            params: {
              startDelay?: number;
              duration: number;
              weakMagnitude: number;
              strongMagnitude: number;
            },
          ) => Promise<string> | void;
        };
      }
    ).vibrationActuator;
    if (actuator && typeof actuator.playEffect === "function") {
      try {
        void Promise.resolve(
          actuator.playEffect("dual-rumble", {
            startDelay: 0,
            duration: durationMs,
            weakMagnitude: weak,
            strongMagnitude: strong,
          }),
        ).catch(() => {});
      } catch {
        // Ignore unsupported browser actuator
      }
    }
  }
}

export interface TriggerFeedbackOptions {
  skipRumble?: boolean;
  skipSound?: boolean;
}

export function triggerFeedback(cue: HapticCue, options?: TriggerFeedbackOptions): void {
  const t = nowMs();
  let softened = false;

  if (cue === "focus_tick") {
    const delta = t - lastFocusTickAt;
    if (delta < FOCUS_COOLDOWN_MS) {
      return;
    }
    if (delta < RAPID_SOFTEN_WINDOW_MS) {
      softened = true;
    }
    lastFocusTickAt = t;
  }

  if (!options?.skipSound && currentConfig.soundEnabled) {
    playUiSound(cue, {
      enabled: true,
      volume: currentConfig.soundVolume,
      softened,
    });
  }

  if (
    !options?.skipRumble &&
    currentConfig.hapticEnabled &&
    gamepadEngine.getState().connectedCount > 0
  ) {
    const mult =
      (INTENSITY_MULTIPLIER[currentConfig.intensity] ?? 1.0) * (softened ? 0.55 : 1.0);
    const steps = HAPTIC_PROFILES[cue] ?? [];
    for (const step of steps) {
      const weak = Math.min(MAX_WEAK_MAGNITUDE, Math.max(0, step.weak * mult));
      const strong = Math.min(MAX_STRONG_MAGNITUDE, Math.max(0, step.strong * mult));
      if (step.delayMs <= 0) {
        dispatchSinglePulse(weak, strong, step.durationMs);
      } else if (typeof window !== "undefined") {
        const timerId = window.setTimeout(() => {
          activeTimers.delete(timerId);
          dispatchSinglePulse(weak, strong, step.durationMs);
        }, step.delayMs);
        activeTimers.add(timerId);
      }
    }
  }
}

export function testHapticFeedback(): void {
  if (currentConfig.soundEnabled) {
    playUiSound("action_complete", {
      enabled: true,
      volume: currentConfig.soundVolume,
    });
  }
  if (currentConfig.hapticEnabled) {
    const mult = INTENSITY_MULTIPLIER[currentConfig.intensity] ?? 1.0;
    const steps = HAPTIC_PROFILES.action_complete;
    for (const step of steps) {
      const weak = Math.min(MAX_WEAK_MAGNITUDE, step.weak * mult);
      const strong = Math.min(MAX_STRONG_MAGNITUDE, step.strong * mult);
      if (step.delayMs <= 0) {
        dispatchSinglePulse(weak, strong, step.durationMs);
      } else if (typeof window !== "undefined") {
        const timerId = window.setTimeout(() => {
          activeTimers.delete(timerId);
          dispatchSinglePulse(weak, strong, step.durationMs);
        }, step.delayMs);
        activeTimers.add(timerId);
      }
    }
  }
}

export function resetHapticsForTests(): void {
  lastFocusTickAt = -Infinity;
  for (const id of activeTimers) {
    if (typeof window !== "undefined") {
      window.clearTimeout(id);
    }
  }
  activeTimers.clear();
  currentConfig = {
    hapticEnabled: true,
    intensity: "balanced",
    soundEnabled: true,
    soundVolume: 0.65,
  };
}
