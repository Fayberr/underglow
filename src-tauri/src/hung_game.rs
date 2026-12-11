//! Rocket League sometimes hangs while closing: its window is gone but the process stays, so every
//! "is the game running?" check says yes and nothing that needs the game closed can happen.
//! This ends such a leftover process: one without any window of its own for a full minute.

use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use underglow_core::paths;

/// Longer than the game takes from starting to showing its window.
const WINDOWLESS: Duration = Duration::from_secs(60);
/// After the window of a game that had one is gone, the process only finishes writing. Past this it is ended,
/// so "is the game running?" turns false right after closing.
const AFTER_WINDOW: Duration = Duration::from_secs(2);

pub fn watch(app: AppHandle) {
    // The game process seen without a window, and since when.
    let mut since: Option<(u32, Instant)> = None;
    // The pid whose window was seen at least once.
    let mut had_window: Option<u32> = None;
    let mut last = false;
    loop {
        std::thread::sleep(Duration::from_millis(200));
        let pid = os::game_pid();
        let running = pid.is_some();
        if running != last {
            last = running;
            let _ = app.emit("game-running", running);
        }
        let Some(pid) = pid else {
            since = None;
            had_window = None;
            continue;
        };
        if os::has_window(pid) {
            since = None;
            had_window = Some(pid);
            continue;
        }
        let limit = if had_window == Some(pid) { AFTER_WINDOW } else { WINDOWLESS };
        match since {
            Some((p, t)) if p == pid => {
                if t.elapsed() >= limit {
                    let ended = os::end(pid);
                    paths::log(&format!("Rocket League has no window any more; ended the leftover process: {ended}"));
                    since = None;
                    had_window = None;
                }
            }
            _ => since = Some((pid, Instant::now())),
        }
    }
}

/// Closes the game: asks its windows to close, then ends the process if it is still there after three seconds.
pub fn close_game() -> bool {
    let Some(pid) = os::game_pid() else { return true };
    os::ask_close(pid);
    for _ in 0..15 {
        std::thread::sleep(Duration::from_millis(200));
        if os::game_pid().is_none() {
            return true;
        }
    }
    os::end(pid);
    std::thread::sleep(Duration::from_millis(300));
    os::game_pid().is_none()
}

#[cfg(windows)]
pub(crate) mod os {
    use winapi::shared::minwindef::{BOOL, FALSE, LPARAM, TRUE};
    use winapi::shared::windef::HWND;
    use winapi::um::handleapi::{CloseHandle, INVALID_HANDLE_VALUE};
    use winapi::um::processthreadsapi::{OpenProcess, TerminateProcess};
    use winapi::um::tlhelp32::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use winapi::um::winnt::PROCESS_TERMINATE;
    use winapi::um::winuser::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE};

    pub fn game_pid() -> Option<u32> {
        // SAFETY: the snapshot handle is checked and closed; `entry` is a properly sized PROCESSENTRY32W.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snap, &mut entry);
            let mut found = None;
            while more != 0 {
                let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
                if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case("RocketLeague.exe") {
                    found = Some(entry.th32ProcessID);
                    break;
                }
                more = Process32NextW(snap, &mut entry);
            }
            CloseHandle(snap);
            found
        }
    }

    struct Search {
        pid: u32,
        found: bool,
    }

    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the `Search` passed to EnumWindows below, alive for the whole call.
        let search = &mut *(data as *mut Search);
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, &mut owner);
        if owner == search.pid && IsWindowVisible(hwnd) != 0 {
            search.found = true;
            return FALSE;
        }
        TRUE
    }

    /// Any visible top-level window, minimized ones included.
    pub fn has_window(pid: u32) -> bool {
        let mut search = Search { pid, found: false };
        // SAFETY: `visit` only reads windows and writes into `search`, which outlives the call.
        unsafe { EnumWindows(Some(visit), &mut search as *mut Search as LPARAM) };
        search.found
    }

    unsafe extern "system" fn close_visit(hwnd: HWND, data: LPARAM) -> BOOL {
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, &mut owner);
        if owner == data as u32 && IsWindowVisible(hwnd) != 0 {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        TRUE
    }

    /// Sends the close request to every visible window of the process, like the window's close button.
    pub fn ask_close(pid: u32) {
        // SAFETY: `close_visit` only posts a message; the pid travels as a plain number.
        unsafe { EnumWindows(Some(close_visit), pid as LPARAM) };
    }

    pub fn end(pid: u32) -> bool {
        // SAFETY: the handle is checked before use and closed afterwards.
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, FALSE, pid);
            if h.is_null() {
                return false;
            }
            let ok = TerminateProcess(h, 1) != 0;
            CloseHandle(h);
            ok
        }
    }
}

#[cfg(not(windows))]
pub(crate) mod os {
    pub fn game_pid() -> Option<u32> {
        None
    }
    pub fn has_window(_pid: u32) -> bool {
        true
    }
    pub fn ask_close(_pid: u32) {}
    pub fn end(_pid: u32) -> bool {
        false
    }
}
