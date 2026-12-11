//! The backup journal: a record of every game file Underglow changed or added, so
//! "Restore originals" can put the game back exactly, even after a crash or a game update.
//!
//! The engine keeps an untouched copy of each file it modifies next to it as `<file>.bak`.
//! The journal adds what the engine does not know:
//! - which game build the backup belongs to,
//! - the size and time of the file we wrote, so after a patch we can tell "still our mod" (safe
//!   to restore the backup) from "replaced by the update" (the backup is stale and must not be
//!   put back, or it would downgrade the game file),
//! - files we added that the game did not ship (Workshop texture packs), so they can be removed.

use crate::game::Install;
use crate::util::{now_secs, read_json, sha256_file, write_json};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub path: PathBuf,
    /// Hash of the original. Journals from before 0.2.20 have it; it is no longer worked out.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub original_sha: String,
    /// Hash of the file we wrote. Journals from before 0.2.20; `written_sig` replaced it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written_sha: Option<String>,
    /// Size and modified time of the file we wrote. A game update that replaces the file changes them.
    #[serde(default)]
    pub written_sig: Option<(u64, u64)>,
    pub build: String,
    pub label: String,
    pub at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Journal {
    /// Modified files, keyed by lowercase path.
    pub entries: BTreeMap<String, Entry>,
    /// Files we added to the game folder.
    pub added: BTreeMap<String, PathBuf>,
    /// The setup the game folder holds right now, step by step, when Underglow put it in and nothing else changed the
    /// folder since. Lets Play redo only the steps that changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<AppliedSteps>,
    /// Files the last recorded operation changed or added, by lowercase path.
    #[serde(skip)]
    pub last_touched: Vec<String>,
    /// Set while a setup is being put in, so recording its steps does not forget the steps.
    #[serde(skip)]
    pub in_setup: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedSteps {
    /// Game build and Underglow build the steps were written with.
    pub base: String,
    pub steps: Vec<StepRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepRecord {
    /// Which part of the setup, e.g. `sky` or `swap:123`.
    pub key: String,
    /// Everything the step depends on; equal means it would write the same again.
    pub fingerprint: String,
    pub ok: bool,
    /// Game files it changed or added, by lowercase path.
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    pub restored: Vec<String>,
    pub removed_added: Vec<String>,
    /// Files the game update already replaced; their old backups were discarded.
    pub superseded: Vec<String>,
    pub failed: Vec<String>,
}

impl RestoreReport {
    pub fn is_clean(&self) -> bool {
        self.failed.is_empty()
    }
}

/// File state before an operation, used to see what the operation touched.
pub struct Snapshot {
    stats: HashMap<PathBuf, (u64, u64)>,
}

fn key(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}

fn file_signature(p: &Path) -> Option<(u64, u64)> {
    fs::metadata(p).ok().filter(|m| m.is_file()).map(|m| signature(&m))
}

fn signature(m: &fs::Metadata) -> (u64, u64) {
    let mt = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    (m.len(), mt)
}

/// Size and modified time of every file directly inside `dir`. Windows hands both out with the
/// directory listing, so no file has to be asked about one by one (6 seconds a pass, and every
/// change needs two passes). Only links are followed up one by one.
fn list_stats(dir: &Path) -> Vec<(PathBuf, (u64, u64))> {
    fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let path = e.path();
                    let m = if e.file_type().ok()?.is_symlink() { fs::metadata(&path).ok()? } else { e.metadata().ok()? };
                    m.is_file().then(|| (path, signature(&m)))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn watched_dirs(install: &Install) -> Vec<PathBuf> {
    vec![
        install.cooked.clone(),
        install.tagame().join("Splash").join("PCConsole"),
    ]
}

/// The files directly inside `dir`. The type comes from the directory listing itself: asking the
/// disk about each of the ~21,000 game files took 6 seconds on Windows, and this runs on every
/// status update. Only links are followed up one by one.
fn list_files(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let t = e.file_type().ok()?;
                    let path = e.path();
                    (t.is_file() || (t.is_symlink() && path.is_file())).then_some(path)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn is_bak(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).map_or(false, |e| e.eq_ignore_ascii_case("bak"))
}

fn is_temp(p: &Path) -> bool {
    let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
    n.ends_with(".tmp") || n.ends_with(".tmp-write") || n.ends_with(".tmp-restore")
}

pub fn bak_of(target: &Path) -> PathBuf {
    PathBuf::from(format!("{}.bak", target.to_string_lossy()))
}

fn target_of_bak(bak: &Path) -> PathBuf {
    let s = bak.to_string_lossy();
    PathBuf::from(&s[..s.len() - 4])
}

impl Journal {
    pub fn load_from(path: &Path) -> Journal {
        read_json(path).unwrap_or_default()
    }

    pub fn load() -> Journal {
        Self::load_from(&crate::paths::journal_file())
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        write_json(path, self)
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&crate::paths::journal_file())
    }

    pub fn snapshot(install: &Install) -> Snapshot {
        let mut stats = HashMap::new();
        for d in watched_dirs(install) {
            stats.extend(list_stats(&d));
        }
        Snapshot { stats }
    }

    /// Records what an operation changed, by comparing the folder with the snapshot taken before it.
    /// Call it even when the operation failed: a backup made before the failure still counts.
    pub fn record(&mut self, install: &Install, before: &Snapshot, label: &str) -> usize {
        let build = install.build_fingerprint();
        let mut touched = 0;
        let mut keys: Vec<String> = Vec::new();
        for d in watched_dirs(install) {
            for (p, now) in list_stats(&d) {
                if is_temp(&p) {
                    continue;
                }
                let prev = before.stats.get(&p).copied();
                if is_bak(&p) {
                    let target = target_of_bak(&p);
                    if !before.stats.contains_key(&p) {
                        keys.push(key(&target));
                    }
                    self.entries.entry(key(&target)).or_insert_with(|| Entry {
                        path: target.clone(),
                        original_sha: String::new(),
                        written_sha: None,
                        written_sig: None,
                        build: build.clone(),
                        label: label.to_string(),
                        at: now_secs(),
                    });
                    continue;
                }
                if prev.is_none() && !bak_of(&p).exists() {
                    // A file the game did not have before this operation.
                    self.added.insert(key(&p), p.clone());
                    keys.push(key(&p));
                    touched += 1;
                    continue;
                }
                if prev != Some(now) {
                    if let Some(e) = self.entries.get_mut(&key(&p)) {
                        e.written_sha = None;
                        e.written_sig = Some(now);
                        keys.push(key(&p));
                        e.label = label.to_string();
                        e.at = now_secs();
                        touched += 1;
                    }
                }
            }
        }
        // Entries whose file was written without a prior stat change (new backup in this op).
        for e in self.entries.values_mut() {
            if e.written_sig.is_none() && e.written_sha.is_none() {
                e.written_sig = file_signature(&e.path);
            }
        }
        keys.sort();
        keys.dedup();
        self.last_touched = keys;
        // Something changed the game folder outside putting in a setup.
        if !self.in_setup {
            self.steps = None;
        }
        touched
    }

    /// Number of game files currently changed or added, counting backups on disk the journal
    /// does not know about (left by another tool or an older run).
    pub fn modified_count(&self, install: &Install) -> usize {
        let mut seen: HashSet<String> = HashSet::new();
        for d in watched_dirs(install) {
            for p in list_files(&d) {
                if is_bak(&p) {
                    seen.insert(key(&target_of_bak(&p)));
                }
            }
        }
        for (k, p) in &self.added {
            if p.exists() {
                seen.insert(k.clone());
            }
        }
        seen.len()
    }

    /// Puts every changed file back and removes added files.
    pub fn restore_all(&mut self, install: &Install) -> RestoreReport {
        let build = install.build_fingerprint();
        let mut rep = RestoreReport::default();
        self.steps = None;

        let mut baks: Vec<PathBuf> = Vec::new();
        for d in watched_dirs(install) {
            baks.extend(list_files(&d).into_iter().filter(|p| is_bak(p)));
        }
        for bak in baks {
            let target = target_of_bak(&bak);
            let name = target.file_name().unwrap_or_default().to_string_lossy().to_string();
            let entry = self.entries.get(&key(&target)).cloned();
            let stale = match &entry {
                Some(e) if e.build != build => match e.written_sig {
                    Some(sig) => file_signature(&target).is_some_and(|now| now != sig),
                    None => {
                        let current = sha256_file(&target);
                        current.is_some() && current != e.written_sha
                    }
                },
                _ => false,
            };
            if stale {
                // The update shipped a new version of this file; our backup is from the old build.
                let _ = fs::remove_file(&bak);
                self.entries.remove(&key(&target));
                rep.superseded.push(name);
                continue;
            }
            match restore_one(&bak, &target) {
                Ok(()) => {
                    self.entries.remove(&key(&target));
                    rep.restored.push(name);
                }
                Err(e) => rep.failed.push(format!("{name}: {e}")),
            }
        }

        let added: Vec<(String, PathBuf)> = self.added.iter().map(|(k, p)| (k.clone(), p.clone())).collect();
        for (k, p) in added {
            if !p.exists() {
                self.added.remove(&k);
                continue;
            }
            match fs::remove_file(&p) {
                Ok(()) => {
                    self.added.remove(&k);
                    rep.removed_added.push(p.file_name().unwrap_or_default().to_string_lossy().to_string());
                }
                Err(e) => rep.failed.push(format!("{}: {e}", p.display())),
            }
        }

        // Entries without a backup on disk are leftovers; drop them so the journal matches reality.
        self.entries.retain(|_, e| bak_of(&e.path).exists());
        rep
    }
}

/// Puts the backup back in place of the game file. A move, so nothing is copied and nothing can be half written.
fn restore_one(bak: &Path, target: &Path) -> Result<(), String> {
    for p in [bak, target] {
        if let Ok(meta) = fs::metadata(p) {
            let mut perm = meta.permissions();
            if perm.readonly() {
                #[allow(clippy::permissions_set_readonly_false)]
                perm.set_readonly(false);
                let _ = fs::set_permissions(p, perm);
            }
        }
    }
    fs::rename(bak, target).map_err(|e| format!("replace failed: {e}"))
}

impl Journal {
    /// The steps the game folder holds, if every changed file is still as Underglow wrote it, every original is still
    /// kept, and the game and Underglow builds are the ones the steps were written with.
    pub fn current_steps(&self, install: &Install, base: &str) -> Option<&AppliedSteps> {
        let steps = self.steps.as_ref().filter(|s| s.base == base)?;
        let mut baks = HashSet::new();
        for d in watched_dirs(install) {
            for p in list_files(&d) {
                if is_bak(&p) {
                    baks.insert(key(&target_of_bak(&p)));
                }
            }
        }
        let intact = baks.len() == self.entries.len()
            && self.entries.iter().all(|(k, e)| {
                baks.contains(k) && e.written_sig.is_some() && file_signature(&e.path) == e.written_sig
            })
            && self.added.values().all(|p| p.is_file());
        intact.then_some(steps)
    }

    /// Puts these files back as the game shipped them: originals moved back, added files removed.
    pub fn restore_files(&mut self, keys: &HashSet<String>) -> Result<(), String> {
        for k in keys {
            if let Some(e) = self.entries.get(k).cloned() {
                let bak = bak_of(&e.path);
                if bak.exists() {
                    restore_one(&bak, &e.path).map_err(|err| format!("{}: {err}", e.path.display()))?;
                }
                self.entries.remove(k);
            }
            if let Some(p) = self.added.get(k).cloned() {
                if p.exists() {
                    fs::remove_file(&p).map_err(|err| format!("{}: {err}", p.display()))?;
                }
                self.added.remove(k);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Platform;

    fn fake_install(dir: &Path) -> Install {
        let root = dir.join("rocketleague");
        let cooked = root.join("TAGame").join("CookedPCConsole");
        fs::create_dir_all(&cooked).unwrap();
        fs::create_dir_all(root.join("Binaries").join("Win64")).unwrap();
        fs::write(root.join("Binaries").join("Win64").join("RocketLeague.exe"), b"build-1").unwrap();
        Install {
            platform: Platform::Steam,
            exe: root.join("Binaries").join("Win64").join("RocketLeague.exe"),
            cooked,
            root,
        }
    }

    /// Mimics the engine: the original moves aside once, then the modded file takes its place.
    fn engine_write(target: &Path, data: &[u8]) {
        let bak = bak_of(target);
        if !bak.exists() {
            fs::rename(target, &bak).unwrap();
        }
        fs::write(target, data).unwrap();
    }

    #[test]
    fn records_and_restores_a_swap() {
        let t = tempfile::tempdir().unwrap();
        let inst = fake_install(t.path());
        let pkg = inst.cooked.join("Body_Octane_SF.upk");
        fs::write(&pkg, b"original").unwrap();

        let mut j = Journal::default();
        let snap = Journal::snapshot(&inst);
        engine_write(&pkg, b"modded");
        j.record(&inst, &snap, "swap");
        assert_eq!(j.entries.len(), 1);
        assert_eq!(j.modified_count(&inst), 1);

        let rep = j.restore_all(&inst);
        assert_eq!(rep.restored, vec!["Body_Octane_SF.upk"]);
        assert_eq!(fs::read(&pkg).unwrap(), b"original");
        assert!(!bak_of(&pkg).exists());
        assert_eq!(j.modified_count(&inst), 0);
        assert!(j.entries.is_empty());
    }

    #[test]
    fn update_that_replaced_the_file_keeps_new_version() {
        let t = tempfile::tempdir().unwrap();
        let inst = fake_install(t.path());
        let pkg = inst.cooked.join("Skin_Octane_Flames_SF.upk");
        fs::write(&pkg, b"old original").unwrap();

        let mut j = Journal::default();
        let snap = Journal::snapshot(&inst);
        engine_write(&pkg, b"modded");
        j.record(&inst, &snap, "decal");

        // Game patch: new exe and a new version of this package.
        fs::write(&inst.exe, b"build-2-longer").unwrap();
        fs::write(&pkg, b"new original from patch").unwrap();

        let rep = j.restore_all(&inst);
        assert_eq!(rep.superseded, vec!["Skin_Octane_Flames_SF.upk"]);
        assert_eq!(fs::read(&pkg).unwrap(), b"new original from patch");
        assert!(!bak_of(&pkg).exists());
    }

    #[test]
    fn update_that_left_the_mod_in_place_still_restores() {
        let t = tempfile::tempdir().unwrap();
        let inst = fake_install(t.path());
        let pkg = inst.cooked.join("Wheels_Cristiano_SF.upk");
        fs::write(&pkg, b"original").unwrap();
        let mut j = Journal::default();
        let snap = Journal::snapshot(&inst);
        engine_write(&pkg, b"modded");
        j.record(&inst, &snap, "swap");
        fs::write(&inst.exe, b"build-2-longer").unwrap();

        let rep = j.restore_all(&inst);
        assert_eq!(rep.restored.len(), 1);
        assert_eq!(fs::read(&pkg).unwrap(), b"original");
    }

    #[test]
    fn added_files_are_removed_and_unknown_backups_restored() {
        let t = tempfile::tempdir().unwrap();
        let inst = fake_install(t.path());
        let mut j = Journal::default();
        let snap = Journal::snapshot(&inst);
        let extra = inst.cooked.join("workshop_tex.upk");
        fs::write(&extra, b"extra").unwrap();
        j.record(&inst, &snap, "map");
        assert_eq!(j.added.len(), 1);

        // A backup left by another tool, unknown to the journal.
        let other = inst.cooked.join("Ball_Default_SF.upk");
        fs::write(&other, b"theirs").unwrap();
        fs::write(bak_of(&other), b"pristine").unwrap();
        assert_eq!(j.modified_count(&inst), 2);

        let rep = j.restore_all(&inst);
        assert!(rep.is_clean());
        assert!(!extra.exists());
        assert_eq!(fs::read(&other).unwrap(), b"pristine");
        assert_eq!(j.modified_count(&inst), 0);
    }

    #[test]
    fn interrupted_write_is_repaired_from_backup() {
        let t = tempfile::tempdir().unwrap();
        let inst = fake_install(t.path());
        let pkg = inst.cooked.join("GameInfo_Soccar_SF.upk");
        fs::write(&pkg, b"original").unwrap();
        let mut j = Journal::default();
        let snap = Journal::snapshot(&inst);
        fs::copy(&pkg, bak_of(&pkg)).unwrap();
        fs::write(&pkg, b"half").unwrap(); // crash mid-write
        j.record(&inst, &snap, "ball");
        let rep = j.restore_all(&inst);
        assert_eq!(rep.restored.len(), 1);
        assert_eq!(fs::read(&pkg).unwrap(), b"original");
    }

    #[test]
    fn journal_round_trips_on_disk() {
        let t = tempfile::tempdir().unwrap();
        let inst = fake_install(t.path());
        let pkg = inst.cooked.join("A_SF.upk");
        fs::write(&pkg, b"o").unwrap();
        let mut j = Journal::default();
        let snap = Journal::snapshot(&inst);
        engine_write(&pkg, b"m");
        j.record(&inst, &snap, "x");
        let jf = t.path().join("journal.json");
        j.save_to(&jf).unwrap();
        let back = Journal::load_from(&jf);
        assert_eq!(back.entries.len(), 1);
        assert!(back.entries.values().next().unwrap().written_sig.is_some());
    }

    #[test]
    fn steps_count_until_anything_else_changes_the_folder() {
        let t = tempfile::tempdir().unwrap();
        let inst = fake_install(t.path());
        let a = inst.cooked.join("A_SF.upk");
        let b = inst.cooked.join("B_SF.upk");
        fs::write(&a, b"a").unwrap();
        fs::write(&b, b"b").unwrap();
        let mut j = Journal { in_setup: true, ..Default::default() };
        let snap = Journal::snapshot(&inst);
        engine_write(&a, b"a2");
        j.record(&inst, &snap, "one");
        assert_eq!(j.last_touched, vec![key(&a)]);
        let snap = Journal::snapshot(&inst);
        engine_write(&b, b"b2");
        j.record(&inst, &snap, "two");
        assert_eq!(j.last_touched, vec![key(&b)]);
        j.in_setup = false;
        j.steps = Some(AppliedSteps { base: "x".into(), steps: vec![] });
        assert!(j.current_steps(&inst, "x").is_some());
        assert!(j.current_steps(&inst, "other build").is_none());

        // Putting one file back leaves the other change in place.
        j.restore_files(&HashSet::from([key(&a)])).unwrap();
        assert_eq!(fs::read(&a).unwrap(), b"a");
        assert_eq!(fs::read(&b).unwrap(), b"b2");
        assert!(j.current_steps(&inst, "x").is_some());

        // Something rewrote a changed file: the steps no longer describe the folder.
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(&b, b"changed by someone else").unwrap();
        assert!(j.current_steps(&inst, "x").is_none());

        // A change recorded outside a setup forgets the steps.
        j.record(&inst, &Journal::snapshot(&inst), "other");
        assert!(j.steps.is_none());
    }

    #[test]
    fn old_journals_with_hashes_still_restore() {
        let t = tempfile::tempdir().unwrap();
        let inst = fake_install(t.path());
        let pkg = inst.cooked.join("Old_SF.upk");
        fs::write(&pkg, b"modded").unwrap();
        fs::write(bak_of(&pkg), b"original").unwrap();
        let json = format!(
            r#"{{"entries":{{"{}":{{"path":{:?},"originalSha":"x","writtenSha":"{}","build":"old","label":"swap","at":1}}}},"added":{{}}}}"#,
            key(&pkg).replace('\\', "\\\\"),
            pkg,
            sha256_file(&pkg).unwrap()
        );
        let jf = t.path().join("j.json");
        fs::write(&jf, json).unwrap();
        let mut j = Journal::load_from(&jf);
        assert_eq!(j.entries.len(), 1);
        // The build changed and the file is still ours by its hash: the original comes back.
        assert_eq!(j.restore_all(&inst).restored.len(), 1);
        assert_eq!(fs::read(&pkg).unwrap(), b"original");
    }
}
