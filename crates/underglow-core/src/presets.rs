//! Presets: saved setups, shareable as a `.ugpreset` file (with images and sounds) or a short
//! text code (swaps, boost meter, map and plugin choices; images and sounds do not fit in a code).

use crate::assets;
use crate::rl_swapper::studio_builders::HudStudioConfig;
use crate::setup::Setup;
use crate::sounds::{self, SoundChange};
use crate::util::{now_secs, read_json, safe_name, safe_relative, write_json};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const CODE_PREFIX: &str = "UG1-";
const MAX_CODE_JSON: usize = 256 * 1024;
const MAX_PRESET_ENTRY: u64 = 64 * 1024 * 1024;

pub fn add_boost_preset(saved: &mut Vec<HudStudioConfig>, mut preset: HudStudioConfig) -> Result<(), String> {
    let name = preset.preset_name.trim();
    if name.is_empty() || name.encode_utf16().count() > 48 || name.chars().any(char::is_control) {
        return Err("Enter a preset name of 1 to 48 characters".into());
    }
    let key = name.to_lowercase();
    if key == "custom"
        || HudStudioConfig::PRESETS.iter().any(|built_in| built_in.to_lowercase() == key)
        || saved.iter().any(|p| p.preset_name.to_lowercase() == key)
    {
        return Err("That name is already in use. Choose another preset name.".into());
    }
    preset.preset_name = name.to_owned();
    saved.push(preset);
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub created: u64,
    pub updated: u64,
    pub setup: Setup,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetSummary {
    pub id: String,
    pub name: String,
    pub updated: u64,
    pub swaps: usize,
    pub decals: usize,
    pub has_ball: bool,
    pub has_hud: bool,
    pub pictures: usize,
    pub skies: usize,
    #[serde(default)]
    pub has_stadium: bool,
    pub has_loading: bool,
    pub sounds: usize,
    pub map: Option<String>,
    pub plugins: Option<usize>,
    pub ac_packs: Option<usize>,
    /// First decal or ball image, for the card thumbnail.
    pub cover: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_cars: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_custom_boost: Option<bool>,
}

impl Preset {
    pub fn summary(&self) -> PresetSummary {
        PresetSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            updated: self.updated,
            swaps: self.setup.swaps.len(),
            decals: self.setup.decals.len(),
            has_ball: self.setup.ball.is_some(),
            has_hud: self.setup.hud.is_some() || self.setup.custom_boost.is_some(),
            pictures: self.setup.pictures.len(),
            skies: self.setup.skies.len(),
            has_stadium: self.setup.stadium.as_ref().is_some_and(|st| st.has_any_color()),
            has_loading: self.setup.loading.is_some(),
            sounds: self.setup.sounds.len(),
            map: self.setup.map.as_ref().map(|m| m.name.clone()),
            plugins: self.setup.plugins.as_ref().map(Vec::len),
            ac_packs: self.setup.ac_packs.as_ref().map(Vec::len),
            cover: self.setup.asset_ids().into_iter().next(),
            custom_cars: (!self.setup.custom_cars.is_empty()).then_some(self.setup.custom_cars.len()),
            has_custom_boost: self.setup.custom_boost.is_some().then_some(true),
        }
    }
}

fn file_for(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{}.json", safe_name(id)))
}

pub fn list_in(dir: &Path) -> Vec<Preset> {
    let mut v: Vec<Preset> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("json"))
                .filter_map(|e| read_json::<Preset>(&e.path()))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| b.updated.cmp(&a.updated));
    v
}

pub fn list() -> Vec<Preset> {
    list_in(&crate::paths::presets_dir())
}

fn new_id(name: &str) -> String {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug = if slug.is_empty() { "preset".to_string() } else { slug.chars().take(40).collect() };
    format!("{slug}-{:x}", now_secs() ^ (std::process::id() as u64) << 8)
}

pub fn save_in(dir: &Path, name: &str, setup: &Setup, existing_id: Option<&str>) -> Result<Preset, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the preset a name".into());
    }
    let now = now_secs();
    let (id, created) = match existing_id.and_then(|id| read_json::<Preset>(&file_for(dir, id))) {
        Some(old) => (old.id, old.created),
        None => (new_id(name), now),
    };
    let mut setup = setup.clone();
    setup.name = name.to_string();
    let p = Preset { id, name: name.to_string(), created, updated: now, setup };
    write_json(&file_for(dir, &p.id), &p)?;
    Ok(p)
}

