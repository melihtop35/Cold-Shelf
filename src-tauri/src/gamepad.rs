//! Native Windows XInput gamepad poller so Xbox/XInput controllers work reliably
//! in Tauri WebView2 even when Web Gamepad API fails to enumerate already-connected devices.

use crate::watcher::WatcherControl;
use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

pub const GAMEPAD_STATE_EVENT: &str = "coldshelf://gamepad-state";
pub const GAMEPAD_ACTION_EVENT: &str = "coldshelf://gamepad-action";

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

#[tauri::command]
pub fn get_native_gamepad_state_cmd() -> GamepadStatePayload {
    GamepadStatePayload {
        connected_count: NATIVE_CONNECTED_COUNT.load(Ordering::Relaxed),
        source: "xinput".to_owned(),
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct DecodedPadSnapshot {
    pub confirm: bool,
    pub cancel: bool,
    pub search: bool,
    pub lb: bool,
    pub rb: bool,
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub scroll_up: bool,
    pub scroll_down: bool,
}

impl DecodedPadSnapshot {
    pub(crate) fn merge(self, other: Self) -> Self {
        Self {
            confirm: self.confirm || other.confirm,
            cancel: self.cancel || other.cancel,
            search: self.search || other.search,
            lb: self.lb || other.lb,
            rb: self.rb || other.rb,
            up: self.up || other.up,
            down: self.down || other.down,
            left: self.left || other.left,
            right: self.right || other.right,
            scroll_up: self.scroll_up || other.scroll_up,
            scroll_down: self.scroll_down || other.scroll_down,
        }
    }
}

pub(crate) fn decode_xinput_buttons_and_axes(
    w_buttons: u16,
    thumb_lx: i16,
    thumb_ly: i16,
    thumb_ry: i16,
) -> DecodedPadSnapshot {
    const XINPUT_DPAD_UP: u16 = 0x0001;
    const XINPUT_DPAD_DOWN: u16 = 0x0002;
    const XINPUT_DPAD_LEFT: u16 = 0x0004;
    const XINPUT_DPAD_RIGHT: u16 = 0x0008;
    const XINPUT_LEFT_SHOULDER: u16 = 0x0100;
    const XINPUT_RIGHT_SHOULDER: u16 = 0x0200;
    const XINPUT_A: u16 = 0x1000;
    const XINPUT_B: u16 = 0x2000;
    const XINPUT_Y: u16 = 0x8000;

    const LEFT_STICK_THRESHOLD: i32 = 16_000;
    const RIGHT_STICK_THRESHOLD: i32 = 14_000;

    let lx = thumb_lx as i32;
    let ly = thumb_ly as i32;
    let ry = thumb_ry as i32;

    DecodedPadSnapshot {
        confirm: (w_buttons & XINPUT_A) != 0,
        cancel: (w_buttons & XINPUT_B) != 0,
        search: (w_buttons & XINPUT_Y) != 0,
        lb: (w_buttons & XINPUT_LEFT_SHOULDER) != 0,
        rb: (w_buttons & XINPUT_RIGHT_SHOULDER) != 0,
        up: (w_buttons & XINPUT_DPAD_UP) != 0 || ly > LEFT_STICK_THRESHOLD,
        down: (w_buttons & XINPUT_DPAD_DOWN) != 0 || ly < -LEFT_STICK_THRESHOLD,
        left: (w_buttons & XINPUT_DPAD_LEFT) != 0 || lx < -LEFT_STICK_THRESHOLD,
        right: (w_buttons & XINPUT_DPAD_RIGHT) != 0 || lx > LEFT_STICK_THRESHOLD,
        scroll_up: ry > RIGHT_STICK_THRESHOLD,
        scroll_down: ry < -RIGHT_STICK_THRESHOLD,
    }
}

#[derive(Debug, Default)]
pub(crate) struct RepeatState {
    prev: DecodedPadSnapshot,
    dir_held_since_ms: [Option<u64>; 4],
    dir_last_repeat_ms: [u64; 4],
    last_scroll_ms: u64,
}

impl RepeatState {
    pub(crate) fn clear(&mut self) {
        self.prev = DecodedPadSnapshot::default();
        self.dir_held_since_ms = [None; 4];
        self.dir_last_repeat_ms = [0; 4];
        self.last_scroll_ms = 0;
    }

    pub(crate) fn step(&mut self, next: DecodedPadSnapshot, now_ms: u64) -> Vec<&'static str> {
        const INITIAL_REPEAT_DELAY_MS: u64 = 360;
        const REPEAT_INTERVAL_MS: u64 = 115;
        const SCROLL_INTERVAL_MS: u64 = 55;

        let mut actions = Vec::new();

        // Face & shoulder buttons: strictly edge-triggered so holding a button never double-fires.
        if next.lb && !self.prev.lb {
            actions.push("lb");
        }
        if next.rb && !self.prev.rb {
            actions.push("rb");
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

        // Directional D-pad / Left Stick: immediate on press + hold-to-repeat after delay.
        let dirs: [(bool, &'static str); 4] = [
            (next.left, "left"),
            (next.right, "right"),
            (next.up, "up"),
            (next.down, "down"),
        ];
        for (idx, (pressed, name)) in dirs.into_iter().enumerate() {
            if pressed {
                match self.dir_held_since_ms[idx] {
                    None => {
                        self.dir_held_since_ms[idx] = Some(now_ms);
                        self.dir_last_repeat_ms[idx] = now_ms;
                        actions.push(name);
                    }
                    Some(held_since) => {
                        let elapsed_since_press = now_ms.saturating_sub(held_since);
                        let elapsed_since_repeat =
                            now_ms.saturating_sub(self.dir_last_repeat_ms[idx]);
                        if elapsed_since_press >= INITIAL_REPEAT_DELAY_MS
                            && elapsed_since_repeat >= REPEAT_INTERVAL_MS
                        {
                            self.dir_last_repeat_ms[idx] = now_ms;
                            actions.push(name);
                        }
                    }
                }
            } else {
                self.dir_held_since_ms[idx] = None;
                self.dir_last_repeat_ms[idx] = 0;
            }
        }

        // Right stick vertical scroll: throttled while held.
        if (next.scroll_up || next.scroll_down)
            && now_ms.saturating_sub(self.last_scroll_ms) >= SCROLL_INTERVAL_MS
        {
            self.last_scroll_ms = now_ms;
            if next.scroll_up {
                actions.push("scroll_up");
            } else {
                actions.push("scroll_down");
            }
        }

        self.prev = next;
        actions
    }
}

#[cfg(target_os = "windows")]
mod win_xinput {
    use super::DecodedPadSnapshot;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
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

    type XInputGetStateFn = unsafe extern "system" fn(u32, *mut XInputState) -> u32;

    pub(super) struct XInputLoader {
        _module: HMODULE,
        get_state: XInputGetStateFn,
    }

    impl XInputLoader {
        pub(super) fn load() -> Option<Self> {
            for dll in ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"] {
                let wide: Vec<u16> = OsStr::new(dll)
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
                let module = unsafe { LoadLibraryW(wide.as_ptr()) };
                if !module.is_null() {
                    let proc = unsafe { GetProcAddress(module, b"XInputGetState\0".as_ptr()) };
                    if let Some(func) = proc {
                        let get_state: XInputGetStateFn = unsafe { std::mem::transmute(func) };
                        return Some(Self {
                            _module: module,
                            get_state,
                        });
                    }
                }
            }
            None
        }

        pub(super) fn poll_all(&self) -> (u32, DecodedPadSnapshot) {
            const ERROR_SUCCESS: u32 = 0;
            let mut connected = 0u32;
            let mut merged = DecodedPadSnapshot::default();
            for slot in 0..4u32 {
                let mut state = XInputState::default();
                let rc = unsafe { (self.get_state)(slot, &mut state) };
                if rc == ERROR_SUCCESS {
                    connected += 1;
                    let snap = super::decode_xinput_buttons_and_axes(
                        state.gamepad.w_buttons,
                        state.gamepad.s_thumb_lx,
                        state.gamepad.s_thumb_ly,
                        state.gamepad.s_thumb_ry,
                    );
                    merged = merged.merge(snap);
                }
            }
            (connected, merged)
        }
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

                loop {
                    let visible = watcher_control.is_visible();
                    let focused = visible
                        && app
                            .get_webview_window("main")
                            .and_then(|w| w.is_focused().ok())
                            .unwrap_or(false);

                    if !focused {
                        repeat.clear();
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
        let snap = decode_xinput_buttons_and_axes(0x1000 | 0x0100, 0, 20_000, -18_000);
        assert!(snap.confirm);
        assert!(snap.lb);
        assert!(snap.up);
        assert!(!snap.down);
        assert!(snap.scroll_down);
        assert!(!snap.scroll_up);

        let dpad = decode_xinput_buttons_and_axes(0x0002 | 0x0008 | 0x2000 | 0x8000, 0, 0, 0);
        assert!(dpad.down);
        assert!(dpad.right);
        assert!(dpad.cancel);
        assert!(dpad.search);
    }

    #[test]
    fn edge_triggers_face_buttons_and_repeats_directions_after_delay() {
        let mut repeat = RepeatState::default();
        let held = DecodedPadSnapshot {
            confirm: true,
            right: true,
            ..Default::default()
        };

        // Initial press fires both confirm and right.
        assert_eq!(repeat.step(held, 100), vec!["confirm", "right"]);
        // Before initial repeat delay (360ms): neither fires again.
        assert!(repeat.step(held, 250).is_empty());
        // After 360ms hold: directional repeats, face button stays edge-triggered.
        assert_eq!(repeat.step(held, 460), vec!["right"]);
        // Before 115ms repeat interval: nothing.
        assert!(repeat.step(held, 520).is_empty());
        // At 115ms later: directional repeats again.
        assert_eq!(repeat.step(held, 575), vec!["right"]);

        // Releasing and pressing confirm again fires confirm once.
        assert!(repeat.step(DecodedPadSnapshot::default(), 600).is_empty());
        assert_eq!(
            repeat.step(
                DecodedPadSnapshot {
                    confirm: true,
                    ..Default::default()
                },
                620
            ),
            vec!["confirm"]
        );
    }
}
