//! Controller input for the overlay. Only asks Windows for the controller state (XInput), the
//! same way any game does; it never touches the game or the keyboard.

use crate::match_stats::OVERLAY;
use crate::AppState;
use serde::Serialize;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use underglow_core::overlay::{is_sony_pad, resolve_layout, PadLayout};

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

/// What the overlay draws: which controller drawing, and the controller's state (none when no controller is connected).
#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PadState {
    pub layout: PadLayout,
    pub pad: Option<Pad>,
}

/// Whether a Sony controller is connected, from the device names Windows lists for raw input. A pad that is mapped
/// to an Xbox controller by Steam or DS4Windows still shows up here unless the mapper hides the real device.
#[cfg(windows)]
fn sony_connected() -> bool {
    use std::ptr::null_mut;
    use winapi::um::winuser::{GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RIDI_DEVICENAME, RIM_TYPEHID};
    let size = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0u32;
    // SAFETY: the first call only asks for the number of devices; the second fills a list of that many entries.
    let list = unsafe {
        if GetRawInputDeviceList(null_mut(), &mut count, size) == u32::MAX || count == 0 {
            return false;
        }
        let mut list: Vec<RAWINPUTDEVICELIST> = (0..count).map(|_| std::mem::zeroed()).collect();
        let got = GetRawInputDeviceList(list.as_mut_ptr(), &mut count, size);
        if got == u32::MAX {
            return false;
        }
        list.truncate(got as usize);
        list
    };
    list.iter().filter(|d| d.dwType == RIM_TYPEHID).any(|d| {
        let mut len = 0u32;
        // SAFETY: the name buffer is as long as the first call said (in UTF-16 units), and the handle came from the list.
        unsafe {
            if GetRawInputDeviceInfoW(d.hDevice, RIDI_DEVICENAME, null_mut(), &mut len) == u32::MAX || len == 0 {
                return false;
            }
            let mut buf = vec![0u16; len as usize];
            let n = GetRawInputDeviceInfoW(d.hDevice, RIDI_DEVICENAME, buf.as_mut_ptr().cast(), &mut len);
            n != u32::MAX && is_sony_pad(&String::from_utf16_lossy(&buf[..(n as usize).min(buf.len())]))
        }
    })
}

#[cfg(not(windows))]
fn sony_connected() -> bool {
    let _ = is_sony_pad;
    false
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

/// Reads the controller about 60 times a second while the overlay shows it, otherwise idles. The state goes to the
/// overlay when it changes, and once a second otherwise, so a window that opens late still learns it.
pub fn watch(app: AppHandle) {
    let x = xinput::XInput::load();
    let mut last: Option<PadState> = None;
    let mut sent = Instant::now();
    let mut settings = app.state::<AppState>().settings();
    let mut settings_at = Instant::now();
    let mut sony = false;
    let mut sony_at: Option<Instant> = None;
    loop {
        if settings_at.elapsed() > Duration::from_millis(250) {
            settings = app.state::<AppState>().settings();
            settings_at = Instant::now();
        }
        if !(settings.input_overlay && app.get_webview_window(OVERLAY).is_some()) {
            last = None;
            std::thread::sleep(Duration::from_millis(700));
            settings = app.state::<AppState>().settings();
            settings_at = Instant::now();
            continue;
        }
        if sony_at.map_or(true, |t| t.elapsed() > Duration::from_secs(3)) {
            sony = sony_connected();
            sony_at = Some(Instant::now());
        }
        let now = PadState { layout: resolve_layout(&settings.pad_layout, sony), pad: x.as_ref().and_then(|x| x.read()) };
        if Some(now) != last || sent.elapsed() > Duration::from_secs(1) {
            let _ = app.emit_to(OVERLAY, "pad", now);
            last = Some(now);
            sent = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(16));
    }
}
