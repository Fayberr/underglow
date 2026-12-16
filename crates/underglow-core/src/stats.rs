//! Rocket League's official Stats API: the game itself serves match data on a local port.
//! This only reads it. The stream is JSON objects written back to back, and `Data` is a JSON
//! string inside them (checked against a live online match, 2026-12-04). Speeds are km/h.
//! The game exposes boost and car speed for the player's own team only, which is how the
//! player's team is told apart.

use crate::ranks;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const DEFAULT_PORT: u16 = 49123;
const MAX_BUFFER: usize = 4 * 1024 * 1024;
/// Seconds without an update after which the game no longer shows what it last reported.
const STALE: u64 = 20;
pub const MAX_HISTORY: usize = 500;

// ── Framing ─────────────────────────────────────────────────────────────────

#[derive(Default)]
pub struct Framer(Vec<u8>);

impl Framer {
    /// Adds received bytes and returns every message that is now complete.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<(String, Value)> {
        self.0.extend_from_slice(bytes);
        let mut out = Vec::new();
        loop {
            let start = self.0.iter().position(|b| *b == b'{').unwrap_or(self.0.len());
            self.0.drain(..start);
            if self.0.is_empty() {
                break;
            }
            let mut stream = serde_json::Deserializer::from_slice(&self.0).into_iter::<Value>();
            match stream.next() {
                Some(Ok(v)) => {
                    let used = stream.byte_offset();
                    self.0.drain(..used);
                    out.extend(envelope(v));
                }
                // Not all of it has arrived yet.
                Some(Err(e)) if e.is_eof() && self.0.len() < MAX_BUFFER => break,
                // Broken data: skip past this brace and look for the next object.
                _ => {
                    self.0.remove(0);
                }
            }
        }
        out
    }
}

fn envelope(mut v: Value) -> Option<(String, Value)> {
    let event = v.get("Event")?.as_str()?.to_string();
    let data = match v.get_mut("Data")?.take() {
        Value::String(s) => serde_json::from_str(&s).ok()?,
        other => other,
    };
    Some((event, data))
}

// ── What the app shows ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Player {
    pub name: String,
    pub team: u8,
    pub score: u32,
    pub goals: u32,
    pub assists: u32,
    pub saves: u32,
    pub shots: u32,
    pub demos: u32,
    /// Known for the player's own team only.
    pub boost: Option<u8>,
    pub me: bool,
    /// The game's account string for the player ("Epic|…|0"), kept to look the player up.
    #[serde(skip)]
    pub primary_id: String,
    /// Peak 2v2 rating for the Peak tag. Filled in by the app only while the setting is on.
    pub peak: Option<ranks::PeakView>,
    #[serde(skip)]
    shortcut: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Team {
    pub score: u32,
    /// "#RRGGBB"
    pub color: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Goal {
    pub scorer: String,
    pub speed: f32,
    pub mine: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Live {
    pub arena: String,
    pub playlist: Option<i64>,
    pub time_seconds: i64,
    pub overtime: bool,
    pub replay: bool,
    pub my_team: Option<u8>,
    pub teams: [Team; 2],
    pub players: Vec<Player>,
    pub last_goal: Option<Goal>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Win,
    Loss,
    /// Left early, or the game called it off.
    Unfinished,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Record {
    pub ended_at: u64,
    pub arena: String,
    pub playlist: Option<i64>,
    pub outcome: Outcome,
    pub overtime: bool,
    pub score_us: u32,
    pub score_them: u32,
    pub points: u32,
    pub goals: u32,
    pub assists: u32,
    pub saves: u32,
    pub shots: u32,
    pub demos: u32,
    /// Fastest goal the player scored, in km/h.
    pub fastest_goal: Option<f32>,
}

impl Default for Record {
    fn default() -> Self {
        Self {
            ended_at: 0, arena: String::new(), playlist: None, outcome: Outcome::Unfinished, overtime: false,
            score_us: 0, score_them: 0, points: 0, goals: 0, assists: 0, saves: 0, shots: 0, demos: 0, fastest_goal: None,
        }
    }
}

/// Moments a player can give their own sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Cue {
    MyGoal,
    TeamGoal,
    TheirGoal,
    Save,
    EpicSave,
    Demo,
    Win,
    Loss,
}

#[derive(Debug, Default, PartialEq)]
pub struct Output {
    pub cues: Vec<Cue>,
    pub records: Vec<Record>,
}

// ── Tracking ────────────────────────────────────────────────────────────────

#[derive(Default)]
struct Match {
    guid: String,
    /// When the last update arrived.
    seen: u64,
    playlist: Option<i64>,
    live: Live,
    /// Updates in which only this team showed boost.
    team_votes: [u32; 2],
    /// Updates in which both did, which means watching rather than playing.
    watching_votes: u32,
    /// Which car the camera followed, by (team, shortcut).
    camera_votes: HashMap<(u8, i64), u32>,
    recorded: bool,
    fastest_goal: Option<f32>,
    last_goal_key: Option<(i64, u32, u32)>,
}

impl Match {
    fn me(&self) -> Option<(u8, i64)> {
        let team = self.live.my_team?;
        self.camera_votes
            .iter()
            .filter(|((t, _), _)| *t == team)
            .max_by_key(|(_, n)| **n)
            .map(|(k, _)| *k)
    }

    fn record(&mut self, outcome: Outcome, now: u64) -> Option<Record> {
        if self.recorded {
            return None;
        }
        let team = self.live.my_team?;
        let (t, s) = self.me()?;
        let me = self.live.players.iter().find(|p| p.team == t && p.shortcut == s)?;
        // Free play and training have nobody on the other side.
        if !self.live.players.iter().any(|p| p.team != team) {
            return None;
        }
        self.recorded = true;
        Some(Record {
            ended_at: now,
            arena: self.live.arena.clone(),
            playlist: self.playlist,
            outcome,
            overtime: self.live.overtime,
            score_us: self.live.teams[usize::from(team)].score,
            score_them: self.live.teams[usize::from(1 - team)].score,
            points: me.score,
            goals: me.goals,
            assists: me.assists,
            saves: me.saves,
            shots: me.shots,
            demos: me.demos,
            fastest_goal: self.fastest_goal,
        })
    }

    /// Records a match that was left, if anything happened in it.
    fn abandon(mut self, now: u64) -> Option<Record> {
        let happened = self.live.teams.iter().any(|t| t.score > 0) || self.live.players.iter().any(|p| p.score > 0);
        happened.then(|| self.record(Outcome::Unfinished, now)).flatten()
    }
}

fn num(v: &Value, key: &str) -> u32 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0).min(u64::from(u32::MAX)) as u32
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").chars().take(64).collect()
}

