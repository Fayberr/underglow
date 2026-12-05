//! Rocket League sometimes hangs while closing: its window is gone but the process stays, so every
//! "is the game running?" check says yes and nothing that needs the game closed can happen.
//! This ends such a leftover process: one without any window of its own for a full minute.

use std::time::{Duration, Instant};
use underglow_core::paths;

/// Longer than the game takes from starting to showing its window.
const WINDOWLESS: Duration = Duration::from_secs(60);

pub fn watch() {
    // The game process seen without a window, and since when.
    let mut since: Option<(u32, Instant)> = None;
    loop {
        std::thread::sleep(Duration::from_secs(5));
        let Some(pid) = os::game_pid() else {
            since = None;
            continue;
        };
        if os::has_window(pid) {
            since = None;
            continue;
        }
        match since {
            Some((p, t)) if p == pid => {
                if t.elapsed() >= WINDOWLESS {
                    let ended = os::end(pid);
                    paths::log(&format!("Rocket League hung after closing (no window for a minute); ended it: {ended}"));
                    since = None;
                }
            }
            _ => since = Some((pid, Instant::now())),
        }
    }
}

#[cfg(windows)]
pub(crate) mod os {
    use winapi::shared::minwindef::{BOOL, FALSE, LPARAM, TRUE};
    use winapi::shared::windef::HWND;
    use winapi::um::handleapi::{CloseHandle, INVALID_HANDLE_VALUE};
    use winapi::um::processthreadsapi::{OpenProcess, TerminateProcess};
    use winapi::um::tlhelp32::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use winapi::um::winnt::PROCESS_TERMINATE;
    use winapi::um::winuser::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible};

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
    pub fn end(_pid: u32) -> bool {
        false
    }
}
