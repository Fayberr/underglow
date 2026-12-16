//! Peak ratings (1v1, 2v2, 3v3) of the players in a match, for the optional "Peak MMR" setting.
//!
//! Rocket League's own match feed carries no rating, so this reads the public profile page of each player
//! on rlstats.net. A lookup sends that player's name (Steam: their account number) to rlstats.net. It is
//! only done while the player has switched the setting on, one page at a time, five seconds apart (the
//! `Crawl-delay` in rlstats.net's robots.txt), and every answer is remembered for hours.
//!
//! The page has no "all time best" field, but it draws a chart of every rating it ever recorded for the
//! player, so a peak is the highest value of a mode on that chart. That makes it the highest rating
//! rlstats.net has seen, which can be lower than the real one for a player it started tracking late.
//! One page carries all modes, so reading the peaks of all three costs the same single request as one.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::time::Duration;

const SITE: &str = "https://rlstats.net/profile";
/// robots.txt of rlstats.net: `Crawl-delay: 5`.
pub const CRAWL_DELAY: Duration = Duration::from_secs(5);
/// Biggest page read. Real profiles are about 85 KB.
const MAX_PAGE: u64 = 2_000_000;
/// A rating above this is no rating (the chart also holds placeholders such as 100 for Tournament).
const MAX_MMR: i64 = 4000;

/// Seconds an answer is trusted before the player is looked up again.
const FOUND_TTL: u64 = 6 * 3600;
const MISSING_TTL: u64 = 30 * 60;
const FAILED_TTL: u64 = 2 * 60;

// ── Who to look up ──────────────────────────────────────────────────────────

/// A player's page on rlstats.net.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Profile {
    /// Path part of the site: "Epic", "Steam", "PS4", "Xbox" or "Switch".
    pub platform: &'static str,
    /// Epic, PlayStation, Xbox and Switch pages are named by the player's name, Steam pages by the account number.
    pub id: String,
}

impl Profile {
    /// Same player, same key, whatever the capitals.
    pub fn key(&self) -> String {
        format!("{}/{}", self.platform, self.id.to_lowercase())
    }
}

/// The page of a player in the match feed. `primary_id` looks like "Epic|0123abcd|0" (platform, account, splitscreen
/// number). None for bots, unknown platforms and players without a name.
pub fn profile_of(primary_id: &str, name: &str) -> Option<Profile> {
    let mut parts = primary_id.split('|');
    let platform = parts.next()?.trim().to_ascii_lowercase();
    let account = parts.next().unwrap_or("").trim();
    let name = name.trim();
    let platform = match platform.as_str() {
        "epic" => "Epic",
        "steam" => "Steam",
        "ps4" | "ps5" | "psn" | "playstation" => "PS4",
        "switch" | "nintendo" => "Switch",
        p if p.starts_with("xbox") || p == "xbl" => "Xbox",
        _ => return None,
    };
    let steam_number = platform == "Steam" && account.len() >= 16 && account.bytes().all(|b| b.is_ascii_digit());
    let id = if steam_number { account } else { name };
    // Bots and the offline modes come with a zero or empty account.
    if id.is_empty() || account.is_empty() || account.bytes().all(|b| b == b'0') {
        return None;
    }
    Some(Profile { platform, id: id.to_string() })
}

// ── Reading the page ────────────────────────────────────────────────────────

/// The modes that get a peak. The player picks one as the main one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// 1v1
    Duel,
    /// 2v2
    #[default]
    Doubles,
    /// 3v3
    Standard,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Duel, Mode::Doubles, Mode::Standard];

    /// Name of the column on the profile page's chart.
    fn column(self) -> &'static str {
        match self {
            Mode::Duel => "Duel",
            Mode::Doubles => "Doubles",
            Mode::Standard => "Standard",
        }
    }
}

/// The highest rating of a player in each mode; None where the chart has none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Ratings {
    pub duel: Option<u32>,
    pub doubles: Option<u32>,
    pub standard: Option<u32>,
}

impl Ratings {
    pub fn get(&self, mode: Mode) -> Option<u32> {
        match mode {
            Mode::Duel => self.duel,
            Mode::Doubles => self.doubles,
            Mode::Standard => self.standard,
        }
    }

    fn any(&self) -> bool {
        Mode::ALL.iter().any(|m| self.get(*m).is_some())
    }
}