fn flag(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn team_of(v: &Value) -> Option<u8> {
    v.get("TeamNum").and_then(Value::as_u64).filter(|t| *t < 2).map(|t| t as u8)
}

fn car_of(v: &Value) -> Option<(u8, i64)> {
    Some((team_of(v)?, v.get("Shortcut")?.as_i64()?))
}

#[derive(Default)]
pub struct Tracker {
    current: Option<Match>,
}

impl Tracker {
    pub fn live(&self) -> Option<Live> {
        let m = self.current.as_ref()?;
        let mut live = m.live.clone();
        if let Some((t, s)) = m.me() {
            for p in &mut live.players {
                p.me = p.team == t && p.shortcut == s;
            }
        }
        Some(live)
    }

    /// What the game is showing right now: None once updates have stopped, as they do in the menus.
    pub fn showing(&self, now: u64) -> Option<Live> {
        let m = self.current.as_ref()?;
        if now.saturating_sub(m.seen) > STALE {
            return None;
        }
        self.live()
    }

    /// The connection ended, usually because the game closed.
    pub fn disconnected(&mut self, now: u64) -> Option<Record> {
        self.current.take()?.abandon(now)
    }

    pub fn handle(&mut self, event: &str, data: &Value, now: u64) -> Output {
        let mut out = Output::default();
        let guid = text(data, "MatchGuid");
        // Another match or mode: nothing learned so far applies to it. Offline modes have no match ID and
        // leaving them is not always announced, so an update also counts as new when an ID appears or the mode changes.
        let playlist = data["Game"]["PlaylistId"].as_i64();
        let moved = self.current.as_ref().is_some_and(|m| {
            if event == "UpdateState" {
                (!guid.is_empty() && m.guid != guid) || (playlist.is_some() && m.playlist.is_some() && playlist != m.playlist)
            } else {
                !guid.is_empty() && !m.guid.is_empty() && m.guid != guid
            }
        });
        if moved {
            out.records.extend(self.current.take().and_then(|m| m.abandon(now)));
        }
        if event == "MatchDestroyed" {
            out.records.extend(self.current.take().and_then(|m| m.abandon(now)));
            return out;
        }
        if event == "UpdateState" {
            let m = self.current.get_or_insert_with(Match::default);
            m.seen = now;
            if !guid.is_empty() {
                m.guid = guid;
            }
            update(m, data);
            return out;
        }
        let Some(m) = self.current.as_mut() else { return out };
        let me = m.me();
        match event {
            // The game sends goals again while it replays them.
            "GoalScored" if !m.live.replay => {
                let Some(scorer) = data.get("Scorer") else { return out };
                let car = car_of(scorer);
                let speed = data.get("GoalSpeed").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                let time = data.get("GoalTime").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                let key = (car.map_or(-1, |c| c.1), speed.to_bits(), time.to_bits());
                if m.last_goal_key == Some(key) {
                    return out;
                }
                m.last_goal_key = Some(key);
                let mine = car.is_some() && car == me;
                if mine && speed > m.fastest_goal.unwrap_or(0.0) {
                    m.fastest_goal = Some(speed);
                }
                m.live.last_goal = Some(Goal { scorer: text(scorer, "Name"), speed, mine });
                if let (Some(mine_team), Some(team)) = (m.live.my_team, team_of(scorer)) {
                    out.cues.push(if mine {
                        Cue::MyGoal
                    } else if team == mine_team {
                        Cue::TeamGoal
                    } else {
                        Cue::TheirGoal
                    });
                }
            }
            "StatfeedEvent" if !m.live.replay => {
                let target = data.get("MainTarget").and_then(car_of);
                if target.is_some() && target == me {
                    out.cues.extend(match text(data, "EventName").as_str() {
                        "Save" => Some(Cue::Save),
                        "EpicSave" => Some(Cue::EpicSave),
                        "Demolish" => Some(Cue::Demo),
                        _ => None,
                    });
                }
            }
            "MatchEnded" => {
                let winner = data.get("WinnerTeamNum").and_then(Value::as_i64).unwrap_or(-1);
                let outcome = match (m.live.my_team, winner) {
                    (Some(t), w) if w == i64::from(t) => Outcome::Win,
                    (Some(_), 0 | 1) => Outcome::Loss,
                    _ => Outcome::Unfinished,
                };
                if let Some(r) = m.record(outcome, now) {
                    out.cues.extend(match outcome {
                        Outcome::Win => Some(Cue::Win),
                        Outcome::Loss => Some(Cue::Loss),
                        Outcome::Unfinished => None,
                    });
                    out.records.push(r);
                }
            }
            _ => {}
        }
        out
    }
}

fn update(m: &mut Match, data: &Value) {
    let game = &data["Game"];
    m.live.arena = arena_name(&text(game, "Arena"));
    m.live.time_seconds = game["TimeSeconds"].as_i64().unwrap_or(0);
    m.live.overtime = flag(game, "bOvertime");
    m.live.replay = flag(game, "bReplay");
    m.playlist = game["PlaylistId"].as_i64().or(m.playlist);
    m.live.playlist = m.playlist;
    for t in game["Teams"].as_array().into_iter().flatten() {
        if let Some(i) = team_of(t) {
            let color = text(t, "ColorPrimary");
            let color = color.trim_start_matches('#');
            let hex = color.len() == 6 && color.bytes().all(|b| b.is_ascii_hexdigit());
            m.live.teams[usize::from(i)] =
                Team { score: num(t, "Score"), color: if hex { format!("#{color}") } else { String::new() } };
        }
    }
    let raw: Vec<&Value> = data["Players"].as_array().into_iter().flatten().take(16).collect();
    m.live.players = raw
        .iter()
        .filter_map(|p| {
            let (team, shortcut) = car_of(p)?;
            Some(Player {
                name: text(p, "Name"),
                team,
                score: num(p, "Score"),
                goals: num(p, "Goals"),
                assists: num(p, "Assists"),
                saves: num(p, "Saves"),
                shots: num(p, "Shots"),
                demos: num(p, "Demos"),
                boost: p.get("Boost").and_then(Value::as_u64).map(|b| b.min(100) as u8),
                me: false,
                primary_id: text(p, "PrimaryId"),
                peak: None,
                shortcut,
            })
        })
        .collect();
    // Replays and the podium show everything about everyone, so they say nothing about sides.
    if m.live.replay || flag(game, "bHasWinner") {
        return;
    }
    let shows = |team: u8| m.live.players.iter().any(|p| p.team == team && p.boost.is_some());
    match (shows(0), shows(1)) {
        (true, false) => m.team_votes[0] += 1,
        (false, true) => m.team_votes[1] += 1,
        (true, true) => m.watching_votes += 1,
        (false, false) => {}
    }
    let [a, b] = m.team_votes;
    m.live.my_team = (a + b > m.watching_votes).then_some(u8::from(b > a));
    if flag(game, "bHasTarget") {
        if let Some(car) = car_of(&game["Target"]) {
            *m.camera_votes.entry(car).or_default() += 1;
        }
    }
}

/// The mode behind a playlist number, as the feed reports it (9 checked in free play on 2026-12-05; the rest from
/// the community's lists). Unknown numbers show without a name.
pub fn playlist_name(id: Option<i64>) -> Option<&'static str> {
    Some(match id? {
        1 => "Casual duel",
        2 => "Casual doubles",
        3 => "Casual standard",
        4 => "Casual chaos",
        6 => "Private match",
        7 => "Season match",
        8 => "Exhibition match",
        9 => "Free play",
        10 => "Ranked duel",
        11 => "Ranked doubles",
        12 | 13 => "Ranked standard",
        15 => "Snow Day",
        16 | 35 => "Rocket Labs",
        17 => "Hoops",
        18 => "Rumble",
        19 => "Workshop map",
        20 => "Training editor",
        21 => "Custom training",
        22 | 34 => "Tournament",
        23 => "Dropshot",
        24 => "LAN match",
        27 => "Ranked Hoops",
        28 => "Ranked Rumble",
        29 => "Ranked Dropshot",
        30 => "Ranked Snow Day",
        31 => "Ghost Hunt",
        32 => "Beach Ball",
        33 => "Spike Rush",
        37 => "Dropshot Rumble",
        38 => "Heatseeker",
        41 => "Boomer Ball",
        46 => "Gridiron",
        50 => "Speed Demon",
        53 => "Honor Duel",
        54 => "Knockout",
        _ => return None,
    })
}

