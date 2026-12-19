//! AlphaConsole custom 3D car pack parser, validator, preview extractor, and file-based stager.
//!
//! Real AlphaConsole custom car packs (`https://alphaconsole.io/browse?advanced=true&models=customcar`)
//! contain one or more `.json` config files alongside cooked, uncompressed, unencrypted UE3/UDK
//! `.upk` packages (`tag = 0x9E2A83C1`, `file_version = 867/868`, `licensee_version = 0`):
//! ```json
//! {
//!   "AE86": {
//!     "MeshPath": "AE86.ae86_SK",
//!     "BodyId": 22,
//!     "SuspensionStiffnessScale": 3.0,
//!     "ChassisMaterialIndex": 1,
//!     "SkinMaterialIndex": 0,
//!     "HideWheels": false,
//!     "HideTrails": false,
//!     "WheelScale": { "Front": 0.8, "Back": 0.8 }
//!   }
//! }
//! ```
//! `WheelScale` may also be a single number (e.g. `1.0`, `0.53`), and keys are case-insensitive
//! (`BodyID`/`BodyId`, `WheelScale`/`Wheelscale`).
//!
//! Compatibility note: Rocket League's native `Body_*_SF.upk` files are AES-encrypted,
//! zlib-compressed `licensee >= 32` packages containing `ProductAsset_Body_TA`, whereas
//! AlphaConsole custom cars are unencrypted UDK (`licensee = 0`) map packages loaded at runtime
//! by AlphaConsole's `DynamicLoadObject` hook. We therefore never overwrite `Body_*_SF.upk` with
//! an incompatible UDK package; instead we stage the validated `.upk` into
//! `<CookedPCConsole>/mods/CustomCars/` and emit a target-body-remapped `.json` manifest so
//! the equipped owned body's normal hitbox and gameplay remain completely untouched.

use super::texture2d::decode_pixel_bytes;
use crate::upk_engine::{
    read_fstring_at, read_i32_le, read_u32_le, PACKAGE_FILE_TAG,
};
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Unreal `PKG_Compressed` package flag (bit 17 / `0x0002_0000` in UE3 is `PKG_ServerSideOnly`;
/// `0x0200_0000` is `PKG_StoreCompressed`).
const PKG_STORE_COMPRESSED: u32 = 0x0200_0000;

/// Maximum single UPK size we will inspect in memory (256 MiB).
const MAX_UPK_BYTES: u64 = 256 * 1024 * 1024;
/// Maximum table counts to guard against malformed/corrupt headers.
const MAX_TABLE_ENTRIES: usize = 250_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcWheelScale {
    pub front: f32,
    pub back: f32,
}

impl AcWheelScale {
    pub fn uniform(v: f32) -> Self {
        Self { front: v, back: v }
    }
}

/// One car definition parsed from an AlphaConsole custom car `.json` file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcCustomCarEntry {
    pub name: String,
    pub mesh_path: String,
    pub body_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_wheels: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_trails: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wheel_scale: Option<AcWheelScale>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suspension_stiffness_scale: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chassis_material_index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin_material_index: Option<i32>,
    /// Original JSON filename relative to the pack root.
    #[serde(default)]
    pub json_file: String,
}

impl AcCustomCarEntry {
    /// Returns `(package_stem, object_name)` split from `MeshPath` (`"Pkg.Obj"`).
    pub fn split_mesh_path(&self) -> Option<(&str, &str)> {
        let (pkg, obj) = self.mesh_path.trim().split_once('.')?;
        let pkg = pkg.trim();
        let obj = obj.trim();
        if pkg.is_empty() || obj.is_empty() {
            return None;
        }
        Some((pkg, obj))
    }

