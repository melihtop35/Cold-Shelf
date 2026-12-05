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

  it("accelerates enough to traverse a large library while retaining low-speed control", () => {
    document.body.innerHTML = `<main><div id="scroll-area" style="overflow-y: auto"></div></main>`;
    const scrollArea = document.querySelector<HTMLElement>("#scroll-area")!;
    Object.defineProperties(scrollArea, {
      scrollHeight: { configurable: true, value: 200000 },
      clientHeight: { configurable: true, value: 1000 },
    });
    let callback: FrameRequestCallback = () => {};
    let distance = 0;
    vi.spyOn(performance, "now").mockReturnValue(1000);
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((next) => {
      callback = next;
      return 1;
    });
    vi.spyOn(window, "cancelAnimationFrame").mockImplementation(() => {});
    scrollArea.scrollBy = ((options: ScrollToOptions) => { distance += options.top ?? 0; }) as typeof scrollArea.scrollBy;
    setRightStickScrollAxis(1);
    for (let ms = 16; ms <= 15000; ms += 16) callback(1000 + ms);
    expect(distance).toBeGreaterThan(100000);
    stopSmoothScroll();
    distance = 0;
    setRightStickScrollAxis(0.2);
    for (let ms = 16; ms <= 1000; ms += 16) callback(1000 + ms);
    expect(distance).toBeLessThan(1000);
  });
});
