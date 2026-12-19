//! Tauri layer: commands the UI calls, the `ug://` image protocol and app state.
//! All real work happens in `underglow-core`; this file only wires it to the window.

mod discord_status;
mod match_stats;
#[cfg(windows)]
mod stack;
mod pad;
mod protocol;
mod hung_game;
mod updates;

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use tauri::{AppHandle, Emitter, Manager};
use underglow_core::alphaconsole;
use underglow_core::bakkes;
use underglow_core::after_game::AfterGame;
use underglow_core::game::{self, Install};
use underglow_core::graphics;
use underglow_core::journal::Journal;
use underglow_core::rl_swapper::custom_studio::compose_pfp_with_border_preview;
use underglow_core::launch::{self, OfflineOptions, OnlineOptions, PlayOutcome};
use underglow_core::paths;
use underglow_core::presets;
use underglow_core::rl_swapper::icon_system::IconCacheManager;
use underglow_core::rl_swapper::mesh_3d::{load_car_body_mesh, DecalPaintFinish};
use underglow_core::rl_swapper::studio_builders::{
    ball_preset_palette, generate_ball_in_colours, generate_builtin_ball_look_for_cooked,
    generate_procedural_sky, inspect_stadium_arenas, render_boost_meter_preview, BoostLook,
    HudStudioConfig, StadiumArenaStatus, BUILTIN_BALL_LOOKS, SKY_PRESETS,
};
use underglow_core::rl_swapper::templates::{generate_ball_template, generate_decal_template_for_car};
use underglow_core::rl_swapper::upk_engine::{load_catalog_items, official_paints, CatalogItem};
use underglow_core::rl_swapper::workshop::{
    cached_online_workshop_maps, delete_library_map, download_online_workshop_map_with_progress,
    fetch_all_online_workshop_maps, find_library_map_by_id_or_slug, import_workshop_file_or_zip,
    list_library_maps, OnlineWorkshopItem, WorkshopCatalog, WorkshopMapEntry,
};
use underglow_core::setup::{self, Setup};
use underglow_core::sounds::{self, Bank, Imported};
use underglow_core::{assets, util};

// ── State ───────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Keep every file change (not only item swaps) in place for Play Online. On by default (Fabian, 2026-12-11); saved
    /// settings always carry the field, so installs from before keep what they had.
    pub keep_swaps_online: bool,
    pub start_bakkes_offline: bool,
    pub bakkes_exe: Option<PathBuf>,
    /// Download item icons the game files do not contain.
    pub online_icons: bool,
    /// Ask GitHub for a newer Underglow at start and every few hours.
    pub check_updates: bool,
    /// Put the original files back once the game Underglow started has closed.
    pub restore_after_game: bool,
    /// Read the game's own match feed for the Stats page, overlay and moment sounds.
    pub match_stats: bool,
    /// Peak tag (highest 2v2 rating) on every player of the live match. Off by default: it looks each player up on
    /// rlstats.net, so their names leave the PC.
    pub peak_mmr: bool,
    /// The mode that gets the crown on the Peak tag (highest in the match) and whose peak a click copies.
    pub peak_main: underglow_core::ranks::Mode,
    /// Small always-on-top box with the session while a match runs.
    pub overlay: bool,
    /// Controller sticks, triggers and buttons in the overlay.
    pub input_overlay: bool,
    /// "top-left", "top-right", "bottom-left" or "bottom-right".
    pub overlay_corner: String,
    /// Controller drawing in the overlay: "auto" (follows the connected controller), "xbox" or "playstation".
    pub pad_layout: String,
    /// Show the match as your Discord status.
    pub discord_status: bool,
    /// ID of a Discord application the player made, which names the status.
    pub discord_app_id: String,
    /// Own sound per moment, by imported sound id.
    pub cue_sounds: match_stats::CueSounds,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            keep_swaps_online: true,
            start_bakkes_offline: true,
            bakkes_exe: None,
            online_icons: true,
            check_updates: true,
            restore_after_game: false,
            match_stats: true,
            peak_mmr: false,
            peak_main: Default::default(),
            overlay: false,
            input_overlay: false,
            discord_status: false,
            discord_app_id: String::new(),
            overlay_corner: "top-right".into(),
            pad_layout: "auto".into(),
            cue_sounds: Default::default(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Persisted {
    install: Option<Install>,
    setup: Setup,
    settings: Settings,
    active_preset: Option<String>,
    boost_presets: Vec<HudStudioConfig>,
    /// Set while Underglow waits for the game to close so it can restore.
    after_game: Option<AfterGame>,
}

pub struct AppState {
    data: Mutex<Persisted>,
    catalog: RwLock<Option<Arc<Catalog>>>,
    pub(crate) icons: IconCacheManager,
    /// Held while game files or plugin folders change, so two changes never overlap.
    game_lock: Mutex<()>,
}

pub(crate) struct Catalog {
    pub items: Vec<CatalogItem>,
    present: HashSet<String>,
}

impl AppState {
    fn save(&self) {
        if let Ok(d) = self.data.lock() {
            let _ = util::write_json(&paths::state_file(), &*d);
        }
    }
    pub(crate) fn install(&self) -> Option<Install> {
        self.data.lock().ok()?.install.clone()
    }
    fn settings(&self) -> Settings {
        self.data.lock().map(|d| d.settings.clone()).unwrap_or_default()
    }
    fn setup(&self) -> Setup {
        self.data.lock().map(|d| d.setup.clone()).unwrap_or_default()
    }
    pub(crate) fn online_icons(&self) -> bool {
        self.settings().online_icons
    }
    /// Starts or ends the wait for the game to close.
    fn set_after_game(&self, watch: Option<AfterGame>) {
        if let Ok(mut d) = self.data.lock() {
            if d.after_game == watch {
                return;
            }
            d.after_game = watch;
        }
        self.save();
    }
    /// After the game was started: wait for it to close, if the player asked for that.
    fn watch_if_wanted(&self, out: &PlayOutcome, install: &Install) {
        let wanted = self.settings().restore_after_game && out.launched && Journal::load().modified_count(install) > 0;
        self.set_after_game(wanted.then(AfterGame::default));
    }
    pub(crate) fn catalog(&self) -> Arc<Catalog> {
        if let Some(c) = self.catalog.read().ok().and_then(|g| g.clone()) {
            return c;
        }
        let cooked = self.install().map(|i| i.cooked);
        let items = load_catalog_items(cooked.as_deref());
        let present: HashSet<String> = cooked
            .and_then(|c| std::fs::read_dir(c).ok())
            .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_lowercase()).collect())
            .unwrap_or_default();
        let c = Arc::new(Catalog { items, present });
        if let Ok(mut g) = self.catalog.write() {
            *g = Some(c.clone());
        }
        c
    }
    fn reset_catalog(&self) {
        if let Ok(mut g) = self.catalog.write() {
            *g = None;
        }
    }
}

