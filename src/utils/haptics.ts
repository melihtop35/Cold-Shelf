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

// Sony PS5 DualSense Medium haptic baseline translated cleanly for PC ERM/XInput motors
const HAPTIC_PROFILES: Record<HapticCue, HapticPulseStep[]> = {
  focus_tick: [{ delayMs: 0, durationMs: 42, weak: 0.34, strong: 0.08 }],
  tab_switch: [{ delayMs: 0, durationMs: 60, weak: 0.48, strong: 0.24 }],
  confirm: [{ delayMs: 0, durationMs: 70, weak: 0.58, strong: 0.36 }],
  cancel: [{ delayMs: 0, durationMs: 52, weak: 0.42, strong: 0.18 }],
  view_switch: [{ delayMs: 0, durationMs: 68, weak: 0.54, strong: 0.34 }],
  boundary_bump: [{ delayMs: 0, durationMs: 58, weak: 0.18, strong: 0.48 }],
  console_enter: [
    { delayMs: 0, durationMs: 65, weak: 0.45, strong: 0.28 },
    { delayMs: 115, durationMs: 95, weak: 0.65, strong: 0.48 },
  ],
  console_exit: [{ delayMs: 0, durationMs: 60, weak: 0.44, strong: 0.28 }],
  action_complete: [
    { delayMs: 0, durationMs: 65, weak: 0.55, strong: 0.35 },
    { delayMs: 120, durationMs: 115, weak: 0.72, strong: 0.56 },
  ],
  media_lock_in: [
    { delayMs: 0, durationMs: 70, weak: 0.58, strong: 0.42 },
    { delayMs: 120, durationMs: 125, weak: 0.76, strong: 0.6 },
  ],
  warning: [
    { delayMs: 0, durationMs: 75, weak: 0.45, strong: 0.52 },
    { delayMs: 125, durationMs: 85, weak: 0.45, strong: 0.56 },
  ],
};

const INTENSITY_SCALING: Record<HapticIntensity, { mag: number; dur: number }> = {
  subtle: { mag: 0.68, dur: 0.82 },
  balanced: { mag: 1.0, dur: 1.0 },
  strong: { mag: 1.38, dur: 1.22 },
};

const FOCUS_COOLDOWN_MS = 45;
const RAPID_SOFTEN_WINDOW_MS = 145;
const MAX_WEAK_MAGNITUDE = 0.96;
const MAX_STRONG_MAGNITUDE = 0.92;
const MIN_ACTIVE_MOTOR = 0.22;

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
  soundVolume: 0.5,
};

let lastFocusTickAt = -Infinity;
const activeTimers = new Set<number>();

export function configureHaptics(next: Partial<HapticsConfig>): void {
  currentConfig = {
    ...currentConfig,
    ...next,
  };
  if (!currentConfig.hapticEnabled && typeof window !== "undefined") cancelPendingSteps();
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

function scaleMotor(base: number, mult: number, max: number, floor: number): number {
  if (base <= 0) return 0;
  return Math.min(max, Math.max(floor, base * mult));
}

function dispatchProfileSteps(
  steps: HapticPulseStep[],
  magMult: number,
  durMult: number,
  minFloor: number,
): void {
  for (const step of steps) {
    const weak = scaleMotor(step.weak, magMult, MAX_WEAK_MAGNITUDE, minFloor);
    const strong = scaleMotor(step.strong, magMult, MAX_STRONG_MAGNITUDE, minFloor);
    const durationMs = Math.max(15, Math.min(450, Math.round(step.durationMs * durMult)));
    if (step.delayMs <= 0) {
      dispatchSinglePulse(weak, strong, durationMs);
    } else if (typeof window !== "undefined") {
      const timerId = window.setTimeout(() => {
        activeTimers.delete(timerId);
        dispatchSinglePulse(weak, strong, durationMs);
      }, step.delayMs);
      activeTimers.add(timerId);
    }
  }
}

function cancelPendingSteps(): void {
  for (const id of activeTimers) {
    window.clearTimeout(id);
  }
  activeTimers.clear();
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
    const tier = INTENSITY_SCALING[currentConfig.intensity] ?? INTENSITY_SCALING.balanced;
    cancelPendingSteps();
    dispatchProfileSteps(HAPTIC_PROFILES[cue], tier.mag, tier.dur, MIN_ACTIVE_MOTOR);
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
    const tier = INTENSITY_SCALING[currentConfig.intensity] ?? INTENSITY_SCALING.balanced;
    cancelPendingSteps();
    dispatchProfileSteps(HAPTIC_PROFILES.action_complete, tier.mag, tier.dur, MIN_ACTIVE_MOTOR);
  }
}

export function resetHapticsForTests(): void {
  lastFocusTickAt = -Infinity;
  if (typeof window !== "undefined") cancelPendingSteps();
  currentConfig = {
    hapticEnabled: true,
    intensity: "balanced",
    soundEnabled: true,
    soundVolume: 0.5,
  };
}
