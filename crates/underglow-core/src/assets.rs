//! Images used by setups (decals, balls), stored once by content hash so presets can point at them.

use crate::util::{sha256_bytes, write_atomic};
use image::RgbaImage;
use std::path::{Path, PathBuf};

/// Largest side we keep. Rocket League decal and ball textures top out at 2048.
const MAX_SIDE: u32 = 2048;

pub fn path_in(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.png"))
}

pub fn path(id: &str) -> PathBuf {
    path_in(&crate::paths::assets_dir(), id)
}

fn valid_id(id: &str) -> bool {
    id.len() == 64 && id.chars().all(|c| c.is_ascii_hexdigit())
}

/// Decodes any common image format, normalizes it to PNG and stores it. Returns the asset id.
pub fn import_bytes_into(dir: &Path, bytes: &[u8]) -> Result<String, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("Not a readable image: {e}"))?;
    let mut rgba = img.to_rgba8();
    if rgba.width() > MAX_SIDE || rgba.height() > MAX_SIDE {
        let dyn_img = image::DynamicImage::ImageRgba8(rgba);
        rgba = dyn_img
            .resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Lanczos3)
            .to_rgba8();
    }
    let png = encode_png(&rgba)?;
    let id = sha256_bytes(&png);
    let p = path_in(dir, &id);
    if !p.exists() {
        write_atomic(&p, &png)?;
    }
    Ok(id)
}

pub fn import_bytes(bytes: &[u8]) -> Result<String, String> {
    import_bytes_into(&crate::paths::assets_dir(), bytes)
}

pub fn store_image(img: &RgbaImage) -> Result<String, String> {
    import_bytes(&encode_png(img)?)
}

pub fn load(id: &str) -> Result<RgbaImage, String> {
    if !valid_id(id) {
        return Err("Unknown image".into());
    }
    let p = path(id);
    image::open(&p)
        .map(|i| i.to_rgba8())
        .map_err(|_| "This image is missing from Underglow's library. Import it again.".to_string())
}

pub fn read_png(id: &str) -> Result<Vec<u8>, String> {
    if !valid_id(id) {
        return Err("Unknown image".into());
    }
    std::fs::read(path(id)).map_err(|e| e.to_string())
}

pub fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_image_same_id() {
        let t = tempfile::tempdir().unwrap();
        let img = RgbaImage::from_pixel(4, 4, image::Rgba([10, 20, 30, 255]));
        let png = encode_png(&img).unwrap();
        let a = import_bytes_into(t.path(), &png).unwrap();
        let b = import_bytes_into(t.path(), &png).unwrap();
        assert_eq!(a, b);
        assert!(valid_id(&a));
        assert!(path_in(t.path(), &a).is_file());
        assert!(import_bytes_into(t.path(), b"not an image").is_err());
    }
}
