//! A setup is everything the player wants changed: item swaps, custom decals, ball, boost meter,
//! own pictures (banners, borders, flags, loading screens, arena skies), a Workshop map,
//! BakkesMod plugins and AlphaConsole packs. The active setup is the source of truth;
//! the game folder is only a copy of it, which lets "Play Online" restore the originals and
//! "Play Offline" put the whole setup back in one step.

use crate::assets;
use crate::game::Install;
use crate::journal::{AppliedSteps, Journal, RestoreReport, StepRecord};
use std::collections::{HashMap, HashSet};
use crate::sounds::{self, SoundChange, SoundOp, SoundTarget};
use image::{imageops::FilterType, DynamicImage, RgbaImage};
use rl_swapper::custom_studio::{
    inject_alphaconsole_decal_with_options, inject_custom_banner, inject_custom_pfp, AlphaConsoleBallPack,
    AlphaConsoleDecalPack,
};
use rl_swapper::map_editor::{apply_arena_look_everywhere, arena_look_targets, list_arena_looks};
use rl_swapper::mesh_3d::DecalPaintFinish;
use rl_swapper::studio_builders::{
    build_custom_hud, inject_custom_antenna_flag, inject_custom_ball_all_modes, inject_custom_loading_screen,
    inject_custom_splash_bmp, inject_sky_everywhere, hide_demolition_effect, put_arena_into_maps,
    HudStudioConfig, RL_FLAG_ASPECT,
};
use rl_swapper::upk_engine::{
    inspect_item_color_profile_opt, official_paints, swap_item_packages_with_paint_options, CatalogItem,
    ItemColorProfile, MultiTonePaintOptions, PaintChannelOverride, PaintColorSpec,
};
use rl_swapper::workshop::{find_library_map_by_id_or_slug, load_workshop_map_into_underpass};
use serde::{Deserialize, Serialize};

pub const SETUP_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwapOp {
    /// The item you own and have equipped. Its files get replaced.
    pub owned_id: i64,
    /// The item you want to see instead.
    pub shown_id: i64,
    /// Official paint name ("Titanium White") or a hex color ("#FF2E4C").
    #[serde(default)]
    pub paint: Option<String>,
    /// Stops the paint on your owned item from tinting the shown item.
    #[serde(default)]
    pub strip_owned_paint: bool,
    /// A second color for one of the item's other color parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<SecondPaint>,
    /// Glow strength for painted parts that shine. 1.0 is the game's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecondPaint {
    /// The color part's name inside the item file, as reported by `color_profile`.
    pub param: String,
    pub label: String,
    /// Official paint name or hex color, like `SwapOp::paint`.
    pub paint: String,
}

impl SwapOp {
    pub fn paint_options(&self) -> MultiTonePaintOptions {
        MultiTonePaintOptions {
            primary: self.paint.as_deref().map(paint_spec),
            secondary: self.second.as_ref().map(|s| PaintChannelOverride {
                param_name: s.param.clone(),
                label: s.label.clone(),
                color: paint_spec(&s.paint),
            }),
            glow_scale: self.glow.filter(|g| g.is_finite()).unwrap_or(1.0).clamp(0.2, 3.0),
        }
    }
}

