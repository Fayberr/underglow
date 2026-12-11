//! Draws stadium scenery and pitch details over the original level. The donor's mesh and material
//! assets are referenced by their installed package paths. Its level, actors and scripts never run.

use super::{
    cage::streaming, ensure_name, find_props_bounds_extra, push_fname, push_prop_tag, sky,
};
use crate::upk_engine::{
    bak_path_for, clear_rl_texture_cache, ensure_rl_closed_for_write, find_export_properties,
    read_i32_le, rebuild_upk_full_to_vec, unpack_upk_from_disk, verify_written_upk,
    write_game_file, AddedExportSpec, AddedImportSpec, ExportEntry, ParsedProperty, UnpackedUpk,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Layer {
    Scenery,
    Surface,
    Lines,
    Goals,
    Walls,
    PitchTrim,
}

fn visual_layer(mesh: &str, file: &Path) -> Option<Layer> {
    let name = mesh.to_ascii_lowercase();
    if sky::is_sky_dome_mesh_name(mesh)
        || [
            "collision",
            "boost",
            "pickup",
            "invisible",
            "occluder",
            "fog",
            "lightbeam",
            "sprite",
            "fieldnet",
            "glass",
            "ffcage",
        ]
        .iter()
        .any(|part| name.contains(part))
        || matches!(
            name.as_str(),
            "ff_side" | "ff_roof" | "ff_goal" | "plane32768" | "metalcage"
        )
    {
        return None;
    }

    let stem = file.file_stem()?.to_str()?.to_ascii_lowercase();
    if !name.contains("oob")
        && (super::is_cage_mesh(mesh)
            || [
                "floor",
                "line",
                "sideline",
                "fieldframe",
                "goalbase",
                "centergrate",
            ]
            .iter()
            .any(|part| name.starts_with(part)))
    {
        return Some(
            if name.contains("grass")
                || name.starts_with("floor")
                || name.ends_with("fieldground001")
            {
                Layer::Surface
            } else if name.contains("line") {
                Layer::Lines
            } else if name.contains("goal") {
                Layer::Goals
            } else if name.contains("wall") {
                Layer::Walls
            } else {
                Layer::PitchTrim
            },
        );
    }
    if ["_oob", "_grounds", "_buildings", "_stands"]
        .iter()
        .any(|part| stem.contains(part))
        || [
            "oob",
            "stadium",
            "stands",
            "building",
            "bleacher",
            "crowd",
            "terrain",
            "mountain",
            "city",
            "monorail",
            "station_",
            "bridge",
            "billboard",
            "arch",
            "statue",
            "trees",
            "seatbase",
        ]
        .iter()
        .any(|part| name.contains(part))
        || name.starts_with("base_")
    {
        return Some(Layer::Scenery);
    }
    None
}

fn native_file(path: &Path) -> PathBuf {
    let backup = bak_path_for(path);
    if backup.is_file() {
        backup
    } else {
        path.to_owned()
    }
}

fn open_map(path: &Path) -> Result<(UnpackedUpk, Vec<u8>), String> {
    unpack_upk_from_disk(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn map_pieces(main: &Path, files: &HashMap<String, PathBuf>) -> Result<BTreeSet<PathBuf>, String> {
    let mut pieces = BTreeSet::new();
    let mut remaining = vec![main.to_owned()];
    while let Some(path) = remaining.pop() {
        if !pieces.insert(path.clone()) {
            continue;
        }
        let (upk, _) = open_map(&native_file(&path))?;
        for (_, package) in streaming(&upk) {
            let key = format!("{}.upk", package.to_ascii_lowercase());
            if let Some(piece) = files.get(&key) {
                remaining.push(piece.clone());
            }
        }
    }
    Ok(pieces)
}

fn serial<'a>(upk: &'a UnpackedUpk, export: &ExportEntry) -> &'a [u8] {
    &upk.file_bytes[export.serial_offset..export.serial_offset + export.serial_size]
}

fn level_actor_refs(upk: &UnpackedUpk) -> Option<(&ExportEntry, Range<usize>)> {
    let level = upk
        .exports
        .iter()
        .find(|e| upk.export_class_name(e) == "Level")?;
    let data = serial(upk, level);
    let start = (0..256.min(data.len().saturating_sub(11)))
        .step_by(4)
        .find(|&at| {
            let world = read_i32_le(data, at + 8);
            read_i32_le(data, at) == level.index as i32
                && world > 0
                && upk
                    .exports
                    .get(world as usize - 1)
                    .is_some_and(|e| upk.export_class_name(e) == "WorldInfo")
        })?
        + 8;
    let count = usize::try_from(read_i32_le(data, start - 4)).ok()?;
    let end = start.checked_add(count.checked_mul(4)?)?;
    (count != 0 && end <= data.len()).then_some((level, start..end))
}

fn object_name(upk: &UnpackedUpk, reference: i32) -> Option<&str> {
    if reference > 0 {
        upk.exports
            .get(reference as usize - 1)
            .map(|e| upk.resolve_name(e.object_name))
    } else if reference < 0 {
        upk.imports
            .get(reference.unsigned_abs() as usize - 1)
            .map(|i| upk.resolve_name(i.object_name))
    } else {
        None
    }
}

/// A real asset in a donor file, or an import that donor already resolves. All outer objects
/// must be package groups. References into actors or to numbered transient objects are skipped.
#[derive(Debug)]
struct Asset {
    groups: Vec<String>,
    name: String,
    class: String,
}

impl Asset {
    fn package_is_installed(&self, files: &HashMap<String, PathBuf>) -> bool {
        self.groups
            .first()
            .is_some_and(|group| files.contains_key(&format!("{}.upk", group.to_ascii_lowercase())))
    }
}

fn asset(upk: &UnpackedUpk, file: &Path, mut reference: i32, material: bool) -> Option<Asset> {
    let local = reference > 0;
    let mut chain = Vec::new();
    while reference != 0 && chain.len() < 12 {
        let (name, number, class, outer) = if reference > 0 {
            let e = upk.exports.get(reference as usize - 1)?;
            (
                e.object_name,
                e.object_name_num,
                upk.export_class_name(e),
                e.outer_index,
            )
        } else {
            let i = upk.imports.get(reference.unsigned_abs() as usize - 1)?;
            (
                i.object_name,
                i.object_name_num,
                upk.resolve_name(i.class_name),
                i.outer_index,
            )
        };
        let name = upk.resolve_name(name);
        if number != 0
            || name.is_empty()
            || name == "None"
            || (!chain.is_empty() && class != "Package")
        {
            return None;
        }
        chain.push((name, class));
        reference = outer;
    }
    let (name, class) = *chain.first()?;
    let expected = if material {
        [
            "Material",
            "MaterialInstanceConstant",
            "MaterialInstanceTimeVarying",
        ]
        .contains(&class)
    } else {
        class == "StaticMesh"
    };
    if reference != 0 || !expected || (!local && chain.len() < 2) {
        return None;
    }
    let mut groups = Vec::new();
    if local {
        groups.push(file.file_stem()?.to_str()?.to_owned());
    }
    groups.extend(chain[1..].iter().rev().map(|(name, _)| (*name).to_owned()));
    Some(Asset {
        groups,
        name: name.into(),
        class: class.into(),
    })
}

struct Placement {
    file: PathBuf,
    layer: Layer,
    mesh: Asset,
    materials: Vec<Option<Asset>>,
    component_transform: Vec<TransformProperty>,
    actor_transform: Vec<TransformProperty>,
}

struct TransformProperty {
    name: String,
    kind: String,
    struct_name: String,
    value: Vec<u8>,
}

fn transform(data: &[u8], props: &[ParsedProperty], names: &[&str]) -> Vec<TransformProperty> {
    props
        .iter()
        .filter(|p| names.contains(&p.name.as_str()))
        .filter(|p| {
            (p.tag_type == "StructProperty" && p.size == 12)
                || (p.tag_type == "FloatProperty" && p.size == 4)
        })
        .map(|p| TransformProperty {
            name: p.name.clone(),
            kind: p.tag_type.clone(),
            struct_name: p.struct_name.clone(),
            value: data[p.value_offset..p.value_offset + p.size].to_vec(),
        })
        .collect()
}

/// Includes only components placed by the level. Collision, sky and scripted or dynamic actors
/// keep their original render data. Cooked collections store placement on each component.
fn visit_meshes(
    upk: &UnpackedUpk,
    mut visit: impl FnMut(&ExportEntry, &ExportEntry, i32, &[ParsedProperty]),
) {
    let Some((level, range)) = level_actor_refs(upk) else {
        return;
    };
    let owners: HashSet<_> = serial(upk, level)[range]
        .chunks_exact(4)
        .map(|b| read_i32_le(b, 0))
        .collect();
    for e in &upk.exports {
        if e.outer_index <= 0
            || !owners.contains(&e.outer_index)
            || upk.export_class_name(e) != "StaticMeshComponent"
        {
            continue;
        }
        let actor = &upk.exports[e.outer_index as usize - 1];
        if !matches!(
            upk.export_class_name(actor),
            "StaticMeshActor" | "StaticMeshCollectionActor" | "GroundStaticMeshActor_TA"
        ) {
            continue;
        }
        let props = find_export_properties(upk, e, &upk.file_bytes);
        if let Some(mesh) = props
            .iter()
            .find(|p| p.name == "StaticMesh" && p.tag_type == "ObjectProperty" && p.size == 4)
        {
            let reference = read_i32_le(serial(upk, e), mesh.value_offset);
            visit(e, actor, reference, &props);
        }
    }
}

struct Donor {
    files: BTreeSet<PathBuf>,
    visuals: Vec<Placement>,
}

fn read_donor(
    main: &Path,
    scenery: bool,
    files: &HashMap<String, PathBuf>,
) -> Result<Donor, String> {
    let pieces = map_pieces(main, files)?;
    let mut visuals = Vec::new();
    for file in &pieces {
        let (upk, _) = open_map(&native_file(file))?;
        visit_meshes(&upk, |e, actor, mesh_ref, props| {
            let data = serial(&upk, e);
            let Some(layer) = object_name(&upk, mesh_ref).and_then(|name| visual_layer(name, file))
            else {
                return;
            };
            if (layer == Layer::Scenery) != scenery
                || props
                    .iter()
                    .any(|p| p.name == "HiddenGame" && data[p.value_offset] != 0)
            {
                return;
            }
            let Some(mesh) = asset(&upk, file, mesh_ref, false) else {
                return;
            };
            if !mesh.package_is_installed(files) {
                return;
            }
            let materials = props
                .iter()
                .find(|p| p.name == "Materials" && p.tag_type == "ArrayProperty" && p.size >= 4)
                .map(|p| &data[p.value_offset + 4..p.value_offset + p.size])
                .into_iter()
                .flat_map(|data| data.chunks_exact(4))
                .map(|entry| {
                    asset(&upk, file, read_i32_le(entry, 0), true)
                        .filter(|m| m.package_is_installed(files))
                })
                .collect();
            let actor_props = find_export_properties(&upk, actor, &upk.file_bytes);
            let actor_data = serial(&upk, actor);
            if actor_props
                .iter()
                .any(|p| p.name == "bHidden" && actor_data[p.value_offset] != 0)
            {
                return;
            }
            visuals.push(Placement {
                file: file.clone(),
                layer,
                mesh,
                materials,
                component_transform: transform(
                    data,
                    props,
                    &["Translation", "Rotation", "Scale", "Scale3D"],
                ),
                actor_transform: transform(
                    actor_data,
                    &actor_props,
                    &[
                        "Location",
                        "Rotation",
                        "DrawScale",
                        "DrawScale3D",
                        "PrePivot",
                    ],
                ),
            });
        });
    }
    if visuals.is_empty() {
        return Err(format!(
            "{} has no supported static visuals for this option",
            main.display()
        ));
    }
    Ok(Donor {
        files: pieces,
        visuals,
    })
}

struct VisualEdit<'a> {
    upk: &'a UnpackedUpk,
    names: Vec<String>,
    imports: Vec<AddedImportSpec>,
    exports: Vec<AddedExportSpec>,
}