fn need_install(st: &AppState) -> Result<Install, String> {
    st.install().ok_or_else(|| "Choose your Rocket League folder in Settings first".to_string())
}

/// Runs blocking work off the UI thread.
async fn blocking<T, F>(app: AppHandle, f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&AppHandle, &AppState) -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        f(&app, &st)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn locked<T>(st: &AppState, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let _g = st
        .game_lock
        .try_lock()
        .map_err(|_| "Another change is still running. Wait for it to finish.".to_string())?;
    f()
}

// ── App state commands ──────────────────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StateDto {
    version: String,
    data_dir: PathBuf,
    install: Option<Install>,
    setup: Setup,
    settings: Settings,
    active_preset: Option<String>,
    game_running: bool,
    epic_running: bool,
    epic_noeac: bool,
    modified_files: usize,
    bakkes: bakkes::BakkesStatus,
    /// True once Underglow ships its own Discord application, so no ID needs pasting.
    discord_built_in: bool,
}

#[tauri::command]
async fn get_state(app: AppHandle) -> Result<StateDto, String> {
    blocking(app, |app, st| {
        let d = st.data.lock().map_err(|e| e.to_string())?.clone();
        let modified = d.install.as_ref().map_or(0, |i| Journal::load().modified_count(i));
        Ok(StateDto {
            version: app.package_info().version.to_string(),
            data_dir: paths::root(),
            game_running: game::process_running("RocketLeague.exe"),
            epic_running: launch::epic_running(),
            epic_noeac: launch::epic_noeac_set(),
            modified_files: modified,
            bakkes: bakkes::status(d.settings.bakkes_exe.as_deref()),
            discord_built_in: underglow_core::discord::valid_app_id(underglow_core::discord::APP_ID),
            install: d.install,
            setup: d.setup,
            settings: d.settings,
            active_preset: d.active_preset,
        })
    })
    .await
}

/// Only the process list, so the window can ask often without reading the journal or BakkesMod
/// state. Used to notice the game starting and closing within a second.
#[tauri::command]
async fn game_running() -> bool {
    game::process_running("RocketLeague.exe")
}

