//! Reads Rocket League's own match feed while the game runs: live match, session totals,
//! match history, sounds for moments, and the small always-on-top overlay.

use crate::{logged, AppState};
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::Read;
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use underglow_core::game;
use underglow_core::stats::{self, Cue, Feed, Framer, Live, Record, Session, Tracker};
use underglow_core::{paths, sounds, util};

pub const OVERLAY: &str = "overlay";

#[derive(Default)]
pub struct Hub {
    tracker: Mutex<Tracker>,
    connected: AtomicBool,
    session_start: Mutex<u64>,
    history: Mutex<Vec<Record>>,
}

fn history_file() -> PathBuf {
    paths::root().join("stats").join("history.json")
}

impl Hub {
    pub fn load() -> Self {
        let history: Vec<Record> = util::read_json(&history_file()).unwrap_or_default();
        Self { session_start: Mutex::new(util::now_secs()), history: Mutex::new(history), ..Self::default() }
    }

    fn session(&self) -> Session {
        let since = self.session_start.lock().map(|s| *s).unwrap_or(0);
        self.history.lock().map(|h| stats::summarize(&h, since)).unwrap_or_default()
    }

    fn add(&self, records: Vec<Record>) {
        if records.is_empty() {
            return;
        }
        if let Ok(mut h) = self.history.lock() {
            h.extend(records);
            let extra = h.len().saturating_sub(stats::MAX_HISTORY);
            h.drain(..extra);
            if let Err(e) = util::write_json(&history_file(), &*h) {
                paths::log(&format!("could not save match history: {e}"));
            }
        }
    }

    /// For the Discord status: whether the feed is there, what the game shows now, and the session so far.
    pub(crate) fn now_showing(&self) -> (bool, Option<Live>, Session) {
        let live = self.tracker.lock().ok().and_then(|t| t.showing(util::now_secs()));
        (self.connected.load(Ordering::Relaxed), live, self.session())
    }

    pub(crate) fn feed(&self, app: &AppHandle) -> Snapshot {
        let settings = app.state::<AppState>().settings();
        Snapshot {
            connected: self.connected.load(Ordering::Relaxed),
            live: self.tracker.lock().ok().and_then(|t| t.live()),
            session: self.session(),
            show_session: settings.overlay,
            show_pad: settings.input_overlay,
        }
    }
}

/// What the Stats page and the overlay show. Sent as the `stats` event.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub(crate) connected: bool,
    pub(crate) live: Option<Live>,
    pub(crate) session: Session,
    /// Which parts the overlay draws.
    show_session: bool,
    show_pad: bool,
}

fn feed_ini(app: &AppHandle) -> Option<PathBuf> {
    app.path().document_dir().ok().map(|d| stats::ini_path(&d))
}

fn read_feed(app: &AppHandle) -> Option<Feed> {
    std::fs::read_to_string(feed_ini(app)?).ok().map(|t| stats::read_feed(&t))
}

fn wanted(app: &AppHandle) -> bool {
    app.state::<AppState>().settings().match_stats && game::process_running("RocketLeague.exe")
}

/// Runs for the whole app life. Sleeps while the game is closed or match stats are off.
pub fn watch(app: AppHandle) {
    loop {
        std::thread::sleep(Duration::from_secs(3));
        if !wanted(&app) {
            continue;
        }
        let port = read_feed(&app).map_or(stats::DEFAULT_PORT, |f| if f.port == 0 { stats::DEFAULT_PORT } else { f.port });
        let Ok(stream) = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_secs(1)) else {
            continue;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
        set_connected(&app, true);
        read_until_closed(&app, stream);
        let hub = app.state::<Hub>();
        let left = hub.tracker.lock().ok().and_then(|mut t| t.disconnected(util::now_secs()));
        hub.add(left.into_iter().collect());
        set_connected(&app, false);
    }
}

fn set_connected(app: &AppHandle, on: bool) {
    app.state::<Hub>().connected.store(on, Ordering::Relaxed);
    publish(app);
    sync_overlay(app.clone());
}

fn publish(app: &AppHandle) {
    let _ = app.emit("stats", app.state::<Hub>().feed(app));
}

