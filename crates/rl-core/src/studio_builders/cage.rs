//! The arena you play in (the cage) from one map, inside the surroundings of another.
//!
//! A map's main file lists the other files it loads. Some maps keep the whole cage in one of those (`*_Field`); such a
//! cage can be loaded by any other map. The surroundings map has its own cage pieces hidden and loads that file instead.
//! Walls, goals and floor collide the same on every standard-size map, so how the ball plays does not change.

#[allow(unused_imports)]
use super::*;
use super::sky::ensure_import;

/// Cages that live in their own file: (map name, that file without `.upk`).
pub const CAGES: &[(&str, &str)] = &[
    ("AquaDome", "Underwater_Field"),
    ("Champions Field", "CS_Field"),
    ("Champions Field (Day)", "CS_Day_Field"),
    ("Champions Field (NFL)", "BB_Field"),
    ("Champions Field (Nike FC)", "Swoosh_Field"),
    ("Champions Field (Spooky)", "CS_HW_Field"),
    ("Forbidden Temple", "CHN_Stadium_Field"),
    ("Forbidden Temple (Day)", "CHN_Stadium_Day_Field"),
    ("Neon Fields", "Music_Field"),
    ("Salty Shores", "Beach_Field"),
    ("Salty Shores (Night)", "Beach_Night_Field"),
    ("Sovereign Heights", "Mall_Field"),
    ("Starbase ARC", "ARC_Standard_Field"),
];

/// The cages whose file is in this game folder, as (map name, file name without `.upk`).
pub fn list_cages(cooked_dir: &Path) -> Vec<(String, String)> {
    CAGES
        .iter()
        .filter(|(_, f)| cooked_dir.join(format!("{f}.upk")).is_file())
        .map(|(n, f)| (n.to_string(), f.to_string()))
        .collect()
}

/// Whether a mesh is part of the pitch, walls or goals rather than the stadium around them, going by the game's names.
pub fn is_cage_mesh(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    if low.contains("collision") || low.starts_with("boostpad") {
        return false;
    }
    if ["ffcage", "chn_ffcage", "stnd_lines", "standard_line", "standard_walls", "darc_floor", "floorgrass", "advertstrip_field"]
        .iter()
        .any(|p| low.starts_with(p))
        || matches!(low.as_str(), "ff_roof" | "ff_side" | "glassinner")
    {
        return true;
    }
    let parts: Vec<&str> = low.split('_').collect();
    let around = ["oob", "stadium", "stands", "building", "buildings", "bleachers", "skyline", "balcony", "terrain", "mountain", "grassoob", "stadiumbase"];
    if parts.iter().any(|p| around.contains(p)) {
        return false;
    }
    parts.iter().any(|p| ["field", "goal", "grass", "ramp"].iter().any(|k| p.starts_with(k)))
}