/// The highest 1v1, 2v2 and 3v3 rating on the chart of a profile page. An `Ok` with nothing in it is a real answer
/// (player unknown to the site, or no rating in these modes).
pub fn parse_peaks(html: &str) -> Result<Ratings, String> {
    let Some(chart) = html.find("google.visualization.DataTable()") else {
        if html.contains("404 Not Found") {
            return Ok(Ratings::default());
        }
        return Err("rlstats.net sent a page Underglow does not understand".into());
    };
    let chart = &html[chart..];
    let rows_at = chart.find(".addRows([").ok_or("the rating chart has no rows")?;

    // Columns, in order. Commented-out columns (`//data.addColumn`) are not in the rows.
    let mut columns: Vec<&str> = Vec::new();
    for line in chart[..rows_at].lines() {
        let line = line.trim();
        if line.starts_with("//") {
            continue;
        }
        if let Some(at) = line.find(".addColumn('number',") {
            let rest = &line[at + ".addColumn('number',".len()..];
            columns.push(rest.split('"').nth(1).unwrap_or("").trim());
        }
    }
    let index = Mode::ALL.map(|m| columns.iter().position(|c| *c == m.column()));

    let rows = &chart[rows_at + ".addRows([".len()..];
    let rows = &rows[..rows.find("]);").unwrap_or(rows.len())];
    let mut peak = [0i64; 3];
    for row in rows.split("[new Date(").skip(1) {
        let row = &row[..row.find(']').unwrap_or(row.len())];
        // "1797402791*1000), 818, 1507, ..." - the first cell is the date.
        let Some(values) = row.split_once(',').map(|(_, v)| v) else { continue };
        let cells: Vec<&str> = values.split(',').collect();
        for (best, column) in peak.iter_mut().zip(index) {
            let value = column.and_then(|c| cells.get(c)).and_then(|v| v.trim().parse::<i64>().ok());
            if let Some(v) = value.filter(|v| (1..=MAX_MMR).contains(v)) {
                *best = (*best).max(v);
            }
        }
    }
    let of = |i: usize| (peak[i] > 0).then_some(peak[i] as u32);
    Ok(Ratings { duel: of(0), doubles: of(1), standard: of(2) })
}

fn profile_url(p: &Profile) -> Result<reqwest::Url, String> {
    let mut url = reqwest::Url::parse(SITE).map_err(|e| e.to_string())?;
    url.path_segments_mut().map_err(|_| "bad address".to_string())?.push(p.platform).push(&p.id);
    Ok(url)
}

/// Reads one profile page. Slow (a network request), so never call it where a window waits.
pub fn fetch_peaks(p: &Profile) -> Result<Ratings, String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(format!("Underglow/{} (+https://underglow.fayber.dev)", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::limited(3))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(profile_url(p)?)
        .header(reqwest::header::ACCEPT, "text/html")
        .send()
        .map_err(|e| format!("could not reach rlstats.net: {e}"))?;
    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(Ratings::default());
    }
    if !status.is_success() {
        return Err(format!("rlstats.net answered {status}"));
    }
    let mut body = Vec::new();
    resp.take(MAX_PAGE).read_to_end(&mut body).map_err(|e| format!("could not read the page: {e}"))?;
    parse_peaks(&String::from_utf8_lossy(&body))
}

// ── What the app shows ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PeakStatus {
    /// Waiting its turn or being read.
    Loading,
    /// The site has a rating for the player in at least one mode.
    Found,
    /// The site answered, but has no rating in these modes for this player.
    Missing,
    /// No answer (offline, site down, page changed).
    Failed,
}

/// The Peak tag of one player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeakView {
    pub status: PeakStatus,
    pub duel: Option<u32>,
    pub doubles: Option<u32>,
    pub standard: Option<u32>,
    /// Highest peak of the match in the main mode (see `mark_crowns`).
    pub crown: bool,
}

impl PeakView {
    pub fn new(status: PeakStatus, ratings: Ratings) -> Self {
        Self { status, duel: ratings.duel, doubles: ratings.doubles, standard: ratings.standard, crown: false }
    }

    pub fn get(&self, mode: Mode) -> Option<u32> {
        Ratings { duel: self.duel, doubles: self.doubles, standard: self.standard }.get(mode)
    }
}

