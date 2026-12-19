//! AlphaConsole custom Boost Meter pack parser, live preview renderer, and HUD UPK injector.
//!
//! Real AlphaConsole boost meter packs (`https://alphaconsole.io/browse?advanced=true&textures=boostmeter`)
//! contain one or more `.json` files (often multiple variants in one pack or across subfolders) plus
//! RGBA `.png` images (typically `512x512`) resolved relative to each JSON file's directory:
//! ```json
//! {
//!   "1 bronze": {
//!     "Background": "b.png",
//!     "Fill": "bb.png",
//!     "Tint": "",
//!     "Glow": "tint.png"
//!   }
//! }
//! ```
//! Empty strings (`""`) or omitted keys mean hide/transparent for that layer so Rocket League's
//! team-colored tint never bleeds through.

use super::hud::{read_tex2d_native_dims, HUD_PACKAGES};
use super::*;

/// One boost meter variant parsed from an AlphaConsole `.json` file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcBoostMeterEntry {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<String>,
    /// JSON file path relative to the pack root.
    #[serde(default)]
    pub json_file: String,
}

/// Decoded RGBA layers for an AlphaConsole boost meter variant.
#[derive(Debug, Clone, Default)]
pub struct AcBoostMeterImages {
    pub background: Option<RgbaImage>,
    pub fill: Option<RgbaImage>,
    pub tint: Option<RgbaImage>,
    pub glow: Option<RgbaImage>,
}

fn get_ci<'a>(obj: &'a serde_json::Map<String, serde_json::Value>, key: &str) -> Option<&'a serde_json::Value> {
    obj.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
}

fn non_empty_str(v: Option<&serde_json::Value>) -> Option<String> {
    v.and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
}

/// Parses one AlphaConsole boost meter `.json` file.
/// Recognizes objects with at least one of `Background`, `Fill`, `Tint`/`Tintable`, or `Glow`.
pub fn parse_ac_boost_json(text: &str, json_file: &str) -> Result<Vec<AcBoostMeterEntry>, String> {
    let trimmed = text.trim_start_matches('\u{feff}');
    let root: serde_json::Value =
        serde_json::from_str(trimmed).map_err(|e| format!("Invalid JSON in {json_file}: {e}"))?;
    let Some(map) = root.as_object() else {
        return Err(format!("{json_file}: expected a top-level JSON object"));
    };
    let mut out = Vec::new();
    for (name, val) in map {
        let Some(obj) = val.as_object() else { continue };
        let has_key = ["Background", "Fill", "Tint", "Tintable", "Glow"]
            .iter()
            .any(|k| get_ci(obj, k).is_some());
        if !has_key {
            continue;
        }
        let background = non_empty_str(get_ci(obj, "Background"));
        let fill = non_empty_str(get_ci(obj, "Fill"));
        let tint = non_empty_str(get_ci(obj, "Tint"))
            .or_else(|| non_empty_str(get_ci(obj, "Tintable")));
        let glow = non_empty_str(get_ci(obj, "Glow"));
        if background.is_none() && fill.is_none() && tint.is_none() && glow.is_none() {
            continue;
        }
        out.push(AcBoostMeterEntry {
            name: name.trim().to_string(),
            background,
            fill,
            tint,
            glow,
            json_file: json_file.to_string(),
        });
    }
    Ok(out)
}

fn resize_or_transparent(img: Option<&RgbaImage>, w: u32, h: u32) -> RgbaImage {
    match img {
        Some(im) if im.dimensions() == (w, h) => im.clone(),
        Some(im) => imageops::resize(im, w, h, FilterType::Lanczos3),
        None => RgbaImage::from_pixel(w, h, Rgba([0, 0, 0, 0])),
    }
}