impl VisualEdit<'_> {
    fn name(&mut self, value: &str) -> i32 {
        ensure_name(self.upk, &mut self.names, value)
    }

    fn asset_ref(&mut self, asset: &Asset) -> i32 {
        let mut outer = 0;
        for group in &asset.groups {
            outer = sky::ensure_import(
                self.upk,
                &mut self.imports,
                &mut self.names,
                "Core",
                "Package",
                outer,
                group,
            );
        }
        sky::ensure_import(
            self.upk,
            &mut self.imports,
            &mut self.names,
            "Engine",
            &asset.class,
            outer,
            &asset.name,
        )
    }

    fn property(&mut self, serial: &mut Vec<u8>, name: &str, kind: &str, value: &[u8]) {
        push_prop_tag(
            serial,
            self.name(name),
            self.name(kind),
            if kind == "BoolProperty" {
                0
            } else {
                value.len() as i32
            },
        );
        serial.extend_from_slice(value);
    }

    fn array(&mut self, serial: &mut Vec<u8>, name: &str, refs: &[i32]) {
        let mut value = Vec::with_capacity(4 + 4 * refs.len());
        value.extend_from_slice(&(refs.len() as i32).to_le_bytes());
        value.extend(refs.iter().flat_map(|r| r.to_le_bytes()));
        self.property(serial, name, "ArrayProperty", &value);
    }

    fn write_transform(&mut self, serial: &mut Vec<u8>, props: &[TransformProperty]) {
        for prop in props {
            if !prop.struct_name.is_empty() {
                push_prop_tag(
                    serial,
                    self.name(&prop.name),
                    self.name(&prop.kind),
                    prop.value.len() as i32,
                );
                push_fname(serial, self.name(&prop.struct_name));
                serial.extend_from_slice(&prop.value);
            } else {
                self.property(serial, &prop.name, &prop.kind, &prop.value);
            }
        }
    }

    fn actor(
        &mut self,
        level_ref: i32,
        actor_template: usize,
        component_template: usize,
        visual: &Placement,
    ) -> i32 {
        let id = self.exports.len() / 2;
        let actor = (self.upk.exports.len() + self.exports.len() + 1) as i32;
        let component = actor + 1;
        let none = self.name("None");
        let mut actor_data = (-1i32).to_le_bytes().to_vec();
        self.property(
            &mut actor_data,
            "StaticMeshComponent",
            "ObjectProperty",
            &component.to_le_bytes(),
        );
        self.array(&mut actor_data, "Components", &[component]);
        for name in ["bCollideActors", "bBlockActors"] {
            self.property(&mut actor_data, name, "BoolProperty", &[0]);
        }
        self.write_transform(&mut actor_data, &visual.actor_transform);
        push_fname(&mut actor_data, none);
        self.exports.push(AddedExportSpec {
            name: format!("UnderglowArenaVisual_{id}"),
            template_exp_idx: actor_template,
            override_class: None,
            override_outer: Some(level_ref),
            clear_archetype: true,
            override_flags: None,
            serial_bytes: actor_data,
        });

        let mut data = (-1i32).to_le_bytes().to_vec();
        let mesh = self.asset_ref(&visual.mesh);
        self.property(
            &mut data,
            "StaticMesh",
            "ObjectProperty",
            &mesh.to_le_bytes(),
        );
        let materials: Vec<_> = visual
            .materials
            .iter()
            .map(|material| material.as_ref().map_or(0, |m| self.asset_ref(m)))
            .collect();
        if materials.iter().any(|&r| r != 0) {
            self.array(&mut data, "Materials", &materials);
        }
        for name in [
            "CollideActors",
            "BlockActors",
            "BlockZeroExtent",
            "BlockNonZeroExtent",
            "BlockRigidBody",
            "CanBlockCamera",
            "bBlockFootPlacement",
        ] {
            self.property(&mut data, name, "BoolProperty", &[0]);
        }
        self.property(&mut data, "bDisableAllRigidBody", "BoolProperty", &[1]);
        self.write_transform(&mut data, &visual.component_transform);
        push_fname(&mut data, none);
        data.extend_from_slice(&0i32.to_le_bytes()); // No baked LOD lighting data for the additional component.
        self.exports.push(AddedExportSpec {
            name: format!("UnderglowArenaMesh_{id}"),
            template_exp_idx: component_template,
            override_class: None,
            override_outer: Some(actor),
            clear_archetype: true,
            override_flags: None,
            serial_bytes: data,
        });
        actor
    }
}

