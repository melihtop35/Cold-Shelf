import { fetchConsoleScreenshots, type MediaAssetOption, type UnifiedGameEntry } from "../types/ipc";

type ScreenshotGame = Pick<UnifiedGameEntry, "title" | "store" | "storeAppId" | "installPath">;

interface Request {
  key: string;
  game: ScreenshotGame;
  resolve: (items: MediaAssetOption[]) => void;
  reject: (error: unknown) => void;
}

const cache = new Map<string, MediaAssetOption[]>();
const inFlight = new Map<string, Promise<MediaAssetOption[]>>();
const queue: Request[] = [];
let active = 0;
const MAX_ACTIVE = 2;
const MAX_CACHE_ENTRIES = 80;

export function screenshotGameKey(game: ScreenshotGame): string {
  return `${game.store}:${game.storeAppId}`;
}

function pump(): void {
  while (active < MAX_ACTIVE && queue.length > 0) {
    const request = queue.shift()!;
    active += 1;
    void fetchConsoleScreenshots(
      request.game.title, request.game.store, request.game.storeAppId, request.game.installPath,
    ).then((items) => {
      if (!Array.isArray(items)) throw new Error("Invalid console screenshot response");
      cache.delete(request.key);
      cache.set(request.key, items);
      if (cache.size > MAX_CACHE_ENTRIES) {
        const oldest = cache.keys().next().value;
        if (oldest !== undefined) cache.delete(oldest);
      }
      request.resolve(items);
    }).catch(request.reject).finally(() => {
      active -= 1;
      inFlight.delete(request.key);
      pump();
    });
  }
}

export function requestConsoleScreenshots(
  game: ScreenshotGame,
  priority: "background" | "foreground" = "foreground",
): Promise<MediaAssetOption[]> {
  const key = screenshotGameKey(game);
  const cached = cache.get(key);
  if (cached) return Promise.resolve(cached);
  const existing = inFlight.get(key);
  if (existing) {
    if (priority === "foreground") {
      const index = queue.findIndex((request) => request.key === key);
      if (index > 0) queue.unshift(...queue.splice(index, 1));
    }
    return existing;
  }
  let resolve!: Request["resolve"];
  let reject!: Request["reject"];
  const promise = new Promise<MediaAssetOption[]>((accept, fail) => {
    resolve = accept;
    reject = fail;
  });
  inFlight.set(key, promise);
  const request = { key, game, resolve, reject };
  if (priority === "foreground") queue.unshift(request);
  else queue.push(request);
  pump();
  return promise;
}

export async function drainConsoleScreenshotRequests(): Promise<void> {
  await Promise.allSettled([...inFlight.values()]);
}

export function clearConsoleScreenshotCache(): void {
  cache.clear();
}
