//! Local AlphaConsole custom 3D car & boost meter imports:
//! validation, preview detection, atomic library storage, setup apply, and clean restore.
//!
//! Real formats verified against public packs on `https://alphaconsole.io`:
//! - Custom 3D cars (`models=customcar`): `.json` + uncompressed UDK/UE3 `.upk`.
//! - Boost meters (`textures=boostmeter`): one or more `.json` files + RGBA `.png` parts
//!   (`Background`, `Fill`, `Tint`, `Glow`) resolved relative to each JSON file's folder.
//!
//! Note: Existing BakkesMod decal packs stay in `alphaconsole.rs` untouched.

use crate::util::{now_secs, read_json, safe_name, sha256_bytes, sha256_file, write_atomic, write_json};
use base64::Engine;
use image::{imageops::FilterType, DynamicImage, ImageFormat, RgbaImage};
use rl_swapper::custom_studio::{
    extract_udk_car_preview_bytes, inspect_udk_car_upk_bytes, parse_ac_car_json,
    stage_ac_custom_car_upk, AcCustomCarEntry, UdkCarUpkInfo,
};
use rl_swapper::studio_builders::{
    build_ac_custom_boost, compose_ac_boost_preview, parse_ac_boost_json, AcBoostMeterEntry,
    AcBoostMeterImages,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};

const MAX_ENTRIES: usize = 512;
const MAX_JSON_BYTES: u64 = 2 * 1024 * 1024;
const MAX_IMAGE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_UPK_BYTES: u64 = 256 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
const MAX_WALK_DEPTH: usize = 6;
const S_IFMT: u32 = 0o170000;
const S_IFLNK: u32 = 0o120000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcImportKind {
    CustomCar,
    BoostMeter,
}

/// Preview metadata for one custom car entry inside a pack.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcCarPreviewEntry {
    pub entry: AcCustomCarEntry,
    pub upk_file: String,
    pub upk_info: UdkCarUpkInfo,
}

/// Preview metadata for one boost meter variant inside a pack.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcBoostPreviewVariant {
    pub index: usize,
    pub name: String,
    pub parts: Vec<String>,
    pub json_file: String,
    pub dimensions: Option<[u32; 2]>,
}

/// Returned to the UI before importing (dry-run parse & validation).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AcImportPreview {
    pub kind: AcImportKind,
    pub name: String,
    pub source_name: String,
    pub author: Option<String>,
    pub total_bytes: u64,
    pub entry_count: usize,
    pub cars: Vec<AcCarPreviewEntry>,
    pub boost_variants: Vec<AcBoostPreviewVariant>,
    pub preview_png_b64: Option<String>,
    pub compatibility_notes: Vec<String>,
}

/// Stored custom car pack record in Underglow's local library.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedCarPack {
    pub id: String,
    pub name: String,
    pub author: Option<String>,
    pub imported_at: u64,
    pub total_bytes: u64,
    pub has_preview: bool,
    pub entries: Vec<AcCarPreviewEntry>,
    pub compatibility_notes: Vec<String>,
}

/// Stored variant metadata for an imported boost meter pack.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedBoostVariant {
    pub index: usize,
    pub name: String,
    pub parts: Vec<String>,
    pub background: Option<String>,
    pub fill: Option<String>,
    pub tint: Option<String>,
    pub glow: Option<String>,
    pub dimensions: Option<[u32; 2]>,
}

/// Stored boost meter pack record in Underglow's local library.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedBoostPack {
    pub id: String,
    pub name: String,
    pub author: Option<String>,
    pub imported_at: u64,
    pub total_bytes: u64,
    pub has_preview: bool,
    pub variants: Vec<ImportedBoostVariant>,
    pub compatibility_notes: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StagedCarRecord {
    path: PathBuf,
    sha256: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StagedCarsManifest {
    cooked_dir: Option<PathBuf>,
    files: Vec<StagedCarRecord>,
}

// ── Library paths ────────────────────────────────────────────────────────────

pub fn imports_root() -> PathBuf {
    let p = crate::paths::root().join("ac-imports");
    let _ = fs::create_dir_all(&p);
    p
}

pub fn cars_dir_in(root: &Path) -> PathBuf {
    root.join("cars")
}

pub fn boosts_dir_in(root: &Path) -> PathBuf {
    root.join("boosts")
}

pub fn cars_dir() -> PathBuf {
    cars_dir_in(&imports_root())
}

pub fn boosts_dir() -> PathBuf {
    boosts_dir_in(&imports_root())
}

fn staged_manifest_path(root: &Path) -> PathBuf {
    root.join("staged-cars.json")
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 96
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

// ── Strict archive & folder validation ───────────────────────────────────────

/// Strictly rejects backslashes, absolute paths, drive letters, `..`, and NUL bytes.
fn strict_safe_rel(raw: &str) -> Result<PathBuf, String> {
    if raw.is_empty() || raw.contains('\0') {
        return Err("Archive contains an empty or invalid path".into());
    }
    if raw.contains('\\') {
        return Err(format!("Unsafe backslash path rejected: {raw}"));
    }
    if raw.starts_with('/') {
        return Err(format!("Absolute path rejected: {raw}"));
    }
    // Reject Windows drive prefixes like `C:...` even on Linux.
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(format!("Drive-prefixed path rejected: {raw}"));
    }
    let mut out = PathBuf::new();
    for comp in Path::new(raw).components() {
        match comp {
            Component::Normal(part) => {
                let s = part.to_string_lossy();
                if s == ".." {
                    return Err(format!("Path traversal rejected: {raw}"));
                }
                out.push(part);
            }
            Component::CurDir => {}
            Component::ParentDir => return Err(format!("Path traversal rejected: {raw}")),
            Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Absolute path rejected: {raw}"))
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(format!("Invalid archive entry path: {raw}"));
    }
    Ok(out)
}

/// Resolves a relative asset reference inside a JSON file's directory, rejecting traversal/escapes.
fn resolve_rel_asset(json_rel: &Path, asset_ref: &str) -> Result<String, String> {
    let trimmed = asset_ref.trim();
    if trimmed.is_empty() {
        return Err("Empty asset reference".into());
    }
    if trimmed.contains('\\') {
        return Err(format!("Unsafe backslash asset reference rejected: {trimmed}"));
    }
    let rel = strict_safe_rel(trimmed)?;
    let joined = match json_rel.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.join(&rel),
        _ => rel,
    };
    Ok(rel_key(&joined))
}

fn rel_key(p: &Path) -> String {
    p.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn ext_lower(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default()
}

fn per_entry_limit(p: &Path) -> u64 {
    match ext_lower(p).as_str() {
        "json" | "txt" | "md" => MAX_JSON_BYTES,
        "upk" | "udk" => MAX_UPK_BYTES,
        "png" | "jpg" | "jpeg" | "webp" | "bmp" => MAX_IMAGE_BYTES,
        _ => MAX_IMAGE_BYTES,
    }
}

struct LoadedPack {
    source_name: String,
    files: BTreeMap<String, Vec<u8>>,
    total_bytes: u64,
}

fn read_bounded(reader: &mut dyn Read, limit: u64, label: &str) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    reader
        .take(limit.saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed reading {label}: {e}"))?;
    if buf.len() as u64 > limit {
        return Err(format!("{label} exceeds maximum allowed file size ({} MB)", limit / (1024 * 1024)));
    }
    Ok(buf)
}

fn load_zip_source(zip_path: &Path) -> Result<LoadedPack, String> {
    let file_meta = fs::symlink_metadata(zip_path)
        .map_err(|e| format!("Could not read {}: {e}", zip_path.display()))?;
    if file_meta.file_type().is_symlink() {
        return Err("Symlink archives are not allowed".into());
    }
    let f = fs::File::open(zip_path).map_err(|e| format!("Could not open {}: {e}", zip_path.display()))?;
    let mut zip = zip::ZipArchive::new(f).map_err(|_| "This file is not a valid .zip archive".to_string())?;
    if zip.len() > MAX_ENTRIES {
        return Err(format!("Archive contains too many entries ({} > {MAX_ENTRIES})", zip.len()));
    }
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut total = 0u64;

    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| format!("Corrupt archive entry: {e}"))?;
        let raw_name = entry
            .name()
            .map_err(|_| "Archive contains a non-UTF-8 entry name".to_string())?
            .to_string();
        if let Some(mode) = entry.unix_mode() {
            if (mode & S_IFMT) == S_IFLNK {
                return Err(format!("Symbolic link rejected in archive: {raw_name}"));
            }
        }
        if entry.is_dir() {
            // Still validate directory entry name for path traversal / backslashes.
            let _ = strict_safe_rel(raw_name.trim_end_matches('/'))?;
            continue;
        }
        let rel = strict_safe_rel(&raw_name)?;
        if rel.components().any(|c| c.as_os_str() == "__MACOSX") {
            continue;
        }
        let limit = per_entry_limit(&rel);
        if entry.size() > limit {
            return Err(format!(
                "Archive entry '{}' exceeds maximum allowed size ({} MB)",
                raw_name,
                limit / (1024 * 1024)
            ));
        }
        let data = read_bounded(&mut entry, limit, &raw_name)?;
        total = total.saturating_add(data.len() as u64);
        if total > MAX_TOTAL_BYTES {
            return Err(format!(
                "Archive exceeds maximum unpacked size ({} MB)",
                MAX_TOTAL_BYTES / (1024 * 1024)
            ));
        }
        let key = rel_key(&rel);
        files.insert(key, data);
    }

    let source_name = zip_path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    Ok(LoadedPack { source_name, files, total_bytes: total })
}

