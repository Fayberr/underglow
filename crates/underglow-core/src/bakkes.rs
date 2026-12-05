//! BakkesMod: finding it, listing plugins, switching them on and off through `plugins.cfg`,
//! and installing from BakkesPlugins.com.

use crate::util::{now_secs, read_json, safe_relative, write_atomic, write_json};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const SITE: &str = "https://bakkesplugins.com";
const CDN: &str = "https://cdn.bakkesplugins.com/uploads/";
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

/// Extracts a plugin archive into the BakkesMod folder and enables every DLL it contains.
/// Only `plugins/`, `data/` and `cfg/` (non-root cfg files) are written.
pub fn install_zip_in(root: &Path, zip_bytes: &[u8]) -> Result<Vec<String>, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes))
        .map_err(|_| "The download is not a plugin archive".to_string())?;
    let mut dlls = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let Some(rel) = entry.name().ok().and_then(|n| safe_relative(&n)) else { continue };
        let first = rel.components().next().map(|c| c.as_os_str().to_string_lossy().to_lowercase());
        let allowed = matches!(first.as_deref(), Some("plugins") | Some("data"))
            || (first.as_deref() == Some("cfg") && rel.components().count() > 2);
        if !allowed {
            continue;
        }
        if entry.size() > MAX_ZIP {
            return Err("The plugin archive contains an oversized file".into());
        }
        let mut buf = Vec::new();
        entry.by_ref().take(MAX_ZIP).read_to_end(&mut buf).map_err(|e| e.to_string())?;
        let dest = root.join(&rel);
        let is_settings = rel.extension().and_then(|x| x.to_str()) == Some("set");
        if is_settings && dest.exists() {
            continue; // keep the player's own plugin settings
        }
        write_atomic(&dest, &buf).map_err(|e| {
            format!("{e}. If Rocket League is running with BakkesMod, close it and try again.")
        })?;
        if rel.parent().map_or(false, |p| p == Path::new("plugins"))
            && rel.extension().and_then(|x| x.to_str()).map_or(false, |x| x.eq_ignore_ascii_case("dll"))
        {
            dlls.push(rel.file_stem().unwrap_or_default().to_string_lossy().to_string());
        }
    }
    if dlls.is_empty() {
        return Err("The archive has no plugin DLL in a plugins folder".into());
    }
    for d in &dlls {
        set_enabled_in(root, d, true)?;
    }
    Ok(dlls)
}

// ── BakkesPlugins.com catalog ───────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OnlinePlugin {
    pub id: u32,
    pub title: String,
    pub author: String,
    pub version: String,
    pub rating: Option<f32>,
    pub description: String,
    pub thumb: Option<String>,
    pub downloads: String,
    pub updated: String,
}

fn decode_entities(s: &str) -> String {
    s.replace("<!-- -->", "")
        .replace("&amp;", "&")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in s.chars() {
        match c {
            '<' => depth += 1,
            '>' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    decode_entities(&out).trim().to_string()
}

fn between<'a>(s: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let i = s.find(start)? + start.len();
    let j = s[i..].find(end)? + i;
    Some(&s[i..j])
}

/// Parses one listing page. Returns the cards and the number of pages.
pub fn parse_listing(html: &str) -> (Vec<OnlinePlugin>, usize) {
    let pages = between(html, "Page <!-- -->", ")")
        .and_then(|s| s.split("of <!-- -->").nth(1))
        .and_then(|s| s.split("<!--").next())
        .and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(1);
    let mut out = Vec::new();
    let marker = "<a href=\"/plugin/";
    let mut rest = html;
    while let Some(i) = rest.find(marker) {
        let after = &rest[i + marker.len()..];
        let end = after.find("</a>").unwrap_or(after.len());
        let card = &after[..end];
        rest = &after[end..];
        let Some(id) = card.split('"').next().and_then(|s| s.parse::<u32>().ok()) else { continue };
        let Some(title_raw) = between(card, "<h2", "</h2>") else { continue };
        let title = strip_tags(&format!("<h2{title_raw}"));
        let thumb = between(card, "src=\"", "\"").filter(|u| u.starts_with("https://")).map(str::to_string);
        let rating = between(card, "title=\"", " out of 5\"").and_then(|r| r.parse::<f32>().ok());
        let version = card
            .find("backdrop-blur-sm\">v")
            .map(|k| &card[k + "backdrop-blur-sm\">".len()..])
            .and_then(|s| s.split('<').next())
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let author = card
            .find("truncate text-sm font-medium\" title=\"")
            .map(|k| &card[k + "truncate text-sm font-medium\" title=\"".len()..])
            .and_then(|s| s.split('"').next())
            .map(decode_entities)
            .unwrap_or_default();
        let description = between(card, "line-clamp-3", "</p>")
            .map(|s| strip_tags(&format!("<p{s}")))
            .unwrap_or_default();
        let downloads = card
            .find(" downloads</span>")
            .map(|k| {
                let head = &card[..k];
                let seg = head.rsplit("</svg>").next().unwrap_or("");
                strip_tags(seg)
            })
            .unwrap_or_default();
        let updated = between(card, "Updated <!-- -->", "<").unwrap_or("").trim().to_string();
        out.push(OnlinePlugin { id, title, author, version, rating, description, thumb, downloads, updated });
    }
    (out, pages)
}

/// Finds the plugin archive link on a plugin's page.
pub fn parse_download_url(html: &str) -> Option<String> {
    let mut rest = html;
    while let Some(i) = rest.find(CDN) {
        let tail = &rest[i..];
        let end = tail.find(|c: char| c == '"' || c == '\\' || c == '\'' || c.is_whitespace()).unwrap_or(tail.len());
        let url = &tail[..end];
        if url.to_lowercase().ends_with(".zip") {
            return Some(url.to_string());
        }
        rest = &tail[end..];
    }
    None
}

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent("Underglow/0.1 (Rocket League customizer)")
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())
}

