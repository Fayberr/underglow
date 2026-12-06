//! Custom Boost Meter HUD builder (`GFX_Hud_SF.upk`, `GFx_ReplayHud_SF.upk`, `GFX_SpectatorHud_SF.upk`) & live preview.

#[allow(unused_imports)]
use super::*;
#[allow(unused_imports)]
use super::decal_project::*;
#[allow(unused_imports)]
use super::sky::*;
#[allow(unused_imports)]
use super::flags_loading::*;
#[allow(unused_imports)]
use super::ball_presets::*;

// ── Custom Boost Meter Builder ───────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoostLook {
    pub start_rgb: [u8; 3],
    pub end_rgb: [u8; 3],
    pub ring_rgb: [u8; 3],
    pub disc_rgb: [u8; 3],
    pub disc_opacity: f32,
    pub stripes: bool,
    pub shadow: bool,
    pub snow: bool,
    /// Colour of the top segments (boost 81 to 100). Missing (older saved setups) means the same as `end_rgb`. The number's
    /// outline and the BOOST label stay in the team colour (the game's script sets those).
    #[serde(default)]
    pub top_rgb: Option<[u8; 3]>,
}

impl BoostLook {
    /// The colour the top segments get.
    pub fn top_colour(&self) -> [u8; 3] {
        self.top_rgb.unwrap_or(self.end_rgb)
    }
}

impl Default for BoostLook {
    fn default() -> Self {
        Self {
            start_rgb: [56, 189, 248],
            end_rgb: [112, 243, 152],
            ring_rgb: [240, 244, 250],
            disc_rgb: [9, 10, 14],
            disc_opacity: 0.88,
            stripes: true,
            shadow: true,
            snow: false,
            top_rgb: Some([112, 243, 152]),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HudStudioConfig {
    pub preset_name: String,
    pub boost: BoostLook,
}

impl Default for HudStudioConfig {
    fn default() -> Self {
        Self::preset("Cyber Mint")
    }
}

impl HudStudioConfig {
    pub const PRESETS: [&'static str; 6] = [
        "Cyber Mint",
        "OLED Stealth",
        "Solar Gold",
        "Crimson Pulse",
        "Glacier Frost",
        "Violet Synth",
    ];

    pub fn preset(name: &str) -> Self {
        match name {
            "OLED Stealth" => Self {
                preset_name: name.into(),
                boost: BoostLook {
                    start_rgb: [190, 195, 210],
                    end_rgb: [245, 246, 250],
                    ring_rgb: [110, 115, 130],
                    disc_rgb: [5, 5, 7],
                    disc_opacity: 0.94,
                    stripes: false,
                    shadow: true,
                    snow: false,
                    top_rgb: Some([245, 246, 250]),
                },
            },
            "Solar Gold" => Self {
                preset_name: name.into(),
                boost: BoostLook {
                    start_rgb: [245, 158, 11],
                    end_rgb: [253, 224, 71],
                    ring_rgb: [254, 240, 138],
                    disc_rgb: [14, 11, 8],
                    disc_opacity: 0.88,
                    stripes: true,
                    shadow: true,
                    snow: false,
                    top_rgb: Some([253, 224, 71]),
                },
            },
            "Crimson Pulse" => Self {
                preset_name: name.into(),
                boost: BoostLook {
                    start_rgb: [225, 29, 72],
                    end_rgb: [251, 113, 133],
                    ring_rgb: [255, 228, 230],
                    disc_rgb: [15, 8, 11],
                    disc_opacity: 0.90,
                    stripes: true,
                    shadow: true,
                    snow: false,
                    top_rgb: Some([251, 113, 133]),
                },
            },
            "Glacier Frost" => Self {
                preset_name: name.into(),
                boost: BoostLook {
                    start_rgb: [56, 189, 248],
                    end_rgb: [224, 242, 254],
                    ring_rgb: [240, 249, 255],
                    disc_rgb: [8, 15, 26],
                    disc_opacity: 0.85,
                    stripes: false,
                    shadow: true,
                    snow: true,
                    top_rgb: Some([224, 242, 254]),
                },
            },
            "Violet Synth" => Self {
                preset_name: name.into(),
                boost: BoostLook {
                    start_rgb: [139, 92, 246],
                    end_rgb: [236, 72, 153],
                    ring_rgb: [245, 208, 254],
                    disc_rgb: [12, 8, 20],
                    disc_opacity: 0.88,
                    stripes: true,
                    shadow: true,
                    snow: false,
                    top_rgb: Some([236, 72, 153]),
                },
            },
            _ => Self {
                preset_name: "Cyber Mint".into(),
                boost: BoostLook::default(),
            },
        }
    }
}

pub const HUD_PACKAGES: [&str; 3] = [
    "GFX_Hud_SF.upk",
    "GFx_ReplayHud_SF.upk",
    "GFX_SpectatorHud_SF.upk",
];

pub(super) fn pixel_snow_sparkle(x: u32, y: u32) -> f32 {
    let h = (x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263)).wrapping_mul(1274126177);
    if (h & 0x1FF) == 0x155 {
        0.55
    } else {
        0.0
    }
}

fn smooth01(v: f32, a: f32, b: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Soft round snow flakes, sparse, about two pixels across.
fn snow_at(x: u32, y: u32) -> f32 {
    let cell = 9u32;
    let (cx, cy) = (x / cell, y / cell);
    let mut best = 0.0f32;
    for (gx, gy) in [(cx, cy), (cx + 1, cy), (cx, cy + 1), (cx + 1, cy + 1)] {
        let (gx, gy) = (gx.saturating_sub(1), gy.saturating_sub(1));
        let h = (gx.wrapping_mul(374_761_393) ^ gy.wrapping_mul(668_265_263)).wrapping_mul(1_274_126_177);
        if h % 5 != 0 {
            continue;
        }
        let fx = (gx * cell) as f32 + ((h >> 8) % cell) as f32;
        let fy = (gy * cell) as f32 + ((h >> 16) % cell) as f32;
        let d2 = (x as f32 - fx).powi(2) + (y as f32 - fy).powi(2);
        let size = 0.8 + ((h >> 24) % 4) as f32 * 0.35;
        best = best.max((-d2 / (size * size)).exp());
    }
    best
}

fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] as f32 + (b[i] as f32 - a[i] as f32) * t)
}