fn render_edit(
    path: &Path,
    new_visuals: &[&Placement],
    hide: &BTreeSet<Layer>,
) -> Result<Option<Vec<u8>>, String> {
    let (upk, raw) = open_map(path)?;
    let mut edit = VisualEdit {
        upk: &upk,
        names: Vec::new(),
        imports: Vec::new(),
        exports: Vec::new(),
    };
    let mut replacements = Vec::new();
    if !hide.is_empty() {
        visit_meshes(&upk, |e, _, mesh, props| {
            if !object_name(&upk, mesh)
                .and_then(|name| visual_layer(name, path))
                .is_some_and(|layer| hide.contains(&layer))
            {
                return;
            }
            let mut data = serial(&upk, e).to_vec();
            if let Some(hidden) = props
                .iter()
                .find(|p| p.name == "HiddenGame" && p.tag_type == "BoolProperty")
            {
                if data[hidden.value_offset] != 0 {
                    return;
                }
                data[hidden.value_offset] = 1;
            } else if let Some((_, end, _)) = find_props_bounds_extra(&upk, &[], &data) {
                let mut hidden = Vec::new();
                edit.property(&mut hidden, "HiddenGame", "BoolProperty", &[1]);
                data.splice(end - 8..end - 8, hidden);
            } else {
                return;
            }
            replacements.push((e.index - 1, data));
        });
    }
    if !new_visuals.is_empty() {
        let (level, range) =
            level_actor_refs(&upk).ok_or("Could not read the native level actor list")?;
        let actor_template = upk
            .exports
            .iter()
            .position(|e| upk.export_class_name(e) == "StaticMeshActor")
            .ok_or("No native static mesh actor template")?;
        let component_template = upk
            .exports
            .iter()
            .position(|e| upk.export_class_name(e) == "StaticMeshComponent")
            .ok_or("No native static mesh component template")?;
        let mut data = serial(&upk, level).to_vec();
        let count = read_i32_le(&data, range.start - 4) + new_visuals.len() as i32;
        data[range.start - 4..range.start].copy_from_slice(&count.to_le_bytes());
        let refs = new_visuals.iter().flat_map(|visual| {
            edit.actor(
                level.index as i32,
                actor_template,
                component_template,
                visual,
            )
            .to_le_bytes()
        });
        data.splice(range.end..range.end, refs);
        replacements.push((level.index - 1, data));
    }
    if replacements.is_empty() {
        return Ok(None);
    }
    let built = rebuild_upk_full_to_vec(
        &raw,
        &upk,
        &upk.file_bytes,
        &replacements,
        &edit.exports,
        &edit.imports,
        &edit.names,
        &upk.key,
    )?;
    verify_written_upk(&built, path, None)?;
    Ok(Some(built))
}