/// Puts the crown on whoever has the highest peak in the main mode, in the whole match. It waits until every
/// lookup of the match is in (a number still to come could take it) and needs two rated players, because the
/// highest of one is no news. Players tied for the top all get it.
pub fn mark_crowns(views: &mut [Option<PeakView>], main: Mode) {
    for v in views.iter_mut().flatten() {
        v.crown = false;
    }
    if views.iter().flatten().any(|v| v.status == PeakStatus::Loading) {
        return;
    }
    let rated: Vec<u32> = views.iter().flatten().filter_map(|v| v.get(main)).collect();
    let Some(&top) = rated.iter().max() else { return };
    if rated.len() < 2 {
        return;
    }
    for v in views.iter_mut().flatten() {
        v.crown = v.get(main) == Some(top);
    }
}

struct Entry {
    view: PeakView,
    at: u64,
}

impl Entry {
    fn due(&self, now: u64) -> bool {
        let ttl = match self.view.status {
            PeakStatus::Found => FOUND_TTL,
            PeakStatus::Missing => MISSING_TTL,
            PeakStatus::Failed | PeakStatus::Loading => FAILED_TTL,
        };
        now.saturating_sub(self.at) >= ttl
    }
}

/// Everything learned so far, and who is wanted next. The app keeps one and a single thread works through it.
#[derive(Default)]
pub struct Peaks {
    entries: HashMap<String, Entry>,
    wanted: Vec<Profile>,
}

impl Peaks {
    /// The players of the match on screen now, in the order they should be looked up. Replaces the last list,
    /// so players of a finished match are never fetched.
    pub fn want(&mut self, players: Vec<Profile>) {
        self.wanted = players;
    }

    /// What the tag of this player shows. An old answer stays up while a new one is fetched.
    pub fn view(&self, p: &Profile) -> PeakView {
        self.entries.get(&p.key()).map_or(PeakView::new(PeakStatus::Loading, Ratings::default()), |e| e.view)
    }

    /// The next player to read, if any is due.
    pub fn next_due(&self, now: u64) -> Option<Profile> {
        self.wanted.iter().find(|p| self.entries.get(&p.key()).is_none_or(|e| e.due(now))).cloned()
    }

