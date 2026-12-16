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
use underglow_core::{paths, ranks, sounds, util};

pub const OVERLAY: &str = "overlay";

#[derive(Default)]
pub struct Hub {
    tracker: Mutex<Tracker>,
    connected: AtomicBool,
    session_start: Mutex<u64>,
    history: Mutex<Vec<Record>>,
    /// Peak ratings of the players on screen, filled by `watch_peaks`.
    peaks: Mutex<ranks::Peaks>,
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

    /// Adds the Peak tag of every player when the setting is on, and tells `watch_peaks` who to look up (nobody
    /// when it is off or no match is on screen).
    fn with_peaks(&self, mut live: Option<Live>, on: bool, main: ranks::Mode) -> Option<Live> {
        let Ok(mut peaks) = self.peaks.lock() else { return live };
        let Some(live) = live.as_mut().filter(|_| on) else {
            peaks.want(Vec::new());
            return live;
        };
        let profiles: Vec<Option<ranks::Profile>> = live.players.iter().map(|p| ranks::profile_of(&p.primary_id, &p.name)).collect();
        // The player's own peak is the one they know, so everybody else is looked up first.
        let mut order: Vec<(bool, &ranks::Profile)> = live.players.iter().zip(&profiles).filter_map(|(p, f)| Some((p.me, f.as_ref()?))).collect();
        order.sort_by_key(|(me, _)| *me);
        peaks.want(order.into_iter().map(|(_, f)| f.clone()).collect());
        // Bots and players of unknown platforms have no page, which reads the same as an unknown player.
        let mut views: Vec<Option<ranks::PeakView>> = profiles
            .iter()
            .map(|profile| {
                Some(match profile {
                    Some(f) => peaks.view(f),
                    None => ranks::PeakView::new(ranks::PeakStatus::Missing, ranks::Ratings::default()),
                })
            })
            .collect();
        ranks::mark_crowns(&mut views, main);
        for (player, view) in live.players.iter_mut().zip(views) {
            player.peak = view;
        }
        Some(live.clone())
    }