/// The color parts an item really has, read from its file. `None` when the file cannot be read.
pub fn color_profile(install: &Install, catalog: &[CatalogItem], item_id: i64) -> Option<ItemColorProfile> {
    let item = find(catalog, item_id).ok()?;
    inspect_item_color_profile_opt(&install.cooked, &item.asset_package)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecalOp {
    /// The decal you own for this car. Its texture is replaced.
    pub decal_id: i64,
    /// Asset id of the decal image (see `assets`).
    pub image: String,
    #[serde(default)]
    pub finish: Option<String>,
    #[serde(default)]
    pub cover_glass: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BallOp {
    pub image: String,
    /// Also apply to Heatseeker, Rumble and other mode balls.
    #[serde(default)]
    pub all_modes: bool,
    /// Panels, trim and lights, when the ball was made with the colour pickers (kept so they can be edited).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<[[u8; 3]; 3]>,
}

/// Your own picture on an item you own: a player banner, an avatar border or an antenna flag.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PictureOp {
    /// The item you have equipped. Its picture is replaced.
    pub item_id: i64,
    pub image: String,
}

/// A sky is for every map. Setups from before 0.2.17 may still name single arenas here.
pub const ALL_ARENAS: &str = "*";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkyOp {
    /// `ALL_ARENAS`. Older setups may hold an arena file name, which now also means every map.
    pub arena: String,
    /// A 360 degree picture, twice as wide as it is tall.
    pub image: String,
    #[serde(default = "full")]
    pub brightness: f32,
    #[serde(default)]
    pub hide_clouds: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadingOp {
    pub image: String,
    /// Also replace the picture shown for each arena while it loads.
    #[serde(default)]
    pub map_screens: bool,
    /// Also replace the window shown while the game starts.
    #[serde(default)]
    pub startup: bool,
}

fn full() -> f32 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapOp {
    pub library_id: String,
    pub name: String,
}

/// A map picked on the Maps page. As `arena_look`: its surroundings (stadium and scenery, with its own arena unless
/// `cage` says otherwise) on every standard-size map; `file` is its main file. As `cage`: the arena you play in (pitch,
/// walls, goals); `file` is that map's main file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArenaLookOp {
    /// Arena file name, e.g. `CS_P.upk`.
    pub file: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    #[serde(default = "version")]
    pub version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub swaps: Vec<SwapOp>,
    #[serde(default)]
    pub decals: Vec<DecalOp>,
    #[serde(default)]
    pub ball: Option<BallOp>,
    #[serde(default)]
    pub hud: Option<HudStudioConfig>,
    #[serde(default)]
    pub pictures: Vec<PictureOp>,
    #[serde(default)]
    pub skies: Vec<SkyOp>,
    #[serde(default)]
    pub loading: Option<LoadingOp>,
    #[serde(default)]
    pub sounds: Vec<SoundOp>,
    #[serde(default)]
    pub map: Option<MapOp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arena_look: Option<ArenaLookOp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cage: Option<ArenaLookOp>,
    /// BakkesMod plugins to keep enabled. `None` leaves plugins as they are.
    #[serde(default)]
    pub plugins: Option<Vec<String>>,
    /// AlphaConsole packs to keep enabled. `None` leaves packs as they are.
    #[serde(default)]
    pub ac_packs: Option<Vec<String>>,
    /// No fire and smoke where a car is demolished.
    #[serde(default)]
    pub hide_demolitions: bool,
}

fn version() -> u32 {
    SETUP_VERSION
}

impl PartialEq for Setup {
    fn eq(&self, other: &Self) -> bool {
        serde_json::to_value(self).ok() == serde_json::to_value(other).ok()
    }
}

impl Setup {
    /// The setup without the parts that change map or mode packages. When joining a match the game
    /// checks those packages against the server and refuses the match on any difference, so online
    /// play always puts them back. Item looks (swaps, decals, ball, meter, pictures, sounds) stay.
    pub fn online_safe(&self) -> Setup {
        let mut s = self.clone();
        s.skies.clear();
        s.cage = None;
        s.arena_look = None;
        s.map = None;
        s.hide_demolitions = false;
        s
    }

    /// True when the setup changes map or mode packages, which online play has to put back.
    pub fn changes_maps(&self) -> bool {
        !self.skies.is_empty()
            || self.cage.is_some()
            || self.arena_look.is_some()
            || self.map.is_some()
            || self.hide_demolitions
    }

    /// Adds a swap, replacing any earlier one on the same owned item.
    pub fn put_swap(&mut self, op: SwapOp) {
        self.swaps.retain(|s| s.owned_id != op.owned_id);
        self.swaps.push(op);
    }
    pub fn remove_swap(&mut self, owned_id: i64) {
        self.swaps.retain(|s| s.owned_id != owned_id);
    }
    pub fn put_decal(&mut self, op: DecalOp) {
        self.decals.retain(|d| d.decal_id != op.decal_id);
        self.decals.push(op);
    }
    pub fn remove_decal(&mut self, decal_id: i64) {
        self.decals.retain(|d| d.decal_id != decal_id);
    }
    /// Game-file changes only (plugins and packs live outside the game folder).
    pub fn game_change_count(&self) -> usize {
        self.swaps.len()
            + self.decals.len()
            + usize::from(self.ball.is_some())
            + usize::from(self.hud.is_some())
            + usize::from(self.map.is_some())
            + usize::from(self.arena_look.is_some())
            + usize::from(self.cage.is_some())
            + self.pictures.len()
            + usize::from(self.sky().is_some())
            + usize::from(self.loading.is_some())
            + self.sounds.len()
            + usize::from(self.hide_demolitions)
    }
    /// The sky that goes over every map: the one for all arenas, else the first of an older setup's single ones.
    pub fn sky(&self) -> Option<&SkyOp> {
        self.skies.iter().find(|s| s.arena == ALL_ARENAS).or_else(|| self.skies.first())
    }
    /// Every imported sound reference, like `images_mut`.
    pub fn sounds_mut(&mut self) -> impl Iterator<Item = &mut String> {
        self.sounds.iter_mut().filter_map(|s| match &mut s.change {
            SoundChange::File { sound, .. } => Some(sound),
            _ => None,
        })
    }
    /// Every imported sound this setup needs.
    pub fn sound_ids(&self) -> Vec<String> {
        let mut v: Vec<String> = self.clone().sounds_mut().map(|s| s.clone()).collect();
        v.sort();
        v.dedup();
        v
    }
    /// Every image reference, so imports can point them at the stored copies.
    pub fn images_mut(&mut self) -> impl Iterator<Item = &mut String> {
        self.decals
            .iter_mut()
            .map(|d| &mut d.image)
            .chain(self.ball.iter_mut().map(|b| &mut b.image))
            .chain(self.pictures.iter_mut().map(|p| &mut p.image))
            .chain(self.skies.iter_mut().map(|s| &mut s.image))
            .chain(self.loading.iter_mut().map(|l| &mut l.image))
    }
    /// Every image this setup needs.
    pub fn asset_ids(&self) -> Vec<String> {
        let mut v: Vec<String> = self.clone().images_mut().map(|s| s.clone()).collect();
        v.sort();
        v.dedup();
        v
    }
}

pub fn paint_spec(paint: &str) -> PaintColorSpec {
    let p = paint.trim();
    if let Some(official) = official_paints().into_iter().find(|s| s.name.eq_ignore_ascii_case(p)) {
        return official;
    }
    PaintColorSpec::from_custom_hex(p)
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpResult {
    pub label: String,
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyReport {
    pub results: Vec<OpResult>,
    /// Parts of the setup already in the game as they are, so not written again.
    pub kept: usize,
}

impl ApplyReport {
    pub fn failed(&self) -> usize {
        self.results.iter().filter(|r| !r.ok).count()
    }
}

fn find(catalog: &[CatalogItem], id: i64) -> Result<&CatalogItem, String> {
    catalog
        .iter()
        .find(|c| c.id == id)
        .ok_or_else(|| format!("Item {id} is not in the catalog"))
}

/// One game-file change, recorded in the journal whatever the outcome.
pub fn run_op<F>(install: &Install, journal: &mut Journal, label: &str, f: F) -> OpResult
where
    F: FnOnce() -> Result<String, String>,
{
    let snap = Journal::snapshot(install);
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err("The engine stopped on an unexpected file layout".into()));
    journal.record(install, &snap, label);
    let _ = journal.save();
    crate::paths::log(&format!("{label}: {res:?}"));
    match res {
        Ok(m) => OpResult { label: label.into(), ok: true, message: m },
        Err(e) => OpResult { label: label.into(), ok: false, message: e },
    }
}

pub fn apply_swap(install: &Install, journal: &mut Journal, catalog: &[CatalogItem], op: &SwapOp) -> OpResult {
    let (owned, shown) = match (find(catalog, op.owned_id), find(catalog, op.shown_id)) {
        (Ok(o), Ok(s)) => (o.clone(), s.clone()),
        (Err(e), _) | (_, Err(e)) => return OpResult { label: "Item swap".into(), ok: false, message: e },
    };
    let label = if owned.id == shown.id {
        format!("Painted {}", shown.product)
    } else {
        format!("{} as {}", shown.product, owned.product)
    };
    // This entry point keeps a chosen color even when the owned item's paint is being ignored.
    let paint = op.paint_options();
    run_op(install, journal, &label, || {
        swap_item_packages_with_paint_options(&install.cooked, &shown, &owned, &paint, op.strip_owned_paint)
    })
}

pub fn apply_decal(install: &Install, journal: &mut Journal, catalog: &[CatalogItem], op: &DecalOp) -> OpResult {
    let target = match find(catalog, op.decal_id) {
        Ok(t) => t.clone(),
        Err(e) => return OpResult { label: "Custom decal".into(), ok: false, message: e },
    };
    let label = format!("Custom decal on {}", target.product);
    run_op(install, journal, &label, || {
        let img = assets::load(&op.image)?;
        let pack = AlphaConsoleDecalPack {
            name: "Underglow decal".into(),
            body_id: None,
            skin_id: None,
            diffuse_base_img: None,
            skin_img: Some(img),
            mask_img: None,
            chassis_diffuse_img: None,
            source_label: "Underglow".into(),
        };
        let finish = op.finish.as_deref().map(DecalPaintFinish::from_id);
        inject_alphaconsole_decal_with_options(
            &install.cooked,
            &target.asset_package,
            Some(&target.asset_path),
            &pack,
            None,
            finish,
            op.cover_glass,
        )
    })
}

pub fn apply_ball(install: &Install, journal: &mut Journal, op: &BallOp) -> OpResult {
    run_op(install, journal, "Custom ball", || {
        let img = assets::load(&op.image)?;
        let pack = AlphaConsoleBallPack {
            name: "Underglow ball".into(),
            group: String::new(),
            diffuse_img: img,
            normal_img: None,
            mask_img: None,
            source_label: "Underglow".into(),
        };
        inject_custom_ball_all_modes(&install.cooked, &pack, op.all_modes).map(|(m, _)| m)
    })
}

pub fn apply_hud(install: &Install, journal: &mut Journal, cfg: &HudStudioConfig) -> OpResult {
    run_op(install, journal, "Boost meter", || build_custom_hud(&install.cooked, cfg).map(|(m, _)| m))
}

pub fn apply_map(install: &Install, journal: &mut Journal, op: &MapOp) -> OpResult {
    let label = format!("Workshop map {}", op.name);
    run_op(install, journal, &label, || {
        let entry = find_library_map_by_id_or_slug(&op.library_id)
            .ok_or_else(|| format!("'{}' is no longer in your map library. Download it again.", op.name))?;
        load_workshop_map_into_underpass(&install.cooked, &entry).map(|(m, _)| m)
    })
}

/// Fills `w` by `h` without stretching: scales to cover, then trims what hangs over.
pub fn cover(img: RgbaImage, w: u32, h: u32) -> RgbaImage {
    DynamicImage::ImageRgba8(img).resize_to_fill(w, h, FilterType::Lanczos3).to_rgba8()
}

pub fn apply_picture(install: &Install, journal: &mut Journal, catalog: &[CatalogItem], op: &PictureOp) -> OpResult {
    let target = match find(catalog, op.item_id) {
        Ok(t) => t.clone(),
        Err(e) => return OpResult { label: "Own picture".into(), ok: false, message: e },
    };
    let label = format!("Own picture on {}", target.product);
    run_op(install, journal, &label, || {
        let img = assets::load(&op.image)?;
        match target.slot.as_str() {
            "Player Banner" => inject_custom_banner(&install.cooked, &target.asset_package, &cover(img, 420, 100)),
            "Avatar Border" => inject_custom_pfp(&install.cooked, &target.asset_package, &cover(img, 512, 512)),
            "Antenna" => {
                let width = (512.0 * RL_FLAG_ASPECT).round() as u32;
                inject_custom_antenna_flag(&install.cooked, &target, &cover(img, width, 512))
            }
            other => Err(format!("{other} items cannot take a picture")),
        }
    })
}

/// `arena`: the surroundings put over the standard maps afterwards; those maps are left out, as they get overwritten.
pub fn apply_sky(install: &Install, journal: &mut Journal, op: &SkyOp, arena: Option<&ArenaLookOp>) -> OpResult {
    run_op(install, journal, "Sky on every map", || {
        let img = assets::load(&op.image)?;
        let skip = arena.map(|a| arena_look_targets(&install.cooked, &a.file)).unwrap_or_default();
        let (done, failed) =
            inject_sky_everywhere(&install.cooked, &img, op.brightness.clamp(0.2, 2.5), op.hide_clouds, &skip)?;
        for f in &failed {
            crate::paths::log(&format!("sky skipped: {f}"));
        }
        Ok(match failed.len() {
            0 => format!("Sky on every map ({done} files)"),
            n => format!("Sky on {done} map files, {n} could not take it"),
        })
    })
}

pub fn apply_arena_look(install: &Install, journal: &mut Journal, op: &ArenaLookOp) -> OpResult {
    let label = format!("Every arena looks like {}", op.name);
    run_op(install, journal, &label, || {
        // The engine only takes names from its own table of arenas, never other text from a preset.
        let (done, failed) = apply_arena_look_everywhere(&install.cooked, &op.file)?;
        for f in &failed {
            crate::paths::log(&format!("arena look skipped: {f}"));
        }
        Ok(match failed.len() {
            0 => format!("{} on {done} arenas", op.name),
            n => format!("{} on {done} arenas, {n} could not change", op.name),
        })
    })
}

/// Setups from 0.2.18 name an arena by its own file (`CS_Field`); the map's main file is what counts now.
fn arena_source(file: &str) -> String {
    if file.eq_ignore_ascii_case("Mall_Field") {
        return "Mall_Day_P.upk".into();
    }
    match file.to_ascii_lowercase().strip_suffix("_field") {
        Some(map) => format!("{map}_p.upk"),
        None => file.into(),
    }
}

/// Puts the chosen arena into the chosen surroundings, or into every standard-size map when none are chosen.
pub fn apply_cage(install: &Install, journal: &mut Journal, op: &ArenaLookOp, surroundings: Option<&ArenaLookOp>) -> OpResult {
    let label = format!("Arena from {}", op.name);
    run_op(install, journal, &label, || {
        // Only file names found in the game folder reach the engine, never other text from a preset.
        let all: Vec<String> = list_arena_looks(&install.cooked).into_iter().map(|(_, file)| file).collect();
        let wanted = arena_source(&op.file);
        let source = all
            .iter()
            .find(|file| file.eq_ignore_ascii_case(&wanted))
            .ok_or_else(|| format!("The {} arena is not in your game folder", op.name))?;
        let maps: Vec<String> =
            all.iter().filter(|file| surroundings.is_none_or(|s| s.file.eq_ignore_ascii_case(file))).cloned().collect();
        if maps.is_empty() {
            return Err("The chosen surroundings are not in your game folder".into());
        }
        let (done, failed) = put_arena_into_maps(&install.cooked, source, &maps)?;
        for f in &failed {
            crate::paths::log(&format!("arena skipped: {f}"));
        }
        Ok(match failed.len() {
            0 => format!("{} arena in {done} maps", op.name),
            n => format!("{} arena in {done} maps, {n} files could not change", op.name),
        })
    })
}

pub fn apply_loading(install: &Install, journal: &mut Journal, op: &LoadingOp) -> OpResult {
    run_op(install, journal, "Loading screen", || {
        let img = assets::load(&op.image)?;
        let target = if op.map_screens { "__ALL_MAP_IMAGES__" } else { "GFx_LoadingScreen_SF.upk" };
        let (mut message, _) = inject_custom_loading_screen(&install.cooked, target, &cover(img.clone(), 1920, 1080))?;
        if op.startup {
            message = format!("{message}. {}", inject_custom_splash_bmp(&install.cooked, &cover(img, 512, 512))?);
        }
        Ok(message)
    })
}

pub fn apply_sound(install: &Install, journal: &mut Journal, catalog: &[CatalogItem], op: &SoundOp) -> OpResult {
    let label = match &op.target {
        SoundTarget::Item { item_id } => match find(catalog, *item_id) {
            Ok(t) => format!("Sound for {}", t.product),
            Err(e) => return OpResult { label: "Sound".into(), ok: false, message: e },
        },
        SoundTarget::Bank { file } => format!("Sound for {}", file.trim_end_matches(".bnk")),
    };
    run_op(install, journal, &label, || {
        sounds::write(&install.cooked, op, |id| find(catalog, id).map(|c| c.asset_package.clone()))
    })
}

/// One part of the setup, ready to put into the game.
struct Planned<'a> {
    key: String,
    /// Everything this part depends on: equal means it would write the same files the same way.
    fingerprint: String,
    run: Box<dyn FnOnce(&mut Journal) -> OpResult + 'a>,
}

fn json<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

/// The setup's parts in the order they go in. Later parts build on earlier ones where they share files.
fn plan<'a>(install: &'a Install, catalog: &'a [CatalogItem], setup: &'a Setup) -> Vec<Planned<'a>> {
    let mut v: Vec<Planned<'a>> = Vec::new();
    let mut add = |key: String, fingerprint: String, run: Box<dyn FnOnce(&mut Journal) -> OpResult + 'a>| {
        let mut key = key;
        while v.iter().any(|p| p.key == key) {
            key.push('+');
        }
        v.push(Planned { key, fingerprint, run });
    };
    for s in &setup.swaps {
        add(format!("swap:{}", s.owned_id), json(s), Box::new(move |j| apply_swap(install, j, catalog, s)));
    }
    for d in &setup.decals {
        add(format!("decal:{}", d.decal_id), json(d), Box::new(move |j| apply_decal(install, j, catalog, d)));
    }
    if let Some(b) = &setup.ball {
        add("ball".into(), json(b), Box::new(move |j| apply_ball(install, j, b)));
    }
    if let Some(h) = &setup.hud {
        add("hud".into(), json(h), Box::new(move |j| apply_hud(install, j, h)));
    }
    for p in &setup.pictures {
        add(format!("picture:{}", p.item_id), json(p), Box::new(move |j| apply_picture(install, j, catalog, p)));
    }
    let arena = setup.arena_look.as_ref();
    let sky = setup.sky();
    if let Some(sky) = sky {
        add("sky".into(), json(&(sky, arena)), Box::new(move |j| apply_sky(install, j, sky, arena)));
    }
    // After the sky: the chosen arena goes into the surroundings, and those then go over the other maps as they are, so
    // sky and arena come along.
    if let Some(c) = &setup.cage {
        add("cage".into(), json(&(c, arena)), Box::new(move |j| apply_cage(install, j, c, arena)));
    }
    if let Some(a) = arena {
        // It copies the surroundings map as sky and arena left it, so it depends on both, not only on its own choice.
        // (The only part reading another part's output; parts that share written files are handled by the files.)
        let reads = json(&(a, sky, &setup.cage));
        add("arena".into(), reads, Box::new(move |j| apply_arena_look(install, j, a)));
    }
    if let Some(l) = &setup.loading {
        add("loading".into(), json(l), Box::new(move |j| apply_loading(install, j, l)));
    }
    for sound in &setup.sounds {
        add(format!("sound:{}", json(&sound.target)), json(sound), Box::new(move |j| apply_sound(install, j, catalog, sound)));
    }
    if let Some(m) = &setup.map {
        add("map".into(), json(m), Box::new(move |j| apply_map(install, j, m)));
    }
    // After the ball: both change the same mode packages, and this one builds on the file as it is.
    if setup.hide_demolitions {
        add("hide-demolitions".into(), String::new(), Box::new(move |j| run_op(install, j, "Hide demolitions", || hide_demolition_effect(&install.cooked))));
    }
    v
}

