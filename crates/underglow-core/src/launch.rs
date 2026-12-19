//! Play Online, Play Offline and Restore Originals.
//!
//! Rocket League runs Easy Anti-Cheat. Online play needs EAC on, which means an untouched game
//! (by default) and no `-noeac`. BakkesMod and AlphaConsole only work with EAC off, so offline play
//! launches with `-noeac`. Underglow never tries to get around EAC; it only switches between
//! these two supported ways of starting the game.

use crate::game::{process_running, Install, Platform};
use crate::journal::{Journal, RestoreReport};
use crate::setup::{apply_game_changes, ApplyReport, Setup};
use rl_swapper::upk_engine::CatalogItem;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const STEAM_APP_ID: &str = "252950";
const EPIC_KEY: &str =
    "9773aa1aa54f4f7b80e44bef04986cea:530145df28a24424923f5828cc9031a1:Sugar_AdditionalCommands";
const EPIC_EXE: &str = "EpicGamesLauncher.exe";

// ── Epic: -noeac lives in the launcher's GameUserSettings.ini ───────────────

/// Candidate locations of the Epic launcher settings file (older and newer launchers).
pub fn epic_settings_files() -> Vec<PathBuf> {
    let Ok(local) = std::env::var("LOCALAPPDATA") else { return Vec::new() };
    let base = PathBuf::from(local).join("EpicGamesLauncher").join("Saved").join("Config");
    ["WindowsEditor", "Windows"]
        .iter()
        .map(|d| base.join(d).join("GameUserSettings.ini"))
        .filter(|p| p.is_file())
        .collect()
}

fn has_noeac(args: &str) -> bool {
    args.split_whitespace().any(|a| a.eq_ignore_ascii_case("-noeac"))
}

/// The extra launch arguments Epic passes to Rocket League, if any are set.
pub fn epic_args_in_ini(ini: &str) -> Option<String> {
    ini.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        k.trim().eq_ignore_ascii_case(EPIC_KEY).then(|| v.trim().to_string())
    })
}

/// Returns `ini` with `-noeac` added to or removed from Rocket League's extra arguments.
/// Other arguments, other keys and the file's line endings are left as they were.
pub fn set_epic_noeac_in_ini(ini: &str, on: bool) -> String {
    let nl = if ini.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = ini.lines().map(str::to_string).collect();
    let pos = lines.iter().position(|l| {
        l.split_once('=').map_or(false, |(k, _)| k.trim().eq_ignore_ascii_case(EPIC_KEY))
    });
    let rebuild = |old: &str| -> String {
        let mut args: Vec<&str> = old.split_whitespace().filter(|a| !a.eq_ignore_ascii_case("-noeac")).collect();
        if on {
            args.push("-noeac");
        }
        format!("{EPIC_KEY}={}", args.join(" "))
    };
    match pos {
        Some(i) => {
            let old = lines[i].split_once('=').map(|(_, v)| v.to_string()).unwrap_or_default();
            lines[i] = rebuild(&old);
        }
        None if on => {
            let line = rebuild("");
            match lines.iter().position(|l| l.trim().eq_ignore_ascii_case("[Launcher]")) {
                Some(s) => lines.insert(s + 1, line),
                None => {
                    if lines.last().map_or(false, |l| !l.trim().is_empty()) {
                        lines.push(String::new());
                    }
                    lines.push("[Launcher]".into());
                    lines.push(line);
                }
            }
        }
        None => {}
    }
    let mut out = lines.join(nl);
    out.push_str(nl);
    out
}

// ── Epic launcher v2 (since 2026-12): per-game settings are JSON ────────────

/// Rocket League's id in the new Epic launcher: namespace, item and app name.
const EPIC_APP_ID: &str = "9773aa1aa54f4f7b80e44bef04986cea:530145df28a24424923f5828cc9031a1:Sugar";

/// The new Epic launcher keeps its per-game settings in `games.<app id>`, with `additionalCommandsEnabled` and
/// `additionalCommands` in place of the old launcher's ini line. None when this PC has no new launcher data.
pub fn epic_v2_settings_file() -> Option<PathBuf> {
    let local = std::env::var("LOCALAPPDATA").ok()?;
    let dir = PathBuf::from(local).join("com.epicgames.eglv2");
    dir.is_dir().then(|| dir.join("settings").join("game-settings.json"))
}