fn read_until_closed(app: &AppHandle, mut stream: TcpStream) {
    let hub = app.state::<Hub>();
    let mut framer = Framer::default();
    let mut buf = vec![0u8; 64 * 1024];
    let mut last_sent = Instant::now() - Duration::from_secs(1);
    let mut asked = Instant::now();
    loop {
        // The game keeps sending, so switching match data off has to be noticed here too.
        if asked.elapsed() >= Duration::from_secs(3) {
            if !wanted(app) {
                return;
            }
            asked = Instant::now();
        }
        let n = match stream.read(&mut buf) {
            Ok(0) => return,
            Ok(n) => n,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                if wanted(app) {
                    continue;
                }
                return;
            }
            Err(_) => return,
        };
        let mut changed = false;
        let mut important = false;
        for (event, data) in framer.push(&buf[..n]) {
            let Ok(out) = hub.tracker.lock().map(|mut t| t.handle(&event, &data, util::now_secs())) else { return };
            changed |= event == "UpdateState";
            important |= !out.records.is_empty() || !out.cues.is_empty() || event.starts_with("Match");
            for cue in &out.cues {
                play_cue(app, *cue);
            }
            hub.add(out.records);
        }
        // The game may send many updates a second; the window needs about two.
        if important || (changed && last_sent.elapsed() >= Duration::from_millis(450)) {
            last_sent = Instant::now();
            publish(app);
        }
    }
}

// ── Sounds for moments ──────────────────────────────────────────────────────

fn cue_wav(id: &str) -> Result<PathBuf, String> {
    let file = paths::root().join("stats").join("sounds").join(format!("{}.wav", util::safe_name(id)));
    if !file.exists() {
        util::write_atomic(&file, &sounds::own_wav(id)?)?;
    }
    Ok(file)
}

fn play_cue(app: &AppHandle, cue: Cue) {
    let settings = app.state::<AppState>().settings();
    if let Some(id) = settings.cue_sounds.get(&cue) {
        let _ = logged("play a moment sound", cue_wav(id).and_then(|f| play_wav(&f)));
    }
}

