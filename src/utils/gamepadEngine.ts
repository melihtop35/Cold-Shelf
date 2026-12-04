import type {
  GamepadActionPayload,
  GamepadStatePayload,
} from "../types/ipc";

export type ControllerFamily = "playstation" | "xbox" | "generic";

export interface GamepadState {
  connectedCount: number;
  hasGamepad: boolean;
  controllerFamily: ControllerFamily;
}

export type GamepadAction =
  | "left"
  | "right"
  | "up"
  | "down"
  | "confirm"
  | "cancel"
  | "secondary"
  | "lb"
  | "rb"
  | "lt"
  | "rt"
  | "menu"
  | "view"
  | "search"
  | "scroll_up"
  | "scroll_down";

export type GamepadActionHandler = (action: GamepadAction) => boolean | void;

interface ActionSubscription {
  id: number;
  priority: number;
  handler: GamepadActionHandler;
}

interface PadSnapshot {
  confirm: boolean;
  cancel: boolean;
  secondary: boolean;
  search: boolean;
  lb: boolean;
  rb: boolean;
  lt: boolean;
  rt: boolean;
  menu: boolean;
  view: boolean;
  up: boolean;
  down: boolean;
  left: boolean;
  right: boolean;
  scroll_up: boolean;
  scroll_down: boolean;
}

const EMPTY_SNAPSHOT: PadSnapshot = {
  confirm: false,
  cancel: false,
  secondary: false,
  search: false,
  lb: false,
  rb: false,
  lt: false,
  rt: false,
  menu: false,
  view: false,
  up: false,
  down: false,
  left: false,
  right: false,
  scroll_up: false,
  scroll_down: false,
};

const VALID_ACTIONS = new Set<GamepadAction>([
  "left",
  "right",
  "up",
  "down",
  "confirm",
  "cancel",
  "secondary",
  "lb",
  "rb",
  "lt",
  "rt",
  "menu",
  "view",
  "search",
  "scroll_up",
  "scroll_down",
]);

const INITIAL_REPEAT_DELAY_MS = 280;
const REPEAT_INTERVAL_MS = 95;
const FAST_REPEAT_AFTER_MS = 850;
const FAST_REPEAT_INTERVAL_MS = 70;
const SCROLL_INTERVAL_MS = 20;
const CROSS_SOURCE_DEDUP_MS = 80;
const XINPUT_LIKE_ID_RE = /\b(xinput|xbox|x-box|standard gamepad)\b/i;
const PLAYSTATION_ID_RE = /(dualsense|dualshock|sony|playstation|054c|wireless controller)/i;
const XBOX_ID_RE = /\b(xinput|xbox|x-box|045e)\b/i;

function isNativeXInputDuplicate(pad: Gamepad): boolean {
  const id = pad.id || "";
  if (PLAYSTATION_ID_RE.test(id)) return false;
  return XINPUT_LIKE_ID_RE.test(id);
}

export function detectControllerFamily(
  webPads: Gamepad[],
  nativeCount: number,
): ControllerFamily {
  for (const pad of webPads) {
    if (PLAYSTATION_ID_RE.test(pad.id || "")) {
      return "playstation";
    }
  }
  if (nativeCount > 0) {
    return "xbox";
  }
  for (const pad of webPads) {
    if (XBOX_ID_RE.test(pad.id || "")) {
      return "xbox";
    }
  }
  if (webPads.length > 0) {
    return "generic";
  }
  return "xbox";
}

function decodeHatAxis(value: number): Pick<PadSnapshot, "up" | "down" | "left" | "right"> {
  // Standard DirectInput POV hat encoding on axes[9]:
  // -1.0 = Up, -0.714 = Up-Right, -0.429 = Right, -0.143 = Down-Right,
  // 0.143 = Down, 0.429 = Down-Left, 0.714 = Left, 1.0 = Up-Left, >1.1 = centered.
  if (!Number.isFinite(value) || value > 1.05 || value < -1.05) {
    return { up: false, down: false, left: false, right: false };
  }
  const eps = 0.18;
  const near = (target: number) => Math.abs(value - target) <= eps;
  const up = near(-1.0) || near(-0.714) || near(1.0);
  const right = near(-0.714) || near(-0.429) || near(-0.143);
  const down = near(-0.143) || near(0.143) || near(0.429);
  const left = near(0.429) || near(0.714) || near(1.0);
  return { up, down, left, right };
}

function readWebGamepads(): Gamepad[] {
  if (typeof navigator === "undefined" || typeof navigator.getGamepads !== "function") {
    return [];
  }
  return Array.from(navigator.getGamepads()).filter(
    (pad): pad is Gamepad => pad !== null && pad.connected,
  );
}

