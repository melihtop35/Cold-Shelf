import { afterEach, describe, expect, it, vi } from "vitest";
import {
  setRightStickHorizontalTarget,
  setRightStickScrollAxes,
  setRightStickScrollAxis,
  stopSmoothScroll,
} from "../utils/gamepadSpatialNav";

describe("right-stick scrolling", () => {
  afterEach(() => {
    stopSmoothScroll();
    setRightStickHorizontalTarget(null);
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

  it("uses only the horizontal axis for the slider and restores vertical scrolling in dialogs", () => {
    document.body.innerHTML = `<main><div id="rail"></div></main>`;
    const rail = document.querySelector<HTMLElement>("#rail")!;
    const scrollRail = vi.fn();
    rail.scrollBy = scrollRail;
    let callback: FrameRequestCallback = () => {};
    vi.spyOn(performance, "now").mockReturnValue(1000);
    const raf = vi.spyOn(window, "requestAnimationFrame").mockImplementation((next) => {
      callback = next;
      return 1;
    });
    vi.spyOn(window, "cancelAnimationFrame").mockImplementation(() => {});
    setRightStickHorizontalTarget(rail);

    setRightStickScrollAxes(0, 1);
    expect(raf).not.toHaveBeenCalled();
    setRightStickScrollAxes(1, 1);
    callback(1016);
    expect(scrollRail).toHaveBeenCalledWith(expect.objectContaining({ left: expect.any(Number) }));
    expect(scrollRail.mock.calls[0][0].left).toBeGreaterThan(0);
    setRightStickScrollAxes(-1, 0);
    callback(1032);
    expect(scrollRail.mock.calls.at(-1)?.[0].left).toBeLessThan(0);

    document.body.insertAdjacentHTML("beforeend", `<div role="dialog" aria-modal="true"><div id="modal-scroll" style="overflow-y: auto"></div></div>`);
    const modalScroll = document.querySelector<HTMLElement>("#modal-scroll")!;
    Object.defineProperties(modalScroll, {
      scrollHeight: { configurable: true, value: 400 },
      clientHeight: { configurable: true, value: 100 },
    });
    modalScroll.scrollBy = vi.fn();
    setRightStickScrollAxes(1, 1);
    callback(1048);
    expect(modalScroll.scrollBy).toHaveBeenCalledWith(expect.objectContaining({ top: expect.any(Number) }));
    expect(scrollRail).toHaveBeenCalledTimes(2);
  });
});
