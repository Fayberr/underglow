//! Looks for a newer Underglow and installs it when the player says so.
//! The address and the public key are in `tauri.conf.json` (`plugins.updater`). A download that is not signed
//! with the matching private key is refused, so only the project's own releases can be installed.

use crate::AppState;
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};
use underglow_core::{game, paths};

/// What the last check found, so installing does not have to look again.
#[derive(Default)]
pub struct Pending(Mutex<Option<Update>>);

#[derive(Serialize)]
pub struct Found {
    version: String,
    notes: Option<String>,
}

const PLAYING: &str = "Close Rocket League first, then install the update.";

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<Found>, String> {
    let looked = async { app.updater()?.check().await }.await;
    let update = looked.map_err(|e| {
        paths::log(&format!("update check failed: {e}"));
        e.to_string()
    })?;
    let found = update.as_ref().map(|u| Found { version: u.version.clone(), notes: u.body.clone() });
    if let Some(f) = &found {
        paths::log(&format!("update available: {}", f.version));
    }
    *app.state::<Pending>().0.lock().map_err(|e| e.to_string())? = update;
    Ok(found)
}

/// After an update the installer starts Underglow behind other windows. The first start of a new
/// version (the version that ran last differs) brings the window to the front once.
pub fn front_after_update(app: &AppHandle) {
    let file = paths::root().join("last-version");
    let now = app.package_info().version.to_string();
    let before = std::fs::read_to_string(&file).ok();
    let _ = std::fs::write(&file, &now);
    // No note yet but saved settings: an older version ran here before, so this is an update too.
    let updated = match before {
        Some(b) => b.trim() != now,
        None => paths::state_file().exists(),
    };
    if !updated {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        // Give the window a moment to exist and show.
        std::thread::sleep(std::time::Duration::from_millis(900));
        let Some(w) = app.get_webview_window("main") else { return };
        let _ = w.unminimize();
        let _ = w.show();
        // Windows does not let a program started in the background take the focus outright;
        // staying on top for a moment puts it in front anyway.
        let _ = w.set_always_on_top(true);
        let _ = w.set_focus();
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let _ = w.set_always_on_top(false);
        paths::log("brought the window to the front after the update");
    });
}

/// Downloads the update and starts its installer, which closes Underglow and opens the new one.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    // Not during a match: Underglow may still have to put game files back when the game closes.
    if game::process_running("RocketLeague.exe") {
        return Err(PLAYING.into());
    }
    let update = app.state::<Pending>().0.lock().map_err(|e| e.to_string())?.clone().ok_or("Check for updates first.")?;
    let bytes = update.download(|_, _| {}, || {}).await.map_err(|e| {
        paths::log(&format!("update download failed: {e}"));
        format!("The download did not work: {e}")
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        // Held until the app is gone, so no file change can start while the installer takes over.
        let _no_changes = st.game_lock.try_lock().map_err(|_| "Another change is still running. Wait for it to finish.".to_string())?;
        if game::process_running("RocketLeague.exe") {
            return Err(PLAYING.to_string());
        }
        paths::log(&format!("installing update {}", update.version));
        update.install(bytes).map_err(|e| format!("The update could not be installed: {e}"))
    })
    .await
    .map_err(|e| e.to_string())?
}
