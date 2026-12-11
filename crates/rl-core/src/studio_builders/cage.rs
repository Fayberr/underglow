//! The arena you play in (pitch, walls, goals) from one map, inside the surroundings of another.
//!
//! A map's main file holds actors and a list of other files it loads. Some maps keep the whole arena in one of those
//! (`*_Field`, `*_Cage`); the rest keep it among the actors of the main file. For those, a copy of the main file that
//! keeps only the arena's actors is written over a tutorial file nothing else plays, and the surroundings map loads
//! that. Its own arena pieces are hidden. Walls, goals and floor collide the same on every standard-size map, so how
//! the ball plays does not change.

#[allow(unused_imports)]
use super::*;
use super::sky::ensure_import;
use crate::upk_engine::ExportEntry;

/// Holds the cut-out arena while a mix is on: a test sublevel of the tutorial, loaded by nothing in normal play. A new
/// file name would not do, as the game picks a file's key by its name.
pub const CARRIER: &str = "TutorialTest_K";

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

/// The mesh a component shows, by object name.
fn component_mesh<'a>(upk: &'a UnpackedUpk, e: &ExportEntry) -> Option<&'a str> {
    if upk.export_class_name(e) != "StaticMeshComponent" {
        return None;
    }
    let p = find_export_properties(upk, e, &upk.file_bytes).into_iter().find(|p| p.name == "StaticMesh" && p.size == 4)?;
    let r = read_i32_le(&upk.file_bytes, e.serial_offset + p.value_offset);
    if r > 0 {
        upk.exports.get((r - 1) as usize).map(|x| upk.resolve_name(x.object_name))
    } else {
        upk.imports.get((-r - 1) as usize).map(|x| upk.resolve_name(x.object_name))
    }
}

fn serial_of<'a>(upk: &'a UnpackedUpk, i: usize) -> &'a [u8] {
    let e = &upk.exports[i];
    &upk.file_bytes[e.serial_offset..e.serial_offset + e.serial_size]
}

/// The streaming entries of a level file: (export index, name of the file it loads).
pub(super) fn streaming(upk: &UnpackedUpk) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (i, e) in upk.exports.iter().enumerate() {
        if !upk.export_class_name(e).starts_with("LevelStreaming") {
            continue;
        }
        if let Some(p) = find_export_properties(upk, e, &upk.file_bytes).iter().find(|p| p.name == "PackageName" && p.size == 8) {
            let abs = e.serial_offset + p.value_offset;
            out.push((i, upk.resolve_name_with_num(read_i32_le(&upk.file_bytes, abs), read_i32_le(&upk.file_bytes, abs + 4))));
        }
    }
    out
}

/// Whether a loaded file is a map's arena rather than its surroundings.
fn is_arena_file(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    low.ends_with("_field") || low.ends_with("_cage") || low == CARRIER.to_ascii_lowercase()
}