/// Free play, workshop maps and training: no opponent, so a score means nothing.
pub fn is_practice(id: Option<i64>) -> bool {
    matches!(id, Some(9 | 19 | 20 | 21))
}

/// "UF_Night_P" becomes "Futura Garden (Night)" for arenas the app knows.
pub fn arena_name(code: &str) -> String {
    rl_swapper::map_editor::STANDARD_SOCCAR_MAPS
        .iter()
        .find(|m| m.upk_name.trim_end_matches(".upk").eq_ignore_ascii_case(code))
        .map_or_else(|| code.trim_end_matches("_P").replace('_', " "), |m| m.display_name.to_string())
}

// ── Session and history ─────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub wins: u32,
    pub losses: u32,
    /// Positive for wins in a row, negative for losses in a row.
    pub streak: i32,
    pub goals: u32,
    pub assists: u32,
    pub saves: u32,
    pub shots: u32,
    pub demos: u32,
    pub fastest_goal: Option<f32>,
}

/// Totals over the matches that ended at or after `since`. `history` is oldest first.
pub fn summarize(history: &[Record], since: u64) -> Session {
    let mut s = Session::default();
    for r in history.iter().filter(|r| r.ended_at >= since) {
        match r.outcome {
            Outcome::Win => {
                s.wins += 1;
                s.streak = s.streak.max(0) + 1;
            }
            Outcome::Loss => {
                s.losses += 1;
                s.streak = s.streak.min(0) - 1;
            }
            Outcome::Unfinished => {}
        }
        s.goals += r.goals;
        s.assists += r.assists;
        s.saves += r.saves;
        s.shots += r.shots;
        s.demos += r.demos;
        if let Some(f) = r.fastest_goal {
            s.fastest_goal = Some(s.fastest_goal.map_or(f, |old| old.max(f)));
        }
    }
    s
}

