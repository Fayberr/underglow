//! BakkesMod: finding it, listing plugins, switching them on and off through `plugins.cfg`,
//! and installing from Modify or local archives.

use crate::util::{now_secs, read_json, safe_relative, write_atomic, write_json};
use rl_swapper::workshop::{copy_workshop_download, modify, safe_archive_component, WorkshopStage};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_ZIP: u64 = 200 * 1024 * 1024;
const CATALOG_TTL_SECS: u64 = 6 * 3600;

/// `%APPDATA%\bakkesmod\bakkesmod`, where plugins, cfg and data live.
pub fn data_root() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("UNDERGLOW_BAKKES_ROOT") {
        return Some(PathBuf::from(p));
    }
    let appdata = std::env::var("APPDATA").ok()?;
    Some(PathBuf::from(appdata).join("bakkesmod").join("bakkesmod"))
}

/// The BakkesMod launcher, which injects into the game. `custom` comes from settings.
pub fn find_injector(custom: Option<&Path>) -> Option<PathBuf> {
    if let Some(c) = custom {
        if c.is_file() {
            return Some(c.to_path_buf());
        }
    }
    let mut cands: Vec<PathBuf> = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Ok(base) = std::env::var(var) {
            cands.push(PathBuf::from(&base).join("BakkesMod").join("BakkesMod.exe"));
            cands.push(PathBuf::from(&base).join("Programs").join("BakkesMod").join("BakkesMod.exe"));
        }
    }
    if let Some(root) = data_root() {
        // Portable installs keep the exe one level above the data folder.
        if let Some(parent) = root.parent() {
            cands.push(parent.join("BakkesMod.exe"));
        }
    }
    cands.into_iter().find(|p| p.is_file())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BakkesStatus {
    pub installed: bool,
    pub data_root: Option<PathBuf>,
    pub injector: Option<PathBuf>,
    pub running: bool,
}

pub fn status(custom_injector: Option<&Path>) -> BakkesStatus {
    let root = data_root().filter(|r| r.is_dir());
    let injector = find_injector(custom_injector);
    BakkesStatus {
        installed: root.is_some() || injector.is_some(),
        data_root: root,
        injector,
        running: crate::game::process_running("BakkesMod.exe"),
    }
}

// ── plugins.cfg ─────────────────────────────────────────────────────────────

fn load_line_name(line: &str) -> Option<String> {
    let t = line.trim();
    let mut parts = t.split_whitespace();
    if parts.next()?.eq_ignore_ascii_case("plugin") && parts.next()?.eq_ignore_ascii_case("load") {
        return parts.next().map(|s| s.to_string());
    }
    None
}

/// Names of plugins loaded at startup (lowercase).
pub fn enabled_in_cfg(cfg: &str) -> BTreeSet<String> {
    cfg.lines().filter_map(load_line_name).map(|n| n.to_lowercase()).collect()
}