fn walk_folder_checked(
    base: &Path,
    dir: &Path,
    depth: usize,
    files: &mut BTreeMap<String, Vec<u8>>,
    total: &mut u64,
) -> Result<(), String> {
    if depth > MAX_WALK_DEPTH {
        return Err("Folder nesting is too deep".into());
    }
    let rd = fs::read_dir(dir).map_err(|e| format!("Could not read {}: {e}", dir.display()))?;
    for item in rd {
        let entry = item.map_err(|e| e.to_string())?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            return Err(format!("Symbolic link rejected in folder: {}", path.display()));
        }
        if meta.is_dir() {
            walk_folder_checked(base, &path, depth + 1, files, total)?;
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        if files.len() >= MAX_ENTRIES {
            return Err(format!("Folder contains too many files (> {MAX_ENTRIES})"));
        }
        let rel = path
            .strip_prefix(base)
            .map_err(|_| "Folder entry escaped root".to_string())?;
        let rel_str = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        let safe_rel = strict_safe_rel(&rel_str)?;
        if safe_rel.components().any(|c| c.as_os_str() == "__MACOSX") {
            continue;
        }
        let limit = per_entry_limit(&safe_rel);
        if meta.len() > limit {
            return Err(format!(
                "File '{}' exceeds maximum allowed size ({} MB)",
                rel_str,
                limit / (1024 * 1024)
            ));
        }
        let mut f = fs::File::open(&path).map_err(|e| e.to_string())?;
        let data = read_bounded(&mut f, limit, &rel_str)?;
        *total = total.saturating_add(data.len() as u64);
        if *total > MAX_TOTAL_BYTES {
            return Err(format!(
                "Folder exceeds maximum total size ({} MB)",
                MAX_TOTAL_BYTES / (1024 * 1024)
            ));
        }
        files.insert(rel_key(&safe_rel), data);
    }
    Ok(())
}

fn load_folder_source(folder: &Path) -> Result<LoadedPack, String> {
    let meta = fs::symlink_metadata(folder)
        .map_err(|e| format!("Could not read {}: {e}", folder.display()))?;
    if meta.file_type().is_symlink() {
        return Err("Symlink folders are not allowed".into());
    }
    let mut files = BTreeMap::new();
    let mut total = 0u64;
    walk_folder_checked(folder, folder, 0, &mut files, &mut total)?;
    let source_name = folder
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    Ok(LoadedPack { source_name, files, total_bytes: total })
}

fn load_source(path: &Path) -> Result<LoadedPack, String> {
    if !path.exists() {
        return Err(format!("Path does not exist: {}", path.display()));
    }
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() {
        return Err("Symbolic links cannot be imported".into());
    }
    if meta.is_dir() {
        load_folder_source(path)
    } else if ext_lower(path) == "zip" {
        load_zip_source(path)
    } else {
        Err("Choose an AlphaConsole .zip archive or pack folder.".into())
    }
}

fn find_file_ci<'a>(files: &'a BTreeMap<String, Vec<u8>>, wanted: &str) -> Option<(&'a str, &'a [u8])> {
    if let Some((k, v)) = files.get_key_value(wanted) {
        return Some((k.as_str(), v.as_slice()));
    }
    files
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(wanted))
        .map(|(k, v)| (k.as_str(), v.as_slice()))
}

fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

fn make_thumb_png(img: &RgbaImage, max_side: u32) -> Result<Vec<u8>, String> {
    let out = if img.width() > max_side || img.height() > max_side {
        DynamicImage::ImageRgba8(img.clone())
            .resize(max_side, max_side, FilterType::Lanczos3)
            .to_rgba8()
    } else {
        img.clone()
    };
    encode_png(&out)
}

fn extract_author(files: &BTreeMap<String, Vec<u8>>) -> Option<String> {
    for (k, v) in files {
        if ext_lower(Path::new(k)) != "json" {
            continue;
        }
        let Ok(serde_json::Value::Object(map)) = serde_json::from_slice::<serde_json::Value>(v) else {
            continue;
        };
        if let Some(a) = map
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("author"))
            .and_then(|(_, val)| val.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(a.to_string());
        }
        for val in map.values() {
            if let Some(obj) = val.as_object() {
                if let Some(a) = obj
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case("author"))
                    .and_then(|(_, av)| av.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    return Some(a.to_string());
                }
            }
        }
    }
    None
}

fn detect_single_top_folder(files: &BTreeMap<String, Vec<u8>>) -> Option<String> {
    if files.is_empty() {
        return None;
    }
    let mut tops = BTreeSet::new();
    for k in files.keys() {
        let p = Path::new(k);
        if p.components().count() <= 1 {
            return None;
        }
        tops.insert(p.components().next()?.as_os_str().to_string_lossy().to_string());
    }
    (tops.len() == 1).then(|| tops.into_iter().next().unwrap())
}