/// The extra launch arguments the new launcher passes to Rocket League, when it is told to pass any.
pub fn epic_v2_args_in_json(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let game = v.get("games")?.get(EPIC_APP_ID)?;
    game.get("additionalCommandsEnabled")?.as_bool()?.then(|| game.get("additionalCommands").and_then(|a| a.as_str()).unwrap_or("").to_string())
}

/// Returns the new launcher's settings with `-noeac` added to or removed from Rocket League's extra arguments.
/// Everything else in the file (other games, other keys, other arguments) stays; the text is returned untouched
/// when there is nothing to change. A missing or empty file starts from the shape the launcher writes itself.
pub fn set_epic_noeac_in_json(json: &str, on: bool) -> Result<String, String> {
    use serde_json::{json, Map, Value};
    let mut root: Value = if json.trim().is_empty() {
        if !on {
            return Ok(json.to_string());
        }
        json!({"games": {}, "addons": {}, "cloudSaves": {}, "pendingShortcuts": {}, "rememberedLaunchChoices": {}, "quixelBridgeOptOutsCleared": true})
    } else {
        serde_json::from_str(json).map_err(|e| format!("The Epic launcher's game settings could not be read: {e}"))?
    };
    let before = root.clone();
    let obj = root.as_object_mut().ok_or("The Epic launcher's game settings have an unexpected shape.")?;
    let games = obj.entry("games").or_insert_with(|| Value::Object(Map::new()));
    let games = games.as_object_mut().ok_or("The Epic launcher's game settings have an unexpected shape.")?;
    let old_args = games.get(EPIC_APP_ID).and_then(|g| g.get("additionalCommands")).and_then(Value::as_str).unwrap_or("").to_string();
    let mut args: Vec<&str> = old_args.split_whitespace().filter(|a| !a.eq_ignore_ascii_case("-noeac")).collect();
    if on {
        args.push("-noeac");
        let game = games.entry(EPIC_APP_ID).or_insert_with(|| Value::Object(Map::new()));
        let game = game.as_object_mut().ok_or("The Epic launcher's game settings have an unexpected shape.")?;
        game.insert("additionalCommandsEnabled".into(), Value::Bool(true));
        game.insert("additionalCommands".into(), Value::String(args.join(" ")));
    } else if let Some(game) = games.get_mut(EPIC_APP_ID).and_then(Value::as_object_mut) {
        if args.is_empty() {
            // Nothing of ours left: take our two keys out again, and the entry with them when it holds nothing else.
            game.remove("additionalCommandsEnabled");
            game.remove("additionalCommands");
        } else {
            game.insert("additionalCommands".into(), Value::String(args.join(" ")));
        }
        if game.is_empty() {
            games.remove(EPIC_APP_ID);
        }
    }
    if root == before {
        return Ok(json.to_string());
    }
    let mut out = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    out.push('\n');
    Ok(out)
}

pub fn epic_running() -> bool {
    process_running(EPIC_EXE)
}

pub fn epic_noeac_set() -> bool {
    let old = epic_settings_files()
        .iter()
        .filter_map(|p| fs::read_to_string(p).ok())
        .any(|t| epic_args_in_ini(&t).map_or(false, |a| has_noeac(&a)));
    let new = epic_v2_settings_file()
        .and_then(|p| fs::read_to_string(p).ok())
        .map_or(false, |t| epic_v2_args_in_json(&t).map_or(false, |a| has_noeac(&a)));
    old || new
}

/// Switches `-noeac` for Epic launches. The launcher rewrites this file when it exits, so it
/// must be closed first. Returns Ok(false) when nothing needed to change.
pub fn set_epic_noeac(on: bool) -> Result<bool, String> {
    let files = epic_settings_files();
    let v2 = epic_v2_settings_file();
    if files.is_empty() && v2.is_none() {
        if on {
            return Err("Epic Games Launcher settings were not found. Start the Epic launcher once, close it, then try again.".into());
        }
        return Ok(false);
    }
    let mut changed = false;
    for f in files {
        let text = fs::read_to_string(&f).map_err(|e| e.to_string())?;
        let next = set_epic_noeac_in_ini(&text, on);
        if next.trim_end() != text.trim_end() {
            if epic_running() {
                return Err(EPIC_MUST_CLOSE.into());
            }
            crate::util::write_atomic(&f, next.as_bytes())?;
            changed = true;
        }
    }
    if let Some(f) = v2 {
        // A new launcher that has not saved any per-game setting yet has no file: that reads as empty.
        let text = fs::read_to_string(&f).unwrap_or_default();
        let next = set_epic_noeac_in_json(&text, on)?;
        if next != text {
            if epic_running() {
                return Err(EPIC_MUST_CLOSE.into());
            }
            crate::util::write_atomic(&f, next.as_bytes())?;
            changed = true;
        }
    }
    Ok(changed)
}

