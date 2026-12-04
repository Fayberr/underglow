//! Discord status ("Rich Presence") through the Discord app running on the same PC.
//! The local connection is a named pipe with small framed JSON messages.

use crate::stats::{self, Live, Session};
use serde_json::{json, Value};

/// Underglow's Discord application, which names the status. The ID is public (not a secret).
/// Left empty (forks), the Stats page asks the player for the ID of an application of their own.
pub const APP_ID: &str = "1578506442758164631";

/// Discord application IDs are 17 to 20 digits.
pub fn valid_app_id(id: &str) -> bool {
    (17..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

/// The application to use: the player's own when they pasted a valid one, else the built-in one.
pub fn app_id(own: &str) -> Option<String> {
    let own = own.trim();
    if valid_app_id(own) {
        Some(own.to_string())
    } else if valid_app_id(APP_ID) {
        Some(APP_ID.to_string())
    } else {
        None
    }
}

/// The title of the status ("Playing ..."), asked for in place of the application's name.
pub const TITLE: &str = "Rocket League with Underglow";
/// Where the button on the status leads.
pub const SITE: &str = "https://underglow.fayber.dev";
/// The picture on the status. Discord fetches it itself.
pub const IMAGE: &str = "https://underglow.fayber.dev/presence.png";

pub const OP_HANDSHAKE: u32 = 0;
pub const OP_FRAME: u32 = 1;
/// Discord is ending the connection, for example because it does not know the application.
pub const OP_CLOSE: u32 = 2;

pub fn frame(op: u32, body: &Value) -> Vec<u8> {
    let data = body.to_string().into_bytes();
    let mut out = Vec::with_capacity(8 + data.len());
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// Reads the header of a reply: (opcode, body length).
pub fn header(bytes: [u8; 8]) -> (u32, usize) {
    let op = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let len = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    (op, len as usize)
}

pub fn handshake(app_id: &str) -> Vec<u8> {
    frame(OP_HANDSHAKE, &json!({ "v": 1, "client_id": app_id }))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Activity {
    pub details: String,
    pub state: String,
}

/// What the status says. `live` is what the game is showing now, None in the menus. `connected` is false while
/// the game's match feed is not there, and then nothing is known beyond that the game runs.
pub fn activity(live: Option<&Live>, connected: bool, session: &Session) -> Activity {
    let record = if session.wins + session.losses > 0 {
        format!("Session {} W, {} L", session.wins, session.losses)
    } else {
        String::new()
    };
    if !connected {
        return Activity { details: String::new(), state: record };
    }
    let Some(m) = live.filter(|m| !m.players.is_empty()) else {
        return Activity { details: "In the menus".into(), state: record };
    };
    let mode = stats::playlist_name(m.playlist);
    if stats::is_practice(m.playlist) {
        return Activity { details: mode.unwrap_or("Training").into(), state: m.arena.clone() };
    }
    // The player's own score first. Watching a match has no side, so blue comes first.
    let us = usize::from(m.my_team.unwrap_or(0));
    let score = format!("{}:{}", m.teams[us].score, m.teams[1 - us].score);
    Activity {
        details: format!("{} on {}", mode.unwrap_or("Match"), m.arena),
        state: if record.is_empty() { score } else { format!("{score}, {record}") },
    }
}

/// `titled` asks for [`TITLE`]; without it Discord shows the application's name.
pub fn set_activity(pid: u32, a: Option<&Activity>, started: u64, nonce: u64, titled: bool) -> Vec<u8> {
    let activity = a.map(|a| {
        let mut v = json!({
            "timestamps": { "start": started },
            "assets": { "large_image": IMAGE, "large_text": "Underglow" },
            // Discord shows buttons to other people only, never to the player.
            "buttons": [{ "label": "Get Underglow", "url": SITE }],
        });
        if titled {
            v["name"] = json!(TITLE);
        }
        // Discord rejects a status line shorter than two characters.
        for (key, line) in [("details", &a.details), ("state", &a.state)] {
            if line.chars().count() >= 2 {
                v[key] = json!(line);
            }
        }
        v
    });
    frame(
        OP_FRAME,
        &json!({ "cmd": "SET_ACTIVITY", "args": { "pid": pid, "activity": activity }, "nonce": nonce.to_string() }),
    )
}

/// Reads Discord's answer to a status: the title it will show (when it says), or why it refused.
pub fn answer(body: &[u8]) -> Result<Option<String>, String> {
    let v: Value = serde_json::from_slice(body).map_err(|e| e.to_string())?;
    if v["evt"] == "ERROR" {
        return Err(v["data"]["message"].as_str().unwrap_or("no reason given").to_string());
    }
    Ok(v["data"]["name"].as_str().map(str::to_string))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::{Player, Team};

    #[test]
    fn frames_carry_opcode_and_length() {
        let f = handshake("123");
        let (op, len) = header(f[..8].try_into().unwrap());
        assert_eq!((op, len), (OP_HANDSHAKE, f.len() - 8));
        let body: Value = serde_json::from_slice(&f[8..]).unwrap();
        assert_eq!(body["client_id"], "123");
    }

    #[test]
    fn app_id_must_be_digits() {
        assert_eq!(app_id(" 1290556999087554570 ").as_deref(), Some("1290556999087554570"));
        assert!(!valid_app_id("12905569990875545a0"));
        assert!(!valid_app_id("1234"));
        assert_eq!(app_id("").as_deref(), Some(APP_ID));
        assert_eq!(app_id("not an id").as_deref(), Some(APP_ID));
    }

    #[test]
    fn status_text_follows_what_the_game_is_doing() {
        let session = Session { wins: 3, losses: 1, ..Session::default() };
        let live = |playlist, my_team| Live {
            arena: "Mannfield".into(),
            playlist: Some(playlist),
            my_team,
            teams: [Team { score: 1, color: String::new() }, Team { score: 2, color: String::new() }],
            players: vec![Player::default()],
            ..Live::default()
        };
        let say = |l: Option<Live>, connected| {
            let a = activity(l.as_ref(), connected, &session);
            (a.details, a.state)
        };
        let is = |d: &str, s: &str| (d.to_string(), s.to_string());
        assert_eq!(say(Some(live(11, Some(1))), true), is("Ranked doubles on Mannfield", "2:1, Session 3 W, 1 L"));
        assert_eq!(say(Some(live(1, None)), true), is("Casual duel on Mannfield", "1:2, Session 3 W, 1 L"));
        assert_eq!(say(Some(live(9, Some(0))), true), is("Free play", "Mannfield"));
        assert_eq!(say(Some(live(21, Some(0))), true), is("Custom training", "Mannfield"));
        assert_eq!(say(Some(live(999, Some(0))), true), is("Match on Mannfield", "1:2, Session 3 W, 1 L"));
        assert_eq!(say(None, true), is("In the menus", "Session 3 W, 1 L"));
        assert_eq!(say(None, false), is("", "Session 3 W, 1 L"));
        // Nothing known: no empty lines are sent, Discord rejects them.
        let bare = activity(None, false, &Session::default());
        let body: Value = serde_json::from_slice(&set_activity(7, Some(&bare), 10, 1, true)[8..]).unwrap();
        assert!(body["args"]["activity"].get("details").is_none() && body["args"]["activity"].get("state").is_none());
        let menus = activity(None, true, &Session::default());
        let body: Value = serde_json::from_slice(&set_activity(7, Some(&menus), 10, 1, true)[8..]).unwrap();
        assert_eq!(body["args"]["activity"]["details"], "In the menus");
        assert_eq!(body["args"]["pid"], 7);
    }

    #[test]
    fn status_carries_title_picture_and_button() {
        let menus = activity(None, true, &Session::default());
        let sent = |titled| -> Value { serde_json::from_slice(&set_activity(7, Some(&menus), 10, 1, titled)[8..]).unwrap() };
        let a = &sent(true)["args"]["activity"];
        assert_eq!(a["name"], TITLE);
        assert_eq!(a["assets"]["large_image"], IMAGE);
        assert_eq!(a["buttons"], json!([{ "label": "Get Underglow", "url": SITE }]));
        // Discord's limit for a button label.
        assert!(a["buttons"][0]["label"].as_str().unwrap().len() <= 32);
        assert!(sent(false)["args"]["activity"].get("name").is_none());
        // Clearing the status sends no activity at all.
        let cleared: Value = serde_json::from_slice(&set_activity(7, None, 0, 2, true)[8..]).unwrap();
        assert!(cleared["args"]["activity"].is_null());
    }

    #[test]
    fn answers_say_what_is_shown_or_why_not() {
        assert_eq!(answer(br#"{"cmd":"SET_ACTIVITY","data":{"name":"Underglow"},"evt":null}"#), Ok(Some("Underglow".into())));
        assert_eq!(answer(br#"{"cmd":"SET_ACTIVITY","data":null,"evt":null}"#), Ok(None));
        assert_eq!(answer(br#"{"cmd":"SET_ACTIVITY","data":{"code":4000,"message":"no"},"evt":"ERROR"}"#), Err("no".into()));
    }
}