/// One edit pass over a level file: hides its cage pieces and, if `load` is given, makes it load that cage file instead
/// of its own. Returns the new file, or `None` if there was nothing to change, plus the files it loads.
fn edit_level(path: &Path, load: Option<&str>) -> Result<(Option<Vec<u8>>, Vec<String>), String> {
    let (upk, raw) = unpack_upk_from_disk(path)?;
    let serial = |i: usize| {
        let e = &upk.exports[i];
        &upk.file_bytes[e.serial_offset..e.serial_offset + e.serial_size]
    };
    let mut replacements: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut added_exports: Vec<AddedExportSpec> = Vec::new();
    let mut added_imports: Vec<AddedImportSpec> = Vec::new();
    let mut added_names: Vec<String> = Vec::new();

    // The streaming entries: (export, where its name value sits, the name).
    let mut entries: Vec<(usize, usize, String)> = Vec::new();
    for (i, e) in upk.exports.iter().enumerate() {
        if !upk.export_class_name(e).starts_with("LevelStreaming") {
            continue;
        }
        if let Some(p) = find_export_properties(&upk, e, &upk.file_bytes).iter().find(|p| p.name == "PackageName" && p.size == 8) {
            let abs = e.serial_offset + p.value_offset;
            let name = upk.resolve_name_with_num(read_i32_le(&upk.file_bytes, abs), read_i32_le(&upk.file_bytes, abs + 4));
            entries.push((i, p.value_offset, name));
        }
    }
    let mut loads: Vec<String> = entries.iter().map(|(_, _, n)| n.clone()).collect();
    if load.is_some_and(|f| loads.iter().any(|n| n.eq_ignore_ascii_case(f))) {
        // It already has this cage; leave every piece of it as it is.
        return Ok((None, loads));
    }

    for (i, e) in upk.exports.iter().enumerate() {
        if upk.export_class_name(e) != "StaticMeshComponent" {
            continue;
        }
        let props = find_export_properties(&upk, e, &upk.file_bytes);
        let Some(mesh) = props.iter().find(|p| p.name == "StaticMesh" && p.size == 4) else {
            continue;
        };
        let r = read_i32_le(&upk.file_bytes, e.serial_offset + mesh.value_offset);
        let name = if r > 0 {
            upk.exports.get((r - 1) as usize).map_or("", |x| upk.resolve_name(x.object_name))
        } else {
            upk.imports.get((-r - 1) as usize).map_or("", |x| upk.resolve_name(x.object_name))
        };
        if !is_cage_mesh(name) {
            continue;
        }
        let mut ser = serial(i).to_vec();
        let Some((_, props_end, parsed)) = find_props_bounds_extra(&upk, &added_names, &ser) else {
            continue;
        };
        if let Some(hidden) = parsed.iter().find(|p| p.name == "HiddenGame" && p.tag_type == "BoolProperty") {
            if ser[hidden.value_offset] != 0 {
                continue;
            }
            ser[hidden.value_offset] = 1;
        } else {
            let mut prop = Vec::with_capacity(25);
            let (n, t) = (ensure_name(&upk, &mut added_names, "HiddenGame"), ensure_name(&upk, &mut added_names, "BoolProperty"));
            push_prop_tag(&mut prop, n, t, 0);
            prop.push(1);
            ser.splice(props_end - 8..props_end - 8, prop);
        }
        replacements.push((i, ser));
    }

    if let Some(file) = load {
        if let Some((i, value, name)) = entries.iter().find(|(_, _, n)| n.to_ascii_lowercase().ends_with("_field")) {
            // Its own cage is a file too: point that entry at the new one.
            let mut ser = serial(*i).to_vec();
            let id = ensure_name(&upk, &mut added_names, file);
            ser[*value..*value + 4].copy_from_slice(&id.to_le_bytes());
            ser[*value + 4..*value + 8].copy_from_slice(&0i32.to_le_bytes());
            replacements.push((*i, ser));
            if let Some(l) = loads.iter_mut().find(|l| *l == name) {
                *l = file.to_string();
            }
        } else {
            add_streaming_entry(&upk, file, &mut replacements, &mut added_exports, &mut added_imports, &mut added_names)?;
            loads.push(file.to_string());
        }
    }

    if replacements.is_empty() && added_exports.is_empty() {
        return Ok((None, loads));
    }
    let built = rebuild_upk_full_to_vec(
        &raw,
        &upk,
        &upk.file_bytes,
        &replacements,
        &added_exports,
        &added_imports,
        &added_names,
        &upk.key,
    )?;
    verify_written_upk(&built, path, None)?;
    Ok((Some(built), loads))
}

/// Adds one more `LevelStreamingAlwaysLoaded` to the world, for a map whose cage is in its main file.
fn add_streaming_entry(
    upk: &UnpackedUpk,
    file: &str,
    replacements: &mut Vec<(usize, Vec<u8>)>,
    added_exports: &mut Vec<AddedExportSpec>,
    added_imports: &mut Vec<AddedImportSpec>,
    added_names: &mut Vec<String>,
) -> Result<(), String> {
    let find = |class: &str| upk.exports.iter().position(|e| upk.export_class_name(e) == class);
    let info = find("WorldInfo").ok_or("This map has no world settings to add a file to")?;
    let world = find("World").ok_or("This map has no world")?;
    let class = match find("LevelStreamingAlwaysLoaded") {
        Some(i) => upk.exports[i].class_index,
        None => {
            let engine = ensure_import(upk, added_imports, added_names, "Core", "Package", 0, "Engine");
            ensure_import(upk, added_imports, added_names, "Core", "Class", engine, "LevelStreamingAlwaysLoaded")
        }
    };

    let mut ser = (-1i32).to_le_bytes().to_vec(); // NetIndex
    let (pn, np) = (ensure_name(upk, added_names, "PackageName"), ensure_name(upk, added_names, "NameProperty"));
    push_prop_tag(&mut ser, pn, np, 8);
    push_fname(&mut ser, ensure_name(upk, added_names, file));
    push_fname(&mut ser, ensure_name(upk, added_names, "None"));
    let new_ref = (upk.exports.len() + added_exports.len() + 1) as i32;
    added_exports.push(AddedExportSpec {
        name: "UnderglowCage".into(),
        template_exp_idx: find("LevelStreamingAlwaysLoaded").unwrap_or(info),
        override_class: Some(class),
        override_outer: Some((world + 1) as i32),
        clear_archetype: true,
        serial_bytes: ser,
    });

    // Add it to the world's list of streamed levels.
    let e = &upk.exports[info];
    let mut world_ser = upk.file_bytes[e.serial_offset..e.serial_offset + e.serial_size].to_vec();
    let props = find_export_properties(upk, e, &upk.file_bytes);
    if let Some(list) = props.iter().find(|p| p.name == "StreamingLevels" && p.tag_type == "ArrayProperty" && p.size >= 4) {
        let at = list.value_offset;
        let count = read_i32_le(&world_ser, at);
        write_i32_le(&mut world_ser, at, count + 1);
        write_i32_le(&mut world_ser, at - 8, list.size as i32 + 4);
        world_ser.splice(at + list.size..at + list.size, new_ref.to_le_bytes());
    } else {
        let first = props.first().ok_or("World settings have an unexpected layout")?;
        // A property tag is 24 bytes, so the first one starts that far before its value.
        let start = first.value_offset.checked_sub(24).ok_or("World settings have an unexpected layout")?;
        let mut prop = Vec::with_capacity(32);
        let (n, t) = (ensure_name(upk, added_names, "StreamingLevels"), ensure_name(upk, added_names, "ArrayProperty"));
        push_prop_tag(&mut prop, n, t, 8);
        prop.extend_from_slice(&1i32.to_le_bytes());
        prop.extend_from_slice(&new_ref.to_le_bytes());
        world_ser.splice(start..start, prop);
    }
    replacements.push((info, world_ser));
    Ok(())
}

