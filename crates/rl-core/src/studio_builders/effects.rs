//! Game effect switches: small changes to the game's own archetypes, not to pictures.

#[allow(unused_imports)]
use super::*;
use crate::upk_engine::parse_property_stream;

/// Every package that carries its own copy of the default car (one per game mode).
fn mode_packages(cooked_dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(cooked_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_ascii_lowercase();
            n.starts_with("gameinfo_") && n.ends_with("_sf.upk")
        })
        .collect();
    out.sort();
    out
}

/// Clears the visual effect a demolished car leaves (`DemolishExplosionArchetype.FXActorArchetype`). The car is still
/// demolished and respawns as always; only the fire and smoke are gone. Works on the file as it is now, so it can follow
/// other changes to the same packages (the custom ball lives there too).
pub fn hide_demolition_effect(cooked_dir: &Path) -> Result<String, String> {
    ensure_rl_closed_for_write(cooked_dir)?;
    let mut changed = 0usize;
    let mut packages = 0usize;
    let mut found = 0usize;
    for path in mode_packages(cooked_dir) {
        let (upk, orig_raw) = unpack_upk_from_disk(&path)?;
        let mut mod_bytes = upk.file_bytes.clone();
        let mut hits = 0usize;
        for (idx, exp) in upk.exports.iter().enumerate() {
            if upk.export_class_name(exp) != "Explosion_X" || !upk.full_export_path(idx + 1).ends_with(".DemolishExplosionArchetype") {
                continue;
            }
            for p in find_export_properties(&upk, exp, &mod_bytes) {
                if p.name == "FXActorArchetype" && p.tag_type == "ObjectProperty" && p.size == 4 {
                    found += 1;
                    let abs = exp.serial_offset + p.value_offset;
                    if read_i32_le(&mod_bytes, abs) != 0 {
                        write_i32_le(&mut mod_bytes, abs, 0);
                        hits += 1;
                    }
                }
            }
        }
        if hits == 0 {
            continue;
        }
        let built = rebuild_upk_selective_chunks_to_vec(&orig_raw, &upk, &mod_bytes, &upk.key)?;
        verify_written_upk(&built, &path, None)?;
        // Keeps the untouched original once; builds on the file as it is, so earlier changes to it stay.
        write_game_file(&path, built)?;
        changed += hits;
        packages += 1;
    }
    if found == 0 {
        return Err("No demolition effect found in the game files".into());
    }
    if changed == 0 {
        return Ok("Demolition explosions were already hidden".into());
    }
    Ok(format!("Demolition explosions hidden in {packages} game modes"))
}

/// The game's code package. It also holds the flip reset effect (`FX_FlipReset`), which no other package has.
pub const FLIP_RESET_PACKAGE: &str = "TAGame.upk";

/// What the game's own flip reset effect looks like, as a plain screen colour (measured from its colour table:
/// 0.5744, 0.5940, 0.9965 in the engine's linear numbers).
pub const FLIP_RESET_GAME_RGB: [u8; 3] = [200, 203, 255];

/// The brightest channel of the game's own colour. The effect multiplies its colour by 3 and adds it to the picture,
/// so a picked colour keeps this peak: any hue is as strong as the game's own, however dark the pick was.
const FLIP_RESET_PEAK: f32 = 0.996_483;

fn srgb_to_linear(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// The eight numbers of the effect's colour table for a picked screen colour:
/// smallest channel, largest channel, then the colour at the start and at the end of the effect (the same).
/// Pure black stays black, which makes the effect invisible.
pub fn flip_reset_table(rgb: [u8; 3]) -> [f32; 8] {
    let lin = rgb.map(srgb_to_linear);
    let top = lin[0].max(lin[1]).max(lin[2]);
    let k = if top > 0.0 { FLIP_RESET_PEAK / top } else { 0.0 };
    let c = lin.map(|v| v * k);
    [c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]), c[0], c[1], c[2], c[0], c[1], c[2]]
}

