//! Seeing through the ball.
//!
//! The match ball's material is opaque and has no opacity input, so even a picture with holes in it hides what is
//! behind. This turns the material translucent in place instead of replacing it: same material, same textures, same
//! lighting, but blended so a car behind the ball shows through. Panels, seams and rotation stay readable, which a
//! picture with holes could not show. Nothing outside the material changes, so the ball's mesh, its collision and its
//! archetype stay as the game has them, and the opponent's copy of the ball is unaffected.

use super::*;

/// The material the match ball is drawn with in `GameInfo_Soccar_SF.upk`.
const BALL_MATERIAL: &str = "Ball_Default.Materials.MAT_Ball_V3";
/// How much of the shell stays: low enough to see a car through it, high enough to keep the ball readable.
pub const SHELL_OPACITY: f32 = 0.4;

fn ball_material(upk: &UnpackedUpk) -> Option<usize> {
    upk.exports.iter().position(|e| upk.full_export_path(e.index).eq_ignore_ascii_case(BALL_MATERIAL))
}

/// One input struct of the material, exactly as the game's own are laid out (36 bytes): the expression that feeds
/// it, and the terminator. The struct itself only holds that one tag, the `ScalarMaterialInput` name sits in front
/// of it in the outer property.
fn input_struct(expression_name: i32, object_prop: i32, none: i32, expression: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(36);
    push_fname(&mut out, expression_name);
    push_fname(&mut out, object_prop);
    out.extend_from_slice(&4i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&expression.to_le_bytes());
    push_fname(&mut out, none);
    out
}

/// Where a property's tag begins, given where its value begins.
fn tag_start(p: &crate::upk_engine::ParsedProperty) -> usize {
    let extra = match p.tag_type.as_str() {
        "StructProperty" | "ByteProperty" => 8,
        _ => 0,
    };
    p.value_offset.saturating_sub(24 + extra)
}

