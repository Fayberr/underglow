//! Graphics presets: the game's own `TASystemSettings.ini`. The player's file is kept before the
//! first change, so one button puts it back. Only the preset's keys are rewritten, so resolution
//! and frame limit stay as they are.

use rl_swapper::graphics_ini::{patch_system_settings_ini_text, read_ini_text_lossy, GraphicsPresetId};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub detail: &'static str,
    #[serde(skip)]
    engine: GraphicsPresetId,
}

pub const PRESETS: [Preset; 5] = [
    Preset { id: "dark", name: "Dark textures", detail: "The darker community look with sharp textures.", engine: GraphicsPresetId::DarkTextures },
    Preset { id: "dark-clear", name: "Dark textures, no blur", detail: "The darker look without motion blur, depth blur, bloom or lens flares.", engine: GraphicsPresetId::DarkTexturesCompetitive },
    Preset { id: "fps", name: "Most frames per second", detail: "Switches off shadows and reflections and makes world textures very small.", engine: GraphicsPresetId::PotatoMaxFps },
    Preset { id: "clean", name: "Clean and competitive", detail: "No shadows, bloom or blur, with sharp cars and pitch.", engine: GraphicsPresetId::ProEsport },
    Preset { id: "sharp", name: "Sharpest picture", detail: "Larger textures, shadows and reflections than the game's menu offers. Needs a strong PC.", engine: GraphicsPresetId::UltraCrisp },
];

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// The game has written its settings file.
    pub found: bool,
    /// The player's own file is kept and can be put back.
    pub changed: bool,
    pub locked: bool,
}

pub fn ini_path(documents: &Path) -> PathBuf {
    documents.join("My Games").join("Rocket League").join("TAGame").join("Config").join("TASystemSettings.ini")
}

pub fn status(ini: &Path, kept: &Path) -> Status {
    let meta = fs::metadata(ini).ok();
    Status {
        found: meta.is_some(),
        changed: kept.is_file(),
        locked: meta.is_some_and(|m| m.permissions().readonly()),
    }
}

#[allow(clippy::permissions_set_readonly_false)]
fn set_locked(path: &Path, locked: bool) -> Result<(), String> {
    let mut p = fs::metadata(path).map_err(|e| format!("Could not read the settings file: {e}"))?.permissions();
    p.set_readonly(locked);
    fs::set_permissions(path, p).map_err(|e| format!("Could not change the settings file's lock: {e}"))
}

pub fn apply(ini: &Path, kept: &Path, id: &str, lock: bool) -> Result<String, String> {
    let preset = PRESETS.iter().find(|p| p.id == id).ok_or("That graphics preset does not exist")?;
    if !ini.is_file() {
        return Err("The game's settings file does not exist yet. Start Rocket League once, close it, then try again.".into());
    }
    let current = read_ini_text_lossy(ini)?;
    if !current.to_ascii_lowercase().contains("[systemsettings]") {
        return Err("The game's settings file looks different than expected, so it was left alone".into());
    }
    if !kept.is_file() {
        if let Some(dir) = kept.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let bytes = fs::read(ini).map_err(|e| e.to_string())?;
        fs::write(kept, bytes).map_err(|e| format!("Could not keep a copy of your settings: {e}"))?;
    }
    set_locked(ini, false)?;
    let patched = patch_system_settings_ini_text(&current, &preset.engine.config().to_kv_overrides());
    fs::write(ini, patched).map_err(|e| format!("Could not write the settings file: {e}"))?;
    if lock {
        set_locked(ini, true)?;
    }
    Ok(format!("{} is set. It shows the next time Rocket League starts.", preset.name))
}

pub fn restore(ini: &Path, kept: &Path) -> Result<String, String> {
    let bytes = fs::read(kept).map_err(|_| "There is no kept copy of your settings".to_string())?;
    if ini.is_file() {
        set_locked(ini, false)?;
    }
    fs::write(ini, bytes).map_err(|e| format!("Could not write the settings file: {e}"))?;
    fs::remove_file(kept).map_err(|e| e.to_string())?;
    Ok("Your own graphics settings are back".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_keeps_resolution_and_restore_gives_back_the_exact_file() {
        let t = tempfile::tempdir().unwrap();
        let (ini, kept) = (t.path().join("TASystemSettings.ini"), t.path().join("kept/own.ini"));
        let own = "[SystemSettings]\r\nResX=2560\r\nResY=1440\r\nMotionBlur=True\r\n";
        assert!(apply(&ini, &kept, "dark", false).is_err());
        fs::write(&ini, own).unwrap();
        apply(&ini, &kept, "fps", true).unwrap();
        assert!(status(&ini, &kept).locked);
        // A second preset must not replace the kept copy with the first preset's file.
        apply(&ini, &kept, "dark-clear", false).unwrap();
        let now = fs::read_to_string(&ini).unwrap();
        assert!(now.contains("ResX=2560") && now.contains("MotionBlur=False"));
        assert!(!status(&ini, &kept).locked);
        restore(&ini, &kept).unwrap();
        assert_eq!(fs::read_to_string(&ini).unwrap(), own);
        assert!(!status(&ini, &kept).changed);
    }
}