/// A copy of a map's main file whose level holds only the arena: the world settings, the actors that draw arena pieces
/// (grouped actors keep just those pieces), and no map script. Collision, boost pads, goals and everything around stay
/// out, as the surroundings map has its own. `None` if the main file draws no arena piece.
fn cut_out_arena(upk: &UnpackedUpk, raw: &[u8], key: &[u8; 32], slot_guid: Option<[u8; 16]>) -> Result<Option<Vec<u8>>, String> {
    // Which actors draw arena pieces, and which of their components.
    let mut pieces: std::collections::HashMap<i32, HashSet<i32>> = std::collections::HashMap::new();
    for (i, e) in upk.exports.iter().enumerate() {
        if e.outer_index > 0 && component_mesh(upk, e).is_some_and(is_cage_mesh) {
            pieces.entry(e.outer_index).or_default().insert((i + 1) as i32);
        }
    }
    if pieces.is_empty() {
        return Ok(None);
    }

    let level = upk.exports.iter().position(|e| upk.export_class_name(e) == "Level").ok_or("No level in this map")?;
    let ser = serial_of(upk, level);
    let own = (level + 1) as i32;
    // The actor list: the level's own reference, a count, then the actors, of which the first is the world settings.
    // It follows the level's properties, however many it has.
    let is_world_settings = |r: i32| r > 0 && upk.exports.get((r - 1) as usize).is_some_and(|e| upk.export_class_name(e) == "WorldInfo");
    let at = (0..256.min(ser.len().saturating_sub(12)))
        .step_by(4)
        .find(|&o| read_i32_le(ser, o) == own && is_world_settings(read_i32_le(ser, o + 8)))
        .ok_or("The level has an unexpected layout")?;
    let count = read_i32_le(ser, at + 4).max(0) as usize;
    let end = at + 8 + count * 4;
    if count < 2 || end > ser.len() {
        return Err("The level has an unexpected layout".into());
    }
    let actors: Vec<i32> = (0..count).map(|k| read_i32_le(ser, at + 8 + k * 4)).collect();
    // The first two are the world settings and the default brush.
    let mut kept: Vec<i32> = actors[..2].to_vec();
    kept.extend(actors[2..].iter().copied().filter(|a| pieces.contains_key(a)));

    let mut replacements: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut new_level = ser[..at + 4].to_vec();
    new_level.extend_from_slice(&(kept.len() as i32).to_le_bytes());
    for a in &kept {
        new_level.extend_from_slice(&a.to_le_bytes());
    }
    new_level.extend_from_slice(&ser[end..]);
    replacements.push((level, new_level));

    // Rewrites one reference-list property of an export, keeping only what `keep` accepts.
    let filtered = |i: usize, property: &str, keep: &dyn Fn(i32) -> bool| -> Option<Vec<u8>> {
        let e = &upk.exports[i];
        let p = find_export_properties(upk, e, &upk.file_bytes).into_iter().find(|p| p.name == property && p.size >= 4)?;
        let mut ser = serial_of(upk, i).to_vec();
        let n = read_i32_le(&ser, p.value_offset).max(0) as usize;
        if 4 + n * 4 > p.size {
            return None;
        }
        let rest: Vec<i32> = (0..n).map(|k| read_i32_le(&ser, p.value_offset + 4 + k * 4)).filter(|&r| keep(r)).collect();
        let mut value = (rest.len() as i32).to_le_bytes().to_vec();
        for r in &rest {
            value.extend_from_slice(&r.to_le_bytes());
        }
        // The size field sits 8 bytes before the value.
        write_i32_le(&mut ser, p.value_offset - 8, value.len() as i32);
        ser.splice(p.value_offset..p.value_offset + p.size, value);
        Some(ser)
    };
    for &a in &kept[2..] {
        let i = (a - 1) as usize;
        if upk.export_class_name(&upk.exports[i]) == "StaticMeshCollectionActor" {
            let wanted = &pieces[&a];
            replacements.extend(filtered(i, "StaticMeshComponents", &|r| wanted.contains(&r)).map(|s| (i, s)));
        }
    }
    // No script: it could spawn things a second time.
    for (i, e) in upk.exports.iter().enumerate() {
        if upk.export_class_name(e) == "Sequence" && e.outer_index == own {
            replacements.extend(filtered(i, "SequenceObjects", &|_| false).map(|s| (i, s)));
        }
    }

    let mut built = rebuild_upk_full_to_vec(raw, upk, &upk.file_bytes, &replacements, &[], &[], &[], key)?;
    // The carrier must answer to its own package identity, or online play refuses it.
    if let Some(g) = slot_guid {
        set_package_guid(&mut built, g)?;
    }
    Ok(Some(built))
}

