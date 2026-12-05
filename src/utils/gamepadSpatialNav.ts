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
  if (el.closest('[hidden], [aria-hidden="true"], [data-gamepad-skip="true"]')) return false;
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
let stickAxisY = 0;
let velPxPerSec = 0;
let holdSeconds = 0;
let subpixelCarry = 0;
let scrollRafId = 0;
let scrollLastTs = 0;
let scrollTarget: HTMLElement | "window" | null = null;
let horizontalScrollTarget: HTMLElement | null = null;
let scrollHorizontal = false;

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
  scrollTarget = null;
  scrollHorizontal = false;
  stickAxisY = 0;
  velPxPerSec = 0;
  holdSeconds = 0;
  subpixelCarry = 0;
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

function applyInstantScrollStep(target: HTMLElement | "window", step: number, horizontal = false): void {
  const options: ScrollToOptions = horizontal
    ? { left: step, behavior: "auto" }
    : { top: step, behavior: "auto" };
  if (target === "window") {
    if (typeof window.scrollBy === "function") {
      try {
        window.scrollBy(options);
      } catch {
        // jsdom does not implement window.scrollBy
      }
    }
    return;
  }
  if (typeof target.scrollBy === "function") {
    try {
      target.scrollBy(options);
    } catch {
      if (horizontal) target.scrollLeft += step;
      else target.scrollTop += step;
    }
  } else {
    if (horizontal) target.scrollLeft += step;
    else target.scrollTop += step;
  }
}

function stepMobileScroll(ts: number): void {
  if (typeof window === "undefined") {
    stopSmoothScroll();
    return;
  }
  const activeTarget = scrollTarget ?? resolveScrollTarget();
  if (scrollHorizontal && (!horizontalScrollTarget ||
    !horizontalScrollTarget.isConnected || !getActiveGamepadScope().contains(horizontalScrollTarget))) {
    stopSmoothScroll();
    return;
  }
  scrollTarget = activeTarget;

  const dtSec =
    scrollLastTs > 0 ? Math.min(0.05, Math.max(0.004, (ts - scrollLastTs) / 1000)) : 1 / 60;
  scrollLastTs = ts;

  if (Math.abs(stickAxisY) > 0.01) {
    if (velPxPerSec !== 0 && Math.sign(velPxPerSec) !== Math.sign(stickAxisY)) {
      holdSeconds = 0;
      velPxPerSec *= 0.25;
    }
    holdSeconds = Math.min(8, holdSeconds + dtSec);
    const mag = Math.abs(stickAxisY);
    const curved = 0.25 * mag + 0.75 * mag * mag;
    const accel = 1 + holdSeconds * 2;
    const targetVel = Math.sign(stickAxisY) * curved * 950 * accel;
    velPxPerSec += (targetVel - velPxPerSec) * (1 - Math.exp(-12 * dtSec));
  } else {
    holdSeconds = 0;
    velPxPerSec *= Math.exp(-5.5 * dtSec);
  }

  const rawMove = velPxPerSec * dtSec + subpixelCarry;
  const wholePx = Math.trunc(rawMove);
  subpixelCarry = rawMove - wholePx;
  if (wholePx !== 0) {
    applyInstantScrollStep(activeTarget, wholePx, scrollHorizontal);
  }

  if (Math.abs(stickAxisY) <= 0.01 && Math.abs(velPxPerSec) < 12) {
    scrollRafId = 0;
    scrollTarget = null;
    velPxPerSec = 0;
    holdSeconds = 0;
    subpixelCarry = 0;
    scrollLastTs = 0;
    return;
  }

  if (typeof window.requestAnimationFrame === "function") {
    scrollRafId = window.requestAnimationFrame(stepMobileScroll);
  } else {
    scrollRafId = 0;
  }
}

/**
 * Drives continuous, mobile-inertia VSync scrolling from the right analog stick (`-1..1`).
 */
export function setRightStickHorizontalTarget(target: HTMLElement | null): void {
  if (horizontalScrollTarget !== target) {
    stopSmoothScroll();
    horizontalScrollTarget = target;
  }
}

export function setRightStickScrollAxes(axisX: number, axisY: number): void {
  if (typeof document === "undefined") return;
  const horizontal = horizontalScrollTarget?.isConnected &&
    getActiveGamepadScope().contains(horizontalScrollTarget) ? horizontalScrollTarget : null;
  if (scrollRafId && (scrollHorizontal !== Boolean(horizontal) ||
    (horizontal && scrollTarget !== horizontal))) stopSmoothScroll();
  const raw = horizontal ? axisX : axisY;
  const clamped = Number.isFinite(raw) ? Math.max(-1, Math.min(1, raw)) : 0;
  const normalized = Math.abs(clamped) < 0.01 ? 0 : clamped;
  stickAxisY = normalized;

  if (normalized === 0 && Math.abs(velPxPerSec) < 12) {
    return;
  }

  if (typeof window === "undefined" || typeof window.requestAnimationFrame !== "function") {
    scrollTarget = horizontal ?? resolveScrollTarget();
    scrollHorizontal = Boolean(horizontal);
    if (normalized !== 0) {
      applyInstantScrollStep(scrollTarget, Math.round(normalized * 36), scrollHorizontal);
    }
    return;
  }

  if (!scrollRafId) {
    scrollTarget = horizontal ?? resolveScrollTarget();
    scrollHorizontal = Boolean(horizontal);
    scrollLastTs = typeof performance !== "undefined" ? performance.now() : Date.now();
    scrollRafId = window.requestAnimationFrame(stepMobileScroll);
  }
}

export function setRightStickScrollAxis(axisY: number): void {
  setRightStickScrollAxes(0, axisY);
}

/**
 * Legacy impulse helper retained for tests/scroll fallbacks; feeds momentum velocity cleanly.
 */
export function scrollActiveScope(deltaY: number): void {
  if (typeof document === "undefined" || !Number.isFinite(deltaY) || deltaY === 0) return;
  const nextTarget = resolveScrollTarget();
  if (scrollHorizontal) stopSmoothScroll();

  if (typeof window === "undefined" || typeof window.requestAnimationFrame !== "function") {
    applyInstantScrollStep(nextTarget, deltaY);
    return;
  }

  scrollTarget = nextTarget;
  const kick = Math.sign(deltaY) * Math.min(900, Math.abs(deltaY) * 6);
  velPxPerSec = Math.max(-2200, Math.min(2200, velPxPerSec + kick));

  if (!scrollRafId) {
    scrollLastTs = typeof performance !== "undefined" ? performance.now() : Date.now();
    scrollRafId = window.requestAnimationFrame(stepMobileScroll);
  }
}
