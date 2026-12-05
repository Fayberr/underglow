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
