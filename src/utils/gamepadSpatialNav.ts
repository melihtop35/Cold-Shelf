const FOCUSABLE_SELECTOR = [
  "button:not(:disabled)",
  "a[href]",
  "input:not(:disabled)",
  "select:not(:disabled)",
  "textarea:not(:disabled)",
  '[tabindex]:not([tabindex="-1"])',
].join(", ");

export function getActiveGamepadScope(): HTMLElement {
  if (typeof document === "undefined") {
    throw new Error("getActiveGamepadScope requires a DOM");
  }
  const modals = Array.from(
    document.querySelectorAll<HTMLElement>(
      '[role="alertdialog"], [role="dialog"][aria-modal="true"]',
    ),
  );
  if (modals.length > 0) {
    return modals[modals.length - 1];
  }
  return document.querySelector<HTMLElement>("main") ?? document.body;
}

function isElementVisiblyFocusable(el: HTMLElement, checkLayoutRect: boolean): boolean {
  if (el.hidden) return false;
  if (el.closest('[hidden], [aria-hidden="true"]')) return false;
  if (typeof window !== "undefined" && typeof window.getComputedStyle === "function") {
    const style = window.getComputedStyle(el);
    if (style.display === "none" || style.visibility === "hidden") {
      return false;
    }
  }
  if (checkLayoutRect) {
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 && rect.height <= 0) {
      return false;
    }
  }
  return true;
}

export function getFocusableElements(scope?: HTMLElement): HTMLElement[] {
  if (typeof document === "undefined") return [];
  const root = scope ?? getActiveGamepadScope();
  const candidates = Array.from(root.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR));
  const hasAnyLayout = candidates.some((el) => {
    const r = el.getBoundingClientRect();
    return r.width > 0 || r.height > 0;
  });
  return candidates.filter((el) => isElementVisiblyFocusable(el, hasAnyLayout));
}

let lastFocusMoveAt = -Infinity;
let scrollVelocity = 0;
let scrollRafId = 0;
let scrollLastTs = 0;
let scrollTarget: HTMLElement | "window" | null = null;

/** Cancels active right-stick momentum scrolling before discrete focus moves run. */
export function stopSmoothScroll(): void {
  if (
    scrollRafId &&
    typeof window !== "undefined" &&
    typeof window.cancelAnimationFrame === "function"
  ) {
    window.cancelAnimationFrame(scrollRafId);
  }
  scrollRafId = 0;
  scrollVelocity = 0;
  scrollLastTs = 0;
}

function focusElement(el: HTMLElement): HTMLElement {
  stopSmoothScroll();
  const now = typeof performance !== "undefined" ? performance.now() : Date.now();
  const rapid = now - lastFocusMoveAt < 180;
  lastFocusMoveAt = now;
  el.focus({ preventScroll: true });
  if (typeof el.scrollIntoView === "function") {
    try {
      el.scrollIntoView({
        block: "nearest",
        inline: "nearest",
        behavior: rapid ? "auto" : "smooth",
      });
    } catch {
      // jsdom does not implement scrollIntoView options cleanly in all versions
    }
  }
  return el;
}

export function focusFirstInScope(scope?: HTMLElement): HTMLElement | null {
  const focusables = getFocusableElements(scope);
  if (focusables.length === 0) return null;
  return focusElement(focusables[0]);
}

export function moveSpatialFocus(
  direction: "up" | "down" | "left" | "right",
  scope?: HTMLElement,
): HTMLElement | null {
  const focusables = getFocusableElements(scope);
  if (focusables.length === 0) return null;

  const active =
    typeof document !== "undefined" && document.activeElement instanceof HTMLElement
      ? document.activeElement
      : null;

  const activeIndex = active ? focusables.indexOf(active) : -1;
  if (activeIndex === -1) {
    return focusElement(focusables[0]);
  }

  const current = focusables[activeIndex];
  const curRect = current.getBoundingClientRect();
  const hasLayout = curRect.width > 0 || curRect.height > 0;

  if (hasLayout) {
    const curCx = curRect.left + curRect.width / 2;
    const curCy = curRect.top + curRect.height / 2;

    let best: HTMLElement | null = null;
    let bestScore = Number.POSITIVE_INFINITY;

    for (const cand of focusables) {
      if (cand === current) continue;
      const r = cand.getBoundingClientRect();
      if (r.width <= 0 && r.height <= 0) continue;
      const cx = r.left + r.width / 2;
      const cy = r.top + r.height / 2;
      const dx = cx - curCx;
      const dy = cy - curCy;

      let primary = 0;
      let secondary = 0;
      if (direction === "right") {
        if (dx <= 4) continue;
        primary = dx;
        secondary = Math.abs(dy);
      } else if (direction === "left") {
        if (dx >= -4) continue;
        primary = -dx;
        secondary = Math.abs(dy);
      } else if (direction === "down") {
        if (dy <= 4) continue;
        primary = dy;
        secondary = Math.abs(dx);
      } else {
        if (dy >= -4) continue;
        primary = -dy;
        secondary = Math.abs(dx);
      }

      const score = primary + secondary * 2.5;
      if (score < bestScore) {
        bestScore = score;
        best = cand;
      }
    }

    if (best) {
      return focusElement(best);
    }
  }

  // Fallback to DOM order (handles jsdom and single-axis / wrapping navigation).
  const delta = direction === "right" || direction === "down" ? 1 : -1;
  const nextIndex = (activeIndex + delta + focusables.length) % focusables.length;
  return focusElement(focusables[nextIndex]);
}

