//! A setup is everything the player wants changed: item swaps, custom decals, ball, boost meter,
//! a Workshop map, BakkesMod plugins and AlphaConsole packs. The active setup is the source of truth;
//! the game folder is only a copy of it, which lets "Play Online" restore the originals and
//! "Play Offline" put the whole setup back in one step.

use crate::assets;
use crate::game::Install;
use crate::journal::Journal;
use rl_swapper::custom_studio::{
    inject_alphaconsole_decal_with_options, AlphaConsoleBallPack, AlphaConsoleDecalPack,
};
use rl_swapper::mesh_3d::DecalPaintFinish;
use rl_swapper::studio_builders::{build_custom_hud, inject_custom_ball_all_modes, HudStudioConfig};
use rl_swapper::upk_engine::{
    official_paints, swap_item_packages_with_options, CatalogItem, PaintColorSpec,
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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapOp {
    pub library_id: String,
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
    pub map: Option<MapOp>,
    /// BakkesMod plugins to keep enabled. `None` leaves plugins as they are.
    #[serde(default)]
    pub plugins: Option<Vec<String>>,
    /// AlphaConsole packs to keep enabled. `None` leaves packs as they are.
    #[serde(default)]
    pub ac_packs: Option<Vec<String>>,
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
    }
    /// Every image this setup needs.
    pub fn asset_ids(&self) -> Vec<String> {
        let mut v: Vec<String> = self.decals.iter().map(|d| d.image.clone()).collect();
        if let Some(b) = &self.ball {
            v.push(b.image.clone());
        }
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
    let label = format!("{} as {}", shown.product, owned.product);
    let paint = op.paint.as_deref().map(paint_spec);
    run_op(install, journal, &label, || {
        swap_item_packages_with_options(&install.cooked, &shown, &owned, paint.as_ref(), op.strip_owned_paint)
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

/// Writes every game-file change in the setup. Callers restore originals first for a clean replay.
pub fn apply_game_changes<P: FnMut(usize, usize, &str)>(
    install: &Install,
    journal: &mut Journal,
    catalog: &[CatalogItem],
    setup: &Setup,
    mut progress: P,
) -> ApplyReport {
    let total = setup.game_change_count();
    let mut done = 0;
    let mut rep = ApplyReport::default();
    let mut step = |r: OpResult, rep: &mut ApplyReport, done: &mut usize| {
        *done += 1;
        progress(*done, total, &r.label);
        rep.results.push(r);
    };
    for s in &setup.swaps {
        let r = apply_swap(install, journal, catalog, s);
        step(r, &mut rep, &mut done);
    }
    for d in &setup.decals {
        let r = apply_decal(install, journal, catalog, d);
        step(r, &mut rep, &mut done);
    }
    if let Some(b) = &setup.ball {
        let r = apply_ball(install, journal, b);
        step(r, &mut rep, &mut done);
    }
    if let Some(h) = &setup.hud {
        let r = apply_hud(install, journal, h);
        step(r, &mut rep, &mut done);
    }
    if let Some(m) = &setup.map {
        let r = apply_map(install, journal, m);
        step(r, &mut rep, &mut done);
    }
    rep
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_swap_replaces_same_owned_item() {
        let mut s = Setup::default();
        s.put_swap(SwapOp { owned_id: 23, shown_id: 403, paint: None, strip_owned_paint: false });
        s.put_swap(SwapOp { owned_id: 23, shown_id: 4284, paint: Some("Titanium White".into()), strip_owned_paint: true });
        s.put_swap(SwapOp { owned_id: 30, shown_id: 403, paint: None, strip_owned_paint: false });
        assert_eq!(s.swaps.len(), 2);
        assert_eq!(s.swaps[0].shown_id, 4284);
        assert_eq!(s.swaps[1].owned_id, 30);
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
    fn asset_ids_are_unique() {
        let mut s = Setup::default();
        s.put_decal(DecalOp { decal_id: 1, image: "a".into(), finish: None, cover_glass: false });
        s.put_decal(DecalOp { decal_id: 2, image: "a".into(), finish: None, cover_glass: false });
        s.ball = Some(BallOp { image: "b".into(), all_modes: true });
        assert_eq!(s.asset_ids(), vec!["a".to_string(), "b".to_string()]);
        assert_eq!(s.game_change_count(), 3);
    }
}