pub fn save(name: &str, setup: &Setup, existing_id: Option<&str>) -> Result<Preset, String> {
    save_in(&crate::paths::presets_dir(), name, setup, existing_id)
}

pub fn load_in(dir: &Path, id: &str) -> Result<Preset, String> {
    read_json(&file_for(dir, id)).ok_or_else(|| "That preset no longer exists".to_string())
}

pub fn load(id: &str) -> Result<Preset, String> {
    load_in(&crate::paths::presets_dir(), id)
}

pub fn delete(id: &str) -> Result<(), String> {
    let p = file_for(&crate::paths::presets_dir(), id);
    if p.exists() {
        fs::remove_file(p).map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ── Share code ──────────────────────────────────────────────────────────────

/// What a share code leaves out, so the UI can say so before copying.
pub fn code_omits(setup: &Setup) -> Vec<&'static str> {
    let mut v = Vec::new();
    if !setup.decals.is_empty() {
        v.push("custom decals");
    }
    if setup.ball.is_some() {
        v.push("custom ball");
    }
    if !setup.pictures.is_empty() {
        v.push("banner, border and flag pictures");
    }
    if !setup.skies.is_empty() {
        v.push("arena skies");
    }
    if setup.loading.is_some() {
        v.push("loading screen");
    }
    if !setup.sound_ids().is_empty() {
        v.push("your own sound files");
    }
    if !setup.custom_cars.is_empty() {
        v.push("imported custom cars");
    }
    if setup.custom_boost.is_some() {
        v.push("imported boost meter");
    }
    v
}

pub fn to_code(setup: &Setup) -> Result<String, String> {
    let mut s = setup.clone();
    s.decals.clear();
    s.ball = None;
    s.pictures.clear();
    s.skies.clear();
    s.loading = None;
    s.sounds.retain(|x| !matches!(x.change, SoundChange::File { .. }));
    s.custom_cars.clear();
    s.custom_boost = None;
    let json = serde_json::to_vec(&s).map_err(|e| e.to_string())?;
    let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    enc.write_all(&json).map_err(|e| e.to_string())?;
    let packed = enc.finish().map_err(|e| e.to_string())?;
    Ok(format!("{CODE_PREFIX}{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(packed)))
}

pub fn from_code(code: &str) -> Result<Setup, String> {
    let body = code
        .trim()
        .strip_prefix(CODE_PREFIX)
        .ok_or("This is not an Underglow preset code. Codes start with UG1-")?;
    let packed = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(body.trim())
        .map_err(|_| "The code is damaged. Copy it again in full.")?;
    let mut json = Vec::new();
    flate2::read::DeflateDecoder::new(&packed[..])
        .take(MAX_CODE_JSON as u64)
        .read_to_end(&mut json)
        .map_err(|_| "The code is damaged. Copy it again in full.")?;
    serde_json::from_slice(&json).map_err(|_| "The code is from a newer Underglow or is damaged.".to_string())
}

// ── .ugpreset file ──────────────────────────────────────────────────────────

pub fn export_file(preset: &Preset, dest: &Path) -> Result<(), String> {
    let f = fs::File::create(dest).map_err(|e| format!("Could not create {}: {e}", dest.display()))?;
    let mut zip = zip::ZipWriter::new(f);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("preset.json", opts).map_err(|e| e.to_string())?;
    zip.write_all(&serde_json::to_vec_pretty(preset).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    for id in preset.setup.asset_ids() {
        let png = assets::read_png(&id)?;
        zip.start_file(format!("images/{id}.png"), opts).map_err(|e| e.to_string())?;
        zip.write_all(&png).map_err(|e| e.to_string())?;
    }
    for id in preset.setup.sound_ids() {
        let wem = fs::read(sounds::path(&id)?).map_err(|e| e.to_string())?;
        zip.start_file(format!("sounds/{id}.wem"), opts).map_err(|e| e.to_string())?;
        zip.write_all(&wem).map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

/// Reads a `.ugpreset`, stores its images and sounds, and saves it as a new preset.
pub fn import_file(src: &Path) -> Result<Preset, String> {
    let f = fs::File::open(src).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|_| "This file is not an Underglow preset".to_string())?;
    let mut preset: Option<Preset> = None;
    let mut remap: Vec<(String, String)> = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.name().ok().and_then(|n| safe_relative(&n)) else { continue };
        if entry.size() > MAX_PRESET_ENTRY {
            return Err("The preset contains a file that is too large".into());
        }
        let mut buf = Vec::new();
        entry.by_ref().take(MAX_PRESET_ENTRY).read_to_end(&mut buf).map_err(|e| e.to_string())?;
        let rel_s = rel.to_string_lossy().replace('\\', "/");
        if rel_s == "preset.json" {
            preset = Some(serde_json::from_slice(&buf).map_err(|_| "The preset file is damaged".to_string())?);
        } else if let Some(name) = rel_s.strip_prefix("images/").and_then(|n| n.strip_suffix(".png")) {
            let new_id = assets::import_bytes(&buf)?;
            remap.push((name.to_string(), new_id));
        } else if let Some(name) = rel_s.strip_prefix("sounds/").and_then(|n| n.strip_suffix(".wem")) {
            let new_id = sounds::import_wem_bytes(&buf)?;
            remap.push((name.to_string(), new_id));
        }
    }
    let mut p = preset.ok_or("The preset file has no preset.json")?;
    for image in p.setup.images_mut() {
        if let Some((_, n)) = remap.iter().find(|(o, _)| o == image) {
            *image = n.clone();
        }
    }
    for sound in p.setup.sounds_mut() {
        if let Some((_, n)) = remap.iter().find(|(o, _)| o == sound) {
            *sound = n.clone();
        }
    }
    save(&p.name, &p.setup, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boost_presets_keep_a_named_snapshot_of_the_whole_look() {
        let mut saved = Vec::new();
        let mut draft = HudStudioConfig::preset("Glacier Frost");
        draft.preset_name = "  Red and green  ".into();
        draft.boost.start_rgb = [255, 0, 55];
        draft.boost.end_rgb = [121, 253, 13];
        draft.boost.top_rgb = Some([68, 255, 0]);
        draft.boost.ring_rgb = [255, 255, 255];
        draft.boost.disc_rgb = [15, 8, 11];
        draft.boost.disc_opacity = 0.0;
        draft.boost.stripes = true;
        draft.boost.shadow = false;
        let expected = serde_json::to_value(&draft.boost).unwrap();
        add_boost_preset(&mut saved, draft).unwrap();

        let mut draft = HudStudioConfig::preset("Glacier Frost");
        draft.preset_name = "Other meter".into();
        add_boost_preset(&mut saved, draft.clone()).unwrap();
        for name in ["red and green", "glacier frost", "custom", " "] {
            draft.preset_name = name.into();
            assert!(add_boost_preset(&mut saved, draft.clone()).is_err(), "accepted {name:?}");
        }

        let restored: Vec<HudStudioConfig> = serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
        assert_eq!(restored.len(), 2);
        assert_eq!(restored[0].preset_name, "Red and green");
        assert_eq!(serde_json::to_value(&restored[0].boost).unwrap(), expected);
    }
    use crate::setup::{DecalOp, MapOp, SwapOp};

    fn sample() -> Setup {
        let mut s = Setup::default();
        s.put_swap(SwapOp { owned_id: 23, shown_id: 4284, paint: Some("Titanium White".into()), strip_owned_paint: true, second: None, glow: None });
        s.map = Some(MapOp { library_id: "dribble-2".into(), name: "Dribble Challenge 2".into() });
        s.plugins = Some(vec!["AlphaConsole".into()]);
        s
    }

    #[test]
    fn code_round_trip_drops_images_only() {
        let mut s = sample();
        s.put_decal(DecalOp { decal_id: 5, image: "x".repeat(64), finish: None, cover_glass: false });
        assert_eq!(code_omits(&s), vec!["custom decals"]);
        let code = to_code(&s).unwrap();
        assert!(code.starts_with("UG1-"));
        let back = from_code(&code).unwrap();
        assert_eq!(back.swaps, s.swaps);
        assert_eq!(back.map, s.map);
        assert_eq!(back.plugins, s.plugins);
        assert!(back.decals.is_empty());
    }

    #[test]
    fn bad_codes_explain_themselves() {
        assert!(from_code("hello").unwrap_err().contains("UG1-"));
        assert!(from_code("UG1-!!!").unwrap_err().contains("damaged"));
    }

    #[test]
    fn save_list_update() {
        let t = tempfile::tempdir().unwrap();
        let a = save_in(t.path(), "Main car", &sample(), None).unwrap();
        assert!(save_in(t.path(), "  ", &sample(), None).is_err());
        let again = save_in(t.path(), "Main car v2", &Setup::default(), Some(&a.id)).unwrap();
        assert_eq!(again.id, a.id);
        assert_eq!(again.created, a.created);
        let all = list_in(t.path());
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].name, "Main car v2");
        assert_eq!(load_in(t.path(), &a.id).unwrap().setup.swaps.len(), 0);
    }
}
