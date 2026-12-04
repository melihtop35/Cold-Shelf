export type UiSoundCue =
  | "focus_tick"
  | "tab_switch"
  | "confirm"
  | "cancel"
  | "view_switch"
  | "boundary_bump"
  | "console_enter"
  | "console_exit"
  | "action_complete"
  | "media_lock_in"
  | "warning";

export interface UiSoundOptions {
  enabled?: boolean;
  volume?: number;
  softened?: boolean;
}

type AudioCtxCtor = new () => AudioContext;

let sharedCtx: AudioContext | null = null;
let masterBus: { filter: BiquadFilterNode; gain: GainNode } | null = null;

function ensureAudioPipeline(): { ctx: AudioContext; destination: AudioNode } | null {
  if (typeof window === "undefined") return null;
  const win = window as unknown as {
    AudioContext?: AudioCtxCtor;
    webkitAudioContext?: AudioCtxCtor;
  };
  const Ctor = win.AudioContext ?? win.webkitAudioContext;
  if (!Ctor) return null;

  try {
    if (!sharedCtx || sharedCtx.state === "closed") {
      sharedCtx = new Ctor();
      masterBus = null;
    }
    if (sharedCtx.state === "suspended" && typeof sharedCtx.resume === "function") {
      void sharedCtx.resume().catch(() => {});
    }
    if (!masterBus && typeof sharedCtx.createBiquadFilter === "function") {
      const filter = sharedCtx.createBiquadFilter();
      filter.type = "lowpass";
      filter.frequency.value = 4600;
      filter.Q.value = 0.7;
      const gain = sharedCtx.createGain();
      gain.gain.value = 1;

      if (typeof sharedCtx.createDynamicsCompressor === "function") {
        const compressor = sharedCtx.createDynamicsCompressor();
        compressor.threshold.value = -12;
        compressor.knee.value = 18;
        compressor.ratio.value = 4;
        compressor.attack.value = 0.003;
        compressor.release.value = 0.12;
        filter.connect(compressor);
        compressor.connect(gain);
      } else {
        filter.connect(gain);
      }

      gain.connect(sharedCtx.destination);
      masterBus = { filter, gain };
    }
    return {
      ctx: sharedCtx,
      destination: masterBus ? masterBus.filter : sharedCtx.destination,
    };
  } catch {
    return null;
  }
}

function scheduleTone(
  ctx: AudioContext,
  destination: AudioNode,
  params: {
    type: OscillatorType;
    startFreq: number;
    endFreq?: number;
    delay?: number;
    duration: number;
    peakGain: number;
    attack?: number;
  },
): void {
  const startAt = ctx.currentTime + (params.delay ?? 0);
  const attack = Math.min(params.attack ?? 0.008, params.duration * 0.4);
  const osc = ctx.createOscillator();
  const gain = ctx.createGain();
  osc.type = params.type;
  osc.frequency.setValueAtTime(params.startFreq, startAt);
  if (params.endFreq && params.endFreq !== params.startFreq) {
    osc.frequency.exponentialRampToValueAtTime(Math.max(20, params.endFreq), startAt + params.duration);
  }
  gain.gain.setValueAtTime(0.0001, startAt);
  gain.gain.linearRampToValueAtTime(Math.max(0.0005, params.peakGain), startAt + attack);
  gain.gain.exponentialRampToValueAtTime(0.0001, startAt + params.duration);
  osc.connect(gain);
  gain.connect(destination);
  osc.start(startAt);
  osc.stop(startAt + params.duration + 0.015);
}

/**
 * Plays a fatigue-free procedural ColdShelf hardware audio cue using a single shared AudioContext.
 */