    /// Serializes this entry in AlphaConsole's expected JSON format, remapped to `target_body_id`.
    pub fn to_alphaconsole_json(&self, target_body_id: i64, mesh_path_override: Option<&str>) -> serde_json::Value {
        let mut obj = serde_json::Map::new();
        obj.insert(
            "MeshPath".into(),
            serde_json::Value::String(mesh_path_override.unwrap_or(&self.mesh_path).to_string()),
        );
        obj.insert("BodyID".into(), serde_json::Value::Number(target_body_id.into()));
        if let Some(v) = self.hide_wheels {
            obj.insert("HideWheels".into(), serde_json::Value::Bool(v));
        }
        if let Some(v) = self.hide_trails {
            obj.insert("HideTrails".into(), serde_json::Value::Bool(v));
        }
        if let Some(ws) = &self.wheel_scale {
            if (ws.front - ws.back).abs() < 1e-4 {
                if let Some(n) = serde_json::Number::from_f64(ws.front as f64) {
                    obj.insert("WheelScale".into(), serde_json::Value::Number(n));
                }
            } else {
                let mut wobj = serde_json::Map::new();
                if let Some(n) = serde_json::Number::from_f64(ws.front as f64) {
                    wobj.insert("Front".into(), serde_json::Value::Number(n));
                }
                if let Some(n) = serde_json::Number::from_f64(ws.back as f64) {
                    wobj.insert("Back".into(), serde_json::Value::Number(n));
                }
                obj.insert("WheelScale".into(), serde_json::Value::Object(wobj));
            }
        }
        if let Some(s) = self.suspension_stiffness_scale {
            if let Some(n) = serde_json::Number::from_f64(s as f64) {
                obj.insert("SuspensionStiffnessScale".into(), serde_json::Value::Number(n));
            }
        }
        if let Some(i) = self.chassis_material_index {
            obj.insert("ChassisMaterialIndex".into(), serde_json::Value::Number(i.into()));
        }
        if let Some(i) = self.skin_material_index {
            obj.insert("SkinMaterialIndex".into(), serde_json::Value::Number(i.into()));
        }
        let mut root = serde_json::Map::new();
        root.insert(self.name.clone(), serde_json::Value::Object(obj));
        serde_json::Value::Object(root)
    }
}

/// Summary metadata parsed from an uncompressed UDK/UE3 `.upk` file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UdkCarUpkInfo {
    pub file_version: u16,
    pub licensee_version: u16,
    pub package_flags: u32,
    pub total_header_size: u32,
    pub name_count: usize,
    pub import_count: usize,
    pub export_count: usize,
    pub skeletal_meshes: Vec<String>,
    pub sockets: Vec<String>,
    pub materials: Vec<String>,
    pub textures: Vec<String>,
    pub external_packages: Vec<String>,
}

#[derive(Debug, Clone)]
struct UdkName {
    name: String,
}

#[derive(Debug, Clone)]
struct UdkImport {
    class_name: String,
    object_name: String,
}

#[derive(Debug, Clone)]
struct UdkExport {
    class_name: String,
    object_name: String,
    serial_size: usize,
    serial_offset: usize,
}

struct ParsedUdkUpk<'a> {
    bytes: &'a [u8],
    info: UdkCarUpkInfo,
    names: Vec<UdkName>,
    exports: Vec<UdkExport>,
}

fn get_ci<'a>(obj: &'a serde_json::Map<String, serde_json::Value>, key: &str) -> Option<&'a serde_json::Value> {
    obj.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
}

fn parse_wheel_scale(v: &serde_json::Value) -> Option<AcWheelScale> {
    if let Some(f) = v.as_f64() {
        if f.is_finite() && f > 0.0 && f <= 10.0 {
            return Some(AcWheelScale::uniform(f as f32));
        }
        return None;
    }
    if let Some(o) = v.as_object() {
        let front = get_ci(o, "Front").and_then(|x| x.as_f64()).filter(|x| x.is_finite() && *x > 0.0 && *x <= 10.0)?;
        let back = get_ci(o, "Back").and_then(|x| x.as_f64()).filter(|x| x.is_finite() && *x > 0.0 && *x <= 10.0)?;
        return Some(AcWheelScale { front: front as f32, back: back as f32 });
    }
    None
}