// ── Validated parsed pack ────────────────────────────────────────────────────

enum ParsedPack {
    Car {
        preview: AcImportPreview,
        upk_files: BTreeMap<String, Vec<u8>>,
        thumb_png: Option<Vec<u8>>,
    },
    Boost {
        preview: AcImportPreview,
        variants: Vec<(AcBoostMeterEntry, AcBoostMeterImages, Option<[u32; 2]>)>,
        thumb_png: Option<Vec<u8>>,
    },
}

fn decode_image_checked(bytes: &[u8], label: &str) -> Result<RgbaImage, String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| format!("Image '{label}' could not be decoded: {e}"))?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return Err(format!("Image '{label}' has unsupported dimensions ({w}x{h})"));
    }
    Ok(img.to_rgba8())
}

fn parse_and_validate(pack: &LoadedPack) -> Result<ParsedPack, String> {
    if pack.files.is_empty() {
        return Err("Archive or folder is empty.".into());
    }

    let json_files: Vec<(&str, &[u8])> = pack
        .files
        .iter()
        .filter(|(k, _)| ext_lower(Path::new(k)) == "json")
        .map(|(k, v)| (k.as_str(), v.as_slice()))
        .collect();

    if json_files.is_empty() {
        let has_raw_mesh = pack.files.keys().any(|k| {
            matches!(ext_lower(Path::new(k)).as_str(), "fbx" | "obj" | "gltf" | "glb" | "dae")
        });
        if has_raw_mesh {
            return Err("No AlphaConsole JSON manifest found. Real AlphaConsole custom car packs must contain a .json config and a cooked UE3 .upk package (raw FBX/OBJ files are not directly loadable by Rocket League).".into());
        }
        return Err("No AlphaConsole .json definition found in this archive or folder.".into());
    }

    let mut car_defs: Vec<AcCustomCarEntry> = Vec::new();
    let mut boost_defs: Vec<AcBoostMeterEntry> = Vec::new();
    let mut parse_errors: Vec<String> = Vec::new();

    for (jpath, jbytes) in &json_files {
        let text = String::from_utf8_lossy(jbytes);
        match parse_ac_car_json(&text, jpath) {
            Ok(mut c) => car_defs.append(&mut c),
            Err(e) => parse_errors.push(e),
        }
        match parse_ac_boost_json(&text, jpath) {
            Ok(mut b) => boost_defs.append(&mut b),
            Err(e) => parse_errors.push(e),
        }
    }

    let top_name = detect_single_top_folder(&pack.files).unwrap_or_else(|| pack.source_name.clone());
    let author = extract_author(&pack.files);

    if !car_defs.is_empty() && boost_defs.is_empty() {
        return validate_car_pack(pack, top_name, author, car_defs);
    }
    if !boost_defs.is_empty() && car_defs.is_empty() {
        return validate_boost_pack(pack, top_name, author, boost_defs);
    }
    if !car_defs.is_empty() && !boost_defs.is_empty() {
        return Err("Archive mixes both custom car and boost meter definitions. Import them separately.".into());
    }

    if let Some(err) = parse_errors.first() {
        return Err(err.clone());
    }
    Err("No AlphaConsole custom car (MeshPath) or boost meter (Background/Fill/Tint/Glow) entries found in the JSON file(s).".into())
}

fn validate_car_pack(
    pack: &LoadedPack,
    pack_name: String,
    author: Option<String>,
    car_defs: Vec<AcCustomCarEntry>,
) -> Result<ParsedPack, String> {
    let upk_entries: Vec<(&str, &[u8])> = pack
        .files
        .iter()
        .filter(|(k, _)| ext_lower(Path::new(k)) == "upk")
        .map(|(k, v)| (k.as_str(), v.as_slice()))
        .collect();

    if upk_entries.is_empty() {
        return Err("Custom car pack is missing its cooked .upk package file.".into());
    }

    let mut validated_upks: BTreeMap<String, (UdkCarUpkInfo, &[u8])> = BTreeMap::new();
    for (k, bytes) in &upk_entries {
        let info = inspect_udk_car_upk_bytes(bytes)
            .map_err(|e| format!("Invalid custom car UPK '{k}': {e}"))?;
        validated_upks.insert((*k).to_string(), (info, *bytes));
    }

    let mut cars_out = Vec::new();
    let mut needed_upks: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut thumb_png: Option<Vec<u8>> = None;

    for def in car_defs {
        let Some((pkg_stem, mesh_obj)) = def.split_mesh_path() else {
            return Err(format!("Custom car '{}' has invalid MeshPath '{}'", def.name, def.mesh_path));
        };
        let want_file = format!("{pkg_stem}.upk");
        let matched = validated_upks.iter().find(|(k, _)| {
            Path::new(k.as_str())
                .file_name()
                .and_then(|n| n.to_str())
                .map_or(false, |n| n.eq_ignore_ascii_case(&want_file))
        });
        let Some((upk_key, (info, raw_bytes))) = matched else {
            return Err(format!(
                "Custom car '{}' references '{want_file}', which is missing from the pack.",
                def.name
            ));
        };
        let mesh_found = info
            .skeletal_meshes
            .iter()
            .any(|m| m.eq_ignore_ascii_case(mesh_obj));
        if !mesh_found {
            return Err(format!(
                "Custom car '{}' references SkeletalMesh '{mesh_obj}', which was not found in '{upk_key}'.",
                def.name
            ));
        }
        if thumb_png.is_none() {
            if let Some(im) = extract_udk_car_preview_bytes(raw_bytes) {
                thumb_png = make_thumb_png(&im, 512).ok();
            }
        }
        needed_upks
            .entry(upk_key.clone())
            .or_insert_with(|| (*raw_bytes).to_vec());
        cars_out.push(AcCarPreviewEntry {
            entry: def,
            upk_file: upk_key.clone(),
            upk_info: info.clone(),
        });
    }

    // Fallback preview: any standalone image shipped in the pack.
    if thumb_png.is_none() {
        for (k, bytes) in &pack.files {
            if matches!(ext_lower(Path::new(k)).as_str(), "png" | "jpg" | "jpeg" | "webp") {
                if let Ok(im) = decode_image_checked(bytes, k) {
                    thumb_png = make_thumb_png(&im, 512).ok();
                    break;
                }
            }
        }
    }

    let mut notes = vec![
        "Preserves your equipped car body's normal hitbox and gameplay.".to_string(),
        "Stages validated .upk into CookedPCConsole/mods/CustomCars/ and removes it on Restore Originals.".to_string(),
        "Real AlphaConsole custom car .upk files are unencrypted UDK packages; rendering them in-game uses AlphaConsole's CustomCar runtime hook when playing offline.".to_string(),
    ];
    let ext_deps: BTreeSet<String> = cars_out
        .iter()
        .flat_map(|c| c.upk_info.external_packages.iter().cloned())
        .filter(|p| {
            !matches!(
                p.to_ascii_lowercase().as_str(),
                "core" | "engine" | "enginematerials" | "enginedebugmaterials" | "startup"
            )
        })
        .collect();
    if !ext_deps.is_empty() {
        notes.push(format!(
            "References game packages: {}.",
            ext_deps.into_iter().take(6).collect::<Vec<_>>().join(", ")
        ));
    }

    let display_name = if cars_out.len() == 1 && top_name_is_generic(&pack_name) {
        cars_out[0].entry.name.clone()
    } else {
        pack_name
    };

    let preview = AcImportPreview {
        kind: AcImportKind::CustomCar,
        name: display_name,
        source_name: pack.source_name.clone(),
        author,
        total_bytes: pack.total_bytes,
        entry_count: pack.files.len(),
        cars: cars_out,
        boost_variants: Vec::new(),
        preview_png_b64: thumb_png
            .as_ref()
            .map(|b| base64::engine::general_purpose::STANDARD.encode(b)),
        compatibility_notes: notes,
    };

    Ok(ParsedPack::Car { preview, upk_files: needed_upks, thumb_png })
}

