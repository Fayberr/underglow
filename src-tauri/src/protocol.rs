//! `ug://` serves images to the UI: item icons from the game files, imported decal and ball
//! images, Workshop thumbnails and AlphaConsole pack previews.
//!
//! Paths: `icon/<itemId>`, `asset/<sha256>`, `lthumb/<mapId>`, `wthumb/<url>`, `acprev/<pack>`.

use crate::AppState;
use tauri::http::{Request, Response};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};
use underglow_core::ac_imports;
use underglow_core::alphaconsole;
use underglow_core::assets;
use underglow_core::paths;
use underglow_core::rl_swapper::workshop::{fetch_or_cache_thumb, find_library_map_by_id_or_slug, get_workshop_library_dir};

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn png(img: &image::RgbaImage) -> Option<Vec<u8>> {
    assets::encode_png(img).ok()
}

fn content_type(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        "image/jpeg"
    } else {
        "image/png"
    }
}

fn serve<R: Runtime>(app: &tauri::AppHandle<R>, path: &str) -> Option<Vec<u8>> {
    let (kind, rest) = path.split_once('/')?;
    let st = app.state::<AppState>();
    match kind {
        "icon" => {
            let id: i64 = rest.parse().ok()?;
            let cat = st.catalog();
            let item = cat.items.iter().find(|i| i.id == id)?;
            let cooked = st.install().map(|i| i.cooked).unwrap_or_default();
            let (img, _) = st.icons.get_icon_sync(&cooked, item, st.online_icons());
            png(&img)
        }
        "asset" => assets::read_png(rest).ok(),
        "lthumb" => {
            let e = find_library_map_by_id_or_slug(rest)?;
            let rel = underglow_core::util::safe_relative(e.thumb_file_rel.as_deref()?)?;
            std::fs::read(get_workshop_library_dir().join(rel)).ok()
        }
        "wthumb" => {
            if !(rest.starts_with("https://") || rest.starts_with("http://")) {
                return None;
            }
            png(&fetch_or_cache_thumb(rest)?)
        }
        "acprev" => {
            let active = alphaconsole::decal_root()?;
            let pack = alphaconsole::list_in(&active, &paths::parked_ac_dir()).into_iter().find(|p| p.name == rest)?;
            std::fs::read(pack.preview?).ok()
        }
        // ── AlphaConsole custom car & boost meter imports ──
        "accarprev" => ac_imports::read_car_preview(rest),
        "acboostprev" => ac_imports::read_boost_preview(rest),
        _ => None,
    }
}

pub fn handle<R: Runtime>(ctx: UriSchemeContext<'_, R>, req: Request<Vec<u8>>, responder: UriSchemeResponder) {
    let app = ctx.app_handle().clone();
    let path = percent_decode(req.uri().path().trim_start_matches('/'));
    std::thread::spawn(move || {
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| serve(&app, &path))).ok().flatten();
        let resp = match res {
            Some(bytes) => Response::builder()
                .status(200)
                .header("Content-Type", content_type(&bytes))
                .header("Cache-Control", "max-age=86400")
                .header("Access-Control-Allow-Origin", "*")
                .body(bytes),
            None => Response::builder().status(404).body(Vec::new()),
        };
        responder.respond(resp.unwrap_or_else(|_| Response::new(Vec::new())));
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn decodes() {
        assert_eq!(super::percent_decode("wthumb%2Fhttps%3A%2F%2Fa.b%2Fc%20d.png"), "wthumb/https://a.b/c d.png");
        assert_eq!(super::percent_decode("bad%2"), "bad%2");
        assert_eq!(super::percent_decode("%"), "%");
    }
}
