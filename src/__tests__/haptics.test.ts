import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { gamepadEngine, resetGamepadEngineForTests } from "../utils/gamepadEngine";
import {
  configureHaptics,
  resetHapticsForTests,
  testHapticFeedback,
  triggerFeedback,
} from "../utils/haptics";
import { playUiSound, resetSoundFxForTests } from "../utils/soundFx";

const mockInvoke = vi.fn(async (_cmd: string, _args?: unknown) => true);

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => mockInvoke(cmd, args),
}));

describe("Comfort-first Haptics & Shared Sound Engine", () => {
  beforeEach(() => {
    mockInvoke.mockClear();
    resetHapticsForTests();
    resetSoundFxForTests();
    resetGamepadEngineForTests();
    (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
  });

  afterEach(() => {
    resetHapticsForTests();
    resetSoundFxForTests();
    resetGamepadEngineForTests();
    delete (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  it("enforces focus_tick cooldown and hard magnitude ceiling", () => {
    gamepadEngine.setNativeState({ connectedCount: 1, source: "xinput" });
    configureHaptics({
      hapticEnabled: true,
      intensity: "strong",
      soundEnabled: false,
      soundVolume: 0.5,
    });

    // Rapid focus ticks within 45ms should collapse to a single rumble call
    triggerFeedback("focus_tick");
    triggerFeedback("focus_tick");
    triggerFeedback("focus_tick");

    const rumbleCalls = mockInvoke.mock.calls.filter(
      ([cmd]) => cmd === "trigger_gamepad_rumble_cmd",
    );
    expect(rumbleCalls).toHaveLength(1);

    const payload = rumbleCalls[0]?.[1] as { weak: number; strong: number; durationMs: number };
    expect(payload.weak).toBeLessThanOrEqual(0.96);
    expect(payload.strong).toBeLessThanOrEqual(0.92);
    expect(payload.durationMs).toBeLessThanOrEqual(65);
  });

  it("keeps repeated focus pulses consistent and cancels older delayed patterns", () => {
    vi.useFakeTimers();
    try {
      gamepadEngine.setNativeState({ connectedCount: 1, source: "xinput" });
      configureHaptics({ hapticEnabled: true, intensity: "balanced", soundEnabled: false });
      triggerFeedback("focus_tick");
      vi.advanceTimersByTime(100);
      triggerFeedback("focus_tick");
      const calls = mockInvoke.mock.calls.filter(([cmd]) => cmd === "trigger_gamepad_rumble_cmd");
      expect(calls[0][1]).toEqual(calls[1][1]);

      mockInvoke.mockClear();
      triggerFeedback("warning");
      triggerFeedback("confirm");
      vi.advanceTimersByTime(200);
      expect(mockInvoke.mock.calls.filter(([cmd]) => cmd === "trigger_gamepad_rumble_cmd")).toHaveLength(2);
    } finally {
      vi.useRealTimers();
    }
  });

  it("scales subtle, balanced, and strong tiers cleanly above the ERM motor deadzone floor", () => {
    gamepadEngine.setNativeState({ connectedCount: 1, source: "xinput" });

    const runConfirmAt = (intensity: "subtle" | "balanced" | "strong") => {
      mockInvoke.mockClear();
      configureHaptics({
        hapticEnabled: true,
        intensity,
        soundEnabled: false,
      });
      triggerFeedback("confirm");
      return mockInvoke.mock.calls.find(
        ([cmd]) => cmd === "trigger_gamepad_rumble_cmd",
      )?.[1] as { weak: number; strong: number; durationMs: number };
    };

    const subtle = runConfirmAt("subtle");
    const balanced = runConfirmAt("balanced");
    const strong = runConfirmAt("strong");

    expect(subtle.weak).toBeGreaterThanOrEqual(0.22);
    expect(subtle.strong).toBeGreaterThanOrEqual(0.22);
    expect(strong.weak).toBeGreaterThan(balanced.weak);
    expect(balanced.weak).toBeGreaterThan(subtle.weak);
    expect(strong.strong).toBeGreaterThan(balanced.strong);
    expect(balanced.strong).toBeGreaterThan(subtle.strong);
    expect(strong.weak).toBeLessThanOrEqual(0.96);
    expect(strong.strong).toBeLessThanOrEqual(0.92);
  });

  it("stays silent when hapticFeedbackEnabled is false and plays test pulse when enabled", () => {
    gamepadEngine.setNativeState({ connectedCount: 1, source: "xinput" });
    configureHaptics({
      hapticEnabled: false,
      intensity: "balanced",
      soundEnabled: false,
      soundVolume: 0.5,
    });

    triggerFeedback("confirm");
    expect(mockInvoke).not.toHaveBeenCalled();

    configureHaptics({ hapticEnabled: true, intensity: "subtle", soundEnabled: false });
    testHapticFeedback();
    expect(mockInvoke).toHaveBeenCalledWith(
      "trigger_gamepad_rumble_cmd",
      expect.objectContaining({
        weak: expect.any(Number),
        strong: expect.any(Number),
      }),
    );
  });

  it("uses Web Gamepad vibrationActuator for PlayStation pads without doubling XInput", () => {
    const playEffect = vi.fn(async () => "complete");
    const psPad = {
      id: "Sony Interactive Entertainment DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)",
      index: 0,
      connected: true,
      mapping: "standard",
      axes: [0, 0, 0, 0],
      buttons: Array.from({ length: 16 }, () => ({ pressed: false, touched: false, value: 0 })),
      timestamp: 0,
      vibrationActuator: { playEffect },
    } as unknown as Gamepad;

    Object.defineProperty(navigator, "getGamepads", {
      configurable: true,
      value: () => [psPad],
    });

    gamepadEngine.setNativeState({ connectedCount: 1, source: "xinput" });
    expect(gamepadEngine.getState().controllerFamily).toBe("playstation");

    configureHaptics({ hapticEnabled: true, intensity: "balanced", soundEnabled: false });
    triggerFeedback("view_switch");

    expect(playEffect).toHaveBeenCalledWith(
      "dual-rumble",
      expect.objectContaining({
        duration: 68,
      }),
    );
  });

  it("safely no-ops procedural sound when AudioContext is unavailable or muted", () => {
    expect(() => playUiSound("confirm", { enabled: false })).not.toThrow();
    expect(() => playUiSound("console_enter", { enabled: true, volume: 0 })).not.toThrow();
    expect(() => playUiSound("focus_tick", { enabled: true, volume: 0.5 })).not.toThrow();
  });
});