fn top_name_is_generic(s: &str) -> bool {
    let low = s.trim().to_ascii_lowercase();
    low.is_empty() || matches!(low.as_str(), "pack" | "customcar" | "car" | "mod" | "mods")
}

fn validate_boost_pack(
    pack: &LoadedPack,
    pack_name: String,
    author: Option<String>,
    boost_defs: Vec<AcBoostMeterEntry>,
) -> Result<ParsedPack, String> {
    let mut variants_out = Vec::new();
    let mut preview_variants = Vec::new();
    let mut thumb_png: Option<Vec<u8>> = None;

    for (idx, def) in boost_defs.into_iter().enumerate() {
        let json_rel = strict_safe_rel(&def.json_file)?;
        let load_part = |field: &str, reference: &Option<String>| -> Result<Option<RgbaImage>, String> {
            let Some(ref r) = reference else { return Ok(None) };
            let resolved = resolve_rel_asset(&json_rel, r)?;
            let Some((found_key, bytes)) = find_file_ci(&pack.files, &resolved) else {
                return Err(format!(
                    "Boost meter '{}' references missing {field} image '{r}' (resolved to '{resolved}').",
                    def.name
                ));
            };
            let im = decode_image_checked(bytes, found_key)?;
            Ok(Some(im))
        };

        let bg = load_part("Background", &def.background)?;
        let fill = load_part("Fill", &def.fill)?;
        let tint = load_part("Tint", &def.tint)?;
        let glow = load_part("Glow", &def.glow)?;

        let mut parts = Vec::new();
        if bg.is_some() { parts.push("Background".to_string()); }
        if fill.is_some() { parts.push("Fill".to_string()); }
        if tint.is_some() { parts.push("Tint".to_string()); }
        if glow.is_some() { parts.push("Glow".to_string()); }

        let dims = bg
            .as_ref()
            .or(fill.as_ref())
            .or(tint.as_ref())
            .or(glow.as_ref())
            .map(|im| [im.width(), im.height()]);

        let images = AcBoostMeterImages { background: bg, fill, tint, glow };
        if thumb_png.is_none() {
            let composed = compose_ac_boost_preview(&images, 0.78, 256);
            thumb_png = encode_png(&composed).ok();
        }
        preview_variants.push(AcBoostPreviewVariant {
            index: idx,
            name: def.name.clone(),
            parts,
            json_file: def.json_file.clone(),
            dimensions: dims,
        });
        variants_out.push((def, images, dims));
    }

    let mut notes = vec![
        "Injects directly into GFX_Hud_SF.upk, GFx_ReplayHud_SF.upk, and GFX_SpectatorHud_SF.upk.".to_string(),
        "Preserves PNG alpha transparency and restores originals byte-for-byte.".to_string(),
    ];
    if variants_out.len() > 1 {
        notes.push(format!("Detected {} variants in this pack; pick the one you want to apply.", variants_out.len()));
    }

    let preview = AcImportPreview {
        kind: AcImportKind::BoostMeter,
        name: pack_name,
        source_name: pack.source_name.clone(),
        author,
        total_bytes: pack.total_bytes,
        entry_count: pack.files.len(),
        cars: Vec::new(),
        boost_variants: preview_variants,
        preview_png_b64: thumb_png
            .as_ref()
            .map(|b| base64::engine::general_purpose::STANDARD.encode(b)),
        compatibility_notes: notes,
    };

    Ok(ParsedPack::Boost { preview, variants: variants_out, thumb_png })
}

// ── Public API: inspect, import, list, delete ────────────────────────────────

/// Parses and validates a local `.zip` or folder without modifying the library or game files.
pub fn inspect_source(path: &Path) -> Result<AcImportPreview, String> {
    let loaded = load_source(path)?;
    match parse_and_validate(&loaded)? {
        ParsedPack::Car { preview, .. } | ParsedPack::Boost { preview, .. } => Ok(preview),
    }
}

fn new_pack_id(name: &str, seed: &[u8]) -> String {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug: String = if slug.is_empty() { "pack".into() } else { slug.chars().take(36).collect() };
    let h = sha256_bytes(seed);
    format!("{slug}-{}", &h[..10])
}

/// Validates and atomically stores a custom car pack into `<root>/cars/<id>/`.
/// On any validation or IO failure, existing library contents remain completely intact.
pub fn import_car_into(root: &Path, path: &Path) -> Result<ImportedCarPack, String> {
    let loaded = load_source(path)?;
    let ParsedPack::Car { preview, upk_files, thumb_png } = parse_and_validate(&loaded)? else {
        return Err("This pack is an AlphaConsole boost meter, not a custom 3D car. Import it on the Boost meter page.".into());
    };
    let cars_root = cars_dir_in(root);
    fs::create_dir_all(&cars_root).map_err(|e| e.to_string())?;
    let seed = format!("{}:{}:{}", preview.name, preview.total_bytes, now_secs());
    let id = new_pack_id(&preview.name, seed.as_bytes());
    let stage = cars_root.join(format!(".staging-{id}-{}", std::process::id()));
    let dest = cars_root.join(&id);
    if stage.exists() {
        let _ = fs::remove_dir_all(&stage);
    }

    let write_res = (|| -> Result<ImportedCarPack, String> {
        fs::create_dir_all(stage.join("upk")).map_err(|e| e.to_string())?;
        let mut stored_entries = Vec::new();
        for (orig_key, bytes) in &upk_files {
            let file_nm = Path::new(orig_key)
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or("Invalid UPK filename")?;
            let safe_upk = format!("{}.upk", safe_name(file_nm.strip_suffix(".upk").or_else(|| file_nm.strip_suffix(".UPK")).unwrap_or(file_nm)));
            write_atomic(&stage.join("upk").join(&safe_upk), bytes)?;
            for car in preview.cars.iter().filter(|c| c.upk_file == *orig_key) {
                let mut cloned = car.clone();
                cloned.upk_file = format!("upk/{safe_upk}");
                stored_entries.push(cloned);
            }
        }
        let has_preview = if let Some(png) = &thumb_png {
            write_atomic(&stage.join("preview.png"), png)?;
            true
        } else {
            false
        };
        let record = ImportedCarPack {
            id: id.clone(),
            name: preview.name,
            author: preview.author,
            imported_at: now_secs(),
            total_bytes: preview.total_bytes,
            has_preview,
            entries: stored_entries,
            compatibility_notes: preview.compatibility_notes,
        };
        write_json(&stage.join("manifest.json"), &record)?;
        Ok(record)
    })();

    let record = match write_res {
        Ok(r) => r,
        Err(e) => {
            let _ = fs::remove_dir_all(&stage);
            return Err(e);
        }
    };
    if dest.exists() {
        let _ = fs::remove_dir_all(&stage);
        return Err("A pack with that id already exists; try importing again.".into());
    }
    fs::rename(&stage, &dest).map_err(|e| {
        let _ = fs::remove_dir_all(&stage);
        e.to_string()
    })?;
    Ok(record)
}