/// Returns `cfg` with `plugin load <name>` added or removed. Other lines stay untouched.
pub fn set_enabled_in_cfg(cfg: &str, name: &str, on: bool) -> String {
    let mut lines: Vec<String> = cfg
        .lines()
        .filter(|l| load_line_name(l).map_or(true, |n| !n.eq_ignore_ascii_case(name)))
        .map(str::to_string)
        .collect();
    if on {
        lines.push(format!("plugin load {}", name.to_lowercase()));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPlugin {
    /// File stem of the DLL, which is what `plugin load` takes.
    pub name: String,
    pub enabled: bool,
    pub size: u64,
    pub modified: u64,
    pub has_settings: bool,
}

fn cfg_path(root: &Path) -> PathBuf {
    root.join("cfg").join("plugins.cfg")
}

pub fn list_installed_in(root: &Path) -> Vec<InstalledPlugin> {
    let cfg = fs::read_to_string(cfg_path(root)).unwrap_or_default();
    let enabled = enabled_in_cfg(&cfg);
    let plugins = root.join("plugins");
    let mut v: Vec<InstalledPlugin> = fs::read_dir(&plugins)
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    e.path().extension().and_then(|x| x.to_str()).map_or(false, |x| x.eq_ignore_ascii_case("dll"))
                })
                .map(|e| {
                    let p = e.path();
                    let name = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
                    let meta = e.metadata().ok();
                    InstalledPlugin {
                        enabled: enabled.contains(&name.to_lowercase()),
                        size: meta.as_ref().map_or(0, |m| m.len()),
                        modified: meta
                            .and_then(|m| m.modified().ok())
                            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                            .map_or(0, |d| d.as_secs()),
                        has_settings: plugins.join("settings").join(format!("{name}.set")).is_file(),
                        name,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|p| p.name.to_lowercase());
    v
}

pub fn set_enabled_in(root: &Path, name: &str, on: bool) -> Result<(), String> {
    let p = cfg_path(root);
    let cfg = fs::read_to_string(&p).unwrap_or_default();
    write_atomic(&p, set_enabled_in_cfg(&cfg, name, on).as_bytes())
}

/// Makes the enabled set match `wanted` exactly (used when a preset carries plugin choices).
pub fn set_enabled_set_in(root: &Path, wanted: &[String]) -> Result<(), String> {
    let p = cfg_path(root);
    let mut cfg = fs::read_to_string(&p).unwrap_or_default();
    let installed: Vec<String> = list_installed_in(root).into_iter().map(|p| p.name).collect();
    for name in installed {
        let on = wanted.iter().any(|w| w.eq_ignore_ascii_case(&name));
        cfg = set_enabled_in_cfg(&cfg, &name, on);
    }
    write_atomic(&p, cfg.as_bytes())
}

pub fn uninstall_in(root: &Path, name: &str) -> Result<(), String> {
    if name.contains(['/', '\\']) || name.contains("..") {
        return Err("Invalid plugin name".into());
    }
    set_enabled_in(root, name, false)?;
    let dll = root.join("plugins").join(format!("{name}.dll"));
    if dll.exists() {
        fs::remove_file(&dll).map_err(|e| {
            format!("Could not remove {name}.dll ({e}). Close Rocket League and BakkesMod, then try again.")
        })?;
    }
    let set = root.join("plugins").join("settings").join(format!("{name}.set"));
    let _ = fs::remove_file(set);
    Ok(())
}

/// Extracts an archive privately, validates it, then publishes each file by rename.
pub fn install_zip_in(root: &Path, zip_bytes: &[u8]) -> Result<Vec<String>, String> {
    if zip_bytes.len() as u64 > MAX_ZIP {
        return Err("The plugin archive exceeds the size limit.".into());
    }
    install_archive(root, io::Cursor::new(zip_bytes))
}

pub fn install_zip_file_in(root: &Path, path: &Path) -> Result<Vec<String>, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > MAX_ZIP {
        return Err("The plugin archive exceeds the size limit.".into());
    }
    install_archive(root, file)
}

fn allowed_plugin_path(rel: &Path) -> bool {
    let parts: Vec<_> = rel.iter().filter_map(|p| p.to_str()).collect();
    let first = parts.first().map(|p| p.to_ascii_lowercase());
    let allowed = matches!(first.as_deref(), Some("plugins" | "data")) && parts.len() >= 2
        || first.as_deref() == Some("cfg") && parts.len() >= 3;
    allowed && parts.into_iter().all(safe_archive_component)
}

fn check_dll(path: &Path) -> Result<(), String> {
    let mut dll = File::open(path).map_err(|e| e.to_string())?;
    let mut dos = [0; 64];
    let mut pe = [0; 24];
    let ok = dll.read_exact(&mut dos).is_ok() && dos.starts_with(b"MZ") && {
        let offset = u32::from_le_bytes(dos[60..64].try_into().unwrap());
        offset >= 64
            && dll.seek(SeekFrom::Start(u64::from(offset))).is_ok()
            && dll.read_exact(&mut pe).is_ok()
            && pe.starts_with(b"PE\0\0")
            && u16::from_le_bytes([pe[22], pe[23]]) & 0x2000 != 0
    };
    if !ok {
        return Err(format!(
            "{} is not a valid Windows DLL.",
            path.file_name().unwrap_or_default().to_string_lossy()
        ));
    }
    Ok(())
}

#[derive(Default)]
struct StagedPlugin {
    files: Vec<PathBuf>,
    dlls: Vec<String>,
}

fn stage_plugin_archive(src: impl Read + Seek, stage: &Path) -> Result<StagedPlugin, String> {
    let mut zip = zip::ZipArchive::new(src)
        .map_err(|_| "The download is not a plugin archive".to_string())?;
    let mut staged = StagedPlugin::default();
    let mut seen = BTreeSet::new();
    let mut remaining = MAX_ZIP;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if !entry.is_file() || entry.is_symlink() {
            continue;
        }
        let Some(rel) = entry.name().ok().and_then(|n| safe_relative(&n)) else {
            continue;
        };
        if !allowed_plugin_path(&rel) {
            continue;
        }
        if !seen.insert(rel.to_string_lossy().to_ascii_lowercase()) {
            return Err("The plugin archive contains duplicate file names.".into());
        }
        let expected = entry.size();
        if expected > remaining {
            return Err("The extracted plugin archive exceeds the size limit.".into());
        }
        let mut parts = rel.iter();
        let top = parts
            .next()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        let rel = PathBuf::from(&top).join(parts.as_path());
        let target = stage.join(&rel);
        fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
        let mut out = File::create(&target).map_err(|e| e.to_string())?;
        let count =
            io::copy(&mut entry.take(remaining + 1), &mut out).map_err(|e| e.to_string())?;
        drop(out);
        if count != expected {
            return Err("The plugin archive contains an incomplete file.".into());
        }
        remaining -= count;
        if top == "plugins"
            && rel.iter().count() == 2
            && rel
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("dll"))
        {
            check_dll(&target)?;
            let name = rel.file_stem().unwrap_or_default().to_string_lossy();
            if name.is_empty() || name.contains(';') || name.contains(char::is_whitespace) {
                return Err("The plugin DLL name cannot be loaded by BakkesMod.".into());
            }
            staged.dlls.push(name.into_owned());
        }
        staged.files.push(rel);
    }
    if staged.dlls.is_empty() {
        return Err("The archive has no plugin DLL in a plugins folder".into());
    }
    Ok(staged)
}

