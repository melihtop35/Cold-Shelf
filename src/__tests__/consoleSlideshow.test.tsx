import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { UnifiedGameEntry } from "../types/ipc";
import { useConsoleSlideshow } from "../hooks/useConsoleSlideshow";

const fetchScreenshots = vi.hoisted(() => vi.fn());
vi.mock("../types/ipc", () => ({ fetchConsoleScreenshots: fetchScreenshots }));

describe("console slideshow", () => {
  afterEach(() => {
    vi.useRealTimers();
    fetchScreenshots.mockReset();
  });

  it("shows only local screenshots and reuses an in-flight request after navigation", async () => {
    vi.useFakeTimers();
    let resolve!: (value: unknown[]) => void;
    fetchScreenshots.mockReturnValue(new Promise((done) => { resolve = done; }));
    const game = { title: "Test", store: "steam", storeAppId: "slideshow-test", installPath: null } as UnifiedGameEntry;
    const { result, rerender } = renderHook(
      ({ enabled }) => useConsoleSlideshow(game, null, enabled),
      { initialProps: { enabled: true } },
    );
    await act(async () => { vi.advanceTimersByTime(420); });
    rerender({ enabled: false });
    rerender({ enabled: true });
    await act(async () => { vi.advanceTimersByTime(420); });
    expect(fetchScreenshots).toHaveBeenCalledTimes(1);
    await act(async () => {
      resolve([
        { id: "shot", kind: "screenshot", localPath: "C:\\art\\shot.jpg" },
        { id: "hero", kind: "hero", localPath: "C:\\art\\hero.jpg" },
        { id: "remote", kind: "screenshot", url: "https://example.test/shot.jpg" },
      ]);
    });
    expect(result.current.slides.map((slide) => slide.id)).toEqual(["shot"]);
    rerender({ enabled: false });
    rerender({ enabled: true });
    expect(fetchScreenshots).toHaveBeenCalledTimes(1);
  });
});