function decodeWebGamepad(pad: Gamepad): PadSnapshot {
  const axisX = pad.axes[0] ?? 0;
  const axisY = pad.axes[1] ?? 0;
  const rightAxisY = pad.axes[3] ?? 0;
  const absX = Math.abs(axisX);
  const absY = Math.abs(axisY);
  const stickHoriz = absX > 0.45 && absX > absY * 1.15;
  const stickVert = absY > 0.45 && !stickHoriz;
  const hat =
    pad.mapping !== "standard" && pad.axes.length >= 10
      ? decodeHatAxis(pad.axes[9] ?? 2)
      : { up: false, down: false, left: false, right: false };

  return {
    confirm: Boolean(pad.buttons[0]?.pressed),
    cancel: Boolean(pad.buttons[1]?.pressed),
    secondary: Boolean(pad.buttons[2]?.pressed),
    search: Boolean(pad.buttons[3]?.pressed),
    lb: Boolean(pad.buttons[4]?.pressed),
    rb: Boolean(pad.buttons[5]?.pressed),
    lt: Boolean(pad.buttons[6]?.pressed) || (pad.buttons[6]?.value ?? 0) > 0.55,
    rt: Boolean(pad.buttons[7]?.pressed) || (pad.buttons[7]?.value ?? 0) > 0.55,
    view: Boolean(pad.buttons[8]?.pressed),
    menu: Boolean(pad.buttons[9]?.pressed),
    left: Boolean(pad.buttons[14]?.pressed) || hat.left || (stickHoriz && axisX < -0.45),
    right: Boolean(pad.buttons[15]?.pressed) || hat.right || (stickHoriz && axisX > 0.45),
    up: Boolean(pad.buttons[12]?.pressed) || hat.up || (stickVert && axisY < -0.45),
    down: Boolean(pad.buttons[13]?.pressed) || hat.down || (stickVert && axisY > 0.45),
    scroll_up: rightAxisY < -0.28,
    scroll_down: rightAxisY > 0.28,
  };
}

class GamepadEngine {
  private nextId = 1;
  private actionSubs: ActionSubscription[] = [];
  private stateSubs = new Set<(state: GamepadState) => void>();
  private activitySubs = new Set<() => void>();

  private running = false;
  private nativeCount = 0;
  private webCount = 0;
  private controllerFamily: ControllerFamily = "xbox";
  private rafId = 0;
  private discoveryTimerId: number | null = null;

  private prevWebSnapshot: PadSnapshot = { ...EMPTY_SNAPSHOT };
  private dirHeldSinceMs: [number | null, number | null, number | null, number | null] = [
    null,
    null,
    null,
    null,
  ];
  private dirLastRepeatMs: [number, number, number, number] = [0, 0, 0, 0];
  private lastScrollMs = 0;
  private lastDispatchedByAction = new Map<GamepadAction, { source: "native" | "web"; at: number }>();

  getState(): GamepadState {
    const connectedCount = Math.max(this.nativeCount, this.webCount);
    return {
      connectedCount,
      hasGamepad: connectedCount > 0,
      controllerFamily: this.controllerFamily,
    };
  }

  getWebRumblePads(): Gamepad[] {
    const pads = readWebGamepads();
    if (this.nativeCount > 0) {
      return pads.filter((pad) => !isNativeXInputDuplicate(pad));
    }
    return pads;
  }

  setNativeState(payload: GamepadStatePayload | null | undefined): void {
    const next = Math.max(0, payload?.connectedCount ?? 0);
    const nextFamily = detectControllerFamily(readWebGamepads(), next);
    if (next !== this.nativeCount || nextFamily !== this.controllerFamily) {
      this.nativeCount = next;
      this.controllerFamily = nextFamily;
      this.emitState();
    }
  }

  handleNativeAction(payload: GamepadActionPayload | null | undefined): void {
    if (!payload || !VALID_ACTIONS.has(payload.action as GamepadAction)) {
      return;
    }
    if (this.nativeCount === 0) {
      this.nativeCount = 1;
      this.controllerFamily = detectControllerFamily(readWebGamepads(), 1);
      this.emitState();
    }
    this.dispatchAction(payload.action as GamepadAction, "native");
  }

  subscribeAction(handler: GamepadActionHandler, priority = 0): () => void {
    const sub: ActionSubscription = { id: this.nextId++, priority, handler };
    this.actionSubs.push(sub);
    this.actionSubs.sort((a, b) => b.priority - a.priority || b.id - a.id);
    this.ensureStarted();
    return () => {
      this.actionSubs = this.actionSubs.filter((s) => s.id !== sub.id);
      this.maybeStop();
    };
  }