static PLUGIN_PUBLISH: Mutex<()> = Mutex::new(());

fn check_install_target(root: &Path, rel: &Path) -> Result<bool, String> {
    let mut path = root.to_path_buf();
    let mut parts = rel.iter().peekable();
    while let Some(part) = parts.next() {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(meta)
                if !meta.file_type().is_symlink() && parts.peek().is_some() && meta.is_dir() => {}
            Ok(meta)
                if !meta.file_type().is_symlink() && parts.peek().is_none() && meta.is_file() =>
            {
                return Ok(true)
            }
            Ok(_) => {
                return Err(format!(
                    "Invalid BakkesMod install path: {}",
                    path.display()
                ))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(false)
}

fn install_archive(root: &Path, src: impl Read + Seek) -> Result<Vec<String>, String> {
    let stage = WorkshopStage::new(root)?;
    let incoming = stage.path().join("incoming");
    let backups = stage.path().join("previous");
    let mut plugin = stage_plugin_archive(src, &incoming)?;
    let _guard = PLUGIN_PUBLISH.lock().map_err(|e| e.to_string())?;
    let cfg_rel = PathBuf::from("cfg").join("plugins.cfg");
    let cfg_exists = check_install_target(root, &cfg_rel)?;
    let old_cfg = if cfg_exists {
        fs::read_to_string(root.join(&cfg_rel)).map_err(|e| e.to_string())?
    } else {
        String::new()
    };

    let mut cfg = old_cfg.clone();
    let installed = list_installed_in(root);
    for name in &plugin.dlls {
        if !installed.iter().any(|p| p.name.eq_ignore_ascii_case(name)) {
            cfg = set_enabled_in_cfg(&cfg, name, true);
        }
    }

    let mut publish = Vec::new();
    for rel in plugin.files.drain(..) {
        let exists = check_install_target(root, &rel)?;
        let is_user_config = rel.starts_with("cfg")
            || rel.starts_with("plugins/settings")
            || rel
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("set"));
        if !exists || !is_user_config {
            publish.push((rel, exists));
        }
    }
    if !cfg_exists || cfg != old_cfg {
        fs::create_dir_all(incoming.join("cfg")).map_err(|e| e.to_string())?;
        fs::write(incoming.join(&cfg_rel), cfg).map_err(|e| e.to_string())?;
        publish.push((cfg_rel, cfg_exists));
    }

    // Prepare all parents and backups before replacing any installed file. Publish plugins.cfg
    // last. A failed rename rolls back the files published so far.
    fs::create_dir_all(&backups).map_err(|e| e.to_string())?;
    for (i, (rel, exists)) in publish.iter().enumerate() {
        let dest = root.join(rel);
        fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
        if *exists {
            fs::copy(&dest, backups.join(i.to_string())).map_err(|e| e.to_string())?;
        }
    }
    for (i, (rel, _)) in publish.iter().enumerate() {
        if let Err(e) = fs::rename(incoming.join(rel), root.join(rel)) {
            let mut failed = Vec::new();
            for (prev, (rel, existed)) in publish[..i].iter().enumerate().rev() {
                let dest = root.join(rel);
                let result = if *existed {
                    fs::rename(backups.join(prev.to_string()), &dest)
                } else {
                    fs::remove_file(&dest)
                };
                if result.is_err() {
                    failed.push(rel.display().to_string());
                }
            }
            if !failed.is_empty() {
                std::mem::forget(stage);
                return Err(format!(
                    "Could not restore {}. The backups are in {}.",
                    failed.join(", "),
                    backups.display()
                ));
            }
            return Err(format!(
                "Could not install {} ({e}). Close Rocket League and BakkesMod, then try again.",
                rel.display()
            ));
        }
    }
    Ok(plugin.dlls)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OnlinePlugin {
    #[serde(deserialize_with = "plugin_id")]
    pub id: String,
    pub title: String,
    pub author: String,
    pub version: String,
    pub rating: Option<f32>,
    pub description: String,
    pub thumb: Option<String>,
    pub downloads: String,
    pub updated: String,
    pub page_url: Option<String>,
    #[serde(default = "yes")]
    pub direct_download: bool,
}

fn yes() -> bool {
    true
}

fn plugin_id<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Id {
        Public(String),
        Legacy(u32),
    }
    Ok(match Id::deserialize(d)? {
        Id::Public(id) => id,
        Id::Legacy(id) => id.to_string(),
    })
}

const PLUGIN_CACHE_FILE: &str = "modify-plugins-catalog.json";
const LEGACY_PLUGIN_CACHE_FILE: &str = "bakkesplugins-catalog.json";
static CATALOG_REFRESH: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize)]
struct CatalogCache {
    fetched: u64,
    plugins: Vec<OnlinePlugin>,
}

