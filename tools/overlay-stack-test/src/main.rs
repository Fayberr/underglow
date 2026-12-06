#![allow(clippy::missing_safety_doc)]
#[path = "../../../src-tauri/src/stack.rs"]
mod stack;

use std::ptr::null_mut;
use underglow_core::overlay::Px;
use winapi::shared::minwindef::{LPARAM, LRESULT, UINT, WPARAM, TRUE, BOOL};
use winapi::shared::windef::HWND;
use winapi::um::libloaderapi::GetModuleHandleW;
use winapi::um::winuser::*;

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

unsafe extern "system" fn proc_(h: HWND, m: UINT, w: WPARAM, l: LPARAM) -> LRESULT { DefWindowProcW(h, m, w, l) }

unsafe fn make(title: &str, ex: u32, style: u32, r: Px) -> HWND {
    let inst = GetModuleHandleW(null_mut());
    let class = wide("ugfronttest");
    let wc = WNDCLASSW { style: 0, lpfnWndProc: Some(proc_), cbClsExtra: 0, cbWndExtra: 0, hInstance: inst, hIcon: null_mut(), hCursor: null_mut(), hbrBackground: (COLOR_WINDOW + 1) as _, lpszMenuName: null_mut(), lpszClassName: class.as_ptr() };
    RegisterClassW(&wc);
    CreateWindowExW(ex, class.as_ptr(), wide(title).as_ptr(), style, r.x, r.y, r.w, r.h, null_mut(), null_mut(), inst, null_mut())
}

