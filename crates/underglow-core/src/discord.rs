//! Discord status ("Rich Presence") through the Discord app running on the same PC.
//! The local connection is a named pipe with small framed JSON messages.

use crate::stats::{Live, Session};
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

pub const OP_HANDSHAKE: u32 = 0;
pub const OP_FRAME: u32 = 1;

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

/// What the status says. `playlist` is a display name when known.
pub fn activity(live: Option<&Live>, playlist: Option<&str>, session: &Session) -> Activity {
    let record = if session.wins + session.losses > 0 {
        Some(format!("Session {} W, {} L", session.wins, session.losses))
    } else {
        None
    };
    match live {
        Some(m) if m.my_team.is_some() => {
            let us = usize::from(m.my_team.unwrap_or(0));
            let score = format!("{}:{}", m.teams[us].score, m.teams[1 - us].score);
            let details = match playlist {
                Some(p) => format!("{p} on {}", m.arena),
                None => format!("Match on {}", m.arena),
            };
            let state = match &record {
                Some(r) => format!("{score}, {r}"),
                None => score,
            };
            Activity { details, state }
        }
        _ => Activity { details: "In the menus".into(), state: record.unwrap_or_default() },
    }
}

pub fn set_activity(pid: u32, a: Option<&Activity>, started: u64, nonce: u64) -> Vec<u8> {
    let activity = a.map(|a| {
        let mut v = json!({ "details": a.details, "timestamps": { "start": started } });
        // Discord rejects a status line shorter than two characters.
        if a.state.chars().count() >= 2 {
            v["state"] = json!(a.state);
        }
        v
    });
    frame(
        OP_FRAME,
        &json!({ "cmd": "SET_ACTIVITY", "args": { "pid": pid, "activity": activity }, "nonce": nonce.to_string() }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stats::Team;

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
    fn status_text_follows_the_match() {
        let session = Session { wins: 3, losses: 1, ..Session::default() };
        let live = Live {
            arena: "Mannfield".into(),
            my_team: Some(1),
            teams: [Team { score: 1, color: String::new() }, Team { score: 2, color: String::new() }],
            ..Live::default()
        };
        let a = activity(Some(&live), Some("Ranked doubles"), &session);
        assert_eq!(a.details, "Ranked doubles on Mannfield");
        assert_eq!(a.state, "2:1, Session 3 W, 1 L");
        let menus = activity(None, None, &Session::default());
        assert_eq!(menus.details, "In the menus");
        let body: Value = serde_json::from_slice(&set_activity(7, Some(&menus), 10, 1)[8..]).unwrap();
        assert!(body["args"]["activity"].get("state").is_none());
        assert_eq!(body["args"]["pid"], 7);
    }
}
