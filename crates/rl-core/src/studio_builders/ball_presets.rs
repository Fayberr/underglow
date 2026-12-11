//! Multi-mode Custom Ball builder & UV-aligned Quick Style presets.

#[allow(unused_imports)]
use super::*;
#[allow(unused_imports)]
use super::decal_project::*;
#[allow(unused_imports)]
use super::hud::*;
#[allow(unused_imports)]
use super::sky::*;
#[allow(unused_imports)]
use super::flags_loading::*;

// ── 5. Multi-Mode Custom Ball (`GameInfo_Soccar_SF.upk` + `Mutators_SF.upk` + All Modes) ──

pub const BUILTIN_BALL_LOOKS: [&str; 7] = [
    "High-Contrast Pro",
    "OLED Stealth",
    "Cyber Mint",
    "Solar Gold",
    "Crimson Core",
    "Hyper Violet",
    "Glacier White",
];

pub(super) static VANILLA_BALL_CACHE: std::sync::Mutex<Option<(std::path::PathBuf, RgbaImage)>> =
    std::sync::Mutex::new(None);

/// Extracts the pristine vanilla `Ball_Default00_D` texture (from `.bak`/vault if modified, else live).
pub fn load_pristine_vanilla_ball_1024(cooked_dir: &Path) -> Option<RgbaImage> {
    if let Ok(guard) = VANILLA_BALL_CACHE.lock() {
        if let Some((ref p, ref im)) = *guard {
            if p == cooked_dir {
                return Some(im.clone());
            }
        }
    }
    let soc_path = cooked_dir.join("GameInfo_Soccar_SF.upk");
    let vpath = vault_backup_path(&soc_path);
    let bpath = bak_path_for(&soc_path);
    let src = if vpath.is_file() {
        vpath
    } else if bpath.is_file() {
        bpath
    } else if soc_path.is_file() {
        soc_path
    } else {
        return None;
    };
    let (upk, _) = unpack_upk_from_disk(&src).ok()?;
    let idx = upk.exports.iter().position(|e| {
        upk.export_class_name(e) == "Texture2D"
            && upk
                .full_export_path(e.index)
                .eq_ignore_ascii_case("Ball_Default_Textures.Textures.Ball_Default00_D")
    })?;
    let raw = decode_texture2d_export(&upk, idx, Some(cooked_dir))?;
    let im = if raw.width() == 1024 && raw.height() == 1024 {
        raw
    } else {
        imageops::resize(&raw, 1024, 1024, FilterType::Triangle)
    };
    if let Ok(mut guard) = VANILLA_BALL_CACHE.lock() {
        *guard = Some((cooked_dir.to_path_buf(), im.clone()));
    }
    Some(im)
}

pub fn ball_preset_palette(name: &str) -> ([f32; 3], [f32; 3], [f32; 3]) {
    // (big hex panels, trim around the hubs and straps, lights). Panels stay bright enough to be seen in any arena.
    match name {
        "OLED Stealth" => ([58.0, 62.0, 72.0], [16.0, 17.0, 21.0], [235.0, 244.0, 255.0]),
        "Cyber Mint" => ([140.0, 232.0, 204.0], [22.0, 40.0, 42.0], [40.0, 255.0, 176.0]),
        "Solar Gold" => ([242.0, 188.0, 64.0], [58.0, 40.0, 18.0], [255.0, 238.0, 160.0]),
        "Crimson Core" => ([206.0, 38.0, 62.0], [40.0, 13.0, 20.0], [255.0, 120.0, 110.0]),
        "Hyper Violet" => ([156.0, 96.0, 246.0], [34.0, 20.0, 58.0], [236.0, 184.0, 255.0]),
        "Glacier White" => ([232.0, 242.0, 250.0], [112.0, 146.0, 184.0], [60.0, 210.0, 255.0]),
        // High-Contrast Pro: white panels, charcoal trim, amber lights, easy to read the spin.
        _ => ([238.0, 240.0, 244.0], [38.0, 42.0, 50.0], [255.0, 168.0, 28.0]),
    }
}