pub const EPIC_MUST_CLOSE: &str = "EPIC_MUST_CLOSE";

/// Closes the Epic launcher so its settings can be changed. Only called after the user agreed.
///
/// A launcher running as administrator refuses a normal program, so Windows is then asked to
/// allow it (the user sees the usual permission prompt).
pub fn close_epic() -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Full path: this may run as administrator, so nothing else called taskkill may be picked up.
        let taskkill = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join("System32")
            .join("taskkill.exe");
        let args = format!("/IM {EPIC_EXE} /F");
        let plain = std::process::Command::new(&taskkill)
            .args(args.split(' '))
            .creation_flags(0x0800_0000)
            .output()
            .map_err(|e| e.to_string())?;
        if plain.status.success() && epic_closed_within(5) {
            return Ok(());
        }
        if !epic_running() {
            return Ok(());
        }
        crate::paths::log("close Epic: not allowed as a normal program, asking Windows for permission");
        if !run_as_admin(&taskkill, &args) {
            return Err(EPIC_NOT_ALLOWED.into());
        }
        if epic_closed_within(10) {
            return Ok(());
        }
        Err(EPIC_STILL_OPEN.into())
    }
    #[cfg(not(windows))]
    Ok(())
}

#[cfg(windows)]
const EPIC_NOT_ALLOWED: &str = "The Epic Games Launcher runs as administrator, so Windows has to allow closing it. Try again and choose Yes, or right-click the Epic icon next to the clock, choose Exit, then try again.";
#[cfg(windows)]
const EPIC_STILL_OPEN: &str = "The Epic Games Launcher did not close. Right-click the Epic icon next to the clock, choose Exit, then try again.";

#[cfg(windows)]
fn epic_closed_within(seconds: u32) -> bool {
    for _ in 0..seconds * 4 {
        if !epic_running() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    !epic_running()
}

/// Starts `exe` with administrator rights after the Windows permission prompt. Returns false
/// when the user declines or it cannot start.
#[cfg(windows)]
fn run_as_admin(exe: &Path, args: &str) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use winapi::um::shellapi::ShellExecuteW;
    use winapi::um::winuser::SW_HIDE;
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let (verb, file, params) = (wide("runas".as_ref()), wide(exe.as_os_str()), wide(args.as_ref()));
    // SAFETY: all three strings are NUL terminated and outlive the call; the other
    // arguments may be null.
    let code = unsafe {
        ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), params.as_ptr(), std::ptr::null(), SW_HIDE)
    };
    code as usize > 32
}

// ── Steam: a launch option set by hand would silently undo Play Online ─────

/// Reads Rocket League's launch options from Steam's `localconfig.vdf` text.
pub fn steam_launch_options_in_vdf(vdf: &str) -> Option<String> {
    let lower = vdf.to_lowercase();
    let start = lower.find(&format!("\"{STEAM_APP_ID}\""))?;
    let open = start + lower[start..].find('{')?;
    let mut depth = 0usize;
    let mut end = lower.len();
    for (i, c) in lower[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = open + i;
                    break;
                }
            }
            _ => {}
        }
    }
    let block = &vdf[open..end];
    let k = block.to_lowercase().find("\"launchoptions\"")? + "\"launchoptions\"".len();
    let rest = &block[k..];
    let q1 = rest.find('"')? + 1;
    let q2 = q1 + rest[q1..].find('"')?;
    Some(rest[q1..q2].to_string())
}

fn steam_userdata_dirs(install: &Install) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    // ...\Steam\steamapps\common\rocketleague -> ...\Steam
    if let Some(r) = install.root.ancestors().nth(3) {
        roots.push(r.to_path_buf());
    }
    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Ok(b) = std::env::var(var) {
            roots.push(PathBuf::from(b).join("Steam"));
        }
    }
    roots
        .into_iter()
        .map(|r| r.join("userdata"))
        .filter(|p| p.is_dir())
        .flat_map(|u| fs::read_dir(u).into_iter().flatten().flatten().map(|e| e.path()))
        .collect()
}

