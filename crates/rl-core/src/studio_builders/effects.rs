//! Game effect switches: small changes to the game's own archetypes, not to pictures.

#[allow(unused_imports)]
use super::*;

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
        // Keep the untouched original once; never restore it here, that would undo earlier changes to this file.
        if !bak_path_for(&path).exists() {
            ensure_pristine_before_swap(&path)?;
        }
        fs::write(&path, built).map_err(|e| e.to_string())?;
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

/// The game's code package. It holds the colour lists of the two teams.
pub const TEAM_COLOUR_PACKAGE: &str = "TAGame.upk";

/// A screen colour (sRGB) as the linear values the game stores.
fn linear(c: u8) -> f32 {
    let v = f32::from(c) / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Which side a colour list belongs to: `CarColors.BlueTeam`, `...V2`, `...V3` and the same for orange.
fn team_list(path: &str, blue: [u8; 3], orange: [u8; 3]) -> Option<[u8; 3]> {
    let name = path.strip_prefix("CarColors.")?;
    if name.starts_with("BlueTeam") {
        Some(blue)
    } else if name.starts_with("OrangeTeam") {
        Some(orange)
    } else {
        None
    }
}

/// Writes one colour over every entry of both teams' lists (the default and the colour-blind one included), so whatever
/// entry a player or a match uses comes out in it. Starts from the untouched package every time.
pub fn set_team_colours(cooked_dir: &Path, blue: [u8; 3], orange: [u8; 3]) -> Result<String, String> {
    ensure_rl_closed_for_write(cooked_dir)?;
    let target = cooked_dir.join(TEAM_COLOUR_PACKAGE);
    if !target.is_file() {
        return Err(format!("{TEAM_COLOUR_PACKAGE} was not found"));
    }
    let bak = bak_path_for(&target);
    let source = if bak.is_file() { bak } else { target.clone() };
    let (upk, orig_raw) = unpack_upk_from_disk(&source)?;
    let mut mod_bytes = upk.file_bytes.clone();
    let mut lists = 0usize;
    for (idx, exp) in upk.exports.iter().enumerate() {
        if upk.export_class_name(exp) != "CarColorSet_TA" {
            continue;
        }
        let Some(colour) = team_list(&upk.full_export_path(idx + 1), blue, orange) else { continue };
        let rgb = colour.map(linear);
        // Red, green, blue, alpha as floats; alpha stays as it is.
        let paint = |bytes: &mut [u8], at: usize| {
            for (i, v) in rgb.iter().enumerate() {
                write_f32_le(bytes, at + i * 4, *v);
            }
        };
        for p in find_export_properties(&upk, exp, &upk.file_bytes) {
            let abs = exp.serial_offset + p.value_offset;
            if p.name == "ColorBlindColor" && p.size == 16 {
                paint(&mut mod_bytes, abs);
            } else if p.name == "Colors" && p.tag_type == "ArrayProperty" && p.size >= 4 {
                let count = read_i32_le(&mod_bytes, abs).max(0) as usize;
                if count == 0 || count * 16 + 4 != p.size {
                    return Err("The team colour lists are not laid out as expected".into());
                }
                for n in 0..count {
                    paint(&mut mod_bytes, abs + 4 + n * 16);
                }
                lists += 1;
            }
        }
    }
    if lists < 2 {
        return Err("The team colour lists were not found in the game files".into());
    }
    let built = rebuild_upk_selective_chunks_to_vec(&orig_raw, &upk, &mod_bytes, &upk.key)?;
    verify_written_upk(&built, &target, None)?;
    ensure_pristine_before_swap(&target)?;
    fs::write(&target, built).map_err(|e| e.to_string())?;
    Ok(format!("Team colors set ({lists} lists)"))
}