    pub fn store(&mut self, p: &Profile, result: Result<Ratings, String>, now: u64) {
        let view = match result {
            Ok(r) if r.any() => PeakView::new(PeakStatus::Found, r),
            Ok(r) => PeakView::new(PeakStatus::Missing, r),
            // A failed read keeps showing the last good numbers.
            Err(_) => match self.entries.get(&p.key()).map(|e| e.view) {
                Some(old) if old.status == PeakStatus::Found => old,
                _ => PeakView::new(PeakStatus::Failed, Ratings::default()),
            },
        };
        self.entries.insert(p.key(), Entry { view, at: now });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shaped like a real profile page: a commented-out column that has no values, and rows newest first.
    /// Columns: Duel, Doubles, Standard, Tournament (a placeholder).
    fn page(duel: [i64; 3], doubles: [i64; 3], standard: [i64; 3]) -> String {
        let row = |i: usize, t: u64| format!("[new Date({t}*1000), {}, {}, {}, 100,],", duel[i], doubles[i], standard[i]);
        format!(
            r#"<html><script>
            var data = new google.visualization.DataTable();
            data.addColumn('date', 'Day');
            data.addColumn('number', "Duel");
            data.addColumn('number', "Doubles");
            data.addColumn('number', "Standard");
            //data.addColumn('number', "Solo Standard");
            data.addColumn('number', "Tournament");

            data.addRows([
                {}{}{}
            ]);
            </script></html>"#,
            row(0, 1797402791),
            row(1, 1797339801),
            row(2, 1797337160)
        )
    }

    fn ratings(duel: u32, doubles: u32, standard: u32) -> Ratings {
        Ratings { duel: Some(duel), doubles: Some(doubles), standard: Some(standard) }
    }

    #[test]
    fn each_mode_gets_its_own_highest_value_not_the_latest_or_another_mode() {
        // Doubles peaks in the middle row, Duel in the last, Standard in the first.
        let html = page([818, 820, 840], [1507, 1549, 1485], [1030, 996, 990]);
        assert_eq!(parse_peaks(&html), Ok(ratings(840, 1549, 1030)));
    }

    #[test]
    fn placeholders_and_zero_are_not_ratings() {
        let html = page([0, 0, 0], [9999, 0, 1200], [0, 0, 0]);
        assert_eq!(parse_peaks(&html), Ok(Ratings { duel: None, doubles: Some(1200), standard: None }));
    }

    #[test]
    fn an_unknown_player_is_an_answer_but_a_strange_page_is_an_error() {
        let missing = "<HTML><HEAD><TITLE>404 Not Found</TITLE></HEAD><BODY><H1>Not Found</H1></BODY></HTML>";
        assert_eq!(parse_peaks(missing), Ok(Ratings::default()));
        assert!(parse_peaks("<html>Just a moment...</html>").is_err());
    }

    #[test]
    fn a_missing_column_leaves_only_that_mode_empty() {
        // Only Duel and a Solo Standard column (which is not 3v3) on the chart.
        let html = "var d = new google.visualization.DataTable();\n d.addColumn('number', \"Duel\");\n d.addColumn('number', \"Solo Standard\");\n d.addRows([[new Date(1*1000), 700, 1400,]]);";
        assert_eq!(parse_peaks(html), Ok(Ratings { duel: Some(700), doubles: None, standard: None }));
    }

    #[test]
    fn players_map_to_their_site_page() {
        let p = profile_of("Epic|0123abcd4567|0", "Fayberツ").unwrap();
        assert_eq!((p.platform, p.id.as_str()), ("Epic", "Fayberツ"));
        // Steam pages are named by the account number, not the changeable name.
        let s = profile_of("Steam|76561198000000001|0", "Whatever").unwrap();
        assert_eq!((s.platform, s.id.as_str()), ("Steam", "76561198000000001"));
        assert_eq!(profile_of("PS5|abc123|0", "Pilot").unwrap().platform, "PS4");
        assert_eq!(profile_of("XboxOne|123456|0", "Gamer").unwrap().platform, "Xbox");
        assert_eq!(profile_of("Switch|ff00|0", "Nin").unwrap().platform, "Switch");
    }

    #[test]
    fn bots_and_unknown_platforms_are_never_looked_up() {
        assert!(profile_of("Unknown|0|0", "Bot Armstrong").is_none());
        assert!(profile_of("Epic|0|0", "Bot").is_none());
        assert!(profile_of("Epic|abc|0", "  ").is_none());
        assert!(profile_of("", "Anyone").is_none());
        assert!(profile_of("Dreamcast|1|0", "Anyone").is_none());
    }

    #[test]
    fn names_with_slashes_and_spaces_stay_inside_one_path_part() {
        let url = profile_url(&Profile { platform: "Epic", id: "a/b c?x#y".into() }).unwrap();
        assert_eq!(url.path_segments().unwrap().count(), 3);
        assert_eq!(url.host_str(), Some("rlstats.net"));
        assert!(url.query().is_none() && url.fragment().is_none());
    }

    #[test]
    fn answers_are_remembered_and_refreshed_in_turn() {
        let a = Profile { platform: "Epic", id: "A".into() };
        let b = Profile { platform: "Epic", id: "b".into() };
        let mut peaks = Peaks::default();
        peaks.want(vec![a.clone(), b.clone()]);
        assert_eq!(peaks.view(&a).status, PeakStatus::Loading);
        assert_eq!(peaks.next_due(0), Some(a.clone()));

        peaks.store(&a, Ok(ratings(818, 1549, 1030)), 10);
        let seen = peaks.view(&a);
        assert_eq!((seen.status, seen.duel, seen.doubles, seen.standard), (PeakStatus::Found, Some(818), Some(1549), Some(1030)));
        assert_eq!(peaks.next_due(11), Some(b.clone()));

        peaks.store(&b, Ok(Ratings::default()), 11);
        assert_eq!(peaks.view(&b).status, PeakStatus::Missing);
        assert_eq!(peaks.next_due(12), None);

        // The key ignores capitals, so the same player is not fetched twice.
        assert_eq!(peaks.view(&Profile { platform: "Epic", id: "a".into() }).doubles, Some(1549));
        // A missing player is tried again after half an hour, a found one after six hours.
        assert_eq!(peaks.next_due(11 + MISSING_TTL), Some(b));
        assert_eq!(peaks.next_due(10 + MISSING_TTL), None);
    }

    #[test]
    fn a_failed_refresh_keeps_the_last_good_peak_and_a_new_match_drops_old_players() {
        let a = Profile { platform: "Epic", id: "A".into() };
        let mut peaks = Peaks::default();
        peaks.want(vec![a.clone()]);
        peaks.store(&a, Ok(ratings(700, 1300, 900)), 0);
        peaks.store(&a, Err("offline".into()), FOUND_TTL);
        assert_eq!((peaks.view(&a).status, peaks.view(&a).doubles), (PeakStatus::Found, Some(1300)));

        let mut fresh = Peaks::default();
        fresh.want(vec![a.clone()]);
        fresh.store(&a, Err("offline".into()), 0);
        assert_eq!(fresh.view(&a).status, PeakStatus::Failed);
        assert_eq!(fresh.next_due(FAILED_TTL - 1), None);
        assert_eq!(fresh.next_due(FAILED_TTL), Some(a));
        fresh.want(vec![]);
        assert_eq!(fresh.next_due(10 * FAILED_TTL), None);
    }

    fn found(duel: u32, doubles: u32, standard: u32) -> Option<PeakView> {
        Some(PeakView::new(PeakStatus::Found, ratings(duel, doubles, standard)))
    }

    fn crowns(views: &[Option<PeakView>]) -> Vec<bool> {
        views.iter().map(|v| v.is_some_and(|v| v.crown)).collect()
    }

    #[test]
    fn the_main_mode_decides_who_wears_the_crown() {
        // You: best 2v2, Mate: best 1v1, Them: best 3v3.
        let mut views = vec![found(700, 1549, 900), found(1400, 1100, 800), found(600, 1000, 1700)];
        mark_crowns(&mut views, Mode::Doubles);
        assert_eq!(crowns(&views), [true, false, false]);
        mark_crowns(&mut views, Mode::Duel);
        assert_eq!(crowns(&views), [false, true, false]);
        mark_crowns(&mut views, Mode::Standard);
        assert_eq!(crowns(&views), [false, false, true]);
    }

    #[test]
    fn ties_share_the_crown_and_players_without_the_main_mode_cannot_win_it() {
        let none = Some(PeakView::new(PeakStatus::Found, Ratings { duel: Some(500), doubles: None, standard: None }));
        let mut views = vec![found(1, 1500, 1), found(1, 1500, 1), found(1, 900, 1), none];
        mark_crowns(&mut views, Mode::Doubles);
        assert_eq!(crowns(&views), [true, true, false, false]);
    }

    #[test]
    fn no_crown_while_a_lookup_is_still_out_or_with_fewer_than_two_ratings() {
        let loading = Some(PeakView::new(PeakStatus::Loading, Ratings::default()));
        let mut views = vec![found(1, 1500, 1), found(1, 1200, 1), loading];
        mark_crowns(&mut views, Mode::Doubles);
        assert_eq!(crowns(&views), [false, false, false]);

        // Everyone in: the crown appears. A failed lookup does not hold it back.
        let failed = Some(PeakView::new(PeakStatus::Failed, Ratings::default()));
        views[2] = failed;
        mark_crowns(&mut views, Mode::Doubles);
        assert_eq!(crowns(&views), [true, false, false]);

        // The highest of one is no news (free play, or everybody else unknown).
        let missing = Some(PeakView::new(PeakStatus::Missing, Ratings::default()));
        let mut alone = vec![found(1, 1500, 1), missing, missing];
        mark_crowns(&mut alone, Mode::Doubles);
        assert_eq!(crowns(&alone), [false, false, false]);
        // A stale crown is taken back when the situation changes.
        alone[0].as_mut().unwrap().crown = true;
        mark_crowns(&mut alone, Mode::Doubles);
        assert_eq!(crowns(&alone), [false, false, false]);
    }

    /// Needs the internet and reads one real page: `cargo test -p underglow-core -- --ignored live_`.
    #[test]
    #[ignore]
    fn live_lookup_of_a_known_player_and_an_unknown_one() {
        let known = Profile { platform: "Epic", id: "Fayberツ".into() };
        let r = fetch_peaks(&known).expect("rlstats.net answers");
        for mode in Mode::ALL {
            let peak = r.get(mode).unwrap_or_else(|| panic!("known player has a {mode:?} peak"));
            assert!((300..=3000).contains(&peak), "{mode:?} peak {peak}");
        }
        eprintln!("1v1 {:?}, 2v2 {:?}, 3v3 {:?}", r.duel, r.doubles, r.standard);
        std::thread::sleep(CRAWL_DELAY);
        let nobody = Profile { platform: "Epic", id: "zzqxv-no-such-player-82731".into() };
        assert_eq!(fetch_peaks(&nobody), Ok(Ratings::default()));
    }
}