fn get_text(c: &reqwest::blocking::Client, url: &str) -> Result<String, String> {
    let r = c.get(url).send().map_err(|e| format!("BakkesPlugins is not reachable: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("BakkesPlugins answered {}", r.status()));
    }
    r.text().map_err(|e| e.to_string())
}

#[derive(Serialize, Deserialize)]
struct CatalogCache {
    fetched: u64,
    plugins: Vec<OnlinePlugin>,
}

/// The saved catalog, however old, and whether it is due for a refresh. Shown at once while a fresh one loads.
pub fn cached_catalog() -> Option<(Vec<OnlinePlugin>, bool)> {
    let c = read_json::<CatalogCache>(&crate::paths::root().join("bakkesplugins-catalog.json"))?;
    (!c.plugins.is_empty()).then(|| {
        let stale = now_secs().saturating_sub(c.fetched) >= CATALOG_TTL_SECS;
        (c.plugins, stale)
    })
}

/// The full plugin catalog, cached for six hours.
pub fn fetch_catalog(force: bool) -> Result<Vec<OnlinePlugin>, String> {
    let cache_file = crate::paths::root().join("bakkesplugins-catalog.json");
    if !force {
        if let Some(c) = read_json::<CatalogCache>(&cache_file) {
            if now_secs().saturating_sub(c.fetched) < CATALOG_TTL_SECS && !c.plugins.is_empty() {
                return Ok(c.plugins);
            }
        }
    }
    let c = client()?;
    let first = get_text(&c, &format!("{SITE}/plugins?page=1"))?;
    let (mut all, pages) = parse_listing(&first);
    // The other pages a few at a time: one after another took several seconds.
    let rest: Vec<usize> = (2..=pages.min(60)).collect();
    let fetched: Vec<Vec<OnlinePlugin>> = std::thread::scope(|s| {
        rest.chunks(rest.len().div_ceil(6).max(1))
            .map(|chunk| {
                let c = &c;
                s.spawn(move || {
                    let mut got = Vec::new();
                    for page in chunk {
                        match get_text(c, &format!("{SITE}/plugins?page={page}")) {
                            Ok(html) => got.push((*page, parse_listing(&html).0)),
                            Err(_) => break,
                        }
                    }
                    got
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect::<std::collections::BTreeMap<usize, Vec<OnlinePlugin>>>()
            .into_values()
            .collect()
    });
    for cards in fetched {
        all.extend(cards);
    }
    let mut seen = BTreeSet::new();
    all.retain(|p| seen.insert(p.id));
    if all.is_empty() {
        return Err("BakkesPlugins returned no plugins. The site layout may have changed.".into());
    }
    let _ = write_json(&cache_file, &CatalogCache { fetched: now_secs(), plugins: all.clone() });
    Ok(all)
}

/// Downloads and installs a plugin. Returns the DLL names it enabled.
pub fn install_online_in(root: &Path, id: u32) -> Result<Vec<String>, String> {
    let c = client()?;
    let page = get_text(&c, &format!("{SITE}/plugin/{id}"))?;
    let url = parse_download_url(&page)
        .ok_or("This plugin has no direct download. Use Open in BakkesMod instead.")?;
    let r = c.get(&url).send().map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(format!("Download failed ({})", r.status()));
    }
    let mut bytes = Vec::new();
    r.take(MAX_ZIP).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    install_zip_in(root, &bytes)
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

    fn plugin_zip() -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
            let o = zip::write::SimpleFileOptions::default();
            for (n, d) in [
                ("plugins/ACPlugin.dll", &b"MZ"[..]),
                ("plugins/settings/ACPlugin.set", b"new settings"),
                ("data/acplugin/logo.tga", b"tga"),
                ("../escape.dll", b"bad"),
                ("cfg/plugins.cfg", b"plugin load evil"),
                ("readme.txt", b"hi"),
            ] {
                z.start_file(n, o).unwrap();
                z.write_all(d).unwrap();
            }
            z.finish().unwrap();
        }
        buf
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
    fn parses_real_listing_page() {
        let html = include_str!("fixtures/bakkesplugins-list.response.txt");
        let (cards, pages) = parse_listing(html);
        assert_eq!(pages, 25);
        let ac = cards.iter().find(|c| c.id == 108).expect("AlphaConsole card");
        assert_eq!(ac.title, "AlphaConsole for BakkesMod");
        assert_eq!(ac.author, "glhglh");
        assert_eq!(ac.version, "v2.0.13");
        assert_eq!(ac.rating, Some(4.2));
        assert!(ac.thumb.as_deref().unwrap().starts_with("https://cdn.bakkesplugins.com/"));
        let pred = cards.iter().find(|c| c.id == 117).expect("Predictdator card");
        assert!(pred.description.contains("ball path"));
        assert_eq!(pred.downloads, "512.1K");
        assert_eq!(pred.updated, "11/8/2022");
    }

    #[test]
    fn finds_zip_link() {
        let html = r#"<a href="https://cdn.bakkesplugins.com/uploads/x.jpeg">i</a> "downloadUrl":"https://cdn.bakkesplugins.com/uploads/53da-acplugin.zip\"}"#;
        assert_eq!(parse_download_url(html).unwrap(), "https://cdn.bakkesplugins.com/uploads/53da-acplugin.zip");
        assert!(parse_download_url("nothing").is_none());
    }
}
