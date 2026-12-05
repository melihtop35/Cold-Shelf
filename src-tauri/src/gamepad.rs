//! Native Windows XInput gamepad poller and haptic rumble controller so Xbox/XInput controllers
//! work reliably in Tauri WebView2 even when Web Gamepad API fails to enumerate already-connected devices.

use crate::watcher::WatcherControl;
use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use tauri::AppHandle;
#[cfg(target_os = "windows")]
use tauri::{Emitter, Manager};

pub const GAMEPAD_STATE_EVENT: &str = "coldshelf://gamepad-state";
pub const GAMEPAD_ACTION_EVENT: &str = "coldshelf://gamepad-action";
pub const GAMEPAD_SCROLL_EVENT: &str = "coldshelf://gamepad-scroll";

static NATIVE_CONNECTED_COUNT: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GamepadStatePayload {
    pub connected_count: u32,
    pub source: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GamepadActionPayload {
    pub action: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GamepadScrollPayload {
    pub axis_x: f32,
    pub axis_y: f32,
    pub source: String,
}

#[tauri::command]
pub fn get_native_gamepad_state_cmd() -> GamepadStatePayload {
    GamepadStatePayload {
        connected_count: NATIVE_CONNECTED_COUNT.load(Ordering::Relaxed),
        source: "xinput".to_owned(),
    }
}

/// Clamps and converts normalized rumble parameters into XInput motor speeds (`0..=65535`)
/// and a tactile pulse duration (`15..=450` ms) to avoid runaway vibration while letting ERM motors spin up cleanly.
pub(crate) fn clamp_rumble_params(weak: f32, strong: f32, duration_ms: u32) -> (u16, u16, u64) {
    let norm_weak = if weak.is_finite() {
        weak.clamp(0.0, 0.96)
    } else {
        0.0
    };
    let norm_strong = if strong.is_finite() {
        strong.clamp(0.0, 0.92)
    } else {
        0.0
    };
    let weak_u16 = (norm_weak * 65_535.0).round() as u16;
    let strong_u16 = (norm_strong * 65_535.0).round() as u16;
    let clamped_ms = (duration_ms as u64).clamp(15, 450);
    (weak_u16, strong_u16, clamped_ms)
}

#[tauri::command]
pub fn trigger_gamepad_rumble_cmd(weak: f32, strong: f32, duration_ms: u32) -> bool {
    let (weak_u16, strong_u16, clamped_ms) = clamp_rumble_params(weak, strong, duration_ms);
    if weak_u16 == 0 && strong_u16 == 0 {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        win_xinput::trigger_native_rumble(weak_u16, strong_u16, clamped_ms)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (weak_u16, strong_u16, clamped_ms);
        false
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[cfg(any(target_os = "windows", test))]
pub(crate) struct DecodedPadSnapshot {
    pub confirm: bool,
    pub cancel: bool,
    pub secondary: bool,
    pub search: bool,
    pub lb: bool,
    pub rb: bool,
    pub lt: bool,
    pub rt: bool,
    pub menu: bool,
    pub view: bool,
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub dpad_up: bool,
    pub dpad_down: bool,
    pub dpad_left: bool,
    pub dpad_right: bool,
    pub right_axis_x: f32,
    pub right_axis_y: f32,
}

#[cfg(any(target_os = "windows", test))]
impl DecodedPadSnapshot {
    #[cfg(target_os = "windows")]
    pub(crate) fn merge(self, other: Self) -> Self {
        Self {
            confirm: self.confirm || other.confirm,
            cancel: self.cancel || other.cancel,
            secondary: self.secondary || other.secondary,
            search: self.search || other.search,
            lb: self.lb || other.lb,
            rb: self.rb || other.rb,
            lt: self.lt || other.lt,
            rt: self.rt || other.rt,
            menu: self.menu || other.menu,
            view: self.view || other.view,
            up: self.up || other.up,
            down: self.down || other.down,
            left: self.left || other.left,
            right: self.right || other.right,
            dpad_up: self.dpad_up || other.dpad_up,
            dpad_down: self.dpad_down || other.dpad_down,
            dpad_left: self.dpad_left || other.dpad_left,
            dpad_right: self.dpad_right || other.dpad_right,
            right_axis_x: if other.right_axis_x.abs() > self.right_axis_x.abs() {
                other.right_axis_x
            } else {
                self.right_axis_x
            },
            right_axis_y: if other.right_axis_y.abs() > self.right_axis_y.abs() {
                other.right_axis_y
            } else {
                self.right_axis_y
            },
        }
    }
}

#[cfg(any(target_os = "windows", test))]
pub(crate) fn decode_xinput_buttons_and_axes(
    w_buttons: u16,
    b_left_trigger: u8,
    b_right_trigger: u8,
    thumb_lx: i16,
    thumb_ly: i16,
    thumb_rx: i16,
    thumb_ry: i16,
) -> DecodedPadSnapshot {
    const XINPUT_DPAD_UP: u16 = 0x0001;
    const XINPUT_DPAD_DOWN: u16 = 0x0002;
    const XINPUT_DPAD_LEFT: u16 = 0x0004;
    const XINPUT_DPAD_RIGHT: u16 = 0x0008;
    const XINPUT_START: u16 = 0x0010;
    const XINPUT_BACK: u16 = 0x0020;
    const XINPUT_LEFT_SHOULDER: u16 = 0x0100;
    const XINPUT_RIGHT_SHOULDER: u16 = 0x0200;
    const XINPUT_A: u16 = 0x1000;
    const XINPUT_B: u16 = 0x2000;
    const XINPUT_X: u16 = 0x4000;
    const XINPUT_Y: u16 = 0x8000;

    const TRIGGER_THRESHOLD: u8 = 140;
    const LEFT_STICK_THRESHOLD: i32 = 14_000;
    const RIGHT_STICK_DEADZONE: i32 = 5_200;

    let lx = thumb_lx as i32;
    let ly = thumb_ly as i32;
    let abs_lx = lx.abs();
    let abs_ly = ly.abs();
    let stick_horiz = abs_lx > LEFT_STICK_THRESHOLD && (abs_lx as f32) > (abs_ly as f32) * 1.15;
    let stick_vert = abs_ly > LEFT_STICK_THRESHOLD && !stick_horiz;

    let normalize_right = |raw: i16| {
        let value = raw as i32;
        if value.abs() <= RIGHT_STICK_DEADZONE {
            0.0
        } else {
            let span = (32_767 - RIGHT_STICK_DEADZONE) as f32;
            let mag = ((value.abs() - RIGHT_STICK_DEADZONE) as f32 / span).clamp(0.0, 1.0);
            if value < 0 { -mag } else { mag }
        }
    };

    DecodedPadSnapshot {
        confirm: (w_buttons & XINPUT_A) != 0,
        cancel: (w_buttons & XINPUT_B) != 0,
        secondary: (w_buttons & XINPUT_X) != 0,
        search: (w_buttons & XINPUT_Y) != 0,
        lb: (w_buttons & XINPUT_LEFT_SHOULDER) != 0,
        rb: (w_buttons & XINPUT_RIGHT_SHOULDER) != 0,
        lt: b_left_trigger >= TRIGGER_THRESHOLD,
        rt: b_right_trigger >= TRIGGER_THRESHOLD,
        menu: (w_buttons & XINPUT_START) != 0,
        view: (w_buttons & XINPUT_BACK) != 0,
        up: stick_vert && ly > LEFT_STICK_THRESHOLD,
        down: stick_vert && ly < -LEFT_STICK_THRESHOLD,
        left: stick_horiz && lx < -LEFT_STICK_THRESHOLD,
        right: stick_horiz && lx > LEFT_STICK_THRESHOLD,
        dpad_up: (w_buttons & XINPUT_DPAD_UP) != 0,
        dpad_down: (w_buttons & XINPUT_DPAD_DOWN) != 0,
        dpad_left: (w_buttons & XINPUT_DPAD_LEFT) != 0,
        dpad_right: (w_buttons & XINPUT_DPAD_RIGHT) != 0,
        right_axis_x: normalize_right(thumb_rx),
        right_axis_y: -normalize_right(thumb_ry),
    }
}

#[derive(Debug, Default)]
#[cfg(any(target_os = "windows", test))]
pub(crate) struct RepeatState {
    prev: DecodedPadSnapshot,
    dir_held_since_ms: [Option<u64>; 4],
    dir_last_repeat_ms: [u64; 4],
    dpad_held_since_ms: [Option<u64>; 4],
    dpad_last_repeat_ms: [u64; 4],
}

#[allow(clippy::too_many_arguments)]
#[cfg(any(target_os = "windows", test))]
fn step_directional_repeat(
    held_since: &mut [Option<u64>; 4],
    last_repeat: &mut [u64; 4],
    dirs: [(bool, &'static str); 4],
    now_ms: u64,
    initial_delay_ms: u64,
    base_interval_ms: u64,
    fast_after: Option<(u64, u64)>,
    out: &mut Vec<&'static str>,
) {
    for (idx, (pressed, name)) in dirs.into_iter().enumerate() {
        if pressed {
            match held_since[idx] {
                None => {
                    held_since[idx] = Some(now_ms);
                    last_repeat[idx] = now_ms;
                    out.push(name);
                }
                Some(started) => {
                    let elapsed_since_press = now_ms.saturating_sub(started);
                    let elapsed_since_repeat = now_ms.saturating_sub(last_repeat[idx]);
                    let interval = match fast_after {
                        Some((after_ms, fast_ms)) if elapsed_since_press >= after_ms => fast_ms,
                        _ => base_interval_ms,
                    };
                    if elapsed_since_press >= initial_delay_ms && elapsed_since_repeat >= interval {
                        last_repeat[idx] = now_ms;
                        out.push(if name == "dpad_down" { "dpad_down_repeat" } else { name });
                    }
                }
            }
        } else {
            held_since[idx] = None;
            last_repeat[idx] = 0;
        }
    }
}

#[cfg(any(target_os = "windows", test))]
impl RepeatState {
    #[cfg(target_os = "windows")]
    pub(crate) fn clear(&mut self) {
        self.prev = DecodedPadSnapshot::default();
        self.dir_held_since_ms = [None; 4];
        self.dir_last_repeat_ms = [0; 4];
        self.dpad_held_since_ms = [None; 4];
        self.dpad_last_repeat_ms = [0; 4];
    }

    pub(crate) fn step(&mut self, next: DecodedPadSnapshot, now_ms: u64) -> Vec<&'static str> {
        const INITIAL_REPEAT_DELAY_MS: u64 = 280;
        const REPEAT_INTERVAL_MS: u64 = 95;
        const FAST_REPEAT_AFTER_MS: u64 = 850;
        const FAST_REPEAT_INTERVAL_MS: u64 = 70;
        const DPAD_REPEAT_INTERVAL_MS: u64 = 110;

        let mut actions = Vec::new();

        // Face, shoulder, trigger & menu buttons: strictly edge-triggered.
        if next.lb && !self.prev.lb {
            actions.push("lb");
        }
        if next.rb && !self.prev.rb {
            actions.push("rb");
        }
        if next.lt && !self.prev.lt {
            actions.push("lt");
        }
        if next.rt && !self.prev.rt {
            actions.push("rt");
        }
        if next.menu && !self.prev.menu {
            actions.push("menu");
        }
        if next.view && !self.prev.view {
            actions.push("view");
        }
        if next.secondary && !self.prev.secondary {
            actions.push("secondary");
        }
        if next.search && !self.prev.search {
            actions.push("search");
        }
        if next.confirm && !self.prev.confirm {
            actions.push("confirm");
        }
        if next.cancel && !self.prev.cancel {
            actions.push("cancel");
        }

        // Left Analog Stick: immediate on tilt + accelerating hold-to-repeat.
        step_directional_repeat(
            &mut self.dir_held_since_ms,
            &mut self.dir_last_repeat_ms,
            [
                (next.left, "left"),
                (next.right, "right"),
                (next.up, "up"),
                (next.down, "down"),
            ],
            now_ms,
            INITIAL_REPEAT_DELAY_MS,
            REPEAT_INTERVAL_MS,
            Some((FAST_REPEAT_AFTER_MS, FAST_REPEAT_INTERVAL_MS)),
            &mut actions,
        );

        // D-Pad: independent signal so views can bind dedicated quick actions (falling back cleanly elsewhere).
        step_directional_repeat(
            &mut self.dpad_held_since_ms,
            &mut self.dpad_last_repeat_ms,
            [
                (next.dpad_left, "dpad_left"),
                (next.dpad_right, "dpad_right"),
                (next.dpad_up, "dpad_up"),
                (next.dpad_down, "dpad_down"),
            ],
            now_ms,
            INITIAL_REPEAT_DELAY_MS,
            DPAD_REPEAT_INTERVAL_MS,
            None,
            &mut actions,
        );

        self.prev = next;
        actions
    }
}

#[cfg(target_os = "windows")]
mod win_xinput {
    use super::DecodedPadSnapshot;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::thread;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::HMODULE;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct XInputGamepad {
        w_buttons: u16,
        b_left_trigger: u8,
        b_right_trigger: u8,
        s_thumb_lx: i16,
        s_thumb_ly: i16,
        s_thumb_rx: i16,
        s_thumb_ry: i16,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct XInputState {
        dw_packet_number: u32,
        gamepad: XInputGamepad,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct XInputVibration {
        w_left_motor_speed: u16,
        w_right_motor_speed: u16,
    }

    type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;
    type XInputSetStateFn = unsafe extern "system" fn(u32, *const XInputVibration) -> u32;

    struct XInputApi {
        _module: HMODULE,
        get_state: XInputGetStateFn,
        set_state: Option<XInputSetStateFn>,
    }

    // Safety: Function pointers loaded from the process-wide XInput DLL remain valid for the
    // lifetime of the DLL handle held inside the static OnceLock.
    unsafe impl Send for XInputApi {}
    unsafe impl Sync for XInputApi {}

    static XINPUT_API: OnceLock<Option<XInputApi>> = OnceLock::new();
    static CONNECTED_SLOT_MASK: AtomicU8 = AtomicU8::new(0);
    static RUMBLE_GENERATION: AtomicU64 = AtomicU64::new(0);
    static RUMBLE_LOCK: Mutex<()> = Mutex::new(());

    fn get_api() -> Option<&'static XInputApi> {
        XINPUT_API
            .get_or_init(|| {
                for dll in ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"] {
                    let wide: Vec<u16> = OsStr::new(dll)
                        .encode_wide()
                        .chain(std::iter::once(0))
                        .collect();
                    let module = unsafe { LoadLibraryW(wide.as_ptr()) };
                    if !module.is_null() {
                        let proc =
                            unsafe { GetProcAddress(module, c"XInputGetState".as_ptr().cast()) };
                        if let Some(func) = proc {
                            let get_state: XInputGetStateFn = unsafe { std::mem::transmute(func) };
                            let set_proc = unsafe {
                                GetProcAddress(module, c"XInputSetState".as_ptr().cast())
                            };
                            let set_state: Option<XInputSetStateFn> =
                                set_proc.map(|p| unsafe { std::mem::transmute(p) });
                            return Some(XInputApi {
                                _module: module,
                                get_state,
                                set_state,
                            });
                        }
                    }
                }
                None
            })
            .as_ref()
    }

    pub(super) struct XInputLoader {
        api: &'static XInputApi,
    }

    impl XInputLoader {
        pub(super) fn load() -> Option<Self> {
            get_api().map(|api| Self { api })
        }

        pub(super) fn poll_all(&self) -> (u32, DecodedPadSnapshot) {
            const ERROR_SUCCESS: u32 = 0;
            let mut connected = 0u32;
            let mut mask = 0u8;
            let mut merged = DecodedPadSnapshot::default();
            for slot in 0..4u32 {
                let mut state = XInputState::default();
                let rc = unsafe { (self.api.get_state)(slot, &mut state) };
                if rc == ERROR_SUCCESS {
                    connected += 1;
                    mask |= 1 << slot;
                    let snap = super::decode_xinput_buttons_and_axes(
                        state.gamepad.w_buttons,
                        state.gamepad.b_left_trigger,
                        state.gamepad.b_right_trigger,
                        state.gamepad.s_thumb_lx,
                        state.gamepad.s_thumb_ly,
                        state.gamepad.s_thumb_rx,
                        state.gamepad.s_thumb_ry,
                    );
                    merged = merged.merge(snap);
                }
            }
            CONNECTED_SLOT_MASK.store(mask, Ordering::Relaxed);
            (connected, merged)
        }
    }

    pub(super) fn stop_native_rumble() {
        let _guard = RUMBLE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        RUMBLE_GENERATION.fetch_add(1, Ordering::SeqCst);
        let Some(api) = get_api() else {
            return;
        };
        let Some(set_state) = api.set_state else {
            return;
        };
        let zero = XInputVibration {
            w_left_motor_speed: 0,
            w_right_motor_speed: 0,
        };
        for slot in 0..4u32 {
            unsafe {
                let _ = set_state(slot, &zero);
            }
        }
    }

    pub(super) fn trigger_native_rumble(weak: u16, strong: u16, duration_ms: u64) -> bool {
        let _guard = RUMBLE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let Some(api) = get_api() else {
            return false;
        };
        let Some(set_state) = api.set_state else {
            return false;
        };
        let mask = CONNECTED_SLOT_MASK.load(Ordering::Relaxed);
        if mask == 0 {
            return false;
        }
        let gen = RUMBLE_GENERATION.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
        let vib = XInputVibration {
            w_left_motor_speed: strong,
            w_right_motor_speed: weak,
        };
        let mut rumbled = false;
        for slot in 0..4u32 {
            if (mask & (1 << slot)) != 0 {
                let rc = unsafe { set_state(slot, &vib) };
                if rc == 0 {
                    rumbled = true;
                }
            }
        }
        if !rumbled {
            return false;
        }
        thread::Builder::new()
            .name("coldshelf-xinput-rumble-stop".to_owned())
            .spawn(move || {
                thread::sleep(Duration::from_millis(duration_ms));
                let _guard = RUMBLE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
                if RUMBLE_GENERATION.load(Ordering::SeqCst) == gen {
                    let zero = XInputVibration {
                        w_left_motor_speed: 0,
                        w_right_motor_speed: 0,
                    };
                    for slot in 0..4u32 {
                        unsafe {
                            let _ = set_state(slot, &zero);
                        }
                    }
                }
            })
            .ok();
        true
    }
}

/// Spawns the background native XInput gamepad poller on Windows (no-op on other OSes).
pub fn spawn_gamepad_poller(app: AppHandle, watcher_control: Arc<WatcherControl>) {
    #[cfg(target_os = "windows")]
    {
        use std::thread;
        use std::time::{Duration, Instant};

        thread::Builder::new()
            .name("coldshelf-xinput-poller".to_owned())
            .spawn(move || {
                let Some(loader) = win_xinput::XInputLoader::load() else {
                    return;
                };
                let started_at = Instant::now();
                let mut repeat = RepeatState::default();
                let mut last_connected: u32 = u32::MAX;
                let mut last_scroll_axes = (0.0_f32, 0.0_f32);

                loop {
                    let visible = watcher_control.is_visible();
                    let focused = visible
                        && app
                            .get_webview_window("main")
                            .and_then(|w| w.is_focused().ok())
                            .unwrap_or(false);

                    if !focused {
                        repeat.clear();
                        if last_scroll_axes != (0.0, 0.0) {
                            last_scroll_axes = (0.0, 0.0);
                            let _ = app.emit(
                                GAMEPAD_SCROLL_EVENT,
                                GamepadScrollPayload {
                                    axis_x: 0.0,
                                    axis_y: 0.0,
                                    source: "xinput".to_owned(),
                                },
                            );
                        }
                        win_xinput::stop_native_rumble();
                        thread::sleep(Duration::from_millis(250));
                        continue;
                    }

                    let (connected, snap) = loader.poll_all();
                    NATIVE_CONNECTED_COUNT.store(connected, Ordering::Relaxed);
                    if connected != last_connected {
                        last_connected = connected;
                        let _ = app.emit(
                            GAMEPAD_STATE_EVENT,
                            GamepadStatePayload {
                                connected_count: connected,
                                source: "xinput".to_owned(),
                            },
                        );
                    }

                    if connected == 0 {
                        repeat.clear();
                        if last_scroll_axes != (0.0, 0.0) {
                            last_scroll_axes = (0.0, 0.0);
                            let _ = app.emit(
                                GAMEPAD_SCROLL_EVENT,
                                GamepadScrollPayload {
                                    axis_x: 0.0,
                                    axis_y: 0.0,
                                    source: "xinput".to_owned(),
                                },
                            );
                        }
                        win_xinput::stop_native_rumble();
                        thread::sleep(Duration::from_millis(500));
                        continue;
                    }

                    let now_ms = started_at.elapsed().as_millis() as u64;
                    for action in repeat.step(snap, now_ms) {
                        let _ = app.emit(
                            GAMEPAD_ACTION_EVENT,
                            GamepadActionPayload {
                                action: action.to_owned(),
                                source: "xinput".to_owned(),
                            },
                        );
                    }

                    if (snap.right_axis_x - last_scroll_axes.0).abs() >= 0.015
                        || (snap.right_axis_y - last_scroll_axes.1).abs() >= 0.015
                        || (snap.right_axis_x == 0.0 && last_scroll_axes.0 != 0.0)
                        || (snap.right_axis_y == 0.0 && last_scroll_axes.1 != 0.0)
                    {
                        last_scroll_axes = (snap.right_axis_x, snap.right_axis_y);
                        let _ = app.emit(
                            GAMEPAD_SCROLL_EVENT,
                            GamepadScrollPayload {
                                axis_x: snap.right_axis_x,
                                axis_y: snap.right_axis_y,
                                source: "xinput".to_owned(),
                            },
                        );
                    }

                    thread::sleep(Duration::from_millis(16));
                }
            })
            .ok();
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, watcher_control);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_xinput_buttons_and_thumbstick_axes() {
        let snap = decode_xinput_buttons_and_axes(
            0x1000 | 0x0100 | 0x4000 | 0x0010,
            200,
            10,
            0,
            20_000,
            20_000,
            -18_000,
        );
        assert!(snap.confirm);
        assert!(snap.lb);
        assert!(snap.secondary);
        assert!(snap.menu);
        assert!(snap.lt);
        assert!(!snap.rt);
        assert!(snap.up);
        assert!(!snap.down);
        assert!(!snap.dpad_up);
        assert!(snap.right_axis_y > 0.4);
        assert!(snap.right_axis_x > 0.4);

        let dpad = decode_xinput_buttons_and_axes(
            0x0002 | 0x0008 | 0x2000 | 0x8000 | 0x0020,
            0,
            220,
            0,
            0,
            -20_000,
            2_000,
        );
        assert!(dpad.dpad_down);
        assert!(dpad.dpad_right);
        assert!(!dpad.down);
        assert!(!dpad.right);
        assert!(dpad.cancel);
        assert!(dpad.search);
        assert!(dpad.view);
        assert!(dpad.rt);
        assert_eq!(dpad.right_axis_y, 0.0);
        assert!(dpad.right_axis_x < -0.4);

        // Diagonal Left Stick favors dominant axis cleanly so grid navigation doesn't double-fire.
        let diag_down = decode_xinput_buttons_and_axes(0, 0, 0, 16_000, -24_000, 0, 0);
        assert!(diag_down.down);
        assert!(!diag_down.right);

        let diag_right = decode_xinput_buttons_and_axes(0, 0, 0, 24_000, -15_000, 0, 0);
        assert!(diag_right.right);
        assert!(!diag_right.down);
    }

    #[test]
    fn edge_triggers_face_buttons_and_repeats_directions_after_delay() {
        let mut repeat = RepeatState::default();
        let held = DecodedPadSnapshot {
            confirm: true,
            secondary: true,
            menu: true,
            lt: true,
            right: true,
            dpad_right: true,
            ..Default::default()
        };

        // Initial press fires edge buttons, stick right, and dpad_right independently.
        assert_eq!(
            repeat.step(held, 100),
            vec!["lt", "menu", "secondary", "confirm", "right", "dpad_right"]
        );
        // Before initial repeat delay (280ms): neither fires again.
        assert!(repeat.step(held, 250).is_empty());
        // After 280ms hold: directional repeats, edge buttons stay edge-triggered.
        assert_eq!(repeat.step(held, 380), vec!["right", "dpad_right"]);
        // Before 95ms stick interval: nothing.
        assert!(repeat.step(held, 430).is_empty());
        // At 95ms later: stick repeats while dpad waits for 110ms.
        assert_eq!(repeat.step(held, 475), vec!["right"]);
        assert_eq!(repeat.step(held, 495), vec!["dpad_right"]);
        // After 850ms hold: stick cadence accelerates to 70ms.
        assert_eq!(repeat.step(held, 960), vec!["right", "dpad_right"]);
        assert_eq!(repeat.step(held, 1030), vec!["right"]);

        // Releasing and pressing confirm again fires confirm once.
        assert!(repeat.step(DecodedPadSnapshot::default(), 1060).is_empty());
        assert_eq!(
            repeat.step(
                DecodedPadSnapshot {
                    confirm: true,
                    ..Default::default()
                },
                1080
            ),
            vec!["confirm"]
        );
    }

    #[test]
    fn identifies_held_dpad_down_repeats_separately_from_new_presses() {
        let mut repeat = RepeatState::default();
        let held = DecodedPadSnapshot { dpad_down: true, ..Default::default() };
        assert_eq!(repeat.step(held, 100), vec!["dpad_down"]);
        assert_eq!(repeat.step(held, 380), vec!["dpad_down_repeat"]);
        assert!(repeat.step(DecodedPadSnapshot::default(), 400).is_empty());
        assert_eq!(repeat.step(held, 410), vec!["dpad_down"]);
    }

    #[test]
    fn clamps_rumble_params_safely() {
        let (w1, s1, d1) = clamp_rumble_params(f32::NAN, -0.5, 2);
        assert_eq!((w1, s1, d1), (0, 0, 15));

        let (w2, s2, d2) = clamp_rumble_params(1.0, 1.0, 2000);
        assert_eq!(d2, 450);
        assert!(w2 <= (0.96_f32 * 65_535.0_f32).round() as u16 + 1);
        assert!(s2 <= (0.92_f32 * 65_535.0_f32).round() as u16 + 1);
    }
}