/// What putting a setup in did.
#[derive(Debug, Default)]
pub struct ApplyRun {
    /// Originals that had to be put back first, when not every part could be kept.
    pub restore: Option<RestoreReport>,
    pub report: ApplyReport,
}

/// Runs the parts not kept (`keep[i]` is the earlier record of a part left as it is). Stops when a part writes a
/// file that a later kept part wrote: that part would have to come after it again, so the caller starts over in full.
fn run_parts<P: FnMut(usize, usize, &str)>(
    journal: &mut Journal,
    parts: Vec<Planned<'_>>,
    keep: Vec<Option<StepRecord>>,
    progress: &mut P,
) -> Option<(ApplyReport, Vec<StepRecord>)> {
    let total = keep.iter().filter(|k| k.is_none()).count();
    let mut rep = ApplyReport { kept: total.abs_diff(keep.len()), ..Default::default() };
    let mut steps = Vec::with_capacity(parts.len());
    let mut done = 0;
    let later: Vec<Option<HashSet<String>>> =
        keep.iter().map(|k| k.as_ref().map(|r| r.files.iter().cloned().collect())).collect();
    for (i, (part, kept)) in parts.into_iter().zip(keep).enumerate() {
        if let Some(record) = kept {
            steps.push(record);
            continue;
        }
        let r = (part.run)(journal);
        let touched = std::mem::take(&mut journal.last_touched);
        if later[i + 1..].iter().flatten().any(|files| touched.iter().any(|f| files.contains(f))) {
            return None;
        }
        done += 1;
        progress(done, total, &r.label);
        steps.push(StepRecord { key: part.key, fingerprint: part.fingerprint, ok: r.ok, files: touched });
        rep.results.push(r);
    }
    Some((rep, steps))
}

