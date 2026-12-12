import { useEffect, useRef, type RefObject } from "react";
import { getFocusableElements } from "../utils/gamepadSpatialNav";

export interface UseFocusTrapOptions {
  initialFocusRef?: RefObject<HTMLElement | null>;
  restoreFocus?: boolean;
}

/**
 * Traps Tab/Shift+Tab keyboard focus inside an active modal/drawer container,
 * moves initial focus without stealing child autofocus, and restores focus to
 * the invoking control on close when focus is still inside or lost to body.
 */
export function useFocusTrap(
  containerRef: RefObject<HTMLElement | null>,
  active: boolean,
  options?: UseFocusTrapOptions,
): void {
  const initialFocusRefHolder = useRef(options?.initialFocusRef);
  initialFocusRefHolder.current = options?.initialFocusRef;
  const restoreFocusRef = useRef(options?.restoreFocus ?? true);
  restoreFocusRef.current = options?.restoreFocus ?? true;

  useEffect(() => {
    if (!active || typeof document === "undefined") return;

    const previouslyFocused =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;

    const frameId =
      typeof window !== "undefined" && typeof window.requestAnimationFrame === "function"
        ? window.requestAnimationFrame(() => {
            const container = containerRef.current;
            if (!container) return;
            const currentActive = document.activeElement;
            if (currentActive && container.contains(currentActive) && currentActive !== container) {
              return;
            }
            const preferred = initialFocusRefHolder.current?.current;
            if (preferred && preferred.isConnected && container.contains(preferred)) {
              preferred.focus({ preventScroll: true });
              return;
            }
            const focusables = getFocusableElements(container);
            if (focusables.length > 0) {
              focusables[0].focus({ preventScroll: true });
            } else {
              if (!container.hasAttribute("tabindex")) {
                container.tabIndex = -1;
              }
              container.focus({ preventScroll: true });
            }
          })
        : 0;

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Tab") return;
      const container = containerRef.current;
      if (!container) return;

      const dialogs = document.querySelectorAll<HTMLElement>(
        '[role="alertdialog"], [role="dialog"][aria-modal="true"]',
      );
      if (dialogs.length > 0) {
        const topmost = dialogs[dialogs.length - 1];
        if (topmost !== container && !topmost.contains(container)) {
          return;
        }
      }

      const focusables = getFocusableElements(container);
      if (focusables.length === 0) {
        event.preventDefault();
        if (!container.hasAttribute("tabindex")) {
          container.tabIndex = -1;
        }
        container.focus({ preventScroll: true });
        return;
      }

      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      const activeEl = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      const inside = Boolean(activeEl && container.contains(activeEl));

      if (event.shiftKey) {
        if (!inside || activeEl === first || activeEl === container) {
          event.preventDefault();
          last.focus({ preventScroll: true });
        }
      } else if (!inside || activeEl === last) {
        event.preventDefault();
        first.focus({ preventScroll: true });
      }
    };

    document.addEventListener("keydown", onKeyDown);

    return () => {
      if (
        frameId &&
        typeof window !== "undefined" &&
        typeof window.cancelAnimationFrame === "function"
      ) {
        window.cancelAnimationFrame(frameId);
      }
      document.removeEventListener("keydown", onKeyDown);

      if (restoreFocusRef.current && previouslyFocused && previouslyFocused.isConnected) {
        const container = containerRef.current;
        const activeEl = document.activeElement;
        const shouldRestore =
          !activeEl ||
          activeEl === document.body ||
          activeEl === document.documentElement ||
          Boolean(container && container.contains(activeEl));
        if (shouldRestore) {
          previouslyFocused.focus({ preventScroll: true });
        }
      }
    };
  }, [containerRef, active]);
}
