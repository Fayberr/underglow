//! Own sounds. A boost or goal explosion can borrow another item's sound, play your own file or
//! stay silent; announcer, crowd and menu soundbanks can play your file or stay silent.
//!
//! Imported files are converted once to the format the game reads and stored by content hash next
//! to the images, so presets can carry them.

use crate::util::{sha256_bytes, write_atomic};
use rl_swapper::studio_builders::{
    build_playable_stereo_wav, decode_user_audio_file, decode_wem_bytes_to_pcm, encode_pcm_to_wwise_wem,
    extract_and_decode_item_or_bnk_preview, inject_custom_sound_into_bnk, inspect_primary_audio_cue, list_bnk_banks,
    mute_bnk_bank, swap_item_audio_only,
};
use rl_swapper::upk_engine::unpack_upk_from_disk;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Longer clips make the soundbanks huge, because every line in a bank gets its own copy.
pub const MAX_SECONDS: f32 = 60.0;
const MAX_IMPORT: u64 = 40 * 1024 * 1024;
const MAX_BANK: u64 = 200 * 1024 * 1024;
pub const FILE_TYPES: [&str; 5] = ["wav", "mp3", "ogg", "flac", "wem"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SoundTarget {
    /// A boost or goal explosion you have equipped.
    Item { item_id: i64 },
    /// An announcer, crowd or menu soundbank, by file name.
    Bank { file: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SoundChange {
    /// Sound like another item, keeping the look.
    Borrow { item_id: i64 },
    /// Play an imported file. `name` is what the file was called, for the UI.
    File { sound: String, name: String },
    Mute,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundOp {
    pub target: SoundTarget,
    pub change: SoundChange,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub id: String,
    pub seconds: f32,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bank {
    pub file: String,
    pub label: String,
    /// "announcer" or "crowd" (crowd, arena ambience and menus).
    pub group: &'static str,
}

fn valid_id(id: &str) -> bool {
    id.len() == 64 && id.chars().all(|c| c.is_ascii_hexdigit())
}

fn path_in(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.wem"))
}

pub fn path(id: &str) -> Result<PathBuf, String> {
    if !valid_id(id) {
        return Err("Unknown sound".into());
    }
    let p = path_in(&crate::paths::assets_dir(), id);
    if !p.is_file() {
        return Err("This sound is missing from Underglow's library. Import it again.".into());
    }
    Ok(p)
}

fn store_in(dir: &Path, wem: &[u8]) -> Result<String, String> {
    let id = sha256_bytes(wem);
    let p = path_in(dir, &id);
    if !p.exists() {
        write_atomic(&p, wem)?;
    }
    Ok(id)
}

fn checked_seconds(seconds: f32) -> Result<f32, String> {
    if seconds > MAX_SECONDS {
        return Err(format!("This sound is {} seconds long. Use one of {} seconds or less.", seconds.round(), MAX_SECONDS));
    }
    Ok(seconds)
}

pub fn import_into(dir: &Path, src: &Path) -> Result<Imported, String> {
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !FILE_TYPES.contains(&ext.as_str()) {
        return Err("Use a WAV, MP3, OGG, FLAC or WEM file".into());
    }
    if fs::metadata(src).map_err(|e| e.to_string())?.len() > MAX_IMPORT {
        return Err("This file is too large. Cut the part you want and import that.".into());
    }
    let (pcm, wem) = decode_user_audio_file(src)?;
    let seconds = checked_seconds(pcm.duration_secs)?;
    let wem = wem.unwrap_or_else(|| encode_pcm_to_wwise_wem(&pcm));
    let name = src.file_stem().and_then(|s| s.to_str()).unwrap_or("My sound").chars().take(60).collect();
    Ok(Imported { id: store_in(dir, &wem)?, seconds, name })
}

pub fn import(src: &Path) -> Result<Imported, String> {
    import_into(&crate::paths::assets_dir(), src)
}

/// Stores a sound that came inside a preset, after checking it really is one.
pub fn import_wem_bytes(wem: &[u8]) -> Result<String, String> {
    checked_seconds(decode_wem_bytes_to_pcm(wem)?.duration_secs)?;
    store_in(&crate::paths::assets_dir(), wem)
}

/// An imported sound as a WAV the app window can play.
pub fn own_wav(id: &str) -> Result<Vec<u8>, String> {
    let wem = fs::read(path(id)?).map_err(|e| e.to_string())?;
    Ok(build_playable_stereo_wav(&decode_wem_bytes_to_pcm(&wem)?))
}

/// The game's current sound for an item package or a soundbank, as a WAV.
pub fn game_wav(cooked: &Path, package: Option<&str>, bank: Option<&str>) -> Result<Vec<u8>, String> {
    let bank = bank.map(|b| known_bank(cooked, b)).transpose()?;
    extract_and_decode_item_or_bnk_preview(cooked, bank.as_ref().map(|b| b.file.as_str()), package, 0).map(|(wav, _, _)| wav)
}

pub fn banks(cooked: &Path) -> Vec<Bank> {
    [("ANNOUNCER", "announcer"), ("CROWD_UI", "crowd")]
        .into_iter()
        .flat_map(|(category, group)| {
            list_bnk_banks(cooked, category).into_iter().map(move |b| Bank { file: b.filename, label: b.label, group })
        })
        .filter(|b| {
            // A bank muted earlier has no sounds left, so its saved original decides.
            let file = cooked.join(&b.file);
            has_sounds(&file) || has_sounds(&crate::journal::bak_of(&file))
        })
        .collect()
}

/// A few banks in the game folder are empty headers with nothing to replace or mute.
/// The sound index sits right after the short bank header, so the start of the file is enough.
fn has_sounds(bank: &Path) -> bool {
    use std::io::Read;
    let mut head = Vec::with_capacity(4096);
    fs::File::open(bank).and_then(|f| f.take(4096).read_to_end(&mut head)).is_ok() && stream_count(&head) > 0
}

/// Only a soundbank that is really in the game folder reaches the engine, never the text of a preset.
fn known_bank(cooked: &Path, file: &str) -> Result<Bank, String> {
    banks(cooked)
        .into_iter()
        .find(|b| b.file.eq_ignore_ascii_case(file))
        .ok_or_else(|| "This soundbank is not in your game folder".to_string())
}

/// The soundbank the item uses right now, which differs from its own after a look swap.
fn bank_of_package(cooked: &Path, package: &str) -> Result<String, String> {
    let (upk, _) = unpack_upk_from_disk(&cooked.join(package))?;
    let cue = inspect_primary_audio_cue(&upk).ok_or("This item has no sound of its own to change")?;
    let wanted = format!("{}.bnk", cue.bank_name.trim_end_matches(".bnk"));
    fs::read_dir(cooked)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .find(|n| n.eq_ignore_ascii_case(&wanted))
        .ok_or_else(|| format!("The game folder has no {wanted}"))
}

/// How many separate sounds a soundbank holds (12 bytes each in its `DIDX` index).
fn stream_count(bank: &[u8]) -> u64 {
    let mut off = 0usize;
    while off + 8 <= bank.len() {
        let size = u32::from_le_bytes([bank[off + 4], bank[off + 5], bank[off + 6], bank[off + 7]]) as usize;
        if &bank[off..off + 4] == b"DIDX" {
            return (size / 12) as u64;
        }
        off = off.saturating_add(8).saturating_add(size);
    }
    0
}

fn play_file(cooked: &Path, bank: &str, sound: &str) -> Result<String, String> {
    let file = path(sound)?;
    let size = fs::metadata(&file).map_err(|e| e.to_string())?.len();
    let streams = stream_count(&fs::read(cooked.join(bank)).map_err(|e| e.to_string())?);
    if streams.saturating_mul(size) > MAX_BANK {
        return Err(format!("This bank holds {streams} sounds, so your clip would make it too large. Use a shorter clip."));
    }
    inject_custom_sound_into_bnk(cooked, bank, &file, None)
}

/// Writes one sound change. `package` looks up an item's file name in the catalog.
pub fn write(cooked: &Path, op: &SoundOp, package: impl Fn(i64) -> Result<String, String>) -> Result<String, String> {
    match (&op.target, &op.change) {
        (SoundTarget::Item { item_id }, SoundChange::Borrow { item_id: donor }) => {
            swap_item_audio_only(cooked, &package(*donor)?, &package(*item_id)?)
        }
        (SoundTarget::Item { item_id }, SoundChange::File { sound, .. }) => {
            play_file(cooked, &bank_of_package(cooked, &package(*item_id)?)?, sound)
        }
        (SoundTarget::Item { item_id }, SoundChange::Mute) => {
            mute_bnk_bank(cooked, &bank_of_package(cooked, &package(*item_id)?)?)
        }
        (SoundTarget::Bank { file }, SoundChange::File { sound, .. }) => play_file(cooked, &known_bank(cooked, file)?.file, sound),
        (SoundTarget::Bank { file }, SoundChange::Mute) => mute_bnk_bank(cooked, &known_bank(cooked, file)?.file),
        (SoundTarget::Bank { .. }, SoundChange::Borrow { .. }) => Err("A soundbank cannot borrow an item's sound".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(samples: usize, rate: u32) -> Vec<u8> {
        let data = (samples * 2) as u32;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + data).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * 2).to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data.to_le_bytes());
        for i in 0..samples {
            v.extend_from_slice(&((i % 200) as i16 * 100).to_le_bytes());
        }
        v
    }

    #[test]
    fn import_converts_and_limits_length() {
        let t = tempfile::tempdir().unwrap();
        let src = t.path().join("Horn.wav");
        fs::write(&src, wav(8000, 8000)).unwrap();
        let got = import_into(t.path(), &src).unwrap();
        assert_eq!(got.name, "Horn");
        assert!((got.seconds - 1.0).abs() < 0.05);
        let stored = fs::read(path_in(t.path(), &got.id)).unwrap();
        assert!((decode_wem_bytes_to_pcm(&stored).unwrap().duration_secs - 1.0).abs() < 0.05);

        fs::write(&src, wav(8000 * 61, 8000)).unwrap();
        assert!(import_into(t.path(), &src).unwrap_err().contains("seconds"));
        assert!(import_into(t.path(), &t.path().join("a.exe")).is_err());
    }

    /// A bank with a header and an index of three sounds.
    fn bank() -> Vec<u8> {
        let mut bank = Vec::new();
        bank.extend_from_slice(b"BKHD");
        bank.extend_from_slice(&4u32.to_le_bytes());
        bank.extend_from_slice(&[0; 4]);
        bank.extend_from_slice(b"DIDX");
        bank.extend_from_slice(&36u32.to_le_bytes());
        bank.extend_from_slice(&[0; 36]);
        bank
    }

    #[test]
    fn counts_sounds_in_a_bank() {
        let bank = bank();
        assert_eq!(stream_count(&bank), 3);
        assert_eq!(stream_count(b"BKHD"), 0);
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("VO_Full.bnk"), &bank).unwrap();
        // An empty bank as found in the game folder: only the header chunk.
        let mut empty = b"BKHD".to_vec();
        empty.extend_from_slice(&40u32.to_le_bytes());
        empty.extend_from_slice(&[0u8; 40]);
        std::fs::write(dir.path().join("SFX_AMB_Empty.bnk"), &empty).unwrap();
        let listed: Vec<String> = banks(dir.path()).into_iter().map(|b| b.file).collect();
        assert_eq!(listed, ["VO_Full.bnk"]);
        // Muted: the bank itself is empty now, but its original is kept next to it.
        std::fs::write(dir.path().join("VO_Full.bnk.bak"), &bank).unwrap();
        std::fs::write(dir.path().join("VO_Full.bnk"), &empty).unwrap();
        assert_eq!(banks(dir.path()).len(), 1);
    }

    #[test]
    fn only_banks_from_the_game_folder() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("VO_Announcer.bnk"), bank()).unwrap();
        fs::write(t.path().join("SFX_Amb_Stadium.bnk"), bank()).unwrap();
        let all = banks(t.path());
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].group, "announcer");
        assert!(known_bank(t.path(), "vo_announcer.bnk").is_ok());
        assert!(known_bank(t.path(), "../VO_Announcer.bnk").is_err());
    }

    #[test]
    fn json_shape_matches_the_app() {
        let op = SoundOp { target: SoundTarget::Item { item_id: 5 }, change: SoundChange::Borrow { item_id: 7 } };
        let json = serde_json::to_value(&op).unwrap();
        assert_eq!(json, serde_json::json!({"target": {"kind": "item", "itemId": 5}, "change": {"kind": "borrow", "itemId": 7}}));
        assert_eq!(serde_json::from_value::<SoundOp>(json).unwrap(), op);
    }
}