/// Plays without waiting. A new sound cuts off the one before, which suits short cues.
#[cfg(windows)]
fn play_wav(file: &std::path::Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use winapi::um::playsoundapi::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
    let wide: Vec<u16> = file.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `wide` is a NUL-terminated path that outlives the call; with SND_FILENAME
    // and SND_ASYNC Windows copies what it needs before returning.
    let ok = unsafe { PlaySoundW(wide.as_ptr(), std::ptr::null_mut(), SND_ASYNC | SND_FILENAME | SND_NODEFAULT) };
    if ok == 0 {
        Err("Windows could not play the sound.".into())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn play_wav(_file: &std::path::Path) -> Result<(), String> {
    Ok(())
}

// ── Overlay window ──────────────────────────────────────────────────────────

const OVERLAY_WIDTH: f64 = 280.0;
const SESSION_HEIGHT: f64 = 106.0;
const PAD_HEIGHT: f64 = 116.0;
const MARGIN: f64 = 24.0;

/// Shows the overlay while the game's feed is connected and the player wants it, hides it
/// otherwise. Builds the window on its own thread: building one on the main thread hangs on Windows.
pub fn sync_overlay(app: AppHandle) {
    std::thread::spawn(move || {
        let settings = app.state::<AppState>().settings();
        let show = (settings.overlay || settings.input_overlay) && settings.match_stats && app.state::<Hub>().connected.load(Ordering::Relaxed);
        let height = if settings.overlay { SESSION_HEIGHT } else { 0.0 } + if settings.input_overlay { PAD_HEIGHT } else { 0.0 };
        publish(&app);
        let existing = app.get_webview_window(OVERLAY);
        if !show {
            if let Some(w) = existing {
                let _ = w.close();
            }
            return;
        }
        let window = match existing {
            Some(w) => w,
            None => {
                let built = WebviewWindowBuilder::new(&app, OVERLAY, WebviewUrl::App("index.html".into()))
                    .title("Underglow overlay")
                    .inner_size(OVERLAY_WIDTH, height)
                    .decorations(false)
                    .transparent(true)
                    .shadow(false)
                    .resizable(false)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .focused(false)
                    .focusable(false)
                    .build();
                match logged("open the overlay", built.map_err(|e| e.to_string())) {
                    Ok(w) => w,
                    Err(_) => return,
                }
            }
        };
        let _ = window.set_ignore_cursor_events(true);
        let _ = window.set_size(tauri::LogicalSize::new(OVERLAY_WIDTH, height));
        if let Ok(Some(monitor)) = window.primary_monitor() {
            let scale = monitor.scale_factor();
            let size = monitor.size().to_logical::<f64>(scale);
            let origin = monitor.position().to_logical::<f64>(scale);
            let right = settings.overlay_corner.ends_with("right");
            let bottom = settings.overlay_corner.starts_with("bottom");
            let x = if right { size.width - OVERLAY_WIDTH - MARGIN } else { MARGIN };
            let y = if bottom { size.height - height - MARGIN } else { MARGIN };
            let _ = window.set_position(tauri::LogicalPosition::new(origin.x + x, origin.y + y));
        }
        // A new window starts visible: hide it at once unless the game is in front.
        front::follow(&window, &mut front::Seen::default());
    });
}

/// The overlay belongs over the game only: hidden whenever another window is in front.
pub fn watch_focus(app: AppHandle) {
    let mut seen = front::Seen::default();
    loop {
        let wait = match app.get_webview_window(OVERLAY) {
            Some(window) => {
                front::follow(&window, &mut seen);
                200
            }
            None => 1000,
        };
        std::thread::sleep(Duration::from_millis(wait));
    }
}

/// Only asks Windows which window is in front and which program owns it; the game is never opened.
#[cfg(windows)]
mod front {
    use tauri::WebviewWindow;
    use winapi::um::handleapi::{CloseHandle, INVALID_HANDLE_VALUE};
    use winapi::um::tlhelp32::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use winapi::um::winuser::{
        GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible, SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE,
    };

    /// The last program found in front, so the process list is only read when that changes.
    #[derive(Default)]
    pub struct Seen(Option<(u32, bool)>);

    fn is_game(pid: u32) -> bool {
        // SAFETY: the snapshot handle is checked and closed; `entry` is a properly sized PROCESSENTRY32W.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return false;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snap, &mut entry);
            let mut found = false;
            while more != 0 {
                if entry.th32ProcessID == pid {
                    let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
                    found = String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case("RocketLeague.exe");
                    break;
                }
                more = Process32NextW(snap, &mut entry);
            }
            CloseHandle(snap);
            found
        }
    }

    pub fn follow(window: &WebviewWindow, seen: &mut Seen) {
        let Ok(handle) = window.hwnd() else { return };
        let hwnd = handle.0 as winapi::shared::windef::HWND;
        let mut pid = 0u32;
        // SAFETY: plain queries; a null foreground window leaves `pid` at 0.
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
        let game = match seen.0 {
            Some((last, game)) if last == pid => game,
            _ => {
                let game = pid != 0 && is_game(pid);
                seen.0 = Some((pid, game));
                game
            }
        };
        // SAFETY: `hwnd` is the live overlay window; none of these calls moves the focus.
        unsafe {
            if game != (IsWindowVisible(hwnd) != 0) {
                ShowWindow(hwnd, if game { SW_SHOWNOACTIVATE } else { SW_HIDE });
                if game {
                    SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod front {
    #[derive(Default)]
    pub struct Seen;
    pub fn follow(_window: &tauri::WebviewWindow, _seen: &mut Seen) {}
}

// ── Commands ────────────────────────────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsInfo {
    #[serde(flatten)]
    now: Snapshot,
    /// Newest first.
    history: Vec<Record>,
    /// None when the game has not written its settings file yet.
    feed: Option<Feed>,
    session_start: u64,
}

#[tauri::command]
pub async fn stats_info(app: AppHandle) -> Result<StatsInfo, String> {
    crate::blocking(app, |app, _| {
        let hub = app.state::<Hub>();
        let history = hub.history.lock().map(|h| h.iter().rev().cloned().collect()).unwrap_or_default();
        Ok(StatsInfo {
            now: hub.feed(app),
            history,
            feed: read_feed(app),
            session_start: hub.session_start.lock().map(|s| *s).unwrap_or(0),
        })
    })
    .await
}

#[tauri::command]
pub fn stats_snapshot(app: AppHandle, hub: tauri::State<'_, Hub>) -> Snapshot {
    hub.feed(&app)
}

#[tauri::command]
pub fn stats_new_session(app: AppHandle) {
    if let Ok(mut s) = app.state::<Hub>().session_start.lock() {
        *s = util::now_secs();
    }
    publish(&app);
}

#[tauri::command]
pub fn stats_clear_history(app: AppHandle) -> Result<(), String> {
    let hub = app.state::<Hub>();
    hub.history.lock().map_err(|e| e.to_string())?.clear();
    util::write_json(&history_file(), &Vec::<Record>::new())?;
    publish(&app);
    Ok(())
}

/// Turns the game's feed on. The game reads this file when it starts.
#[tauri::command]
pub async fn stats_enable_feed(app: AppHandle) -> Result<(), String> {
    logged(
        "switch the match feed on",
        crate::blocking(app, |app, _| {
            if game::process_running("RocketLeague.exe") {
                return Err("Close Rocket League first. It rewrites this setting when it closes.".into());
            }
            let ini = feed_ini(app).ok_or("Could not find your Documents folder.")?;
            let old = std::fs::read_to_string(&ini).unwrap_or_default();
            util::write_atomic(&ini, stats::enable_feed(&old).as_bytes())
        })
        .await,
    )
}

#[tauri::command]
pub async fn stats_test_sound(app: AppHandle, id: String) -> Result<(), String> {
    crate::blocking(app, move |_, _| cue_wav(&id).and_then(|f| play_wav(&f))).await
}

pub type CueSounds = BTreeMap<Cue, String>;
