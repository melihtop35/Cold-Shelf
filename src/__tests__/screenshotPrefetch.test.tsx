import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { UnifiedGameEntry } from "../types/ipc";
import { useScreenshotPrefetch } from "../hooks/useScreenshotPrefetch";
import { clearConsoleScreenshotCache, requestConsoleScreenshots } from "../utils/consoleScreenshots";

const fetchScreenshots = vi.hoisted(() => vi.fn());
vi.mock("../types/ipc", () => ({ fetchConsoleScreenshots: fetchScreenshots }));

function game(id: string): UnifiedGameEntry {
  return { title: `Game ${id}`, store: "steam", storeAppId: id, installPath: null } as UnifiedGameEntry;
}

describe("screenshot prefetch", () => {
  afterEach(() => {
    clearConsoleScreenshotCache();
    fetchScreenshots.mockReset();
  });

  it("prefetches all copies with two workers, deduplicates updates, and stops on unmount", async () => {
    const pending = new Map<string, (items: []) => void>();
    fetchScreenshots.mockImplementation((_title: string, _store: string, id: string) =>
      new Promise<[]>((resolve) => pending.set(id, resolve)),
    );
    const games = [game("p1"), game("p2"), game("p3"), game("p4")];
    const { rerender, unmount } = renderHook(({ list }) => useScreenshotPrefetch(list), {
      initialProps: { list: [...games, games[0]] },
    });
    expect(fetchScreenshots.mock.calls.map((call) => call[2])).toEqual(["p1", "p2"]);
    const foreground = requestConsoleScreenshots(games[1]);
    expect(fetchScreenshots).toHaveBeenCalledTimes(2);
    rerender({ list: [...games, game("p5")] });
    await act(async () => { pending.get("p1")!([]); });
    expect(fetchScreenshots.mock.calls.map((call) => call[2])).toEqual(["p1", "p2", "p3"]);
    await act(async () => {
      pending.get("p2")!([]);
      await foreground;
    });
    expect(fetchScreenshots.mock.calls.map((call) => call[2])).toEqual(["p1", "p2", "p3", "p4"]);
    unmount();
    await act(async () => {
      pending.get("p3")!([]);
      pending.get("p4")!([]);
    });
    expect(fetchScreenshots).toHaveBeenCalledTimes(4);
  });

  it("pauses and drains active downloads before clearing, then schedules the library again", async () => {
    const pending: Array<(items: []) => void> = [];
    fetchScreenshots.mockImplementation(() => new Promise<[]>((resolve) => pending.push(resolve)));
    const { result, unmount } = renderHook(() => useScreenshotPrefetch([game("pause-1"), game("pause-2"), game("pause-3")]));
    let paused = false;
    const pause = result.current.pause().then(() => { paused = true; });
    await act(async () => { pending[0]([]); });
    expect(fetchScreenshots).toHaveBeenCalledTimes(2);
    expect(paused).toBe(false);
    await act(async () => { pending[1]([]); await pause; });
    expect(paused).toBe(true);
    clearConsoleScreenshotCache();
    act(() => result.current.resume(true));
    expect(fetchScreenshots).toHaveBeenCalledTimes(4);
    unmount();
    await act(async () => { pending[2]([]); pending[3]([]); });
  });
});
