//! Shows what you are doing in Rocket League as your Discord status, the whole time the game runs.
//! Talks only to the Discord app on this PC; nothing goes to the internet from here.

use crate::match_stats::Hub;
use crate::AppState;
use std::fs::File;
use std::io::{Read, Write};
use std::time::Duration;
use tauri::{AppHandle, Manager};
use underglow_core::discord::{self, Activity};
use underglow_core::{game, paths, util};

struct Conn {
    pipe: File,
    nonce: u64,
    app_id: String,
    /// Ask for our own title. Switched off for this connection if Discord refuses it.
    titled: bool,
    /// The process the status belongs to. Discord shows the status of the window in front, so this is the game's
    /// process, not Underglow's: otherwise another app reporting the game (a clip recorder, say) always wins.
    pid: u32,
    logged: bool,
}

impl Conn {
    fn open(app_id: &str) -> Option<Self> {
        if !cfg!(windows) {
            return None;
        }
        (0..10).find_map(|i| {
            let pipe = std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}")).ok()?;
            let mut c = Self { pipe, nonce: 0, app_id: app_id.to_string(), titled: true, logged: false, pid: std::process::id() };
            let (op, body) = c.send(&discord::handshake(app_id)).ok()?;
            if op == discord::OP_CLOSE {
                paths::log(&format!("Discord closed the connection: {}", String::from_utf8_lossy(&body)));
                return None;
            }
            Some(c)
        })
    }

    /// Sends one message and reads Discord's reply, which it always sends: (opcode, body).
    fn send(&mut self, msg: &[u8]) -> std::io::Result<(u32, Vec<u8>)> {
        self.pipe.write_all(msg)?;
        let mut head = [0u8; 8];
        self.pipe.read_exact(&mut head)?;
        let (op, len) = discord::header(head);
        if len > 1 << 20 {
            return Err(std::io::Error::other("reply too large"));
        }
        let mut body = vec![0u8; len];
        self.pipe.read_exact(&mut body)?;
        Ok((op, body))
    }

    /// An error means the connection is gone. A refused status is only logged, so it is not retried every few seconds.
    fn set(&mut self, a: Option<&Activity>, started: u64) -> std::io::Result<()> {
        loop {
            self.nonce += 1;
            let msg = discord::set_activity(self.pid, a, started, self.nonce, self.titled);
            let (op, body) = self.send(&msg)?;
            if op == discord::OP_CLOSE {
                return Err(std::io::Error::other("Discord closed the connection"));
            }
            match discord::answer(&body) {
                Ok(title) => {
                    if a.is_some() && !self.logged {
                        self.logged = true;
                        paths::log(&format!("Discord status is on, title: {}", title.as_deref().unwrap_or("not said")));
                    }
                    return Ok(());
                }
                Err(why) => {
                    paths::log(&format!("Discord refused the status: {why}"));
                    // Once more without our own title.
                    if !std::mem::take(&mut self.titled) {
                        return Ok(());
                    }
                }
            }
        }
    }
}

/// Discord accepts about five status changes in 20 seconds, so this looks every 5 and sends only changes.
pub fn watch(app: AppHandle) {
    let mut conn: Option<Conn> = None;
    let mut shown: Option<Activity> = None;
    let mut started = 0;
    loop {
        std::thread::sleep(Duration::from_secs(5));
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
        let (connected, live, session) = app.state::<Hub>().now_showing();
        let want = discord::activity(live.as_ref(), connected, &session);
        let game_pid = crate::hung_game::os::game_pid().unwrap_or_else(std::process::id);
        if shown.as_ref() == Some(&want) && conn.as_ref().is_some_and(|c| c.pid == game_pid) {
            continue;
        }
        if conn.is_none() {
            conn = id.as_deref().and_then(Conn::open);
        }
        let Some(c) = conn.as_mut() else { continue };
        if c.pid != game_pid {
            // The status moves from the old process to the game: clear it there first.
            let _ = c.set(None, 0);
            c.pid = game_pid;
        }
        if c.set(Some(&want), started).is_ok() {
            shown = Some(want);
        } else {
            // Discord was closed or restarted; connect again next time.
            conn = None;
            shown = None;
        }
    }
}