  subscribeState(listener: (state: GamepadState) => void): () => void {
    this.stateSubs.add(listener);
    this.ensureStarted();
    listener(this.getState());
    return () => {
      this.stateSubs.delete(listener);
      this.maybeStop();
    };
  }

  subscribeActivity(listener: () => void): () => void {
    this.activitySubs.add(listener);
    this.ensureStarted();
    return () => {
      this.activitySubs.delete(listener);
      this.maybeStop();
    };
  }

  private emitState() {
    const state = this.getState();
    for (const listener of this.stateSubs) {
      listener(state);
    }
  }

  private notifyActivity() {
    for (const listener of this.activitySubs) {
      listener();
    }
  }

  private dispatchAction(action: GamepadAction, source: "native" | "web") {
    const now = typeof performance !== "undefined" ? performance.now() : Date.now();
    const prev = this.lastDispatchedByAction.get(action);
    if (prev && prev.source !== source && now - prev.at < CROSS_SOURCE_DEDUP_MS) {
      return;
    }
    this.lastDispatchedByAction.set(action, { source, at: now });
    this.notifyActivity();

    const snapshot = [...this.actionSubs];
    for (const sub of snapshot) {
      const handled = sub.handler(action);
      if (handled === true) {
        break;
      }
    }
  }

  private syncWebCount = () => {
    const pads = readWebGamepads();
    const next = pads.length;
    const nextFamily = detectControllerFamily(pads, this.nativeCount);
    if (next !== this.webCount || nextFamily !== this.controllerFamily) {
      this.webCount = next;
      this.controllerFamily = nextFamily;
      this.emitState();
    }
    if (next > 0) {
      this.startWebPolling();
    } else {
      this.stopWebPolling();
      this.clearWebHoldState();
    }
  };

  private clearWebHoldState() {
    this.prevWebSnapshot = { ...EMPTY_SNAPSHOT };
    this.dirHeldSinceMs = [null, null, null, null];
    this.dirLastRepeatMs = [0, 0, 0, 0];
    this.lastScrollMs = 0;
  }

  private pollWebFrame = (ts: number) => {
    if (!this.running || (typeof document !== "undefined" && document.visibilityState === "hidden")) {
      this.rafId = 0;
      return;
    }

    const pads = readWebGamepads();
    const nextFamily = detectControllerFamily(pads, this.nativeCount);
    if (pads.length !== this.webCount || nextFamily !== this.controllerFamily) {
      this.webCount = pads.length;
      this.controllerFamily = nextFamily;
      this.emitState();
    }
    if (pads.length === 0) {
      this.rafId = 0;
      this.clearWebHoldState();
      return;
    }

    // When native XInput is connected, skip XInput-compatible Web Gamepads to prevent duplicate input,
    // while keeping non-XInput pads (PlayStation, Switch, DirectInput) active.
    const activePads =
      this.nativeCount > 0
        ? pads.filter((pad) => !isNativeXInputDuplicate(pad))
        : pads;

    if (activePads.length > 0) {
      const merged: PadSnapshot = { ...EMPTY_SNAPSHOT };
      for (const pad of activePads) {
        const dec = decodeWebGamepad(pad);
        merged.confirm ||= dec.confirm;
        merged.cancel ||= dec.cancel;
        merged.secondary ||= dec.secondary;
        merged.search ||= dec.search;
        merged.lb ||= dec.lb;
        merged.rb ||= dec.rb;
        merged.lt ||= dec.lt;
        merged.rt ||= dec.rt;
        merged.menu ||= dec.menu;
        merged.view ||= dec.view;
        merged.up ||= dec.up;
        merged.down ||= dec.down;
        merged.left ||= dec.left;
        merged.right ||= dec.right;
        merged.scroll_up ||= dec.scroll_up;
        merged.scroll_down ||= dec.scroll_down;
      }

      if (merged.lb && !this.prevWebSnapshot.lb) this.dispatchAction("lb", "web");
      if (merged.rb && !this.prevWebSnapshot.rb) this.dispatchAction("rb", "web");
      if (merged.lt && !this.prevWebSnapshot.lt) this.dispatchAction("lt", "web");
      if (merged.rt && !this.prevWebSnapshot.rt) this.dispatchAction("rt", "web");
      if (merged.menu && !this.prevWebSnapshot.menu) this.dispatchAction("menu", "web");
      if (merged.view && !this.prevWebSnapshot.view) this.dispatchAction("view", "web");
      if (merged.secondary && !this.prevWebSnapshot.secondary) this.dispatchAction("secondary", "web");
      if (merged.search && !this.prevWebSnapshot.search) this.dispatchAction("search", "web");
      if (merged.confirm && !this.prevWebSnapshot.confirm) this.dispatchAction("confirm", "web");
      if (merged.cancel && !this.prevWebSnapshot.cancel) this.dispatchAction("cancel", "web");

      const dirs: Array<[boolean, "left" | "right" | "up" | "down"]> = [
        [merged.left, "left"],
        [merged.right, "right"],
        [merged.up, "up"],
        [merged.down, "down"],
      ];
      for (let i = 0; i < dirs.length; i += 1) {
        const [pressed, dirName] = dirs[i];
        if (pressed) {
          const heldSince = this.dirHeldSinceMs[i];
          if (heldSince === null) {
            this.dirHeldSinceMs[i] = ts;
            this.dirLastRepeatMs[i] = ts;
            this.dispatchAction(dirName, "web");
          } else {
            const heldFor = ts - heldSince;
            const interval =
              heldFor >= FAST_REPEAT_AFTER_MS ? FAST_REPEAT_INTERVAL_MS : REPEAT_INTERVAL_MS;
            if (
              heldFor >= INITIAL_REPEAT_DELAY_MS &&
              ts - this.dirLastRepeatMs[i] >= interval
            ) {
              this.dirLastRepeatMs[i] = ts;
              this.dispatchAction(dirName, "web");
            }
          }
        } else {
          this.dirHeldSinceMs[i] = null;
          this.dirLastRepeatMs[i] = 0;
        }
      }

      if ((merged.scroll_up || merged.scroll_down) && ts - this.lastScrollMs >= SCROLL_INTERVAL_MS) {
        this.lastScrollMs = ts;
        this.dispatchAction(merged.scroll_up ? "scroll_up" : "scroll_down", "web");
      }

      this.prevWebSnapshot = merged;
    } else {
      this.clearWebHoldState();
    }

    this.rafId = window.requestAnimationFrame(this.pollWebFrame);
  };

