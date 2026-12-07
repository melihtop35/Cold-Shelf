import { useEffect, useState } from "react";
import { getLocalActivity, IPC_EVENTS, subscribeEvent, type LocalActivitySnapshot } from "../types/ipc";

export function useLocalActivity() {
  const [snapshot, setSnapshot] = useState<LocalActivitySnapshot | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);

  useEffect(() => {
    let disposed = false;
    let sequence = 0;
    const listeners: Array<() => void> = [];
    async function reload() {
      const request = ++sequence;
      try {
        const next = await getLocalActivity();
        if (!disposed && request === sequence) {
          setSnapshot(next);
          setLoadError(null);
        }
      } catch (error) {
        if (!disposed && request === sequence) setLoadError(String(error));
      }
    }
    async function start() {
      try {
        for (const event of [IPC_EVENTS.LOCAL_ACTIVITY_UPDATED, IPC_EVENTS.LOCAL_ACTIVITY_STATUS]) {
          const stop = await subscribeEvent(event, () => void reload());
          if (disposed) {
            stop();
            return;
          }
          listeners.push(stop);
        }
        if (!disposed) await reload();
      } catch (error) {
        if (!disposed) setLoadError(String(error));
      }
    }
    void start();
    return () => {
      disposed = true;
      listeners.forEach((stop) => stop());
    };
  }, []);

  return { snapshot, error: loadError ?? snapshot?.error ?? null };
}
