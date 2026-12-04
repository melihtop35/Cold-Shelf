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
      soundVolume: 0.65,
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
    expect(payload.weak).toBeLessThanOrEqual(0.62);
    expect(payload.strong).toBeLessThanOrEqual(0.55);
    expect(payload.durationMs).toBeLessThanOrEqual(50);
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
        duration: 36,
      }),
    );
  });

  it("safely no-ops procedural sound when AudioContext is unavailable or muted", () => {
    expect(() => playUiSound("confirm", { enabled: false })).not.toThrow();
    expect(() => playUiSound("console_enter", { enabled: true, volume: 0 })).not.toThrow();
    expect(() => playUiSound("focus_tick", { enabled: true, volume: 0.65 })).not.toThrow();
  });
});