/// The ball's region mask (`Ball_Default00_RGB`): red marks the lights, alpha the big hex panels.
pub fn load_pristine_ball_mask(cooked_dir: &Path, size: u32) -> Option<RgbaImage> {
    static CACHE: std::sync::Mutex<Option<(PathBuf, RgbaImage)>> = std::sync::Mutex::new(None);
    if let Ok(g) = CACHE.lock() {
        if let Some((dir, im)) = g.as_ref() {
            if dir == cooked_dir && im.width() == size {
                return Some(im.clone());
            }
        }
    }
    let soc_path = cooked_dir.join("GameInfo_Soccar_SF.upk");
    let src = [vault_backup_path(&soc_path), bak_path_for(&soc_path), soc_path.clone()].into_iter().find(|p| p.is_file())?;
    let (upk, _) = unpack_upk_from_disk(&src).ok()?;
    let idx = upk.exports.iter().position(|e| {
        upk.export_class_name(e) == "Texture2D"
            && upk.full_export_path(e.index).eq_ignore_ascii_case("Ball_Default_Textures.Textures.Ball_Default00_RGB")
    })?;
    let raw = decode_texture2d_export(&upk, idx, Some(cooked_dir))?;
    let mask = if raw.dimensions() == (size, size) { raw } else { imageops::resize(&raw, size, size, FilterType::Triangle) };
    if let Ok(mut g) = CACHE.lock() {
        *g = Some((cooked_dir.to_path_buf(), mask.clone()));
    }
    Some(mask)
}

