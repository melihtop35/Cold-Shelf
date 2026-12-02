import { useEffect, useState } from "react";
import { IPC_EVENTS, subscribeEvent, type TaskProgressPayload } from "../types/ipc";

export function useTaskProgress(
  taskName: string | null,
  active: boolean,
): TaskProgressPayload | null {
  const [progress, setProgress] = useState<TaskProgressPayload | null>(null);

  useEffect(() => {
    if (!active || !taskName) {
      setProgress(null);
      return;
    }

    let disposed = false;
    let unlisten: (() => void) | undefined;

    void subscribeEvent<TaskProgressPayload>(IPC_EVENTS.TASK_PROGRESS, (ev) => {
      if (disposed || ev.task !== taskName) return;
      if (ev.done) {
        setProgress(null);
      } else {
        setProgress(ev);
      }
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlisten = fn;
      }
    });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [taskName, active]);

  return active ? progress : null;
}