/// Parses one AlphaConsole custom car `.json` document.
/// Only objects containing a valid `"MeshPath": "Pkg.Obj"` string are returned.
pub fn parse_ac_car_json(text: &str, json_file: &str) -> Result<Vec<AcCustomCarEntry>, String> {
    let trimmed = text.trim_start_matches('\u{feff}');
    let root: serde_json::Value =
        serde_json::from_str(trimmed).map_err(|e| format!("Invalid JSON in {json_file}: {e}"))?;
    let Some(map) = root.as_object() else {
        return Err(format!("{json_file}: expected a top-level JSON object"));
    };
    let mut out = Vec::new();
    for (name, val) in map {
        let Some(obj) = val.as_object() else { continue };
        let Some(mesh_path) = get_ci(obj, "MeshPath").and_then(|v| v.as_str()).map(str::trim) else {
            continue;
        };
        if mesh_path.is_empty() || !mesh_path.contains('.') {
            return Err(format!("{json_file}: entry '{name}' has invalid MeshPath '{mesh_path}' (expected 'Package.MeshObject')"));
        }
        let body_id = get_ci(obj, "BodyID").and_then(|v| v.as_i64());
        let hide_wheels = get_ci(obj, "HideWheels").and_then(|v| v.as_bool());
        let hide_trails = get_ci(obj, "HideTrails").and_then(|v| v.as_bool());
        let wheel_scale = get_ci(obj, "WheelScale").and_then(parse_wheel_scale);
        let suspension_stiffness_scale = get_ci(obj, "SuspensionStiffnessScale")
            .and_then(|v| v.as_f64())
            .filter(|x| x.is_finite() && *x > 0.0 && *x <= 100.0)
            .map(|x| x as f32);
        let chassis_material_index = get_ci(obj, "ChassisMaterialIndex")
            .and_then(|v| v.as_i64())
            .and_then(|v| i32::try_from(v).ok());
        let skin_material_index = get_ci(obj, "SkinMaterialIndex")
            .and_then(|v| v.as_i64())
            .and_then(|v| i32::try_from(v).ok());

        out.push(AcCustomCarEntry {
            name: name.trim().to_string(),
            mesh_path: mesh_path.to_string(),
            body_id,
            hide_wheels,
            hide_trails,
            wheel_scale,
            suspension_stiffness_scale,
            chassis_material_index,
            skin_material_index,
            json_file: json_file.to_string(),
        });
    }
    Ok(out)
}

fn resolve_udk_name(names: &[UdkName], idx: i32, num: i32) -> String {
    if idx < 0 || (idx as usize) >= names.len() {
        return String::new();
    }
    let base = &names[idx as usize].name;
    if num > 0 {
        format!("{base}_{}", num - 1)
    } else {
        base.clone()
    }
}

