//! Shows the current match as your Discord status while Rocket League runs.
//! Talks only to the Discord app on this PC; nothing goes to the internet from here.

use crate::match_stats::Hub;
use crate::AppState;
use std::fs::File;
use std::io::{Read, Write};
use std::time::Duration;
use tauri::{AppHandle, Manager};
use underglow_core::discord::{self, Activity};
use underglow_core::{game, stats, util};

struct Conn {
    pipe: File,
    nonce: u64,
    app_id: String,
}

impl Conn {
    fn open(app_id: &str) -> Option<Self> {
        if !cfg!(windows) {
            return None;
        }
        (0..10).find_map(|i| {
            let pipe = std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}")).ok()?;
            let mut c = Self { pipe, nonce: 0, app_id: app_id.to_string() };
            c.send(&discord::handshake(app_id)).ok()?;
            Some(c)
        })
    }

    /// Sends one message and reads Discord's reply, which it always sends.
    fn send(&mut self, msg: &[u8]) -> std::io::Result<()> {
        self.pipe.write_all(msg)?;
        let mut head = [0u8; 8];
        self.pipe.read_exact(&mut head)?;
        let (_, len) = discord::header(head);
        if len > 1 << 20 {
            return Err(std::io::Error::other("reply too large"));
        }
        let mut body = vec![0u8; len];
        self.pipe.read_exact(&mut body)
    }

    fn set(&mut self, a: Option<&Activity>, started: u64) -> std::io::Result<()> {
        self.nonce += 1;
        let msg = discord::set_activity(std::process::id(), a, started, self.nonce);
        self.send(&msg)
    }
}

/// Discord accepts about five status changes in 20 seconds, so this looks every 15.
pub fn watch(app: AppHandle) {
    let mut conn: Option<Conn> = None;
    let mut shown: Option<Activity> = None;
    let mut started = 0;
    loop {
        std::thread::sleep(Duration::from_secs(15));
        let settings = app.state::<AppState>().settings();
        let id = discord::app_id(&settings.discord_app_id);
        // A different application means a new connection; the old status is cleared first.
        if conn.as_ref().is_some_and(|c| Some(&c.app_id) != id.as_ref()) {
            if let Some(mut c) = conn.take() {
                let _ = c.set(None, 0);
            }
            shown = None;
        }
        let playing = settings.discord_status && id.is_some() && game::process_running("RocketLeague.exe");
        if !playing {
            if let Some(mut c) = conn.take() {
                let _ = c.set(None, 0);
            }
            shown = None;
            started = 0;
            continue;
        }
        if started == 0 {
            started = util::now_secs();
        }
        let snap = app.state::<Hub>().feed(&app);
        let want = discord::activity(snap.live.as_ref(), stats::playlist_name(snap.live.as_ref().and_then(|l| l.playlist)), &snap.session);
        if shown.as_ref() == Some(&want) && conn.is_some() {
            continue;
        }
        if conn.is_none() {
            conn = id.as_deref().and_then(Conn::open);
        }
        let Some(c) = conn.as_mut() else { continue };
        if c.set(Some(&want), started).is_ok() {
            shown = Some(want);
        } else {
            // Discord was closed or restarted; connect again next time.
            conn = None;
            shown = None;
        }
    }
}