struct Names(Vec<(isize, &'static str)>);
unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> BOOL {
    (*(lp as *mut Vec<isize>)).push(h as isize);
    TRUE
}
/// Our windows, front to back.
unsafe fn order(names: &Names) -> String {
    let mut all: Vec<isize> = Vec::new();
    EnumWindows(Some(each), &mut all as *mut _ as LPARAM);
    all.iter().filter_map(|h| names.0.iter().find(|(x, _)| x == h).map(|(_, n)| *n)).collect::<Vec<_>>().join(" > ")
}

static mut FAILS: u32 = 0;
fn check(step: &str, got: String, want: &str, extra: bool, extra_what: &str) {
    let ok = got == want && extra;
    println!("{} {step}: {got}{}", if ok { "PASS" } else { "FAIL" }, if extra { String::new() } else { format!("  [{extra_what}]") });
    if !ok {
        println!("     wanted: {want}");
        unsafe { FAILS += 1 }
    }
}

fn main() {
    unsafe {
        let show = |h| { ShowWindow(h, SW_SHOWNOACTIVATE); };
        let game = make("GAME", 0, WS_OVERLAPPEDWINDOW, Px { x: 100, y: 100, w: 640, h: 480 });
        show(game);
        let other = make("OTHER", 0, WS_OVERLAPPEDWINDOW, Px { x: 500, y: 300, w: 400, h: 300 });
        show(other);
        let me = make("OVERLAY", WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, WS_POPUP, Px { x: 0, y: 0, w: 280, h: 190 });
        let mut names = Names(vec![(game as isize, "GAME"), (other as isize, "OTHER"), (me as isize, "OVERLAY")]);
        let want = Px { x: 110, y: 110, w: 280, h: 190 };
        let rect_ok = |h: HWND, r: Px| { let mut x = std::mem::zeroed(); GetWindowRect(h, &mut x); (x.left, x.top, x.right - x.left, x.bottom - x.top) == (r.x, r.y, r.w, r.h) };

        // 1. A game, another app in front of it, the overlay hidden.
        check("start: overlay is hidden", format!("{}", IsWindowVisible(me)), "0", true, "");
        stack::stack_in_front(me, game, want);
        check("1 another app in front of the game: overlay goes between them", order(&names), "OTHER > OVERLAY > GAME", IsWindowVisible(me) != 0 && rect_ok(me, want), "not shown or wrong rect");

        // 2. Back to the game (alt-tab): the game comes to the very front.
        BringWindowToTop(game);
        check("2a game raised (overlay would now be hidden behind it)", order(&names), "GAME > OTHER > OVERLAY", true, "");
        stack::stack_in_front(me, game, want);
        check("2b overlay put back in front of the game", order(&names), "OVERLAY > GAME > OTHER", true, "");

        // 3. Another app on top of the game, over the overlay's area too: it stays on top of the overlay.
        BringWindowToTop(other);
        check("3a other app raised over the game", order(&names), "OTHER > OVERLAY > GAME", true, "");
        stack::stack_in_front(me, game, want);
        check("3b nothing to change, overlay still behind the other app", order(&names), "OTHER > OVERLAY > GAME", true, "");

        // 4. A topmost window (like Task Manager) exists; game comes to the front.
        let top = make("TOPW", WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW, Px { x: 300, y: 150, w: 200, h: 150 });
        names.0.push((top as isize, "TOPW"));
        show(top);
        stack::stack_in_front(me, game, want);
        check("4a topmost window in front, overlay still directly in front of the game", order(&names), "TOPW > OTHER > OVERLAY > GAME", true, "");
        BringWindowToTop(game);
        stack::stack_in_front(me, game, want);
        check("4b game raised: overlay in front of the game, behind the topmost window, and not topmost itself", order(&names), "TOPW > OVERLAY > GAME > OTHER", !crate::stack::topmost(me), "overlay became topmost");

        // 5. The game itself is a topmost window.
        SetWindowPos(game, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        stack::stack_in_front(me, game, want);
        check("5 topmost game: overlay joins the topmost layer, directly in front of the game", order(&names), "OVERLAY > GAME > TOPW > OTHER", crate::stack::topmost(me), "overlay not topmost");
        // and back to a normal game.
        SetWindowPos(game, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        stack::stack_in_front(me, game, want);
        check("6 game normal again: overlay leaves the topmost layer", order(&names), "TOPW > OVERLAY > GAME > OTHER", !crate::stack::topmost(me), "overlay still topmost");

        // 7. Moving: a new target rectangle is applied without changing the order.
        let moved = Px { x: 300, y: 330, w: 280, h: 190 };
        stack::stack_in_front(me, game, moved);
        check("7 new place applied", order(&names), "TOPW > OVERLAY > GAME > OTHER", rect_ok(me, moved), "rect not applied");

        // 8. The overlay never takes the foreground.
        let fg = GetForegroundWindow();
        check("8 overlay is not the foreground window", format!("{}", fg == me), "false", true, "");

        // 9. Finding the game by its program name (this program runs as RocketLeague.exe in this test).
        let exe = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        let mut seen = stack::Seen::default();
        let found = stack::game_window(&mut seen, &exe);
        // OTHER and OVERLAY belong to this process too: the biggest visible window without an owner must win.
        check("9 game window found by program name, biggest window chosen", format!("{}", found == Some(game)), "true", true, "");
        let again = stack::game_window(&mut seen, &exe);
        check("9b found again from the cache", format!("{}", again == Some(game)), "true", true, "");
        let mut none = stack::Seen::default();
        check("9c unknown program: nothing found", format!("{}", stack::game_window(&mut none, "NoSuchGame.exe").is_none()), "true", true, "");

        // 10. On screen: normal, minimized, hidden, restored.
        check("10a on screen", format!("{}", stack::on_screen(game)), "true", true, "");
        ShowWindow(game, SW_MINIMIZE);
        check("10b minimized is not on screen", format!("{}", stack::on_screen(game)), "false", true, "");
        ShowWindow(game, SW_RESTORE);
        check("10c restored is on screen again", format!("{}", stack::on_screen(game)), "true", true, "");
        ShowWindow(game, SW_HIDE);
        check("10d hidden is not on screen", format!("{}", stack::on_screen(game)), "false", true, "");
        ShowWindow(game, SW_SHOWNOACTIVATE);

        // 11. The game window is destroyed: the cache notices and finds nothing (the overlay then hides).
        DestroyWindow(game);
        let gone = stack::game_window(&mut seen, &exe);
        check("11 closed game window is not returned", format!("{}", gone.is_none()), "true", true, "");

        println!("{}", if FAILS == 0 { "ALL PASSED" } else { "SOME FAILED" });
        std::process::exit(if FAILS == 0 { 0 } else { 1 });
    }
}