export function activateFocusedElement(scope?: HTMLElement): boolean {
  const focusables = getFocusableElements(scope);
  if (focusables.length === 0) return false;

  const active =
    typeof document !== "undefined" && document.activeElement instanceof HTMLElement
      ? document.activeElement
      : null;

  const target = active && focusables.includes(active) ? active : focusElement(focusables[0]);

  if (
    target instanceof HTMLTextAreaElement ||
    target instanceof HTMLSelectElement ||
    (target instanceof HTMLInputElement &&
      !["button", "submit", "reset", "checkbox", "radio"].includes(target.type))
  ) {
    target.focus();
    return true;
  }

  target.click();
  return true;
}

function resolveScrollTarget(): HTMLElement | "window" {
  const scope = getActiveGamepadScope();
  const scrollables = Array.from(scope.querySelectorAll<HTMLElement>("*")).filter((el) => {
    const style = window.getComputedStyle(el);
    const canScroll = style.overflowY === "auto" || style.overflowY === "scroll";
    return canScroll && el.scrollHeight > el.clientHeight + 4;
  });
  return scrollables[0] ?? "window";
}

function applyInstantScrollStep(target: HTMLElement | "window", step: number): void {
  if (target === "window") {
    if (typeof window.scrollBy === "function") {
      try {
        window.scrollBy({ top: step, behavior: "auto" });
      } catch {
        // jsdom does not implement window.scrollBy
      }
    }
    return;
  }
  if (typeof target.scrollBy === "function") {
    try {
      target.scrollBy({ top: step, behavior: "auto" });
    } catch {
      target.scrollTop += step;
    }
  } else {
    target.scrollTop += step;
  }
}

function stepSmoothScroll(ts: number): void {
  if (!scrollTarget || typeof window === "undefined") {
    stopSmoothScroll();
    return;
  }
  const dt = scrollLastTs > 0 ? Math.min(32, Math.max(4, ts - scrollLastTs)) / 16.667 : 1;
  scrollLastTs = ts;
  applyInstantScrollStep(scrollTarget, scrollVelocity * dt);
  scrollVelocity *= Math.pow(0.84, dt);

  if (Math.abs(scrollVelocity) < 0.35 || typeof window.requestAnimationFrame !== "function") {
    stopSmoothScroll();
    return;
  }
  scrollRafId = window.requestAnimationFrame(stepSmoothScroll);
}

/**
 * Feeds silky 60/120fps momentum scrolling from continuous right-stick impulses.
 */
export function scrollActiveScope(deltaY: number): void {
  if (typeof document === "undefined" || !Number.isFinite(deltaY) || deltaY === 0) return;
  const nextTarget = resolveScrollTarget();

  if (typeof window === "undefined" || typeof window.requestAnimationFrame !== "function") {
    applyInstantScrollStep(nextTarget, deltaY);
    return;
  }

  if (
    scrollTarget !== nextTarget ||
    (scrollVelocity !== 0 && Math.sign(scrollVelocity) !== Math.sign(deltaY))
  ) {
    scrollVelocity = 0;
  }
  scrollTarget = nextTarget;

  const targetVel = Math.max(-28, Math.min(28, deltaY * 0.42));
  const wasIdle = Math.abs(scrollVelocity) < 0.5;
  scrollVelocity = wasIdle ? targetVel : scrollVelocity * 0.45 + targetVel * 0.55;

  if (wasIdle) {
    applyInstantScrollStep(nextTarget, scrollVelocity * 0.5);
  }

  if (!scrollRafId) {
    scrollLastTs = typeof performance !== "undefined" ? performance.now() : Date.now();
    scrollRafId = window.requestAnimationFrame(stepSmoothScroll);
  }
}
