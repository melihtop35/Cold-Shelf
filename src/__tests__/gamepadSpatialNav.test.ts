import { afterEach, describe, expect, it, vi } from "vitest";
import { setRightStickScrollAxis, stopSmoothScroll } from "../utils/gamepadSpatialNav";

describe("right-stick scrolling", () => {
  afterEach(() => {
    stopSmoothScroll();
    vi.restoreAllMocks();
    document.body.innerHTML = "";
  });

  it("resolves the scroll target once while a continuous scroll is active", () => {
    document.body.innerHTML = `
      <main>
        <div id="scroll-area" style="overflow-y: auto"><div></div></div>
      </main>
    `;
    const scrollArea = document.querySelector<HTMLElement>("#scroll-area");
    expect(scrollArea).not.toBeNull();
    Object.defineProperties(scrollArea, {
      scrollHeight: { configurable: true, value: 400 },
      clientHeight: { configurable: true, value: 100 },
    });

    vi.spyOn(window, "requestAnimationFrame").mockImplementation(() => 1);
    vi.spyOn(window, "cancelAnimationFrame").mockImplementation(() => {});
    const getComputedStyle = vi.spyOn(window, "getComputedStyle");

    setRightStickScrollAxis(0.5);
    const styleReadsAfterStart = getComputedStyle.mock.calls.length;
    setRightStickScrollAxis(0.75);

    expect(styleReadsAfterStart).toBeGreaterThan(0);
    expect(getComputedStyle).toHaveBeenCalledTimes(styleReadsAfterStart);
  });
});
