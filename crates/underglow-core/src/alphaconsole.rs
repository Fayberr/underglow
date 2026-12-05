//! AlphaConsole decal packs: list, import, switch on and off, delete, and export an Underglow
//! decal as a pack AlphaConsole can load (when playing offline with BakkesMod).
//!
//! Packs live in `<bakkes>/data/acplugin/DecalTextures/<pack>/`. A pack folder holds one or more
//! JSON files in AlphaConsole's format plus the textures they point at:
//! `{ "Name (Octane)": { "BodyID": 23, "SkinID": 0, "Body": { "Skin": "skin.png" }, "Chassis": {...} } }`.
//! Switching a pack off moves its folder to Underglow's parking folder, so nothing is deleted.

use crate::util::{safe_name, safe_relative, write_atomic};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_ENTRY: u64 = 64 * 1024 * 1024;

pub fn decal_root() -> Option<PathBuf> {
    crate::bakkes::data_root().map(|r| r.join("data").join("acplugin").join("DecalTextures"))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AcPack {
    /// Folder name, which is also the id.
    pub name: String,
    pub enabled: bool,
    /// Decal names declared in the pack's JSON files.
    pub decals: Vec<String>,
    /// Body ids the decals target (-1 means every car).
    pub body_ids: Vec<i64>,
    pub size: u64,
    /// A texture to show as the pack thumbnail.
    pub preview: Option<PathBuf>,
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out, depth + 1);
            } else {
                out.push(p);
            }
        }
    }
}

fn ext_is(p: &Path, exts: &[&str]) -> bool {
    p.extension()
        .and_then(|x| x.to_str())
        .map_or(false, |x| exts.iter().any(|e| x.eq_ignore_ascii_case(e)))
}

fn get_ci<'a>(obj: &'a serde_json::Map<String, serde_json::Value>, key: &str) -> Option<&'a serde_json::Value> {
    obj.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
}

/// Decal names and body ids declared in one AlphaConsole JSON file.
pub fn parse_pack_json(text: &str) -> (Vec<String>, Vec<i64>) {
    let Ok(serde_json::Value::Object(root)) = serde_json::from_str::<serde_json::Value>(text) else {
        return (Vec::new(), Vec::new());
    };
    let mut names = Vec::new();
    let mut bodies = BTreeSet::new();
    for (name, v) in &root {
        if let serde_json::Value::Object(o) = v {
            if get_ci(o, "Body").is_some() || get_ci(o, "BodyID").is_some() {
                names.push(name.clone());
                if let Some(b) = get_ci(o, "BodyID").and_then(serde_json::Value::as_i64) {
                    bodies.insert(b);
                }
            }
        }
    }
    (names, bodies.into_iter().collect())
}

fn describe(dir: &Path, enabled: bool) -> AcPack {
    let mut files = Vec::new();
    walk(dir, &mut files, 0);
    let mut decals = Vec::new();
    let mut bodies = BTreeSet::new();
    for f in files.iter().filter(|f| ext_is(f, &["json"])) {
        if let Ok(t) = fs::read_to_string(f) {
            let (n, b) = parse_pack_json(&t);
            decals.extend(n);
            bodies.extend(b);
        }
    }
    let size = files.iter().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();
    // Prefer a texture called like a skin or diffuse; otherwise the first image.
    let images: Vec<&PathBuf> = files.iter().filter(|f| ext_is(f, &["png", "jpg", "jpeg"])).collect();
    let preview = images
        .iter()
        .find(|f| {
            let n = f.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            n.contains("skin") && !n.contains("mask")
        })
        .or_else(|| images.first())
        .map(|p| p.to_path_buf());
    AcPack {
        name: dir.file_name().unwrap_or_default().to_string_lossy().to_string(),
        enabled,
        decals,
        body_ids: bodies.into_iter().collect(),
        size,
        preview,
    }
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default()
}

pub fn list_in(active: &Path, parked: &Path) -> Vec<AcPack> {
    let mut v: Vec<AcPack> = subdirs(active)
        .iter()
        .map(|d| describe(d, true))
        .chain(subdirs(parked).iter().map(|d| describe(d, false)))
        .collect();
    v.sort_by_key(|p| p.name.to_lowercase());
    v
}

fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.contains(['/', '\\']) || name == "." || name == ".." {
        return Err("Invalid pack name".into());
    }
    Ok(())
}

fn move_dir(from: &Path, to: &Path) -> Result<(), String> {
    if to.exists() {
        return Err(format!("A pack called {} already exists there", to.file_name().unwrap_or_default().to_string_lossy()));
    }
    if let Some(p) = to.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    fs::rename(from, to).map_err(|e| {
        format!("Could not move the pack ({e}). Close Rocket League if AlphaConsole is using it.")
    })
}

pub fn set_enabled_in(active: &Path, parked: &Path, name: &str, on: bool) -> Result<(), String> {
    check_name(name)?;
    let (from, to) = if on { (parked, active) } else { (active, parked) };
    let src = from.join(name);
    if !src.is_dir() {
        return if to.join(name).is_dir() { Ok(()) } else { Err("That pack is gone".into()) };
    }
    move_dir(&src, &to.join(name))
}

/// Makes the set of enabled packs match `wanted` (used when a preset carries pack choices).
pub fn set_enabled_set_in(active: &Path, parked: &Path, wanted: &[String]) -> Result<(), String> {
    for p in list_in(active, parked) {
        let on = wanted.iter().any(|w| w.eq_ignore_ascii_case(&p.name));
        if on != p.enabled {
            set_enabled_in(active, parked, &p.name, on)?;
        }
    }
    Ok(())
}