/// True if any Steam account on this PC has `-noeac` in Rocket League's launch options.
pub fn steam_noeac_in_launch_options(install: &Install) -> bool {
    steam_userdata_dirs(install)
        .iter()
        .filter_map(|d| fs::read_to_string(d.join("config").join("localconfig.vdf")).ok())
        .any(|t| steam_launch_options_in_vdf(&t).map_or(false, |o| has_noeac(&o)))
}

// ── Starting things ─────────────────────────────────────────────────────────

/// Opens a URI with its registered handler, without going through `cmd` (which would split
/// Epic's URI at the `&`).
pub fn open_uri(uri: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", uri])
            .creation_flags(0x0800_0000)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open {uri}: {e}"))
    }
    #[cfg(not(windows))]
    {
        let _ = uri;
        Err("Launching the game only works on Windows".into())
    }
}

pub fn launch_uri(platform: Platform, no_eac: bool) -> Option<&'static str> {
    match (platform, no_eac) {
        (Platform::Steam, false) => Some("steam://rungameid/252950"),
        (Platform::Steam, true) => Some("steam://run/252950//-noeac/"),
        (Platform::Epic, _) => Some("com.epicgames.launcher://apps/Sugar?action=launch&silent=true"),
        (Platform::Other, _) => None,
    }
}

fn launch(install: &Install, no_eac: bool) -> Result<String, String> {
    rl_swapper::upk_engine::clear_rl_texture_cache();
    match launch_uri(install.platform, no_eac) {
        Some(uri) => {
            open_uri(uri)?;
            Ok(format!(
                "Starting Rocket League through {}",
                if install.platform == Platform::Steam { "Steam" } else { "Epic Games" }
            ))
        }
        None => {
            if !install.exe.is_file() {
                return Err(format!("RocketLeague.exe was not found at {}", install.exe.display()));
            }
            let mut cmd = std::process::Command::new(&install.exe);
            if no_eac {
                cmd.arg("-noeac");
            }
            cmd.current_dir(install.exe.parent().unwrap_or(Path::new(".")));
            cmd.spawn().map_err(|e| format!("Could not start Rocket League: {e}"))?;
            Ok("Starting Rocket League".into())
        }
    }
}

/// Starts the BakkesMod launcher (which injects once the game runs). No-op if it already runs.
pub fn start_bakkesmod(custom: Option<&Path>) -> Result<(), String> {
    if process_running("BakkesMod.exe") {
        return Ok(());
    }
    let exe = crate::bakkes::find_injector(custom)
        .ok_or("BakkesMod was not found. Install it from bakkesmod.com or set its location in Settings.")?;
    std::process::Command::new(&exe)
        .current_dir(exe.parent().unwrap_or(Path::new(".")))
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not start BakkesMod: {e}"))
}

// ── The three buttons ───────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayOutcome {
    pub launched: bool,
    pub message: String,
    pub restore: Option<RestoreReport>,
    pub apply: Option<ApplyReport>,
    /// Things the player should know, written for them.
    pub notes: Vec<String>,
}

fn ensure_closed() -> Result<(), String> {
    if process_running("RocketLeague.exe") {
        return Err("Rocket League is running. Close it first, then try again.".into());
    }
    Ok(())
}

fn restore_note(r: &RestoreReport) -> Option<String> {
    if !r.failed.is_empty() {
        return Some(format!(
            "{} game file(s) could not be restored. Close Rocket League and try Restore originals again, or verify the game files in Steam or Epic.",
            r.failed.len()
        ));
    }
    if !r.superseded.is_empty() {
        return Some(format!(
            "A game update had already replaced {} modded file(s), so their old backups were discarded.",
            r.superseded.len()
        ));
    }
    None
}

pub fn restore_originals(install: &Install, journal: &mut Journal) -> Result<PlayOutcome, String> {
    ensure_closed()?;
    let mut r = journal.restore_all(install);
    r.removed_added.extend(crate::ac_imports::restore_staged_custom_cars(&install.cooked));
    journal.save()?;
    rl_swapper::upk_engine::clear_rl_texture_cache();
    let n = r.restored.len() + r.removed_added.len();
    let mut out = PlayOutcome {
        message: if n == 0 && r.failed.is_empty() {
            "The game is already original".into()
        } else if r.failed.is_empty() {
            format!("Restored {n} game file(s)")
        } else {
            format!("Restored {n} game file(s), {} failed", r.failed.len())
        },
        ..Default::default()
    };
    out.notes.extend(restore_note(&r));
    out.restore = Some(r);
    Ok(out)
}