export function playUiSound(cue: UiSoundCue, options?: UiSoundOptions): void {
  if (options?.enabled === false) return;
  const rawVol = options?.volume ?? 0.5;
  const clampedVol = Number.isFinite(rawVol) ? Math.max(0, Math.min(1, rawVol)) : 0.5;
  if (clampedVol <= 0.01) return;

  const pipeline = ensureAudioPipeline();
  if (!pipeline) return;

  const scale = clampedVol * (options?.softened ? 0.58 : 1.0);
  const { ctx, destination } = pipeline;

  try {
    switch (cue) {
      case "focus_tick":
        scheduleTone(ctx, destination, {
          type: "sine",
          startFreq: 480,
          endFreq: 640,
          duration: 0.044,
          peakGain: 0.22 * scale,
          attack: 0.004,
        });
        break;
      case "tab_switch":
        scheduleTone(ctx, destination, {
          type: "triangle",
          startFreq: 310,
          endFreq: 470,
          duration: 0.072,
          peakGain: 0.26 * scale,
        });
        break;
      case "confirm":
        scheduleTone(ctx, destination, {
          type: "sine",
          startFreq: 440,
          endFreq: 554.37,
          duration: 0.095,
          peakGain: 0.3 * scale,
        });
        scheduleTone(ctx, destination, {
          type: "sine",
          startFreq: 659.25,
          delay: 0.032,
          duration: 0.115,
          peakGain: 0.24 * scale,
        });
        break;
      case "cancel":
        scheduleTone(ctx, destination, {
          type: "sine",
          startFreq: 420,
          endFreq: 270,
          duration: 0.08,
          peakGain: 0.26 * scale,
        });
        break;
      case "view_switch":
        scheduleTone(ctx, destination, {
          type: "triangle",
          startFreq: 240,
          endFreq: 165,
          duration: 0.05,
          peakGain: 0.28 * scale,
          attack: 0.004,
        });
        scheduleTone(ctx, destination, {
          type: "sine",
          startFreq: 587.33,
          delay: 0.03,
          duration: 0.09,
          peakGain: 0.22 * scale,
        });
        break;
      case "boundary_bump":
        scheduleTone(ctx, destination, {
          type: "triangle",
          startFreq: 135,
          endFreq: 88,
          duration: 0.058,
          peakGain: 0.24 * scale,
          attack: 0.004,
        });
        break;
      case "console_enter":
        scheduleTone(ctx, destination, {
          type: "sine",
          startFreq: 261.63,
          duration: 0.24,
          peakGain: 0.26 * scale,
          attack: 0.015,
        });
        scheduleTone(ctx, destination, {
          type: "sine",
          startFreq: 392.0,
          delay: 0.06,
          duration: 0.28,
          peakGain: 0.24 * scale,
          attack: 0.015,
        });
        scheduleTone(ctx, destination, {
          type: "sine",
          startFreq: 523.25,
          delay: 0.12,
          duration: 0.34,
          peakGain: 0.22 * scale,
          attack: 0.015,
        });
        break;
      case "console_exit":
        scheduleTone(ctx, destination, {
          type: "sine",
          startFreq: 440,
          endFreq: 293.66,
          duration: 0.16,
          peakGain: 0.24 * scale,
        });
        break;
      case "action_complete":
        scheduleTone(ctx, destination, {
          type: "sine",
          startFreq: 523.25,
          duration: 0.14,
          peakGain: 0.28 * scale,
        });
        scheduleTone(ctx, destination, {
          type: "sine",
          startFreq: 659.25,
          delay: 0.07,
          duration: 0.2,
          peakGain: 0.3 * scale,
        });
        scheduleTone(ctx, destination, {
          type: "sine",
          startFreq: 783.99,
          delay: 0.14,
          duration: 0.28,
          peakGain: 0.26 * scale,
        });
        break;
      case "media_lock_in":
        scheduleTone(ctx, destination, {
          type: "triangle",
          startFreq: 160,
          endFreq: 55,
          duration: 0.072,
          peakGain: 0.38 * scale,
          attack: 0.004,
        });
        scheduleTone(ctx, destination, {
          type: "sine",
          startFreq: 523.25,
          delay: 0.07,
          duration: 0.32,
          peakGain: 0.28 * scale,
          attack: 0.02,
        });
        scheduleTone(ctx, destination, {
          type: "sine",
          startFreq: 659.25,
          delay: 0.125,
          duration: 0.34,
          peakGain: 0.28 * scale,
          attack: 0.02,
        });
        break;
      case "warning":
        scheduleTone(ctx, destination, {
          type: "triangle",
          startFreq: 220,
          endFreq: 185,
          duration: 0.11,
          peakGain: 0.28 * scale,
        });
        break;
    }
  } catch {
    // Ignore transient Web Audio API errors cleanly
  }
}

export function playMediaLockInSound(enabled: boolean): void {
  playUiSound("media_lock_in", { enabled });
}

export function playConsoleSelectSound(enabled: boolean): void {
  playUiSound("focus_tick", { enabled });
}

export function resetSoundFxForTests(): void {
  if (sharedCtx && typeof sharedCtx.close === "function" && sharedCtx.state !== "closed") {
    void sharedCtx.close().catch(() => {});
  }
  sharedCtx = null;
  masterBus = null;
}
