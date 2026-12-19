//! Epic Games Steam Workshop Map Loader (`Labs_Underpass_P.upk`), Local Workshop Library
//! (.UDK / .UPK / .ZIP), `workshopTextures` Dependency Scanner & Installer, and Online
//! Community Workshop Catalog (`lethamyr.com` API).

use crate::upk_engine::{
    clear_rl_texture_cache, get_appdata_dir, parse_upk_prefix, write_game_file,
    read_fstring_at, read_i32_le, read_u32_le, restore_single_package, unpack_upk_from_disk,
    PACKAGE_FILE_TAG,
};
use image::RgbaImage;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};
use zip::ZipArchive;

fn shared_http_client() -> Option<&'static reqwest::blocking::Client> {
    static CLIENT: OnceLock<Option<reqwest::blocking::Client>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(15))
                .user_agent(WORKSHOP_USER_AGENT)
                .build()
                .ok()
        })
        .as_ref()
}

const WORKSHOP_USER_AGENT: &str = "Underglow (+https://underglow.fayber.dev)";
const MAX_MAP_DOWNLOAD: u64 = 512 * 1024 * 1024;
const MAX_MAP_EXPANDED: u64 = 1024 * 1024 * 1024;

/// Enforces a portable path component independent of the host doing extraction.
pub fn safe_archive_component(part: &str) -> bool {
    let stem = part
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !part.is_empty()
        && !part.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*'])
        && !part.ends_with(['.', ' '])
        && !part.chars().any(char::is_control)
        && !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !["COM", "LPT"].into_iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|number| {
                matches!(
                    number,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        })
}

/// A private, uniquely named staging directory on the destination filesystem.
pub struct WorkshopStage(PathBuf);

