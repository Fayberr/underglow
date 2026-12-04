//! Where Underglow keeps its data. Everything lives under one root so a reset is one folder.
//!
//! Windows: `%LOCALAPPDATA%\Underglow`. Tests and other OSes: `UNDERGLOW_HOME` or a temp folder.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static ROOT: OnceLock<PathBuf> = OnceLock::new();

fn default_root() -> PathBuf {
    if let Ok(p) = std::env::var("UNDERGLOW_HOME") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("Underglow");
    }
    std::env::temp_dir().join("underglow")
}

/// The data root. Fixed on first use for the life of the process.
pub fn root() -> PathBuf {
    let p = ROOT.get_or_init(default_root).clone();
    let _ = fs::create_dir_all(&p);
    p
}

fn sub(name: &str) -> PathBuf {
    let p = root().join(name);
    let _ = fs::create_dir_all(&p);
    p
}

/// Engine data (pristine vault, icon cache, mesh cache, workshop library).
pub fn engine_dir() -> PathBuf {
    sub("engine")
}
/// The engine keeps its own copy of every original it has seen and prefers it over the game
/// folder. After a game update those copies are old, so they are thrown away.
pub fn drop_outdated_originals(build: &str) {
    drop_outdated_originals_in(&engine_dir(), build);
}

fn drop_outdated_originals_in(engine: &Path, build: &str) {
    let marker = engine.join("originals-build.txt");
    if fs::read_to_string(&marker).ok().as_deref() == Some(build) {
        return;
    }
    let vault = engine.join("Backups").join("Pristine Vault");
    if vault.is_dir() && fs::remove_dir_all(&vault).is_err() {
        return;
    }
    let _ = fs::create_dir_all(engine);
    let _ = fs::write(marker, build);
}

/// Content-addressed images used by setups (decals, balls).
pub fn assets_dir() -> PathBuf {
    sub("assets")
}
pub fn presets_dir() -> PathBuf {
    sub("presets")
}
/// AlphaConsole packs the user switched off are parked here.
pub fn parked_ac_dir() -> PathBuf {
    sub("alphaconsole-off")
}
pub fn state_file() -> PathBuf {
    root().join("state.json")
}
pub fn journal_file() -> PathBuf {
    root().join("journal.json")
}
pub fn log_file() -> PathBuf {
    root().join("underglow.log")
}

/// Points the vendored engine at our data folder instead of `Downloads\RL Swapper`.
/// Call once at startup before any engine function runs.
pub fn wire_engine() {
    let dir = engine_dir();
    // Safe: called at startup on the main thread before worker threads exist.
    std::env::set_var("RL_SWAPPER_HUB_OVERRIDE", dir);
}

/// Appends one line to the log. Never fails the caller.
pub fn log(line: &str) {
    use std::io::Write;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(log_file()) {
        let _ = writeln!(f, "[{ts}] {line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_originals_are_dropped_only_after_a_game_update() {
        let t = tempfile::tempdir().unwrap();
        let vault = t.path().join("Backups").join("Pristine Vault");
        let copy = vault.join("A_SF.upk");
        let put = || {
            fs::create_dir_all(&vault).unwrap();
            fs::write(&copy, b"o").unwrap();
        };
        drop_outdated_originals_in(t.path(), "1");
        put();
        drop_outdated_originals_in(t.path(), "1");
        assert!(copy.exists());
        drop_outdated_originals_in(t.path(), "2");
        assert!(!copy.exists());
    }
}