    pub(crate) fn feed(&self, app: &AppHandle) -> Snapshot {
        let settings = app.state::<AppState>().settings();
        let live = self.tracker.lock().ok().and_then(|t| t.live());
        Snapshot {
            connected: self.connected.load(Ordering::Relaxed),
            live: self.with_peaks(live, settings.peak_mmr && settings.match_stats, settings.peak_main),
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

// ── Peak ratings ────────────────────────────────────────────────────────────

/// Runs for the whole app life. While the Peak setting is on it reads one player's page at a time, with the pause
/// rlstats.net asks for between pages, and shows each answer as soon as it is in.
pub fn watch_peaks(app: AppHandle) {
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let settings = app.state::<AppState>().settings();
        if !(settings.peak_mmr && settings.match_stats) {
            continue;
        }
        let hub = app.state::<Hub>();
        let Some(profile) = hub.peaks.lock().ok().and_then(|p| p.next_due(util::now_secs())) else { continue };
        let result = ranks::fetch_peaks(&profile);
        if let Err(e) = &result {
            // No name in the log: it holds what Underglow did, not who was in the match.
            paths::log(&format!("peak MMR lookup failed ({}): {e}", profile.platform));
        }
        if let Ok(mut peaks) = hub.peaks.lock() {
            peaks.store(&profile, result, util::now_secs());
        }
        publish(&app);
        std::thread::sleep(ranks::CRAWL_DELAY);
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
const PAD_HEIGHT: f64 = 190.0;
const BOX_GAP: f64 = 8.0;
const MARGIN: f64 = 24.0;

/// Size (logical pixels) and corner of the overlay for the current settings.
struct Target {
    width: f64,
    height: f64,
    corner: String,
}

fn overlay_target(settings: &crate::Settings) -> Target {
    let boxes: Vec<f64> = [settings.overlay.then_some(SESSION_HEIGHT), settings.input_overlay.then_some(PAD_HEIGHT)].into_iter().flatten().collect();
    let height = boxes.iter().sum::<f64>() + BOX_GAP * boxes.len().saturating_sub(1) as f64;
    Target { width: OVERLAY_WIDTH, height, corner: settings.overlay_corner.clone() }
}

/// Shows the overlay while the game's feed is connected and the player wants it, hides it
/// otherwise. Builds the window on its own thread: building one on the main thread hangs on Windows.
pub fn sync_overlay(app: AppHandle) {
    std::thread::spawn(move || {
        let settings = app.state::<AppState>().settings();
        let show = (settings.overlay || settings.input_overlay) && settings.match_stats && app.state::<Hub>().connected.load(Ordering::Relaxed);
        let target = overlay_target(&settings);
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
                // Built hidden and not always-on-top: `front::follow` shows it over the game and keeps it
                // directly in front of the game's window, behind any other window that covers the game.
                let built = WebviewWindowBuilder::new(&app, OVERLAY, WebviewUrl::App("index.html".into()))
                    .title("Underglow overlay")
                    .inner_size(target.width, target.height)
                    .decorations(false)
                    .transparent(true)
                    .shadow(false)
                    .resizable(false)
                    .visible(false)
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
        front::follow(&window, &mut front::Seen::default(), &target);
    });
}

/// Keeps the overlay over the game's window and nowhere else. It stays while another program has the focus
/// (a second screen, say), but never covers a window that is itself in front of the game.
pub fn watch_focus(app: AppHandle) {
    let (wake, woken) = std::sync::mpsc::channel::<()>();
    front::watch_events(wake);
    let mut seen = front::Seen::default();
    loop {
        let wait = match app.get_webview_window(OVERLAY) {
            Some(window) => {
                front::follow(&window, &mut seen, &overlay_target(&app.state::<AppState>().settings()));
                100
            }
            None => 1000,
        };
        // Windows tells us when the front window changes, so the overlay follows at once instead of at the next tick.
        let _ = woken.recv_timeout(Duration::from_millis(wait));
        while woken.try_recv().is_ok() {}
    }
}

/// Only asks Windows about windows (which is in front, where the game is) and which program owns them; the game
/// is never opened. The overlay is placed in the window stack directly in front of the game's window.
#[cfg(windows)]
mod front {
    use super::{Target, MARGIN};
    use crate::stack::{game_window, on_screen};
    pub use crate::stack::Seen;
    use std::ptr::null_mut;
    use std::sync::mpsc::Sender;
    use std::sync::OnceLock;
    use tauri::WebviewWindow;
    use underglow_core::overlay::{corner_rect, scale_at, Px};
    use winapi::shared::minwindef::DWORD;
    use winapi::shared::ntdef::LONG;
    use winapi::shared::windef::{HWINEVENTHOOK, HWND, POINT, RECT};
    use winapi::um::winuser::{
        ClientToScreen, DispatchMessageW, GetClientRect, GetMessageW, IsWindowVisible, SetWinEventHook, ShowWindow, TranslateMessage,
        EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, MSG, SW_HIDE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    };

    /// Puts the overlay in the game's top-left..bottom-right corner area, directly in front of the game's window,
    /// or hides it while the game cannot be seen. A window in front of the game stays in front of the overlay.
    pub fn follow(window: &WebviewWindow, seen: &mut Seen, target: &Target) {
        let Ok(handle) = window.hwnd() else { return };
        let me = handle.0 as HWND;
        let game = game_window(seen, "RocketLeague.exe").filter(|g| on_screen(*g));
        // SAFETY: `me` is the live overlay window and `game` was just checked; none of these calls moves the focus.
        unsafe {
            let shown = IsWindowVisible(me) != 0;
            let hide = || {
                if shown {
                    ShowWindow(me, SW_HIDE);
                }
            };
            let Some(game) = game else { return hide() };
            // The game's drawing area in screen pixels.
            let mut client: RECT = std::mem::zeroed();
            let mut origin = POINT { x: 0, y: 0 };
            GetClientRect(game, &mut client);
            ClientToScreen(game, &mut origin);
            let area = Px { x: origin.x, y: origin.y, w: client.right - client.left, h: client.bottom - client.top };
            if area.w < 200 || area.h < 120 {
                return hide();
            }
            let screens: Vec<(Px, f64)> = window
                .available_monitors()
                .unwrap_or_default()
                .iter()
                .map(|m| (Px { x: m.position().x, y: m.position().y, w: m.size().width as i32, h: m.size().height as i32 }, m.scale_factor()))
                .collect();
            let want = corner_rect(area, scale_at(&screens, area.x + area.w / 2, area.y + area.h / 2), target.width, target.height, MARGIN, &target.corner);
            crate::stack::stack_in_front(me, game, want);
        }
    }

    static WAKE: OnceLock<Sender<()>> = OnceLock::new();

    unsafe extern "system" fn front_changed(_: HWINEVENTHOOK, _: DWORD, _: HWND, _: LONG, _: LONG, _: DWORD, _: DWORD) {
        if let Some(tx) = WAKE.get() {
            let _ = tx.send(());
        }
    }

    /// Wakes `wake` whenever Windows reports a change of the front window, a window switch, or a minimize.
    /// The hook only listens (it runs in this program, nothing is injected anywhere).
    pub fn watch_events(wake: Sender<()>) {
        if WAKE.set(wake).is_err() {
            return;
        }
        std::thread::spawn(|| {
            // SAFETY: an out-of-context hook delivers its events as messages to this thread, which pumps them below.
            unsafe {
                let hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, null_mut(), Some(front_changed), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
                if hook.is_null() {
                    return;
                }
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        });
    }
}

#[cfg(not(windows))]
mod front {
    use super::Target;
    #[derive(Default)]
    pub struct Seen;
    pub fn follow(_window: &tauri::WebviewWindow, _seen: &mut Seen, _target: &Target) {}
    pub fn watch_events(_wake: std::sync::mpsc::Sender<()>) {}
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