  private startWebPolling() {
    if (!this.running || this.rafId || typeof window === "undefined") return;
    if (typeof window.requestAnimationFrame !== "function") return;
    if (typeof document !== "undefined" && document.visibilityState === "hidden") return;
    this.rafId = window.requestAnimationFrame(this.pollWebFrame);
  }

  private stopWebPolling() {
    if (this.rafId && typeof window !== "undefined" && typeof window.cancelAnimationFrame === "function") {
      window.cancelAnimationFrame(this.rafId);
    }
    this.rafId = 0;
  }

  private onVisibilityChange = () => {
    if (typeof document === "undefined") return;
    if (document.visibilityState === "hidden") {
      this.stopWebPolling();
      this.clearWebHoldState();
    } else {
      this.syncWebCount();
    }
  };

  private ensureStarted() {
    if (this.running || typeof window === "undefined") return;
    this.running = true;

    window.addEventListener("gamepadconnected", this.syncWebCount);
    window.addEventListener("gamepaddisconnected", this.syncWebCount);
    if (typeof document !== "undefined") {
      document.addEventListener("visibilitychange", this.onVisibilityChange);
    }

    this.syncWebCount();

    // Discovery timer catches already-connected controllers when WebView2 omits `gamepadconnected`.
    this.discoveryTimerId = window.setInterval(() => {
      if (typeof document !== "undefined" && document.visibilityState === "hidden") {
        return;
      }
      if (this.webCount === 0) {
        this.syncWebCount();
      }
    }, 500);
  }

  private maybeStop() {
    if (
      this.actionSubs.length === 0 &&
      this.stateSubs.size === 0 &&
      this.activitySubs.size === 0
    ) {
      this.stop();
    }
  }

  stop() {
    if (!this.running) return;
    this.running = false;
    this.stopWebPolling();
    this.clearWebHoldState();
    this.lastDispatchedByAction.clear();

    if (this.discoveryTimerId !== null && typeof window !== "undefined") {
      window.clearInterval(this.discoveryTimerId);
      this.discoveryTimerId = null;
    }
    if (typeof window !== "undefined") {
      window.removeEventListener("gamepadconnected", this.syncWebCount);
      window.removeEventListener("gamepaddisconnected", this.syncWebCount);
    }
    if (typeof document !== "undefined") {
      document.removeEventListener("visibilitychange", this.onVisibilityChange);
    }
    this.nativeCount = 0;
    this.webCount = 0;
    this.controllerFamily = "xbox";
  }
}

export const gamepadEngine = new GamepadEngine();

export function resetGamepadEngineForTests(): void {
  gamepadEngine.stop();
}