/// Recolours one of the game's own boost meter pictures. Its shapes, segment gaps, tick marks and soft shadows stay;
/// only the colours change. The fill runs from `start_rgb` at empty (bottom) round the left to `end_rgb` at full (top).
pub(super) fn style_boost_sprite(orig: Option<&RgbaImage>, tint_orig: Option<&RgbaImage>, w: u32, h: u32, role: &str, look: &BoostLook) -> RgbaImage {
    let base = orig
        .map(|im| if im.dimensions() == (w, h) { im.clone() } else { imageops::resize(im, w, h, FilterType::Lanczos3) })
        .unwrap_or_else(|| {
            // Only for tests without game files: a plain ring or disc in the game's layout.
            let (cx, cy, r) = (w as f32 * 0.5, h as f32 * 0.5, w.min(h) as f32 * 0.46);
            RgbaImage::from_fn(w, h, |x, y| {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() / r.max(1.0);
                if role.contains("background") {
                    Rgba([0, 0, 0, if d <= 0.8 { 190 } else { 0 }])
                } else if (0.7..=0.9).contains(&d) {
                    Rgba([240, 230, 200, 230])
                } else {
                    Rgba([0, 0, 0, 0])
                }
            })
        });
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
    let half = w.min(h) as f32 * 0.5;
    let opacity = look.disc_opacity.clamp(0.05, 1.0);
    // The top segments (boost 81 to 100) live in the tintable picture, which the game always paints in the team colour.
    // So we draw them into the fill picture instead (the game draws it exactly as it is) and hide the tintable one.
    // Both pictures are the same size and are cut by the same shapes, so the pixels line up.
    let top_pic = match (tint_orig, role.ends_with("fill")) {
        (Some(im), true) => Some(if im.dimensions() == (w, h) { im.clone() } else { imageops::resize(im, w, h, FilterType::Lanczos3) }),
        _ => None,
    };
    RgbaImage::from_fn(w, h, |x, y| {
        let mut p = base.get_pixel(x, y).0;
        let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
        let mut from_top = false;
        if let Some(tp) = &top_pic {
            let t = tp.get_pixel(x, y).0;
            if dx > 0.0 && dy < 0.0 && t[3] > 0 {
                p = t;
                from_top = true;
            }
        }
        if p[3] == 0 {
            return Rgba([0, 0, 0, 0]);
        }
        let r = (dx * dx + dy * dy).sqrt() / half;
        let [pr, pg, pb, pa] = p.map(f32::from);
        let lum = (0.299 * pr + 0.587 * pg + 0.114 * pb) / 255.0;
        let sat = (pr.max(pg).max(pb) - pr.min(pg).min(pb)) / pr.max(pg).max(pb).max(1.0);
        let snow = if look.snow { snow_at(x, y) } else { 0.0 };
        let out = |c: [f32; 3], a: f32| {
            let c = c.map(|v| v + (255.0 - v) * snow * 0.85);
            let a = a.max(snow * 230.0 * (a / 255.0).sqrt());
            Rgba([c[0].clamp(0.0, 255.0) as u8, c[1].clamp(0.0, 255.0) as u8, c[2].clamp(0.0, 255.0) as u8, a.clamp(0.0, 255.0) as u8])
        };
        if role.contains("glow") {
            // The soft shadow under the meter.
            return out(look.disc_rgb.map(|v| v as f32 * 0.5), if look.shadow { pa } else { 0.0 });
        }
        if role.contains("background") {
            if lum > 0.08 {
                // Tick marks and the thin outline ring.
                let c = look.ring_rgb.map(|v| v as f32 * (0.55 + 0.9 * lum).min(1.2));
                return out(c, pa);
            }
            // The disc: the chosen colour, a touch lighter towards the top, and its soft edge as the shadow.
            let lift = 1.0 + 0.10 * (-dy / half).clamp(-1.0, 1.0);
            let c = look.disc_rgb.map(|v| (v as f32 * lift + 3.0 * (1.0 - r)).min(255.0));
            let edge = r > 0.72;
            let a = if edge && !look.shadow { pa * (1.0 - smooth01(r, 0.72, 0.8)) } else { pa };
            return out(c, (a / 191.0 * 255.0 * opacity).min(255.0));
        }
        if role.contains("tintable") {
            // Hidden: the fill picture draws the top segments (see above).
            return Rgba([0, 0, 0, 0]);
        }
        // Fill pieces. Where along the arc: bottom 0, left 0.5, top 1.
        let ang = dy.atan2(dx).to_degrees();
        let t = if (90.0..=180.0).contains(&ang) {
            (ang - 90.0) / 180.0
        } else if ang <= -90.0 {
            (ang + 270.0) / 180.0
        } else if ang > 0.0 {
            0.0
        } else {
            1.0
        };
        let grad = if from_top { look.top_colour().map(f32::from) } else { lerp_rgb(look.start_rgb, look.end_rgb, t) };
        if !from_top && sat < 0.12 && lum > 0.85 && role.ends_with("fill") && !(0.66..=0.9).contains(&r) {
            // The thin white line and end caps drawn with the fill.
            return out(look.ring_rgb.map(f32::from), pa);
        }
        if pa < 140.0 || lum < 0.12 {
            // The glow around the segments, and the dark shading under the tinted ones.
            let glow = if lum < 0.12 { look.disc_rgb.map(f32::from) } else { grad };
            return out(glow, pa);
        }
        // Segments: the colour, with the original shading and a bright edge facing the centre.
        let shade = (lum / 0.82).clamp(0.55, 1.25);
        let mut c = grad.map(|v| if shade <= 1.0 { v * shade } else { v + (255.0 - v) * (shade - 1.0) * 0.8 });
        let inner = 1.0 - smooth01(r, 0.70, 0.76);
        c = c.map(|v| v + (255.0 - v) * inner * 0.35);
        if look.stripes {
            // A fine diagonal sheen across the segments.
            let wave = 0.5 + 0.5 * ((x as f32 + y as f32) * std::f32::consts::TAU / 7.0).sin();
            c = c.map(|v| v * (1.0 - 0.12 * wave));
        }
        out(c, pa)
    })
}

