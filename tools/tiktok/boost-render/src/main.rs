//! Renders the boost meter exactly as Underglow's own preview does: the game's HUD pieces, styled by
//! `render_boost_meter_preview`. Reads a list of looks, writes one PNG per entry.
//!
//!     boost-render <cooked dir> <spec.json> <out dir> [size]
//!
//! `spec.json` is a list of `{ "id": "...", "preset": "Solar Gold" | "look": { BoostLook }, "amount": 0 to 100 }`.
//! The built-in presets are also written to `<out dir>/presets.json`.

use std::path::PathBuf;

use rl_swapper::studio_builders::{render_boost_meter_preview, BoostLook, HudStudioConfig};
use serde::Deserialize;

#[derive(Deserialize)]
struct Entry {
    id: String,
    preset: Option<String>,
    look: Option<BoostLook>,
    amount: f32,
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 4 {
        eprintln!("usage: boost-render <cooked dir> <spec.json> <out dir> [size]");
        std::process::exit(2);
    }
    let cooked = PathBuf::from(&a[1]);
    let out = PathBuf::from(&a[3]);
    let size: u32 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(1024);
    std::fs::create_dir_all(&out).unwrap();
    let presets: Vec<HudStudioConfig> = HudStudioConfig::PRESETS.iter().map(|n| HudStudioConfig::preset(n)).collect();
    std::fs::write(out.join("presets.json"), serde_json::to_string_pretty(&presets).unwrap()).unwrap();
    let spec: Vec<Entry> = serde_json::from_str(&std::fs::read_to_string(&a[2]).unwrap()).unwrap();
    let mut done = 0;
    for e in &spec {
        let look = match (&e.look, &e.preset) {
            (Some(l), _) => l.clone(),
            (None, Some(p)) => HudStudioConfig::preset(p).boost,
            _ => panic!("entry {} has neither a look nor a preset", e.id),
        };
        let path = out.join(format!("{}.png", e.id));
        if path.exists() {
            done += 1;
            continue;
        }
        let im = render_boost_meter_preview(&cooked, &look, e.amount / 100.0, size)
            .unwrap_or_else(|| panic!("the boost meter was not found in {}", cooked.display()));
        im.save(&path).unwrap();
        done += 1;
    }
    println!("rendered {done} of {}", spec.len());
}