// ── The game's settings for the feed ────────────────────────────────────────

pub fn ini_path(documents: &Path) -> PathBuf {
    documents.join("My Games").join("Rocket League").join("TAGame").join("Config").join("TAStatsAPI.ini")
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Feed {
    pub port: u16,
    /// Match updates per second. 0 means the game sends nothing.
    pub rate: u32,
}

fn key_value(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.starts_with(';') {
        return None;
    }
    line.split_once('=').map(|(k, v)| (k.trim(), v.trim()))
}

pub fn read_feed(ini: &str) -> Feed {
    let mut feed = Feed { port: DEFAULT_PORT, rate: 0 };
    for (k, v) in ini.lines().filter_map(key_value) {
        if k.eq_ignore_ascii_case("Port") {
            feed.port = v.parse().unwrap_or(0);
        } else if k.eq_ignore_ascii_case("PacketSendRate") {
            feed.rate = v.parse::<f32>().map_or(0, |r| r.clamp(0.0, 120.0) as u32);
        }
    }
    feed
}

/// The same file with the feed switched on. Every other line stays.
pub fn enable_feed(ini: &str) -> String {
    const SECTION: &str = "[TAGame.MatchStatsExporter_TA]";
    let feed = read_feed(ini);
    let mut wanted = vec![("PacketSendRate", feed.rate.max(10).to_string())];
    if feed.port == 0 {
        wanted.push(("Port", DEFAULT_PORT.to_string()));
    }
    let mut lines: Vec<String> = ini
        .lines()
        .filter(|l| !key_value(l).is_some_and(|(k, _)| wanted.iter().any(|(w, _)| k.eq_ignore_ascii_case(w))))
        .map(str::to_string)
        .collect();
    let at = match lines.iter().position(|l| l.trim().eq_ignore_ascii_case(SECTION)) {
        Some(i) => i + 1,
        None => {
            lines.push(SECTION.to_string());
            lines.len()
        }
    };
    for (i, (k, v)) in wanted.into_iter().enumerate() {
        lines.insert(at + i, format!("{k}={v}"));
    }
    lines.join("\r\n") + "\r\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// An update shaped like the game's: boost is present for the viewer's team only.
    fn state(replay: bool, blue: u32, orange: u32, my_goals: u32) -> Value {
        json!({
            "MatchGuid": "A1",
            "Players": [
                {"Name": "Me", "Shortcut": 1, "TeamNum": 1, "Score": 100 * my_goals, "Goals": my_goals, "Saves": 2, "Boost": 40},
                {"Name": "Mate", "Shortcut": 2, "TeamNum": 1, "Boost": 12},
                {"Name": "Them", "Shortcut": 3, "TeamNum": 0},
            ],
            "Game": {
                "Teams": [{"TeamNum": 0, "Score": blue, "ColorPrimary": "1873FF"}, {"TeamNum": 1, "Score": orange, "ColorPrimary": "oops"}],
                "PlaylistId": 11, "TimeSeconds": 200, "Arena": "UF_Night_P", "bReplay": replay,
                "bHasTarget": true, "Target": {"Shortcut": 1, "TeamNum": 1}
            }
        })
    }

    #[test]
    fn players_keep_the_account_string_the_game_sends() {
        let mut data = state(false, 0, 0, 0);
        data["Players"][0]["PrimaryId"] = json!("Epic|0123abcd|0");
        let mut t = Tracker::default();
        t.handle("UpdateState", &data, 1);
        let live = t.live().unwrap();
        assert_eq!(live.players[0].primary_id, "Epic|0123abcd|0");
        // The feed of an older game has none; the player then simply cannot be looked up.
        assert_eq!(live.players[1].primary_id, "");
        assert!(live.players.iter().all(|p| p.peak.is_none()));
    }

    #[test]
    fn free_play_does_not_carry_into_the_next_match() {
        // Shaped like free play on the real feed: playlist 9, no match ID, one car.
        let free = json!({"Players": [{"Name": "Me", "Shortcut": 1, "TeamNum": 0, "Boost": 100}],
            "Game": {"PlaylistId": 9, "Arena": "EuroStadium_Night_P", "bHasTarget": true, "Target": {"Shortcut": 1, "TeamNum": 0}}});
        let mut t = Tracker::default();
        for i in 0..50 {
            t.handle("UpdateState", &free, i);
        }
        assert_eq!(t.showing(50).and_then(|l| l.playlist), Some(9));
        assert_eq!(t.showing(49 + STALE + 1), None, "no updates, so the player left it");
        // The match that follows is on the other team, which 50 looks at free play must not outvote.
        let out = t.handle("UpdateState", &state(false, 0, 0, 0), 60);
        assert!(out.records.is_empty());
        let live = t.showing(60).unwrap();
        assert_eq!((live.playlist, live.my_team), (Some(11), Some(1)));
    }

    #[test]
    fn framer_handles_joined_split_and_string_encoded_messages() {
        let one = json!({"Event": "BallHit", "Data": json!({"a": 1}).to_string()}).to_string();
        let two = json!({"Event": "MatchEnded", "Data": {"WinnerTeamNum": 0}}).to_string();
        let all = format!("junk{one}{two}{one}");
        let mut f = Framer::default();
        let (head, tail) = all.as_bytes().split_at(all.len() - 7);
        let first = f.push(head);
        assert_eq!(first.len(), 2);
        assert_eq!(first[0], ("BallHit".to_string(), json!({"a": 1})));
        assert_eq!(f.push(tail).len(), 1);
        assert_eq!(f.push(b"{\"broken\" 1}").len(), 0);
        assert_eq!(f.push(one.as_bytes()).len(), 1);
    }

    #[test]
    fn a_won_match_is_recorded_once_with_the_players_own_numbers() {
        let mut t = Tracker::default();
        t.handle("UpdateState", &state(false, 0, 0, 0), 1);
        let goal = json!({"MatchGuid": "A1", "GoalSpeed": 112.5, "GoalTime": 30.0, "Scorer": {"Name": "Me", "Shortcut": 1, "TeamNum": 1}});
        assert_eq!(t.handle("GoalScored", &goal, 2).cues, vec![Cue::MyGoal]);
        assert!(t.handle("GoalScored", &goal, 2).cues.is_empty(), "the same goal twice");
        // A replay exposes both teams and must not change which side is ours.
        t.handle("UpdateState", &state(true, 0, 1, 1), 3);
        assert!(t.handle("GoalScored", &goal, 3).cues.is_empty());
        t.handle("UpdateState", &state(false, 0, 1, 1), 4);
        let demo = json!({"EventName": "Demolish", "MainTarget": {"Shortcut": 1, "TeamNum": 1}});
        assert_eq!(t.handle("StatfeedEvent", &demo, 4).cues, vec![Cue::Demo]);

        let live = t.live().unwrap();
        assert_eq!(live.my_team, Some(1));
        assert!(live.players[0].me && !live.players[1].me);
        assert_eq!(live.teams[0].color, "#1873FF");
        assert_eq!(live.teams[1].color, "");
        assert_eq!(live.arena, "Futura Garden (Night)");
        assert_eq!(arena_name("Some_New_Arena_P"), "Some New Arena");

        let out = t.handle("MatchEnded", &json!({"MatchGuid": "A1", "WinnerTeamNum": 1}), 5);
        assert_eq!(out.cues, vec![Cue::Win]);
        let r = &out.records[0];
        assert_eq!((r.outcome, r.score_us, r.score_them, r.goals, r.saves), (Outcome::Win, 1, 0, 1, 2));
        assert_eq!(r.fastest_goal, Some(112.5));
        assert!(t.handle("MatchDestroyed", &json!({"MatchGuid": "A1"}), 6).records.is_empty());
        assert!(t.live().is_none());
    }

    #[test]
    fn leaving_is_unfinished_and_free_play_is_not_recorded() {
        let mut t = Tracker::default();
        t.handle("UpdateState", &state(false, 1, 0, 0), 1);
        assert_eq!(t.disconnected(2).unwrap().outcome, Outcome::Unfinished);

        let mut alone = state(false, 1, 0, 1);
        alone["Players"].as_array_mut().unwrap().truncate(1);
        t.handle("UpdateState", &alone, 3);
        assert!(t.disconnected(4).is_none());
    }

    #[test]
    fn session_totals_and_streak() {
        let r = |ended_at, outcome| Record { ended_at, outcome, goals: 1, fastest_goal: Some(ended_at as f32), ..Record::default() };
        let history = [r(1, Outcome::Win), r(5, Outcome::Win), r(6, Outcome::Loss), r(7, Outcome::Unfinished), r(8, Outcome::Loss)];
        let s = summarize(&history, 5);
        assert_eq!((s.wins, s.losses, s.streak, s.goals, s.fastest_goal), (1, 2, -2, 4, Some(8.0)));
    }

    #[test]
    fn switching_the_feed_on_keeps_the_rest_of_the_file() {
        let own = "[TAGame.MatchStatsExporter_TA]\r\nPort=49123\r\nWebPort=49124\r\nPacketSendRate=0\r\n\r\n[IniVersion]\r\n0=1.0\r\n";
        assert_eq!(read_feed(own), Feed { port: 49123, rate: 0 });
        let on = enable_feed(own);
        assert_eq!(read_feed(&on), Feed { port: 49123, rate: 10 });
        assert!(on.contains("WebPort=49124") && on.contains("[IniVersion]\r\n0=1.0"));
        assert_eq!(read_feed(&enable_feed("")), Feed { port: 49123, rate: 10 });
        assert_eq!(read_feed(&enable_feed("[TAGame.MatchStatsExporter_TA]\nPort=5000\nPacketSendRate=30\n")), Feed { port: 5000, rate: 30 });
    }
}
