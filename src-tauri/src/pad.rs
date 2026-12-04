//! Controller input for the overlay. Only asks Windows for the controller state (XInput), the
//! same way any game does; it never touches the game or the keyboard.

use crate::match_stats::OVERLAY;
use crate::AppState;
use serde::Serialize;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pad {
    /// Sticks from -1 to 1, up is positive.
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
    /// Triggers from 0 to 1.
    pub lt: f32,
    pub rt: f32,
    /// XInput button bits.
    pub buttons: u16,
}

/// Sticks rest a little off center; small values count as centered.
fn stick(v: i16) -> f32 {
    let f = (f32::from(v) / 32767.0).clamp(-1.0, 1.0);
    if f.abs() < 0.08 {
        0.0
    } else {
        (f * 100.0).round() / 100.0
    }
}

fn trigger(v: u8) -> f32 {
    (f32::from(v) / 255.0 * 100.0).round() / 100.0
}

#[cfg(windows)]
mod xinput {
    use super::{stick, trigger, Pad};
    use winapi::um::libloaderapi::{GetProcAddress, LoadLibraryW};

    #[repr(C)]
    #[derive(Default)]
    struct Gamepad {
        buttons: u16,
        lt: u8,
        rt: u8,
        lx: i16,
        ly: i16,
        rx: i16,
        ry: i16,
    }

    #[repr(C)]
    #[derive(Default)]
    struct State {
        packet: u32,
        pad: Gamepad,
    }

    type GetState = unsafe extern "system" fn(u32, *mut State) -> u32;

    pub struct XInput(GetState);

    impl XInput {
        /// Loaded at run time so a PC without XInput 1.4 just shows no controller.
        pub fn load() -> Option<Self> {
            for dll in ["xinput1_4.dll", "xinput9_1_0.dll"] {
                let wide: Vec<u16> = dll.encode_utf16().chain(Some(0)).collect();
                // SAFETY: NUL-terminated name of a system DLL; the handle is kept for the app's life.
                let lib = unsafe { LoadLibraryW(wide.as_ptr()) };
                if lib.is_null() {
                    continue;
                }
                // SAFETY: the name is a NUL-terminated ASCII string and the export has this signature.
                let f = unsafe { GetProcAddress(lib, c"XInputGetState".as_ptr()) };
                if !f.is_null() {
                    // SAFETY: XInputGetState(DWORD, XINPUT_STATE*) -> DWORD, matching `GetState`.
                    return Some(Self(unsafe { std::mem::transmute::<_, GetState>(f) }));
                }
            }
            None
        }

        /// The first connected controller.
        pub fn read(&self) -> Option<Pad> {
            (0..4).find_map(|slot| {
                let mut s = State::default();
                // SAFETY: `s` is a valid XINPUT_STATE for the call to fill in.
                (unsafe { (self.0)(slot, &mut s) } == 0).then(|| Pad {
                    lx: stick(s.pad.lx),
                    ly: stick(s.pad.ly),
                    rx: stick(s.pad.rx),
                    ry: stick(s.pad.ry),
                    lt: trigger(s.pad.lt),
                    rt: trigger(s.pad.rt),
                    buttons: s.pad.buttons,
                })
            })
        }
    }
}

#[cfg(not(windows))]
mod xinput {
    use super::Pad;
    pub struct XInput;
    impl XInput {
        pub fn load() -> Option<Self> {
            None
        }
        pub fn read(&self) -> Option<Pad> {
            None
        }
    }
}

/// Reads the controller about 60 times a second while the overlay shows it, otherwise idles.
pub fn watch(app: AppHandle) {
    let Some(x) = xinput::XInput::load() else { return };
    let mut last: Option<Pad> = None;
    loop {
        let on = app.state::<AppState>().settings().input_overlay && app.get_webview_window(OVERLAY).is_some();
        if !on {
            last = None;
            std::thread::sleep(Duration::from_millis(700));
            continue;
        }
        let now = x.read();
        if now != last {
            let _ = app.emit_to(OVERLAY, "pad", now);
            last = now;
        }
        std::thread::sleep(Duration::from_millis(16));
    }
}
