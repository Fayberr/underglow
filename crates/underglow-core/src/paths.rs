//! Where Underglow keeps its data. Everything lives under one root so a reset is one folder.
//!
//! Windows: `%LOCALAPPDATA%\Underglow`. Tests and other OSes: `UNDERGLOW_HOME` or a temp folder.

use std::fs;
use std::path::PathBuf;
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