/// Rebuilds the material so it is translucent with a constant opacity. Returns the serial and the one scalar
/// parameter expression it reads the opacity from.
fn see_through_serial(upk: &UnpackedUpk, added_names: &mut Vec<String>, added_imports: &mut Vec<AddedImportSpec>, index: usize, outer_ref: i32) -> Option<(Vec<u8>, Vec<(&'static str, Vec<u8>)>)> {
    let exp = &upk.exports[index];
    let serial = &upk.file_bytes[exp.serial_offset..exp.serial_offset + exp.serial_size];
    let (start, end, props) = find_props_bounds_extra(upk, added_names, serial)?;

    // The scalar parameter class, so the game knows what the new expression is.
    let engine = ensure_import(upk, added_imports, added_names, "Core", "Package", 0, "Engine");
    let _scalar_cls = ensure_import(upk, added_imports, added_names, "Core", "Class", engine, "MaterialExpressionScalarParameter");
    let none = ensure_name(upk, added_names, "None");
    let opacity_prop = ensure_name(upk, added_names, "Opacity");
    let expression_field = ensure_name(upk, added_names, "Expression");
    let _object_prop = ensure_name(upk, added_names, "Object");
    let object_prop_ty = ensure_name(upk, added_names, "ObjectProperty");
    let scalar_input = ensure_name(upk, added_names, "ScalarMaterialInput");
    let expressions_prop = ensure_name(upk, added_names, "Expressions");
    let array_prop = ensure_name(upk, added_names, "ArrayProperty");
    let two_sided_prop = ensure_name(upk, added_names, "TwoSided");
    let blend_prop = ensure_name(upk, added_names, "BlendMode");
    let byte_prop = ensure_name(upk, added_names, "ByteProperty");
    let bool_prop = ensure_name(upk, added_names, "BoolProperty");
    let blend_enum = ensure_name(upk, added_names, "EBlendMode");
    let translucent = ensure_name(upk, added_names, "BLEND_Translucent");
    let param_field = ensure_name(upk, added_names, "ParameterName");
    let default_field = ensure_name(upk, added_names, "DefaultValue");
    let name_prop = ensure_name(upk, added_names, "NameProperty");
    let float_prop = ensure_name(upk, added_names, "FloatProperty");
    let struct_prop = ensure_name(upk, added_names, "StructProperty");
    let guid_field = ensure_name(upk, added_names, "ExpressionGUID");
    let material_field = ensure_name(upk, added_names, "Material");
    let guid_struct = ensure_name(upk, added_names, "Guid");
    let param_name = ensure_name(upk, added_names, "SeeThroughOpacity");

    // The one expression is appended after the last export.
    let expr_index = (upk.exports.len() + 1) as i32;

    let mut out = serial[..start].to_vec();
    let mut wrote_opacity = false;
    for p in &props {
        let from = tag_start(p);
        let to = p.value_offset + p.size;
        match p.name.as_str() {
            // Written again below, in case another feature already added them.
            "Opacity" | "BlendMode" | "TwoSided" => {}
            "Expressions" => {
                // ArrayProperty value: count, then the list. The item is the new expression, appended last.
                push_prop_tag(&mut out, expressions_prop, array_prop, (p.size + 4) as i32);
                let old_count = read_i32_le(serial, p.value_offset).max(0);
                out.extend_from_slice(&(old_count + 1).to_le_bytes());
                out.extend_from_slice(&serial[p.value_offset + 4..to]);
                out.extend_from_slice(&expr_index.to_le_bytes());
            }
            _ => out.extend_from_slice(serial.get(from..to)?),
        }
        if p.name == "SpecularPower" {
            // Next to the other inputs, where the game keeps them.
            push_prop_tag(&mut out, opacity_prop, struct_prop, 36);
            push_fname(&mut out, scalar_input);
            out.extend_from_slice(&input_struct(expression_field, object_prop_ty, none, expr_index));
            wrote_opacity = true;
        }
        if p.name == "bUsedWithStaticLighting" {
            push_prop_tag(&mut out, blend_prop, byte_prop, 8);
            push_fname(&mut out, blend_enum);
            push_fname(&mut out, translucent);
            // Both sides, so the far wall of the shell shows too and the ball keeps its round look.
            push_prop_tag(&mut out, two_sided_prop, bool_prop, 0);
            out.push(1);
        }
    }
    if !wrote_opacity {
        let at = props.iter().find(|p| p.name == "SpecularPower").map(|p| p.value_offset + p.size).unwrap_or(start).min(out.len());
        push_prop_tag(&mut out, opacity_prop, struct_prop, 36);
        push_fname(&mut out, scalar_input);
        let mut add = Vec::new();
        add.extend_from_slice(&input_struct(expression_field, object_prop_ty, none, expr_index));
        out.splice(at..at, add);
    }
    // The terminator is one FName, index and number, then the rest of the serial.
    push_fname(&mut out, none);
    // Everything after the properties: the bank of references this material's bytecode uses, and its object map.
    // Rebuilding it would mean renumbering, so the original is kept verbatim. Entries the game's own expressions
    // use stay where they are, which is why the new expression adds none.
    out.extend_from_slice(serial.get(end..)?);

    // The scalar parameter itself, holding the opacity. Same layout as the game's own parameters: the class
    // first, then the values, then the one-FName terminator. The game checks the size while parsing.
    let mut ex = (-1i32).to_le_bytes().to_vec();
    push_prop_tag(&mut ex, default_field, float_prop, 4);
    ex.extend_from_slice(&SHELL_OPACITY.to_le_bytes());
    push_prop_tag(&mut ex, param_field, name_prop, 8);
    ex.extend_from_slice(&param_name.to_le_bytes());
    ex.extend_from_slice(&0i32.to_le_bytes());
    push_prop_tag(&mut ex, guid_field, struct_prop, 16);
    push_fname(&mut ex, guid_struct);
    ex.extend_from_slice(&[0x5Au8; 16]);
    push_prop_tag(&mut ex, material_field, object_prop_ty, 4);
    ex.extend_from_slice(&(outer_ref as i32).to_le_bytes());
    push_fname(&mut ex, none);

    Some((out, vec![("SeeThroughOpacity", ex)]))
}


/// Adds the see-through shell to the ball material of one package, as part of the caller's rebuild: the
/// rewritten material is pushed into `replacements`, and the returned export is the expression it now reads.
/// Returns an empty vector for packages that have no ball material of their own, so a mode package is simply
/// left as it is.
pub fn see_through_in_package(
    upk: &UnpackedUpk,
    replacements: &mut Vec<(usize, Vec<u8>)>,
    added_names: &mut Vec<String>,
    added_imports: &mut Vec<AddedImportSpec>,
) -> Result<Vec<AddedExportSpec>, String> {
    let Some(index) = ball_material(upk) else {
        return Ok(Vec::new());
    };
    let self_ref = upk.exports[index].index as i32;
    // The flags every material expression in this package carries (no Public, no Standalone), taken from a real
    // one: the template is the material, which is flagged differently.
    let expr_flags = upk
        .exports
        .iter()
        .find(|e| e.class_index < 0 && upk.resolve_name(upk.imports[(-e.class_index - 1) as usize].object_name).starts_with("MaterialExpression"))
        .map(|e| e.object_flags);
    // The class, so the game knows what the new expression is. Created before the names are resolved below.
    let engine = ensure_import(upk, added_imports, added_names, "Core", "Package", 0, "Engine");
    let cls = ensure_import(upk, added_imports, added_names, "Core", "Class", engine, "MaterialExpressionScalarParameter");
    let (serial, extra) = see_through_serial(upk, added_names, added_imports, index, self_ref)
        .ok_or("The ball material has an unexpected layout")?;
    replacements.push((index, serial));
    Ok(extra
        .into_iter()
        .map(|(name, bytes)| AddedExportSpec {
            name: name.into(),
            template_exp_idx: index,
            override_class: Some(cls),
            override_outer: Some(self_ref),
            clear_archetype: true,
            override_flags: expr_flags,
            serial_bytes: bytes,
        })
        .collect())
}

/// The mode packages that carry the standard ball as their own copies.
fn mode_packages(cooked_dir: &Path, all_modes: bool) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for name in ["GameInfo_Soccar_SF.upk", "Mutators_SF.upk"] {
        let p = cooked_dir.join(name);
        if p.is_file() {
            out.push(p);
        }
    }
    if all_modes {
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
                    && low != "gameinfo_replay_sf.upk"
                {
                    out.push(e.path());
                }
            }
        }
        if let Some(p) = [cooked_dir.join("Mutators_Balls_SF.upk")].into_iter().find(|p| p.is_file()) {
            out.push(p);
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Applies the shell to one package, always starting from its pristine copy so switching it off simply drops it.
fn see_through_one(pkg_path: &Path) -> Result<bool, String> {
    let bak = bak_path_for(pkg_path);
    let pristine = if bak.is_file() { bak } else { pkg_path.to_path_buf() };
    let (upk, raw) = unpack_upk_from_disk(&pristine)?;
    let mut replacements = Vec::new();
    let (mut added_names, mut added_imports) = (Vec::new(), Vec::new());
    let added = see_through_in_package(&upk, &mut replacements, &mut added_names, &mut added_imports)?;
    if added.is_empty() {
        return Ok(false);
    }
    let built = rebuild_upk_full_to_vec(&raw, &upk, &upk.file_bytes, &replacements, &added, &added_imports, &added_names, &upk.key)?;
    verify_written_upk(&built, pkg_path, None)?;
    write_game_file(pkg_path, built)?;
    Ok(true)
}

/// Puts the see-through shell on the ball in the standard modes. `all_modes` covers Hoops, Snow Day and the
/// rest as well. Nothing changes for the opponent: only the local copy of the material is edited.
pub fn set_ball_see_through(cooked_dir: &Path, on: bool, all_modes: bool) -> Result<(), String> {
    ensure_rl_closed_for_write(cooked_dir)?;
    if !on {
        return Ok(());
    }
    let pkgs = mode_packages(cooked_dir, all_modes);
    let done: Vec<bool> = pkgs
        .par_iter()
        .filter_map(|p| see_through_one(p).ok())
        .collect();
    if !done.iter().any(|&b| b) {
        return Err("The ball material was not found in any package".into());
    }
    clear_rl_texture_cache();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real package shipped next to the crate, or one named by `RL_TEST_UPK`. Copied to a temp dir first,
    /// because the builder writes into the folder it is given.
    fn real_package() -> Option<std::path::PathBuf> {
        let raw = match std::env::var("RL_TEST_UPK") {
            Ok(p) => std::path::PathBuf::from(p),
            Err(_) => std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("RL Swapper/Backups/Pristine Vault/GameInfo_Soccar_SF.upk"),
        };
        if !raw.is_file() {
            return None;
        }
        let dir = std::env::temp_dir().join("ug_see_through_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).ok()?;
        let p = dir.join("GameInfo_Soccar_SF.upk");
        fs::copy(raw, &p).ok()?;
        Some(p)
    }

    #[test]
    fn the_shell_reads_as_a_translucent_two_sided_material() {
        let Some(path) = real_package() else { return };
        let dir = path.parent().unwrap();
        set_ball_see_through(dir, true, false).unwrap();

        let (upk, _) = unpack_upk_from_disk(&path).unwrap();
        let idx = ball_material(&upk).unwrap();
        let e = &upk.exports[idx];
        let ser = &upk.file_bytes[e.serial_offset..e.serial_offset + e.serial_size];
        let (end, ok) = find_props_bounds_extra(&upk, &[], ser).map(|(_, e, _)| (e, true)).unwrap_or((0, false));
        assert!(ok);
        assert_eq!(end, ser.len() - 332, "the serial tail (reference bank) must stay intact");

        let (_, props, ok) = parse_property_stream_with_extra(&upk, &[], ser, 4);
        assert!(ok, "the whole material must still parse");
        let val = |n: &str| props.iter().find(|p| p.name == n).map(|p| p.value_offset);
        let blend = val("BlendMode").expect("a blend mode");
        assert_eq!(upk.resolve_name(read_i32_le(ser, blend)), "BLEND_Translucent");
        let two = val("TwoSided").expect("two sided");
        assert_eq!(ser[two], 1, "both sides, so the far shell wall shows");
        let op = val("Opacity").expect("an opacity input");
        let expr = read_i32_le(ser, op + 24);
        assert_eq!(expr, upk.exports.len() as i32, "feeds from the new expression");

        // The expression is the last export, holds the constant and points back at the material.
        let x = upk.exports.last().unwrap();
        assert_eq!(x.index as i32, expr);
        assert_eq!(x.outer_index, e.index as i32);
        // Same flags as the game's own expressions, not the material's (which are Public + Standalone).
        assert_eq!(x.object_flags, 0x0007_0001_0000_0000, "expression flags");
        let xs = &upk.file_bytes[x.serial_offset..x.serial_offset + x.serial_size];
        // The game checks this while parsing and aborts with "Serial size mismatch" if it is off.
        assert_eq!(xs.len(), 148, "expression serial: 4 net index, 28 DefaultValue, 32 ParameterName, 40 ExpressionGUID, 28 Material, 8 terminator, 8 tag headers");
        let (_, xp, ok) = parse_property_stream_with_extra(&upk, &[], xs, 4);
        assert!(ok);
        assert_eq!(xp.len(), 4, "net index, DefaultValue, ParameterName, ExpressionGUID and Material");
        let dv = xp.iter().find(|p| p.name == "DefaultValue").map(|p| p.value_offset).unwrap();
        assert!((read_f32_le(xs, dv) - SHELL_OPACITY).abs() < 1e-6);
        let pn = xp.iter().find(|p| p.name == "ParameterName").map(|p| p.value_offset).unwrap();
        assert_eq!(upk.resolve_name(read_i32_le(xs, pn)), "SeeThroughOpacity");
        let mt = xp.iter().find(|p| p.name == "Material").map(|p| p.value_offset).unwrap();
        assert_eq!(read_i32_le(xs, mt), e.index as i32);
    }
}
