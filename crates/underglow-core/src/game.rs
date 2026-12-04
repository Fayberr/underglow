//! Finding Rocket League and telling game versions apart.

use rl_swapper::upk_engine::{discover_rl_installations, RlPlatform};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Steam,
    Epic,
    Other,
}

impl From<RlPlatform> for Platform {
    fn from(p: RlPlatform) -> Self {
        match p {
            RlPlatform::Steam => Platform::Steam,
            RlPlatform::Epic => Platform::Epic,
            RlPlatform::Manual => Platform::Other,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Install {
    pub platform: Platform,
    pub root: PathBuf,
    pub cooked: PathBuf,
    pub exe: PathBuf,
}

impl Install {
    /// Builds an install from a folder the user picked: the game root, `TAGame` or `CookedPCConsole`.
    pub fn from_folder(folder: &Path) -> Option<Install> {
        let candidates = [
            folder.to_path_buf(),
            folder.parent().map(Path::to_path_buf).unwrap_or_default(),
            folder.parent().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default(),
        ];
        for root in candidates {
            let cooked = root.join("TAGame").join("CookedPCConsole");
            if cooked.is_dir() {
                let low = root.to_string_lossy().to_lowercase();
                let platform = if low.contains("steamapps") {
                    Platform::Steam
                } else if low.contains("epic") {
                    Platform::Epic
                } else {
                    Platform::Other
                };
                return Some(Install {
                    platform,
                    exe: root.join("Binaries").join("Win64").join("RocketLeague.exe"),
                    cooked,
                    root,
                });
            }
        }
        None
    }

    /// Identifies the installed game build. Changes whenever Steam or Epic patches the game,
    /// which is what tells the journal that old backups may be out of date.
    pub fn build_fingerprint(&self) -> String {
        let meta = fs::metadata(&self.exe);
        let (len, mtime) = match meta {
            Ok(m) => (
                m.len(),
                m.modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0),
            ),
            Err(_) => (0, 0),
        };
        format!("{len}:{mtime}")
    }

    pub fn tagame(&self) -> PathBuf {
        self.root.join("TAGame")
    }
}

pub fn discover() -> Vec<Install> {
    discover_rl_installations()
        .into_iter()
        .map(|i| Install {
            platform: i.platform.into(),
            root: i.root_dir,
            cooked: i.cooked_dir,
            exe: i.exe_path,
        })
        .collect()
}

/// True when a process with this exe name runs (Windows only; false elsewhere).
pub fn process_running(exe_name: &str) -> bool {
    if exe_name.eq_ignore_ascii_case("RocketLeague.exe") {
        return rl_swapper::upk_engine::is_rocket_league_running();
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = std::process::Command::new("tasklist")
            .args(["/FI", &format!("IMAGENAME eq {exe_name}"), "/NH", "/FO", "CSV"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        if let Ok(o) = out {
            let s = String::from_utf8_lossy(&o.stdout).to_lowercase();
            return s.contains(&format!("\"{}\"", exe_name.to_lowercase()));
        }
        false
    }
    #[cfg(not(windows))]
    {
        let _ = exe_name;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_folder_accepts_root_tagame_or_cooked() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("steamapps").join("common").join("rocketleague");
        let cooked = root.join("TAGame").join("CookedPCConsole");
        fs::create_dir_all(&cooked).unwrap();
        for pick in [root.clone(), root.join("TAGame"), cooked.clone()] {
            let i = Install::from_folder(&pick).expect("found");
            assert_eq!(i.cooked, cooked);
            assert_eq!(i.platform, Platform::Steam);
        }
        assert!(Install::from_folder(t.path()).is_none());
    }

    #[test]
    fn fingerprint_changes_with_exe() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("Epic Games").join("rocketleague");
        fs::create_dir_all(root.join("TAGame").join("CookedPCConsole")).unwrap();
        fs::create_dir_all(root.join("Binaries").join("Win64")).unwrap();
        let i = Install::from_folder(&root).unwrap();
        assert_eq!(i.platform, Platform::Epic);
        fs::write(&i.exe, b"v1").unwrap();
        let a = i.build_fingerprint();
        fs::write(&i.exe, b"version2").unwrap();
        assert_ne!(a, i.build_fingerprint());
    }
}
