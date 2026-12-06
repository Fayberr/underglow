//! The overlay's windows work, in plain Windows calls: finding the game's window, and the overlay's place in the
//! stack of windows. Kept in its own file, free of the app's own types, so a test program can run exactly this code
//! against made-up windows (the same program started under the name RocketLeague.exe).

use std::ptr::null_mut;
use std::time::{Duration, Instant};
use underglow_core::overlay::{place_above, Above, Px};
use winapi::shared::minwindef::{BOOL, LPARAM, TRUE};
use winapi::shared::windef::{HWND, RECT};
use winapi::um::dwmapi::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use winapi::um::handleapi::{CloseHandle, INVALID_HANDLE_VALUE};
use winapi::um::tlhelp32::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use winapi::um::winuser::{
    EnumWindows, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, SetWindowPos,
    GWL_EXSTYLE, GW_HWNDPREV, GW_OWNER, HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW, WS_EX_TOPMOST,
};

/// The game's window once found (and the process that owns it), so the process list is not read every time.
#[derive(Default)]
pub struct Seen {
    game: Option<(HWND, u32)>,
    scanned: Option<Instant>,
}

/// The process id of the running game.
fn game_pid(exe: &str) -> Option<u32> {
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
            if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case(exe) {
                found = Some(entry.th32ProcessID);
                break;
            }
            more = Process32NextW(snap, &mut entry);
        }
        CloseHandle(snap);
        found
    }
}

struct Find {
    pid: u32,
    best: Option<(i64, HWND)>,
}

unsafe extern "system" fn each_window(h: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: `lparam` is the `Find` that `main_window` passed and keeps alive for the whole enumeration.
    let find = &mut *(lparam as *mut Find);
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, &mut pid);
    if pid == find.pid && IsWindowVisible(h) != 0 && GetWindow(h, GW_OWNER).is_null() {
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(h, &mut r);
        let area = i64::from((r.right - r.left).max(0)) * i64::from((r.bottom - r.top).max(0));
        if find.best.map_or(true, |(a, _)| area > a) {
            find.best = Some((area, h));
        }
    }
    TRUE
}

/// The game's main window: its biggest visible window that has no owner.
fn main_window(pid: u32) -> Option<HWND> {
    let mut find = Find { pid, best: None };
    // SAFETY: `each_window` only reads through the pointer while this call runs.
    unsafe { EnumWindows(Some(each_window), &mut find as *mut Find as LPARAM) };
    find.best.map(|(_, h)| h)
}

/// The main window of the program `exe` (like "RocketLeague.exe") while it runs. The process list is read at most once
/// a second while nothing is found, and not at all while the window found earlier is still there.
pub fn game_window(seen: &mut Seen, exe: &str) -> Option<HWND> {
    if let Some((h, pid)) = seen.game {
        let mut now = 0u32;
        // SAFETY: plain queries; the handle may be stale, which `IsWindow` reports.
        let same = unsafe { IsWindow(h) != 0 && GetWindowThreadProcessId(h, &mut now) != 0 && now == pid };
        if same {
            return Some(h);
        }
        seen.game = None;
    }
    if seen.scanned.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
        return None;
    }
    seen.scanned = Some(Instant::now());
    let pid = game_pid(exe)?;
    let h = main_window(pid)?;
    seen.game = Some((h, pid));
    Some(h)
}

/// Shown on screen: not hidden, not minimized, not on another virtual desktop.
pub fn on_screen(h: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: plain queries; `cloaked` is a DWORD as the attribute requires.
    unsafe {
        IsWindowVisible(h) != 0 && IsIconic(h) == 0 && (DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4) != 0 || cloaked == 0)
    }
}

pub fn topmost(h: HWND) -> bool {
    // SAFETY: plain query; a stale handle just reads as 0.
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 }
}

/// Puts `me` at `want` (screen pixels) in the same layer as `game` (topmost or not) and directly in front of it, and
/// shows it if it was hidden. Every window that is in front of the game stays in front of `me`. Never takes the focus.
///
/// # Safety
/// Both must be handles of top-level windows of this desktop (a stale handle only makes the calls fail).
pub unsafe fn stack_in_front(me: HWND, game: HWND, want: Px) {
    let shown = IsWindowVisible(me) != 0;
    let mut now: RECT = std::mem::zeroed();
    GetWindowRect(me, &mut now);
    // A pixel or two of rounding by the window system is not worth moving the window again every tick.
    let near = |a: i32, b: i32| (a - b).abs() <= 2;
    let placed = near(now.left, want.x) && near(now.top, want.y) && near(now.right - now.left, want.w) && near(now.bottom - now.top, want.h);

    let game_top = topmost(game);
    if topmost(me) != game_top {
        SetWindowPos(me, if game_top { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
    let prev = GetWindow(game, GW_HWNDPREV);
    let prev = (!prev.is_null()).then(|| (prev as isize, topmost(prev)));
    let behind = match place_above(game_top, prev, me as isize) {
        Above::Keep => None,
        Above::Top => Some(HWND_TOP),
        Above::After(h) => Some(h as HWND),
    };
    let mut flags = SWP_NOACTIVATE;
    if !shown {
        flags |= SWP_SHOWWINDOW;
    }
    if placed {
        flags |= SWP_NOMOVE | SWP_NOSIZE;
    }
    if behind.is_none() {
        flags |= SWP_NOZORDER;
    }
    if flags != SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER {
        SetWindowPos(me, behind.unwrap_or(null_mut()), want.x, want.y, want.w, want.h, flags);
    }
}
