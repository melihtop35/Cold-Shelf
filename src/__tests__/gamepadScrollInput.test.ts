import { afterEach, describe, expect, it, vi } from "vitest";

const setAxes = vi.hoisted(() => vi.fn());
vi.mock("../utils/gamepadSpatialNav", () => ({ setRightStickScrollAxes: setAxes }));

import { gamepadEngine, resetGamepadEngineForTests } from "../utils/gamepadEngine";

describe("right-stick input", () => {
  afterEach(() => {
    resetGamepadEngineForTests();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    setAxes.mockClear();
  });

  it("forwards the native X and Y axes", () => {
    gamepadEngine.handleNativeScroll({ axisX: -0.75, axisY: 0.25, source: "xinput" });
    expect(setAxes).toHaveBeenLastCalledWith(-0.75, 0.25);
    gamepadEngine.handleNativeScroll({ axisX: 0, axisY: 0, source: "xinput" });
    expect(setAxes).toHaveBeenLastCalledWith(0, 0);
  });

  it("decodes the web gamepad's horizontal axis", () => {
    const pad = {
      id: "Generic controller",
      connected: true,
      mapping: "standard",
      axes: [0, 0, 1, 0],
      buttons: [],
    };
    vi.stubGlobal("navigator", { getGamepads: () => [pad] });
    let frame: FrameRequestCallback = () => {};
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frame = callback;
      return 1;
    });
    vi.spyOn(window, "cancelAnimationFrame").mockImplementation(() => {});
    const unsubscribe = gamepadEngine.subscribeState(() => {});
    frame(1000);
    expect(setAxes).toHaveBeenLastCalledWith(1, 0);
    unsubscribe();
  });

  it("distinguishes held D-pad repeats and preserves normal downward navigation", () => {
    const buttons = Array.from({ length: 16 }, () => ({ pressed: false, value: 0 }));
    buttons[13].pressed = true;
    vi.stubGlobal("navigator", {
      getGamepads: () => [{ id: "Generic", connected: true, mapping: "standard", axes: [], buttons }],
    });
    let frame: FrameRequestCallback = () => {};
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frame = callback;
      return 1;
    });
    vi.spyOn(window, "cancelAnimationFrame").mockImplementation(() => {});
    const actions: string[] = [];
    const unsubscribe = gamepadEngine.subscribeAction((action) => { actions.push(action); });
    frame(100);
    frame(380);
    buttons[13].pressed = false;
    frame(400);
    buttons[13].pressed = true;
    frame(410);
    expect(actions).toEqual(["dpad_down", "down", "dpad_down_repeat", "down", "dpad_down", "down"]);
    unsubscribe();
  });
});