/// Composites an AlphaConsole boost meter's layers into a single preview image at `amount` (0.0..=1.0).
/// Missing layers remain transparent. The fill layer is clipped along Rocket League's radial arc
/// (bottom -> left -> top = 0..80, top -> right = 80..100).
pub fn compose_ac_boost_preview(images: &AcBoostMeterImages, amount: f32, size: u32) -> RgbaImage {
    let sz = size.clamp(64, 1024);
    let mut canvas = RgbaImage::from_pixel(sz, sz, Rgba([0, 0, 0, 0]));
    let amt = amount.clamp(0.0, 1.0);
    let c = sz as f32 * 0.5;

    let clip_radial = |mut im: RgbaImage| -> RgbaImage {
        let ang_at = |x: u32, y: u32| (y as f32 + 0.5 - c).atan2(x as f32 + 0.5 - c).to_degrees();
        let radius = |x: u32, y: u32| {
            (((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt()) / c
        };
        for (x, y, p) in im.enumerate_pixels_mut() {
            if p.0[3] == 0 {
                continue;
            }
            let r = radius(x, y);
            if r <= 0.35 {
                continue;
            }
            let ang = ang_at(x, y);
            // Bottom (90 deg) clockwise through left (180/-180) to top (-90) = 0..0.8,
            // top (-90) clockwise to right (0) = 0.8..1.0.
            let t = if (90.0..=180.0).contains(&ang) {
                (ang - 90.0) / 180.0 * 0.8
            } else if ang <= -90.0 {
                (ang + 270.0) / 180.0 * 0.8
            } else if ang > -90.0 && ang <= 0.0 {
                0.8 + (ang + 90.0) / 90.0 * 0.2
            } else {
                1.0
            };
            if t > amt + 1e-4 {
                p.0[3] = 0;
            }
        }
        im
    };

    if let Some(glow) = &images.glow {
        let g = imageops::resize(glow, sz, sz, FilterType::Lanczos3);
        imageops::overlay(&mut canvas, &g, 0, 0);
    }
    if let Some(bg) = &images.background {
        let b = imageops::resize(bg, sz, sz, FilterType::Lanczos3);
        imageops::overlay(&mut canvas, &b, 0, 0);
    }
    if let Some(fill) = &images.fill {
        let f = clip_radial(imageops::resize(fill, sz, sz, FilterType::Lanczos3));
        imageops::overlay(&mut canvas, &f, 0, 0);
    }
    if let Some(tint) = &images.tint {
        let t = clip_radial(imageops::resize(tint, sz, sz, FilterType::Lanczos3));
        imageops::overlay(&mut canvas, &t, 0, 0);
    }
    canvas
}

/// Injects an AlphaConsole boost meter's layer textures into `GFX_Hud_SF.upk`,
/// `GFx_ReplayHud_SF.upk`, and `GFX_SpectatorHud_SF.upk`, preserving transparency and reusing
/// the exact native dimensions and inline mip patching helpers from `hud.rs`.
pub fn build_ac_custom_boost(
    cooked_dir: &Path,
    label: &str,
    images: &AcBoostMeterImages,
) -> Result<(String, Vec<String>), String> {
    if images.background.is_none()
        && images.fill.is_none()
        && images.tint.is_none()
        && images.glow.is_none()
    {
        return Err("Boost meter pack has no layer textures to inject.".into());
    }
    ensure_rl_closed_for_write(cooked_dir)?;

    let mut modified_pkgs = Vec::new();
    let mut total_sprites = 0usize;

    for &pkg_name in &HUD_PACKAGES {
        let pkg_path = cooked_dir.join(pkg_name);
        if !pkg_path.is_file() {
            continue;
        }
        let bak = bak_path_for(&pkg_path);
        let pristine = if bak.is_file() { bak } else { pkg_path.clone() };
        let (upk, orig_raw) = unpack_upk_from_disk(&pristine)?;
        let mut mod_bytes = upk.file_bytes.clone();
        let mut replacements = Vec::new();
        let mut added_names = Vec::new();
        let mut pkg_hits = 0usize;

        for (idx, exp) in upk.exports.iter().enumerate() {
            if upk.export_class_name(exp) != "Texture2D" {
                continue;
            }
            let obj_low = upk.resolve_name(exp.object_name).to_lowercase();
            let src_img = match obj_low.as_str() {
                "boostmeter_background" => images.background.as_ref(),
                "boostmeter_fill" => images.fill.as_ref(),
                "boostmeter_filltintableportion" => images.tint.as_ref(),
                "boostmeter_glow" => images.glow.as_ref(),
                _ => continue,
            };
            let (tw, th) = read_tex2d_native_dims(&upk, idx);
            let tex = resize_or_transparent(src_img, tw, th);
            if patch_single_inline_mip_in_place(&upk, idx, &mut mod_bytes, &tex).is_ok() {
                pkg_hits += 1;
            } else {
                let orig_ser = &upk.file_bytes[exp.serial_offset..exp.serial_offset + exp.serial_size];
                let (new_ser, _, _) = build_single_mip_texture2d_serial_with_names(
                    &upk,
                    orig_ser,
                    &tex,
                    tw,
                    th,
                    true,
                    &mut added_names,
                )?;
                replacements.push((idx, new_ser));
                pkg_hits += 1;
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
            write_game_file(&pkg_path, built)?;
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
            "Applied AlphaConsole boost meter '{}' ({} sprites across {} packages)",
            label,
            total_sprites,
            modified_pkgs.len()
        ),
        modified_pkgs,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_world_boost_json_and_ignores_empty_strings() {
        let json = r#"{
            "1 bronze": {
                "Background": "b.png",
                "Fill": "bb.png",
                "Tint": "",
                "Glow": "tint.png"
            }
        }"#;
        let out = parse_ac_boost_json(json, "b.json").unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].name, "1 bronze");
        assert_eq!(out[0].background.as_deref(), Some("b.png"));
        assert_eq!(out[0].fill.as_deref(), Some("bb.png"));
        assert_eq!(out[0].tint, None);
        assert_eq!(out[0].glow.as_deref(), Some("tint.png"));

        // Tintable alias and non-boost objects
        let mixed = r#"{
            "Meta": "ignore",
            "RLCS": { "Background": "r.png", "Fill": "f.png", "Tintable": "t.png" },
            "Decal": { "BodyID": 23, "Body": { "Skin": "s.png" } }
        }"#;
        let out2 = parse_ac_boost_json(mixed, "rlcs.json").unwrap();
        assert_eq!(out2.len(), 1);
        assert_eq!(out2[0].tint.as_deref(), Some("t.png"));
    }

    #[test]
    fn preview_preserves_transparency_and_clips_fill_by_amount() {
        let bg = RgbaImage::from_pixel(64, 64, Rgba([20, 20, 30, 180]));
        let fill = RgbaImage::from_pixel(64, 64, Rgba([0, 255, 160, 255]));
        let imgs = AcBoostMeterImages {
            background: Some(bg),
            fill: Some(fill),
            tint: None,
            glow: None,
        };
        let empty = compose_ac_boost_preview(&imgs, 0.0, 64);
        let full = compose_ac_boost_preview(&imgs, 1.0, 64);
        // At 0%, outer rim shows background (dark); at 100%, outer rim shows fill (green).
        assert!(empty.get_pixel(4, 32).0[1] < 50);
        assert!(full.get_pixel(4, 32).0[1] > 200);
        // Background alpha is preserved.
        let bg_only = compose_ac_boost_preview(
            &AcBoostMeterImages { background: Some(RgbaImage::from_pixel(64, 64, Rgba([10, 20, 30, 128]))), ..Default::default() },
            0.5,
            64,
        );
        assert_eq!(bg_only.get_pixel(32, 32).0[3], 128);
    }
}
