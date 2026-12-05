import { useCallback, useEffect, useRef } from "react";
import type { UnifiedGameEntry } from "../types/ipc";
import {
  drainConsoleScreenshotRequests,
  requestConsoleScreenshots,
  screenshotGameKey,
} from "../utils/consoleScreenshots";

export function useScreenshotPrefetch(games: UnifiedGameEntry[]) {
  const state = useRef({
    games,
    pending: new Map<string, UnifiedGameEntry>(),
    attempted: new Set<string>(),
    active: 0,
    alive: false,
    paused: false,
  });

  const pump = useCallback(function pumpQueue() {
    const s = state.current;
    while (s.alive && !s.paused && s.active < 2 && s.pending.size > 0) {
      const [key, game] = s.pending.entries().next().value!;
      s.pending.delete(key);
      s.attempted.add(key);
      s.active += 1;
      void requestConsoleScreenshots(game, "background")
        .catch((error: unknown) => console.error(`Screenshot prefetch failed for ${key}`, error))
        .finally(() => {
          s.active -= 1;
          pumpQueue();
        });
    }
  }, []);

  const enqueue = useCallback(() => {
    const s = state.current;
    for (const game of s.games) {
      const key = screenshotGameKey(game);
      if (!s.attempted.has(key) && !s.pending.has(key)) s.pending.set(key, game);
    }
    pump();
  }, [pump]);

  useEffect(() => {
    state.current.alive = true;
    enqueue();
    return () => {
      state.current.alive = false;
      state.current.pending.clear();
    };
  }, [enqueue]);

  useEffect(() => {
    state.current.games = games;
    if (!state.current.paused) enqueue();
  }, [games, enqueue]);

  const pause = useCallback(async () => {
    state.current.paused = true;
    state.current.pending.clear();
    await drainConsoleScreenshotRequests();
  }, []);

  const resume = useCallback((reset: boolean) => {
    if (reset) state.current.attempted.clear();
    state.current.paused = false;
    enqueue();
  }, [enqueue]);

  return { pause, resume };
}