/// Gives the flip reset indicator (the burst under a car when its flip is given back, new in Rocket League 2.66) its
/// own colour. All four parts of the effect (ring, glow and dome) share one colour module, and the game's code adds no
/// team colour on top, so changing that module's start colour recolours all of it.
pub fn set_flip_reset_color(cooked_dir: &Path, rgb: [u8; 3]) -> Result<String, String> {
    ensure_rl_closed_for_write(cooked_dir)?;
    let path = cooked_dir.join(FLIP_RESET_PACKAGE);
    let (upk, orig_raw) = unpack_upk_from_disk(&path)?;
    let mut mod_bytes = upk.file_bytes.clone();
    let want = flip_reset_table(rgb);
    let mut found = 0usize;
    let mut changed = 0usize;
    for (idx, exp) in upk.exports.iter().enumerate() {
        if upk.export_class_name(exp) != "ParticleModuleColor"
            || !upk.full_export_path(idx + 1).eq_ignore_ascii_case("FX_FlipReset.FlipReset_P.ParticleModuleColor_0")
        {
            continue;
        }
        for p in find_export_properties(&upk, exp, &mod_bytes) {
            if p.name != "StartColor" || p.tag_type != "StructProperty" {
                continue;
            }
            let base = exp.serial_offset + p.value_offset;
            let (_, inner, _) = parse_property_stream(&upk, &mod_bytes[base..base + p.size], 0);
            for q in inner {
                // A constant colour is stored as a count (8) and eight numbers.
                if q.name != "LookupTable" || q.size != 36 || read_i32_le(&mod_bytes, base + q.value_offset) != 8 {
                    continue;
                }
                found += 1;
                let first = base + q.value_offset + 4;
                for (i, v) in want.iter().enumerate() {
                    let at = first + i * 4;
                    if (read_f32_le(&mod_bytes, at) - v).abs() > 1e-6 {
                        write_f32_le(&mut mod_bytes, at, *v);
                        changed += 1;
                    }
                }
            }
        }
    }
    if found == 0 {
        return Err("The flip reset effect was not found in the game files (this game version may not have it)".into());
    }
    if changed == 0 {
        return Ok("Flip reset indicator already has this colour".into());
    }
    let built = rebuild_upk_selective_chunks_to_vec(&orig_raw, &upk, &mod_bytes, &upk.key)?;
    verify_written_upk(&built, &path, None)?;
    // Keeps the untouched original once, like every other change.
    write_game_file(&path, built)?;
    Ok(format!("Flip reset indicator set to #{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]))
}

#[cfg(test)]
mod flip_reset_tests {
    use super::*;

    #[test]
    fn the_games_own_colour_comes_back_as_the_games_numbers() {
        // 200,203,255 should give the numbers measured in the game's file, to the precision a screen colour has.
        let t = flip_reset_table(FLIP_RESET_GAME_RGB);
        assert!((t[2] - 0.5744).abs() < 0.01 && (t[3] - 0.5940).abs() < 0.01 && (t[4] - 0.9965).abs() < 0.005, "{t:?}");
        assert_eq!(t[0], t[2].min(t[3]).min(t[4]));
        assert_eq!(t[1], t[4]);
        assert_eq!(&t[2..5], &t[5..8]);
    }

    #[test]
    fn any_hue_keeps_the_games_peak_and_black_stays_black() {
        let red = flip_reset_table([120, 0, 0]);
        assert!((red[2] - FLIP_RESET_PEAK).abs() < 1e-5 && red[3] == 0.0 && red[4] == 0.0, "{red:?}");
        let white = flip_reset_table([255, 255, 255]);
        assert!(white[2..5].iter().all(|v| (v - FLIP_RESET_PEAK).abs() < 1e-5));
        assert_eq!(flip_reset_table([0, 0, 0]), [0.0; 8]);
    }
}