/// One edit pass over a level file of the surroundings: hides its arena pieces and, if `load` names files, makes it load
/// those instead of its own arena files. Returns the new file, or `None` if there was nothing to change.
fn edit_level(path: &Path, load: &[String]) -> Result<Option<Vec<u8>>, String> {
    let (upk, raw) = unpack_upk_from_disk(path)?;
    let mut replacements: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut added_exports: Vec<AddedExportSpec> = Vec::new();
    let mut added_imports: Vec<AddedImportSpec> = Vec::new();
    let mut added_names: Vec<String> = Vec::new();

    for (i, e) in upk.exports.iter().enumerate() {
        if !component_mesh(&upk, e).is_some_and(is_cage_mesh) {
            continue;
        }
        let mut ser = serial_of(&upk, i).to_vec();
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

    if !load.is_empty() {
        let drop: HashSet<i32> = streaming(&upk).iter().filter(|(_, n)| is_arena_file(n)).map(|(i, _)| (*i + 1) as i32).collect();
        set_streaming(&upk, &drop, load, &mut replacements, &mut added_exports, &mut added_imports, &mut added_names)?;
    }

    if replacements.is_empty() && added_exports.is_empty() {
        return Ok(None);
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
    Ok(Some(built))
}

/// Takes the entries in `drop` off the world's list of streamed levels and adds an always-loaded one per file in `add`.
fn set_streaming(
    upk: &UnpackedUpk,
    drop: &HashSet<i32>,
    add: &[String],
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

    let mut refs = Vec::new();
    for file in add {
        let mut ser = (-1i32).to_le_bytes().to_vec(); // NetIndex
        let (pn, np) = (ensure_name(upk, added_names, "PackageName"), ensure_name(upk, added_names, "NameProperty"));
        push_prop_tag(&mut ser, pn, np, 8);
        push_fname(&mut ser, ensure_name(upk, added_names, file));
        push_fname(&mut ser, ensure_name(upk, added_names, "None"));
        refs.push((upk.exports.len() + added_exports.len() + 1) as i32);
        added_exports.push(AddedExportSpec {
            name: format!("UnderglowArena{}", refs.len()),
            template_exp_idx: find("LevelStreamingAlwaysLoaded").unwrap_or(info),
            override_class: Some(class),
            override_outer: Some((world + 1) as i32),
            clear_archetype: true,
            override_flags: None,
            serial_bytes: ser,
        });
    }

    let e = &upk.exports[info];
    let mut world_ser = serial_of(upk, info).to_vec();
    let props = find_export_properties(upk, e, &upk.file_bytes);
    let list = props.iter().find(|p| p.name == "StreamingLevels" && p.tag_type == "ArrayProperty" && p.size >= 4);
    let mut all = Vec::new();
    if let Some(list) = list {
        let n = read_i32_le(&world_ser, list.value_offset).max(0) as usize;
        if 4 + n * 4 > list.size {
            return Err("World settings have an unexpected layout".into());
        }
        all = (0..n).map(|k| read_i32_le(&world_ser, list.value_offset + 4 + k * 4)).filter(|r| !drop.contains(r)).collect();
    }
    all.extend(refs);
    let mut value = (all.len() as i32).to_le_bytes().to_vec();
    for r in &all {
        value.extend_from_slice(&r.to_le_bytes());
    }
    if let Some(list) = list {
        let at = list.value_offset;
        write_i32_le(&mut world_ser, at - 8, value.len() as i32);
        world_ser.splice(at..at + list.size, value);
    } else {
        let first = props.first().ok_or("World settings have an unexpected layout")?;
        // A property tag is 24 bytes, so the first one starts that far before its value.
        let start = first.value_offset.checked_sub(24).ok_or("World settings have an unexpected layout")?;
        let mut prop = Vec::new();
        let (n, t) = (ensure_name(upk, added_names, "StreamingLevels"), ensure_name(upk, added_names, "ArrayProperty"));
        push_prop_tag(&mut prop, n, t, value.len() as i32);
        prop.extend(value);
        world_ser.splice(start..start, prop);
    }
    replacements.push((info, world_ser));
    Ok(())
}

/// Puts the arena of `source` (a map's main file) into each of the other `maps`. Each keeps its own surroundings: its
/// arena pieces are hidden, in the main file and in the pieces it loads. Reads the files as they are, so a sky put in
/// before stays. Returns how many maps changed and what went wrong with the others.
pub fn put_arena_into_maps(cooked_dir: &Path, source: &str, maps: &[String]) -> Result<(usize, Vec<String>), String> {
    ensure_rl_closed_for_write(cooked_dir)?;
    let on_disk: std::collections::HashMap<String, PathBuf> = fs::read_dir(cooked_dir)
        .map(|rd| rd.flatten().map(|e| (e.file_name().to_string_lossy().to_ascii_lowercase(), e.path())).collect())
        .unwrap_or_default();
    let file = |name: &str| on_disk.get(&format!("{}.upk", name.to_ascii_lowercase())).cloned();
    let pristine = |path: &Path| {
        let bak = bak_path_for(path);
        if bak.is_file() { bak } else { path.to_path_buf() }
    };
    let write = |path: &Path, bytes: Vec<u8>| -> Result<(), String> {
        write_game_file(path, bytes)
    };

    let source_path = file(source.trim_end_matches(".upk")).ok_or_else(|| format!("{source} is not in your game folder"))?;
    let (upk, raw) = unpack_upk_from_disk(&pristine(&source_path))?;
    // The source's own arena files, then the arena cut out of its main file.
    let mut load: Vec<String> = streaming(&upk).into_iter().map(|(_, n)| n).filter(|n| is_arena_file(n) && file(n).is_some()).collect();
    if let Some(slot) = file(CARRIER) {
        let (slot_upk, _) = unpack_upk_from_disk(&pristine(&slot))?;
        let slot_guid = extract_package_guid(&slot_upk.file_bytes);
        if let Some(bytes) = cut_out_arena(&upk, &raw, &slot_upk.key, slot_guid)? {
            verify_written_upk(&bytes, &slot, None)?;
            write(&slot, bytes)?;
            load.push(CARRIER.into());
        }
    }
    if load.is_empty() {
        return Err(format!("Found no arena to take from {source}"));
    }

    let results: Vec<Result<Vec<String>, String>> = maps
        .par_iter()
        .filter(|map| !map.eq_ignore_ascii_case(source))
        .map(|map| {
            let path = cooked_dir.join(map);
            // The pieces it loads besides its arena can hold arena parts too.
            let (own, _) = unpack_upk_from_disk(&path).map_err(|e| format!("{map}: {e}"))?;
            let pieces: Vec<String> = streaming(&own).into_iter().map(|(_, n)| n).filter(|n| !is_arena_file(n)).collect();
            if let Some(bytes) = edit_level(&path, &load).map_err(|e| format!("{map}: {e}"))? {
                write(&path, bytes).map_err(|e| format!("{map}: {e}"))?;
            }
            Ok(pieces)
        })
        .collect();

    let mut pieces: Vec<String> =
        results.iter().filter_map(|r| r.as_ref().ok()).flatten().map(|n| n.to_ascii_lowercase()).collect();
    pieces.sort();
    pieces.dedup();
    let piece_errors: Vec<String> = pieces
        .par_iter()
        .filter_map(|n| file(n))
        .filter_map(|path| {
            let done = edit_level(&path, &[]).and_then(|built| built.map_or(Ok(()), |b| write(&path, b)));
            done.err().map(|e| format!("{}: {e}", path.display()))
        })
        .collect();

    clear_rl_texture_cache();
    let done = results.iter().filter(|r| r.is_ok()).count();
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