pub fn delete_in(active: &Path, parked: &Path, name: &str) -> Result<(), String> {
    check_name(name)?;
    for base in [active, parked] {
        let d = base.join(name);
        if d.is_dir() {
            fs::remove_dir_all(&d).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn unique_dir(base: &Path, wanted: &str) -> PathBuf {
    let first = base.join(wanted);
    if !first.exists() {
        return first;
    }
    (2..1000)
        .map(|n| base.join(format!("{wanted} ({n})")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// Imports a pack archive. If everything sits in one top folder, that folder becomes the pack;
/// otherwise the archive's contents go into a folder named after `fallback_name`.
pub fn import_zip_in(active: &Path, zip_bytes: &[u8], fallback_name: &str) -> Result<String, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes))
        .map_err(|_| "This file is not a zip archive".to_string())?;
    let mut entries: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    for i in 0..zip.len() {
        let mut e = zip.by_index(i).map_err(|e| e.to_string())?;
        if e.is_dir() {
            continue;
        }
        let Some(rel) = e.name().ok().and_then(|n| safe_relative(&n)) else { continue };
        if rel.components().any(|c| c.as_os_str() == "__MACOSX") {
            continue;
        }
        if e.size() > MAX_ENTRY {
            return Err("The pack contains a file that is too large".into());
        }
        let mut buf = Vec::new();
        e.by_ref().take(MAX_ENTRY).read_to_end(&mut buf).map_err(|e| e.to_string())?;
        entries.push((rel, buf));
    }
    let has_json = entries.iter().any(|(p, b)| ext_is(p, &["json"]) && !parse_pack_json(&String::from_utf8_lossy(b)).0.is_empty());
    if !has_json {
        return Err("No AlphaConsole decal definition (JSON) found in this archive".into());
    }
    let tops: BTreeSet<String> = entries
        .iter()
        .map(|(p, _)| p.components().next().unwrap().as_os_str().to_string_lossy().to_string())
        .collect();
    let single_top = tops.len() == 1 && entries.iter().all(|(p, _)| p.components().count() > 1);
    let (name, strip) = if single_top {
        (tops.into_iter().next().unwrap(), true)
    } else {
        (safe_name(fallback_name), false)
    };
    let dest = unique_dir(active, &safe_name(&name));
    for (rel, data) in &entries {
        let rel: PathBuf = if strip { rel.components().skip(1).collect() } else { rel.clone() };
        write_atomic(&dest.join(rel), data)?;
    }
    Ok(dest.file_name().unwrap_or_default().to_string_lossy().to_string())
}

/// Writes an Underglow decal as an AlphaConsole pack for one car body.
/// `body_id` is the car's product id (23 for Octane); `car` is its name for the label.
pub fn export_decal_in(active: &Path, pack_name: &str, car: &str, body_id: i64, skin_png: &[u8]) -> Result<String, String> {
    let folder = unique_dir(active, &safe_name(pack_name));
    let decal_name = format!("{} ({car})", pack_name.trim());
    let json = serde_json::json!({
        decal_name: { "BodyID": body_id, "SkinID": 0, "Body": { "Skin": "skin.png" } }
    });
    write_atomic(&folder.join("skin.png"), skin_png)?;
    write_atomic(
        &folder.join(format!("{}.json", safe_name(pack_name))),
        &serde_json::to_vec_pretty(&json).map_err(|e| e.to_string())?,
    )?;
    Ok(folder.file_name().unwrap_or_default().to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            for (n, d) in files {
                z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(d).unwrap();
            }
            z.finish().unwrap();
        }
        buf
    }

    #[test]
    fn parses_schema_two() {
        let (n, b) = parse_pack_json(
            r#"{"Flames (Octane)":{"BodyID":23,"SkinID":0,"Body":{"Diffuse":"d.png","Skin":"s.png"}},
                "Any car":{"bodyid":-1,"Body":{"1_Diffuse_Skin":"x.png"}},"Meta":"ignored"}"#,
        );
        assert_eq!(n.len(), 2);
        assert_eq!(b, vec![-1, 23]);
        assert!(parse_pack_json("not json").0.is_empty());
    }

    #[test]
    fn import_toggle_delete() {
        let t = tempfile::tempdir().unwrap();
        let (active, parked) = (t.path().join("DecalTextures"), t.path().join("off"));
        let z = zip_of(&[
            ("Flames/Flames.json", br#"{"Flames (Octane)":{"BodyID":23,"Body":{"Skin":"skin.png"}}}"#),
            ("Flames/skin.png", b"png"),
            ("../evil.json", b"{}"),
        ]);
        let name = import_zip_in(&active, &z, "ignored").unwrap();
        assert_eq!(name, "Flames");
        assert!(active.join("Flames/skin.png").is_file());
        assert!(!t.path().join("evil.json").exists());

        // Second import of the same pack does not overwrite the first.
        assert_eq!(import_zip_in(&active, &z, "x").unwrap(), "Flames (2)");

        let flat = zip_of(&[("a.json", br#"{"A":{"BodyID":403,"Body":{"Skin":"s.png"}}}"#), ("s.png", b"p")]);
        assert_eq!(import_zip_in(&active, &flat, "My Pack").unwrap(), "My Pack");
        assert!(import_zip_in(&active, &zip_of(&[("x.png", b"p")]), "n").is_err());

        let list = list_in(&active, &parked);
        assert_eq!(list.len(), 3);
        let f = list.iter().find(|p| p.name == "Flames").unwrap();
        assert!(f.enabled && f.body_ids == vec![23] && f.preview.is_some());

        set_enabled_in(&active, &parked, "Flames", false).unwrap();
        assert!(parked.join("Flames").is_dir() && !active.join("Flames").exists());
        set_enabled_set_in(&active, &parked, &["flames".into()]).unwrap();
        let now = list_in(&active, &parked);
        assert!(now.iter().find(|p| p.name == "Flames").unwrap().enabled);
        assert!(!now.iter().find(|p| p.name == "My Pack").unwrap().enabled);

        delete_in(&active, &parked, "My Pack").unwrap();
        assert_eq!(list_in(&active, &parked).len(), 2);
        assert!(delete_in(&active, &parked, "..").is_err());
    }

    #[test]
    fn export_writes_loadable_pack() {
        let t = tempfile::tempdir().unwrap();
        let name = export_decal_in(t.path(), "Night Lines", "Octane", 23, b"png").unwrap();
        let p = list_in(t.path(), &t.path().join("off"));
        assert_eq!(p[0].name, name);
        assert_eq!(p[0].decals, vec!["Night Lines (Octane)"]);
        assert_eq!(p[0].body_ids, vec![23]);
    }
}