pub struct OnlineOptions {
    /// Put the setup into the game before starting online. Off by default; the UI warns that this
    /// is not checked against EAC.
    pub keep_changes: bool,
}

/// Brings the game files into the state Play online should start with: original, or original plus
/// the whole setup when the player chose to keep changes online.
fn prepare_online<P: FnMut(usize, usize, &str)>(
    install: &Install,
    journal: &mut Journal,
    catalog: &[CatalogItem],
    setup: &Setup,
    opts: &OnlineOptions,
    progress: P,
) -> Result<PlayOutcome, String> {
    let mut out = PlayOutcome::default();
    let restored = if opts.keep_changes {
        replay_setup(install, journal, catalog, setup, progress, &mut out)
    } else {
        let mut r = journal.restore_all(install);
        r.removed_added.extend(crate::ac_imports::restore_staged_custom_cars(&install.cooked));
        journal.save()?;
        out.notes.extend(restore_note(&r));
        let ok = r.failed.is_empty();
        out.restore = Some(r);
        ok
    };
    if !restored {
        out.message = "Some game files could not be restored, so the game was not started".into();
    }
    Ok(out)
}

/// The game build and the Underglow build: a new version of either may write the same setup differently.
fn setup_base(install: &Install) -> String {
    let app = std::env::current_exe().ok().and_then(|p| fs::metadata(p).ok()).map(|m| {
        let at = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        (m.len(), at)
    });
    format!("{}|{app:?}", install.build_fingerprint())
}

/// Brings the game folder to the setup, redoing only what changed since Underglow last wrote it. Returns false when
/// originals could not be put back, so the game should not start.
fn replay_setup<P: FnMut(usize, usize, &str)>(
    install: &Install,
    journal: &mut Journal,
    catalog: &[CatalogItem],
    setup: &Setup,
    progress: P,
    out: &mut PlayOutcome,
) -> bool {
    crate::paths::drop_outdated_originals(&install.build_fingerprint());
    let run = apply_game_changes(install, journal, catalog, setup, &setup_base(install), progress);
    if let Some(r) = run.restore {
        out.notes.extend(restore_note(&r));
        let failed = !r.failed.is_empty();
        out.restore = Some(r);
        if failed {
            return false;
        }
    }
    let rep = run.report;
    if rep.failed() > 0 {
        out.notes.push(format!("{} change(s) could not be applied. Details are in the activity list.", rep.failed()));
    }
    if rep.results.is_empty() && rep.kept > 0 {
        out.notes.push("Your setup was already in the game, so nothing had to be written.".into());
    }
    crate::paths::log(&format!("setup: {} part(s) written, {} kept", rep.results.len(), rep.kept));
    out.apply = Some(rep);
    true
}

pub fn play_online<P: FnMut(usize, usize, &str)>(
    install: &Install,
    journal: &mut Journal,
    catalog: &[CatalogItem],
    setup: &Setup,
    opts: &OnlineOptions,
    progress: P,
) -> Result<PlayOutcome, String> {
    ensure_closed()?;
    if install.platform == Platform::Epic {
        // Do this first: if Epic has to be closed, nothing else has happened yet.
        set_epic_noeac(false)?;
    }
    let mut out = prepare_online(install, journal, catalog, setup, opts, progress)?;
    if out.restore.as_ref().is_some_and(|r| !r.failed.is_empty()) {
        return Ok(out);
    }
    if install.platform == Platform::Steam && steam_noeac_in_launch_options(install) {
        out.notes.push(
            "Your Steam launch options for Rocket League contain -noeac, which keeps you out of online matches. Remove it in Steam: Rocket League, Properties, General.".into(),
        );
    }
    out.message = launch(install, false)?;
    out.launched = true;
    Ok(out)
}

pub struct OfflineOptions<'a> {
    pub start_bakkesmod: bool,
    pub bakkes_exe: Option<&'a Path>,
}