/// Validates and atomically stores a boost meter pack into `<root>/boosts/<id>/`.
/// On any validation or IO failure, existing library contents remain completely intact.
pub fn import_boost_into(root: &Path, path: &Path) -> Result<ImportedBoostPack, String> {
    let loaded = load_source(path)?;
    let ParsedPack::Boost { preview, variants, thumb_png } = parse_and_validate(&loaded)? else {
        return Err("This pack is an AlphaConsole custom 3D car, not a boost meter. Import it on the Packs page.".into());
    };
    let boosts_root = boosts_dir_in(root);
    fs::create_dir_all(&boosts_root).map_err(|e| e.to_string())?;
    let seed = format!("{}:{}:{}", preview.name, preview.total_bytes, now_secs());
    let id = new_pack_id(&preview.name, seed.as_bytes());
    let stage = boosts_root.join(format!(".staging-{id}-{}", std::process::id()));
    let dest = boosts_root.join(&id);
    if stage.exists() {
        let _ = fs::remove_dir_all(&stage);
    }

    let write_res = (|| -> Result<ImportedBoostPack, String> {
        fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
        let mut stored_variants = Vec::new();
        for (idx, (def, imgs, dims)) in variants.iter().enumerate() {
            let vdir = stage.join(format!("v{idx}"));
            fs::create_dir_all(&vdir).map_err(|e| e.to_string())?;
            let save_opt = |fname: &str, im: &Option<RgbaImage>| -> Result<Option<String>, String> {
                let Some(img) = im else { return Ok(None) };
                let png = encode_png(img)?;
                let rel = format!("v{idx}/{fname}");
                write_atomic(&stage.join(&rel), &png)?;
                Ok(Some(rel))
            };
            let background = save_opt("background.png", &imgs.background)?;
            let fill = save_opt("fill.png", &imgs.fill)?;
            let tint = save_opt("tint.png", &imgs.tint)?;
            let glow = save_opt("glow.png", &imgs.glow)?;
            let mut parts = Vec::new();
            if background.is_some() { parts.push("Background".to_string()); }
            if fill.is_some() { parts.push("Fill".to_string()); }
            if tint.is_some() { parts.push("Tint".to_string()); }
            if glow.is_some() { parts.push("Glow".to_string()); }
            stored_variants.push(ImportedBoostVariant {
                index: idx,
                name: def.name.clone(),
                parts,
                background,
                fill,
                tint,
                glow,
                dimensions: *dims,
            });
        }
        let has_preview = if let Some(png) = &thumb_png {
            write_atomic(&stage.join("preview.png"), png)?;
            true
        } else {
            false
        };
        let record = ImportedBoostPack {
            id: id.clone(),
            name: preview.name,
            author: preview.author,
            imported_at: now_secs(),
            total_bytes: preview.total_bytes,
            has_preview,
            variants: stored_variants,
            compatibility_notes: preview.compatibility_notes,
        };
        write_json(&stage.join("manifest.json"), &record)?;
        Ok(record)
    })();

    let record = match write_res {
        Ok(r) => r,
        Err(e) => {
            let _ = fs::remove_dir_all(&stage);
            return Err(e);
        }
    };
    if dest.exists() {
        let _ = fs::remove_dir_all(&stage);
        return Err("A pack with that id already exists; try importing again.".into());
    }
    fs::rename(&stage, &dest).map_err(|e| {
        let _ = fs::remove_dir_all(&stage);
        e.to_string()
    })?;
    Ok(record)
}

pub fn list_cars_in(root: &Path) -> Vec<ImportedCarPack> {
    let dir = cars_dir_in(root);
    let mut out: Vec<ImportedCarPack> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| read_json::<ImportedCarPack>(&e.path().join("manifest.json")))
        .collect();
    out.sort_by(|a, b| b.imported_at.cmp(&a.imported_at).then_with(|| a.name.cmp(&b.name)));
    out
}

pub fn list_boosts_in(root: &Path) -> Vec<ImportedBoostPack> {
    let dir = boosts_dir_in(root);
    let mut out: Vec<ImportedBoostPack> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| read_json::<ImportedBoostPack>(&e.path().join("manifest.json")))
        .collect();
    out.sort_by(|a, b| b.imported_at.cmp(&a.imported_at).then_with(|| a.name.cmp(&b.name)));
    out
}

pub fn get_car_in(root: &Path, id: &str) -> Result<ImportedCarPack, String> {
    if !valid_id(id) {
        return Err("Invalid custom car pack id".into());
    }
    read_json(&cars_dir_in(root).join(id).join("manifest.json"))
        .ok_or_else(|| "Custom car pack is no longer in your library.".into())
}

pub fn get_boost_in(root: &Path, id: &str) -> Result<ImportedBoostPack, String> {
    if !valid_id(id) {
        return Err("Invalid boost meter pack id".into());
    }
    read_json(&boosts_dir_in(root).join(id).join("manifest.json"))
        .ok_or_else(|| "Boost meter pack is no longer in your library.".into())
}