fn soft(v: f32, a: f32, b: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Repaints the real ball: each region gets its colour, and the game's own shading (hex mesh, bevels, rivets)
/// is kept as brightness around that region's average.
pub fn paint_ball(vanilla: &RgbaImage, mask: Option<&RgbaImage>, name: &str) -> RgbaImage {
    paint_ball_colours(vanilla, mask, ball_preset_palette(name))
}

/// A ball in the player's own colours (panels, trim, lights). Needs the game files.
pub fn generate_ball_in_colours(cooked_dir: &Path, colours: [[u8; 3]; 3]) -> Option<RgbaImage> {
    let vanilla = load_pristine_vanilla_ball_1024(cooked_dir)?;
    let mask = load_pristine_ball_mask(cooked_dir, vanilla.width());
    let f = |c: [u8; 3]| c.map(f32::from);
    Some(paint_ball_colours(&vanilla, mask.as_ref(), (f(colours[0]), f(colours[1]), f(colours[2]))))
}

fn paint_ball_colours(vanilla: &RgbaImage, mask: Option<&RgbaImage>, palette: ([f32; 3], [f32; 3], [f32; 3])) -> RgbaImage {
    let (shell, trim, led) = palette;
    let lum = |p: [u8; 4]| (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 255.0;
    let weights = |x: u32, y: u32, p: [u8; 4]| -> (f32, f32) {
        match mask {
            Some(m) => {
                let q = m.get_pixel(x, y).0;
                (soft(q[0] as f32, 40.0, 150.0), soft(q[3] as f32, 60.0, 120.0))
            }
            // Without the mask: teal glow is light, the darker mid-grey is panel.
            None => {
                let teal = ((p[1] as f32 - p[0] as f32).min(p[2] as f32 - p[0] as f32) / 48.0).clamp(0.0, 1.0);
                (soft(teal, 0.2, 0.5), 1.0 - soft(lum(p), 0.45, 0.56))
            }
        }
    };
    // Average brightness of panels and trim, so detail is measured against each one's own middle.
    let (mut sum, mut n) = ([0f64; 2], [0f64; 2]);
    for (x, y, p) in vanilla.enumerate_pixels() {
        if p.0[0].max(p.0[1]).max(p.0[2]) <= 6 {
            continue;
        }
        let (_, panel) = weights(x, y, p.0);
        let l = lum(p.0) as f64;
        sum[0] += l * panel as f64;
        n[0] += panel as f64;
        sum[1] += l * (1.0 - panel) as f64;
        n[1] += (1.0 - panel) as f64;
    }
    let mid = [0, 1].map(|i| if n[i] > 0.0 { (sum[i] / n[i]) as f32 } else { 0.5 }.max(0.05));
    let tone = |base: [f32; 3], k: f32, lift: f32| -> [f32; 3] {
        // Darker than average darkens; lighter lifts towards white, so light colours keep their detail too.
        base.map(|c| if k <= 1.0 { c * k } else { c + (255.0 - c) * ((k - 1.0) * lift).min(1.0) })
    };
    let mut out = vanilla.clone();
    for (x, y, px) in out.enumerate_pixels_mut() {
        let p = px.0;
        if p[0].max(p[1]).max(p[2]) <= 6 {
            px.0 = [0, 0, 0, 255];
            continue;
        }
        let (light, panel) = weights(x, y, p);
        let l = lum(p);
        let detail = |m: f32| ((l / m).powf(1.15)).clamp(0.18, 1.9);
        let a = tone(shell, detail(mid[0]), 0.7);
        // Trim keeps its colour: its light parts only get highlights, or dark trim would wash out to grey.
        let b = tone(trim, detail(mid[1]), 0.22);
        let body: [f32; 3] = [0, 1, 2].map(|i| a[i] * panel + b[i] * (1.0 - panel));
        // Lights glow: full colour with a white-hot middle where the original is brightest.
        let hot = soft(l, 0.55, 0.85);
        let glow = led.map(|c| c + (255.0 - c) * hot * 0.55);
        let c: [f32; 3] = [0, 1, 2].map(|i| body[i] + (glow[i] - body[i]) * light);
        px.0 = [c[0].clamp(0.0, 255.0) as u8, c[1].clamp(0.0, 255.0) as u8, c[2].clamp(0.0, 255.0) as u8, 255];
    }
    out
}

/// Generates a UV-aligned 1024x1024 ball look by repainting Rocket League's own ball texture.
/// Falls back to a simple procedural picture when the game files are not there.
pub fn generate_builtin_ball_look_for_cooked(name: &str, cooked_dir: Option<&Path>) -> RgbaImage {
    let (shell_rgb, strap_rgb, led_rgb) = ball_preset_palette(name);
    if let Some(dir) = cooked_dir {
        if let Some(vanilla) = load_pristine_vanilla_ball_1024(dir) {
            let mask = load_pristine_ball_mask(dir, vanilla.width());
            return paint_ball(&vanilla, mask.as_ref(), name);
        }
    }

    // Offline fallback (when CookedPCConsole is absent in unit tests)
    RgbaImage::from_fn(512, 512, |x, y| {
        let nx = x as f32 / 512.0;
        let ny = y as f32 / 512.0;
        let in_strap = nx < 0.40 && ny < 0.30;
        let d_hub = ((nx - 0.21).powi(2) + (ny - 0.52).powi(2)).sqrt();
        let d_quad = ((nx - 0.13).powi(2) + (ny - 0.87).powi(2)).sqrt();
        let hex = (((x / 10) + (y / 10)) % 2 == 0) as i32 as f32 * 0.08 + 0.92;
        let col = if d_hub < 0.045 || d_quad < 0.032 {
            led_rgb
        } else if in_strap || (d_hub < 0.18 && d_hub > 0.10) {
            strap_rgb
        } else {
            shell_rgb
        };
        Rgba([
            (col[0] * hex).clamp(0.0, 255.0) as u8,
            (col[1] * hex).clamp(0.0, 255.0) as u8,
            (col[2] * hex).clamp(0.0, 255.0) as u8,
            255,
        ])
    })
}

pub fn generate_builtin_ball_look(name: &str) -> RgbaImage {
    generate_builtin_ball_look_for_cooked(name, None)
}

pub(super) fn patch_single_ball_mode_pkg(
    pkg_path: &Path,
    pack: &AlphaConsoleBallPack,
    dim: u32,
    see_through: bool,
) -> Result<bool, String> {
    if !pkg_path.is_file() {
        return Ok(false);
    }
    let bak = bak_path_for(pkg_path);
    let pristine = if bak.is_file() { bak } else { pkg_path.to_path_buf() };
    let (upk, orig_raw) = unpack_upk_from_disk(&pristine)?;
    let mut replacements = Vec::new();
    let mut added_names = Vec::new();

    for (idx, exp) in upk.exports.iter().enumerate() {
        if upk.export_class_name(exp) != "Texture2D" {
            continue;
        }
        let full_low = upk.full_export_path(idx + 1).to_lowercase();
        let orig_ser = &upk.file_bytes[exp.serial_offset..exp.serial_offset + exp.serial_size];
        if full_low == "ball_default_textures.textures.ball_default00_d"
            || full_low == "ball_cubeball.ball_cubeball00_d"
        {
            if let Ok((ser, _, _)) =
                build_inline_texture2d_serial_with_names(&upk, orig_ser, &pack.diffuse_img, dim, dim, false, &mut added_names)
            {
                replacements.push((idx, ser));
            }
        } else if full_low == "ball_default_textures.textures.ball_default00_n"
            || full_low == "ball_cubeball.ball_cubeball00_n"
        {
            if let Some(ref n_im) = pack.normal_img {
                if let Ok((ser, _, _)) =
                    build_inline_texture2d_serial_with_names(&upk, orig_ser, n_im, dim, dim, false, &mut added_names)
                {
                    replacements.push((idx, ser));
                }
            }
        } else if full_low == "ball_default_textures.textures.ball_default00_rgb"
            || full_low == "ball_cubeball.ball_cubeball00_rgb"
        {
            if let Some(ref m_im) = pack.mask_img {
                if let Ok((ser, _, _)) =
                    build_inline_texture2d_serial_with_names(&upk, orig_ser, m_im, dim, dim, false, &mut added_names)
                {
                    replacements.push((idx, ser));
                }
            }
        }
    }

    let mut added_imports: Vec<AddedImportSpec> = Vec::new();
    let mut added_exports: Vec<AddedExportSpec> = Vec::new();
    if see_through {
        // Same pass as the picture: a second rebuild would write the picture away again.
        added_exports = see_through_in_package(&upk, &mut replacements, &mut added_names, &mut added_imports)?;
    }

    if replacements.is_empty() {
        return Ok(false);
    }

    let built = rebuild_upk_full_to_vec(
        &orig_raw,
        &upk,
        &upk.file_bytes,
        &replacements,
        &added_exports,
        &added_imports,
        &added_names,
        &upk.key,
    )?;
    verify_written_upk(&built, pkg_path, None)?;
    write_game_file(pkg_path, built)?;
    Ok(true)
}

/// Injects `pack` into `GameInfo_Soccar_SF.upk` + `Mutators_SF.upk` (both loaded in Freeplay & Standard),
/// and (when `include_mutator_balls == true`) across all other `GameInfo_*_SF.upk` & `Mutators_Balls_SF.upk`
/// mode packages in parallel so custom balls work in every mode.
pub fn inject_custom_ball_all_modes(
    cooked_dir: &Path,
    pack: &AlphaConsoleBallPack,
    include_mutator_balls: bool,
    see_through: bool,
) -> Result<(String, Vec<String>), String> {
    ensure_rl_closed_for_write(cooked_dir)?;
    let msg1 = inject_alphaconsole_ball_with(cooked_dir, pack, see_through)?;
    let mut modified = vec!["GameInfo_Soccar_SF.upk".to_string()];

    let dim = pack
        .diffuse_img
        .width()
        .max(pack.diffuse_img.height())
        .clamp(512, 1024)
        .next_power_of_two()
        .min(1024);

    let mut extra_pkgs: Vec<String> = Vec::new();
    // Always include Mutators_SF.upk because Rocket League loads it right after GameInfo_Soccar_SF.upk
    if cooked_dir.join("Mutators_SF.upk").is_file() {
        extra_pkgs.push("Mutators_SF.upk".into());
    }
    if include_mutator_balls {
        if cooked_dir.join("Mutators_Balls_SF.upk").is_file() {
            extra_pkgs.push("Mutators_Balls_SF.upk".into());
        }
        if let Ok(entries) = fs::read_dir(cooked_dir) {
            for e in entries.flatten() {
                let nm = e.file_name().to_string_lossy().to_string();
                let low = nm.to_ascii_lowercase();
                if low.starts_with("gameinfo_")
                    && low.ends_with("_sf.upk")
                    && low != "gameinfo_soccar_sf.upk"
                    && low != "gameinfo_gfxmenu_sf.upk"
                    && low != "gameinfo_default_sf.upk"
                    && low != "gameinfo_transition_sf.upk"
                {
                    extra_pkgs.push(nm);
                }
            }
        }
    }
    extra_pkgs.sort();
    extra_pkgs.dedup();

    let patched_extra: Vec<String> = extra_pkgs
        .par_iter()
        .filter_map(|nm| {
            match patch_single_ball_mode_pkg(&cooked_dir.join(nm), pack, dim, see_through) {
                Ok(true) => Some(nm.clone()),
                _ => None,
            }
        })
        .collect();
    modified.extend(patched_extra);

    if modified.len() > 1 {
        clear_rl_texture_cache();
    }

    let summary = if modified.len() > 1 {
        format!("Injected '{}' Ball across {} mode packages", pack.name, modified.len())
    } else {
        msg1
    };
    Ok((summary, modified))
}