/// Brings the game folder to exactly this setup. When the folder holds what Underglow last wrote (`base`: game and
/// Underglow builds), only the parts that changed are redone: their files are put back and written again, together
/// with every other part that shares one of those files, in the usual order. Otherwise, or when parts overlap in a way
/// that would change the result, all originals go back and everything is written from the start.
pub fn apply_game_changes<P: FnMut(usize, usize, &str)>(
    install: &Install,
    journal: &mut Journal,
    catalog: &[CatalogItem],
    setup: &Setup,
    base: &str,
    mut progress: P,
) -> ApplyRun {
    let mut out = ApplyRun::default();
    journal.in_setup = true;
    let parts = plan(install, catalog, setup);
    let mut keep: Vec<Option<StepRecord>> = parts.iter().map(|_| None).collect();
    let mut partial = false;
    if let Some(old) = journal.current_steps(install, base).cloned() {
        let by_key: HashMap<&str, &StepRecord> = old.steps.iter().map(|r| (r.key.as_str(), r)).collect();
        for (k, p) in keep.iter_mut().zip(&parts) {
            *k = by_key.get(p.key.as_str()).filter(|r| r.ok && r.fingerprint == p.fingerprint).map(|r| (*r).clone());
        }
        let kept_keys: HashSet<&str> = keep.iter().flatten().map(|r| r.key.as_str()).collect();
        let mut dirty: HashSet<String> =
            old.steps.iter().filter(|r| !kept_keys.contains(r.key.as_str())).flat_map(|r| r.files.iter().cloned()).collect();
        // A kept part that shares a file with one being redone loses its changes there, so it is redone too.
        loop {
            let mut grew = false;
            for k in keep.iter_mut() {
                if k.as_ref().is_some_and(|r| r.files.iter().any(|f| dirty.contains(f))) {
                    dirty.extend(k.take().into_iter().flat_map(|r| r.files));
                    grew = true;
                }
            }
            if !grew {
                break;
            }
        }
        partial = journal.restore_files(&dirty).is_ok();
    }
    if !partial {
        keep = parts.iter().map(|_| None).collect();
    }

    let result = if partial { run_parts(journal, parts, keep, &mut progress) } else { None };
    let (report, steps) = match result {
        Some(done) => done,
        None => {
            let r = journal.restore_all(install);
            let failed = !r.failed.is_empty();
            out.restore = Some(r);
            if failed {
                journal.in_setup = false;
                return out;
            }
            let parts = plan(install, catalog, setup);
            let keep = parts.iter().map(|_| None).collect();
            run_parts(journal, parts, keep, &mut progress).unwrap_or_default()
        }
    };
    journal.in_setup = false;
    journal.steps = Some(AppliedSteps { base: base.into(), steps });
    let _ = journal.save();
    out.report = report;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn online_play_puts_maps_back_but_keeps_item_looks() {
        let mut s = Setup::default();
        s.put_swap(SwapOp { owned_id: 1907, shown_id: 1907, paint: Some("Titanium White".into()), strip_owned_paint: true, second: None, glow: Some(3.0) });
        s.skies.push(SkyOp { arena: ALL_ARENAS.into(), image: "x".into(), brightness: 1.0, hide_clouds: false });
        s.arena_look = Some(ArenaLookOp { file: "CS_P.upk".into(), name: "Champions Field".into() });
        s.cage = Some(ArenaLookOp { file: "NeoTokyo_Standard_P.upk".into(), name: "Neo Tokyo".into() });
        s.hide_demolitions = true;
        assert!(s.changes_maps());
        let online = s.online_safe();
        assert_eq!(online.swaps.len(), 1);
        assert!(online.skies.is_empty() && online.arena_look.is_none() && online.cage.is_none() && !online.hide_demolitions);
        assert!(!online.changes_maps());
        assert!(!Setup::default().changes_maps());
    }

    #[test]
    fn put_swap_replaces_same_owned_item() {
        let mut s = Setup::default();
        s.put_swap(SwapOp { owned_id: 23, shown_id: 403, paint: None, strip_owned_paint: false, second: None, glow: None });
        s.put_swap(SwapOp { owned_id: 23, shown_id: 4284, paint: Some("Titanium White".into()), strip_owned_paint: true, second: None, glow: None });
        s.put_swap(SwapOp { owned_id: 30, shown_id: 403, paint: None, strip_owned_paint: false, second: None, glow: None });
        assert_eq!(s.swaps.len(), 2);
        assert_eq!(s.swaps[0].shown_id, 4284);
        assert_eq!(s.swaps[1].owned_id, 30);
    }

    #[test]
    fn a_chosen_color_survives_ignoring_the_owned_paint() {
        let op: SwapOp = serde_json::from_str(r##"{"ownedId":1,"shownId":2,"paint":"#ff2e4c","stripOwnedPaint":true,
            "second":{"param":"InnerColor","label":"Inner Core","paint":"Lime"},"glow":9.0}"##).unwrap();
        let o = op.paint_options();
        assert!(o.is_active());
        assert_eq!(o.secondary.unwrap().color.name, "Lime");
        assert_eq!(o.glow_scale, 3.0);
        let plain: SwapOp = serde_json::from_str(r#"{"ownedId":1,"shownId":2}"#).unwrap();
        assert!(!plain.paint_options().is_active());
        assert_eq!(plain.paint_options().glow_scale, 1.0);
    }

    #[test]
    fn paint_spec_prefers_official_calibration() {
        let tw = paint_spec("titanium white");
        assert!(!tw.is_custom);
        let custom = paint_spec("#ff2e4c");
        assert!(custom.is_custom);
        assert_eq!(custom.hex_srgb, "#FF2E4C");
    }

    #[test]
    fn old_setup_json_still_loads() {
        let s: Setup = serde_json::from_str(r#"{"name":"x","swaps":[{"ownedId":1,"shownId":2}]}"#).unwrap();
        assert_eq!(s.version, SETUP_VERSION);
        assert_eq!(s.swaps[0].paint, None);
        assert!(s.plugins.is_none());
    }

    #[test]
    fn pictures_skies_and_loading_count_and_keep_their_images() {
        let mut s = Setup::default();
        s.pictures.push(PictureOp { item_id: 1, image: "p".into() });
        s.skies.push(SkyOp { arena: ALL_ARENAS.into(), image: "s".into(), brightness: 1.0, hide_clouds: false });
        s.loading = Some(LoadingOp { image: "l".into(), map_screens: true, startup: false });
        assert_eq!(s.game_change_count(), 3);
        // An older setup with a second, single-arena sky still counts one sky: the one for every arena.
        s.skies.push(SkyOp { arena: "CS_P.upk".into(), image: "s".into(), brightness: 1.0, hide_clouds: true });
        assert_eq!(s.game_change_count(), 3);
        assert_eq!(s.sky().map(|k| k.hide_clouds), Some(false));
        s.skies.remove(0);
        assert_eq!(s.sky().map(|k| k.arena.as_str()), Some("CS_P.upk"));
        assert_eq!(s.asset_ids(), vec!["l".to_string(), "p".to_string(), "s".to_string()]);
        for image in s.images_mut() {
            *image = "x".into();
        }
        assert_eq!(s.asset_ids(), vec!["x".to_string()]);
        let old: Setup = serde_json::from_str(r#"{"name":"x"}"#).unwrap();
        assert!(old.pictures.is_empty() && old.skies.is_empty() && old.loading.is_none());
    }

    #[test]
    fn arena_look_counts_and_round_trips() {
        let mut s = Setup::default();
        assert!(!serde_json::to_string(&s).unwrap().contains("arenaLook"), "old versions never see the field when unused");
        s.arena_look = Some(ArenaLookOp { file: "CS_P.upk".into(), name: "Champions Field".into() });
        assert_eq!(s.game_change_count(), 1);
        let back: Setup = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.arena_look, s.arena_look);
        s.cage = Some(ArenaLookOp { file: "NeoTokyo_Standard_P.upk".into(), name: "Neo Tokyo".into() });
        assert_eq!(s.game_change_count(), 2);
        assert!(arena_source("CS_Day_Field").eq_ignore_ascii_case("CS_Day_P.upk"));
        assert_eq!(arena_source("Mall_Field"), "Mall_Day_P.upk");
        assert_eq!(arena_source("Park_P.upk"), "Park_P.upk");
        let old: Setup = serde_json::from_str(r#"{"name":"x"}"#).unwrap();
        assert!(old.arena_look.is_none() && old.cage.is_none());
    }

    #[test]
    fn cover_fills_the_frame_without_stretching() {
        let mut img = RgbaImage::from_pixel(200, 100, image::Rgba([255, 0, 0, 255]));
        for y in 0..100 {
            for x in 50..150 {
                img.put_pixel(x, y, image::Rgba([0, 255, 0, 255]));
            }
        }
        let out = cover(img, 64, 64);
        assert_eq!(out.dimensions(), (64, 64));
        assert!(out.get_pixel(32, 32).0[1] > 200);
        assert!(out.get_pixel(1, 32).0[1] > 200, "the red sides are trimmed, not squeezed in");
    }

    #[test]
    fn asset_ids_are_unique() {
        let mut s = Setup::default();
        s.put_decal(DecalOp { decal_id: 1, image: "a".into(), finish: None, cover_glass: false });
        s.put_decal(DecalOp { decal_id: 2, image: "a".into(), finish: None, cover_glass: false });
        s.ball = Some(BallOp { image: "b".into(), all_modes: true, colors: None });
        assert_eq!(s.asset_ids(), vec!["a".to_string(), "b".to_string()]);
        assert_eq!(s.game_change_count(), 3);
    }
}