impl WorkshopStage {
    pub fn new(parent: &Path) -> Result<Self, String> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);

        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        loop {
            let path = parent.join(format!(
                ".underglow-stage-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for WorkshopStage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub const WORKSHOP_SAFE_SLOT: &str = "Labs_Underpass_P.upk";
pub const WORKSHOP_TEXTURES_CDN_FALLBACK_URL: &str =
    "https://cdn.bakkesplugins.com/uploads/bda9556fe79d4359afb8e000ac7ec63e-96_1.0.0_6858564db4de4cba8ce31032563a0c44.zip";

pub fn get_workshop_library_dir() -> PathBuf {
    let p = get_appdata_dir().join("Workshop Maps");
    let _ = fs::create_dir_all(&p);
    p
}

pub fn get_workshop_textures_dir() -> PathBuf {
    let p = get_appdata_dir().join("Workshop Textures");
    let _ = fs::create_dir_all(&p);
    p
}

pub fn get_workshop_thumb_cache_dir() -> PathBuf {
    let p = get_appdata_dir().join("Cache").join("Workshop Thumbs");
    let _ = fs::create_dir_all(&p);
    p
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkshopMapEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub map_file_rel: String,
    /// Thumbnail path relative to the library root. Older entries store a bare filename.
    pub thumb_file_rel: Option<String>,
    pub extra_files_rel: Vec<String>,
    pub source_url: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineWorkshopItem {
    pub name: String,
    pub short_desc: String,
    pub download_url: String,
    pub thumb_url: Option<String>,
    pub downloads: u64,
    pub likes: u64,
    pub rating: Option<f32>,
    pub author: Option<String>,
    #[serde(default)]
    pub source: String,
    #[serde(default = "default_true")]
    pub direct_download: bool,
}

#[derive(Debug, Clone)]
pub struct OnlineWorkshopPage {
    pub page: usize,
    pub last_page: usize,
    pub total: usize,
    pub items: Vec<OnlineWorkshopItem>,
}

// ── UE3 / UDK External Dependency & `workshopTextures` Scanner ───────────────

const BUILTIN_ENGINE_PACKAGES: &[&str] = &[
    "core",
    "engine",
    "enginematerials",
    "engineresources",
    "engine_materialfunctions02",
    "tagame",
    "projectx",
    "akaudio",
    "gfxui",
    "gfxuieditor",
    "ipdrv",
    "windrv",
    "onlinesubsystempc",
    "onlinesubsystemps4",
    "onlinesubsystemdurango",
    "onlinesubsystemsteamworks",
    "onlinesubsystemepic",
    "physicalmaterials",
    "postprocess",
    "fxactorevents",
    "customcolors",
    "psy_materialfunctions",
    "editormeshes",
    "editorresources",
    "unrealed",
    "temp",
    "transient",
];

/// Parses the `ImportTable` of an unencrypted `.udk` or encrypted `.upk` map and returns any root
/// `Package` dependencies that are missing from `cooked_dir`.
pub fn scan_upk_external_dependencies(map_path: &Path, cooked_dir: &Path) -> Vec<String> {
    let mut missing = Vec::new();
    let Ok(mut f) = File::open(map_path) else {
        return missing;
    };
    let file_len = f.metadata().map(|m| m.len() as usize).unwrap_or(0);
    if file_len < 64 {
        return missing;
    }
    let probe_len = file_len.min(512 * 1024);
    let mut raw = vec![0u8; probe_len];
    if f.read_exact(&mut raw).is_err() {
        return missing;
    }
    let Ok(pfx) = parse_upk_prefix(&raw) else {
        return missing;
    };

    // Build case-insensitive set of packages present in CookedPCConsole
    let mut existing_pkgs: HashSet<String> = HashSet::new();
    if let Ok(entries) = fs::read_dir(cooked_dir) {
        for e in entries.flatten() {
            let nm = e.file_name().to_string_lossy().to_lowercase();
            if let Some(stem) = nm.strip_suffix(".upk") {
                existing_pkgs.insert(stem.to_string());
            }
        }
    }

    let mut pkg_names: Vec<String> = Vec::new();
    let comp_flags = if pfx.compression_flags_off + 4 <= raw.len() {
        read_u32_le(&raw, pfx.compression_flags_off)
    } else {
        0
    };
    let needed_hdr_end = pfx.import_offset.saturating_add(pfx.import_count.saturating_mul(28));
    let is_plain_udk = (pfx.package_flags & 0x800) == 0
        && comp_flags == 0
        && pfx.name_offset > 0
        && needed_hdr_end <= file_len
        && needed_hdr_end <= 32 * 1024 * 1024;

    if is_plain_udk {
        if needed_hdr_end > raw.len() {
            let extra = needed_hdr_end - raw.len();
            let old_len = raw.len();
            raw.resize(needed_hdr_end, 0);
            if f.read_exact(&mut raw[old_len..old_len + extra]).is_err() {
                raw.truncate(old_len);
            }
        }
    }

    if is_plain_udk && needed_hdr_end <= raw.len() {
        // Walk plaintext NameTable directly
        let mut names = Vec::with_capacity(pfx.name_count);
        let mut npos = pfx.name_offset;
        let mut ok = true;
        for _ in 0..pfx.name_count {
            if let Some((nm, next_p)) = read_fstring_at(&raw, npos) {
                if next_p + 8 <= raw.len() {
                    names.push(nm);
                    npos = next_p + 8;
                    continue;
                }
            }
            ok = false;
            break;
        }
        if ok && !names.is_empty() {
            for i in 0..pfx.import_count {
                let off = pfx.import_offset + i * 28;
                let outer = read_i32_le(&raw, off + 16);
                let cn_idx = read_i32_le(&raw, off + 8) as usize;
                let on_idx = read_i32_le(&raw, off + 20) as usize;
                if outer == 0 {
                    let cname = names.get(cn_idx).map(|s| s.as_str()).unwrap_or("");
                    if cname.eq_ignore_ascii_case("Package") {
                        if let Some(pnm) = names.get(on_idx) {
                            pkg_names.push(pnm.clone());
                        }
                    }
                }
            }
        }
    }

    if pkg_names.is_empty() {
        if let Ok((upk, _)) = unpack_upk_from_disk(map_path) {
            for imp in &upk.imports {
                if imp.outer_index == 0 && upk.resolve_name(imp.class_name).eq_ignore_ascii_case("Package") {
                    pkg_names.push(upk.resolve_name(imp.object_name).to_string());
                }
            }
        }
    }

    let self_stem = map_path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();

    for pnm in pkg_names {
        let low = pnm.to_lowercase();
        if low.is_empty()
            || low == "none"
            || low == self_stem
            || BUILTIN_ENGINE_PACKAGES.contains(&low.as_str())
        {
            continue;
        }
        if !existing_pkgs.contains(&low) && !missing.iter().any(|m: &String| m.eq_ignore_ascii_case(&pnm)) {
            missing.push(format!("{}.upk", pnm));
        }
    }
    missing
}

/// Copies shared custom `workshopTextures` (`.upk` / `.tfc`) packages from `src_dir` into `cooked_dir`
/// without overwriting existing vanilla Rocket League packages. Returns `(copied, skipped_existing)`.
pub fn install_workshop_textures_folder(src_dir: &Path, cooked_dir: &Path) -> Result<(usize, usize), String> {
    if !src_dir.is_dir() || !cooked_dir.is_dir() {
        return Err("Invalid source workshopTextures or CookedPCConsole folder".into());
    }
    let mut copied = 0usize;
    let mut skipped = 0usize;
    for entry in walkdir::WalkDir::new(src_dir).max_depth(3).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let p = entry.path();
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if ext != "upk" && ext != "tfc" {
            continue;
        }
        let Some(fname) = p.file_name() else { continue };
        let dst = cooked_dir.join(fname);
        if dst.exists() {
            skipped += 1;
        } else if fs::copy(p, &dst).is_ok() {
            copied += 1;
        }
    }
    Ok((copied, skipped))
}

// ── Local Workshop Library Management ────────────────────────────────────────

pub fn sanitize_slug(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect();
    clean.trim_matches('_').to_string()
}

/// Deduplicates legacy timestamped folders (`<slug>_18651`, `<slug>_20300`) inside `Workshop Maps\`
/// so each map has a single canonical folder and entry.
pub fn deduplicate_workshop_library() -> usize {
    let root = get_workshop_library_dir();
    let Ok(entries) = fs::read_dir(&root) else {
        return 0;
    };
    let mut by_key: std::collections::HashMap<(String, String), Vec<(PathBuf, WorkshopMapEntry, SystemTime)>> =
        std::collections::HashMap::new();

    for e in entries.flatten() {
        let dir = e.path();
        if !dir.is_dir() {
            continue;
        }
        let meta_p = dir.join("workshop.json");
        if !meta_p.is_file() {
            continue;
        }
        let Ok(txt) = fs::read_to_string(&meta_p) else {
            continue;
        };
        let Ok(m) = serde_json::from_str::<WorkshopMapEntry>(&txt) else {
            continue;
        };
        let mtime = meta_p
            .metadata()
            .and_then(|md| md.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let key = (sanitize_slug(&m.name), m.map_file_rel.to_lowercase());
        by_key.entry(key).or_default().push((dir, m, mtime));
    }

    let mut removed = 0usize;
    for ((slug, _), mut group) in by_key {
        if group.len() <= 1 {
            continue;
        }
        // Prefer exact canonical slug folder if present; otherwise keep newest modified entry
        group.sort_by(|a, b| {
            let a_exact = a.1.id == slug;
            let b_exact = b.1.id == slug;
            b_exact.cmp(&a_exact).then_with(|| b.2.cmp(&a.2))
        });
        for (dup_dir, _, _) in group.into_iter().skip(1) {
            if fs::remove_dir_all(&dup_dir).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

pub fn list_library_maps() -> Vec<WorkshopMapEntry> {
    let _guard = MAP_LIBRARY_WRITE.lock().ok();
    let root = get_workshop_library_dir();
    let mut list = Vec::new();
    let Ok(entries) = fs::read_dir(&root) else {
        return list;
    };
    for e in entries.flatten() {
        if let Some(map) = read_library_entry(&e.path()) {
            list.push(map);
        }
    }
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    list
}

/// Finds a library map by exact ID or by matching its canonical slug prefix (for backwards-compatibility with legacy `_timestamp` IDs).
pub fn find_library_map_by_id_or_slug(id_or_slug: &str) -> Option<WorkshopMapEntry> {
    let maps = list_library_maps();
    if let Some(exact) = maps.iter().find(|e| e.id.eq_ignore_ascii_case(id_or_slug)) {
        return Some(exact.clone());
    }
    let q_slug = sanitize_slug(id_or_slug);
    maps.into_iter().find(|e| {
        let es = sanitize_slug(&e.name);
        !es.is_empty() && (es == q_slug || q_slug.starts_with(&format!("{}_", es)) || e.id.starts_with(&format!("{}_", q_slug)))
    })
}

pub fn delete_library_map(entry: &WorkshopMapEntry) -> Result<(), String> {
    if entry.id.is_empty()
        || entry.id == "."
        || entry.id.contains('/')
        || entry.id.contains('\\')
        || entry.id.contains("..")
    {
        return Err("Invalid workshop map ID".into());
    }
    let _guard = MAP_LIBRARY_WRITE.lock().map_err(|e| e.to_string())?;
    let dir = get_workshop_library_dir().join(&entry.id);
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

static MAP_LIBRARY_WRITE: Mutex<()> = Mutex::new(());

/// Imports a Workshop file into a deterministic folder after preparing it in private.
pub fn import_workshop_file_or_zip(
    src_path: &Path,
    display_name_override: Option<&str>,
    source_url: Option<&str>,
) -> Result<WorkshopMapEntry, String> {
    import_workshop_in(
        &get_workshop_library_dir(),
        src_path,
        display_name_override,
        source_url,
        None,
    )
}

fn import_workshop_in(
    root: &Path,
    src_path: &Path,
    display_name: Option<&str>,
    source_url: Option<&str>,
    online: Option<&OnlineWorkshopItem>,
) -> Result<WorkshopMapEntry, String> {
    if !src_path.is_file() {
        return Err(format!("File not found: {}", src_path.display()));
    }
    let ext = src_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let raw_title = display_name
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            src_path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .replace('_', " ")
        });
    let id = sanitize_slug(&raw_title);
    let id = if id.is_empty() {
        "workshop_map".into()
    } else if safe_archive_component(&id) {
        id
    } else {
        format!("workshop_{id}")
    };
    let stage = WorkshopStage::new(root)?;
    let dest_dir = stage.path().join("map");
    fs::create_dir(&dest_dir).map_err(|e| e.to_string())?;

    let mut map_file_rel: Option<String> = None;
    let mut best_map = (false, 0u64);
    let mut expanded = 0u64;
    let mut seen_files = HashSet::new();
    let mut thumb_file_rel: Option<String> = None;
    let mut extra_files_rel: Vec<String> = Vec::new();
    let mut description = online
        .map(|item| item.short_desc.clone())
        .filter(|desc| !desc.is_empty())
        .unwrap_or_else(|| "Imported Workshop Map (.UDK / .UPK)".into());

    if ext == "zip" {
        let f = File::open(src_path).map_err(|e| e.to_string())?;
        let mut archive = ZipArchive::new(f).map_err(|e| format!("Invalid ZIP archive: {e}"))?;
        for i in 0..archive.len() {
            let zf = archive.by_index(i).map_err(|e| e.to_string())?;
            if !zf.is_file() {
                continue;
            }
            let zname = zf.name().map_err(|e| e.to_string())?.to_string();
            let base_nm = zname.rsplit(['/', '\\']).next().unwrap_or("").to_string();
            if base_nm.starts_with('.') || !safe_archive_component(&base_nm) {
                continue;
            }
            let f_ext = Path::new(&base_nm)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();

            if f_ext == "udk" || f_ext == "upk" || f_ext == "tfc" {
                if !seen_files.insert(base_nm.to_ascii_lowercase()) {
                    return Err(format!(
                        "The Workshop archive contains duplicate file names: {base_nm}"
                    ));
                }
                let out_file = dest_dir.join(&base_nm);
                let mut out = File::create(&out_file).map_err(|e| e.to_string())?;
                let remaining = if online.is_some() {
                    MAX_MAP_EXPANDED - expanded
                } else {
                    u64::MAX - 1
                };
                let expected = zf.size();
                if expected > remaining {
                    return Err("The extracted Workshop archive exceeds the size limit.".into());
                }
                let sz =
                    io::copy(&mut zf.take(remaining + 1), &mut out).map_err(|e| e.to_string())?;
                if sz != expected {
                    return Err("The Workshop archive contains an incomplete file.".into());
                }
                expanded += sz;
                if f_ext != "tfc" && online.is_some() {
                    validate_map_file(&out_file, true)?;
                }
                let is_primary = f_ext == "udk" || base_nm.to_ascii_lowercase().ends_with("_p.upk");
                if f_ext != "tfc" && (is_primary, sz) > best_map {
                    if let Some(prev) = map_file_rel.replace(base_nm) {
                        extra_files_rel.push(prev);
                    }
                    best_map = (is_primary, sz);
                } else {
                    extra_files_rel.push(base_nm);
                }
            } else if matches!(f_ext.as_str(), "png" | "jpg" | "jpeg" | "webp")
                && thumb_file_rel.is_none()
            {
                let mut bytes = Vec::new();
                if zf.take(MAX_THUMB_BYTES + 1).read_to_end(&mut bytes).is_ok()
                    && bytes.len() as u64 <= MAX_THUMB_BYTES
                {
                    if let Ok(thumb) = image::load_from_memory(&bytes) {
                        if thumb
                            .thumbnail(220, 124)
                            .save(dest_dir.join("thumb.png"))
                            .is_ok()
                        {
                            thumb_file_rel = Some("thumb.png".into());
                        }
                    }
                }
            } else if f_ext == "json" && base_nm.to_lowercase().ends_with(".json") {
                let mut s = String::new();
                if zf.take(1024 * 1024).read_to_string(&mut s).is_ok() {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) {
                        if let Some(d) = v.get("desc").or_else(|| v.get("description")).and_then(|x| x.as_str()) {
                            description = d.to_string();
                        }
                    }
                }
            }
        }
    } else if ext == "udk" || ext == "upk" {
        let base_nm = src_path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        validate_map_file(src_path, online.is_some())?;
        fs::copy(src_path, dest_dir.join(&base_nm)).map_err(|e| e.to_string())?;
        map_file_rel = Some(base_nm);
    } else {
        return Err("Unsupported format. Select a .UDK, .UPK, or .ZIP Workshop archive.".into());
    }

    let map_rel = map_file_rel.ok_or("No .UDK or .UPK map package found inside archive.")?;
    if thumb_file_rel.is_none() {
        if let Some(thumb) = online
            .and_then(|m| m.thumb_url.as_deref())
            .and_then(fetch_or_cache_thumb)
        {
            if thumb.save(dest_dir.join("thumb.png")).is_ok() {
                thumb_file_rel = Some("thumb.png".into());
            }
        }
    }

    let entry = WorkshopMapEntry {
        id: id.clone(),
        name: raw_title,
        description,
        map_file_rel: map_rel,
        thumb_file_rel: thumb_file_rel.map(|name| format!("{id}/{name}")),
        extra_files_rel,
        source_url: source_url.map(|s| s.to_string()),
    };
    fs::write(
        dest_dir.join("workshop.json"),
        serde_json::to_vec_pretty(&entry).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;

    let _guard = MAP_LIBRARY_WRITE.lock().map_err(|e| e.to_string())?;
    let installed = root.join(&entry.id);
    // Re-downloading an intact map keeps the same files and library references.
    if online.is_some() {
        if let Some(existing) = read_library_entry(&installed) {
            if validate_map_file(&installed.join(&existing.map_file_rel), true).is_ok() {
                return Ok(existing);
            }
        }
    }
    if !installed.exists() {
        fs::rename(dest_dir, installed).map_err(|e| e.to_string())?;
        return Ok(entry);
    }
    // A replacement is fully validated before moving the old directory aside.
    let backup = stage.path().join("previous");
    fs::rename(&installed, &backup).map_err(|e| e.to_string())?;
    if let Err(e) = fs::rename(dest_dir, &installed) {
        if let Err(restore) = fs::rename(&backup, &installed) {
            std::mem::forget(stage);
            return Err(format!(
                "Could not restore the former map ({restore}). Its files are at {}.",
                backup.display()
            ));
        }
        return Err(format!("Could not publish the map: {e}"));
    }
    Ok(entry)
}

fn read_library_entry(dir: &Path) -> Option<WorkshopMapEntry> {
    let mut entry: WorkshopMapEntry =
        serde_json::from_slice(&fs::read(dir.join("workshop.json")).ok()?).ok()?;
    if let Some(file) = &mut entry.thumb_file_rel {
        if !file.contains(['/', '\\']) {
            *file = format!("{}/{file}", entry.id);
        }
    }
    Some(entry)
}

fn validate_map_file(path: &Path, parse_header: bool) -> Result<(), String> {
    let mut hdr = Vec::new();
    File::open(path)
        .and_then(|f| f.take(4096).read_to_end(&mut hdr))
        .map_err(|e| e.to_string())?;
    if hdr.len() < 64 || read_u32_le(&hdr, 0) != PACKAGE_FILE_TAG {
        return Err("File does not have a valid UE3 UPK/UDK header magic.".into());
    }
    if parse_header {
        parse_upk_prefix(&hdr).map_err(|e| format!("Corrupt UPK/UDK header: {e}"))?;
    }
    Ok(())
}

/// Loads a Workshop `.udk`/`.upk` map into the safe offline Free Play slot (`Labs_Underpass_P.upk`)
/// inside `cooked_dir`, automatically installing any bundled `.upk`/`.tfc` extra files and warning
/// about any remaining missing external texture dependencies.
pub fn load_workshop_map_into_underpass(
    cooked_dir: &Path,
    entry: &WorkshopMapEntry,
) -> Result<(String, Vec<String>), String> {
    let _guard = MAP_LIBRARY_WRITE.lock().map_err(|e| e.to_string())?;
    let target_path = cooked_dir.join(WORKSHOP_SAFE_SLOT);
    if !target_path.exists() {
        return Err(format!("Safe Workshop slot {} not found in {}", WORKSHOP_SAFE_SLOT, cooked_dir.display()));
    }

    let map_dir = get_workshop_library_dir().join(&entry.id);
    let src_map_path = map_dir.join(&entry.map_file_rel);
    if !src_map_path.is_file() {
        return Err(format!("Workshop map file missing: {}", src_map_path.display()));
    }

    let mut hdr_buf = [0u8; 4096];
    let hdr_n = {
        let mut f = File::open(&src_map_path).map_err(|e| e.to_string())?;
        f.read(&mut hdr_buf).map_err(|e| e.to_string())?
    };
    if hdr_n < 64 || read_u32_le(&hdr_buf[..hdr_n], 0) != PACKAGE_FILE_TAG {
        return Err("Invalid UPK/UDK package magic".into());
    }
    // IMPORTANT: Do NOT set PKG_COOKED (0x8) on uncooked .udk maps — Epic/Steam RL loads uncooked
    // .udk files natively when copied unmodified, whereas forcing 0x8 triggers Bad name index crashes.
    let _ = parse_upk_prefix(&hdr_buf[..hdr_n]).map_err(|e| format!("Corrupt UPK/UDK header: {e}"))?;

    // Copy any non-conflicting bundled extra texture/dependency UPKs shipped in the zip
    let mut copied_extras = 0usize;
    for extra in &entry.extra_files_rel {
        let ep = map_dir.join(extra);
        let dst = cooked_dir.join(extra);
        if ep.is_file() && !dst.exists() {
            if fs::copy(&ep, &dst).is_ok() {
                copied_extras += 1;
            }
        }
    }

    // Also auto-install any cached shared Workshop Textures from `Downloads\RL Swapper\Workshop Textures`
    let tex_dir = get_workshop_textures_dir();
    if let Ok((c, _)) = install_workshop_textures_folder(&tex_dir, cooked_dir) {
        copied_extras += c;
    }

    let missing_deps = scan_upk_external_dependencies(&src_map_path, cooked_dir);

    write_game_file(&target_path, fs::read(&src_map_path).map_err(|e| e.to_string())?)?;
    clear_rl_texture_cache();

    let extra_note = if copied_extras > 0 {
        format!(" (+{} bundled texture packs)", copied_extras)
    } else {
        String::new()
    };
    Ok((
        format!(
            "Loaded '{}' into Free Play ({}){} — launch Play > Training > Free Play > Underpass!",
            entry.name, WORKSHOP_SAFE_SLOT, extra_note
        ),
        missing_deps,
    ))
}

/// Restores `Labs_Underpass_P.upk` back to its pristine Rocket League original.
pub fn restore_workshop_underpass(cooked_dir: &Path) -> bool {
    let p = cooked_dir.join(WORKSHOP_SAFE_SLOT);
    let ok = restore_single_package(&p);
    clear_rl_texture_cache();
    ok
}

// ── Online Community Workshop Browser (`lethamyr.com/api/v1/maps`) ───────────

pub fn fetch_lethamyr_catalog_page(page: usize) -> Result<OnlineWorkshopPage, String> {
    let client = shared_http_client().ok_or_else(|| "Failed to initialize HTTP client".to_string())?;

    let url = format!("https://lethamyr.com/api/v1/maps?page={}", page.max(1));
    let val: serde_json::Value = client
        .get(&url)
        .send()
        .map_err(|e| format!("Network error: {e}"))?
        .error_for_status()
        .map_err(|e| format!("API error: {e}"))?
        .json()
        .map_err(|e| format!("Invalid JSON: {e}"))?;

    let mut items = Vec::new();
    if let Some(arr) = val.get("data").and_then(|d| d.as_array()) {
        for obj in arr {
            let name = obj.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let dl = obj.get("download_url").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if name.is_empty() || dl.is_empty() {
                continue;
            }
            let short_desc = obj
                .get("description_short")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let thumb_url = obj
                .get("media")
                .and_then(|m| m.as_array())
                .and_then(|a| a.first())
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let downloads = obj
                .get("counts")
                .and_then(|c| c.get("downloads"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let likes = obj
                .get("counts")
                .and_then(|c| c.get("likes"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            items.push(OnlineWorkshopItem {
                name,
                short_desc,
                download_url: dl,
                thumb_url,
                downloads,
                likes,
                rating: None,
                author: None,
                source: "Lethamyr".into(),
                direct_download: true,
            });
        }
    }

    let meta = val.get("meta");
    let cur_p = meta.and_then(|m| m.get("current_page")).and_then(|v| v.as_u64()).unwrap_or(1) as usize;
    let last_p = meta.and_then(|m| m.get("last_page")).and_then(|v| v.as_u64()).unwrap_or(1) as usize;
    let total = meta.and_then(|m| m.get("total")).and_then(|v| v.as_u64()).unwrap_or(items.len() as u64) as usize;

    Ok(OnlineWorkshopPage {
        page: cur_p,
        last_page: last_p,
        total,
        items,
    })
}

/// Extracts a direct CDN archive link (`https://cdn.bakkesplugins.com/uploads/...zip/.udk/.upk`)
/// or fallback Drive/map download URL from a BakkesPlugins map detail page.
pub fn extract_bakkesplugins_download_url(html: &str) -> Option<String> {
    let has_archive_ext = |url: &str| {
        let base = url.split(['?', '#']).next().unwrap_or(url).to_lowercase();
        base.ends_with(".zip") || base.ends_with(".udk") || base.ends_with(".upk")
    };
    let mut scan = html;
    while let Some(pos) = scan.find("https://cdn.bakkesplugins.com/uploads/") {
        let sub = &scan[pos..];
        let end = sub
            .find(|c: char| matches!(c, '"' | '\'' | '<' | '>' | ' ' | '\\'))
            .unwrap_or(sub.len());
        let url = &sub[..end];
        if has_archive_ext(url) {
            return Some(url.to_string());
        }
        scan = &scan[pos + end.max(1)..];
    }
    for prefix in ["https://drive.google.com/file/d/", "https://drive.google.com/uc?"] {
        if let Some(pos) = html.find(prefix) {
            let sub = &html[pos..];
            let end = sub
                .find(|c: char| matches!(c, '"' | '\'' | '<' | '>' | ' ' | '\\'))
                .unwrap_or(sub.len());
            return Some(sub[..end].to_string());
        }
    }
    None
}

/// Queries Steam Workshop Browse pages + Valve's public `GetPublishedFileDetails/v1/` API
/// for top Rocket League Workshop maps (`appid=252950`), returning metadata + thumbnails + direct links where hosted.
fn fetch_steam_workshop_catalog_items(
    client: &reqwest::blocking::Client,
    max_pages: usize,
) -> Vec<OnlineWorkshopItem> {
    let pages: Vec<usize> = (1..=max_pages).collect();
    let per_page_ids: Vec<Vec<String>> = pages
        .into_par_iter()
        .filter_map(|p| {
            let url = format!(
                "https://steamcommunity.com/workshop/browse/?appid=252950&browsesort=totaluniquesubscribers&section=readytouseitems&p={}",
                p
            );
            let html = client.get(&url).send().ok()?.text().ok()?;
            let mut ids = Vec::new();
            let mut scan = html.as_str();
            while let Some(pos) = scan.find("sharedfiles/filedetails/?id=") {
                let tail = &scan[pos + 28..];
                let id: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
                if id.len() >= 6 && id != "813629808" {
                    ids.push(id);
                }
                scan = &scan[pos + 28..];
            }
            Some(ids)
        })
        .collect();

    let mut seen_ids = HashSet::new();
    let mut unique_ids = Vec::new();
    for list in per_page_ids {
        for id in list {
            if seen_ids.insert(id.clone()) {
                unique_ids.push(id);
            }
        }
    }

    let chunks: Vec<Vec<String>> = unique_ids.chunks(100).map(|c| c.to_vec()).collect();
    let fetched: Vec<Vec<OnlineWorkshopItem>> = chunks
        .into_par_iter()
        .filter_map(|chunk| {
            let mut params: Vec<(String, String)> = Vec::with_capacity(chunk.len() + 1);
            params.push(("itemcount".into(), chunk.len().to_string()));
            for (i, id) in chunk.iter().enumerate() {
                params.push((format!("publishedfileids[{}]", i), id.clone()));
            }
            let val: serde_json::Value = client
                .post("https://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/")
                .form(&params)
                .send()
                .ok()?
                .json()
                .ok()?;
            let arr = val
                .get("response")
                .and_then(|r| r.get("publishedfiledetails"))
                .and_then(|d| d.as_array())?;
            let mut out = Vec::new();
            for obj in arr {
                if obj.get("result").and_then(|v| v.as_u64()).unwrap_or(0) != 1 {
                    continue;
                }
                let id = obj.get("publishedfileid").and_then(|v| v.as_str()).unwrap_or("");
                let name = obj.get("title").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                if id.is_empty() || name.is_empty() {
                    continue;
                }
                let raw_desc = obj.get("description").and_then(|v| v.as_str()).unwrap_or("");
                let short_desc: String = raw_desc
                    .replace(['\r', '\n'], " ")
                    .chars()
                    .take(150)
                    .collect::<String>()
                    .trim()
                    .to_string();
                let preview = obj
                    .get("preview_url")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                let file_url = obj
                    .get("file_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let subs = obj.get("subscriptions").and_then(|v| v.as_u64()).unwrap_or(0);
                let likes = obj.get("favorited").and_then(|v| v.as_u64()).unwrap_or(0);
                let has_direct = file_url.starts_with("http");
                out.push(OnlineWorkshopItem {
                    name,
                    short_desc,
                    download_url: if has_direct {
                        file_url
                    } else {
                        format!("https://steamcommunity.com/sharedfiles/filedetails/?id={}", id)
                    },
                    thumb_url: preview,
                    downloads: subs,
                    likes,
                    rating: None,
                    author: None,
                    source: if has_direct {
                        "Steam Direct"
                    } else {
                        "Steam Workshop"
                    }
                    .into(),
                    direct_download: has_direct,
                });
            }
            Some(out)
        })
        .collect();

    fetched.into_iter().flatten().collect()
}

/// Public, game-scoped API used by both browsers. Release files are resolved on selection,
/// keeping catalog refreshes small and avoiding one request per card.
pub mod modify {
    use super::*;
    use reqwest::blocking::{Client, Response};
    use reqwest::Url;
    use std::time::Instant;

    const SITE: &str = "https://modifyapp.com";
    const PAGE_SIZE: usize = 60;
    const MAX_PAGES: usize = 20;
    const MAX_JSON: u64 = 2 * 1024 * 1024;
    static NEXT_REQUEST: Mutex<Option<Instant>> = Mutex::new(None);

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Listing {
        pub public_id: String,
        slug: String,
        pub name: String,
        pub summary: Option<String>,
        pub owner: Option<Owner>,
        banner_url: Option<String>,
        pub download_count: u64,
        pub rating_average: Option<f32>,
        pub updated_at: Option<String>,
        game: String,
        content_type: String,
        pub payload_kind: String,
    }

    #[derive(Debug, Deserialize)]
    pub struct Owner {
        pub name: String,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Page {
        items: Vec<Listing>,
        page: usize,
        page_size: usize,
        total: usize,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Detail {
        public_id: String,
        game: String,
        content_type: String,
        releases: Vec<Release>,
    }

    #[derive(Deserialize)]
    struct Release {
        files: Vec<Asset>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Asset {
        kind: String,
        pub file_name: String,
        pub size_bytes: Option<u64>,
        pub sha256: Option<String>,
        download_url: String,
    }

    impl Listing {
        pub fn page_url(&self, kind: &str) -> String {
            format!(
                "{SITE}/rocket-league/{kind}s/{}-{}",
                self.public_id, self.slug
            )
        }

        pub fn thumbnail(&self) -> Option<String> {
            let url = Url::parse(self.banner_url.as_deref()?).ok()?;
            (url.scheme() == "https" && url.host_str() == Some("cdn.modifyapp.com"))
                .then(|| url.to_string())
        }
    }

    fn valid_segment(value: &str) -> bool {
        !value.is_empty()
            && value.len() <= 150
            && value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    }

    fn public_id_from_page(url: &Url, kind: &str) -> Option<String> {
        if url.scheme() != "https" || url.host_str() != Some("modifyapp.com") {
            return None;
        }
        let mut path = url.path_segments()?;
        if path.next()? != "rocket-league" || path.next()? != format!("{kind}s") {
            return None;
        }
        let id = path.next()?.split('-').next()?;
        (path.next().is_none() && valid_segment(id)).then(|| id.to_string())
    }

    fn allowed_host(url: &Url) -> bool {
        url.scheme() == "https"
            && matches!(
                url.host_str(),
                Some("modifyapp.com" | "cdn.modifyapp.com" | "cdn.bakkesplugins.com")
            )
    }

    fn client() -> Result<&'static Client, String> {
        static CLIENT: OnceLock<Result<Client, String>> = OnceLock::new();
        CLIENT
            .get_or_init(|| {
                Client::builder()
                    .user_agent(WORKSHOP_USER_AGENT)
                    .timeout(Duration::from_secs(600))
                    .redirect(reqwest::redirect::Policy::custom(|attempt| {
                        if attempt.previous().len() < 5 && allowed_host(attempt.url()) {
                            attempt.follow()
                        } else {
                            attempt.error("Unexpected Modify download redirect")
                        }
                    }))
                    .build()
                    .map_err(|e| e.to_string())
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    // Public API requests are serialized and spaced slightly. A response can also set a
    // longer cooldown, shared by both browsers and explicit retries.
    fn request(url: &str, timeout: Duration) -> Result<Response, String> {
        let mut next = NEXT_REQUEST.lock().map_err(|e| e.to_string())?;
        if let Some(wait) = next.and_then(|at| at.checked_duration_since(Instant::now())) {
            if wait > Duration::from_millis(250) {
                return Err(format!(
                    "Modify asked us to wait {} seconds before retrying.",
                    wait.as_secs() + 1
                ));
            }
            std::thread::sleep(wait);
        }
        *next = Some(Instant::now() + Duration::from_millis(250));
        let response = client()?
            .get(url)
            .timeout(timeout)
            .send()
            .map_err(|e| format!("Modify is not reachable: {e}"))?;
        let status = response.status();
        if status.as_u16() == 429
            || (status.as_u16() == 503
                && response
                    .headers()
                    .contains_key(reqwest::header::RETRY_AFTER))
        {
            let wait = retry_delay(response.headers(), SystemTime::now());
            *next = Instant::now().checked_add(wait);
            return Err(format!(
                "Modify asked us to wait {} seconds before retrying.",
                wait.as_secs()
            ));
        }
        if !status.is_success() {
            return Err(format!("Modify answered HTTP {}.", status.as_u16()));
        }
        Ok(response)
    }

    fn http_date_secs(date: &str) -> Option<u64> {
        let fields: Vec<_> = date.split_ascii_whitespace().collect();
        let [_, day, month, year, time, "GMT"] = fields.as_slice() else {
            return None;
        };
        let year: u64 = year.parse().ok()?;
        let day: u64 = day.parse().ok()?;
        if !(1970..=9999).contains(&year) || !(1..=31).contains(&day) {
            return None;
        }
        let month = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ]
        .iter()
        .position(|m| m == month)?;
        let leap_days = |y: u64| y / 4 - y / 100 + y / 400;
        let feb = 28 + leap_days(year) - leap_days(year - 1);
        let days = (year - 1970) * 365 + leap_days(year - 1) - leap_days(1969)
            + [31, feb, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][..month]
                .iter()
                .sum::<u64>()
            + day
            - 1;
        let mut parts = time.split(':');
        let h: u64 = parts.next()?.parse().ok()?;
        let m: u64 = parts.next()?.parse().ok()?;
        let s: u64 = parts.next()?.parse().ok()?;
        (h < 24 && m < 60 && s < 60 && parts.next().is_none())
            .then(|| days * 86400 + h * 3600 + m * 60 + s)
    }

    fn retry_delay(headers: &reqwest::header::HeaderMap, now: SystemTime) -> Duration {
        let seconds = headers
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|h| h.to_str().ok());
        let delta = seconds.and_then(|s| {
            s.parse().ok().or_else(|| {
                let target = http_date_secs(s)?;
                let baseline = headers
                    .get(reqwest::header::DATE)
                    .and_then(|h| http_date_secs(h.to_str().ok()?))
                    .or_else(|| Some(now.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs()))?;
                Some(target.saturating_sub(baseline))
            })
        });
        Duration::from_secs(delta.unwrap_or(60).max(1))
    }

    fn json<T: serde::de::DeserializeOwned>(resp: Response) -> Result<T, String> {
        let mut body = Vec::new();
        resp.take(MAX_JSON + 1)
            .read_to_end(&mut body)
            .map_err(|e| e.to_string())?;
        if body.len() as u64 > MAX_JSON {
            return Err("Modify returned an oversized API response.".into());
        }
        serde_json::from_slice(&body)
            .map_err(|e| format!("Modify returned invalid catalog or release data: {e}"))
    }

    fn list_with(
        kind: &str,
        mut load: impl FnMut(usize) -> Result<Page, String>,
    ) -> Result<Vec<Listing>, String> {
        let mut items = Vec::new();
        let mut seen = HashSet::new();
        let mut pages = 1;
        for page_no in 1..=MAX_PAGES {
            let page = load(page_no)?;
            if page.page != page_no || page.page_size == 0 || page.items.is_empty() {
                return Err(format!(
                    "Modify returned an empty or unexpected {kind} catalog page ({page_no})."
                ));
            }
            if page_no == 1 {
                pages = page.total.div_ceil(page.page_size).min(MAX_PAGES);
                if pages == 0 {
                    return Err(format!("Modify returned an empty {kind} catalog."));
                }
            }
            if page
                .items
                .iter()
                .any(|entry| entry.game != "rocket-league" || entry.content_type != kind)
            {
                return Err(format!("Modify returned the wrong catalog for {kind}s."));
            }
            let previous = items.len();
            items.extend(page.items.into_iter().filter(|entry| {
                valid_segment(&entry.public_id)
                    && valid_segment(&entry.slug)
                    && !entry.name.trim().is_empty()
                    && seen.insert(entry.public_id.clone())
            }));
            if items.len() == previous {
                return Err(format!(
                    "Modify returned no new {kind}s on catalog page {page_no}."
                ));
            }
            if page_no >= pages {
                return Ok(items);
            }
        }
        Ok(items)
    }

    pub fn list(kind: &str) -> Result<Vec<Listing>, String> {
        list_with(kind, |page| {
            let url = format!("{SITE}/api/v2/games/rocket-league/mods?type={kind}&pageSize={PAGE_SIZE}&page={page}");
            json(request(&url, Duration::from_secs(20))?)
        })
    }

    fn legacy_redirect_id(response: Response, kind: &str) -> Option<String> {
        if !response.status().is_redirection() {
            return None;
        }
        let to = response
            .headers()
            .get(reqwest::header::LOCATION)?
            .to_str()
            .ok()?;
        public_id_from_page(&Url::parse(to).ok()?, kind)
    }

    pub fn resolve_legacy_id(kind: &str, id: u32) -> Result<String, String> {
        let route = if kind == "map" { "maps" } else { "plugin" };
        let client = Client::builder()
            .user_agent(WORKSHOP_USER_AGENT)
            .timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| e.to_string())?;
        let resp = client
            .get(format!("https://bakkesplugins.com/{route}/{id}"))
            .send()
            .map_err(|e| format!("Could not find the migrated {kind}: {e}"))?;
        legacy_redirect_id(resp, kind)
            .ok_or_else(|| format!("This old {kind} link did not resolve on Modify. Refresh the catalog and try again."))
    }

    pub fn map_id(url: &Url) -> Result<Option<String>, String> {
        match url.host_str() {
            Some("modifyapp.com") => public_id_from_page(url, "map").map(Some).ok_or_else(|| {
                "Invalid Modify map link. Refresh the catalog and try again.".into()
            }),
            Some("bakkesplugins.com") if url.path().starts_with("/maps/") => {
                let legacy = url
                    .path()
                    .trim_start_matches("/maps/")
                    .trim_end_matches('/')
                    .parse()
                    .map_err(|_| {
                        "Invalid old Workshop map link. Refresh the catalog and try again."
                    })?;
                resolve_legacy_id("map", legacy).map(Some)
            }
            _ => Ok(None),
        }
    }

    fn select_asset(detail: Detail, kind: &str, id: &str) -> Result<Asset, String> {
        if detail.public_id != id || detail.game != "rocket-league" || detail.content_type != kind {
            return Err("Modify returned release data for a different mod.".into());
        }
        let release = detail
            .releases
            .into_iter()
            .next()
            .ok_or("Modify has no published release for this item.")?;
        release
            .files
            .into_iter()
            .find(|f| f.kind == "binary")
            .ok_or_else(|| {
                "Modify has no direct file for the latest release. Open the item on Modify.".into()
            })
    }

    pub fn asset(kind: &str, id: &str) -> Result<Asset, String> {
        if !valid_segment(id) {
            return Err("Invalid Modify mod ID.".into());
        }
        let url = format!("{SITE}/api/v2/mods/{id}");
        select_asset(json(request(&url, Duration::from_secs(20))?)?, kind, id)
    }

    fn download_link(asset: &Asset) -> Result<Url, String> {
        let url = Url::parse(SITE)
            .unwrap()
            .join(&asset.download_url)
            .map_err(|e| e.to_string())?;
        let file_id = url
            .path()
            .strip_prefix("/api/v2/files/")
            .and_then(|s| s.strip_suffix("/download"));
        if !allowed_host(&url)
            || url.host_str() != Some("modifyapp.com")
            || !file_id.is_some_and(valid_segment)
        {
            return Err("Modify returned an unexpected file download link.".into());
        }
        Ok(url)
    }

    pub fn download(asset: &Asset) -> Result<Response, String> {
        request(download_link(asset)?.as_str(), Duration::from_secs(600))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        const MAPS: &str = include_str!("../../underglow-core/src/fixtures/modify-maps.json");
        const PLUGINS: &str = include_str!("../../underglow-core/src/fixtures/modify-plugins.json");

        #[test]
        fn catalogs_are_game_scoped_and_follow_pagination() {
            for (kind, fixture, expected) in
                [("map", MAPS, "gff6fn2e"), ("plugin", PLUGINS, "d9q7u7cy")]
            {
                let mut requests = Vec::new();
                let items = list_with(kind, |p| {
                    requests.push(p);
                    let mut page: Page = serde_json::from_str(fixture).unwrap();
                    page.items = vec![page.items.swap_remove(p - 1)];
                    page.page = p;
                    page.page_size = 1;
                    page.total = 2;
                    Ok(page)
                })
                .unwrap();
                assert_eq!(requests, [1, 2]);
                assert_eq!(items[0].public_id, expected);
                assert!(items[0].thumbnail().is_some() || kind == "plugin");
                assert_eq!(
                    public_id_from_page(&Url::parse(&items[0].page_url(kind)).unwrap(), kind),
                    Some(expected.into()),
                );
            }
        }

        #[test]
        fn catalog_rejects_empty_redirect_html_wrong_type_and_failed_later_page() {
            assert!(list_with("map", |_| serde_json::from_str(
                r#"{"items":[],"page":1,"pageSize":60,"total":0}"#
            )
            .map_err(|e| e.to_string()))
            .is_err());
            assert!(serde_json::from_str::<Page>("<html>redirected homepage</html>").is_err());
            assert!(list_with("map", |_| Ok(serde_json::from_str(PLUGINS).unwrap())).is_err());
            assert!(list_with("map", |p| {
                if p == 2 {
                    return Err("HTTP 503".into());
                }
                let mut page: Page = serde_json::from_str(MAPS).unwrap();
                page.total = page.page_size * 2;
                Ok(page)
            })
            .unwrap_err()
            .contains("503"));
        }

        #[test]
        fn validates_legacy_redirect_target_and_release_file_links() {
            for bad in [
                "https://modifyapp.com/?from=bakkesplugins",
                "https://modifyapp.com/rocket-league/plugins/gff6fn2e-example",
                "https://modifyapp.com.example.org/rocket-league/maps/gff6fn2e-example",
            ] {
                assert!(public_id_from_page(&Url::parse(bad).unwrap(), "map").is_none());
            }
            let redirected = Url::parse("https://modifyapp.com/rocket-league/maps/gff6fn2e-air-dribble-warm-up?from=bakkesplugins").unwrap();
            assert_eq!(
                public_id_from_page(&redirected, "map").as_deref(),
                Some("gff6fn2e")
            );
            let detail = include_str!("../../underglow-core/src/fixtures/modify-map-release.json");
            let mut file =
                select_asset(serde_json::from_str(detail).unwrap(), "map", "gff6fn2e").unwrap();
            assert_eq!(file.size_bytes, Some(5211956));
            assert_eq!(
                download_link(&file).unwrap().as_str(),
                "https://modifyapp.com/api/v2/files/ip3yq5fpdagw/download"
            );
            file.download_url = "//example.org/api/v2/files/ip3yq5fpdagw/download".into();
            assert!(download_link(&file).is_err());
            assert!(
                select_asset(serde_json::from_str(detail).unwrap(), "plugin", "gff6fn2e").is_err()
            );
        }

        #[test]
        fn current_plugin_release_uses_binary_file_and_empty_release_fails() {
            let detail =
                include_str!("../../underglow-core/src/fixtures/modify-plugin-release.json");
            let mut payload: Detail = serde_json::from_str(detail).unwrap();
            assert_eq!(payload.public_id, "d9q7u7cy");
            let asset =
                select_asset(serde_json::from_str(detail).unwrap(), "plugin", "d9q7u7cy").unwrap();
            assert_eq!(asset.file_name, "MapLoader.zip");
            assert_eq!(
                download_link(&asset).unwrap().path(),
                "/api/v2/files/gwfeyak45tks/download"
            );
            payload.releases.clear();
            assert!(select_asset(payload, "plugin", "d9q7u7cy").is_err());
        }

        fn http_fixture<T>(response: &str, send: impl FnOnce(&str) -> T) -> T {
            use std::net::TcpListener;
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/fixture", listener.local_addr().unwrap());
            std::thread::scope(|s| {
                s.spawn(move || {
                    let (mut socket, _) = listener.accept().unwrap();
                    let mut request = [0; 1024];
                    socket.read(&mut request).unwrap();
                    socket.write_all(response.as_bytes()).unwrap();
                });
                send(&url)
            })
        }

        #[test]
        fn follows_only_canonical_item_redirects_for_numeric_cache_rows() {
            let client = Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap();
            let redirected = |location| {
                let wire = format!("HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                http_fixture(&wire, |url| client.get(url).send().unwrap())
            };
            assert_eq!(legacy_redirect_id(redirected("https://modifyapp.com/rocket-league/plugins/d9q7u7cy-map-loader?from=bakkesplugins"), "plugin"), Some("d9q7u7cy".into()));
            assert!(legacy_redirect_id(
                redirected("https://modifyapp.com/rocket-league/maps/gff6fn2e-air-dribble-warm-up"),
                "plugin"
            )
            .is_none());
        }

        #[test]
        fn failed_file_endpoint_and_truncated_body_surface_download_errors() {
            let missing =
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let err =
                http_fixture(missing, |url| request(url, Duration::from_secs(3))).unwrap_err();
            assert!(err.contains("404"));
            let truncated = "HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\n123";
            let response =
                http_fixture(truncated, |url| request(url, Duration::from_secs(3))).unwrap();
            assert!(copy_workshop_download(response, Vec::new(), Some(8), 1024, |_| {}).is_err());
        }

        #[test]
        fn honors_both_retry_after_formats() {
            let mut headers = reqwest::header::HeaderMap::new();
            headers.insert(reqwest::header::RETRY_AFTER, "120".parse().unwrap());
            assert_eq!(retry_delay(&headers, SystemTime::UNIX_EPOCH).as_secs(), 120);
            headers.insert(
                reqwest::header::DATE,
                "Sat, 19 Dec 2026 15:10:00 GMT".parse().unwrap(),
            );
            headers.insert(
                reqwest::header::RETRY_AFTER,
                "Sat, 19 Dec 2026 15:11:30 GMT".parse().unwrap(),
            );
            assert_eq!(retry_delay(&headers, SystemTime::UNIX_EPOCH).as_secs(), 90);
        }
    }
}

const MAP_CATALOG_TTL: u64 = 24 * 3600;
const MAP_CACHE_FILE: &str = "_online_catalog_cache_v3.json";
const LEGACY_MAP_CACHE_FILE: &str = "_online_catalog_cache_v2.json";
static MAP_CATALOG_REFRESH: Mutex<()> = Mutex::new(());

#[derive(Default, Deserialize, Serialize)]
struct MapSourceCache {
    fetched: u64,
    items: Vec<OnlineWorkshopItem>,
}

impl MapSourceCache {
    fn fresh(&self, now: u64) -> bool {
        !self.items.is_empty()
            && now.saturating_sub(self.fetched) < MAP_CATALOG_TTL
            && self.fetched != 0
    }

    fn refresh(
        &mut self,
        label: &str,
        force: bool,
        now: u64,
        fetch: impl FnOnce() -> Result<Vec<OnlineWorkshopItem>, String>,
    ) -> Option<String> {
        if !force && self.fresh(now) {
            return None;
        }
        match fetch() {
            Ok(items) if !items.is_empty() => {
                self.fetched = now;
                self.items = items;
                None
            }
            Ok(_) => Some(format!("{label} returned no maps.")),
            Err(e) => Some(format!("{label}: {e}")),
        }
    }
}

#[derive(Default, Deserialize, Serialize)]
struct MapCatalogCache {
    modify: MapSourceCache,
    lethamyr: MapSourceCache,
    steam: MapSourceCache,
}

#[derive(Serialize)]
pub struct WorkshopCatalog {
    pub items: Vec<OnlineWorkshopItem>,
    pub stale: bool,
    pub warning: Option<String>,
}

fn read_map_cache(root: &Path) -> MapCatalogCache {
    if let Some(cache) = fs::read(root.join(MAP_CACHE_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
    {
        return cache;
    }
    let old: Vec<OnlineWorkshopItem> = fs::read(root.join(LEGACY_MAP_CACHE_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let mut cache = MapCatalogCache::default();
    for item in old {
        match item.source.as_str() {
            "Lethamyr" => cache.lethamyr.items.push(item),
            "Steam Workshop" | "Steam Direct" => cache.steam.items.push(item),
            _ => cache.modify.items.push(item),
        }
    }
    cache
}

impl MapCatalogCache {
    fn catalog(self, now: u64, warning: Option<String>) -> WorkshopCatalog {
        let stale = !self.modify.fresh(now) || !self.lethamyr.fresh(now) || !self.steam.fresh(now);
        // Keep the existing source preference. A map with a direct mirror wins over Steam.
        let mut seen = HashSet::new();
        let items = self
            .lethamyr
            .items
            .into_iter()
            .chain(self.modify.items)
            .chain(self.steam.items)
            .filter(|item| {
                let key: String = item
                    .name
                    .chars()
                    .filter(char::is_ascii_alphanumeric)
                    .map(|c| c.to_ascii_lowercase())
                    .collect();
                !key.is_empty() && seen.insert(key)
            })
            .collect();
        WorkshopCatalog {
            items,
            stale,
            warning,
        }
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn cached_online_workshop_maps() -> WorkshopCatalog {
    read_map_cache(&get_workshop_library_dir()).catalog(now_secs(), None)
}

fn modify_map(entry: modify::Listing) -> OnlineWorkshopItem {
    let download_url = entry.page_url("map");
    let thumb_url = entry.thumbnail();
    let mut item = OnlineWorkshopItem {
        name: entry.name,
        short_desc: entry.summary.unwrap_or_default(),
        download_url,
        thumb_url,
        downloads: entry.download_count,
        likes: 0,
        rating: entry.rating_average,
        author: entry.owner.map(|owner| owner.name),
        source: "Modify".into(),
        direct_download: entry.payload_kind == "file",
    };
    if is_workshop_textures_item(&item) {
        item.direct_download = false;
    }
    item
}

pub fn fetch_all_online_workshop_maps(force_refresh: bool) -> Result<WorkshopCatalog, String> {
    let _refresh = MAP_CATALOG_REFRESH.lock().map_err(|e| e.to_string())?;
    let root = get_workshop_library_dir();
    let now = now_secs();
    let mut cache = read_map_cache(&root);
    let errors = [
        cache.modify.refresh("Modify", force_refresh, now, || {
            Ok(modify::list("map")?.into_iter().map(modify_map).collect())
        }),
        cache.lethamyr.refresh("Lethamyr", force_refresh, now, || {
            let first = fetch_lethamyr_catalog_page(1)?;
            let mut items = first.items;
            let extra: Result<Vec<_>, _> = (2..=first.last_page.min(50))
                .into_par_iter()
                .map(|p| fetch_lethamyr_catalog_page(p).map(|p| p.items))
                .collect();
            items.extend(extra?.into_iter().flatten());
            Ok(items)
        }),
        cache
            .steam
            .refresh("Steam Workshop", force_refresh, now, || {
                let client = shared_http_client().ok_or("Failed to initialize HTTP client")?;
                Ok(fetch_steam_workshop_catalog_items(client, 25))
            }),
    ];
    if let Ok(stage) = WorkshopStage::new(&root) {
        let staged = stage.path().join(MAP_CACHE_FILE);
        if serde_json::to_vec(&cache).is_ok_and(|data| fs::write(&staged, data).is_ok()) {
            let _ = fs::rename(staged, root.join(MAP_CACHE_FILE));
        }
    }
    let warning = errors.into_iter().flatten().collect::<Vec<_>>().join(" ");
    let result = cache.catalog(now, (!warning.is_empty()).then_some(warning));
    if result.items.is_empty() {
        return Err(result
            .warning
            .unwrap_or_else(|| "Unable to reach online workshop map catalogs.".into()));
    }
    Ok(result)
}

pub fn thumb_cache_filename(url: &str) -> String {
    let mut safe = sanitize_slug(url);
    safe.truncate(44);
    let h = url
        .bytes()
        .fold(5381u64, |acc, b| acc.wrapping_mul(33).wrapping_add(b as u64));
    format!("{}_{:08x}.png", safe, h as u32)
}

const MAX_THUMB_BYTES: u64 = 8 * 1024 * 1024;

pub fn fetch_or_cache_thumb(url: &str) -> Option<RgbaImage> {
    let cache_p = get_workshop_thumb_cache_dir().join(thumb_cache_filename(url));
    if cache_p.is_file() {
        if let Ok(im) = image::open(&cache_p) {
            return Some(im.to_rgba8());
        }
    }
    let client = shared_http_client()?;
    let response = client.get(url).send().ok()?.error_for_status().ok()?;
    let mut bytes = Vec::new();
    response
        .take(MAX_THUMB_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_THUMB_BYTES {
        return None;
    }
    let im = image::load_from_memory(&bytes)
        .ok()?
        .thumbnail(220, 124)
        .to_rgba8();
    let _ = im.save(&cache_p);
    Some(im)
}

fn normalize_workshop_url(url: &str) -> String {
    // Convert https://drive.google.com/file/d/<ID>/view... to direct uc download URL
    if let Some(pos) = url.find("drive.google.com/file/d/") {
        let rest = &url[pos + "drive.google.com/file/d/".len()..];
        let id = rest.split(['/', '?', '#']).next().unwrap_or("");
        if !id.is_empty() {
            return format!("https://drive.google.com/uc?export=download&id={}", id);
        }
    }
    url.to_string()
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let pat = format!("{}={}", attr, quote);
        if let Some(p) = tag.find(&pat) {
            let s = &tag[p + pat.len()..];
            if let Some(end) = s.find(quote) {
                return Some(s[..end].replace("&amp;", "&"));
            }
        }
    }
    None
}

fn url_encode_param(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Parses Google Drive's large-file virus-scan confirmation `<form id="download-form" action="...">`
/// HTML page into a direct binary download URL (`https://drive.usercontent.google.com/download?...`).
pub fn extract_gdrive_confirm_url(html: &str) -> Option<String> {
    let form_pos = html
        .find("id=\"download-form\"")
        .or_else(|| html.find("drive.usercontent.google.com/download"))?;
    let search_start = html[..form_pos].rfind("<form").unwrap_or(form_pos.saturating_sub(120));
    let form_tail = &html[search_start..];
    let form_open_end = form_tail.find('>')?;
    let action = extract_attr(&form_tail[..form_open_end], "action")?;
    let form_close = form_tail.find("</form>").unwrap_or(form_tail.len());
    let body = &form_tail[form_open_end + 1..form_close];

    let mut params = Vec::new();
    let mut cur = body;
    while let Some(i_pos) = cur.find("<input") {
        let after = &cur[i_pos..];
        let Some(end) = after.find('>') else { break };
        let tag = &after[..end + 1];
        if !tag.contains("type=\"submit\"") {
            if let Some(nm) = extract_attr(tag, "name") {
                let vl = extract_attr(tag, "value").unwrap_or_default();
                params.push(format!("{}={}", url_encode_param(&nm), url_encode_param(&vl)));
            }
        }
        cur = &after[end + 1..];
    }
    if params.is_empty() {
        return None;
    }
    let sep = if action.contains('?') { '&' } else { '?' };
    Some(format!("{}{}{}", action, sep, params.join("&")))
}

/// Downloads a map ZIP/UDK/UPK from `download_url` into a temporary file (automatically following
/// Google Drive / BakkesPlugins confirmation forms), reporting streaming byte progress, and imports it.
/// Writes a complete response into a private staging file, checking both the declared and actual size.
pub fn copy_workshop_download(
    mut source: impl Read,
    mut output: impl Write,
    expected: Option<u64>,
    limit: u64,
    mut progress: impl FnMut(u64),
) -> Result<u64, String> {
    if expected.is_some_and(|len| len > limit) {
        return Err("The download exceeds the size limit.".into());
    }
    let mut buffer = [0; 65536];
    let mut bytes = 0;
    loop {
        let n = source
            .read(&mut buffer)
            .map_err(|e| format!("Download read error: {e}"))?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if bytes > limit {
            return Err("The download exceeds the size limit.".into());
        }
        if expected.is_some_and(|len| bytes > len) {
            return Err("The download is larger than advertised.".into());
        }
        output
            .write_all(&buffer[..n])
            .map_err(|e| format!("Could not stage download: {e}"))?;
        progress(bytes);
    }
    if bytes == 0 || expected.is_some_and(|len| bytes != len) {
        return Err("The download is empty or incomplete.".into());
    }
    Ok(bytes)
}

fn download_from_workshop_mirror(
    item: &OnlineWorkshopItem,
    mut on_progress: impl FnMut(u64, Option<u64>, &str),
) -> Result<
    (
        io::Chain<io::Cursor<Vec<u8>>, reqwest::blocking::Response>,
        Option<u64>,
    ),
    String,
> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(600))
        .user_agent(WORKSHOP_USER_AGENT)
        .build()
        .map_err(|e| e.to_string())?;

    let mut target_url = normalize_workshop_url(&item.download_url);
    let mut resp = client
        .get(&target_url)
        .send()
        .map_err(|e| format!("Download failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Download HTTP error: {e}"))?;

    let mut total_bytes = resp.content_length();
    let mut ctype = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();

    // Read small initial prefix or HTML page to detect Google Drive virus-scan interstitial
    let mut head_buf = vec![0u8; 64];
    let mut head_len = 0usize;
    while head_len < 64 {
        match resp.read(&mut head_buf[head_len..]) {
            Ok(0) => break,
            Ok(n) => head_len += n,
            Err(e) => return Err(format!("Download read error: {e}")),
        }
    }
    head_buf.truncate(head_len);

    // Follow up to two HTML intermediate hops for existing Workshop mirrors.
    for hop in 0..3 {
        let looks_html = ctype.contains("text/html")
            || head_buf.starts_with(b"<!DOCTYPE")
            || head_buf.starts_with(b"<html")
            || head_buf.starts_with(b"<HTML");
        if !looks_html {
            break;
        }
        if hop == 2 {
            return Err(format!(
                "Mirror still requires interactive browser download for '{}'. Click 'Browser' then Import.",
                item.name
            ));
        }
        on_progress(0, None, "Resolving download mirror...");
        let mut html_bytes = head_buf.clone();
        resp.take(512 * 1024)
            .read_to_end(&mut html_bytes)
            .map_err(|e| e.to_string())?;
        let html_str = String::from_utf8_lossy(&html_bytes);
        let next_url = extract_bakkesplugins_download_url(&html_str)
            .or_else(|| extract_gdrive_confirm_url(&html_str));
        let Some(confirm_url) = next_url else {
            return Err(format!(
                "Host returned HTML page without a direct download link for '{}'. Click 'Browser' to download and import manually.",
                item.name
            ));
        };
        target_url = normalize_workshop_url(&confirm_url);
        resp = client
            .get(&target_url)
            .send()
            .map_err(|e| format!("Confirmed download failed: {e}"))?
            .error_for_status()
            .map_err(|e| format!("Confirmed download HTTP error: {e}"))?;
        total_bytes = resp.content_length();
        ctype = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_lowercase();
        head_buf = vec![0u8; 64];
        head_len = 0;
        while head_len < 64 {
            match resp.read(&mut head_buf[head_len..]) {
                Ok(0) => break,
                Ok(n) => head_len += n,
                Err(e) => return Err(format!("Download read error: {e}")),
            }
        }
        head_buf.truncate(head_len);
    }

    Ok((io::Cursor::new(head_buf).chain(resp), total_bytes))
}

pub fn download_online_workshop_map_with_progress<F>(
    item: &OnlineWorkshopItem,
    mut on_progress: F,
) -> Result<WorkshopMapEntry, String>
where
    F: FnMut(u64, Option<u64>, &str),
{
    if !item.direct_download || item.download_url.contains("steamcommunity.com/sharedfiles") {
        return Err(format!(
            "Open the download page for '{}' and import the map file.",
            item.name
        ));
    }
    on_progress(0, None, "Connecting...");
    let url = reqwest::Url::parse(&item.download_url).map_err(|e| e.to_string())?;
    let id = modify::map_id(&url)?;
    let root = get_workshop_library_dir();
    let stage = WorkshopStage::new(&root)?;
    let temp_path = stage.path().join("download");
    let mut file = File::create(&temp_path).map_err(|e| e.to_string())?;
    let (downloaded, total_bytes) = if let Some(id) = id {
        let asset = modify::asset("map", &id)?;
        if asset.size_bytes.is_some_and(|size| size > MAX_MAP_DOWNLOAD) {
            return Err("The map download exceeds the size limit.".into());
        }
        let response = modify::download(&asset)?;
        let total = asset.size_bytes.or_else(|| response.content_length());
        let n = copy_workshop_download(response, &mut file, total, MAX_MAP_DOWNLOAD, |done| {
            on_progress(done, total, "Downloading...");
        })?;
        (n, total)
    } else {
        let (response, total) = download_from_workshop_mirror(item, &mut on_progress)?;
        let n = copy_workshop_download(response, &mut file, total, MAX_MAP_DOWNLOAD, |done| {
            on_progress(done, total, "Downloading...");
        })?;
        (n, total)
    };
    drop(file);

    let mut header = [0u8; 8];
    File::open(&temp_path)
        .and_then(|mut f| f.read_exact(&mut header))
        .map_err(|e| e.to_string())?;
    let ext = if header.starts_with(b"PK\x03\x04") {
        "zip"
    } else if read_u32_le(&header, 0) == PACKAGE_FILE_TAG {
        "udk"
    } else if header.starts_with(b"Rar!")
        || header.starts_with(&[0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c])
    {
        return Err(format!("'{}' uses a .RAR or .7Z archive. Open its download page, extract the map and import it.", item.name));
    } else {
        return Err("Downloaded file is not a valid .ZIP, .UDK, or .UPK map package.".into());
    };

    let archive_path = stage.path().join(format!("map.{ext}"));
    fs::rename(&temp_path, &archive_path).map_err(|e| e.to_string())?;
    on_progress(downloaded, total_bytes, "Extracting and importing map...");
    import_workshop_in(
        &root,
        &archive_path,
        Some(&item.name),
        Some(&item.download_url),
        Some(item),
    )
}

/// Downloads a map ZIP/UDK/UPK from `download_url` into a temporary file and imports it.
pub fn download_online_workshop_map(item: &OnlineWorkshopItem) -> Result<WorkshopMapEntry, String> {
    download_online_workshop_map_with_progress(item, |_, _, _| {})
}

/// Returns true if an online catalog entry represents the shared Workshop Textures pack rather than a single map.
pub fn is_workshop_textures_item(item: &OnlineWorkshopItem) -> bool {
    let low_nm = item.name.trim().to_lowercase();
    let low_url = item.download_url.to_lowercase();
    low_nm == "workshop textures"
        || low_nm.contains("workshop textures")
        || low_url.ends_with("/maps/96")
}

/// Returns how many `.upk` / `.tfc` files are currently cached inside `Downloads\RL Swapper\Workshop Textures\`.
pub fn count_cached_workshop_textures() -> usize {
    let tex_dir = get_workshop_textures_dir();
    let Ok(entries) = fs::read_dir(&tex_dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            let p = e.path();
            p.is_file()
                && matches!(
                    p.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase().as_str(),
                    "upk" | "tfc"
                )
        })
        .count()
}

/// Directly downloads the official ~44.5 MB `Workshop Textures` pack from its original CDN,
/// caches all `.upk` and `.tfc` files inside `Downloads\RL Swapper\Workshop Textures\`, and installs missing ones
/// into `cooked_dir`. Returns `(copied_to_cooked, skipped_existing, total_cached)`.
pub fn download_and_install_workshop_textures_with_progress<F>(
    cooked_dir: &Path,
    force_redownload: bool,
    mut on_progress: F,
) -> Result<(usize, usize, usize), String>
where
    F: FnMut(u64, Option<u64>, &str),
{
    let tex_dir = get_workshop_textures_dir();
    let existing_cached = count_cached_workshop_textures();
    if !force_redownload && existing_cached >= 5 {
        on_progress(1, Some(1), "Installing cached Workshop Textures...");
        let (copied, skipped) = install_workshop_textures_folder(&tex_dir, cooked_dir)?;
        return Ok((copied, skipped, existing_cached));
    }

    on_progress(0, None, "Resolving Workshop Textures mirror...");
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(600))
        .user_agent(WORKSHOP_USER_AGENT)
        .build()
        .map_err(|e| e.to_string())?;

    let direct_url = WORKSHOP_TEXTURES_CDN_FALLBACK_URL;

    let mut resp = client
        .get(direct_url)
        .send()
        .map_err(|e| format!("Workshop Textures download failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Workshop Textures HTTP error: {e}"))?;

    let total_bytes = resp
        .headers()
        .get(reqwest::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .or_else(|| resp.content_length())
        .filter(|&n| n > 0);

    let tmp_zip = tex_dir.join("_workshop_textures_dl.zip");
    let mut downloaded = 0u64;
    on_progress(0, total_bytes, "Downloading Workshop Textures...");
    {
        let mut out_f = File::create(&tmp_zip).map_err(|e| e.to_string())?;
        let mut buf = [0u8; 65536];
        loop {
            match resp.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    io::Write::write_all(&mut out_f, &buf[..n])
                        .map_err(|e| format!("Failed writing textures archive: {e}"))?;
                    downloaded += n as u64;
                    on_progress(downloaded, total_bytes, "Downloading Workshop Textures...");
                }
                Err(e) => {
                    let _ = fs::remove_file(&tmp_zip);
                    return Err(format!("Workshop Textures stream error: {e}"));
                }
            }
        }
    }

    on_progress(downloaded, total_bytes, "Extracting Workshop Textures...");
    let extracted_res: Result<usize, String> = (|| {
        let f = File::open(&tmp_zip).map_err(|e| e.to_string())?;
        let mut archive = ZipArchive::new(f).map_err(|e| format!("Invalid textures ZIP: {e}"))?;
        let mut extracted = 0usize;
        for i in 0..archive.len() {
            let mut zf = archive.by_index(i).map_err(|e| e.to_string())?;
            if !zf.is_file() {
                continue;
            }
            let zname = zf.name().map_err(|e| e.to_string())?.to_string();
            let base_nm = Path::new(&zname)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            if base_nm.is_empty() || base_nm.starts_with('.') {
                continue;
            }
            let ext = Path::new(&base_nm)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext == "upk" || ext == "tfc" {
                let dst = tex_dir.join(&base_nm);
                let mut out = File::create(&dst).map_err(|e| e.to_string())?;
                io::copy(&mut zf, &mut out).map_err(|e| e.to_string())?;
                extracted += 1;
            }
        }
        Ok(extracted)
    })();
    let _ = fs::remove_file(&tmp_zip);
    let extracted_count = extracted_res?;
    if extracted_count == 0 {
        return Err("No .UPK or .TFC texture packages found in downloaded archive.".into());
    }

    on_progress(downloaded, total_bytes, "Installing into CookedPCConsole...");
    let (copied, skipped) = install_workshop_textures_folder(&tex_dir, cooked_dir)?;
    Ok((copied, skipped, count_cached_workshop_textures()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumb_cache_filename_avoids_steam_cdn_prefix_collisions() {
        let a = thumb_cache_filename("https://steamuserimages-a.akamaihd.net/ugc/1111111111111111111/AAAA/");
        let b = thumb_cache_filename("https://steamuserimages-a.akamaihd.net/ugc/1111111111111111111/BBBB/");
        assert_ne!(a, b, "Steam UGC URLs sharing >44 prefix chars must hash differently");
    }

    #[test]
    fn bakkesplugins_download_url_supports_query_and_gdrive() {
        let html_q = r#"<a href="https://cdn.bakkesplugins.com/uploads/maps/Rings.zip?v=2">DL</a>"#;
        assert_eq!(
            extract_bakkesplugins_download_url(html_q).as_deref(),
            Some("https://cdn.bakkesplugins.com/uploads/maps/Rings.zip?v=2")
        );
        let html_gd = r#"<a href="https://drive.google.com/file/d/1AbCdEfG/view?usp=sharing">Drive</a>"#;
        assert_eq!(
            extract_bakkesplugins_download_url(html_gd).as_deref(),
            Some("https://drive.google.com/file/d/1AbCdEfG/view?usp=sharing")
        );
    }

    #[test]
    fn delete_library_map_rejects_traversal() {
        let bad = WorkshopMapEntry {
            id: "../outside".into(),
            name: "Bad".into(),
            description: String::new(),
            map_file_rel: "x.udk".into(),
            thumb_file_rel: None,
            extra_files_rel: vec![],
            source_url: None,
        };
        assert!(delete_library_map(&bad).is_err());
    }

    #[test]
    fn detects_workshop_textures_utility_entry() {
        let item = OnlineWorkshopItem {
            name: "Workshop Textures".into(),
            short_desc: "Missing textures fix".into(),
            download_url: "https://bakkesplugins.com/maps/96".into(),
            thumb_url: None,
            downloads: 0,
            likes: 0,
            rating: None,
            author: None,
            source: "BakkesPlugins".into(),
            direct_download: true,
        };
        assert!(is_workshop_textures_item(&item));
    }

    #[test]
    fn legacy_map_cache_survives_failed_or_empty_source_refreshes() {
        let root = WorkshopStage::new(&std::env::temp_dir()).unwrap();
        let data = r#"[
            {"name":"Warm Up","short_desc":"","download_url":"https://bakkesplugins.com/maps/8",
             "thumb_url":null,"downloads":0,"likes":0,"source":"BakkesPlugins"},
            {"name":"Leth Map","short_desc":"","download_url":"https://lethamyr.com/example",
             "thumb_url":null,"downloads":0,"likes":0,"source":"Lethamyr"},
            {"name":"Steam Map","short_desc":"","download_url":"https://example.com/example.upk",
             "thumb_url":null,"downloads":0,"likes":0,"source":"Steam Direct"}
        ]"#;
        fs::write(root.path().join(LEGACY_MAP_CACHE_FILE), data).unwrap();
        let now = now_secs();
        let mut cache = read_map_cache(root.path());
        assert!(!cache.modify.fresh(now));
        let warning = cache
            .modify
            .refresh("Modify", false, now, || Err("HTTP 429".into()));
        let catalog = cache.catalog(now, warning);
        assert!(catalog.stale);
        assert_eq!(catalog.items.len(), 3);
        assert!(catalog.warning.unwrap().contains("429"));

        let mut cache = read_map_cache(root.path());
        assert!(cache
            .modify
            .refresh("Modify", true, now, || Ok(Vec::new()))
            .is_some());
        assert_eq!(
            cache.modify.items[0].download_url,
            "https://bakkesplugins.com/maps/8"
        );
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../underglow-core/src/fixtures/modify-maps.json"
        ))
        .unwrap();
        let entry = serde_json::from_value(fixture["items"][0].clone()).unwrap();
        assert!(cache
            .modify
            .refresh("Modify", true, now, || Ok(vec![modify_map(entry)]))
            .is_none());
        assert!(cache.modify.fresh(now));
        let map = &cache.modify.items[0];
        assert_eq!(map.name, "Air Dribble Warm Up");
        assert_eq!(map.source, "Modify");
        assert_eq!(
            map.download_url,
            "https://modifyapp.com/rocket-league/maps/gff6fn2e-air-dribble-warm-up"
        );
        assert!(map.author.is_some() && map.thumb_url.is_some() && map.direct_download);
        assert_eq!(cache.catalog(now, None).items.len(), 3);
    }

    #[test]
    fn complete_download_required_before_publishing() {
        for (body, expected, limit) in [
            (&b""[..], None, 4),
            (&b"short"[..], Some(6), 10),
            (&b"longer"[..], Some(5), 10),
            (&b"oversized"[..], None, 4),
            (&b"abcd"[..], Some(500), 4),
        ] {
            assert!(copy_workshop_download(body, Vec::new(), expected, limit, |_| {}).is_err());
        }
        let mut bytes = Vec::new();
        let mut progress = Vec::new();
        assert_eq!(
            copy_workshop_download(&b"abcd"[..], &mut bytes, Some(4), 4, |n| progress.push(n))
                .unwrap(),
            4
        );
        assert_eq!(bytes, b"abcd");
        assert_eq!(progress, [4]);
        struct BrokenStream;
        impl Read for BrokenStream {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("connection reset"))
            }
        }
        assert!(copy_workshop_download(BrokenStream, Vec::new(), None, 8, |_| {}).is_err());
    }

    #[test]
    fn broken_map_zip_cannot_replace_an_imported_map() {
        let stage = WorkshopStage::new(&std::env::temp_dir()).unwrap();
        let root = stage.path().join("library");
        let local = stage.path().join("Example.udk");
        let mut good = [0; 128];
        good[..4].copy_from_slice(&PACKAGE_FILE_TAG.to_le_bytes());
        fs::write(&local, good).unwrap();
        let installed = import_workshop_in(&root, &local, Some("Example"), None, None).unwrap();
        let existing_path = root.join(&installed.id).join(&installed.map_file_rel);
        let zip_path = stage.path().join("invalid.zip");
        let mut zip = zip::ZipWriter::new(File::create(&zip_path).unwrap());
        zip.start_file("other.udk", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"not a map").unwrap();
        zip.finish().unwrap();
        let old_json = fs::read(root.join(&installed.id).join("workshop.json")).unwrap();
        let item = OnlineWorkshopItem {
            name: "Example".into(),
            short_desc: String::new(),
            download_url: "https://modifyapp.com/rocket-league/maps/gff6fn2e-example".into(),
            thumb_url: None,
            downloads: 0,
            likes: 0,
            rating: None,
            author: None,
            source: "Modify".into(),
            direct_download: true,
        };
        assert!(import_workshop_in(
            &root,
            &zip_path,
            Some("Example"),
            Some(&item.download_url),
            Some(&item)
        )
        .is_err());
        assert_eq!(fs::read(&existing_path).unwrap(), good);
        fs::write(&local, b"bad local replacement").unwrap();
        assert!(import_workshop_in(&root, &local, Some("Example"), None, None).is_err());
        assert_eq!(fs::read(&existing_path).unwrap(), good);
        assert_eq!(
            fs::read(root.join(&installed.id).join("workshop.json")).unwrap(),
            old_json
        );
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    }
}