/// The game's meter put together from the styled pieces, at `amount` (boost 0 to 1), for checking the look. The fill picture
/// covers boost 0 to 80 from the bottom up to the top, then 81 to 100 from the top round to the right.
pub fn compose_boost_meter(pieces: &[(String, RgbaImage)], amount: f32, size: u32) -> RgbaImage {
    let mut canvas = RgbaImage::from_pixel(size, size, Rgba([0, 0, 0, 0]));
    let find = |n: &str| pieces.iter().find(|(k, _)| k == n).map(|(_, im)| imageops::resize(im, size, size, FilterType::Triangle));
    let c = size as f32 * 0.5;
    for name in ["boostmeter_glow", "boostmeter_background", "boostmeter_fill"] {
        let Some(mut im) = find(name) else { continue };
        if name == "boostmeter_fill" {
            let ang_at = |x: u32, y: u32| (y as f32 + 0.5 - c).atan2(x as f32 + 0.5 - c).to_degrees();
            let radius = |x: u32, y: u32| (((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt()) / c;
            // The top segments are drawn into this picture's upper right (ring of the segments): span of those pixels.
            let upper_right = |a: f32| a > -90.0 && a < 0.0;
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for (x, y, p) in im.enumerate_pixels() {
                let (a, r) = (ang_at(x, y), radius(x, y));
                if p.0[3] > 20 && upper_right(a) && (0.55..0.95).contains(&r) {
                    lo = lo.min(a);
                    hi = hi.max(a);
                }
            }
            let reach = ((amount - 0.8) / 0.2).clamp(0.0, 1.0);
            for (x, y, p) in im.enumerate_pixels_mut() {
                let (ang, r) = (ang_at(x, y), radius(x, y));
                // Along the arc: bottom 0, left 0.5, top 1 (that is boost 80).
                let t = if (90.0..=180.0).contains(&ang) { (ang - 90.0) / 180.0 } else if ang <= -90.0 { (ang + 270.0) / 180.0 } else { 2.0 };
                let shown = if t <= 1.0 {
                    t * 0.8 <= amount
                } else if upper_right(ang) && (0.55..0.95).contains(&r) {
                    amount > 0.8 && hi > lo && (ang - lo) / (hi - lo) <= reach + 1e-4
                } else {
                    // The end cap line of a full meter.
                    amount >= 0.995
                };
                if !shown && r > 0.4 {
                    p.0[3] = 0;
                }
            }
        }
        imageops::overlay(&mut canvas, &im, 0, 0);
    }
    canvas
}

/// Renders a crisp 2D preview of the custom radial Boost Meter on a dark OLED canvas.
pub fn render_hud_live_preview(cfg: &HudStudioConfig, width: u32, height: u32) -> RgbaImage {
    let w = width.max(320);
    let h = height.max(180);
    let mut canvas = RgbaImage::from_fn(w, h, |x, y| {
        let fx = x as f32 / w as f32;
        let fy = y as f32 / h as f32;
        let r = (6.0 + 10.0 * (1.0 - fy) + 4.0 * fx) as u8;
        let g = (8.0 + 12.0 * (1.0 - fy)) as u8;
        let b = (14.0 + 16.0 * (1.0 - fy)) as u8;
        Rgba([r, g, b, 255])
    });

    // Centered radial Boost Meter preview
    let rad = (h as f32 * 0.37).clamp(52.0, 96.0);
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let x0 = (cx - rad - 10.0).max(0.0) as u32;
    let x1 = (cx + rad + 10.0).min((w - 1) as f32) as u32;
    let y0 = (cy - rad - 10.0).max(0.0) as u32;
    let y1 = (cy + rad + 10.0).min((h - 1) as f32) as u32;

    for y in y0..=y1 {
        for x in x0..=x1 {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let d = (dx * dx + dy * dy).sqrt() / rad;
            if d > 1.08 {
                continue;
            }
            let angle_deg = dy.atan2(dx).to_degrees();
            let dst = canvas.get_pixel(x, y).0;
            let stripe = if cfg.boost.stripes && ((x + y) / 5) % 2 == 0 { 0.88 } else { 1.0 };
            let snow = if cfg.boost.snow { pixel_snow_sparkle(x, y) } else { 0.0 };

            if d <= 0.74 {
                let a = cfg.boost.disc_opacity.clamp(0.10, 1.0);
                canvas.put_pixel(
                    x,
                    y,
                    Rgba([
                        (cfg.boost.disc_rgb[0] as f32 * stripe * a + dst[0] as f32 * (1.0 - a) + snow * 180.0)
                            .clamp(0.0, 255.0) as u8,
                        (cfg.boost.disc_rgb[1] as f32 * stripe * a + dst[1] as f32 * (1.0 - a) + snow * 200.0)
                            .clamp(0.0, 255.0) as u8,
                        (cfg.boost.disc_rgb[2] as f32 * stripe * a + dst[2] as f32 * (1.0 - a) + snow * 230.0)
                            .clamp(0.0, 255.0) as u8,
                        255,
                    ]),
                );
            } else if d <= 0.95 {
                let in_arc = !(105.0..=165.0).contains(&angle_deg);
                let col = if in_arc {
                    let t = ((dx / rad) * 0.5 + 0.5).clamp(0.0, 1.0);
                    [
                        (cfg.boost.start_rgb[0] as f32 * (1.0 - t) + cfg.boost.end_rgb[0] as f32 * t) as u8,
                        (cfg.boost.start_rgb[1] as f32 * (1.0 - t) + cfg.boost.end_rgb[1] as f32 * t) as u8,
                        (cfg.boost.start_rgb[2] as f32 * (1.0 - t) + cfg.boost.end_rgb[2] as f32 * t) as u8,
                    ]
                } else {
                    [30, 34, 44]
                };
                canvas.put_pixel(
                    x,
                    y,
                    Rgba([
                        (col[0] as f32 * stripe + snow * 180.0).clamp(0.0, 255.0) as u8,
                        (col[1] as f32 * stripe + snow * 200.0).clamp(0.0, 255.0) as u8,
                        (col[2] as f32 * stripe + snow * 230.0).clamp(0.0, 255.0) as u8,
                        255,
                    ]),
                );
            } else if d <= 1.02 {
                canvas.put_pixel(
                    x,
                    y,
                    Rgba([cfg.boost.ring_rgb[0], cfg.boost.ring_rgb[1], cfg.boost.ring_rgb[2], 255]),
                );
            }
        }
    }

    draw_text_5x7(
        &mut canvas,
        "100",
        (cx as i32 - 26).max(0) as u32,
        (cy as i32 - 14).max(0) as u32,
        3,
        Rgba([cfg.boost.end_rgb[0], cfg.boost.end_rgb[1], cfg.boost.end_rgb[2], 255]),
    );
    draw_text_5x7(
        &mut canvas,
        "BOOST",
        (cx as i32 - 15).max(0) as u32,
        (cy as i32 + 16).max(0) as u32,
        1,
        Rgba([180, 186, 204, 255]),
    );

    canvas
}

pub(super) fn read_tex2d_native_dims(upk: &UnpackedUpk, exp_idx: usize) -> (u32, u32) {
    if let Some((sx, sy, _, _)) = inspect_texture2d_meta(upk, exp_idx) {
        if sx >= 4 && sy >= 4 {
            return (sx, sy);
        }
    }
    let exp = &upk.exports[exp_idx];
    let props = find_export_properties(upk, exp, &upk.file_bytes);
    let mut sx = 256u32;
    let mut sy = 256u32;
    for p in props {
        if p.name == "SizeX" && p.size == 4 {
            sx = read_i32_le(&upk.file_bytes, exp.serial_offset + p.value_offset).clamp(4, 4096) as u32;
        } else if p.name == "SizeY" && p.size == 4 {
            sy = read_i32_le(&upk.file_bytes, exp.serial_offset + p.value_offset).clamp(4, 4096) as u32;
        }
    }
    (sx, sy)
}

/// Applies the custom Boost Meter across `GFX_Hud_SF.upk`, `GFx_ReplayHud_SF.upk`, and
/// `GFX_SpectatorHud_SF.upk` by rewriting each `BoostMeter_*` Scaleform UI texture's single
/// inline mip **in-place** at its exact native dimensions. Also restores any legacy scoreboard
/// edits (`GFX_HudMatchInfo_SF.upk`, `Startup.upk`, or `GameInfo_*_SF.upk` scorebug exports)
/// back to clean vanilla.
pub fn build_custom_hud(cooked_dir: &Path, cfg: &HudStudioConfig) -> Result<(String, Vec<String>), String> {
    ensure_rl_closed_for_write(cooked_dir)?;

    // Clean up any leftover scoreboard modifications from earlier versions so the scoreboard stays vanilla.
    let _ = restore_legacy_scoreboard_packages(cooked_dir);

    let mut modified_pkgs = Vec::new();
    let mut total_sprites = 0usize;

    for &pkg_name in &HUD_PACKAGES {
        let pkg_path = cooked_dir.join(pkg_name);
        if !pkg_path.is_file() {
            continue;
        }
        let bak = bak_path_for(&pkg_path);
        let pristine = if bak.is_file() { bak.clone() } else { pkg_path.clone() };
        let (upk, orig_raw) = unpack_upk_from_disk(&pristine)?;
        let mut mod_bytes = upk.file_bytes.clone();
        let mut replacements = Vec::new();
        let mut added_names = Vec::new();
        let mut pkg_hits = 0usize;
        // The game's tintable picture, needed to draw the top segments into the fill picture.
        let tint_orig = upk.exports.iter().enumerate().find_map(|(i, e)| {
            (upk.export_class_name(e) == "Texture2D" && upk.resolve_name(e.object_name).eq_ignore_ascii_case("boostmeter_filltintableportion"))
                .then(|| decode_texture2d_export(&upk, i, Some(cooked_dir)))
                .flatten()
        });

        for (idx, exp) in upk.exports.iter().enumerate() {
            if upk.export_class_name(exp) != "Texture2D" {
                continue;
            }
            let obj_low = upk.resolve_name(exp.object_name).to_lowercase();
            if matches!(
                obj_low.as_str(),
                "boostmeter_background"
                    | "boostmeter_fill"
                    | "boostmeter_filltintableportion"
                    | "boostmeter_glow"
            ) {
                let (tw, th) = read_tex2d_native_dims(&upk, idx);
                let orig_im = decode_texture2d_export(&upk, idx, Some(cooked_dir));
                let styled = style_boost_sprite(orig_im.as_ref(), tint_orig.as_ref(), tw, th, &obj_low, &cfg.boost);
                if patch_single_inline_mip_in_place(&upk, idx, &mut mod_bytes, &styled).is_ok() {
                    pkg_hits += 1;
                } else {
                    let orig_ser = &upk.file_bytes[exp.serial_offset..exp.serial_offset + exp.serial_size];
                    let (new_ser, _, _) = build_single_mip_texture2d_serial_with_names(
                        &upk,
                        orig_ser,
                        &styled,
                        tw,
                        th,
                        true,
                        &mut added_names,
                    )?;
                    replacements.push((idx, new_ser));
                    pkg_hits += 1;
                }
            }
        }

        if pkg_hits > 0 {
            let built = if replacements.is_empty() {
                rebuild_upk_selective_chunks_to_vec(&orig_raw, &upk, &mod_bytes, &upk.key)?
            } else {
                rebuild_upk_with_mod_resized_added_and_names_to_vec(
                    &orig_raw,
                    &upk,
                    &mod_bytes,
                    &replacements,
                    &[],
                    &added_names,
                    &upk.key,
                )?
            };
            verify_written_upk(&built, &pkg_path, None)?;
            ensure_pristine_before_swap(&pkg_path)?;
            fs::write(&pkg_path, built).map_err(|e| e.to_string())?;
            modified_pkgs.push(pkg_name.to_string());
            total_sprites += pkg_hits;
        }
    }

    if modified_pkgs.is_empty() {
        return Err("Boost Meter packages (GFX_Hud_SF.upk) not found in CookedPCConsole.".into());
    }
    clear_rl_texture_cache();
    Ok((
        format!(
            "Applied '{}' Boost Meter ({} sprites across {} packages)",
            cfg.preset_name,
            total_sprites,
            modified_pkgs.len()
        ),
        modified_pkgs,
    ))
}

fn is_legacy_scorebug_tex(obj_low: &str) -> bool {
    matches!(
        obj_low,
        "matchtimer_background"
            | "matchtimer_captionbackground"
            | "matchtimer_safezoneborder"
            | "teamscoreview_background"
            | "teamscoreview_glow"
            | "teamscoreview_div"
            | "teamname_background"
            | "highlight_center_scoreboard"
            | "highlight_side_scoreboard"
    )
}

/// Restores any legacy scoreboard edits (`GFX_HudMatchInfo_SF.upk`, `Startup.upk`, and embedded
/// scorebug exports inside `GameInfo_*_SF.upk`) back to vanilla while preserving Custom Balls.
fn restore_legacy_scoreboard_packages(cooked_dir: &Path) -> Vec<String> {
    let mut cleared = Vec::new();
    for pkg in ["GFX_HudMatchInfo_SF.upk", "Startup.upk"] {
        if restore_single_package(&cooked_dir.join(pkg)) {
            cleared.push(pkg.to_string());
        }
    }
    let gi_paths: Vec<std::path::PathBuf> = fs::read_dir(cooked_dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|de| de.path()))
        .filter(|p| {
            if !p.is_file() {
                return false;
            }
            let Some(nm) = p.file_name().and_then(|s| s.to_str()) else {
                return false;
            };
            let low = nm.to_ascii_lowercase();
            low.starts_with("gameinfo_") && low.ends_with("_sf.upk") && bak_path_for(p).is_file()
        })
        .collect();

    let gi_cleared: Vec<String> = gi_paths
        .par_iter()
        .filter_map(|pkg_path| {
            let bak = bak_path_for(pkg_path);
            let fname = pkg_path.file_name()?.to_str()?.to_string();
            let (upk, orig_raw) = unpack_upk_from_disk(pkg_path).ok()?;
            let targets: Vec<(usize, String)> = upk
                .exports
                .iter()
                .enumerate()
                .filter_map(|(idx, exp)| {
                    if upk.export_class_name(exp) != "Texture2D" {
                        return None;
                    }
                    let fp_low = upk.full_export_path(idx + 1).to_ascii_lowercase();
                    if !fp_low.starts_with("gfx_hudmatchinfo.") {
                        return None;
                    }
                    let obj_low = upk.resolve_name(exp.object_name).to_ascii_lowercase();
                    is_legacy_scorebug_tex(&obj_low).then_some((idx, fp_low))
                })
                .collect();
            if targets.is_empty() {
                return None;
            }
            let (bak_upk, _) = unpack_upk_from_disk(&bak).ok()?;
            let mut mod_bytes = upk.file_bytes.clone();
            let mut restored_any = false;
            for (idx, fp_low) in targets {
                let Some(bak_idx) = bak_upk.exports.iter().enumerate().position(|(bi, be)| {
                    bak_upk.export_class_name(be) == "Texture2D"
                        && bak_upk.full_export_path(bi + 1).eq_ignore_ascii_case(&fp_low)
                }) else {
                    continue;
                };
                let exp = &upk.exports[idx];
                let bak_exp = &bak_upk.exports[bak_idx];
                if exp.serial_size == bak_exp.serial_size
                    && exp.serial_offset + exp.serial_size <= mod_bytes.len()
                    && bak_exp.serial_offset + bak_exp.serial_size <= bak_upk.file_bytes.len()
                {
                    let dst = &mut mod_bytes[exp.serial_offset..exp.serial_offset + exp.serial_size];
                    let src = &bak_upk.file_bytes[bak_exp.serial_offset..bak_exp.serial_offset + bak_exp.serial_size];
                    if dst != src {
                        dst.copy_from_slice(src);
                        restored_any = true;
                    }
                }
            }
            if !restored_any {
                return None;
            }
            let built = rebuild_upk_selective_chunks_to_vec(&orig_raw, &upk, &mod_bytes, &upk.key).ok()?;
            verify_written_upk(&built, pkg_path, None).ok()?;
            fs::write(pkg_path, built).ok()?;
            Some(fname)
        })
        .collect();
    cleared.extend(gi_cleared);
    cleared
}

pub fn reset_custom_hud(cooked_dir: &Path) -> Vec<String> {
    if ensure_rl_closed_for_write(cooked_dir).is_err() {
        return Vec::new();
    }
    let mut cleared = Vec::new();
    for pkg in HUD_PACKAGES {
        if restore_single_package(&cooked_dir.join(pkg)) {
            cleared.push(pkg.to_string());
        }
    }
    cleared.extend(restore_legacy_scoreboard_packages(cooked_dir));
    clear_rl_texture_cache();
    cleared
}

/// For previews outside this crate.
pub fn style_boost_sprite_pub(orig: Option<&RgbaImage>, tint_orig: Option<&RgbaImage>, w: u32, h: u32, role: &str, look: &BoostLook) -> RgbaImage {
    style_boost_sprite(orig, tint_orig, w, h, role, look)
}

const METER_PIECES: [&str; 4] = ["boostmeter_background", "boostmeter_fill", "boostmeter_filltintableportion", "boostmeter_glow"];

/// The game's own meter pieces, read once from the untouched HUD package.
static METER_ORIGINALS: std::sync::Mutex<Option<(std::path::PathBuf, Vec<(String, RgbaImage)>)>> = std::sync::Mutex::new(None);

fn meter_originals(cooked_dir: &Path) -> Option<Vec<(String, RgbaImage)>> {
    if let Ok(g) = METER_ORIGINALS.lock() {
        if let Some((dir, pieces)) = g.as_ref() {
            if dir == cooked_dir {
                return Some(pieces.clone());
            }
        }
    }
    let pkg = cooked_dir.join("GFX_Hud_SF.upk");
    let src = [vault_backup_path(&pkg), bak_path_for(&pkg), pkg.clone()].into_iter().find(|p| p.is_file())?;
    let (upk, _) = unpack_upk_from_disk(&src).ok()?;
    let mut pieces = Vec::new();
    for (idx, exp) in upk.exports.iter().enumerate() {
        let name = upk.resolve_name(exp.object_name).to_lowercase();
        if upk.export_class_name(exp) == "Texture2D" && METER_PIECES.contains(&name.as_str()) {
            if let Some(im) = decode_texture2d_export(&upk, idx, Some(cooked_dir)) {
                pieces.push((name, im));
            }
        }
    }
    if pieces.len() < 2 {
        return None;
    }
    if let Ok(mut g) = METER_ORIGINALS.lock() {
        *g = Some((cooked_dir.to_path_buf(), pieces.clone()));
    }
    Some(pieces)
}

/// The meter as the game will draw it with `look`, at `fill` (0 to 1), from the player's own game files.
pub fn render_boost_meter_preview(cooked_dir: &Path, look: &BoostLook, fill: f32, size: u32) -> Option<RgbaImage> {
    let originals = meter_originals(cooked_dir)?;
    let tint = originals.iter().find(|(n, _)| n.ends_with("filltintableportion")).map(|(_, im)| im.clone());
    let styled: Vec<(String, RgbaImage)> = originals
        .into_iter()
        .map(|(n, im)| {
            let (w, h) = im.dimensions();
            let s = style_boost_sprite(Some(&im), tint.as_ref(), w, h, &n, look);
            (n, s)
        })
        .collect();
    Some(compose_boost_meter(&styled, fill.clamp(0.0, 1.0), size))
}

#[cfg(test)]
mod look_tests {
    use super::*;

    #[test]
    fn a_setup_without_a_top_colour_uses_fill_end() {
        // Saved before the full boost colour existed.
        let look: BoostLook = serde_json::from_str(
            r#"{"start_rgb":[1,2,3],"end_rgb":[4,5,6],"ring_rgb":[0,0,0],"disc_rgb":[0,0,0],"disc_opacity":0.5,"stripes":false,"shadow":false,"snow":false}"#,
        )
        .unwrap();
        assert_eq!(look.top_rgb, None);
        assert_eq!(look.top_colour(), [4, 5, 6]);
        let chosen = BoostLook { top_rgb: Some([9, 8, 7]), ..look };
        assert_eq!(chosen.top_colour(), [9, 8, 7]);
    }

    /// A fill picture with only a left half and a tintable picture with segments in the upper right, like the game's.
    fn pictures() -> (RgbaImage, RgbaImage) {
        let fill = RgbaImage::from_fn(256, 256, |x, y| if x < 100 && (80..180).contains(&y) { Rgba([240, 190, 90, 255]) } else { Rgba([0, 0, 0, 0]) });
        let tint = RgbaImage::from_fn(256, 256, |x, y| if (150..210).contains(&x) && (30..80).contains(&y) { Rgba([236, 235, 236, 255]) } else { Rgba([0, 0, 0, 0]) });
        (fill, tint)
    }

    #[test]
    fn top_segments_are_drawn_into_the_fill_picture_in_the_chosen_colour() {
        let (fill, tint) = pictures();
        let look = BoostLook { top_rgb: Some([255, 0, 0]), ..BoostLook::default() };
        let out = style_boost_sprite(Some(&fill), Some(&tint), 256, 256, "boostmeter_fill", &look);
        let seg = out.get_pixel(180, 50).0;
        assert_eq!(seg[3], 255, "the segment is opaque");
        assert!(seg[0] > 200 && seg[1] < 90 && seg[2] < 90, "segment is red, got {seg:?}");
        // The left side keeps the gradient colours, not the top colour.
        let left = out.get_pixel(50, 130).0;
        assert!(left[3] > 0 && !(left[0] > 200 && left[1] < 90 && left[2] < 90), "left side is not the top colour: {left:?}");
        // Nothing appears where neither picture has anything.
        assert_eq!(out.get_pixel(200, 200).0[3], 0);
    }

    #[test]
    fn the_team_coloured_picture_is_always_hidden() {
        let (_, tint) = pictures();
        for top in [None, Some([255, 0, 0])] {
            let look = BoostLook { top_rgb: top, ..BoostLook::default() };
            let out = style_boost_sprite(Some(&tint), Some(&tint), 256, 256, "boostmeter_filltintableportion", &look);
            assert!(out.pixels().all(|p| p.0[3] == 0));
        }
    }
}