fn parse_udk_upk_internal(bytes: &[u8]) -> Result<ParsedUdkUpk<'_>, String> {
    if bytes.len() < 64 {
        return Err("UPK file is too small to contain a valid UE3 header".into());
    }
    if bytes.len() as u64 > MAX_UPK_BYTES {
        return Err("UPK file exceeds maximum allowed size (256 MB)".into());
    }
    let tag = read_u32_le(bytes, 0);
    if tag != PACKAGE_FILE_TAG {
        return Err(format!("Not a valid UE3 UPK file (magic 0x{tag:08X}, expected 0x{PACKAGE_FILE_TAG:08X})"));
    }
    let file_version = u16::from_le_bytes([bytes[4], bytes[5]]);
    let licensee_version = u16::from_le_bytes([bytes[6], bytes[7]]);
    let total_header_size = read_u32_le(bytes, 8);
    let folder_len = read_i32_le(bytes, 12);
    if folder_len < 0 || folder_len > 1024 {
        return Err("UPK has an invalid folder name length in header".into());
    }
    let pos = 16usize + (folder_len as usize);
    if pos + 32 > bytes.len() {
        return Err("UPK header is truncated".into());
    }
    let package_flags = read_u32_le(bytes, pos);
    if (package_flags & PKG_STORE_COMPRESSED) != 0 {
        return Err("Compressed UPK custom car packages are not supported directly (expected uncompressed UDK UPK)".into());
    }
    let name_count = read_u32_le(bytes, pos + 4) as usize;
    let name_offset = read_u32_le(bytes, pos + 8) as usize;
    let export_count = read_u32_le(bytes, pos + 12) as usize;
    let export_offset = read_u32_le(bytes, pos + 16) as usize;
    let import_count = read_u32_le(bytes, pos + 20) as usize;
    let import_offset = read_u32_le(bytes, pos + 24) as usize;

    if name_count > MAX_TABLE_ENTRIES || export_count > MAX_TABLE_ENTRIES || import_count > MAX_TABLE_ENTRIES {
        return Err("UPK header table count exceeds safety limit".into());
    }
    if name_offset >= bytes.len() || export_offset >= bytes.len() || import_offset >= bytes.len() {
        return Err("UPK header table offsets are out of bounds".into());
    }
    if (total_header_size as usize) > bytes.len() {
        return Err("UPK total header size exceeds file size".into());
    }

    // Parse NameTable (unencrypted UDK layout: FString + uint64 flags).
    let mut names = Vec::with_capacity(name_count);
    let mut np = name_offset;
    for _ in 0..name_count {
        let Some((s, next_p)) = read_fstring_at(bytes, np) else {
            return Err("UPK NameTable is corrupt or encrypted (expected unencrypted UDK UPK)".into());
        };
        if next_p + 8 > bytes.len() {
            return Err("UPK NameTable entry flags are truncated".into());
        }
        names.push(UdkName { name: s });
        np = next_p + 8;
    }

    // Parse ImportTable (28 bytes per entry).
    let mut imports = Vec::with_capacity(import_count);
    let mut ip = import_offset;
    for _ in 0..import_count {
        if ip + 28 > bytes.len() {
            return Err("UPK ImportTable is truncated".into());
        }
        let class_name = resolve_udk_name(&names, read_i32_le(bytes, ip + 8), read_i32_le(bytes, ip + 12));
        let object_name = resolve_udk_name(&names, read_i32_le(bytes, ip + 20), read_i32_le(bytes, ip + 24));
        imports.push(UdkImport { class_name, object_name });
        ip += 28;
    }

    // Parse ExportTable (UE3 v867/868 layout: 48 bytes + net_count*4 + 16-byte GUID + 4-byte flags).
    let mut exports = Vec::with_capacity(export_count);
    let mut ep = export_offset;
    let mut skeletal_meshes = Vec::new();
    let mut sockets = Vec::new();
    let mut materials = Vec::new();
    let mut textures = Vec::new();

    for _ in 0..export_count {
        if ep + 48 > bytes.len() {
            return Err("UPK ExportTable is truncated".into());
        }
        let class_idx = read_i32_le(bytes, ep);
        let obj_name = resolve_udk_name(&names, read_i32_le(bytes, ep + 12), read_i32_le(bytes, ep + 16));
        let serial_size_i = read_i32_le(bytes, ep + 32);
        let serial_offset_i = read_i32_le(bytes, ep + 36);
        let net_cnt = read_i32_le(bytes, ep + 44);
        if net_cnt < 0 || net_cnt > 4096 {
            return Err("UPK ExportTable net object count is invalid".into());
        }
        let entry_len = 48usize
            .saturating_add((net_cnt as usize).saturating_mul(4))
            .saturating_add(16)
            .saturating_add(4);
        if ep + entry_len > bytes.len() {
            return Err("UPK ExportTable entry exceeds file bounds".into());
        }
        if serial_size_i < 0 || serial_offset_i < 0 {
            return Err("UPK ExportTable contains negative serial bounds".into());
        }
        let serial_size = serial_size_i as usize;
        let serial_offset = serial_offset_i as usize;
        if serial_offset.saturating_add(serial_size) > bytes.len() {
            return Err(format!("UPK export '{obj_name}' serial range exceeds file size"));
        }

        let class_name = if class_idx == 0 {
            "Class".to_string()
        } else if class_idx < 0 {
            imports
                .get((-class_idx - 1) as usize)
                .map(|i| i.object_name.clone())
                .unwrap_or_default()
        } else {
            format!("Export#{class_idx}")
        };

        match class_name.as_str() {
            "SkeletalMesh" => skeletal_meshes.push(obj_name.clone()),
            "SkeletalMeshSocket" => sockets.push(obj_name.clone()),
            "Material" | "MaterialInstanceConstant" | "MaterialInstance" => materials.push(obj_name.clone()),
            "Texture2D" => textures.push(obj_name.clone()),
            _ => {}
        }

        exports.push(UdkExport {
            class_name,
            object_name: obj_name,
            serial_size,
            serial_offset,
        });
        ep += entry_len;
    }

    let mut ext_pkgs = BTreeSet::new();
    for imp in &imports {
        if imp.class_name == "Package" && !imp.object_name.is_empty() {
            ext_pkgs.insert(imp.object_name.clone());
        }
    }

    let info = UdkCarUpkInfo {
        file_version,
        licensee_version,
        package_flags,
        total_header_size,
        name_count,
        import_count,
        export_count,
        skeletal_meshes,
        sockets,
        materials,
        textures,
        external_packages: ext_pkgs.into_iter().collect(),
    };

    Ok(ParsedUdkUpk { bytes, info, names, exports })
}

