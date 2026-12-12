import type {
  GamepadActionPayload,
  GamepadScrollPayload,
  GamepadStatePayload,
} from "../types/ipc";
import { setRightStickScrollAxes } from "./gamepadSpatialNav";

export type ControllerFamily = "playstation" | "xbox" | "generic";

export interface GamepadState {
  connectedCount: number;
  hasGamepad: boolean;
  controllerFamily: ControllerFamily;
  hasNonStandardMapping: boolean;
  controllerLabel: string | null;
}

export type GamepadAction =
  | "left"
  | "right"
  | "up"
  | "down"
  | "dpad_left"
  | "dpad_right"
  | "dpad_up"
  | "dpad_down"
  | "dpad_down_repeat"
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
  dpad_up: boolean;
  dpad_down: boolean;
  dpad_left: boolean;
  dpad_right: boolean;
  rightAxisX: number;
  rightAxisY: number;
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
  dpad_up: false,
  dpad_down: false,
  dpad_left: false,
  dpad_right: false,
  rightAxisX: 0,
  rightAxisY: 0,
};

const VALID_ACTIONS = new Set<GamepadAction>([
  "left",
  "right",
  "up",
  "down",
  "dpad_left",
  "dpad_right",
  "dpad_up",
  "dpad_down",
  "dpad_down_repeat",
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

const DPAD_FALLBACK: Partial<Record<GamepadAction, GamepadAction>> = {
  dpad_left: "left",
  dpad_right: "right",
  dpad_up: "up",
  dpad_down: "down",
  dpad_down_repeat: "down",
};

const INITIAL_REPEAT_DELAY_MS = 280;
const REPEAT_INTERVAL_MS = 95;
const FAST_REPEAT_AFTER_MS = 850;
const FAST_REPEAT_INTERVAL_MS = 70;
const DPAD_REPEAT_INTERVAL_MS = 110;
const CROSS_SOURCE_DEDUP_MS = 80;
const XINPUT_LIKE_ID_RE = /\b(xinput|xbox|x-box|standard gamepad)\b/i;
const PLAYSTATION_ID_RE = /(dualsense|dualshock|sony|playstation|054c|wireless controller)/i;
const STEAM_DECK_ID_RE = /(steam deck|steam virtual gamepad|valve|28de)/i;
const NINTENDO_ID_RE = /(nintendo|pro controller|joy-con|057e)/i;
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
  for (const pad of webPads) {
    if (STEAM_DECK_ID_RE.test(pad.id || "")) {
      return "xbox";
    }
  }
  for (const pad of webPads) {
    if (NINTENDO_ID_RE.test(pad.id || "")) {
      return "generic";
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

function summarizeControllerLabel(webPads: Gamepad[], nativeCount: number): string | null {
  const firstNamed = webPads.find((pad) => pad.id && pad.id.trim().length > 0);
  if (firstNamed) {
    const trimmed = firstNamed.id.trim();
    return trimmed.length > 80 ? `${trimmed.slice(0, 77)}...` : trimmed;
  }
  if (nativeCount > 0) {
    return "XInput";
  }
  return null;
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

function normalizeAnalogAxis(raw: number, deadzone: number): number {
  if (!Number.isFinite(raw)) return 0;
  const abs = Math.abs(raw);
  if (abs <= deadzone) return 0;
  const mag = Math.min(1, (abs - deadzone) / (1 - deadzone));
  return raw < 0 ? -mag : mag;
}

function decodeWebGamepad(pad: Gamepad): PadSnapshot {
  const axisX = pad.axes[0] ?? 0;
  const axisY = pad.axes[1] ?? 0;
  const rawRightAxisY = pad.axes[3] ?? 0;
  const rawRightAxisX = pad.axes[2] ?? 0;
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
    left: stickHoriz && axisX < -0.45,
    right: stickHoriz && axisX > 0.45,
    up: stickVert && axisY < -0.45,
    down: stickVert && axisY > 0.45,
    dpad_left: Boolean(pad.buttons[14]?.pressed) || hat.left,
    dpad_right: Boolean(pad.buttons[15]?.pressed) || hat.right,
    dpad_up: Boolean(pad.buttons[12]?.pressed) || hat.up,
    dpad_down: Boolean(pad.buttons[13]?.pressed) || hat.down,
    rightAxisX: normalizeAnalogAxis(rawRightAxisX, 0.16),
    rightAxisY: normalizeAnalogAxis(rawRightAxisY, 0.16),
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
  private hasNonStandardMapping = false;
  private controllerLabel: string | null = null;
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
  private dpadHeldSinceMs: [number | null, number | null, number | null, number | null] = [
    null,
    null,
    null,
    null,
  ];
  private dpadLastRepeatMs: [number, number, number, number] = [0, 0, 0, 0];
  private lastNativeScrollAxisX = 0;
  private lastNativeScrollAxisY = 0;
  private lastDispatchedByAction = new Map<GamepadAction, { source: "native" | "web"; at: number }>();

  getState(): GamepadState {
    const connectedCount = Math.max(this.nativeCount, this.webCount);
    return {
      connectedCount,
      hasGamepad: connectedCount > 0,
      controllerFamily: this.controllerFamily,
      hasNonStandardMapping: this.hasNonStandardMapping,
      controllerLabel: this.controllerLabel,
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
    const pads = readWebGamepads();
    const nextFamily = detectControllerFamily(pads, next);
    const nextNonStandard = pads.some((p) => p.mapping !== "standard");
    const nextLabel = summarizeControllerLabel(pads, next);
    if (
      next !== this.nativeCount ||
      nextFamily !== this.controllerFamily ||
      nextNonStandard !== this.hasNonStandardMapping ||
      nextLabel !== this.controllerLabel
    ) {
      this.nativeCount = next;
      this.controllerFamily = nextFamily;
      this.hasNonStandardMapping = nextNonStandard;
      this.controllerLabel = nextLabel;
      this.emitState();
    }
  }

  handleNativeAction(payload: GamepadActionPayload | null | undefined): void {
    if (!payload || !VALID_ACTIONS.has(payload.action as GamepadAction)) {
      return;
    }
    if (this.nativeCount === 0) {
      this.nativeCount = 1;
      const pads = readWebGamepads();
      this.controllerFamily = detectControllerFamily(pads, 1);
      this.hasNonStandardMapping = pads.some((p) => p.mapping !== "standard");
      this.controllerLabel = summarizeControllerLabel(pads, 1);
      this.emitState();
    }
    this.dispatchAction(payload.action as GamepadAction, "native");
  }

  handleNativeScroll(payload: GamepadScrollPayload | null | undefined): void {
    const rawX = payload?.axisX ?? 0;
    const rawY = payload?.axisY ?? 0;
    const axisX = Number.isFinite(rawX) ? Math.max(-1, Math.min(1, rawX)) : 0;
    const axisY = Number.isFinite(rawY) ? Math.max(-1, Math.min(1, rawY)) : 0;
    this.lastNativeScrollAxisX = axisX;
    this.lastNativeScrollAxisY = axisY;
    if (Math.abs(axisX) > 0.01 || Math.abs(axisY) > 0.01) {
      if (this.nativeCount === 0) {
        this.nativeCount = 1;
        const pads = readWebGamepads();
        this.controllerFamily = detectControllerFamily(pads, 1);
        this.hasNonStandardMapping = pads.some((p) => p.mapping !== "standard");
        this.controllerLabel = summarizeControllerLabel(pads, 1);
        this.emitState();
      }
      this.notifyActivity();
    }
    setRightStickScrollAxes(
      Math.abs(axisX) > 0.01 ? axisX : this.prevWebSnapshot.rightAxisX,
      Math.abs(axisY) > 0.01 ? axisY : this.prevWebSnapshot.rightAxisY,
    );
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
        return;
      }
    }

    const fallback = DPAD_FALLBACK[action];
    if (fallback) {
      for (const sub of snapshot) {
        const handled = sub.handler(fallback);
        if (handled === true) {
          return;
        }
      }
    }
  }

  private syncWebCount = () => {
    const pads = readWebGamepads();
    const next = pads.length;
    const nextFamily = detectControllerFamily(pads, this.nativeCount);
    const nextNonStandard = pads.some((p) => p.mapping !== "standard");
    const nextLabel = summarizeControllerLabel(pads, this.nativeCount);
    if (
      next !== this.webCount ||
      nextFamily !== this.controllerFamily ||
      nextNonStandard !== this.hasNonStandardMapping ||
      nextLabel !== this.controllerLabel
    ) {
      this.webCount = next;
      this.controllerFamily = nextFamily;
      this.hasNonStandardMapping = nextNonStandard;
      this.controllerLabel = nextLabel;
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
    this.dpadHeldSinceMs = [null, null, null, null];
    this.dpadLastRepeatMs = [0, 0, 0, 0];
    setRightStickScrollAxes(this.lastNativeScrollAxisX, this.lastNativeScrollAxisY);
  }

  private stepDirectionRepeats(
    heldSinceArr: [number | null, number | null, number | null, number | null],
    lastRepeatArr: [number, number, number, number],
    entries: Array<[boolean, GamepadAction]>,
    ts: number,
    baseInterval: number,
    fastAfterMs: number | null,
    fastInterval: number,
  ) {
    for (let i = 0; i < entries.length; i += 1) {
      const [pressed, dirName] = entries[i];
      if (pressed) {
        const heldSince = heldSinceArr[i];
        if (heldSince === null) {
          heldSinceArr[i] = ts;
          lastRepeatArr[i] = ts;
          this.dispatchAction(dirName, "web");
        } else {
          const heldFor = ts - heldSince;
          const interval =
            fastAfterMs !== null && heldFor >= fastAfterMs ? fastInterval : baseInterval;
          if (heldFor >= INITIAL_REPEAT_DELAY_MS && ts - lastRepeatArr[i] >= interval) {
            lastRepeatArr[i] = ts;
            this.dispatchAction(dirName === "dpad_down" ? "dpad_down_repeat" : dirName, "web");
          }
        }
      } else {
        heldSinceArr[i] = null;
        lastRepeatArr[i] = 0;
      }
    }
  }

  private pollWebFrame = (ts: number) => {
    if (!this.running || (typeof document !== "undefined" && document.visibilityState === "hidden")) {
      this.rafId = 0;
      return;
    }

    const pads = readWebGamepads();
    const nextFamily = detectControllerFamily(pads, this.nativeCount);
    const nextNonStandard = pads.some((p) => p.mapping !== "standard");
    const nextLabel = summarizeControllerLabel(pads, this.nativeCount);
    if (
      pads.length !== this.webCount ||
      nextFamily !== this.controllerFamily ||
      nextNonStandard !== this.hasNonStandardMapping ||
      nextLabel !== this.controllerLabel
    ) {
      this.webCount = pads.length;
      this.controllerFamily = nextFamily;
      this.hasNonStandardMapping = nextNonStandard;
      this.controllerLabel = nextLabel;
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
        merged.dpad_up ||= dec.dpad_up;
        merged.dpad_down ||= dec.dpad_down;
        merged.dpad_left ||= dec.dpad_left;
        merged.dpad_right ||= dec.dpad_right;
        if (Math.abs(dec.rightAxisX) > Math.abs(merged.rightAxisX)) {
          merged.rightAxisX = dec.rightAxisX;
        }
        if (Math.abs(dec.rightAxisY) > Math.abs(merged.rightAxisY)) {
          merged.rightAxisY = dec.rightAxisY;
        }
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

      this.stepDirectionRepeats(
        this.dirHeldSinceMs,
        this.dirLastRepeatMs,
        [
          [merged.left, "left"],
          [merged.right, "right"],
          [merged.up, "up"],
          [merged.down, "down"],
        ],
        ts,
        REPEAT_INTERVAL_MS,
        FAST_REPEAT_AFTER_MS,
        FAST_REPEAT_INTERVAL_MS,
      );

      this.stepDirectionRepeats(
        this.dpadHeldSinceMs,
        this.dpadLastRepeatMs,
        [
          [merged.dpad_left, "dpad_left"],
          [merged.dpad_right, "dpad_right"],
          [merged.dpad_up, "dpad_up"],
          [merged.dpad_down, "dpad_down"],
        ],
        ts,
        DPAD_REPEAT_INTERVAL_MS,
        null,
        DPAD_REPEAT_INTERVAL_MS,
      );

      if (Math.abs(merged.rightAxisX) > 0.01 || Math.abs(merged.rightAxisY) > 0.01) {
        this.notifyActivity();
      }
      setRightStickScrollAxes(
        Math.abs(this.lastNativeScrollAxisX) > 0.01 ? this.lastNativeScrollAxisX : merged.rightAxisX,
        Math.abs(this.lastNativeScrollAxisY) > 0.01 ? this.lastNativeScrollAxisY : merged.rightAxisY,
      );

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
    this.hasNonStandardMapping = false;
    this.controllerLabel = null;
    this.lastNativeScrollAxisX = 0;
    this.lastNativeScrollAxisY = 0;
    setRightStickScrollAxes(0, 0);
  }
}

export const gamepadEngine = new GamepadEngine();

export function resetGamepadEngineForTests(): void {
  gamepadEngine.stop();
}
