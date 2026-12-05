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
});