fn catalog_in(root: &Path, now: u64) -> Option<(Vec<OnlinePlugin>, bool)> {
    let new =
        read_json::<CatalogCache>(&root.join(PLUGIN_CACHE_FILE)).filter(|c| !c.plugins.is_empty());
    if let Some(c) = new {
        let stale = now.saturating_sub(c.fetched) >= CATALOG_TTL_SECS;
        return Some((c.plugins, stale));
    }
    let old = read_json::<CatalogCache>(&root.join(LEGACY_PLUGIN_CACHE_FILE))?;
    (!old.plugins.is_empty()).then_some((old.plugins, true))
}

/// Kept available to the browser on failed refreshes, including pre-migration catalogs.
pub fn cached_catalog() -> Option<(Vec<OnlinePlugin>, bool)> {
    catalog_in(&crate::paths::root(), now_secs())
}

fn modify_plugin(entry: modify::Listing) -> OnlinePlugin {
    let page_url = Some(entry.page_url("plugin"));
    let thumb = entry.thumbnail();
    OnlinePlugin {
        id: entry.public_id,
        title: entry.name,
        author: entry.owner.map(|o| o.name).unwrap_or_default(),
        version: String::new(),
        rating: entry.rating_average,
        description: entry.summary.unwrap_or_default(),
        thumb,
        downloads: entry.download_count.to_string(),
        updated: entry
            .updated_at
            .and_then(|date| date.split('T').next().map(str::to_string))
            .unwrap_or_default(),
        page_url,
        direct_download: entry.payload_kind == "file",
    }
}