pub(crate) fn apply_visual_layers(
    cooked: &Path,
    targets: &[PathBuf],
    surroundings: Option<&Path>,
    pitch: Option<&Path>,
) -> Result<(usize, Vec<String>), String> {
    ensure_rl_closed_for_write(cooked)?;
    let files: HashMap<_, _> = fs::read_dir(cooked)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| {
            (
                e.file_name().to_string_lossy().to_ascii_lowercase(),
                e.path(),
            )
        })
        .collect();
    let scenery = surroundings
        .map(|source| read_donor(source, true, &files))
        .transpose()?;
    let arena = pitch
        .map(|source| read_donor(source, false, &files))
        .transpose()?;
    let layers = [(surroundings, scenery.as_ref()), (pitch, arena.as_ref())];
    let mut done = 0;
    let mut failures = Vec::new();
    let mut hide_pieces: BTreeMap<PathBuf, BTreeSet<Layer>> = BTreeMap::new();
    for target in targets {
        let result = (|| {
            if layers
                .iter()
                .all(|(source, _)| source.is_none_or(|source| source == target))
            {
                return Ok(false);
            }
            let pieces = map_pieces(target, &files)?;
            let mut visuals = Vec::new();
            let mut hide = BTreeSet::new();
            let mut edits = Vec::new();
            for (source, donor) in layers {
                let Some(donor) = donor else { continue };
                if source == Some(target.as_path()) {
                    continue;
                }
                visuals.extend(
                    donor
                        .visuals
                        .iter()
                        .filter(|visual| !pieces.contains(&visual.file)),
                );
                let donor_layers: BTreeSet<_> =
                    donor.visuals.iter().map(|visual| visual.layer).collect();
                for piece in pieces.difference(&donor.files) {
                    if piece == target {
                        hide.extend(&donor_layers);
                    } else {
                        edits.push((piece.clone(), donor_layers.clone()));
                    }
                }
            }
            if let Some(built) = render_edit(target, &visuals, &hide)? {
                write_game_file(target, built)?;
            } else if edits.is_empty() {
                return Ok(false);
            }
            for (piece, layers) in edits {
                hide_pieces.entry(piece).or_default().extend(layers);
            }
            Ok::<_, String>(true)
        })();
        match result {
            Ok(changed) => done += usize::from(changed),
            Err(error) => failures.push(format!("{}: {error}", target.display())),
        }
    }
    for (piece, hide) in hide_pieces {
        if let Err(error) = render_edit(&piece, &[], &hide)
            .and_then(|built| built.map_or(Ok(()), |b| write_game_file(&piece, b)))
        {
            failures.push(format!("{}: {error}", piece.display()));
        }
    }
    if done == 0 && !failures.is_empty() {
        return Err(failures.remove(0));
    }
    if done != 0 {
        clear_rl_texture_cache();
    }
    Ok((done, failures))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_classify_scenery_and_preserve_playable_shell() {
        let city = Path::new("TrainStation_Night_P.upk");
        let exterior = Path::new("CS_OOB2.upk");
        assert!(visual_layer("CS_Stands_00", exterior) == Some(Layer::Scenery));
        assert!(visual_layer("Grass_1x1", city) == Some(Layer::Surface));
        assert!(visual_layer("Goal_STD_Frame", city) == Some(Layer::Goals));
        for mesh in [
            "BoostPad_Large",
            "SkySphere01",
            "Field_STD_Collision_Corner",
            "FF_Side",
            "Goal_STD_Glass",
        ] {
            assert!(visual_layer(mesh, exterior).is_none(), "{mesh}");
        }
    }
}