pub fn play_offline<P: FnMut(usize, usize, &str)>(
    install: &Install,
    journal: &mut Journal,
    catalog: &[CatalogItem],
    setup: &Setup,
    opts: &OfflineOptions,
    progress: P,
) -> Result<PlayOutcome, String> {
    ensure_closed()?;
    if install.platform == Platform::Epic {
        // Do this first: if Epic has to be closed, nothing else has happened yet.
        set_epic_noeac(true)?;
    }
    let mut out = PlayOutcome::default();
    replay_setup(install, journal, catalog, setup, progress, &mut out);
    if let (Some(wanted), Some(root)) = (&setup.plugins, crate::bakkes::data_root().filter(|r| r.is_dir())) {
        if let Err(e) = crate::bakkes::set_enabled_set_in(&root, wanted) {
            out.notes.push(format!("Plugin choices were not applied: {e}"));
        }
    }
    if let (Some(wanted), Some(active)) = (&setup.ac_packs, crate::alphaconsole::decal_root()) {
        if let Err(e) = crate::alphaconsole::set_enabled_set_in(&active, &crate::paths::parked_ac_dir(), wanted) {
            out.notes.push(format!("AlphaConsole pack choices were not applied: {e}"));
        }
    }
    if opts.start_bakkesmod {
        if let Err(e) = start_bakkesmod(opts.bakkes_exe) {
            out.notes.push(e);
        }
    }
    out.message = launch(install, true)?;
    out.launched = true;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INI: &str = "[RemoveFromQuickLaunch]\r\n\r\n[Launcher]\r\nForceMinimizeToSystemTray=False\r\n";

    #[test]
    fn epic_noeac_add_remove_keeps_rest() {
        let on = set_epic_noeac_in_ini(INI, true);
        assert!(on.contains("\r\n"));
        assert!(has_noeac(&epic_args_in_ini(&on).unwrap()));
        assert!(on.contains("ForceMinimizeToSystemTray=False"));
        // Key sits inside [Launcher].
        let li = on.find("[Launcher]").unwrap();
        assert!(on.find(EPIC_KEY).unwrap() > li);

        let with_other = on.replace("=-noeac", "=-high -noeac");
        let off = set_epic_noeac_in_ini(&with_other, false);
        assert_eq!(epic_args_in_ini(&off).unwrap(), "-high");
        let again = set_epic_noeac_in_ini(&set_epic_noeac_in_ini(&with_other, true), true);
        assert_eq!(again.matches("-noeac").count(), 1);

        // Turning off a file that never had it changes nothing.
        assert_eq!(set_epic_noeac_in_ini(INI, false), INI);
        // No [Launcher] section yet.
        let bare = set_epic_noeac_in_ini("[Other]\nA=1\n", true);
        assert!(bare.contains("[Launcher]\n") && has_noeac(&epic_args_in_ini(&bare).unwrap()));
    }

    #[test]
    fn reads_steam_launch_options() {
        let vdf = r#""UserLocalConfigStore" { "Software" { "Valve" { "Steam" { "apps" {
            "730" { "LaunchOptions" "-novid" }
            "252950" { "LastPlayed" "1" "LaunchOptions" "-noeac -high" "cloud" { "x" "y" } }
            "999" { "LaunchOptions" "-other" } } } } } }"#;
        assert_eq!(steam_launch_options_in_vdf(vdf).as_deref(), Some("-noeac -high"));
        let none = r#""apps" { "252950" { "LastPlayed" "1" } "999" { "LaunchOptions" "-noeac" } }"#;
        assert_eq!(steam_launch_options_in_vdf(none), None);
    }

    #[test]
    fn online_applies_the_setup_only_when_changes_are_kept() {
        let t = tempfile::tempdir().unwrap();
        let cooked = t.path().join("TAGame").join("CookedPCConsole");
        fs::create_dir_all(&cooked).unwrap();
        let install = Install {
            platform: Platform::Other,
            exe: t.path().join("RocketLeague.exe"),
            cooked,
            root: t.path().to_path_buf(),
        };
        // A ball whose image does not exist: applying it reports a failure, which shows it was tried.
        let setup = Setup {
            ball: Some(crate::setup::BallOp { image: "missing".into(), all_modes: false, colors: None }),
            ..Default::default()
        };
        let run = |keep_changes| {
            let opts = OnlineOptions { keep_changes };
            prepare_online(&install, &mut Journal::default(), &[], &setup, &opts, |_, _, _| {}).unwrap()
        };
        assert_eq!(run(true).apply.map(|a| a.results.len()), Some(1));
        assert!(run(false).apply.is_none());
    }

    #[test]
    fn launch_uris() {
        assert_eq!(launch_uri(Platform::Steam, true), Some("steam://run/252950//-noeac/"));
        assert_eq!(launch_uri(Platform::Steam, false), Some("steam://rungameid/252950"));
        assert!(launch_uri(Platform::Epic, true).unwrap().contains("Sugar"));
        assert_eq!(launch_uri(Platform::Other, false), None);
    }

    const V2: &str = r#"{
  "games": {
    "other:game:Id": { "autoUpdate": false },
    "9773aa1aa54f4f7b80e44bef04986cea:530145df28a24424923f5828cc9031a1:Sugar": { "priorityDownload": true }
  },
  "addons": {},
  "quixelBridgeOptOutsCleared": true
}"#;

    #[test]
    fn epic_v2_noeac_is_added_and_taken_out_again_without_touching_the_rest() {
        let on = set_epic_noeac_in_json(V2, true).unwrap();
        assert!(has_noeac(&epic_v2_args_in_json(&on).unwrap()));
        let v: serde_json::Value = serde_json::from_str(&on).unwrap();
        assert_eq!(v["games"]["other:game:Id"]["autoUpdate"], false);
        assert_eq!(v["games"][EPIC_APP_ID]["priorityDownload"], true);
        assert_eq!(v["quixelBridgeOptOutsCleared"], true);
        // Adding twice changes nothing, and the text is then returned as it came.
        assert_eq!(set_epic_noeac_in_json(&on, true).unwrap(), on);
        let off = set_epic_noeac_in_json(&on, false).unwrap();
        assert_eq!(epic_v2_args_in_json(&off), None);
        let v: serde_json::Value = serde_json::from_str(&off).unwrap();
        assert_eq!(v["games"][EPIC_APP_ID]["priorityDownload"], true, "the player's own entry keeps its other keys");
        assert!(v["games"][EPIC_APP_ID].get("additionalCommands").is_none());
    }

    #[test]
    fn epic_v2_keeps_the_players_other_arguments_and_removes_an_empty_entry() {
        let with_other = r#"{"games":{"9773aa1aa54f4f7b80e44bef04986cea:530145df28a24424923f5828cc9031a1:Sugar":{"additionalCommandsEnabled":true,"additionalCommands":"-high -NOEAC"}}}"#;
        assert!(has_noeac(&epic_v2_args_in_json(with_other).unwrap()));
        let off = set_epic_noeac_in_json(with_other, false).unwrap();
        assert_eq!(epic_v2_args_in_json(&off).unwrap(), "-high");
        // Our own entry, holding nothing else, goes away completely.
        let ours = set_epic_noeac_in_json(r#"{"games":{}}"#, true).unwrap();
        let gone = set_epic_noeac_in_json(&ours, false).unwrap();
        let v: serde_json::Value = serde_json::from_str(&gone).unwrap();
        assert!(v["games"].as_object().unwrap().is_empty());
    }

    #[test]
    fn epic_v2_missing_file_starts_from_the_launchers_own_shape_and_off_leaves_it_missing() {
        assert_eq!(set_epic_noeac_in_json("", false).unwrap(), "");
        assert_eq!(set_epic_noeac_in_json("  \n", false).unwrap(), "  \n");
        let made = set_epic_noeac_in_json("", true).unwrap();
        let v: serde_json::Value = serde_json::from_str(&made).unwrap();
        assert!(v["addons"].is_object() && v["cloudSaves"].is_object() && v["rememberedLaunchChoices"].is_object());
        assert!(has_noeac(&epic_v2_args_in_json(&made).unwrap()));
    }

    #[test]
    fn epic_v2_arguments_only_count_while_the_launcher_is_told_to_pass_them() {
        let disabled = r#"{"games":{"9773aa1aa54f4f7b80e44bef04986cea:530145df28a24424923f5828cc9031a1:Sugar":{"additionalCommandsEnabled":false,"additionalCommands":"-noeac"}}}"#;
        assert_eq!(epic_v2_args_in_json(disabled), None);
        // Turning it on flips the switch as well as the text.
        assert!(has_noeac(&epic_v2_args_in_json(&set_epic_noeac_in_json(disabled, true).unwrap()).unwrap()));
        assert_eq!(epic_v2_args_in_json("not json"), None);
    }

    #[test]
    fn epic_v2_unreadable_settings_are_left_alone() {
        assert!(set_epic_noeac_in_json("{ broken", true).is_err());
        assert!(set_epic_noeac_in_json("[1,2]", true).is_err());
        assert!(set_epic_noeac_in_json(r#"{"games": 5}"#, true).is_err());
    }
}