fn fetch_catalog_in(
    root: &Path,
    force: bool,
    fetch: impl FnOnce() -> Result<Vec<OnlinePlugin>, String>,
) -> Result<Vec<OnlinePlugin>, String> {
    if !force {
        if let Some((plugins, false)) = catalog_in(root, now_secs()) {
            return Ok(plugins);
        }
    }
    let plugins = fetch()?;
    if plugins.is_empty() {
        return Err("Modify returned an empty plugin catalog.".into());
    }
    let _ = write_json(
        &root.join(PLUGIN_CACHE_FILE),
        &CatalogCache {
            fetched: now_secs(),
            plugins: plugins.clone(),
        },
    );
    Ok(plugins)
}

pub fn fetch_catalog(force: bool) -> Result<Vec<OnlinePlugin>, String> {
    let _guard = CATALOG_REFRESH.lock().map_err(|e| e.to_string())?;
    fetch_catalog_in(&crate::paths::root(), force, || {
        Ok(modify::list("plugin")?
            .into_iter()
            .map(modify_plugin)
            .collect())
    })
}

/// Resolves the latest release at install time, including old numeric BakkesPlugins IDs.
pub fn install_online_in(root: &Path, id: &str) -> Result<Vec<String>, String> {
    // Current public IDs are eight characters, including the possibility of all digits.
    let public_id = match id.parse::<u32>().ok().filter(|_| id.len() < 8) {
        Some(legacy) => modify::resolve_legacy_id("plugin", legacy)?,
        None => id.to_string(),
    };
    let asset = modify::asset("plugin", &public_id)?;
    if !asset.file_name.to_ascii_lowercase().ends_with(".zip") {
        return Err(
            "This release has no plugin ZIP. Open the plugin on Modify for other install options."
                .into(),
        );
    }
    if asset.size_bytes.is_some_and(|size| size > MAX_ZIP) {
        return Err("The plugin download exceeds the size limit.".into());
    }
    let stage = WorkshopStage::new(root)?;
    let archive_path = stage.path().join("plugin.zip");
    let file = File::create(&archive_path).map_err(|e| e.to_string())?;
    let response = modify::download(&asset)?;
    let expected = asset.size_bytes.or_else(|| response.content_length());
    copy_workshop_download(response, file, expected, MAX_ZIP, |_| {})?;
    if let Some(expected) = asset.sha256.filter(|sha| !sha.is_empty()) {
        let mut file = File::open(&archive_path).map_err(|e| e.to_string())?;
        let mut digest = Sha256::new();
        io::copy(&mut file, &mut digest).map_err(|e| e.to_string())?;
        if !hex::encode(digest.finalize()).eq_ignore_ascii_case(&expected) {
            return Err("The plugin download failed its checksum.".into());
        }
    }
    install_zip_file_in(root, &archive_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn cfg_toggle_keeps_other_lines() {
        let cfg = "// header\nplugin load bakkesmod\nplugin load ACPlugin\nsv_soccar_gamespeed 1\n";
        let on = enabled_in_cfg(cfg);
        assert!(on.contains("acplugin") && on.contains("bakkesmod"));
        let off = set_enabled_in_cfg(cfg, "acplugin", false);
        assert!(!enabled_in_cfg(&off).contains("acplugin"));
        assert!(off.contains("// header") && off.contains("sv_soccar_gamespeed 1"));
        let back = set_enabled_in_cfg(&off, "ACPlugin", true);
        assert!(enabled_in_cfg(&back).contains("acplugin"));
        // No duplicates when enabling twice.
        let twice = set_enabled_in_cfg(&back, "acplugin", true);
        assert_eq!(twice.matches("plugin load acplugin").count(), 1);
    }

    fn make_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        for (name, data) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn fake_dll() -> [u8; 88] {
        let mut dll = [0; 88];
        dll[..2].copy_from_slice(b"MZ");
        dll[60] = 64;
        dll[64..68].copy_from_slice(b"PE\0\0");
        dll[87] = 0x20;
        dll
    }

    fn plugin_zip() -> Vec<u8> {
        make_zip(&[
            ("plugins/ACPlugin.dll", &fake_dll()),
            ("plugins/settings/ACPlugin.set", b"new settings"),
            ("data/acplugin/logo.tga", b"tga"),
            ("../escape.dll", b"bad"),
            ("cfg/plugins.cfg", b"plugin load evil"),
            ("readme.txt", b"hi"),
        ])
    }

    #[test]
    fn install_list_toggle_uninstall() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        fs::create_dir_all(root.join("plugins/settings")).unwrap();
        fs::write(root.join("plugins/settings/ACPlugin.set"), b"mine").unwrap();
        let dlls = install_zip_in(root, &plugin_zip()).unwrap();
        assert_eq!(dlls, vec!["ACPlugin"]);
        assert!(root.join("plugins/ACPlugin.dll").is_file());
        assert_eq!(fs::read(root.join("plugins/settings/ACPlugin.set")).unwrap(), b"mine");
        assert!(root.join("data/acplugin/logo.tga").is_file());
        assert!(!t.path().parent().unwrap().join("escape.dll").exists());
        assert!(!root.join("readme.txt").exists());
        let cfg = fs::read_to_string(root.join("cfg/plugins.cfg")).unwrap();
        assert!(!cfg.contains("evil"));

        let list = list_installed_in(root);
        assert_eq!(list.len(), 1);
        assert!(list[0].enabled && list[0].has_settings);

        set_enabled_set_in(root, &[]).unwrap();
        assert!(!list_installed_in(root)[0].enabled);
        set_enabled_set_in(root, &["acplugin".into()]).unwrap();
        assert!(list_installed_in(root)[0].enabled);

        uninstall_in(root, "ACPlugin").unwrap();
        assert!(list_installed_in(root).is_empty());
        assert!(uninstall_in(root, "../x").is_err());
    }

    #[test]
    fn reinstall_preserves_disabled_state_and_settings() {
        let root = tempfile::tempdir().unwrap();
        install_zip_in(root.path(), &plugin_zip()).unwrap();
        set_enabled_in(root.path(), "ACPlugin", false).unwrap();
        fs::write(
            root.path().join("plugins/settings/ACPlugin.set"),
            "my settings",
        )
        .unwrap();
        install_zip_in(root.path(), &plugin_zip()).unwrap();
        assert_eq!(
            fs::read(root.path().join("plugins/settings/ACPlugin.set")).unwrap(),
            b"my settings"
        );
        assert!(!list_installed_in(root.path())[0].enabled);
    }

    #[test]
    fn failed_install_never_changes_existing_files_or_settings() {
        let root = tempfile::tempdir().unwrap();
        install_zip_in(root.path(), &plugin_zip()).unwrap();
        let data = root.path().join("data/acplugin/logo.tga");
        let cfg = root.path().join("cfg/plugins.cfg");
        let prior_cfg = fs::read(&cfg).unwrap();
        let valid = plugin_zip();
        let bad_archives = [
            make_zip(&[("data/acplugin/logo.tga", b"replace")]),
            make_zip(&[
                ("data/acplugin/logo.tga", b"replace"),
                ("plugins/ACPlugin.dll", b"invalid"),
            ]),
            make_zip(&[
                ("plugins/ACPlugin.dll", &fake_dll()),
                ("plugins/ACPLUGIN.DLL", &fake_dll()),
            ]),
            valid[..valid.len() - 24].to_vec(),
            b"<html>not an archive</html>".to_vec(),
        ];
        for archive in bad_archives {
            assert!(install_zip_in(root.path(), &archive).is_err());
            assert_eq!(fs::read(&data).unwrap(), b"tga");
            assert_eq!(fs::read(&cfg).unwrap(), prior_cfg);
            assert_eq!(
                fs::read(root.path().join("plugins/ACPlugin.dll")).unwrap(),
                fake_dll()
            );
        }

        fs::write(root.path().join("data/blocker"), b"existing file").unwrap();
        let archive = make_zip(&[
            ("plugins/other.dll", &fake_dll()),
            ("data/blocker/unreachable.txt", b"invalid path"),
        ]);
        assert!(install_zip_in(root.path(), &archive).is_err());
        assert!(!root.path().join("plugins/other.dll").exists());
    }

    #[test]
    fn old_numeric_catalog_is_stale_and_survives_failed_or_empty_refresh() {
        let temp = tempfile::tempdir().unwrap();
        let legacy = temp.path().join(LEGACY_PLUGIN_CACHE_FILE);
        fs::write(
            &legacy,
            format!(
                r#"{{"fetched":{},"plugins":[{{"id":187,
            "title":"Map Loader","author":"Test","version":"v1.0.1","rating":null,
            "description":"","thumb":null,"downloads":"123","updated":""}}]}}"#,
                now_secs()
            ),
        )
        .unwrap();
        let (old, stale) = catalog_in(temp.path(), now_secs()).unwrap();
        assert!(stale);
        assert_eq!(old[0].id, "187");
        assert!(old[0].direct_download && old[0].page_url.is_none());

        assert!(fetch_catalog_in(temp.path(), false, || Err("HTTP 429".into())).is_err());
        assert!(fetch_catalog_in(temp.path(), true, || Ok(Vec::new())).is_err());
        assert_eq!(catalog_in(temp.path(), now_secs()).unwrap(), (old, true));

        let mut fixture: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/modify-plugins.json")).unwrap();
        let card = modify_plugin(serde_json::from_value(fixture["items"][0].take()).unwrap());
        assert_eq!(card.id, "d9q7u7cy");
        assert_eq!(card.title, "Map Loader");
        assert!(card
            .page_url
            .as_deref()
            .unwrap()
            .ends_with("/d9q7u7cy-map-loader"));
        assert!(card
            .thumb
            .as_deref()
            .unwrap()
            .starts_with("https://cdn.modifyapp.com/"));
        fixture["items"][1]["bannerUrl"] = serde_json::Value::Null;
        let missing_thumb =
            modify_plugin(serde_json::from_value(fixture["items"][1].take()).unwrap());
        assert!(missing_thumb.thumb.is_none());
        let installed_catalog =
            fetch_catalog_in(temp.path(), true, || Ok(vec![card.clone()])).unwrap();
        assert_eq!(installed_catalog, [card]);
        assert_eq!(
            catalog_in(temp.path(), now_secs()).unwrap(),
            (installed_catalog.clone(), false)
        );
        assert_eq!(
            fetch_catalog_in(temp.path(), false, || panic!("read fresh cache")).unwrap(),
            installed_catalog
        );
        assert!(
            catalog_in(temp.path(), now_secs() + CATALOG_TTL_SECS)
                .unwrap()
                .1
        );
    }
}