/// Closes Rocket League: a normal close request first, ending the process if it ignores it.
#[tauri::command]
async fn close_game() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        if hung_game::close_game() {
            Ok(())
        } else {
            Err("Rocket League did not close. Close it from its own window or the task manager.".to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn find_installs(app: AppHandle) -> Result<Vec<Install>, String> {
    blocking(app, |_, _| Ok(game::discover())).await
}

#[tauri::command]
async fn set_install(app: AppHandle, path: String) -> Result<Install, String> {
    blocking(app, move |_, st| {
        let i = Install::from_folder(std::path::Path::new(&path))
            .ok_or("That folder does not contain Rocket League. Pick the rocketleague folder or TAGame inside it.")?;
        st.data.lock().map_err(|e| e.to_string())?.install = Some(i.clone());
        st.save();
        st.reset_catalog();
        st.icons.index_cooked_dir(&i.cooked);
        Ok(i)
    })
    .await
}

#[tauri::command]
fn save_settings(app: AppHandle, state: tauri::State<'_, AppState>, settings: Settings) -> Result<(), String> {
    state.data.lock().map_err(|e| e.to_string())?.settings = settings;
    state.save();
    match_stats::sync_overlay(app);
    Ok(())
}

#[tauri::command]
fn save_setup(state: tauri::State<'_, AppState>, setup: Setup, active_preset: Option<String>) -> Result<(), String> {
    {
        let mut d = state.data.lock().map_err(|e| e.to_string())?;
        d.setup = setup;
        d.active_preset = active_preset;
    }
    state.save();
    Ok(())
}

// ── Catalog and editor data ─────────────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ItemDto {
    id: i64,
    product: String,
    slot: String,
    quality: String,
    /// For decals: the car the decal belongs to ("Octane" in "Octane: Flames").
    car: Option<String>,
    /// The item's game file exists in this install.
    present: bool,
}

#[tauri::command]
async fn catalog(app: AppHandle) -> Result<Vec<ItemDto>, String> {
    blocking(app, |_, st| {
        let c = st.catalog();
        Ok(c.items
            .iter()
            .filter(|i| !i.product.is_empty())
            .map(|i| ItemDto {
                id: i.id,
                product: i.product.clone(),
                slot: i.slot.clone(),
                quality: i.quality.clone(),
                car: (i.slot == "Decal")
                    .then(|| i.product.split_once(':').map(|(c, _)| c.trim().to_string()))
                    .flatten(),
                present: c.present.is_empty() || c.present.contains(&i.asset_package.to_lowercase()),
            })
            .collect())
    })
    .await
}

#[derive(Serialize)]
struct NamedHex {
    name: String,
    hex: String,
}

#[derive(Serialize)]
struct Finish {
    id: &'static str,
    label: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EditorData {
    paints: Vec<NamedHex>,
    finishes: Vec<Finish>,
    hud_presets: Vec<HudStudioConfig>,
    ball_looks: Vec<&'static str>,
    sky_looks: Vec<&'static str>,
}

#[tauri::command]
fn editor_data() -> EditorData {
    EditorData {
        paints: official_paints().into_iter().map(|p| NamedHex { name: p.name, hex: p.hex_srgb }).collect(),
        finishes: DecalPaintFinish::ALL.iter().map(|f| Finish { id: f.id(), label: f.label() }).collect(),
        hud_presets: HudStudioConfig::PRESETS.iter().map(|n| HudStudioConfig::preset(n)).collect(),
        ball_looks: BUILTIN_BALL_LOOKS.to_vec(),
        sky_looks: SKY_PRESETS.to_vec(),
    }
}

#[derive(Serialize)]
struct ColorPart {
    param: String,
    label: String,
    hex: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ColorParts {
    main_label: String,
    others: Vec<ColorPart>,
    supports_glow: bool,
}

/// Which parts of an item can take their own color.
#[tauri::command]
async fn color_parts(app: AppHandle, item_id: i64) -> Result<Option<ColorParts>, String> {
    blocking(app, move |_, st| {
        let Some(install) = st.install() else { return Ok(None) };
        Ok(setup::color_profile(&install, &st.catalog().items, item_id).map(|p| ColorParts {
            main_label: p.primary_label,
            others: p
                .secondary_channels
                .into_iter()
                .map(|c| {
                    let [r, g, b] = c.default_rgb;
                    ColorPart { param: c.param_name, label: c.label, hex: format!("#{r:02X}{g:02X}{b:02X}") }
                })
                .collect(),
            supports_glow: p.supports_glow,
        }))
    })
    .await
}

fn graphics_files(app: &AppHandle) -> Result<(PathBuf, PathBuf), String> {
    let documents = app.path().document_dir().map_err(|e| format!("Could not find your Documents folder: {e}"))?;
    Ok((graphics::ini_path(&documents), paths::root().join("graphics").join("TASystemSettings.original.ini")))
}

#[derive(Serialize)]
struct Graphics {
    presets: [graphics::Preset; 5],
    status: graphics::Status,
}

#[tauri::command]
async fn graphics_info(app: AppHandle) -> Result<Graphics, String> {
    blocking(app, |app, _| {
        let (ini, kept) = graphics_files(app)?;
        Ok(Graphics { presets: graphics::PRESETS, status: graphics::status(&ini, &kept) })
    })
    .await
}

/// `preset: None` puts the player's own file back.
#[tauri::command]
async fn graphics_set(app: AppHandle, preset: Option<String>, lock: bool) -> Result<String, String> {
    blocking(app, move |app, _| {
        // The game writes this file again when it closes, which would undo the change.
        if game::process_running("RocketLeague.exe") {
            return Err("Close Rocket League first".into());
        }
        let (ini, kept) = graphics_files(app)?;
        match preset {
            Some(id) => graphics::apply(&ini, &kept, &id, lock),
            None => graphics::restore(&ini, &kept),
        }
    })
    .await
}

#[tauri::command]
async fn import_image(app: AppHandle, path: String, sky: Option<bool>) -> Result<String, String> {
    blocking(app, move |_, _| {
        let bytes = std::fs::read(&path).map_err(|e| format!("Could not read the image: {e}"))?;
        if sky == Some(true) {
            assets::import_sky_bytes(&bytes)
        } else {
            assets::import_bytes(&bytes)
        }
    })
    .await
}

#[tauri::command]
async fn ball_look_image(app: AppHandle, name: String) -> Result<String, String> {
    blocking(app, move |_, st| {
        let cooked = st.install().map(|i| i.cooked);
        assets::store_image(&generate_builtin_ball_look_for_cooked(&name, cooked.as_deref()))
    })
    .await
}

/// Panels, trim and lights of a ready-made ball look, as the starting point for the colour pickers.
#[tauri::command]
fn ball_palette(name: String) -> [[u8; 3]; 3] {
    let (a, b, c) = ball_preset_palette(&name);
    [a, b, c].map(|x| x.map(|v| v.round().clamp(0.0, 255.0) as u8))
}

#[tauri::command]
async fn ball_color_image(app: AppHandle, colors: [[u8; 3]; 3]) -> Result<String, String> {
    blocking(app, move |_, st| {
        let install = need_install(st)?;
        let img = generate_ball_in_colours(&install.cooked, colors).ok_or("The ball was not found in the game files")?;
        assets::store_image(&img)
    })
    .await
}

/// The boost meter as the game will draw it, as PNG bytes. Fails without game files; the page then draws its own.
#[tauri::command]
async fn boost_preview(app: AppHandle, look: BoostLook, amount: f32) -> Result<tauri::ipc::Response, String> {
    blocking(app, move |_, st| {
        let install = need_install(st)?;
        let im = render_boost_meter_preview(&install.cooked, &look, amount / 100.0, 512).ok_or("The boost meter was not found in the game files")?;
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(im)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Ok(tauri::ipc::Response::new(png))
    })
    .await
}

#[tauri::command]
async fn decal_template(app: AppHandle, car: String) -> Result<String, String> {
    blocking(app, move |_, st| {
        let cooked = st.install().map(|i| i.cooked);
        assets::store_image(&generate_decal_template_for_car(&car, cooked.as_deref()))
    })
    .await
}

#[tauri::command]
async fn ball_template(app: AppHandle) -> Result<String, String> {
    blocking(app, move |_, st| {
        let cooked = st.install().map(|i| i.cooked);
        assets::store_image(&generate_ball_template(cooked.as_deref()))
    })
    .await
}

#[tauri::command]
async fn sky_look_image(app: AppHandle, name: String) -> Result<String, String> {
    blocking(app, move |_, _| assets::store_sky(&generate_procedural_sky(&name, 4096, 2048))).await
}

/// A picture inside the avatar border it will go into, drawn from the game's own border art.
#[tauri::command]
async fn border_preview(app: AppHandle, item_id: i64, image: String) -> Result<tauri::ipc::Response, String> {
    blocking(app, move |_, st| {
        let install = need_install(st)?;
        let cat = st.catalog();
        let item = cat.items.iter().find(|i| i.id == item_id).ok_or("That border is not in the catalog")?;
        let picture = setup::cover(assets::load(&image)?, 512, 512);
        let preview = compose_pfp_with_border_preview(&install.cooked, &item.asset_package, Some(&picture))
            .ok_or("The art of this border could not be read")?;
        Ok(tauri::ipc::Response::new(assets::encode_png(&preview)?))
    })
    .await
}

#[tauri::command]
async fn sound_banks(app: AppHandle) -> Result<Vec<Bank>, String> {
    blocking(app, |_, st| Ok(st.install().map(|i| sounds::banks(&i.cooked)).unwrap_or_default())).await
}

#[tauri::command]
async fn import_sound(app: AppHandle, path: String) -> Result<Imported, String> {
    blocking(app, move |_, _| sounds::import(std::path::Path::new(&path))).await
}

#[tauri::command]
async fn own_sound(app: AppHandle, id: String) -> Result<tauri::ipc::Response, String> {
    blocking(app, move |_, _| sounds::own_wav(&id).map(tauri::ipc::Response::new)).await
}

/// What the game plays right now for an item or a soundbank.
#[tauri::command]
async fn game_sound(app: AppHandle, item_id: Option<i64>, bank: Option<String>) -> Result<tauri::ipc::Response, String> {
    blocking(app, move |_, st| {
        let install = need_install(st)?;
        let package = match item_id {
            Some(id) => Some(st.catalog().items.iter().find(|i| i.id == id).ok_or("That item is not in the catalog")?.asset_package.clone()),
            None => None,
        };
        sounds::game_wav(&install.cooked, package.as_deref(), bank.as_deref()).map(tauri::ipc::Response::new)
    })
    .await
}

#[tauri::command]
async fn save_asset_as(app: AppHandle, id: String, dest: String) -> Result<(), String> {
    blocking(app, move |_, _| {
        let png = assets::read_png(&id)?;
        std::fs::write(&dest, png).map_err(|e| e.to_string())
    })
    .await
}

/// The car body mesh for the 3D decal preview, as one binary blob:
/// u32 vertex count, u32 index count, then positions (f32 x3), normals (f32 x3), uvs (f32 x2), indices (u32),
/// then the material sections (see below). Positions are in Unreal units: +X forward, +Y right, +Z up.
#[tauri::command]
async fn car_mesh(app: AppHandle, car: String) -> Result<tauri::ipc::Response, String> {
    blocking(app, move |_, st| {
        let install = need_install(st)?;
        let cat = st.catalog();
        let pkg = cat
            .items
            .iter()
            .find(|i| i.slot == "Body" && i.product.eq_ignore_ascii_case(&car) && !i.asset_package.is_empty())
            .map(|i| i.asset_package.clone())
            .unwrap_or(car.clone());
        let mesh = load_car_body_mesh(&install.cooked, &pkg)
            .or_else(|_| load_car_body_mesh(&install.cooked, &car))
            .map_err(|e| format!("No 3D model for {car}: {e}"))?;
        let n = mesh.positions.len();
        let mut out = Vec::with_capacity(8 + n * 32 + mesh.indices.len() * 4);
        out.extend((n as u32).to_le_bytes());
        out.extend((mesh.indices.len() as u32).to_le_bytes());
        for p in &mesh.positions {
            p.iter().for_each(|v| out.extend(v.to_le_bytes()));
        }
        for i in 0..n {
            let nrm = mesh.normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
            nrm.iter().for_each(|v| out.extend(v.to_le_bytes()));
        }
        for i in 0..n {
            let uv = mesh.uvs.get(i).copied().unwrap_or([0.0, 0.0]);
            uv.iter().for_each(|v| out.extend(v.to_le_bytes()));
        }
        for i in &mesh.indices {
            out.extend(i.to_le_bytes());
        }
        // Sections: u32 count, then per section u32 start, u32 count, u32 role (1 = paintable skin).
        out.extend((mesh.sections.len() as u32).to_le_bytes());
        for s in &mesh.sections {
            out.extend(s.index_start.to_le_bytes());
            out.extend(s.index_count.to_le_bytes());
            out.extend(u32::from(s.role != "chassis").to_le_bytes());
        }
        Ok(tauri::ipc::Response::new(out))
    })
    .await
}

// ── Stadium colours ─────────────────────────────────────────────────────────

#[tauri::command]
async fn stadium_inspect(app: AppHandle) -> Result<Vec<StadiumArenaStatus>, String> {
    blocking(app, |_, st| {
        let install = need_install(st)?;
        Ok(inspect_stadium_arenas(&install.cooked))
    })
    .await
}

// ── Play and restore ────────────────────────────────────────────────────────

/// Notes how a button press ended, so a "nothing happened" can be traced afterwards.
fn logged<T>(what: &str, result: Result<T, String>) -> Result<T, String> {
    match &result {
        Ok(_) => paths::log(&format!("{what}: done")),
        Err(e) => paths::log(&format!("{what}: {e}")),
    }
    result
}

#[derive(Clone, Serialize)]
struct Progress {
    done: usize,
    total: usize,
    label: String,
}

#[tauri::command]
async fn play_online(app: AppHandle) -> Result<PlayOutcome, String> {
    let result = blocking(app, |app, st| {
        let install = need_install(st)?;
        let opts = OnlineOptions { keep_changes: st.settings().keep_swaps_online };
        let setup = st.setup();
        let cat = st.catalog();
        locked(st, || {
            st.set_after_game(None);
            let mut j = Journal::load();
            let out = launch::play_online(&install, &mut j, &cat.items, &setup, &opts, |done, total, label| {
                let _ = app.emit("apply-progress", Progress { done, total, label: label.to_string() });
            })?;
            st.watch_if_wanted(&out, &install);
            Ok(out)
        })
    })
    .await;
    logged("play_online", result)
}

#[tauri::command]
async fn play_offline(app: AppHandle) -> Result<PlayOutcome, String> {
    let result = blocking(app, |app, st| {
        let install = need_install(st)?;
        let settings = st.settings();
        let setup = st.setup();
        let cat = st.catalog();
        locked(st, || {
            st.set_after_game(None);
            let mut j = Journal::load();
            let opts = OfflineOptions {
                start_bakkesmod: settings.start_bakkes_offline,
                bakkes_exe: settings.bakkes_exe.as_deref(),
            };
            let out = launch::play_offline(&install, &mut j, &cat.items, &setup, &opts, |done, total, label| {
                let _ = app.emit("apply-progress", Progress { done, total, label: label.to_string() });
            })?;
            st.watch_if_wanted(&out, &install);
            Ok(out)
        })
    })
    .await;
    logged("play_offline", result)
}

#[tauri::command]
async fn restore_originals(app: AppHandle) -> Result<PlayOutcome, String> {
    let result = blocking(app, |_, st| {
        let install = need_install(st)?;
        locked(st, || {
            st.set_after_game(None);
            launch::restore_originals(&install, &mut Journal::load())
        })
    })
    .await;
    logged("restore_originals", result)
}

#[tauri::command]
async fn close_epic(app: AppHandle) -> Result<(), String> {
    logged("close_epic", blocking(app, |_, _| launch::close_epic()).await)
}

/// Waits for the game to close when asked to, then restores. Looks once a second while waiting,
/// so the originals are back within about a second of the game closing.
fn watch_game(app: AppHandle) {
    loop {
        let armed = app.state::<AppState>().data.lock().ok().and_then(|d| d.after_game).is_some();
        std::thread::sleep(std::time::Duration::from_millis(if armed { 1000 } else { 5000 }));
        let st = app.state::<AppState>();
        let Some(mut watch) = st.data.lock().ok().and_then(|d| d.after_game) else { continue };
        let Some(install) = st.install().filter(|_| st.settings().restore_after_game) else {
            st.set_after_game(None);
            continue;
        };
        if !watch.look(game::process_running("RocketLeague.exe")) {
            st.set_after_game(Some(watch));
            continue;
        }
        // Busy with another change: look again in a moment.
        let Ok(_guard) = st.game_lock.try_lock() else { continue };
        st.set_after_game(None);
        let result = logged("restore after the game closed", launch::restore_originals(&install, &mut Journal::load()));
        let (ok, message) = match result {
            Ok(out) => (out.restore.as_ref().map_or(true, |r| r.is_clean()), out.message),
            Err(e) => (false, e),
        };
        let _ = app.emit("auto-restored", AutoRestored { ok, message });
    }
}

#[derive(Clone, Serialize)]
struct AutoRestored {
    ok: bool,
    message: String,
}

// ── Workshop maps ───────────────────────────────────────────────────────────

#[tauri::command]
async fn workshop_online(app: AppHandle, force: bool) -> Result<WorkshopCatalog, String> {
    blocking(app, move |_, _| fetch_all_online_workshop_maps(force)).await
}

#[tauri::command]
async fn workshop_cached(app: AppHandle) -> Result<WorkshopCatalog, String> {
    blocking(app, |_, _| Ok(cached_online_workshop_maps())).await
}

#[tauri::command]
async fn workshop_library(app: AppHandle) -> Result<Vec<WorkshopMapEntry>, String> {
    blocking(app, |_, _| Ok(list_library_maps())).await
}

#[derive(Clone, Serialize)]
struct DownloadProgress {
    name: String,
    done: u64,
    total: Option<u64>,
    message: String,
}

#[tauri::command]
async fn workshop_download(app: AppHandle, item: OnlineWorkshopItem) -> Result<WorkshopMapEntry, String> {
    blocking(app, move |app, _| {
        let name = item.name.clone();
        download_online_workshop_map_with_progress(&item, |done, total, msg| {
            let _ = app.emit(
                "workshop-progress",
                DownloadProgress { name: name.clone(), done, total, message: msg.to_string() },
            );
        })
    })
    .await
}

#[tauri::command]
async fn workshop_import(app: AppHandle, path: String) -> Result<WorkshopMapEntry, String> {
    blocking(app, move |_, _| import_workshop_file_or_zip(std::path::Path::new(&path), None, None)).await
}

#[tauri::command]
async fn workshop_delete(app: AppHandle, id: String) -> Result<(), String> {
    blocking(app, move |_, st| {
        let e = find_library_map_by_id_or_slug(&id).ok_or("That map is no longer in your library")?;
        delete_library_map(&e)?;
        let mut d = st.data.lock().map_err(|e| e.to_string())?;
        if d.setup.map.as_ref().map_or(false, |m| m.library_id == id) {
            d.setup.map = None;
        }
        drop(d);
        st.save();
        Ok(())
    })
    .await
}

// ── BakkesMod ───────────────────────────────────────────────────────────────

fn bakkes_root() -> Result<PathBuf, String> {
    bakkes::data_root()
        .filter(|r| r.is_dir())
        .ok_or_else(|| "BakkesMod is not installed. Get it from bakkesmod.com, start it once, then come back.".into())
}

#[tauri::command]
async fn plugins_installed(app: AppHandle) -> Result<Vec<bakkes::InstalledPlugin>, String> {
    blocking(app, |_, _| Ok(bakkes::data_root().map(|r| bakkes::list_installed_in(&r)).unwrap_or_default())).await
}

#[tauri::command]
async fn plugin_set_enabled(app: AppHandle, name: String, on: bool) -> Result<(), String> {
    blocking(app, move |_, st| locked(st, || bakkes::set_enabled_in(&bakkes_root()?, &name, on))).await
}

#[tauri::command]
async fn plugin_uninstall(app: AppHandle, name: String) -> Result<(), String> {
    blocking(app, move |_, st| locked(st, || bakkes::uninstall_in(&bakkes_root()?, &name))).await
}

#[tauri::command]
async fn plugins_online(app: AppHandle, force: bool) -> Result<Vec<bakkes::OnlinePlugin>, String> {
    blocking(app, move |_, _| bakkes::fetch_catalog(force)).await
}

#[derive(Serialize)]
struct CachedPlugins {
    plugins: Vec<bakkes::OnlinePlugin>,
    stale: bool,
}

#[tauri::command]
async fn plugins_cached(app: AppHandle) -> Result<Option<CachedPlugins>, String> {
    blocking(app, |_, _| Ok(bakkes::cached_catalog().map(|(plugins, stale)| CachedPlugins { plugins, stale }))).await
}

#[tauri::command]
async fn plugin_install(app: AppHandle, id: String) -> Result<Vec<String>, String> {
    blocking(app, move |_, st| locked(st, || bakkes::install_online_in(&bakkes_root()?, &id))).await
}

#[tauri::command]
async fn plugin_install_zip(app: AppHandle, path: String) -> Result<Vec<String>, String> {
    blocking(app, move |_, st| {
        locked(st, || bakkes::install_zip_file_in(&bakkes_root()?, std::path::Path::new(&path)))
    })
    .await
}

// ── AlphaConsole ────────────────────────────────────────────────────────────

fn ac_root() -> Result<PathBuf, String> {
    alphaconsole::decal_root().ok_or_else(|| "BakkesMod's data folder was not found".to_string())
}

#[tauri::command]
async fn ac_list(app: AppHandle) -> Result<Vec<alphaconsole::AcPack>, String> {
    blocking(app, |_, _| Ok(alphaconsole::list_in(&ac_root()?, &paths::parked_ac_dir()))).await
}

#[tauri::command]
async fn ac_import(app: AppHandle, path: String) -> Result<String, String> {
    blocking(app, move |_, st| {
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        let stem = std::path::Path::new(&path).file_stem().unwrap_or_default().to_string_lossy().to_string();
        locked(st, || alphaconsole::import_zip_in(&ac_root()?, &bytes, &stem))
    })
    .await
}

#[tauri::command]
async fn ac_set_enabled(app: AppHandle, name: String, on: bool) -> Result<(), String> {
    blocking(app, move |_, st| {
        locked(st, || alphaconsole::set_enabled_in(&ac_root()?, &paths::parked_ac_dir(), &name, on))
    })
    .await
}

#[tauri::command]
async fn ac_delete(app: AppHandle, name: String) -> Result<(), String> {
    blocking(app, move |_, st| locked(st, || alphaconsole::delete_in(&ac_root()?, &paths::parked_ac_dir(), &name)))
        .await
}

/// Saves one of the setup's custom decals as an AlphaConsole pack for its car.
#[tauri::command]
async fn ac_export_decal(app: AppHandle, decal_id: i64, pack_name: String) -> Result<String, String> {
    blocking(app, move |_, st| {
        let setup = st.setup();
        let op = setup.decals.iter().find(|d| d.decal_id == decal_id).ok_or("That decal is not in your setup")?;
        let cat = st.catalog();
        let decal = cat.items.iter().find(|i| i.id == decal_id).ok_or("Unknown decal")?;
        let car = decal.product.split_once(':').map(|(c, _)| c.trim().to_string()).ok_or("This decal has no car")?;
        let body = cat
            .items
            .iter()
            .find(|i| i.slot == "Body" && i.product.eq_ignore_ascii_case(&car))
            .ok_or_else(|| format!("{car} was not found in the catalog"))?;
        let png = assets::read_png(&op.image)?;
        locked(st, || alphaconsole::export_decal_in(&ac_root()?, &pack_name, &car, body.id, &png))
    })
    .await
}

// ── AlphaConsole custom car & boost meter imports ───────────────────────────

#[tauri::command]
async fn ac_import_inspect(app: AppHandle, path: String) -> Result<underglow_core::ac_imports::AcImportPreview, String> {
    blocking(app, move |_, _| underglow_core::ac_imports::inspect_source(std::path::Path::new(&path))).await
}

#[tauri::command]
async fn ac_cars_list(app: AppHandle) -> Result<Vec<underglow_core::ac_imports::ImportedCarPack>, String> {
    blocking(app, |_, _| Ok(underglow_core::ac_imports::list_cars())).await
}

#[tauri::command]
async fn ac_car_import(app: AppHandle, path: String) -> Result<underglow_core::ac_imports::ImportedCarPack, String> {
    blocking(app, move |_, st| locked(st, || underglow_core::ac_imports::import_car(std::path::Path::new(&path)))).await
}

#[tauri::command]
async fn ac_car_delete(app: AppHandle, id: String) -> Result<(), String> {
    blocking(app, move |_, st| {
        underglow_core::ac_imports::delete_car(&id)?;
        let mut d = st.data.lock().map_err(|e| e.to_string())?;
        d.setup.custom_cars.retain(|c| c.pack_id != id);
        drop(d);
        st.save();
        Ok(())
    })
    .await
}

#[tauri::command]
async fn ac_boosts_list(app: AppHandle) -> Result<Vec<underglow_core::ac_imports::ImportedBoostPack>, String> {
    blocking(app, |_, _| Ok(underglow_core::ac_imports::list_boosts())).await
}

#[tauri::command]
async fn ac_boost_import(app: AppHandle, path: String) -> Result<underglow_core::ac_imports::ImportedBoostPack, String> {
    blocking(app, move |_, st| locked(st, || underglow_core::ac_imports::import_boost(std::path::Path::new(&path)))).await
}

#[tauri::command]
async fn ac_boost_delete(app: AppHandle, id: String) -> Result<(), String> {
    blocking(app, move |_, st| {
        underglow_core::ac_imports::delete_boost(&id)?;
        let mut d = st.data.lock().map_err(|e| e.to_string())?;
        if d.setup.custom_boost.as_ref().map_or(false, |b| b.pack_id == id) {
            d.setup.custom_boost = None;
        }
        drop(d);
        st.save();
        Ok(())
    })
    .await
}

#[tauri::command]
async fn ac_boost_preview(
    app: AppHandle,
    id: String,
    variant_index: usize,
    amount: f32,
) -> Result<tauri::ipc::Response, String> {
    let png = blocking(app, move |_, _| {
        underglow_core::ac_imports::render_boost_variant_preview(&id, variant_index, amount / 100.0, 256)
    })
    .await?;
    Ok(tauri::ipc::Response::new(png))
}

// ── Presets ─────────────────────────────────────────────────────────────────

#[tauri::command]
fn boost_presets_list(state: tauri::State<'_, AppState>) -> Result<Vec<HudStudioConfig>, String> {
    let data = state.data.lock().map_err(|e| e.to_string())?;
    Ok(data.boost_presets.clone())
}

fn edit_boost_presets(
    state: &AppState,
    edit: impl FnOnce(&mut Vec<HudStudioConfig>) -> Result<(), String>,
) -> Result<Vec<HudStudioConfig>, String> {
    let mut data = state.data.lock().map_err(|e| e.to_string())?;
    let mut next = data.clone();
    edit(&mut next.boost_presets)?;
    util::write_json(&paths::state_file(), &next)?;
    let saved = next.boost_presets.clone();
    *data = next;
    Ok(saved)
}

#[tauri::command]
fn boost_preset_save(state: tauri::State<'_, AppState>, preset: HudStudioConfig) -> Result<Vec<HudStudioConfig>, String> {
    edit_boost_presets(&state, |saved| presets::add_boost_preset(saved, preset))
}

#[tauri::command]
fn boost_preset_delete(state: tauri::State<'_, AppState>, name: String) -> Result<Vec<HudStudioConfig>, String> {
    edit_boost_presets(&state, |saved| {
        saved.retain(|p| p.preset_name != name);
        Ok(())
    })
}

#[tauri::command]
async fn presets_list(app: AppHandle) -> Result<Vec<presets::PresetSummary>, String> {
    blocking(app, |_, _| Ok(presets::list().iter().map(|p| p.summary()).collect())).await
}

#[tauri::command]
async fn preset_save(app: AppHandle, name: String, existing_id: Option<String>) -> Result<presets::PresetSummary, String> {
    blocking(app, move |_, st| {
        let p = presets::save(&name, &st.setup(), existing_id.as_deref())?;
        {
            let mut d = st.data.lock().map_err(|e| e.to_string())?;
            d.active_preset = Some(p.id.clone());
            d.setup.name = p.name.clone();
        }
        st.save();
        Ok(p.summary())
    })
    .await
}

/// Makes a preset the active setup. Game files change on the next Play Offline.
#[tauri::command]
async fn preset_use(app: AppHandle, id: String) -> Result<Setup, String> {
    blocking(app, move |_, st| {
        let p = presets::load(&id)?;
        {
            let mut d = st.data.lock().map_err(|e| e.to_string())?;
            d.setup = p.setup.clone();
            d.active_preset = Some(p.id);
        }
        st.save();
        Ok(p.setup)
    })
    .await
}

#[tauri::command]
async fn preset_delete(app: AppHandle, id: String) -> Result<(), String> {
    blocking(app, move |_, st| {
        presets::delete(&id)?;
        let mut d = st.data.lock().map_err(|e| e.to_string())?;
        if d.active_preset.as_deref() == Some(&id) {
            d.active_preset = None;
        }
        drop(d);
        st.save();
        Ok(())
    })
    .await
}

#[derive(Serialize)]
struct ShareCode {
    code: String,
    omits: Vec<&'static str>,
}

#[tauri::command]
async fn preset_code(app: AppHandle, id: Option<String>) -> Result<ShareCode, String> {
    blocking(app, move |_, st| {
        let setup = match id {
            Some(id) => presets::load(&id)?.setup,
            None => st.setup(),
        };
        Ok(ShareCode { code: presets::to_code(&setup)?, omits: presets::code_omits(&setup) })
    })
    .await
}

/// Reads a share code and saves it as a new preset.
#[tauri::command]
async fn preset_from_code(app: AppHandle, code: String, name: String) -> Result<presets::PresetSummary, String> {
    blocking(app, move |_, _| {
        let setup = presets::from_code(&code)?;
        let name = if name.trim().is_empty() {
            if setup.name.trim().is_empty() { "Shared preset".to_string() } else { setup.name.clone() }
        } else {
            name
        };
        Ok(presets::save(&name, &setup, None)?.summary())
    })
    .await
}

#[tauri::command]
async fn preset_export(app: AppHandle, id: String, dest: String) -> Result<(), String> {
    blocking(app, move |_, _| presets::export_file(&presets::load(&id)?, std::path::Path::new(&dest))).await
}

#[tauri::command]
async fn preset_import(app: AppHandle, path: String) -> Result<presets::PresetSummary, String> {
    blocking(app, move |_, _| Ok(presets::import_file(std::path::Path::new(&path))?.summary())).await
}

// ── Startup ─────────────────────────────────────────────────────────────────

fn load_state() -> Persisted {
    let mut d: Persisted = util::read_json(&paths::state_file()).unwrap_or_default();
    let valid = d.install.as_ref().map_or(false, |i| i.cooked.is_dir());
    if !valid {
        d.install = game::discover().into_iter().next();
    }
    d
}

pub fn run() {
    paths::wire_engine();
    let persisted = load_state();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updates::Pending::default())
        .manage(AppState {
            data: Mutex::new(persisted),
            catalog: RwLock::new(None),
            icons: IconCacheManager::new(),
            game_lock: Mutex::new(()),
        })
        .manage(match_stats::Hub::load())
        .register_asynchronous_uri_scheme_protocol("ug", protocol::handle)
        .setup(|app| {
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let st = handle.state::<AppState>();
                st.save();
                if let Some(i) = st.install() {
                    st.icons.index_cooked_dir(&i.cooked);
                }
                let _ = st.catalog();
            });
            let handle = app.handle().clone();
            std::thread::spawn(move || watch_game(handle));
            let handle = app.handle().clone();
            std::thread::spawn(move || hung_game::watch(handle));
            updates::front_after_update(app.handle());
            let handle = app.handle().clone();
            std::thread::spawn(move || match_stats::watch(handle));
            let handle = app.handle().clone();
            std::thread::spawn(move || match_stats::watch_peaks(handle));
            let handle = app.handle().clone();
            std::thread::spawn(move || pad::watch(handle));
            let handle = app.handle().clone();
            std::thread::spawn(move || match_stats::watch_focus(handle));
            let handle = app.handle().clone();
            std::thread::spawn(move || discord_status::watch(handle));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            game_running,
            close_game,
            find_installs,
            set_install,
            save_settings,
            save_setup,
            catalog,
            editor_data,
            color_parts,
            graphics_info,
            graphics_set,
            import_image,
            ball_look_image,
            decal_template,
            boost_preview,
            ball_palette,
            ball_color_image,
            ball_template,
            sky_look_image,
            stadium_inspect,
            border_preview,
            sound_banks,
            import_sound,
            own_sound,
            game_sound,
            save_asset_as,
            car_mesh,
            play_online,
            play_offline,
            restore_originals,
            close_epic,
            workshop_online,
            workshop_cached,
            workshop_library,
            workshop_download,
            workshop_import,
            workshop_delete,
            plugins_installed,
            plugin_set_enabled,
            plugin_uninstall,
            plugins_online,
            plugins_cached,
            plugin_install,
            plugin_install_zip,
            ac_list,
            ac_import,
            ac_set_enabled,
            ac_delete,
            ac_export_decal,
            // ── AlphaConsole custom car & boost meter imports ──
            ac_import_inspect,
            ac_cars_list,
            ac_car_import,
            ac_car_delete,
            ac_boosts_list,
            ac_boost_import,
            ac_boost_delete,
            ac_boost_preview,
            boost_presets_list,
            boost_preset_save,
            boost_preset_delete,
            presets_list,
            preset_save,
            preset_use,
            preset_delete,
            preset_code,
            preset_from_code,
            preset_export,
            preset_import,
            match_stats::stats_info,
            match_stats::stats_snapshot,
            match_stats::stats_new_session,
            match_stats::stats_clear_history,
            match_stats::stats_enable_feed,
            match_stats::stats_test_sound,
            updates::update_check,
            updates::update_install,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Underglow");
}