/// Validates and summarizes an uncompressed AlphaConsole custom car `.upk` from raw bytes.
pub fn inspect_udk_car_upk_bytes(bytes: &[u8]) -> Result<UdkCarUpkInfo, String> {
    parse_udk_upk_internal(bytes).map(|p| p.info)
}

/// Validates and summarizes an uncompressed AlphaConsole custom car `.upk` on disk.
pub fn inspect_udk_car_upk(path: &Path) -> Result<UdkCarUpkInfo, String> {
    let meta = fs::metadata(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    if meta.len() > MAX_UPK_BYTES {
        return Err("UPK file exceeds maximum allowed size (256 MB)".into());
    }
    let bytes = fs::read(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    inspect_udk_car_upk_bytes(&bytes)
}

/// Parses a minimal UE3 property stream against a UDK NameTable to read `Format`, `SizeX`, `SizeY`, and `props_end`.
fn parse_udk_tex2d_props(names: &[UdkName], slice: &[u8]) -> Option<(usize, String, u32, u32)> {
    let limit = slice.len().min(64);
    for st in (0..limit).step_by(4) {
        let mut p = st;
        let mut ok = false;
        let mut fmt = String::from("PF_DXT5");
        let mut sx = 0u32;
        let mut sy = 0u32;
        let mut count = 0usize;
        for _ in 0..64 {
            if p + 8 > slice.len() {
                break;
            }
            let n_idx = read_i32_le(slice, p);
            let n_num = read_i32_le(slice, p + 4);
            if n_idx < 0 || (n_idx as usize) >= names.len() {
                break;
            }
            let prop_name = resolve_udk_name(names, n_idx, n_num);
            if prop_name == "None" {
                ok = count > 0;
                p += 8;
                break;
            }
            if p + 24 > slice.len() {
                break;
            }
            let t_idx = read_i32_le(slice, p + 8);
            let size = read_i32_le(slice, p + 16);
            if t_idx < 0 || (t_idx as usize) >= names.len() || size < 0 {
                break;
            }
            let type_name = &names[t_idx as usize].name;
            let mut val_off = p + 24;
            match type_name.as_str() {
                "StructProperty" | "ByteProperty" => val_off += 8,
                "BoolProperty" => val_off += 4,
                _ => {}
            }
            let sz = size as usize;
            if val_off.saturating_add(sz) > slice.len() {
                break;
            }
            if prop_name == "Format" && sz >= 8 {
                fmt = resolve_udk_name(names, read_i32_le(slice, val_off), read_i32_le(slice, val_off + 4));
            } else if prop_name == "SizeX" && sz == 4 {
                sx = read_u32_le(slice, val_off);
            } else if prop_name == "SizeY" && sz == 4 {
                sy = read_u32_le(slice, val_off);
            }
            p = val_off + sz;
            count += 1;
        }
        if ok && (sx > 0 || sy > 0) {
            return Some((p, fmt, sx, sy));
        }
    }
    None
}

fn try_decode_udk_texture(parsed: &ParsedUdkUpk<'_>, exp: &UdkExport) -> Option<RgbaImage> {
    let slice = parsed.bytes.get(exp.serial_offset..exp.serial_offset + exp.serial_size)?;
    let (props_end, fmt, _sx, _sy) = parse_udk_tex2d_props(&parsed.names, slice)?;
    // Skip SourceArt FByteBulkData (12 bytes empty or 16+bytes inline) and locate Mips array.
    let search_end = props_end.saturating_add(48).min(slice.len().saturating_sub(24));
    let mut mip_arr = None;
    for off in (props_end..search_end).step_by(4) {
        let cnt = read_i32_le(slice, off);
        if (1..=16).contains(&cnt) {
            let mf = read_u32_le(slice, off + 4);
            let mu = read_i32_le(slice, off + 8);
            let md = read_i32_le(slice, off + 12);
            if mu > 0 && mu <= 67_108_864 && (mf & 0x11) == 0 && md == mu {
                mip_arr = Some((off, cnt as usize));
                break;
            }
        }
    }
    let (mip_off, mcnt) = mip_arr?;
    let mut cur = mip_off + 4;
    let mut best: Option<(u32, u32, &[u8])> = None;
    for _ in 0..mcnt {
        if cur + 20 > slice.len() {
            break;
        }
        let mf = read_u32_le(slice, cur);
        let md_i = read_i32_le(slice, cur + 8);
        if (mf & 0x11) != 0 || md_i <= 0 {
            break;
        }
        let md = md_i as usize;
        // UDK v868 uncompressed inline mip header is 16 bytes (flags, elem, disk, offset_in_file)
        // or 12 bytes in cooked RL inline format. Support both by checking trailing (w, h).
        let hdr_sz = if cur + 16 + md + 8 <= slice.len() {
            let w16 = read_u32_le(slice, cur + 16 + md);
            let h16 = read_u32_le(slice, cur + 16 + md + 4);
            if (4..=4096).contains(&w16) && (4..=4096).contains(&h16) && w16.is_power_of_two() && h16.is_power_of_two() {
                16
            } else {
                12
            }
        } else {
            12
        };
        if cur + hdr_sz + md + 8 > slice.len() {
            break;
        }
        let pix = &slice[cur + hdr_sz..cur + hdr_sz + md];
        let mw = read_u32_le(slice, cur + hdr_sz + md);
        let mh = read_u32_le(slice, cur + hdr_sz + md + 4);
        if (4..=4096).contains(&mw) && (4..=4096).contains(&mh) {
            if best.map_or(true, |b| mw * mh > b.0 * b.1 && mw <= 1024 && mh <= 1024) {
                best = Some((mw, mh, pix));
            } else if best.is_none() {
                best = Some((mw, mh, pix));
            }
        }
        cur += hdr_sz + md + 8;
    }
    let (w, h, pix) = best?;
    decode_pixel_bytes(w, h, &fmt, pix)
}

/// Extracts a best-effort preview texture from an uncompressed AlphaConsole custom car `.upk`.
/// Prefers diffuse/skin/albedo textures and skips normal/bump/mask maps.
pub fn extract_udk_car_preview_bytes(bytes: &[u8]) -> Option<RgbaImage> {
    let parsed = parse_udk_upk_internal(bytes).ok()?;
    let mut candidates: Vec<(i32, &UdkExport)> = parsed
        .exports
        .iter()
        .filter(|e| e.class_name == "Texture2D" && e.serial_size > 256)
        .map(|e| {
            let low = e.object_name.to_lowercase();
            let score = if low.contains("mask") || low.contains("nrm") || low.contains("normal") || low.contains("bump") || low.contains("ao") {
                -10
            } else if low.contains("diffuse") || low.contains("skin") || low.contains("alb") {
                100
            } else {
                20
            };
            (score, e)
        })
        .collect();
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.serial_size.cmp(&a.1.serial_size)));
    for (_, exp) in candidates.into_iter().take(6) {
        if let Some(im) = try_decode_udk_texture(&parsed, exp) {
            return Some(im);
        }
    }
    None
}