pub fn delete_car_in(root: &Path, id: &str) -> Result<(), String> {
    if !valid_id(id) {
        return Err("Invalid custom car pack id".into());
    }
    let d = cars_dir_in(root).join(id);
    if d.is_dir() {
        fs::remove_dir_all(&d).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn delete_boost_in(root: &Path, id: &str) -> Result<(), String> {
    if !valid_id(id) {
        return Err("Invalid boost meter pack id".into());
    }
    let d = boosts_dir_in(root).join(id);
    if d.is_dir() {
        fs::remove_dir_all(&d).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn read_car_preview_in(root: &Path, id: &str) -> Option<Vec<u8>> {
    if !valid_id(id) {
        return None;
    }
    fs::read(cars_dir_in(root).join(id).join("preview.png")).ok()
}

pub fn read_boost_preview_in(root: &Path, id: &str) -> Option<Vec<u8>> {
    if !valid_id(id) {
        return None;
    }
    fs::read(boosts_dir_in(root).join(id).join("preview.png")).ok()
}

pub fn load_boost_images_in(root: &Path, id: &str, variant_index: usize) -> Result<(String, AcBoostMeterImages), String> {
    let pack = get_boost_in(root, id)?;
    let variant = pack
        .variants
        .iter()
        .find(|v| v.index == variant_index)
        .or_else(|| pack.variants.first())
        .ok_or("Boost meter pack has no variants")?;
    let base = boosts_dir_in(root).join(id);
    let load_one = |rel: &Option<String>| -> Result<Option<RgbaImage>, String> {
        let Some(ref r) = rel else { return Ok(None) };
        let safe = strict_safe_rel(r)?;
        let img = image::open(base.join(safe))
            .map_err(|e| format!("Missing boost meter layer '{r}': {e}"))?
            .to_rgba8();
        Ok(Some(img))
    };
    let imgs = AcBoostMeterImages {
        background: load_one(&variant.background)?,
        fill: load_one(&variant.fill)?,
        tint: load_one(&variant.tint)?,
        glow: load_one(&variant.glow)?,
    };
    let label = if pack.variants.len() > 1 {
        format!("{} ({})", pack.name, variant.name)
    } else {
        pack.name.clone()
    };
    Ok((label, imgs))
}

pub fn render_boost_variant_preview_in(root: &Path, id: &str, variant_index: usize, amount: f32, size: u32) -> Result<Vec<u8>, String> {
    let (_, imgs) = load_boost_images_in(root, id, variant_index)?;
    let composed = compose_ac_boost_preview(&imgs, amount, size);
    encode_png(&composed)
}

// ── Apply & restore helpers ──────────────────────────────────────────────────

/// Applies an imported custom car pack entry for `target_body_id` by staging its validated `.upk`
/// into `<cooked_dir>/mods/CustomCars/` and writing a remapped AlphaConsole `.json` manifest
/// (to BakkesMod's `acplugin/CustomCars/` when present, and recorded for clean removal on Restore).
pub fn apply_custom_car_in(
    root: &Path,
    cooked_dir: &Path,
    ac_custom_cars_json_dir: Option<&Path>,
    pack_id: &str,
    entry_index: usize,
    target_body_id: i64,
) -> Result<String, String> {
    let pack = get_car_in(root, pack_id)?;
    let car = pack
        .entries
        .get(entry_index)
        .or_else(|| pack.entries.first())
        .ok_or("Custom car pack has no car definitions")?;
    let safe_upk_rel = strict_safe_rel(&car.upk_file)?;
    let src_upk = cars_dir_in(root).join(&pack.id).join(safe_upk_rel);
    let orig_stem = Path::new(&car.upk_file)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("customcar");
    let staged_name = format!("ug_{}_{}.upk", safe_name(&pack.id), safe_name(orig_stem));
    let staged_path = stage_ac_custom_car_upk(cooked_dir, &src_upk, &staged_name)?;
    let staged_sha = sha256_file(&staged_path).unwrap_or_default();

    let mut manifest: StagedCarsManifest = read_json(&staged_manifest_path(root)).unwrap_or_default();
    manifest.cooked_dir = Some(cooked_dir.to_path_buf());
    manifest.files.retain(|r| r.path != staged_path);
    manifest.files.push(StagedCarRecord { path: staged_path.clone(), sha256: staged_sha });

    // Emit body-ID-remapped AlphaConsole JSON pointing at the staged UPK stem.
    let mut json_note = String::new();
    if let Some(json_dir) = ac_custom_cars_json_dir {
        let mesh_obj = car.entry.split_mesh_path().map(|(_, o)| o).unwrap_or("Mesh");
        let staged_stem = staged_name.strip_suffix(".upk").unwrap_or(&staged_name);
        let mesh_override = format!("{staged_stem}.{mesh_obj}");
        let doc = car.entry.to_alphaconsole_json(target_body_id, Some(&mesh_override));
        let json_path = json_dir.join(format!("ug_{}.json", safe_name(&pack.id)));
        let json_bytes = serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?;
        write_atomic(&json_path, &json_bytes)?;
        let json_sha = sha256_bytes(&json_bytes);
        manifest.files.retain(|r| r.path != json_path);
        manifest.files.push(StagedCarRecord { path: json_path, sha256: json_sha });
        json_note = " + AlphaConsole JSON".into();
    }
    write_json(&staged_manifest_path(root), &manifest)?;

    Ok(format!(
        "Staged custom car '{}' for body ID {target_body_id} ({}{json_note})",
        car.entry.name, staged_name
    ))
}

/// Removes every staged custom car `.upk`/`.json` recorded by Underglow (verifying SHA-256 so
/// unrelated user files are never deleted) and cleans up empty `mods/CustomCars` directories.
pub fn restore_staged_custom_cars_in(root: &Path, cooked_dir: &Path) -> Vec<String> {
    let mp = staged_manifest_path(root);
    let Some(manifest) = read_json::<StagedCarsManifest>(&mp) else {
        return Vec::new();
    };
    let mut removed = Vec::new();
    for rec in &manifest.files {
        if !rec.path.is_file() {
            continue;
        }
        let current_sha = sha256_file(&rec.path).unwrap_or_default();
        if !rec.sha256.is_empty() && current_sha != rec.sha256 {
            continue;
        }
        if fs::remove_file(&rec.path).is_ok() {
            removed.push(rec.path.file_name().unwrap_or_default().to_string_lossy().to_string());
        }
    }
    // Prune empty mods/CustomCars and mods directories inside CookedPCConsole.
    for dir in [cooked_dir.join("mods").join("CustomCars"), cooked_dir.join("mods")] {
        if dir.is_dir() && fs::read_dir(&dir).map_or(false, |mut rd| rd.next().is_none()) {
            let _ = fs::remove_dir(&dir);
        }
    }
    let _ = fs::remove_file(&mp);
    removed
}

/// Applies an imported boost meter variant directly into `GFX_Hud_SF.upk`, `GFx_ReplayHud_SF.upk`,
/// and `GFX_SpectatorHud_SF.upk`.
pub fn apply_custom_boost_in(root: &Path, cooked_dir: &Path, pack_id: &str, variant_index: usize) -> Result<String, String> {
    let (label, imgs) = load_boost_images_in(root, pack_id, variant_index)?;
    build_ac_custom_boost(cooked_dir, &label, &imgs).map(|(m, _)| m)
}

// ── Default Underglow root wrappers ──────────────────────────────────────────

pub fn import_car(path: &Path) -> Result<ImportedCarPack, String> {
    import_car_into(&imports_root(), path)
}

pub fn import_boost(path: &Path) -> Result<ImportedBoostPack, String> {
    import_boost_into(&imports_root(), path)
}

pub fn list_cars() -> Vec<ImportedCarPack> {
    list_cars_in(&imports_root())
}

pub fn list_boosts() -> Vec<ImportedBoostPack> {
    list_boosts_in(&imports_root())
}

pub fn delete_car(id: &str) -> Result<(), String> {
    delete_car_in(&imports_root(), id)
}

pub fn delete_boost(id: &str) -> Result<(), String> {
    delete_boost_in(&imports_root(), id)
}

pub fn read_car_preview(id: &str) -> Option<Vec<u8>> {
    read_car_preview_in(&imports_root(), id)
}

pub fn read_boost_preview(id: &str) -> Option<Vec<u8>> {
    read_boost_preview_in(&imports_root(), id)
}

pub fn render_boost_variant_preview(id: &str, variant_index: usize, amount: f32, size: u32) -> Result<Vec<u8>, String> {
    render_boost_variant_preview_in(&imports_root(), id, variant_index, amount, size)
}

pub fn apply_custom_car(cooked_dir: &Path, pack_id: &str, entry_index: usize, target_body_id: i64) -> Result<String, String> {
    let ac_dir = crate::bakkes::data_root()
        .filter(|r| r.is_dir())
        .map(|r| r.join("data").join("acplugin").join("CustomCars"));
    apply_custom_car_in(&imports_root(), cooked_dir, ac_dir.as_deref(), pack_id, entry_index, target_body_id)
}

pub fn restore_staged_custom_cars(cooked_dir: &Path) -> Vec<String> {
    restore_staged_custom_cars_in(&imports_root(), cooked_dir)
}

pub fn apply_custom_boost(cooked_dir: &Path, pack_id: &str, variant_index: usize) -> Result<String, String> {
    apply_custom_boost_in(&imports_root(), cooked_dir, pack_id, variant_index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn png_bytes(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
        let im = RgbaImage::from_pixel(w, h, Rgba(rgba));
        encode_png(&im).unwrap()
    }

    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut z = ZipWriter::new(Cursor::new(&mut buf));
            for (name, data) in entries {
                z.start_file(*name, SimpleFileOptions::default()).unwrap();
                z.write_all(data).unwrap();
            }
            z.finish().unwrap();
        }
        buf
    }

    fn synthetic_car_upk(mesh_name: &str) -> Vec<u8> {
        let names = vec![
            "None",
            "Class",
            "SkeletalMesh",
            "Package",
            "Engine",
            mesh_name,
        ];
        let mut nt = Vec::new();
        for n in &names {
            let mut b = n.as_bytes().to_vec();
            b.push(0);
            nt.extend_from_slice(&(b.len() as i32).to_le_bytes());
            nt.extend_from_slice(&b);
            nt.extend_from_slice(&0u64.to_le_bytes());
        }
        let nidx = |s: &str| names.iter().position(|x| *x == s).unwrap() as i32;
        let mut it = Vec::new();
        for (cls, obj) in [("Package", "Engine"), ("Class", "SkeletalMesh")] {
            it.extend_from_slice(&0i32.to_le_bytes());
            it.extend_from_slice(&0i32.to_le_bytes());
            it.extend_from_slice(&nidx(cls).to_le_bytes());
            it.extend_from_slice(&0i32.to_le_bytes());
            it.extend_from_slice(&0i32.to_le_bytes());
            it.extend_from_slice(&nidx(obj).to_le_bytes());
            it.extend_from_slice(&0i32.to_le_bytes());
        }
        let name_off = 129u32;
        let imp_off = name_off + nt.len() as u32;
        let exp_off = imp_off + it.len() as u32;
        let hdr_sz = exp_off + 68;
        let blob = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let mut et = Vec::new();
        et.extend_from_slice(&(-2i32).to_le_bytes());
        et.extend_from_slice(&0i32.to_le_bytes());
        et.extend_from_slice(&0i32.to_le_bytes());
        et.extend_from_slice(&nidx(mesh_name).to_le_bytes()); // ObjectName idx @12
        et.extend_from_slice(&0i32.to_le_bytes()); // ObjectName num @16
        et.extend_from_slice(&0i32.to_le_bytes()); // Archetype @20
        et.extend_from_slice(&0u64.to_le_bytes()); // ObjectFlags @24
        et.extend_from_slice(&(blob.len() as i32).to_le_bytes()); // SerialSize @32
        et.extend_from_slice(&(hdr_sz as i32).to_le_bytes()); // SerialOffset @36
        et.extend_from_slice(&0i32.to_le_bytes()); // ExportFlags @40
        et.extend_from_slice(&0i32.to_le_bytes()); // NetObjectCount @44
        et.extend_from_slice(&[0u8; 16]); // GUID
        et.extend_from_slice(&0u32.to_le_bytes()); // PackageFlags
        let mut out = vec![0u8; name_off as usize];
        out[0..4].copy_from_slice(&rl_swapper::upk_engine::PACKAGE_FILE_TAG.to_le_bytes());
        out[4..6].copy_from_slice(&868u16.to_le_bytes());
        out[6..8].copy_from_slice(&0u16.to_le_bytes());
        out[8..12].copy_from_slice(&hdr_sz.to_le_bytes());
        out[12..16].copy_from_slice(&5i32.to_le_bytes());
        out[16..21].copy_from_slice(b"None\0");
        out[21..25].copy_from_slice(&0x0002_0001u32.to_le_bytes());
        out[25..29].copy_from_slice(&(names.len() as u32).to_le_bytes());
        out[29..33].copy_from_slice(&name_off.to_le_bytes());
        out[33..37].copy_from_slice(&1u32.to_le_bytes());
        out[37..41].copy_from_slice(&exp_off.to_le_bytes());
        out[41..45].copy_from_slice(&2u32.to_le_bytes());
        out[45..49].copy_from_slice(&imp_off.to_le_bytes());
        out.extend_from_slice(&nt);
        out.extend_from_slice(&it);
        out.extend_from_slice(&et);
        out.extend_from_slice(&blob);
        out
    }

    #[test]
    fn imports_stages_and_restores_synthetic_custom_car() {
        let t = tempfile::tempdir().unwrap();
        let lib = t.path().join("lib");
        let cooked = t.path().join("CookedPCConsole");
        let ac_json = t.path().join("acplugin/CustomCars");
        fs::create_dir_all(&cooked).unwrap();
        // Sentinel Body_Octane_SF.upk must remain untouched byte-for-byte.
        let body_path = cooked.join("Body_Octane_SF.upk");
        fs::write(&body_path, b"ORIGINAL_BODY_BYTES").unwrap();

        let upk = synthetic_car_upk("ae86_SK");
        let json = br#"{"AE86":{"MeshPath":"AE86.ae86_SK","BodyId":22,"WheelScale":{"Front":0.8,"Back":0.8}}}"#;
        let zip_path = t.path().join("ae86.zip");
        fs::write(&zip_path, zip_of(&[("AE86/AE86.json", json), ("AE86/AE86.upk", &upk)])).unwrap();

        let prev = inspect_source(&zip_path).unwrap();
        assert_eq!(prev.kind, AcImportKind::CustomCar);
        assert_eq!(prev.cars.len(), 1);
        assert_eq!(prev.cars[0].entry.name, "AE86");

        let imported = import_car_into(&lib, &zip_path).unwrap();
        assert_eq!(list_cars_in(&lib).len(), 1);

        let msg = apply_custom_car_in(&lib, &cooked, Some(&ac_json), &imported.id, 0, 23).unwrap();
        assert!(msg.contains("body ID 23"));
        assert_eq!(fs::read(&body_path).unwrap(), b"ORIGINAL_BODY_BYTES");
        let staged_upks: Vec<_> = fs::read_dir(cooked.join("mods/CustomCars")).unwrap().flatten().collect();
        assert_eq!(staged_upks.len(), 1);
        assert_eq!(fs::read(staged_upks[0].path()).unwrap(), upk);

        let removed = restore_staged_custom_cars_in(&lib, &cooked);
        assert_eq!(removed.len(), 2);
        assert!(!cooked.join("mods").exists());
        assert_eq!(fs::read(&body_path).unwrap(), b"ORIGINAL_BODY_BYTES");
    }

    #[test]
    fn imports_multi_variant_boost_meter_and_previews() {
        let t = tempfile::tempdir().unwrap();
        let lib = t.path().join("lib");
        let bg = png_bytes(64, 64, [20, 25, 35, 220]);
        let fill = png_bytes(64, 64, [0, 240, 180, 255]);
        let zip_path = t.path().join("ranks.zip");
        fs::write(
            &zip_path,
            zip_of(&[
                ("RankBoost/b.json", br#"{"Bronze":{"Background":"b.png","Fill":"bb.png","Tint":"","Glow":""}}"#),
                ("RankBoost/b.png", &bg),
                ("RankBoost/bb.png", &fill),
                ("RankBoost/sub/g.json", br#"{"Gold":{"Background":"g.png","Fill":"gg.png"}}"#),
                ("RankBoost/sub/g.png", &bg),
                ("RankBoost/sub/gg.png", &fill),
            ]),
        )
        .unwrap();

        let prev = inspect_source(&zip_path).unwrap();
        assert_eq!(prev.kind, AcImportKind::BoostMeter);
        assert_eq!(prev.boost_variants.len(), 2);
        assert!(prev.preview_png_b64.is_some());

        let imported = import_boost_into(&lib, &zip_path).unwrap();
        assert_eq!(imported.variants.len(), 2);
        let p = render_boost_variant_preview_in(&lib, &imported.id, 0, 0.5, 128).unwrap();
        assert!(p.starts_with(b"\x89PNG"));
    }

    #[test]
    fn rejects_malicious_and_invalid_imports_without_touching_library() {
        let t = tempfile::tempdir().unwrap();
        let lib = t.path().join("lib");
        let bg = png_bytes(32, 32, [10, 20, 30, 255]);

        // Seed one valid boost pack first.
        let good_zip = t.path().join("good.zip");
        fs::write(
            &good_zip,
            zip_of(&[
                ("ok.json", br#"{"Good":{"Background":"bg.png"}}"#),
                ("bg.png", &bg),
            ]),
        )
        .unwrap();
        let good = import_boost_into(&lib, &good_zip).unwrap();

        // Path traversal
        let bad_trav = t.path().join("trav.zip");
        fs::write(&bad_trav, zip_of(&[("../evil.json", b"{}"), ("bg.png", &bg)])).unwrap();
        assert!(import_boost_into(&lib, &bad_trav).is_err());

        // Absolute path
        let bad_abs = t.path().join("abs.zip");
        fs::write(&bad_abs, zip_of(&[("/etc/passwd", b"x")])).unwrap();
        assert!(import_boost_into(&lib, &bad_abs).is_err());

        // Backslash path
        let bad_bs = t.path().join("bs.zip");
        fs::write(&bad_bs, zip_of(&[(r"a\b.json", b"{}")])).unwrap();
        assert!(import_boost_into(&lib, &bad_bs).is_err());

        // Missing reference inside valid JSON
        let bad_ref = t.path().join("missing.zip");
        fs::write(&bad_ref, zip_of(&[("m.json", br#"{"X":{"Background":"nope.png"}}"#)])).unwrap();
        assert!(import_boost_into(&lib, &bad_ref).is_err());

        // Raw FBX without UPK
        let bad_fbx = t.path().join("fbx.zip");
        fs::write(&bad_fbx, zip_of(&[("car.fbx", b"Kaydara")])).unwrap();
        assert!(import_car_into(&lib, &bad_fbx).is_err());

        // Symlink inside zip
        let bad_sym = t.path().join("sym.zip");
        {
            let mut buf = Vec::new();
            let mut z = ZipWriter::new(Cursor::new(&mut buf));
            let opts = SimpleFileOptions::default().unix_permissions(0o120777);
            z.start_file("link.json", opts).unwrap();
            z.write_all(b"/etc/passwd").unwrap();
            z.finish().unwrap();
            fs::write(&bad_sym, buf).unwrap();
        }
        assert!(import_boost_into(&lib, &bad_sym).is_err());

        // Existing library is 100% intact.
        let listed = list_boosts_in(&lib);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, good.id);
    }

    #[test]
    fn folder_import_and_symlink_rejection() {
        let t = tempfile::tempdir().unwrap();
        let lib = t.path().join("lib");
        let folder = t.path().join("my_boost");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("m.json"), br#"{"Mint":{"Background":"bg.png","Fill":"fill.png"}}"#).unwrap();
        fs::write(folder.join("bg.png"), png_bytes(32, 32, [10, 12, 16, 200])).unwrap();
        fs::write(folder.join("fill.png"), png_bytes(32, 32, [40, 230, 170, 255])).unwrap();

        let imported = import_boost_into(&lib, &folder).unwrap();
        assert_eq!(imported.name, "my_boost");
        assert_eq!(imported.variants.len(), 1);

        // Clean error when CookedPCConsole lacks HUD packages.
        let empty_cooked = t.path().join("empty_cooked");
        fs::create_dir_all(&empty_cooked).unwrap();
        assert!(apply_custom_boost_in(&lib, &empty_cooked, &imported.id, 0).is_err());

        #[cfg(unix)]
        {
            let sym_folder = t.path().join("sym_boost");
            fs::create_dir_all(&sym_folder).unwrap();
            std::os::unix::fs::symlink(folder.join("bg.png"), sym_folder.join("bg.png")).unwrap();
            fs::write(sym_folder.join("m.json"), br#"{"S":{"Background":"bg.png"}}"#).unwrap();
            assert!(import_boost_into(&lib, &sym_folder).is_err());
        }
    }

    #[test]
    fn real_public_samples_parse_if_present() {
        let samples = Path::new("/tmp/ug-ac-samples");
        for fn_car in ["car1.zip", "car2.zip", "car3.zip", "car4.zip", "car5.zip"] {
            let car = samples.join(fn_car);
            if car.is_file() {
                let p = inspect_source(&car).unwrap_or_else(|e| panic!("{fn_car} failed: {e}"));
                assert_eq!(p.kind, AcImportKind::CustomCar, "{fn_car} kind");
                assert!(!p.cars.is_empty(), "{fn_car} entries");
            }
        }
        for fn_boost in ["boost1.zip", "boost2.zip", "boost3.zip", "boost4.zip"] {
            let boost = samples.join(fn_boost);
            if boost.is_file() {
                let p = inspect_source(&boost).unwrap_or_else(|e| panic!("{fn_boost} failed: {e}"));
                assert_eq!(p.kind, AcImportKind::BoostMeter, "{fn_boost} kind");
                assert!(!p.boost_variants.is_empty(), "{fn_boost} variants");
                assert!(p.preview_png_b64.is_some(), "{fn_boost} preview");
            }
        }
    }
}