/// Puts the cage `file` (from `CAGES`) into each of the `maps`. Each map keeps its own surroundings: its cage pieces are
/// hidden, in the main file and in the pieces it loads. Reads the files as they are, so a sky put in before stays.
/// Returns how many maps changed and what went wrong with the others.
pub fn put_cage_into_maps(cooked_dir: &Path, file: &str, maps: &[String]) -> Result<(usize, Vec<String>), String> {
    ensure_rl_closed_for_write(cooked_dir)?;
    let (_, cage) = CAGES
        .iter()
        .find(|(_, f)| f.eq_ignore_ascii_case(file))
        .ok_or_else(|| format!("{file} is not a known cage"))?;
    if !cooked_dir.join(format!("{cage}.upk")).is_file() {
        return Err(format!("{cage}.upk is not in your game folder"));
    }
    let write = |path: &Path, bytes: Vec<u8>| -> Result<(), String> {
        ensure_pristine_before_swap(path)?;
        fs::write(path, bytes).map_err(|e| e.to_string())
    };

    let results: Vec<Result<(bool, Vec<String>), String>> = maps
        .par_iter()
        .map(|map| {
            let path = cooked_dir.join(map);
            let (built, loads) = edit_level(&path, Some(cage)).map_err(|e| format!("{map}: {e}"))?;
            let changed = built.is_some();
            if let Some(bytes) = built {
                write(&path, bytes).map_err(|e| format!("{map}: {e}"))?;
            }
            // A map that already had this cage keeps its pieces untouched.
            Ok((changed, if changed { loads } else { Vec::new() }))
        })
        .collect();

    // The pieces those maps load can hold cage parts too. Cage files themselves are left alone.
    let mut pieces: Vec<String> = results
        .iter()
        .filter_map(|r| r.as_ref().ok())
        .flat_map(|(_, loads)| loads.iter())
        .map(|n| n.to_ascii_lowercase())
        .filter(|n| !n.ends_with("_field"))
        .collect();
    pieces.sort();
    pieces.dedup();
    let on_disk: std::collections::HashMap<String, PathBuf> = fs::read_dir(cooked_dir)
        .map(|rd| rd.flatten().map(|e| (e.file_name().to_string_lossy().to_ascii_lowercase(), e.path())).collect())
        .unwrap_or_default();
    let piece_errors: Vec<String> = pieces
        .par_iter()
        .filter_map(|n| on_disk.get(&format!("{n}.upk")))
        .filter_map(|path| {
            let done = edit_level(path, None).and_then(|(built, _)| built.map_or(Ok(()), |b| write(path, b)));
            done.err().map(|e| format!("{}: {e}", path.display()))
        })
        .collect();

    clear_rl_texture_cache();
    let done = results.iter().filter(|r| matches!(r, Ok((true, _)))).count();
    let mut failed: Vec<String> = results.into_iter().filter_map(Result::err).collect();
    failed.extend(piece_errors);
    if done == 0 && !failed.is_empty() {
        return Err(failed.remove(0));
    }
    Ok((done, failed))
}

#[cfg(test)]
mod tests {
    use super::is_cage_mesh;

    #[test]
    fn cage_pieces_are_told_apart_from_the_stadium() {
        for n in ["Grass_1x1", "Field_STD_Glass", "Goal_STD_Frame", "STND_FieldWalls001", "FFCage_Full", "CS_FieldGoalOuter_01", "NEO_A_Field_Ramps"] {
            assert!(is_cage_mesh(n), "{n}");
        }
        for n in ["Field_STD_Collision_Corner", "Goal_STD_Collision", "BoostPad_Large", "STND_StadiumShell001", "UF_OOB_Grass_Walls", "Crowd_01", "SkySphere01", "OOBBuildings_Combined_01"] {
            assert!(!is_cage_mesh(n), "{n}");
        }
    }
}