/// Stages a validated AlphaConsole custom car `.upk` into `<cooked_dir>/mods/CustomCars/<file_name>`
/// and returns the path of the staged file.
///
/// The equipped owned body's `Body_*_SF.upk` is never modified or overwritten, preserving the
/// body's normal hitbox and preventing crashes from UDK-vs-RL licensee mismatches.
pub fn stage_ac_custom_car_upk(
    cooked_dir: &Path,
    source_upk: &Path,
    staged_file_name: &str,
) -> Result<PathBuf, String> {
    if !source_upk.is_file() {
        return Err(format!("Custom car UPK is missing: {}", source_upk.display()));
    }
    let _info = inspect_udk_car_upk(source_upk)?;
    let safe_file = Path::new(staged_file_name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && !s.contains(['/', '\\']) && s.to_ascii_lowercase().ends_with(".upk"))
        .ok_or_else(|| "Invalid staged custom car filename".to_string())?;
    let mods_dir = cooked_dir.join("mods").join("CustomCars");
    fs::create_dir_all(&mods_dir).map_err(|e| format!("Could not create {}: {e}", mods_dir.display()))?;
    let dest = mods_dir.join(safe_file);
    let data = fs::read(source_upk).map_err(|e| format!("Could not read {}: {e}", source_upk.display()))?;
    let tmp = dest.with_extension("upk.tmp-write");
    fs::write(&tmp, &data).map_err(|e| format!("Could not write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, &dest).map_err(|e| format!("Could not replace {}: {e}", dest.display()))?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_synthetic_udk_upk(mesh_name: &str, tex_name: Option<&str>) -> Vec<u8> {
        let mut names = vec![
            "None".to_string(),
            "Class".to_string(),
            "SkeletalMesh".to_string(),
            "MaterialInstanceConstant".to_string(),
            "Texture2D".to_string(),
            "Package".to_string(),
            "Engine".to_string(),
            mesh_name.to_string(),
            "Body_MAT".to_string(),
        ];
        if let Some(t) = tex_name {
            names.push(t.to_string());
        }

        // Build NameTable
        let mut name_table = Vec::new();
        for n in &names {
            let mut b = n.as_bytes().to_vec();
            b.push(0);
            name_table.extend_from_slice(&(b.len() as i32).to_le_bytes());
            name_table.extend_from_slice(&b);
            name_table.extend_from_slice(&0u64.to_le_bytes());
        }

        let name_idx = |s: &str| names.iter().position(|x| x == s).unwrap() as i32;

        // ImportTable: Package Engine, Class SkeletalMesh, Class MaterialInstanceConstant, Class Texture2D
        let imports_spec = [
            ("Package", "Engine"),
            ("Class", "SkeletalMesh"),
            ("Class", "MaterialInstanceConstant"),
            ("Class", "Texture2D"),
        ];
        let mut import_table = Vec::new();
        for (cls, obj) in imports_spec {
            import_table.extend_from_slice(&0i32.to_le_bytes()); // ClassPackage
            import_table.extend_from_slice(&0i32.to_le_bytes());
            import_table.extend_from_slice(&name_idx(cls).to_le_bytes());
            import_table.extend_from_slice(&0i32.to_le_bytes());
            import_table.extend_from_slice(&0i32.to_le_bytes()); // Outer
            import_table.extend_from_slice(&name_idx(obj).to_le_bytes());
            import_table.extend_from_slice(&0i32.to_le_bytes());
        }

        let mut serial_blobs: Vec<(i32, i32, Vec<u8>)> = vec![
            (-2, name_idx(mesh_name), vec![1, 2, 3, 4]),
            (-3, name_idx("Body_MAT"), vec![5, 6, 7, 8]),
        ];
        if let Some(t) = tex_name {
            serial_blobs.push((-4, name_idx(t), vec![9, 10, 11, 12]));
        }

        let name_offset = 129u32;
        let import_offset = name_offset + name_table.len() as u32;
        let export_offset = import_offset + import_table.len() as u32;
        let export_entry_sz = 48 + 16 + 4;
        let total_header_size = export_offset + (serial_blobs.len() * export_entry_sz) as u32;

        let mut export_table = Vec::new();
        let mut serial_data = Vec::new();
        for (cls_i, obj_i, blob) in &serial_blobs {
            let off = total_header_size as usize + serial_data.len();
            export_table.extend_from_slice(&cls_i.to_le_bytes());
            export_table.extend_from_slice(&0i32.to_le_bytes()); // Super
            export_table.extend_from_slice(&0i32.to_le_bytes()); // Outer
            export_table.extend_from_slice(&obj_i.to_le_bytes());
            export_table.extend_from_slice(&0i32.to_le_bytes()); // ObjectName number
            export_table.extend_from_slice(&0i32.to_le_bytes()); // Archetype
            export_table.extend_from_slice(&0u64.to_le_bytes()); // ObjectFlags
            export_table.extend_from_slice(&(blob.len() as i32).to_le_bytes()); // SerialSize @32
            export_table.extend_from_slice(&(off as i32).to_le_bytes()); // SerialOffset @36
            export_table.extend_from_slice(&0i32.to_le_bytes()); // ExportFlags @40
            export_table.extend_from_slice(&0i32.to_le_bytes()); // NetObjectCount @44
            export_table.extend_from_slice(&[0u8; 16]); // GUID
            export_table.extend_from_slice(&0u32.to_le_bytes()); // PackageFlags
            serial_data.extend_from_slice(blob);
        }

        let mut out = vec![0u8; name_offset as usize];
        out[0..4].copy_from_slice(&PACKAGE_FILE_TAG.to_le_bytes());
        out[4..6].copy_from_slice(&868u16.to_le_bytes());
        out[6..8].copy_from_slice(&0u16.to_le_bytes());
        out[8..12].copy_from_slice(&total_header_size.to_le_bytes());
        out[12..16].copy_from_slice(&5i32.to_le_bytes()); // "None\0"
        out[16..21].copy_from_slice(b"None\0");
        out[21..25].copy_from_slice(&0x0002_0001u32.to_le_bytes());
        out[25..29].copy_from_slice(&(names.len() as u32).to_le_bytes());
        out[29..33].copy_from_slice(&name_offset.to_le_bytes());
        out[33..37].copy_from_slice(&(serial_blobs.len() as u32).to_le_bytes());
        out[37..41].copy_from_slice(&export_offset.to_le_bytes());
        out[41..45].copy_from_slice(&(imports_spec.len() as u32).to_le_bytes());
        out[45..49].copy_from_slice(&import_offset.to_le_bytes());
        out.extend_from_slice(&name_table);
        out.extend_from_slice(&import_table);
        out.extend_from_slice(&export_table);
        out.extend_from_slice(&serial_data);
        out
    }

    #[test]
    fn parses_real_world_car_json_variants() {
        let ae86 = r#"{
            "AE86": {
                "MeshPath": "AE86.ae86_SK",
                "BodyId": 22,
                "SuspensionStiffnessScale": 3.0,
                "ChassisMaterialIndex": 1,
                "SkinMaterialIndex": 0,
                "WheelScale": { "Front": 0.8, "Back": 0.8 }
            }
        }"#;
        let parsed = parse_ac_car_json(ae86, "AE86.json").unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].body_id, Some(22));
        assert_eq!(parsed[0].split_mesh_path(), Some(("AE86", "ae86_SK")));
        assert_eq!(parsed[0].wheel_scale, Some(AcWheelScale { front: 0.8, back: 0.8 }));

        let homer = r#"{
            "Homer": {
                "MeshPath": "homer30.homercar30",
                "BodyID": 403,
                "HideWheels": true,
                "HideTrails": false,
                "Wheelscale": 0.53
            }
        }"#;
        let p2 = parse_ac_car_json(homer, "Homer30.json").unwrap();
        assert_eq!(p2[0].body_id, Some(403));
        assert_eq!(p2[0].hide_wheels, Some(true));
        assert_eq!(p2[0].wheel_scale, Some(AcWheelScale::uniform(0.53)));

        let remapped = p2[0].to_alphaconsole_json(23, None);
        assert_eq!(remapped["Homer"]["BodyID"], 23);
        assert_eq!(remapped["Homer"]["MeshPath"], "homer30.homercar30");

        assert!(parse_ac_car_json(r#"{"Bad":{"MeshPath":"no_dot"}}"#, "bad.json").is_err());
    }

    #[test]
    fn inspects_synthetic_udk_upk_and_rejects_bad_headers() {
        let upk = build_synthetic_udk_upk("ae86_SK", Some("Body_Diffuse"));
        let info = inspect_udk_car_upk_bytes(&upk).unwrap();
        assert_eq!(info.file_version, 868);
        assert_eq!(info.licensee_version, 0);
        assert_eq!(info.skeletal_meshes, vec!["ae86_SK"]);
        assert_eq!(info.materials, vec!["Body_MAT"]);
        assert_eq!(info.textures, vec!["Body_Diffuse"]);
        assert_eq!(info.external_packages, vec!["Engine"]);

        assert!(inspect_udk_car_upk_bytes(b"not a upk").is_err());
        let mut compressed = upk.clone();
        let flags = 0x0200_0001u32.to_le_bytes();
        compressed[21..25].copy_from_slice(&flags);
        assert!(inspect_udk_car_upk_bytes(&compressed).is_err());
    }
}
