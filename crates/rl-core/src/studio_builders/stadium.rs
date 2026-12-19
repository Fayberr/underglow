//! Stadium recolouring: team accent lookup textures (`Team1_ColorLookup` / `Team2_ColorLookup`),
//! pitch turf tint (`LightColor` on Grass/Turf MICs), boost pad glow (`BoostPad_Color` /
//! `BoostPad_ScrollColor`), and ambient lighting/fog tint (`LightColor` / `LightInscatteringColor` /
//! `OppositeLightColor`).

#[allow(unused_imports)]
use super::*;
use super::sky::ensure_import;
use crate::icon_system::encode_bgra8;
use crate::upk_engine::{parse_property_stream, write_rgb_f32_preserving_hdr};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const ALL_STADIUM_ARENAS: &str = "*";
pub const STADIUM_PACKAGE_NAME: &str = "RLSwapper_Stadium";
pub const TEAM1_LUT_NAME: &str = "Team1_Color_D";
pub const TEAM2_LUT_NAME: &str = "Team2_Color_D";

fn all_arenas_default() -> String {
    ALL_STADIUM_ARENAS.into()
}

fn default_lighting_strength() -> f32 {
    0.55
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StadiumColorsConfig {
    /// "*" for all supported installed standard arenas, or a specific persistent arena file (e.g. "EuroStadium_P.upk").
    #[serde(default = "all_arenas_default")]
    pub arena: String,
    /// Blue-side team accents (Team1_ColorLookup). None = keep stock game colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blue_team: Option<[u8; 3]>,
    /// Orange-side team accents (Team2_ColorLookup). None = keep stock game colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orange_team: Option<[u8; 3]>,
    /// Field turf / grass tint (Grass MIC LightColor). None = keep stock game colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turf_tint: Option<[u8; 3]>,
    /// Stadium ambient lighting & fog tint. None = keep stock game lighting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lighting_tint: Option<[u8; 3]>,
    /// Field boost pad glow colour. None = keep stock orange-gold boost pads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boost_pads: Option<[u8; 3]>,
    /// Blend strength for lighting & fog tint (0.15..=1.0, default 0.55).
    #[serde(default = "default_lighting_strength")]
    pub lighting_strength: f32,
}

impl Default for StadiumColorsConfig {
    fn default() -> Self {
        Self {
            arena: all_arenas_default(),
            blue_team: None,
            orange_team: None,
            turf_tint: None,
            lighting_tint: None,
            boost_pads: None,
            lighting_strength: default_lighting_strength(),
        }
    }
}

impl StadiumColorsConfig {
    pub fn has_any_color(&self) -> bool {
        self.blue_team.is_some()
            || self.orange_team.is_some()
            || self.turf_tint.is_some()
            || self.lighting_tint.is_some()
            || self.boost_pads.is_some()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StadiumChannelSupport {
    pub team1: bool,
    pub team2: bool,
    pub turf: bool,
    pub lighting: bool,
    pub boost_pads: bool,
}

impl StadiumChannelSupport {
    pub fn any(&self) -> bool {
        self.team1 || self.team2 || self.turf || self.lighting || self.boost_pads
    }

    fn merge(&mut self, other: &StadiumChannelSupport) {
        self.team1 |= other.team1;
        self.team2 |= other.team2;
        self.turf |= other.turf;
        self.lighting |= other.lighting;
        self.boost_pads |= other.boost_pads;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StadiumArenaStatus {
    pub file: String,
    pub label: String,
    pub installed: bool,
    /// "supported" | "partial" | "unsupported"
    pub support: String,
    pub channels: StadiumChannelSupport,
    pub sublevels: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StadiumApplyReport {
    pub arenas_modified: usize,
    pub files_modified: usize,
    pub team1_refs_patched: usize,
    pub team2_refs_patched: usize,
    pub turf_mics_patched: usize,
    pub boost_mics_patched: usize,
    pub lights_patched: usize,
    pub fogs_patched: usize,
    pub skipped: Vec<String>,
}

/// Persistent arena packages with full support (Team 1/2 + Turf + Lighting/Fog + Boost Pads).
pub const FULL_STADIUM_ARENAS: &[(&str, &str)] = &[
    ("EuroStadium_P.upk", "Mannfield"),
    ("EuroStadium_Night_P.upk", "Mannfield (Night)"),
    ("EuroStadium_Dusk_P.upk", "Mannfield (Dusk)"),
    ("EuroStadium_Rainy_P.upk", "Mannfield (Stormy)"),
    ("Stadium_P.upk", "DFH Stadium"),
    ("Stadium_Day_P.upk", "DFH Stadium (Day)"),
    ("Stadium_Foggy_P.upk", "DFH Stadium (Stormy)"),
    ("CS_P.upk", "Champions Field"),
    ("CS_Day_P.upk", "Champions Field (Day)"),
    ("BB_P.upk", "Champions Field (NFL)"),
    ("Swoosh_P.upk", "Champions Field (Nike FC)"),
    ("Park_P.upk", "Beckwith Park"),
    ("Park_Night_P.upk", "Beckwith Park (Midnight)"),
    ("Park_Rainy_P.upk", "Beckwith Park (Stormy)"),
    ("UtopiaStadium_P.upk", "Utopia Coliseum"),
    ("UtopiaStadium_Dusk_P.upk", "Utopia Coliseum (Dusk)"),
    ("UtopiaStadium_Snow_P.upk", "Utopia Coliseum (Snowy)"),
    ("TrainStation_P.upk", "Urban Central"),
    ("TrainStation_Night_P.upk", "Urban Central (Night)"),
    ("TrainStation_Dawn_P.upk", "Urban Central (Dawn)"),
    ("CHN_Stadium_P.upk", "Forbidden Temple"),
    ("CHN_Stadium_Day_P.upk", "Forbidden Temple (Day)"),
    ("Woods_P.upk", "Drift Woods"),
    ("Woods_Night_P.upk", "Drift Woods (Night)"),
    ("FF_Dusk_P.upk", "Estadio Vida"),
    ("UF_Day_P.upk", "Futura Garden"),
    ("UF_Night_P.upk", "Futura Garden (Night)"),
    ("Mall_Day_P.upk", "Sovereign Heights"),
    ("Farm_GRS_P.upk", "Farmstead (Pitched)"),
    ("Outlaw_Oasis_P.upk", "Deadeye Canyon (Oasis)"),
    ("Paname_Dusk_P.upk", "Parc de Paris"),
    ("ARC_Standard_P.upk", "Starbase ARC"),
    ("ThrowbackStadium_P.upk", "Throwback Stadium"),
];

/// Persistent arena packages with partial support (typically no Grass `LightColor` MICs).
pub const PARTIAL_STADIUM_ARENAS: &[(&str, &str)] = &[
    ("EuroStadium_SnowNight_P.upk", "Mannfield (Snowy)"),
    ("Stadium_Winter_P.upk", "DFH Stadium (Snowy)"),
    ("Park_Snowy_P.upk", "Beckwith Park (Snowy)"),
    ("Beach_Night_P.upk", "Salty Shores (Night)"),
    ("NeoTokyo_Standard_P.upk", "Neo Tokyo"),
    ("NeoTokyo_P.upk", "Tokyo Underpass"),
    ("Farm_P.upk", "Farmstead"),
    ("Farm_Night_P.upk", "Farmstead (Night)"),
    ("Outlaw_P.upk", "Deadeye Canyon"),
    ("Underwater_P.upk", "Aquadome"),
    ("Wasteland_Night_S_P.upk", "Wasteland (Night)"),
    ("HoopsStadium_P.upk", "Dunk House"),
];

/// Explicitly unsupported arena packages (reported cleanly before any writes).
pub const UNSUPPORTED_STADIUM_ARENAS: &[(&str, &str, &str)] = &[
    (
        "ShatterShot_P.upk",
        "Core 707 (Dropshot)",
        "Dropshot has no team lookup textures, turf MICs, or standard boost pad MICs.",
    ),
    (
        "Labs_Galleon_P.upk",
        "Galleon",
        "Rocket Labs arena does not expose standard stadium colour channels.",
    ),
    (
        "Labs_Galleon_Mast_P.upk",
        "Galleon (Retro)",
        "Rocket Labs arena does not expose standard stadium colour channels.",
    ),
    (
        "Labs_Underpass_P.upk",
        "Underpass",
        "Reserved for Workshop maps so custom maps never collide with stadium edits.",
    ),
];

/// Stock reference sRGB colours (matching the spec defaults).
pub const STOCK_BLUE_RGB: [u8; 3] = [24, 115, 255];
pub const STOCK_ORANGE_RGB: [u8; 3] = [255, 115, 16];
pub const STOCK_TURF_RGB: [u8; 3] = [155, 200, 116];
pub const STOCK_LIGHTING_RGB: [u8; 3] = [220, 228, 240];
pub const STOCK_BOOST_PAD_RGB: [u8; 3] = [255, 170, 40];

// ── Colour & 64×64 Lookup Table Synthesis ────────────────────────────────────

#[inline]
fn srgb_u8_to_linear(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

#[inline]
fn linear_to_srgb_u8(v: f32) -> u8 {
    let c = v.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

#[inline]
fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn eval_piecewise_f32(stops: &[(f32, f32)], x: f32) -> f32 {
    if x <= stops[0].0 {
        return stops[0].1;
    }
    for w in stops.windows(2) {
        let (x0, v0) = w[0];
        let (x1, v1) = w[1];
        if x <= x1 {
            let t = if (x1 - x0).abs() > 1e-6 { (x - x0) / (x1 - x0) } else { 0.0 };
            return v0 + (v1 - v0) * t;
        }
    }
    stops[stops.len() - 1].1
}

/// Synthesizes a 64×64 team accent lookup texture matching the exact 3-band layout of
/// `CustomColors.DefaultColor_Team1` (measured from `CS_Lights.upk`):
/// - Rows `y = 0..=20`: base team colour horizontal shading ramp (highlight → mid → dark shade → pale wrap).
/// - Rows `y = 21..=42`: full-brightness/emissive team colour ramp (peak channel normalized to 255).
/// - Rows `y = 43..=63`: neutral dark/charcoal-to-grey contrast ramp (`61 → 13 → 0 → 0 → 3 → 51 → 99 → 109 → 67`).
pub fn synthesize_team_color_lut(rgb: [u8; 3]) -> RgbaImage {
    let base = [f32::from(rgb[0]), f32::from(rgb[1]), f32::from(rgb[2])];
    let white = [255.0, 255.0, 255.0];
    let black = [0.0, 0.0, 0.0];

    // Anchor curves measured directly from decoded `CustomColors.DefaultColor_Team1` (64x64).
    // Band 0 (rows 0..=20): mix toward white (`lift`), then multiply brightness (`shade`).
    const LIFT_STOPS: &[(f32, f32)] = &[
        (0.0, 0.29),
        (8.0, 0.08),
        (16.0, 0.00),
        (24.0, 0.00),
        (32.0, 0.00),
        (40.0, 0.26),
        (48.0, 0.49),
        (56.0, 0.54),
        (64.0, 0.29),
    ];
    const SHADE_STOPS: &[(f32, f32)] = &[
        (0.0, 1.00),
        (8.0, 1.00),
        (16.0, 0.94),
        (24.0, 0.86),
        (32.0, 0.78),
        (40.0, 0.87),
        (48.0, 0.95),
        (56.0, 1.00),
        (64.0, 1.00),
    ];
    // Band 2 (rows 43..=63): neutral grey ramp.
    const GREY_STOPS: &[(f32, f32)] = &[
        (0.0, 61.0),
        (8.0, 13.0),
        (16.0, 0.0),
        (24.0, 0.0),
        (32.0, 3.0),
        (40.0, 51.0),
        (48.0, 99.0),
        (56.0, 109.0),
        (63.0, 67.0),
    ];

    // Normalized base colour for band 1 (emissive); preserve pure black if user chose [0, 0, 0].
    let peak = base[0].max(base[1]).max(base[2]);
    let emissive_base = if peak > 1.0 {
        let k = 255.0 / peak;
        [base[0] * k, base[1] * k, base[2] * k]
    } else {
        black
    };

    RgbaImage::from_fn(64, 64, |x, y| {
        let xf = x as f32;
        if y <= 20 {
            let lift = eval_piecewise_f32(LIFT_STOPS, xf);
            let shade = eval_piecewise_f32(SHADE_STOPS, xf);
            let lifted = lerp_rgb(base, white, lift);
            let shaded = [
                (lifted[0] * shade).round().clamp(0.0, 255.0) as u8,
                (lifted[1] * shade).round().clamp(0.0, 255.0) as u8,
                (lifted[2] * shade).round().clamp(0.0, 255.0) as u8,
                255,
            ];
            Rgba(shaded)
        } else if y <= 42 {
            let lift = eval_piecewise_f32(LIFT_STOPS, xf);
            let lifted = lerp_rgb(emissive_base, white, lift * 0.9);
            let lp = lifted[0].max(lifted[1]).max(lifted[2]);
            let norm = if peak > 1.0 && lp > 1.0 {
                let k = 255.0 / lp;
                [lifted[0] * k, lifted[1] * k, lifted[2] * k]
            } else {
                black
            };
            // On dark shade column x=24..36 keep rich contrast while still keeping emissive peak near 255.
            let dark_dip = if peak > 1.0 {
                1.0 - 0.14 * eval_piecewise_f32(&[(0.0, 0.0), (16.0, 0.0), (32.0, 1.0), (48.0, 0.0), (64.0, 0.0)], xf)
            } else {
                0.0
            };
            let _ = dark_dip; // keep peak channel pinned at 255 on band 1 just like DefaultColor_Team1
            Rgba([
                norm[0].round().clamp(0.0, 255.0) as u8,
                norm[1].round().clamp(0.0, 255.0) as u8,
                norm[2].round().clamp(0.0, 255.0) as u8,
                255,
            ])
        } else {
            let g = eval_piecewise_f32(GREY_STOPS, xf).round().clamp(0.0, 255.0) as u8;
            Rgba([g, g, g, 255])
        }
    })
}

/// Builds a 64×64 inline uncompressed `PF_A8R8G8B8` `Texture2D` export (`NeverStream=true`,
/// `TMGS_NoMipmaps`, single mip) matching `CustomColors.DefaultColor_Team1`.
fn build_lut_texture_serial(
    upk: &UnpackedUpk,
    added_names: &mut Vec<String>,
    lut: &RgbaImage,
    cache_tag: &[u8; 16],
) -> Vec<u8> {
    let (w, h) = lut.dimensions();
    let pixels = encode_bgra8(lut);
    let mut name = |n: &str| ensure_name(upk, added_names, n);
    let mut out = (-1i32).to_le_bytes().to_vec(); // NetIndex
    for (prop, value) in [("SizeX", w), ("SizeY", h), ("OriginalSizeX", w), ("OriginalSizeY", h)] {
        push_prop_tag(&mut out, name(prop), name("IntProperty"), 4);
        out.extend_from_slice(&value.to_le_bytes());
    }
    push_prop_tag(&mut out, name("Format"), name("ByteProperty"), 8);
    push_fname(&mut out, name("EPixelFormat"));
    push_fname(&mut out, name("PF_A8R8G8B8"));
    push_prop_tag(&mut out, name("MipTailBaseIdx"), name("IntProperty"), 4);
    out.extend_from_slice(&0i32.to_le_bytes());
    push_prop_tag(&mut out, name("MipGenSettings"), name("ByteProperty"), 8);
    push_fname(&mut out, name("TextureMipGenSettings"));
    push_fname(&mut out, name("TMGS_NoMipmaps"));
    push_prop_tag(&mut out, name("NeverStream"), name("BoolProperty"), 0);
    out.push(1);
    push_fname(&mut out, name("None"));

    let stored_inline = 0x0001_0000u32;
    for v in [stored_inline, 0, 0, 1] {
        out.extend_from_slice(&v.to_le_bytes()); // empty source art + 1 mip
    }
    for v in [stored_inline, pixels.len() as u32, pixels.len() as u32] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&pixels);
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(cache_tag);
    out.extend_from_slice(&[0u8; 12]);
    out.extend_from_slice(&33i32.to_le_bytes());
    out.extend_from_slice(&[0u8; 4]);
    out.extend_from_slice(&[0xFF; 12]);
    out.extend_from_slice(&[0u8; 4]);
    out
}

// ── Arena Discovery & Channel Detection ──────────────────────────────────────

fn file_map_case_insensitive(cooked_dir: &Path) -> HashMap<String, String> {
    let Ok(entries) = fs::read_dir(cooked_dir) else {
        return HashMap::new();
    };
    entries
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_file() || t.is_symlink()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .map(|n| (n.to_ascii_lowercase(), n))
        .collect()
}

fn known_arena_meta(file: &str) -> Option<(&'static str, &'static str, &'static str, Option<&'static str>)> {
    let low = file.to_ascii_lowercase();
    if let Some(&(f, label)) = FULL_STADIUM_ARENAS.iter().find(|(f, _)| f.to_ascii_lowercase() == low) {
        return Some((f, label, "supported", None));
    }
    if let Some(&(f, label)) = PARTIAL_STADIUM_ARENAS.iter().find(|(f, _)| f.to_ascii_lowercase() == low) {
        return Some((f, label, "partial", None));
    }
    if let Some(&(f, label, reason)) = UNSUPPORTED_STADIUM_ARENAS.iter().find(|(f, _, _)| f.to_ascii_lowercase() == low) {
        return Some((f, label, "unsupported", Some(reason)));
    }
    None
}

fn is_excluded_arena_name(file: &str) -> Option<&'static str> {
    let low = file.to_ascii_lowercase();
    if low == "labs_underpass_p.upk" {
        return Some("Reserved for Workshop maps so custom maps never collide with stadium edits.");
    }
    if low.starts_with("ko_") {
        return Some("Knockout arenas are not supported for stadium recolouring.");
    }
    if low.ends_with(".udk") {
        return Some("Custom Workshop .udk maps are not supported for stadium recolouring.");
    }
    if low == "shattershot_p.upk" {
        return Some("Dropshot has no team lookup textures, turf MICs, or standard boost pad MICs.");
    }
    if low.starts_with("labs_galleon") {
        return Some("Rocket Labs arena does not expose standard stadium colour channels.");
    }
    None
}

fn is_excluded_sublevel(stem_low: &str) -> bool {
    stem_low.ends_with("_sfx")
        || stem_low.ends_with("_audio")
        || stem_low.contains("tutorial")
        || stem_low == "labs_underpass_p"
}

fn discover_sublevels(upk: &UnpackedUpk, disk: &HashMap<String, String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for exp in &upk.exports {
        if !upk.export_class_name(exp).starts_with("LevelStreaming") {
            continue;
        }
        for p in find_export_properties(upk, exp, &upk.file_bytes) {
            if p.name == "PackageName" && p.tag_type == "NameProperty" && p.size >= 4 {
                let abs = exp.serial_offset + p.value_offset;
                if abs + 4 > upk.file_bytes.len() {
                    continue;
                }
                let raw = upk.resolve_name(read_i32_le(&upk.file_bytes, abs));
                let stem_low = raw.trim().to_ascii_lowercase();
                if stem_low.is_empty() || is_excluded_sublevel(&stem_low) {
                    continue;
                }
                let key = format!("{stem_low}.upk");
                if let Some(real_name) = disk.get(&key) {
                    if seen.insert(real_name.to_ascii_lowercase()) {
                        out.push(real_name.clone());
                    }
                }
            }
        }
    }
    out.sort();
    out
}

fn is_grass_turf_mic(full_path: &str) -> bool {
    let low = full_path.to_ascii_lowercase();
    if low.contains("oob") && !low.contains("grass") {
        return false;
    }
    low.contains("grass") || low.contains("turf")
}

fn is_boost_pad_mic(full_path: &str) -> bool {
    let low = full_path.to_ascii_lowercase();
    low.ends_with("pickup_boost.qol.boostpad_glowing_inst")
        || low.ends_with("pickup_boost.qol.boostpad_scroll_inst")
        || (low.contains("boostpad_") && low.contains("_inst"))
}

fn is_team_lookup_name(name: &str, which: u8) -> bool {
    if which == 1 {
        name.eq_ignore_ascii_case("Team1_ColorLookup")
    } else {
        name.eq_ignore_ascii_case("Team2_ColorLookup")
    }
}

fn find_team_lookup_refs(upk: &UnpackedUpk, which: u8) -> Vec<i32> {
    let mut refs = Vec::new();
    for imp in &upk.imports {
        let nm = upk.resolve_name(imp.object_name);
        if is_team_lookup_name(nm, which) {
            refs.push(-imp.index);
        }
    }
    for (idx, exp) in upk.exports.iter().enumerate() {
        let cls = upk.export_class_name(exp);
        if cls == "TeamColorScriptedTexture_TA" && is_team_lookup_name(upk.resolve_name(exp.object_name), which) {
            refs.push((idx + 1) as i32);
        }
    }
    refs
}

fn is_texture_like_ref(upk: &UnpackedUpk, r: i32) -> bool {
    if r == 0 {
        return true;
    }
    if r < 0 {
        let idx = (-r - 1) as usize;
        if let Some(imp) = upk.imports.get(idx) {
            let cls = upk.resolve_name(imp.class_name).to_ascii_lowercase();
            return cls.contains("texture") || cls.contains("rendertarget");
        }
        false
    } else {
        let idx = (r - 1) as usize;
        if let Some(exp) = upk.exports.get(idx) {
            let cls = upk.export_class_name(exp).to_ascii_lowercase();
            return cls.contains("texture") || cls.contains("rendertarget");
        }
        false
    }
}

/// Checks whether `off` (relative to `serial`) lies inside a serialized `TArray<UTexture*>`
/// (`UniformExpressionTextures`) tail of a `Material` or `MaterialInstanceConstant`, preventing
/// accidental modification of GUIDs, floats, or shader parameters.
fn find_uniform_texture_array_offsets(
    upk: &UnpackedUpk,
    serial: &[u8],
    props_end: usize,
    t1_refs: &[i32],
    t2_refs: &[i32],
) -> Vec<(usize, u8)> {
    let mut hits = Vec::new();
    let mut seen = HashSet::new();
    if props_end + 8 > serial.len() {
        return hits;
    }
    let aligned_start = (props_end + 3) & !3;
    // Scan every 4-byte-aligned position after the property stream for a valid TArray<UTexture*>
    // where count is in 1..=64 and every element resolves to a Texture/ScriptedTexture (or null).
    // Prefer exact alignment relative to props_end too (since UE3 serials can end unaligned after BoolProperty!).
    let mut scan_starts = vec![props_end];
    if aligned_start != props_end {
        scan_starts.push(aligned_start);
    }
    for base_mod in 0..4 {
        let s = props_end + ((base_mod + 4 - (props_end % 4)) % 4);
        if !scan_starts.contains(&s) {
            scan_starts.push(s);
        }
    }
    // Check both props_end-aligned (most UE3 MICs/Materials) and 4-byte-aligned positions.
    for start in [props_end, aligned_start] {
        let mut pos = start;
        while pos + 8 <= serial.len() {
            let count = read_i32_le(serial, pos);
            if (1..=64).contains(&count) {
                let n = count as usize;
                let end = pos + 4 + n * 4;
                if end <= serial.len() {
                    let mut all_tex = true;
                    let mut any_nonzero = false;
                    let mut has_team_ref = false;
                    for i in 0..n {
                        let r = read_i32_le(serial, pos + 4 + i * 4);
                        if !is_texture_like_ref(upk, r) {
                            all_tex = false;
                            break;
                        }
                        if r != 0 {
                            any_nonzero = true;
                            if t1_refs.contains(&r) || t2_refs.contains(&r) {
                                has_team_ref = true;
                            }
                        }
                    }
                    if all_tex && any_nonzero && has_team_ref {
                        for i in 0..n {
                            let off = pos + 4 + i * 4;
                            let r = read_i32_le(serial, off);
                            if t1_refs.contains(&r) && seen.insert(off) {
                                hits.push((off, 1));
                            } else if t2_refs.contains(&r) && seen.insert(off) {
                                hits.push((off, 2));
                            }
                        }
                        pos = end;
                        continue;
                    }
                }
            }
            pos += 4;
        }
        if !hits.is_empty() {
            break;
        }
    }
    hits
}

fn scan_upk_channels(upk: &UnpackedUpk) -> StadiumChannelSupport {
    let mut ch = StadiumChannelSupport::default();
    let t1_refs = find_team_lookup_refs(upk, 1);
    let t2_refs = find_team_lookup_refs(upk, 2);

    for (idx, exp) in upk.exports.iter().enumerate() {
        let cls = upk.export_class_name(exp);
        if exp.serial_offset + exp.serial_size > upk.file_bytes.len() {
            continue;
        }
        let ser = &upk.file_bytes[exp.serial_offset..exp.serial_offset + exp.serial_size];
        match cls {
            "MaterialExpressionTextureSampleParameter2D" => {
                if !t1_refs.is_empty() || !t2_refs.is_empty() {
                    if let Some((_, _, props)) = find_props_bounds_extra(upk, &[], ser) {
                        for p in props {
                            if p.name == "Texture" && p.tag_type == "ObjectProperty" && p.size == 4 {
                                let r = read_i32_le(ser, p.value_offset);
                                if t1_refs.contains(&r) { ch.team1 = true; }
                                if t2_refs.contains(&r) { ch.team2 = true; }
                            }
                        }
                    }
                }
            }
            "Material" | "MaterialInstanceConstant" => {
                let fp = upk.full_export_path(idx + 1);
                if let Some((_, props_end, props)) = find_props_bounds_extra(upk, &[], ser) {
                    if cls == "MaterialInstanceConstant" && (!t1_refs.is_empty() || !t2_refs.is_empty()) {
                        if let Some(tpv) = props.iter().find(|p| p.name == "TextureParameterValues" && p.tag_type == "ArrayProperty") {
                            let end = (tpv.value_offset + tpv.size).min(ser.len());
                            if tpv.value_offset + 4 <= end {
                                let cnt = read_i32_le(ser, tpv.value_offset).clamp(0, 64) as usize;
                                let mut cur = tpv.value_offset + 4;
                                for _ in 0..cnt {
                                    let (step, inner, ok) = parse_property_stream(upk, &ser[cur..end], 0);
                                    if !ok || step == 0 { break; }
                                    for ip in inner {
                                        if ip.name == "ParameterValue" && ip.tag_type == "ObjectProperty" && ip.size == 4 {
                                            let r = read_i32_le(ser, cur + ip.value_offset);
                                            if t1_refs.contains(&r) { ch.team1 = true; }
                                            if t2_refs.contains(&r) { ch.team2 = true; }
                                        }
                                    }
                                    cur += step;
                                }
                            }
                        }
                    }
                    if (!t1_refs.is_empty() || !t2_refs.is_empty()) && (!ch.team1 || !ch.team2) {
                        for (_, which) in find_uniform_texture_array_offsets(upk, ser, props_end, &t1_refs, &t2_refs) {
                            if which == 1 { ch.team1 = true; }
                            if which == 2 { ch.team2 = true; }
                        }
                    }
                    if cls == "MaterialInstanceConstant" {
                        let grass = is_grass_turf_mic(&fp);
                        let boost = is_boost_pad_mic(&fp);
                        if grass || boost {
                            if let Some(vpv) = props.iter().find(|p| p.name == "VectorParameterValues" && p.tag_type == "ArrayProperty") {
                                let end = (vpv.value_offset + vpv.size).min(ser.len());
                                if vpv.value_offset + 4 <= end {
                                    let cnt = read_i32_le(ser, vpv.value_offset).clamp(0, 64) as usize;
                                    let mut cur = vpv.value_offset + 4;
                                    for _ in 0..cnt {
                                        let (step, inner, ok) = parse_property_stream(upk, &ser[cur..end], 0);
                                        if !ok || step == 0 { break; }
                                        for ip in inner {
                                            if ip.name == "ParameterName" && ip.size >= 4 {
                                                let pn = upk.resolve_name(read_i32_le(ser, cur + ip.value_offset));
                                                if grass && pn.eq_ignore_ascii_case("LightColor") {
                                                    ch.turf = true;
                                                }
                                                if boost && (pn.eq_ignore_ascii_case("BoostPad_Color") || pn.eq_ignore_ascii_case("BoostPad_ScrollColor")) {
                                                    ch.boost_pads = true;
                                                }
                                            }
                                        }
                                        cur += step;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            c if c.contains("LightComponent") || c == "HeightFogComponent" || c == "ExponentialHeightFogComponent" => {
                if !ch.lighting {
                    for p in find_export_properties(upk, exp, &upk.file_bytes) {
                        if p.struct_name == "Color" && p.size == 4
                            && matches!(p.name.as_str(), "LightColor" | "LightInscatteringColor" | "OppositeLightColor")
                        {
                            ch.lighting = true;
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    ch
}

fn inspect_arena_with_disk(
    cooked_dir: &Path,
    disk: &HashMap<String, String>,
    arena: &str,
) -> StadiumArenaStatus {
    let low = arena.to_ascii_lowercase();
    let real_file = disk.get(&low).cloned().unwrap_or_else(|| arena.to_string());
    let installed = disk.contains_key(&low);
    let known = known_arena_meta(&real_file);
    let label = known.map(|(_, l, _, _)| l.to_string()).unwrap_or_else(|| {
        real_file.strip_suffix(".upk").or_else(|| real_file.strip_suffix(".UPK")).unwrap_or(&real_file).to_string()
    });

    if let Some(reason) = is_excluded_arena_name(&real_file) {
        return StadiumArenaStatus {
            file: real_file,
            label,
            installed,
            support: "unsupported".into(),
            channels: StadiumChannelSupport::default(),
            sublevels: Vec::new(),
            reason: Some(reason.into()),
        };
    }

    if !installed {
        return StadiumArenaStatus {
            file: real_file,
            label,
            installed: false,
            support: "unsupported".into(),
            channels: StadiumChannelSupport::default(),
            sublevels: Vec::new(),
            reason: Some("Arena package is not installed in CookedPCConsole.".into()),
        };
    }

    let path = cooked_dir.join(&real_file);
    let Ok((upk, _)) = unpack_upk_from_disk(&path) else {
        return StadiumArenaStatus {
            file: real_file,
            label,
            installed: true,
            support: "unsupported".into(),
            channels: StadiumChannelSupport::default(),
            sublevels: Vec::new(),
            reason: Some("Arena package could not be unpacked.".into()),
        };
    };

    let sublevels = discover_sublevels(&upk, disk);
    let mut channels = scan_upk_channels(&upk);
    for sub in &sublevels {
        if let Ok((sub_upk, _)) = unpack_upk_from_disk(&cooked_dir.join(sub)) {
            channels.merge(&scan_upk_channels(&sub_upk));
        }
    }

    let has_team = channels.team1 || channels.team2;
    let (support, reason) = if !channels.any() {
        ("unsupported", Some("No stadium colour channels were found in this arena.".to_string()))
    } else if has_team && channels.turf && channels.lighting && channels.boost_pads {
        ("supported", None)
    } else if let Some((_, _, "unsupported", Some(r))) = known {
        ("unsupported", Some(r.to_string()))
    } else {
        let mut missing = Vec::new();
        if !channels.team1 && !channels.team2 { missing.push("team accents"); }
        if !channels.turf { missing.push("turf tint"); }
        if !channels.boost_pads { missing.push("boost pads"); }
        if !channels.lighting { missing.push("lighting/fog"); }
        (
            "partial",
            if missing.is_empty() {
                None
            } else {
                Some(format!("Unavailable in this arena: {}.", missing.join(", ")))
            },
        )
    };

    StadiumArenaStatus {
        file: real_file,
        label,
        installed: true,
        support: support.into(),
        channels,
        sublevels,
        reason,
    }
}

/// Pre-flight inspection of a single arena (reports `supported` / `partial` / `unsupported` without modifying files).
pub fn inspect_stadium_arena(cooked_dir: &Path, arena: &str) -> Result<StadiumArenaStatus, String> {
    let disk = file_map_case_insensitive(cooked_dir);
    Ok(inspect_arena_with_disk(cooked_dir, &disk, arena))
}

/// Pre-flight inspection of all known standard, partial, and explicitly unsupported arenas present (or known) in `cooked_dir`.
pub fn inspect_stadium_arenas(cooked_dir: &Path) -> Vec<StadiumArenaStatus> {
    let disk = file_map_case_insensitive(cooked_dir);
    let mut out = Vec::new();
    for &(file, label) in FULL_STADIUM_ARENAS {
        if disk.contains_key(&file.to_ascii_lowercase()) {
            out.push(inspect_arena_with_disk(cooked_dir, &disk, file));
        } else {
            out.push(StadiumArenaStatus {
                file: file.into(),
                label: label.into(),
                installed: false,
                support: "supported".into(),
                channels: StadiumChannelSupport::default(),
                sublevels: Vec::new(),
                reason: Some("Not installed.".into()),
            });
        }
    }
    for &(file, label) in PARTIAL_STADIUM_ARENAS {
        if disk.contains_key(&file.to_ascii_lowercase()) {
            out.push(inspect_arena_with_disk(cooked_dir, &disk, file));
        } else {
            out.push(StadiumArenaStatus {
                file: file.into(),
                label: label.into(),
                installed: false,
                support: "partial".into(),
                channels: StadiumChannelSupport::default(),
                sublevels: Vec::new(),
                reason: Some("Not installed.".into()),
            });
        }
    }
    for &(file, label, reason) in UNSUPPORTED_STADIUM_ARENAS {
        out.push(StadiumArenaStatus {
            file: file.into(),
            label: label.into(),
            installed: disk.contains_key(&file.to_ascii_lowercase()),
            support: "unsupported".into(),
            channels: StadiumChannelSupport::default(),
            sublevels: Vec::new(),
            reason: Some(reason.into()),
        });
    }
    out
}

// ── Patching Engine ──────────────────────────────────────────────────────────

fn patch_linear_color_preserving_luminance(buf: &mut [u8], abs: usize, rgb: [u8; 3]) {
    if abs + 12 > buf.len() {
        return;
    }
    let cr = read_f32_le(buf, abs).max(0.0);
    let cg = read_f32_le(buf, abs + 4).max(0.0);
    let cb = read_f32_le(buf, abs + 8).max(0.0);
    let orig_peak = if cr.is_finite() && cg.is_finite() && cb.is_finite() {
        cr.max(cg).max(cb).max(0.15)
    } else {
        0.75
    };
    let lin = rgb.map(srgb_u8_to_linear);
    let target_peak = lin[0].max(lin[1]).max(lin[2]);
    if target_peak <= 1e-4 {
        // Pure black stays very dark rather than dividing by zero.
        write_f32_le(buf, abs, 0.0);
        write_f32_le(buf, abs + 4, 0.0);
        write_f32_le(buf, abs + 8, 0.0);
        return;
    }
    let scale = orig_peak / target_peak;
    write_f32_le(buf, abs, lin[0] * scale);
    write_f32_le(buf, abs + 4, lin[1] * scale);
    write_f32_le(buf, abs + 8, lin[2] * scale);
}

fn patch_bgra_color_blend(buf: &mut [u8], abs: usize, tint_rgb: [u8; 3], strength: f32) -> bool {
    if abs + 4 > buf.len() {
        return false;
    }
    let s = strength.clamp(0.15, 1.0);
    let ob = f32::from(buf[abs]);
    let og = f32::from(buf[abs + 1]);
    let or = f32::from(buf[abs + 2]);
    let orig_peak = or.max(og).max(ob);
    if orig_peak < 1.0 {
        return false;
    }
    let tr = f32::from(tint_rgb[0]);
    let tg = f32::from(tint_rgb[1]);
    let tb = f32::from(tint_rgb[2]);
    let t_peak = tr.max(tg).max(tb).max(1.0);
    // Preserve relative brightness of each light/fog component so night maps stay moody and day maps stay exposed.
    let target_r = tr / t_peak * orig_peak;
    let target_g = tg / t_peak * orig_peak;
    let target_b = tb / t_peak * orig_peak;
    let nr = (or + (target_r - or) * s).round().clamp(0.0, 255.0) as u8;
    let ng = (og + (target_g - og) * s).round().clamp(0.0, 255.0) as u8;
    let nb = (ob + (target_b - ob) * s).round().clamp(0.0, 255.0) as u8;
    if nb == buf[abs] && ng == buf[abs + 1] && nr == buf[abs + 2] {
        return false;
    }
    buf[abs] = nb;
    buf[abs + 1] = ng;
    buf[abs + 2] = nr;
    true
}

fn ensure_existing_export(upk: &UnpackedUpk, full_path: &str) -> Option<usize> {
    (0..upk.exports.len()).find(|&i| upk.full_export_path(i + 1).eq_ignore_ascii_case(full_path))
}

#[derive(Default)]
struct FilePatchStats {
    changed: bool,
    team1_refs: usize,
    team2_refs: usize,
    turf_mics: usize,
    boost_mics: usize,
    lights: usize,
    fogs: usize,
}

/// Applies `cfg` to a single UPK file on disk, layering cleanly on top of whatever is currently
/// on disk (e.g., Sky injection) while `write_game_file` preserves the untouched original `.bak`.
fn apply_stadium_to_file(
    target_path: &Path,
    cfg: &StadiumColorsConfig,
    team1_lut: Option<&RgbaImage>,
    team2_lut: Option<&RgbaImage>,
) -> Result<FilePatchStats, String> {
    let (upk, orig_raw) = unpack_upk_from_disk(target_path)?;
    let mut stats = FilePatchStats::default();
    let mut mod_bytes = upk.file_bytes.clone();

    let t1_refs = if team1_lut.is_some() { find_team_lookup_refs(&upk, 1) } else { Vec::new() };
    let t2_refs = if team2_lut.is_some() { find_team_lookup_refs(&upk, 2) } else { Vec::new() };

    // First pass: check whether this UPK actually references Team1 / Team2 lookups before adding LUT exports.
    let mut need_t1 = false;
    let mut need_t2 = false;
    let mut expr_patches: Vec<(usize, u8)> = Vec::new(); // (abs_offset, which)
    let mut tpv_patches: Vec<(usize, u8)> = Vec::new();
    let mut uniform_patches: Vec<(usize, u8)> = Vec::new();

    for (idx, exp) in upk.exports.iter().enumerate() {
        let cls = upk.export_class_name(exp);
        if exp.serial_offset + exp.serial_size > mod_bytes.len() {
            continue;
        }
        let fp = upk.full_export_path(idx + 1);
        // Never touch Sky injection exports.
        if fp.to_ascii_lowercase().starts_with("rlswapper_sky") {
            continue;
        }
        let ser = &upk.file_bytes[exp.serial_offset..exp.serial_offset + exp.serial_size];
        match cls {
            "MaterialExpressionTextureSampleParameter2D" if !t1_refs.is_empty() || !t2_refs.is_empty() => {
                if let Some((_, _, props)) = find_props_bounds_extra(&upk, &[], ser) {
                    for p in props {
                        if p.name == "Texture" && p.tag_type == "ObjectProperty" && p.size == 4 {
                            let abs = exp.serial_offset + p.value_offset;
                            let r = read_i32_le(ser, p.value_offset);
                            if t1_refs.contains(&r) {
                                need_t1 = true;
                                expr_patches.push((abs, 1));
                            } else if t2_refs.contains(&r) {
                                need_t2 = true;
                                expr_patches.push((abs, 2));
                            }
                        }
                    }
                }
            }
            "Material" | "MaterialInstanceConstant" => {
                if let Some((_, props_end, props)) = find_props_bounds_extra(&upk, &[], ser) {
                    // Retarget TextureParameterValues (MIC)
                    if cls == "MaterialInstanceConstant" && (!t1_refs.is_empty() || !t2_refs.is_empty()) {
                        if let Some(tpv) = props.iter().find(|p| p.name == "TextureParameterValues" && p.tag_type == "ArrayProperty") {
                            let end = (tpv.value_offset + tpv.size).min(ser.len());
                            if tpv.value_offset + 4 <= end {
                                let cnt = read_i32_le(ser, tpv.value_offset).clamp(0, 64) as usize;
                                let mut cur = tpv.value_offset + 4;
                                for _ in 0..cnt {
                                    let (step, inner, ok) = parse_property_stream(&upk, &ser[cur..end], 0);
                                    if !ok || step == 0 { break; }
                                    for ip in inner {
                                        if ip.name == "ParameterValue" && ip.tag_type == "ObjectProperty" && ip.size == 4 {
                                            let rel = cur + ip.value_offset;
                                            let r = read_i32_le(ser, rel);
                                            if t1_refs.contains(&r) {
                                                need_t1 = true;
                                                tpv_patches.push((exp.serial_offset + rel, 1));
                                            } else if t2_refs.contains(&r) {
                                                need_t2 = true;
                                                tpv_patches.push((exp.serial_offset + rel, 2));
                                            }
                                        }
                                    }
                                    cur += step;
                                }
                            }
                        }
                    }
                    // Retarget compiled UniformExpressionTextures tail entries
                    if !t1_refs.is_empty() || !t2_refs.is_empty() {
                        for (rel, which) in find_uniform_texture_array_offsets(&upk, ser, props_end, &t1_refs, &t2_refs) {
                            if which == 1 { need_t1 = true; }
                            if which == 2 { need_t2 = true; }
                            uniform_patches.push((exp.serial_offset + rel, which));
                        }
                    }
                    // In-place VectorParameterValues patches (Turf tint & Boost pads)
                    if cls == "MaterialInstanceConstant" && (cfg.turf_tint.is_some() || cfg.boost_pads.is_some()) {
                        let grass = cfg.turf_tint.is_some() && is_grass_turf_mic(&fp);
                        let boost = cfg.boost_pads.is_some() && is_boost_pad_mic(&fp);
                        if grass || boost {
                            let mut grass_hit = false;
                            let mut boost_hit = false;
                            if let Some(vpv) = props.iter().find(|p| p.name == "VectorParameterValues" && p.tag_type == "ArrayProperty") {
                                let end = (vpv.value_offset + vpv.size).min(ser.len());
                                if vpv.value_offset + 4 <= end {
                                    let cnt = read_i32_le(ser, vpv.value_offset).clamp(0, 64) as usize;
                                    let mut cur = vpv.value_offset + 4;
                                    for _ in 0..cnt {
                                        let (step, inner, ok) = parse_property_stream(&upk, &ser[cur..end], 0);
                                        if !ok || step == 0 { break; }
                                        let mut pname = "";
                                        let mut val_rel = None;
                                        for ip in inner {
                                            if ip.name == "ParameterName" && ip.size >= 4 {
                                                pname = upk.resolve_name(read_i32_le(ser, cur + ip.value_offset));
                                            }
                                            if ip.name == "ParameterValue" && ip.struct_name == "LinearColor" && ip.size >= 16 {
                                                val_rel = Some(cur + ip.value_offset);
                                            }
                                        }
                                        if let Some(vr) = val_rel {
                                            let abs = exp.serial_offset + vr;
                                            if grass && pname.eq_ignore_ascii_case("LightColor") {
                                                patch_linear_color_preserving_luminance(&mut mod_bytes, abs, cfg.turf_tint.unwrap());
                                                grass_hit = true;
                                            } else if boost && (pname.eq_ignore_ascii_case("BoostPad_Color") || pname.eq_ignore_ascii_case("BoostPad_ScrollColor")) {
                                                let lin = cfg.boost_pads.unwrap().map(srgb_u8_to_linear);
                                                write_rgb_f32_preserving_hdr(&mut mod_bytes, abs, lin[0], lin[1], lin[2]);
                                                boost_hit = true;
                                            }
                                        }
                                        cur += step;
                                    }
                                }
                            }
                            if grass_hit { stats.turf_mics += 1; }
                            if boost_hit { stats.boost_mics += 1; }
                        }
                    }
                }
            }
            c if cfg.lighting_tint.is_some() && c.contains("LightComponent") => {
                let tint = cfg.lighting_tint.unwrap();
                let mut hit = false;
                for p in find_export_properties(&upk, exp, &mod_bytes) {
                    if p.name == "LightColor" && p.struct_name == "Color" && p.size == 4 {
                        if patch_bgra_color_blend(&mut mod_bytes, exp.serial_offset + p.value_offset, tint, cfg.lighting_strength) {
                            hit = true;
                        }
                    }
                }
                if hit { stats.lights += 1; }
            }
            c if cfg.lighting_tint.is_some() && (c == "HeightFogComponent" || c == "ExponentialHeightFogComponent") => {
                let tint = cfg.lighting_tint.unwrap();
                let mut hit = false;
                for p in find_export_properties(&upk, exp, &mod_bytes) {
                    if p.struct_name == "Color" && p.size == 4
                        && matches!(p.name.as_str(), "LightColor" | "LightInscatteringColor" | "OppositeLightColor")
                    {
                        if patch_bgra_color_blend(&mut mod_bytes, exp.serial_offset + p.value_offset, tint, cfg.lighting_strength) {
                            hit = true;
                        }
                    }
                }
                if hit { stats.fogs += 1; }
            }
            _ => {}
        }
    }

    let any_in_place = stats.turf_mics > 0 || stats.boost_mics > 0 || stats.lights > 0 || stats.fogs > 0;
    if !need_t1 && !need_t2 && !any_in_place {
        return Ok(stats);
    }

    let mut replacements: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut added_exports: Vec<AddedExportSpec> = Vec::new();
    let mut added_imports: Vec<AddedImportSpec> = Vec::new();
    let mut added_names: Vec<String> = Vec::new();

    let mut t1_new_ref: Option<i32> = None;
    let mut t2_new_ref: Option<i32> = None;

    if need_t1 || need_t2 {
        let first_of = |class: &str| upk.exports.iter().position(|e| upk.export_class_name(e) == class);
        let pkg_tmpl_idx = upk
            .exports
            .iter()
            .position(|e| upk.export_class_name(e) == "Package" && e.outer_index == 0 && e.serial_size >= 8);
        let any_asset = ["Texture2D", "MaterialInstanceConstant", "Material", "StaticMesh"]
            .iter()
            .find_map(|c| first_of(c))
            .unwrap_or(0);
        let tex_tmpl_idx = first_of("Texture2D").unwrap_or(any_asset);

        let core_pkg_imp = ensure_import(&upk, &mut added_imports, &mut added_names, "Core", "Package", 0, "Core");
        let engine_pkg_imp = ensure_import(&upk, &mut added_imports, &mut added_names, "Core", "Package", 0, "Engine");
        let pkg_cls_imp = ensure_import(&upk, &mut added_imports, &mut added_names, "Core", "Class", core_pkg_imp, "Package");
        let tex_cls_imp = ensure_import(&upk, &mut added_imports, &mut added_names, "Core", "Class", engine_pkg_imp, "Texture2D");
        let none_i = ensure_name(&upk, &mut added_names, "None");

        let pkg_exp1 = if let Some(existing_pkg) = ensure_existing_export(&upk, STADIUM_PACKAGE_NAME) {
            (existing_pkg + 1) as i32
        } else {
            let pkg_serial = match pkg_tmpl_idx {
                Some(i) => {
                    let e = &upk.exports[i];
                    upk.file_bytes[e.serial_offset..e.serial_offset + e.serial_size].to_vec()
                }
                None => {
                    let mut v = (-1i32).to_le_bytes().to_vec();
                    push_fname(&mut v, none_i);
                    v
                }
            };
            let new_idx1 = (upk.exports.len() + added_exports.len() + 1) as i32;
            added_exports.push(AddedExportSpec {
                name: STADIUM_PACKAGE_NAME.into(),
                template_exp_idx: pkg_tmpl_idx.unwrap_or(tex_tmpl_idx),
                override_class: Some(pkg_cls_imp),
                override_outer: Some(0),
                clear_archetype: true,
                serial_bytes: pkg_serial,
            });
            new_idx1
        };

        if need_t1 {
            if let Some(lut) = team1_lut {
                let ser = build_lut_texture_serial(&upk, &mut added_names, lut, b"RLSwapStadiumT1!");
                let full = format!("{STADIUM_PACKAGE_NAME}.{TEAM1_LUT_NAME}");
                let ref_id = if let Some(existing) = ensure_existing_export(&upk, &full) {
                    replacements.push((existing, ser));
                    (existing + 1) as i32
                } else {
                    let new_idx1 = (upk.exports.len() + added_exports.len() + 1) as i32;
                    added_exports.push(AddedExportSpec {
                        name: TEAM1_LUT_NAME.into(),
                        template_exp_idx: tex_tmpl_idx,
                        override_class: Some(tex_cls_imp),
                        override_outer: Some(pkg_exp1),
                        clear_archetype: true,
                        serial_bytes: ser,
                    });
                    new_idx1
                };
                t1_new_ref = Some(ref_id);
            }
        }

        if need_t2 {
            if let Some(lut) = team2_lut {
                let ser = build_lut_texture_serial(&upk, &mut added_names, lut, b"RLSwapStadiumT2!");
                let full = format!("{STADIUM_PACKAGE_NAME}.{TEAM2_LUT_NAME}");
                let ref_id = if let Some(existing) = ensure_existing_export(&upk, &full) {
                    replacements.push((existing, ser));
                    (existing + 1) as i32
                } else {
                    let new_idx1 = (upk.exports.len() + added_exports.len() + 1) as i32;
                    added_exports.push(AddedExportSpec {
                        name: TEAM2_LUT_NAME.into(),
                        template_exp_idx: tex_tmpl_idx,
                        override_class: Some(tex_cls_imp),
                        override_outer: Some(pkg_exp1),
                        clear_archetype: true,
                        serial_bytes: ser,
                    });
                    new_idx1
                };
                t2_new_ref = Some(ref_id);
            }
        }

        for &(abs, which) in expr_patches.iter().chain(tpv_patches.iter()).chain(uniform_patches.iter()) {
            let new_ref = if which == 1 { t1_new_ref } else { t2_new_ref };
            if let Some(r) = new_ref {
                write_i32_le(&mut mod_bytes, abs, r);
                if which == 1 {
                    stats.team1_refs += 1;
                } else {
                    stats.team2_refs += 1;
                }
            }
        }
    }

    let built = if replacements.is_empty() && added_exports.is_empty() && added_imports.is_empty() && added_names.is_empty() {
        rebuild_upk_selective_chunks_to_vec(&orig_raw, &upk, &mod_bytes, &upk.key)?
    } else {
        rebuild_upk_full_to_vec(
            &orig_raw,
            &upk,
            &mod_bytes,
            &replacements,
            &added_exports,
            &added_imports,
            &added_names,
            &upk.key,
        )?
    };

    verify_written_upk(&built, target_path, None)?;
    write_game_file(target_path, built)?;
    stats.changed = true;
    Ok(stats)
}

/// Applies stadium colours across all supported installed standard arenas (when `cfg.arena == "*"`)
/// or a single chosen arena (plus its non-audio/non-tutorial sublevels).
/// Pre-flight checks run BEFORE any file writes.
pub fn apply_stadium_colors(cooked_dir: &Path, cfg: &StadiumColorsConfig) -> Result<StadiumApplyReport, String> {
    if !cfg.has_any_color() {
        return Ok(StadiumApplyReport::default());
    }
    ensure_rl_closed_for_write(cooked_dir)?;

    let disk = file_map_case_insensitive(cooked_dir);
    let mut report = StadiumApplyReport::default();

    let targets: Vec<StadiumArenaStatus> = if cfg.arena.trim().is_empty() || cfg.arena.trim() == ALL_STADIUM_ARENAS {
        let mut found = Vec::new();
        for &(file, _) in FULL_STADIUM_ARENAS.iter().chain(PARTIAL_STADIUM_ARENAS.iter()) {
            if disk.contains_key(&file.to_ascii_lowercase()) {
                let st = inspect_arena_with_disk(cooked_dir, &disk, file);
                if st.support != "unsupported" {
                    found.push(st);
                } else {
                    report.skipped.push(format!("{}: {}", st.label, st.reason.unwrap_or_else(|| "Unsupported.".into())));
                }
            }
        }
        if found.is_empty() {
            return Err("No supported standard arenas were found in your game folder.".into());
        }
        found
    } else {
        let st = inspect_arena_with_disk(cooked_dir, &disk, cfg.arena.trim());
        if st.support == "unsupported" || !st.installed {
            return Err(format!(
                "{} cannot be recoloured: {}",
                st.label,
                st.reason.unwrap_or_else(|| "Arena is unsupported or missing.".into())
            ));
        }
        vec![st]
    };

    let team1_lut = cfg.blue_team.map(synthesize_team_color_lut);
    let team2_lut = cfg.orange_team.map(synthesize_team_color_lut);

    // Collect unique target files across all selected arenas (persistent + non-audio/non-tutorial sublevels).
    let mut seen_files = HashSet::new();
    let mut arena_file_lists: Vec<(String, Vec<String>)> = Vec::with_capacity(targets.len());
    for st in targets {
        let mut files = Vec::new();
        if seen_files.insert(st.file.to_ascii_lowercase()) {
            files.push(st.file.clone());
        }
        for sub in st.sublevels {
            if seen_files.insert(sub.to_ascii_lowercase()) {
                files.push(sub);
            }
        }
        if !files.is_empty() {
            arena_file_lists.push((st.label, files));
        }
    }

    for (label, files) in arena_file_lists {
        let mut arena_changed = false;
        for f in files {
            let p = cooked_dir.join(&f);
            match apply_stadium_to_file(&p, cfg, team1_lut.as_ref(), team2_lut.as_ref()) {
                Ok(st) => {
                    if st.changed {
                        arena_changed = true;
                        report.files_modified += 1;
                        report.team1_refs_patched += st.team1_refs;
                        report.team2_refs_patched += st.team2_refs;
                        report.turf_mics_patched += st.turf_mics;
                        report.boost_mics_patched += st.boost_mics;
                        report.lights_patched += st.lights;
                        report.fogs_patched += st.fogs;
                    }
                }
                Err(e) => {
                    report.skipped.push(format!("{f}: {e}"));
                }
            }
        }
        if arena_changed {
            report.arenas_modified += 1;
        } else {
            report.skipped.push(format!("{label}: no matching colour parameters changed."));
        }
    }

    if report.files_modified == 0 {
        return Err(
            report
                .skipped
                .into_iter()
                .next()
                .unwrap_or_else(|| "No arena files matched the selected stadium colour channels.".into()),
        );
    }

    clear_rl_texture_cache();
    Ok(report)
}

// ── Offline Visual Comparison Renderer (used by tests/proof) ─────────────────

#[allow(dead_code)]
fn fill_rect(img: &mut RgbaImage, x0: u32, y0: u32, w: u32, h: u32, c: [u8; 4]) {
    let (iw, ih) = img.dimensions();
    for y in y0..y0.saturating_add(h).min(ih) {
        for x in x0..x0.saturating_add(w).min(iw) {
            img.put_pixel(x, y, Rgba(c));
        }
    }
}

#[allow(dead_code)]
fn draw_rect_border(img: &mut RgbaImage, x0: u32, y0: u32, w: u32, h: u32, t: u32, c: [u8; 4]) {
    fill_rect(img, x0, y0, w, t, c);
    fill_rect(img, x0, y0 + h.saturating_sub(t), w, t, c);
    fill_rect(img, x0, y0, t, h, c);
    fill_rect(img, x0 + w.saturating_sub(t), y0, t, h, c);
}

#[allow(dead_code)]
fn read_mic_linear_color(upk: &UnpackedUpk, mic_contains: &str, param_name: &str) -> Option<[f32; 4]> {
    for (idx, exp) in upk.exports.iter().enumerate() {
        if upk.export_class_name(exp) != "MaterialInstanceConstant" {
            continue;
        }
        if !upk.full_export_path(idx + 1).to_ascii_lowercase().contains(mic_contains) {
            continue;
        }
        let ser = &upk.file_bytes[exp.serial_offset..exp.serial_offset + exp.serial_size];
        let Some((_, _, props)) = find_props_bounds_extra(upk, &[], ser) else { continue };
        let Some(vpv) = props.iter().find(|p| p.name == "VectorParameterValues") else { continue };
        let end = (vpv.value_offset + vpv.size).min(ser.len());
        let cnt = read_i32_le(ser, vpv.value_offset).clamp(0, 64) as usize;
        let mut cur = vpv.value_offset + 4;
        for _ in 0..cnt {
            let (step, inner, ok) = parse_property_stream(upk, &ser[cur..end], 0);
            if !ok || step == 0 { break; }
            let mut pn = "";
            let mut val = None;
            for ip in inner {
                if ip.name == "ParameterName" { pn = upk.resolve_name(read_i32_le(ser, cur + ip.value_offset)); }
                if ip.name == "ParameterValue" && ip.size >= 16 {
                    let abs = cur + ip.value_offset;
                    val = Some([read_f32_le(ser, abs), read_f32_le(ser, abs + 4), read_f32_le(ser, abs + 8), read_f32_le(ser, abs + 12)]);
                }
            }
            if pn.eq_ignore_ascii_case(param_name) && val.is_some() {
                return val;
            }
            cur += step;
        }
    }
    None
}

#[allow(dead_code)]
fn read_avg_component_srgb(upk: &UnpackedUpk, class_match: &str, prop_match: &str) -> Option<[u8; 3]> {
    let (mut sr, mut sg, mut sb, mut n) = (0f32, 0f32, 0f32, 0usize);
    for exp in &upk.exports {
        if upk.export_class_name(exp) != class_match {
            continue;
        }
        for p in find_export_properties(upk, exp, &upk.file_bytes) {
            if p.name == prop_match && p.struct_name == "Color" && p.size == 4 {
                let abs = exp.serial_offset + p.value_offset;
                sb += f32::from(upk.file_bytes[abs]);
                sg += f32::from(upk.file_bytes[abs + 1]);
                sr += f32::from(upk.file_bytes[abs + 2]);
                n += 1;
            }
        }
    }
    if n == 0 { return None; }
    Some([
        (sr / n as f32).round().clamp(0.0, 255.0) as u8,
        (sg / n as f32).round().clamp(0.0, 255.0) as u8,
        (sb / n as f32).round().clamp(0.0, 255.0) as u8,
    ])
}

#[allow(dead_code)]
fn linear_to_rgb8(c: [f32; 4]) -> [u8; 3] {
    let peak = c[0].max(c[1]).max(c[2]).max(1.0);
    [
        linear_to_srgb_u8(c[0] / peak),
        linear_to_srgb_u8(c[1] / peak),
        linear_to_srgb_u8(c[2] / peak),
    ]
}

#[allow(dead_code)]
fn blit_scaled(dst: &mut RgbaImage, src: &RgbaImage, x0: u32, y0: u32, w: u32, h: u32) {
    let rs = imageops::resize(src, w, h, FilterType::Nearest);
    for y in 0..h {
        for x in 0..w {
            if x0 + x < dst.width() && y0 + y < dst.height() {
                dst.put_pixel(x0 + x, y0 + y, *rs.get_pixel(x, y));
            }
        }
    }
}

/// Renders a side-by-side before/after PNG directly from decoded original vs modified UPK data.
#[allow(dead_code)]
pub fn render_stadium_before_after_sheet(
    orig_path: &Path,
    mod_path: &Path,
    cooked_dir: &Path,
    out_png: &Path,
) -> Result<(usize, f32), String> {
    let (orig_upk, _) = unpack_upk_from_disk(orig_path)?;
    let (mod_upk, _) = unpack_upk_from_disk(mod_path)?;

    let w = 1280u32;
    let h = 720u32;
    let mut canvas = RgbaImage::from_pixel(w, h, Rgba([14, 15, 20, 255]));

    // Decode actual grass/field pattern texture from the original UPK (fallback procedural mowed stripes).
    let base_turf_tex = (0..orig_upk.exports.len())
        .find(|&i| {
            let p = orig_upk.full_export_path(i + 1).to_ascii_lowercase();
            orig_upk.export_class_name(&orig_upk.exports[i]) == "Texture2D"
                && (p.contains("fieldpattern_classic") || p.contains("groomedgrass"))
        })
        .and_then(|i| decode_texture2d_export(&orig_upk, i, Some(cooked_dir)))
        .unwrap_or_else(|| {
            RgbaImage::from_fn(256, 256, |x, _| {
                let stripe = if (x / 16) % 2 == 0 { 172u8 } else { 150u8 };
                Rgba([stripe / 2, stripe, stripe / 2, 255])
            })
        });

    let orig_t1_lut = synthesize_team_color_lut(STOCK_BLUE_RGB);
    let orig_t2_lut = synthesize_team_color_lut(STOCK_ORANGE_RGB);
    let mod_t1_lut = ensure_existing_export(&mod_upk, &format!("{STADIUM_PACKAGE_NAME}.{TEAM1_LUT_NAME}"))
        .and_then(|i| decode_texture2d_export(&mod_upk, i, None))
        .unwrap_or_else(|| orig_t1_lut.clone());
    let mod_t2_lut = ensure_existing_export(&mod_upk, &format!("{STADIUM_PACKAGE_NAME}.{TEAM2_LUT_NAME}"))
        .and_then(|i| decode_texture2d_export(&mod_upk, i, None))
        .unwrap_or_else(|| orig_t2_lut.clone());

    let draw_panel = |canvas: &mut RgbaImage, ox: u32, title: &str, upk: &UnpackedUpk, t1_lut: &RgbaImage, t2_lut: &RgbaImage| {
        let grass_lc = read_mic_linear_color(upk, "groomedgrass", "LightColor").unwrap_or([0.79, 0.75, 0.62, 1.0]);
        let boost_lc = read_mic_linear_color(upk, "boostpad_glowing_inst", "BoostPad_Color").unwrap_or([1.0, 0.84, 0.80, 1.0]);
        let dir_c = read_avg_component_srgb(upk, "DirectionalLightComponent", "LightColor").unwrap_or([220, 228, 240]);
        let pt_c = read_avg_component_srgb(upk, "PointLightComponent", "LightColor").unwrap_or([220, 228, 240]);
        let fog_c = read_avg_component_srgb(upk, "ExponentialHeightFogComponent", "LightInscatteringColor").unwrap_or([180, 190, 210]);

        let t1_mid = t1_lut.get_pixel(16, 32).0;
        let t2_mid = t2_lut.get_pixel(16, 32).0;
        let boost_rgb = linear_to_rgb8(boost_lc);

        fill_rect(canvas, ox, 18, 608, 684, Rgba([22, 24, 30, 255]).0);
        draw_rect_border(canvas, ox, 18, 608, 684, 2, [fog_c[0], fog_c[1], fog_c[2], 255]);
        draw_text_5x7(canvas, title, ox + 20, 34, 3, Rgba([240, 242, 248, 255]));

        // Mini stadium diagram with tinted real turf texture, team endzone neon trim & boost pad dots.
        let px = ox + 24;
        let py = 74;
        let pw = 560;
        let ph = 280;
        let tinted_turf = RgbaImage::from_fn(pw, ph, |x, y| {
            let sx = (x * base_turf_tex.width() / pw).min(base_turf_tex.width() - 1);
            let sy = (y * base_turf_tex.height() / ph).min(base_turf_tex.height() - 1);
            let src = base_turf_tex.get_pixel(sx, sy).0;
            // Base mowed grass modulation combined with real LightColor linear tint.
            let stripe = if (x / 28) % 2 == 0 { 1.0f32 } else { 0.88f32 };
            let tex_lum = (0.3 * f32::from(src[0]) + 0.59 * f32::from(src[1]) + 0.11 * f32::from(src[2])) / 255.0;
            let base_g = 0.55 + 0.45 * tex_lum;
            Rgba([
                linear_to_srgb_u8(grass_lc[0] * base_g * stripe * 0.55),
                linear_to_srgb_u8(grass_lc[1] * base_g * stripe * 0.72),
                linear_to_srgb_u8(grass_lc[2] * base_g * stripe * 0.45),
                255,
            ])
        });
        blit_scaled(canvas, &tinted_turf, px, py, pw, ph);
        // Team trim walls & goal boxes (Team1 left/blue, Team2 right/orange).
        fill_rect(canvas, px, py, pw / 2, 10, t1_mid);
        fill_rect(canvas, px, py + ph - 10, pw / 2, 10, t1_mid);
        fill_rect(canvas, px, py, 14, ph, t1_mid);
        fill_rect(canvas, px + pw / 2, py, pw / 2, 10, t2_mid);
        fill_rect(canvas, px + pw / 2, py + ph - 10, pw / 2, 10, t2_mid);
        fill_rect(canvas, px + pw - 14, py, 14, ph, t2_mid);
        // Center line
        fill_rect(canvas, px + pw / 2 - 2, py + 10, 4, ph - 20, [240, 240, 245, 200]);
        // 6 full boost pad orbs
        for &(bx, by) in &[(42, 42), (42, ph - 42), (pw / 2, 42), (pw / 2, ph - 42), (pw - 42, 42), (pw - 42, ph - 42)] {
            fill_rect(canvas, px + bx - 9, py + by - 9, 18, 18, [boost_rgb[0], boost_rgb[1], boost_rgb[2], 255]);
            draw_rect_border(canvas, px + bx - 11, py + by - 11, 22, 22, 2, [255, 255, 255, 220]);
        }

        // Decoded 64x64 LUT strips
        draw_text_5x7(canvas, "TEAM 1 LUT", ox + 24, 376, 2, Rgba([200, 205, 215, 255]));
        blit_scaled(canvas, t1_lut, ox + 24, 398, 260, 110);
        draw_rect_border(canvas, ox + 24, 398, 260, 110, 1, [80, 85, 95, 255]);

        draw_text_5x7(canvas, "TEAM 2 LUT", ox + 324, 376, 2, Rgba([200, 205, 215, 255]));
        blit_scaled(canvas, t2_lut, ox + 324, 398, 260, 110);
        draw_rect_border(canvas, ox + 324, 398, 260, 110, 1, [80, 85, 95, 255]);

        // Swatch strip: Turf, Boost, Dir Light, Point Light, Fog
        let swatches: &[(&str, [u8; 3])] = &[
            ("TURF", linear_to_rgb8(grass_lc)),
            ("BOOST", boost_rgb),
            ("DIR", dir_c),
            ("POINT", pt_c),
            ("FOG", fog_c),
        ];
        for (i, &(lbl, rgb)) in swatches.iter().enumerate() {
            let sx = ox + 24 + i as u32 * 114;
            draw_text_5x7(canvas, lbl, sx, 534, 2, Rgba([190, 195, 205, 255]));
            fill_rect(canvas, sx, 556, 98, 68, [rgb[0], rgb[1], rgb[2], 255]);
            draw_rect_border(canvas, sx, 556, 98, 68, 1, [90, 95, 105, 255]);
            let hex = format!("{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
            draw_text_5x7(canvas, &hex, sx + 4, 636, 2, Rgba([220, 224, 232, 255]));
        }
    };

    draw_panel(&mut canvas, 20, "BEFORE STOCK", &orig_upk, &orig_t1_lut, &orig_t2_lut);
    draw_panel(&mut canvas, 652, "AFTER RECOLOUR", &mod_upk, &mod_t1_lut, &mod_t2_lut);

    // Measure pixel difference between the two panels.
    let mut diff_px = 0usize;
    let mut diff_sum = 0f64;
    let total_px = 608usize * 684usize;
    for y in 18..702 {
        for x in 0..608 {
            let a = canvas.get_pixel(20 + x, y).0;
            let b = canvas.get_pixel(652 + x, y).0;
            let d = (i32::from(a[0]) - i32::from(b[0])).abs()
                + (i32::from(a[1]) - i32::from(b[1])).abs()
                + (i32::from(a[2]) - i32::from(b[2])).abs();
            if d > 12 {
                diff_px += 1;
            }
            diff_sum += d as f64 / 3.0;
        }
    }
    if let Some(parent) = out_png.parent() {
        let _ = fs::create_dir_all(parent);
    }
    canvas.save(out_png).map_err(|e| format!("Failed saving PNG {}: {e}", out_png.display()))?;
    Ok((diff_px, (diff_sum / total_px as f64) as f32))
}

#[cfg(test)]
mod stadium_tests {
    use super::*;

    #[test]
    fn lut_has_three_distinct_bands_and_wraps() {
        let lut = synthesize_team_color_lut([0, 229, 255]);
        assert_eq!(lut.dimensions(), (64, 64));
        // Band 0 (y=10): shaded ramp is darker at x=32 than x=0
        let b0_hi = lut.get_pixel(0, 10).0;
        let b0_dk = lut.get_pixel(32, 10).0;
        assert!(b0_hi[1] > b0_dk[1] && b0_hi[2] >= b0_dk[2]);
        // Band 1 (y=32): peak channel pinned to 255
        let b1 = lut.get_pixel(16, 32).0;
        assert_eq!(b1[0].max(b1[1]).max(b1[2]), 255);
        // Band 2 (y=52): neutral grey ramp
        let b2 = lut.get_pixel(16, 52).0;
        assert_eq!(b2[0], b2[1]);
        assert_eq!(b2[1], b2[2]);
        assert!(b2[0] < 10);
        // Pure black stays black on bands 0 & 1
        let blk = synthesize_team_color_lut([0, 0, 0]);
        assert_eq!(blk.get_pixel(16, 10).0, [0, 0, 0, 255]);
        assert_eq!(blk.get_pixel(16, 32).0, [0, 0, 0, 255]);
    }

    #[test]
    fn config_backward_compatibility_and_has_any_color() {
        let empty: StadiumColorsConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(empty.arena, "*");
        assert!(!empty.has_any_color());
        assert!((empty.lighting_strength - 0.55).abs() < 1e-6);

        let full = StadiumColorsConfig {
            arena: "EuroStadium_P.upk".into(),
            blue_team: Some([0, 229, 255]),
            orange_team: None,
            turf_tint: None,
            lighting_tint: None,
            boost_pads: None,
            lighting_strength: 0.7,
        };
        assert!(full.has_any_color());
    }

    #[test]
    fn real_file_roundtrip_sky_coexistence_and_visual_proof() {
        let src_cooked = Path::new("/tmp/ug-sky/all/cooked");
        if !src_cooked.join("EuroStadium_P.upk").is_file() {
            println!("Skipping real-file stadium test: /tmp/ug-sky/all/cooked not present");
            return;
        }
        let work = PathBuf::from("/tmp/ug-stadium-verify");
        let _ = fs::remove_dir_all(&work);
        let cooked = work.join("cooked");
        let hub = work.join("hub");
        fs::create_dir_all(&cooked).unwrap();
        fs::create_dir_all(&hub).unwrap();
        std::env::set_var("RL_SWAPPER_HUB_OVERRIDE", &hub);

        // Copy disposable fixtures (never modify /tmp/ug-sky/all/cooked!)
        let fixture_files = [
            "EuroStadium_P.upk",
            "CS_P.upk",
            "CS_Field.upk",
            "CS_Lights.upk",
            "CS_Grounds.upk",
            "CS_OOB.upk",
            "CS_OOB2.upk",
            "CS_SFX.upk",
            "ShatterShot_P.upk",
            "Labs_Galleon_P.upk",
        ];
        for f in fixture_files {
            if src_cooked.join(f).is_file() {
                fs::copy(src_cooked.join(f), cooked.join(f)).unwrap();
            }
        }

        // 1. Pre-flight unsupported check: 0 files modified.
        let sfx_before = fs::read(cooked.join("ShatterShot_P.upk")).unwrap();
        let shat_status = inspect_stadium_arena(&cooked, "ShatterShot_P.upk").unwrap();
        assert_eq!(shat_status.support, "unsupported");
        let gal_status = inspect_stadium_arena(&cooked, "Labs_Galleon_P.upk").unwrap();
        assert_eq!(gal_status.support, "unsupported");
        let lab_status = inspect_stadium_arena(&cooked, "Labs_Underpass_P.upk").unwrap();
        assert_eq!(lab_status.support, "unsupported");

        let palette = StadiumColorsConfig {
            arena: "ShatterShot_P.upk".into(),
            blue_team: Some([0, 229, 255]),
            orange_team: Some([255, 42, 133]),
            turf_tint: Some([108, 74, 182]),
            lighting_tint: Some([96, 165, 250]),
            boost_pads: Some([124, 255, 58]),
            lighting_strength: 0.65,
        };
        assert!(apply_stadium_colors(&cooked, &palette).is_err());
        assert_eq!(fs::read(cooked.join("ShatterShot_P.upk")).unwrap(), sfx_before);

        // 2. Standalone round-trip on Champions Field (CS_P.upk + dynamic sublevels, excluding CS_SFX.upk).
        let cs_status = inspect_stadium_arena(&cooked, "CS_P.upk").unwrap();
        assert!(!cs_status.sublevels.iter().any(|s| s.eq_ignore_ascii_case("CS_SFX.upk")));
        assert!(cs_status.sublevels.iter().any(|s| s.eq_ignore_ascii_case("CS_Field.upk")));
        let mut cs_cfg = palette.clone();
        cs_cfg.arena = "CS_P.upk".into();
        let cs_rep = apply_stadium_colors(&cooked, &cs_cfg).unwrap();
        assert!(cs_rep.files_modified >= 2, "expected CS_P + sublevels modified: {cs_rep:?}");
        assert!(!bak_path_for(&cooked.join("CS_SFX.upk")).exists(), "CS_SFX must never be modified");

        // 3. Mannfield standalone + visual before/after sheet.
        let euro_orig_bytes = fs::read(src_cooked.join("EuroStadium_P.upk")).unwrap();
        let (orig_upk, _) = unpack_upk_from_disk(&cooked.join("EuroStadium_P.upk")).unwrap();
        let orig_guid = extract_package_guid(&orig_upk.file_bytes);
        let orig_static_meshes = orig_upk.exports.iter().filter(|e| orig_upk.export_class_name(e) == "StaticMesh").count();
        let orig_akbanks = orig_upk.exports.iter().filter(|e| orig_upk.export_class_name(e) == "AkBank").count();

        let mut euro_cfg = palette.clone();
        euro_cfg.arena = "EuroStadium_P.upk".into();
        let euro_rep = apply_stadium_colors(&cooked, &euro_cfg).unwrap();
        println!("EuroStadium standalone report: {euro_rep:?}");
        assert!(euro_rep.team1_refs_patched > 0);
        assert!(euro_rep.team2_refs_patched > 0);
        assert!(euro_rep.turf_mics_patched > 0);
        assert!(euro_rep.boost_mics_patched > 0);
        assert!(euro_rep.lights_patched > 0);
        assert!(euro_rep.fogs_patched > 0);

        let (mod_upk, mod_raw) = unpack_upk_from_disk(&cooked.join("EuroStadium_P.upk")).unwrap();
        verify_written_upk(&mod_raw, &cooked.join("EuroStadium_P.upk"), None).unwrap();
        assert_eq!(extract_package_guid(&mod_upk.file_bytes), orig_guid, "package GUID must be preserved");
        assert_eq!(
            mod_upk.exports.iter().filter(|e| mod_upk.export_class_name(e) == "StaticMesh").count(),
            orig_static_meshes
        );
        assert_eq!(
            mod_upk.exports.iter().filter(|e| mod_upk.export_class_name(e) == "AkBank").count(),
            orig_akbanks
        );
        assert!(ensure_existing_export(&mod_upk, "RLSwapper_Stadium.Team1_Color_D").is_some());
        assert!(ensure_existing_export(&mod_upk, "RLSwapper_Stadium.Team2_Color_D").is_some());

        let sheet_path = work.join("mannfield-before-after.png");
        let (diff_px, mean_diff) = render_stadium_before_after_sheet(
            &src_cooked.join("EuroStadium_P.upk"),
            &cooked.join("EuroStadium_P.upk"),
            src_cooked,
            &sheet_path,
        )
        .unwrap();
        println!("Visual sheet {}: diff_px={diff_px}, mean_diff={mean_diff:.2}", sheet_path.display());
        assert!(diff_px > 50_000, "visual sheet must show clear differences across channels (got {diff_px})");

        // Restore standalone and verify byte-for-byte match.
        assert!(restore_single_package(&cooked.join("EuroStadium_P.upk")));
        assert_eq!(fs::read(cooked.join("EuroStadium_P.upk")).unwrap(), euro_orig_bytes);

        // 4. Combined Sky + Stadium on the same EuroStadium_P.upk copy!
        let sky_img = super::sky::generate_procedural_sky("Aurora Borealis", 256, 128);
        let (sky_done, sky_fail) = super::sky::inject_sky_everywhere(&cooked, &sky_img, 1.15, true).unwrap();
        assert!(sky_done >= 1, "sky failed: {sky_fail:?}");
        let euro_after_sky = cooked.join("EuroStadium_P.upk");
        let (sky_upk, _) = unpack_upk_from_disk(&euro_after_sky).unwrap();
        let sky_brightness_before = sky_upk
            .exports
            .iter()
            .find(|e| sky_upk.export_class_name(e) == "SkyLightComponent")
            .and_then(|e| {
                find_export_properties(&sky_upk, e, &sky_upk.file_bytes)
                    .into_iter()
                    .find(|p| p.name == "Brightness")
                    .map(|p| read_f32_le(&sky_upk.file_bytes, e.serial_offset + p.value_offset))
            });

        let combo_rep = apply_stadium_colors(&cooked, &euro_cfg).unwrap();
        println!("EuroStadium Sky+Stadium report: {combo_rep:?}");
        let (combo_upk, combo_raw) = unpack_upk_from_disk(&euro_after_sky).unwrap();
        verify_written_upk(&combo_raw, &euro_after_sky, None).unwrap();
        assert!(ensure_existing_export(&combo_upk, "RLSwapper_Sky.Sky_MIC").is_some(), "Sky_MIC must remain");
        assert!(ensure_existing_export(&combo_upk, "RLSwapper_Stadium.Team1_Color_D").is_some());
        assert!(ensure_existing_export(&combo_upk, "RLSwapper_Stadium.Team2_Color_D").is_some());
        let sky_brightness_after = combo_upk
            .exports
            .iter()
            .find(|e| combo_upk.export_class_name(e) == "SkyLightComponent")
            .and_then(|e| {
                find_export_properties(&combo_upk, e, &combo_upk.file_bytes)
                    .into_iter()
                    .find(|p| p.name == "Brightness")
                    .map(|p| read_f32_le(&combo_upk.file_bytes, e.serial_offset + p.value_offset))
            });
        assert_eq!(sky_brightness_before, sky_brightness_after, "SkyLightComponent.Brightness must not be modified");

        // Restore Sky+Stadium copy back to pristine original bytes.
        assert!(restore_single_package(&euro_after_sky));
        assert_eq!(fs::read(&euro_after_sky).unwrap(), euro_orig_bytes);

        // Leave mannfield-before-after.png in /tmp/ug-stadium-verify for visual inspection.
        let _ = fs::remove_dir_all(&cooked);
        let _ = fs::remove_dir_all(&hub);
    }
}
