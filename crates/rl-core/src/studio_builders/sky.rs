//! Procedural sky generator & arena sky dome injector.

#[allow(unused_imports)]
use super::*;
#[allow(unused_imports)]
use super::decal_project::*;
#[allow(unused_imports)]
use super::hud::*;
#[allow(unused_imports)]
use super::flags_loading::*;
#[allow(unused_imports)]
use super::ball_presets::*;

// ── 3. Custom Arena Sky Domes Builder ────────────────────────────────────────

pub const KNOWN_SKY_ARENAS: &[(&str, &str)] = &[
    ("CHN_Stadium_P.upk", "Forbidden Temple"),
    ("CHN_Stadium_Day_P.upk", "Forbidden Temple (Day)"),
    ("Woods_P.upk", "Drift Woods"),
    ("Woods_Night_P.upk", "Drift Woods (Night)"),
    ("EuroStadium_Dusk_P.upk", "Mannfield (Dusk)"),
    ("EuroStadium_P.upk", "Mannfield"),
    ("EuroStadium_Night_P.upk", "Mannfield (Night)"),
    ("Farm_P.upk", "Farmstead"),
    ("Farm_Night_P.upk", "Farmstead (Night)"),
    ("Farm_GRS_P.upk", "Farmstead (Pitched)"),
    ("Farm_HW_P.upk", "Farmstead (Spooky)"),
    ("Outlaw_P.upk", "Deadeye Canyon"),
    ("Outlaw_Oasis_P.upk", "Deadeye Canyon (Oasis)"),
    ("FF_Dusk_P.upk", "Estadio Vida"),
    ("UF_Day_P.upk", "Futura Garden"),
    ("Mall_Day_P.upk", "Sovereign Heights"),
    ("CS_P.upk", "Champions Field"),
    ("CS_Day_P.upk", "Champions Field (Day)"),
    ("BB_P.upk", "Champions Field (NFL)"),
    ("Swoosh_P.upk", "Champions Field (Nike FC)"),
    ("Stadium_P.upk", "DFH Stadium"),
    ("Park_P.upk", "Beckwith Park"),
    ("Park_Night_P.upk", "Beckwith Park (Midnight)"),
    ("UtopiaStadium_P.upk", "Utopia Coliseum"),
    ("UtopiaStadium_Dusk_P.upk", "Utopia Coliseum (Dusk)"),
    ("UtopiaStadium_Snow_P.upk", "Utopia Coliseum (Snowy)"),
    ("Beach_Night_P.upk", "Salty Shores (Night)"),
    ("NeoTokyo_Standard_P.upk", "Neo Tokyo"),
    ("NeoTokyo_P.upk", "Tokyo Underpass"),
    ("TrainStation_P.upk", "Urban Central"),
    ("TrainStation_Night_P.upk", "Urban Central (Night)"),
    ("TrainStation_Dawn_P.upk", "Urban Central (Dawn)"),
];

/// Size of the sky written into an arena. It wraps the whole sky, so anything smaller looks blocky in game.
pub const SKY_TEXTURE: (u32, u32) = (4096, 2048);

pub const SKY_PRESETS: [&str; 5] = [
    "Deep Space Starfield",
    "Aurora Borealis",
    "Neon Synth Sunset",
    "Crimson Nebula",
    "OLED Pitch Black",
];

pub fn list_sky_arenas(cooked_dir: &Path) -> Vec<(String, String)> {
    let Ok(entries) = fs::read_dir(cooked_dir) else {
        return Vec::new();
    };
    let disk_map: std::collections::HashMap<String, String> = entries
        .flatten()
        .map(|e| {
            let nm = e.file_name().to_string_lossy().to_string();
            (nm.to_lowercase(), nm)
        })
        .collect();

    let mut out = Vec::new();
    for &(pkg, title) in KNOWN_SKY_ARENAS {
        if let Some(real) = disk_map.get(&pkg.to_lowercase()) {
            out.push((title.to_string(), real.clone()));
        }
    }
    out
}

// The built-in skies are drawn per direction on the dome, not on the flat sheet: `u` runs once around, `v` from
// straight up (0) to the horizon (1). So nothing stretches at the top and there is no seam at the sides.

type V3 = [f32; 3];

fn hash3(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263) ^ (z as u32).wrapping_mul(2_246_822_519) ^ seed.wrapping_mul(3_266_489_917);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

fn noise(p: V3, seed: u32) -> f32 {
    let i = p.map(|c| c.floor() as i32);
    let f = p.map(|c| c - c.floor()).map(|t| t * t * (3.0 - 2.0 * t));
    let at = |dx, dy, dz| hash3(i[0] + dx, i[1] + dy, i[2] + dz, seed);
    let x = |dy, dz| at(0, dy, dz) + (at(1, dy, dz) - at(0, dy, dz)) * f[0];
    let y = |dz| x(0, dz) + (x(1, dz) - x(0, dz)) * f[1];
    y(0) + (y(1) - y(0)) * f[2]
}

/// Layered noise, 0 to 1.
fn fbm(p: V3, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut q) = (0.0, 0.5, 0.0, p);
    for o in 0..octaves {
        sum += amp * noise(q, seed + o);
        norm += amp;
        amp *= 0.55;
        q = q.map(|c| c * 2.07 + 11.3);
    }
    sum / norm
}

fn ramp(t: f32, a: f32, b: f32) -> f32 {
    let t = ((t - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix3(a: V3, b: V3, t: f32) -> V3 {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn add3(a: V3, b: V3, k: f32) -> V3 {
    [0, 1, 2].map(|i| a[i] + b[i] * k)
}

/// Round stars wherever they are on the dome: one possible star per cell of space around the direction.
fn stars(d: V3, cells: f32, share: f32, size: f32, seed: u32) -> V3 {
    let p = d.map(|c| c * cells);
    let base = p.map(|c| c.floor() as i32);
    let mut out = [0.0; 3];
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                let c = [base[0] + dx, base[1] + dy, base[2] + dz];
                let h = |k| hash3(c[0], c[1], c[2], seed + k);
                // Only cells the sphere runs through count (below), so each needs a better chance of holding a star.
                if h(0) > share * 2.2 {
                    continue;
                }
                let at = [c[0] as f32 + h(1), c[1] as f32 + h(2), c[2] as f32 + h(3)];
                // Cells are in space, stars on the sphere: bring the point onto it.
                let len = (at[0] * at[0] + at[1] * at[1] + at[2] * at[2]).sqrt().max(1e-3);
                // A star moved far to reach the sphere would be missing from some of its pixels: cut off flat.
                if (len - cells).abs() > 0.6 {
                    continue;
                }
                let on = at.map(|a| a / len * cells);
                // None right overhead, where one star would smear along the whole top edge of the picture.
                if on[2] / cells > 0.9998 {
                    continue;
                }
                let r2: f32 = (0..3).map(|i| (p[i] - on[i]).powi(2)).sum();
                let bright = h(4).powi(4);
                let core = (-r2 / (size * size * (0.5 + 2.0 * bright))).exp();
                let tint = mix3([1.0, 0.82, 0.66], [0.72, 0.82, 1.0], h(5));
                out = add3(out, tint, core * (60.0 + 300.0 * bright));
            }
        }
    }
    out
}

fn sky_colour(preset: &str, u: f32, v: f32) -> V3 {
    let theta = v * std::f32::consts::FRAC_PI_2;
    let phi = u * std::f32::consts::TAU;
    let d = [theta.sin() * phi.cos(), theta.sin() * phi.sin(), theta.cos()];
    let up = 1.0 - v; // 0 at the horizon, 1 overhead
    match preset {
        "Aurora Borealis" => {
            let mut c = mix3([10.0, 30.0, 42.0], [2.0, 5.0, 16.0], ramp(up, 0.0, 0.7));
            c = add3(c, stars(d, 150.0, 0.11, 0.2, 11), 0.7);
            // Three curtains: a wavy lower edge, bright rim, rays fading upwards.
            for (k, (height, strength)) in [(0.22, 1.0), (0.40, 0.7), (0.60, 0.4)].into_iter().enumerate() {
                let k = k as u32;
                let around = [phi.cos(), phi.sin(), 0.0];
                let edge = height + (fbm(around.map(|a| a * 2.3 + k as f32 * 7.0), 4, 20 + k) - 0.5) * 0.34;
                let above = up - edge;
                let shape = ramp(above, -0.025, 0.015) * (-above.max(0.0) * 7.5).exp();
                let rays = fbm([phi.cos() * 38.0, phi.sin() * 38.0, up * 1.5 + k as f32 * 3.0], 3, 40 + k);
                let patch = ramp(fbm(around.map(|a| a * 1.4 + k as f32 * 13.0), 3, 60 + k), 0.38, 0.68);
                let colour = mix3([40.0, 255.0, 150.0], [150.0, 70.0, 220.0], ramp(above, 0.02, 0.22));
                c = add3(c, colour, shape * (0.25 + 1.5 * rays * rays) * patch * strength);
            }
            c
        }
        "Neon Synth Sunset" => {
            let mut c = mix3([255.0, 142.0, 74.0], [238.0, 52.0, 128.0], ramp(up, 0.0, 0.2));
            c = mix3(c, [96.0, 24.0, 128.0], ramp(up, 0.16, 0.42));
            c = mix3(c, [14.0, 8.0, 52.0], ramp(up, 0.40, 0.80));
            c = add3(c, stars(d, 130.0, 0.08, 0.2, 31), ramp(up, 0.45, 0.8));
            // The sun, with the stripes growing towards its lower half, once around the dome.
            let around = ((u - 0.25 + 0.5).rem_euclid(1.0) - 0.5) * std::f32::consts::TAU * theta.sin();
            let from = (around * around + ((up - 0.20) * std::f32::consts::FRAC_PI_2).powi(2)).sqrt();
            let radius = 0.27;
            let glow = (-(from - radius).max(0.0) * 6.0).exp();
            c = add3(c, [255.0, 90.0, 110.0], glow * 0.35);
            let low = ramp(0.22 - up, 0.0, 0.14);
            let stripe = ((up * 62.0).fract() - low * 0.55).max(0.0);
            let disc = ramp(radius - from, -0.004, 0.004) * if low > 0.0 { ramp(stripe, 0.0, 0.08) } else { 1.0 };
            c = mix3(c, mix3([255.0, 62.0, 140.0], [255.0, 232.0, 120.0], ramp(up, 0.06, 0.36)), disc);
            // Long thin clouds and two ridges of mountains.
            let cloud = ramp(fbm([d[0] * 2.5, d[1] * 2.5, up * 22.0], 5, 33), 0.56, 0.78) * ramp(up, 0.10, 0.2) * ramp(0.46 - up, 0.0, 0.14);
            c = mix3(c, [70.0, 16.0, 92.0], cloud * 0.7);
            let around = [phi.cos(), phi.sin()];
            for (k, (height, colour)) in [(0.135, [62.0, 14.0, 84.0]), (0.085, [18.0, 5.0, 34.0])].into_iter().enumerate() {
                let ridge = height * (0.35 + 1.3 * fbm([around[0] * 5.0, around[1] * 5.0, k as f32 * 9.0], 5, 70 + k as u32));
                c = mix3(c, colour, ramp(ridge - up, -0.002, 0.002));
                c = add3(c, [255.0, 60.0, 170.0], (-(ridge - up).abs() * 420.0).exp() * 0.55);
            }
            c
        }
        "Crimson Nebula" => {
            let warp = [0, 1, 2].map(|i| fbm(d.map(|a| a * 2.2 + i as f32 * 5.2), 4, 80 + i) - 0.5);
            let q = [0, 1, 2].map(|i| d[i] * 2.4 + warp[i] * 2.6);
            let gas = fbm(q, 6, 90);
            let dust = fbm(q.map(|a| a * 1.9 + 4.0), 5, 95);
            let mut c = [9.0, 4.0, 16.0];
            c = mix3(c, [74.0, 8.0, 44.0], ramp(gas, 0.34, 0.55));
            c = mix3(c, [196.0, 24.0, 70.0], ramp(gas, 0.52, 0.68));
            c = mix3(c, [255.0, 132.0, 92.0], ramp(gas, 0.66, 0.80));
            c = mix3(c, [255.0, 226.0, 196.0], ramp(gas, 0.76, 0.90));
            let cool = ramp(fbm(d.map(|a| a * 1.6 + 9.0), 4, 99), 0.52, 0.72);
            c = add3(c, [20.0, 40.0, 130.0], cool * 0.55 * (1.0 - ramp(gas, 0.6, 0.8)));
            c = mix3(c, [8.0, 3.0, 12.0], ramp(dust, 0.52, 0.70) * 0.85);
            c = add3(c, stars(d, 95.0, 0.10, 0.22, 101), 0.9);
            add3(c, stars(d, 240.0, 0.22, 0.2, 103), 0.4)
        }
        "OLED Pitch Black" => [3.0, 3.0, 5.0],
        _ => {
            // Deep Space Starfield: a tilted galaxy band with dark lanes through it.
            let n = [0.52, -0.20, 0.83];
            let off = d[0] * n[0] + d[1] * n[1] + d[2] * n[2] - 0.30;
            let wobble = (fbm(d.map(|a| a * 3.0), 4, 110) - 0.5) * 0.22;
            let band = (-((off + wobble) / 0.17).powi(2)).exp();
            let clumps = fbm(d.map(|a| a * 7.0), 6, 111);
            let lanes = ramp(fbm(d.map(|a| a * 9.0 + 3.0), 5, 112), 0.50, 0.66) * (-((off + wobble * 1.6) / 0.07).powi(2)).exp();
            let mut c = mix3([6.0, 10.0, 24.0], [2.0, 3.0, 9.0], ramp(up, 0.0, 0.5));
            let glow = band * (0.25 + 1.5 * clumps * clumps);
            c = add3(c, mix3([70.0, 90.0, 160.0], [190.0, 165.0, 150.0], ramp(band * clumps, 0.25, 0.6)), glow * 0.72);
            c = mix3(c, [8.0, 6.0, 12.0], lanes * 0.8);
            c = add3(c, stars(d, 80.0, 0.10, 0.22, 120), 1.0);
            c = add3(c, stars(d, 190.0, 0.16, 0.2, 130), 0.55);
            add3(c, stars(d, 320.0, 0.30, 0.2, 140), 0.25 + 0.6 * band)
        }
    }
}

pub fn generate_procedural_sky(preset: &str, width: u32, height: u32) -> RgbaImage {
    let w = width.max(64);
    let h = height.max(32);
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    pixels.par_chunks_mut((w * 4) as usize).enumerate().for_each(|(y, row)| {
        let v = (y as f32 + 0.5) / h as f32;
        for (x, px) in row.chunks_exact_mut(4).enumerate() {
            let u = (x as f32 + 0.5) / w as f32;
            let c = sky_colour(preset, u, v);
            // A little grain keeps the dark gradients from banding.
            let grain = hash3(x as i32, y as i32, 0, 7) - 0.5;
            for i in 0..3 {
                px[i] = (c[i] + grain * 1.6).clamp(0.0, 255.0) as u8;
            }
            px[3] = 255;
        }
    });
    RgbaImage::from_raw(w, h, pixels).unwrap_or_else(|| RgbaImage::new(w, h))
}

/// The sky dome wraps the picture once around, bottom edge at the horizon, and gathers the whole top edge into
/// the one point straight overhead. Whatever differs from left to right near the top would meet there as a
/// pinwheel, so those differences fade out upwards: each row goes towards its own average colour, fully at the
/// top and not at all from halfway down.
pub fn settle_zenith(img: &mut RgbaImage) {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return;
    }
    // A picture made for a dome already has an even top row and is left as it is.
    // Compared in 32 broad stretches: stars and grain along the top are not what makes a pinwheel.
    let blocks = w.min(32);
    let top: Vec<[u8; 4]> = (0..blocks)
        .map(|b| {
            let (from, to) = (b * w / blocks, (b + 1) * w / blocks);
            let mut sum = [0u32; 4];
            for x in from..to {
                for (s, v) in sum.iter_mut().zip(img.get_pixel(x, 0).0) {
                    *s += u32::from(v);
                }
            }
            sum.map(|s| (s / (to - from).max(1)) as u8)
        })
        .collect();
    let uneven = (0..3).any(|c| {
        let mean = top.iter().map(|p| f32::from(p[c])).sum::<f32>() / top.len() as f32;
        top.iter().map(|p| (f32::from(p[c]) - mean).abs()).sum::<f32>() / top.len() as f32 > 8.0
    });
    if !uneven {
        return;
    }
    let reach = h as f32 * 0.5;
    for y in 0..h.div_ceil(2) {
        let t = (y as f32 / reach).min(1.0);
        let keep = t * t * (3.0 - 2.0 * t);
        let mut sum = [0u64; 4];
        for x in 0..w {
            for (s, v) in sum.iter_mut().zip(img.get_pixel(x, y).0) {
                *s += u64::from(v);
            }
        }
        let mean = sum.map(|s| s as f32 / w as f32);
        for x in 0..w {
            for (v, m) in img.get_pixel_mut(x, y).0.iter_mut().zip(mean) {
                *v = (m + (f32::from(*v) - m) * keep).round() as u8;
            }
        }
    }
}

/// `Proto_World01.SM.SkySphere01` in Startup.upk, the dome of most arenas (Mannfield, DFH Stadium, Urban Central, Utopia,
/// Beckwith Park, Salty Shores, Neo Tokyo, Drift Woods, ...), measured 2026-12-11: 20 segments around, a ring every 18
/// degrees, the picture once around (u) and from overhead (v = 0) down to the horizon (v = 1). The 20 triangles around
/// the top each have their own top vertex, placed at the u of their left corner, so each reads a slanted strip of the
/// top fifth of the picture and neighbours do not meet: whatever is drawn there splits into a pinwheel.
const SPHERE01_SEGMENTS: f32 = 20.0;
const SPHERE01_CAP_V: f32 = 0.2;

fn sphere01_ring_point(u: f32) -> [f32; 3] {
    let (s, c) = (SPHERE01_CAP_V * std::f32::consts::FRAC_PI_2).sin_cos();
    let a = u * std::f32::consts::TAU;
    [s * a.cos(), s * a.sin(), c]
}

/// Where `SkySphere01` puts picture point (u, v) when read through top triangle `seg`, as picture coordinates of an
/// evenly wrapped dome (u around, v = angle from overhead / 90 degrees). Points outside the triangle continue its plane.
fn sphere01_cap_lookup(u: f32, v: f32, seg: f32) -> (f32, f32) {
    let (ua, ub) = (seg / SPHERE01_SEGMENTS, (seg + 1.0) / SPHERE01_SEGMENTS);
    // Barycentric weights of the triangle (top: u = ua, v = 0), (ua, cap), (ub, cap).
    let wb = (u - ua) * SPHERE01_SEGMENTS;
    let wa = v / SPHERE01_CAP_V - wb;
    let w0 = 1.0 - v / SPHERE01_CAP_V;
    let (pa, pb) = (sphere01_ring_point(ua), sphere01_ring_point(ub));
    let p = [0, 1, 2].map(|i| wa * pa[i] + wb * pb[i] + if i == 2 { w0 } else { 0.0 });
    let su = (p[1].atan2(p[0]) / std::f32::consts::TAU).rem_euclid(1.0);
    let sv = p[0].hypot(p[1]).atan2(p[2]) / std::f32::consts::FRAC_PI_2;
    (su, sv)
}

fn sample_wrapped(img: &RgbaImage, u: f32, v: f32) -> [f32; 4] {
    let (w, h) = img.dimensions();
    let x = u * w as f32 - 0.5;
    let y = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let xi = |dx: f32| ((x0 + dx) as i64).rem_euclid(i64::from(w)) as u32;
    let yi = |dy: f32| ((y0 + dy) as u32).min(h - 1);
    let mut out = [0.0f32; 4];
    for (dx, dy, k) in [(0.0, 0.0, (1.0 - fx) * (1.0 - fy)), (1.0, 0.0, fx * (1.0 - fy)), (0.0, 1.0, (1.0 - fx) * fy), (1.0, 1.0, fx * fy)] {
        for (o, c) in out.iter_mut().zip(img.get_pixel(xi(dx), yi(dy)).0) {
            *o += f32::from(c) * k;
        }
    }
    out
}

/// Redraws the top fifth of an evenly wrapped sky so `SkySphere01`'s top triangles show it whole: each picture point
/// there takes the colour of the sky in the direction the dome puts it. Below that nothing changes.
pub fn fit_cap_to_sky_sphere01(img: &mut RgbaImage) {
    let (w, h) = img.dimensions();
    if w < 2 || h < 2 {
        return;
    }
    let src = img.clone();
    let rows = ((SPHERE01_CAP_V * h as f32).ceil() as u32).min(h);
    // Each strip of 1/20 is half used: below its slanted side lies the triangle. The game blends neighbouring pixels,
    // so the unused half takes the colours of whichever triangle it borders, continued past that triangle's edge.
    let strip_px = w as f32 / SPHERE01_SEGMENTS;
    let cap_px = SPHERE01_CAP_V * h as f32;
    let slant_len = strip_px.hypot(cap_px);
    for y in 0..rows {
        let v = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let seg = (u * SPHERE01_SEGMENTS).floor().clamp(0.0, SPHERE01_SEGMENTS - 1.0);
            let (dx, dy) = ((u - seg / SPHERE01_SEGMENTS) * w as f32, v * h as f32);
            let past_slant = (dx * cap_px - dy * strip_px) / slant_len;
            let to_next = strip_px - dx;
            let seg = if past_slant > 0.0 && to_next < past_slant { seg + 1.0 } else { seg };
            let (su, sv) = sphere01_cap_lookup(u, v, seg);
            let c = sample_wrapped(&src, su, sv);
            img.put_pixel(x, y, Rgba(c.map(|c| c.round().clamp(0.0, 255.0) as u8)));
        }
    }
}

pub(super) fn is_sky_dome_mesh_name(mesh_name: &str) -> bool {
    let low = mesh_name.to_ascii_lowercase();
    matches!(
        low.as_str(),
        "skysphere01" | "skydome01" | "sm_skysphere" | "chn_skysphere_sm" | "skysphere" | "skysphere_uxfix" | "skydome"
    )
}

pub(super) fn scale_image_brightness(src: &RgbaImage, brightness_scale: f32) -> RgbaImage {
    let sc = brightness_scale.clamp(0.2, 2.5);
    if (sc - 1.0).abs() < 0.01 {
        return src.clone();
    }
    RgbaImage::from_fn(src.width(), src.height(), |x, y| {
        let p = src.get_pixel(x, y).0;
        Rgba([
            (p[0] as f32 * sc).clamp(0.0, 255.0) as u8,
            (p[1] as f32 * sc).clamp(0.0, 255.0) as u8,
            (p[2] as f32 * sc).clamp(0.0, 255.0) as u8,
            p[3],
        ])
    })
}

pub(super) fn ensure_import(
    upk: &UnpackedUpk,
    added_imports: &mut Vec<AddedImportSpec>,
    added_names: &mut Vec<String>,
    class_pkg: &str,
    class_nm: &str,
    outer_index: i32,
    obj_nm: &str,
) -> i32 {
    for imp in &upk.imports {
        if imp.outer_index == outer_index
            && upk.resolve_name(imp.class_package).eq_ignore_ascii_case(class_pkg)
            && upk.resolve_name(imp.class_name).eq_ignore_ascii_case(class_nm)
            && upk.resolve_name(imp.object_name).eq_ignore_ascii_case(obj_nm)
        {
            return -imp.index;
        }
    }
    let cp_idx = ensure_name(upk, added_names, class_pkg);
    let cn_idx = ensure_name(upk, added_names, class_nm);
    let on_idx = ensure_name(upk, added_names, obj_nm);
    for (i, ai) in added_imports.iter().enumerate() {
        if ai.class_package == cp_idx
            && ai.class_name == cn_idx
            && ai.outer_index == outer_index
            && ai.object_name == on_idx
        {
            return -((upk.imports.len() + i + 1) as i32);
        }
    }
    added_imports.push(AddedImportSpec {
        class_package: cp_idx,
        class_name: cn_idx,
        outer_index,
        object_name: on_idx,
    });
    -((upk.imports.len() + added_imports.len()) as i32)
}

pub(super) fn find_mic_inline_sky_textures(upk: &UnpackedUpk, mic_exp_idx: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let Some(exp) = upk.exports.get(mic_exp_idx) else {
        return out;
    };
    if upk.export_class_name(exp) != "MaterialInstanceConstant" {
        return out;
    }
    let props = find_export_properties(upk, exp, &upk.file_bytes);
    let Some(tpv) = props.iter().find(|p| p.name == "TextureParameterValues" && p.tag_type == "ArrayProperty" && p.size >= 4) else {
        return out;
    };
    let arr_abs = exp.serial_offset + tpv.value_offset;
    let cnt = read_i32_le(&upk.file_bytes, arr_abs).clamp(0, 32) as usize;
    let mut rel = 4usize;
    for _ in 0..cnt {
        let slice = &upk.file_bytes[arr_abs..arr_abs + tpv.size];
        let (nr, eps, ok) = parse_property_stream_with_extra(upk, &[], slice, rel);
        if !ok && eps.is_empty() {
            break;
        }
        if let Some(pv) = eps.iter().find(|ep| ep.name == "ParameterValue" && ep.size == 4) {
            let obj_ref = read_i32_le(&upk.file_bytes, arr_abs + pv.value_offset);
            if obj_ref > 0 {
                let tidx = (obj_ref - 1) as usize;
                if let Some((sx, sy, _, inline)) = inspect_texture2d_meta(upk, tidx) {
                    if inline && sx >= 256 && sy >= 128 {
                        if !out.contains(&tidx) {
                            out.push(tidx);
                        }
                    }
                }
            }
        }
        rel = nr;
    }
    out
}

pub(super) fn reset_mic_tint_in_place(upk: &UnpackedUpk, mic_exp_idx: usize, mod_bytes: &mut [u8]) {
    let Some(exp) = upk.exports.get(mic_exp_idx) else {
        return;
    };
    let props = find_export_properties(upk, exp, mod_bytes);
    let Some(vpv) = props.iter().find(|p| p.name == "VectorParameterValues" && p.tag_type == "ArrayProperty" && p.size >= 4) else {
        return;
    };
    let arr_abs = exp.serial_offset + vpv.value_offset;
    let cnt = read_i32_le(mod_bytes, arr_abs).clamp(0, 32) as usize;
    let mut rel = 4usize;
    for _ in 0..cnt {
        let slice = &mod_bytes[arr_abs..arr_abs + vpv.size];
        let (nr, eps, ok) = parse_property_stream_with_extra(upk, &[], slice, rel);
        if !ok && eps.is_empty() {
            break;
        }
        let pname = eps
            .iter()
            .find(|ep| ep.name == "ParameterName" && ep.size >= 8)
            .map(|ep| upk.resolve_name(read_i32_le(mod_bytes, arr_abs + ep.value_offset)).to_ascii_lowercase())
            .unwrap_or_default();
        if pname.contains("tint") || pname.contains("skycolor") {
            if let Some(pv) = eps.iter().find(|ep| ep.name == "ParameterValue" && ep.size == 16) {
                let va = arr_abs + pv.value_offset;
                write_f32_le(mod_bytes, va, 1.0);
                write_f32_le(mod_bytes, va + 4, 1.0);
                write_f32_le(mod_bytes, va + 8, 1.0);
                write_f32_le(mod_bytes, va + 12, 1.0);
            }
        }
        rel = nr;
    }
}

/// Injects `sky_img`, `brightness_scale` (`0.2 ..= 2.5`), and optional `hide_clouds` into ANY Rocket League
/// arena `*_P.upk`:
/// - **Path A** (Direct textured sky arenas like `CHN_Stadium_P`, `Woods_P`, `EuroStadium_Dusk_P`, `Farm_P`):
///   rewrites the sky dome MIC's inline `Texture2D` in-place at native resolution and resets dusk `Tint`.
/// - **Path B** (Procedural/color-ramp sky arenas like `Park_Night_P`, `Stadium_P`, `CS_P`, `Beach_Night_P`,
///   `NeoTokyo_Standard_P`, `UtopiaStadium_P`, `EuroStadium_P`, `TrainStation_P`, etc.):
///   synthesizes `RLSwapper_Sky.Sky_D` (single-mip inline `Texture2D`) + `RLSwapper_Sky.Sky_MIC`
///   (parent `EngineMaterials.EmissiveTexturedMaterial`, `Texture = Sky_D`) and binds it directly onto
///   every sky dome `StaticMeshComponent`'s `Materials` array.
pub fn inject_custom_sky_into_arena(
    cooked_dir: &Path,
    arena_pkg: &str,
    sky_img: &RgbaImage,
    brightness_scale: f32,
    hide_clouds: bool,
) -> Result<String, String> {
    ensure_rl_closed_for_write(cooked_dir)?;
    let target_path = cooked_dir.join(arena_pkg);
    if !target_path.is_file() {
        return Err(format!("Arena package not found: {}", target_path.display()));
    }

    let bak = bak_path_for(&target_path);
    let pristine = if bak.is_file() { bak.clone() } else { target_path.clone() };
    let (upk, orig_raw) = unpack_upk_from_disk(&pristine)?;

    let mut bright_sky = scale_image_brightness(sky_img, brightness_scale);
    settle_zenith(&mut bright_sky);
    let mut mod_bytes = upk.file_bytes.clone();
    let mut replacements: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut added_exports: Vec<AddedExportSpec> = Vec::new();
    let mut added_imports: Vec<AddedImportSpec> = Vec::new();
    let mut added_names: Vec<String> = Vec::new();

    // 1. Locate real Sky Dome StaticMeshComponents (SkySphere01, SkyDome01, SM_SkySphere, CHN_SkySphere_SM, etc.)
    let mut sky_smcs: Vec<(usize, Vec<i32>)> = Vec::new();
    let mut fog_dome_smcs: Vec<usize> = Vec::new();
    let mut sphere01 = false;
    for (idx, exp) in upk.exports.iter().enumerate() {
        if upk.export_class_name(exp) != "StaticMeshComponent" {
            continue;
        }
        let props = find_export_properties(&upk, exp, &upk.file_bytes);
        let mut sm_name = String::new();
        let mut mat_refs = Vec::new();
        for pr in &props {
            let abs = exp.serial_offset + pr.value_offset;
            if pr.name == "StaticMesh" && pr.size == 4 {
                let r = read_i32_le(&upk.file_bytes, abs);
                sm_name = if r > 0 {
                    upk.exports
                        .get((r - 1) as usize)
                        .map(|e| upk.resolve_name(e.object_name).to_string())
                        .unwrap_or_default()
                } else if r < 0 {
                    upk.imports
                        .get((-r - 1) as usize)
                        .map(|im| upk.resolve_name(im.object_name).to_string())
                        .unwrap_or_default()
                } else {
                    String::new()
                };
            } else if pr.name == "Materials" && pr.tag_type == "ArrayProperty" && pr.size >= 4 {
                let cnt = read_i32_le(&upk.file_bytes, abs).clamp(0, 16) as usize;
                for k in 0..cnt {
                    if 4 + (k + 1) * 4 <= pr.size {
                        mat_refs.push(read_i32_le(&upk.file_bytes, abs + 4 + k * 4));
                    }
                }
            }
        }
        if is_sky_dome_mesh_name(&sm_name) {
            let is_fog = mat_refs.iter().any(|&r| {
                r > 0
                    && upk
                        .exports
                        .get((r - 1) as usize)
                        .map(|e| upk.resolve_name(e.object_name).to_ascii_lowercase().contains("fog"))
                        .unwrap_or(false)
            });
            if is_fog {
                fog_dome_smcs.push(idx);
            } else {
                sphere01 |= sm_name.eq_ignore_ascii_case("SkySphere01");
                sky_smcs.push((idx, mat_refs));
            }
        }
    }
    if sphere01 {
        fit_cap_to_sky_sphere01(&mut bright_sky);
    }

    // 2. Path A: Check whether any Sky Dome SMC already points to a MIC with an inline sky Texture2D
    let mut direct_tex_hits = 0usize;
    let mut direct_tex_set: HashSet<usize> = HashSet::new();
    let mut direct_mic_set: HashSet<usize> = HashSet::new();
    for (_, mat_refs) in &sky_smcs {
        for &mr in mat_refs {
            if mr > 0 {
                let midx = (mr - 1) as usize;
                let tex_idxs = find_mic_inline_sky_textures(&upk, midx);
                if !tex_idxs.is_empty() {
                    direct_mic_set.insert(midx);
                    for ti in tex_idxs {
                        direct_tex_set.insert(ti);
                    }
                }
            }
        }
    }

    for tidx in &direct_tex_set {
        let small = inspect_texture2d_meta(&upk, *tidx).is_some_and(|(sx, _, _, _)| sx < SKY_TEXTURE.0);
        if small {
            let exp = &upk.exports[*tidx];
            let orig = &upk.file_bytes[exp.serial_offset..exp.serial_offset + exp.serial_size];
            if let Ok((ser, _, _)) = build_single_mip_texture2d_serial_with_names(&upk, orig, &bright_sky, SKY_TEXTURE.0, SKY_TEXTURE.1, false, &mut added_names) {
                replacements.push((*tidx, ser));
                direct_tex_hits += 1;
                continue;
            }
        }
        if patch_single_inline_mip_in_place(&upk, *tidx, &mut mod_bytes, &bright_sky).is_ok() {
            direct_tex_hits += 1;
        }
    }
    if direct_tex_hits > 0 {
        for midx in &direct_mic_set {
            reset_mic_tint_in_place(&upk, *midx, &mut mod_bytes);
        }
    }

    // 3. Path B: For procedural / color-ramp sky domes (Park_Night_P, Stadium_P, CS_P, Beach_Night_P, NeoTokyo, etc.),
    //    synthesize RLSwapper_Sky (Package) + Sky_D (inline Texture2D) + Sky_MIC (EmissiveTexturedMaterial MIC)
    //    and assign Sky_MIC to every sky dome StaticMeshComponent's Materials array!
    let mut grafted_domes = 0usize;
    if direct_tex_hits == 0 && !sky_smcs.is_empty() {
        let pkg_tmpl_idx = upk
            .exports
            .iter()
            .position(|e| upk.export_class_name(e) == "Package" && e.outer_index == 0 && e.serial_size >= 8)
            .ok_or_else(|| format!("No Core.Package template found in {}", arena_pkg))?;
        let mic_tmpl_idx = upk
            .exports
            .iter()
            .position(|e| upk.export_class_name(e) == "MaterialInstanceConstant")
            .ok_or_else(|| format!("No MaterialInstanceConstant template found in {}", arena_pkg))?;
        let tex_tmpl_idx = upk
            .exports
            .iter()
            .enumerate()
            .filter(|(_, e)| upk.export_class_name(e) == "Texture2D" && e.serial_size >= 128)
            .find_map(|(i, e)| {
                let nm = upk.resolve_name(e.object_name).to_ascii_lowercase();
                if nm.ends_with("_n") || nm.contains("normal") || nm.starts_with("curve_") {
                    return None;
                }
                let (sx, sy, fmt, _) = inspect_texture2d_meta(&upk, i)?;
                if sx >= 32 && sy >= 32 && (fmt == "PF_DXT1" || fmt == "PF_DXT5") {
                    Some(i)
                } else {
                    None
                }
            })
            .or_else(|| {
                upk.exports
                    .iter()
                    .enumerate()
                    .find_map(|(i, e)| {
                        (upk.export_class_name(e) == "Texture2D" && inspect_texture2d_meta(&upk, i).is_some())
                            .then_some(i)
                    })
            })
            .ok_or_else(|| format!("No Texture2D template found in {}", arena_pkg))?;

        let core_pkg_imp = ensure_import(&upk, &mut added_imports, &mut added_names, "Core", "Package", 0, "Core");
        let engine_pkg_imp = ensure_import(&upk, &mut added_imports, &mut added_names, "Core", "Package", 0, "Engine");
        let engmat_pkg_imp = ensure_import(&upk, &mut added_imports, &mut added_names, "Core", "Package", 0, "EngineMaterials");
        let pkg_cls_imp = ensure_import(&upk, &mut added_imports, &mut added_names, "Core", "Class", core_pkg_imp, "Package");
        let tex_cls_imp = ensure_import(&upk, &mut added_imports, &mut added_names, "Core", "Class", engine_pkg_imp, "Texture2D");
        let mic_cls_imp = ensure_import(&upk, &mut added_imports, &mut added_names, "Core", "Class", engine_pkg_imp, "MaterialInstanceConstant");
        let emissive_mat_imp = ensure_import(
            &upk,
            &mut added_imports,
            &mut added_names,
            "Engine",
            "Material",
            engmat_pkg_imp,
            "EmissiveTexturedMaterial",
        );

        let base_exp_count = upk.exports.len();
        let sky_pkg_exp1 = (base_exp_count + 1) as i32;
        let sky_tex_exp1 = (base_exp_count + 2) as i32;
        let sky_mic_exp1 = (base_exp_count + 3) as i32;

        // Export 1: RLSwapper_Sky (Core.Package)
        let pkg_exp = &upk.exports[pkg_tmpl_idx];
        let pkg_serial = upk.file_bytes[pkg_exp.serial_offset..pkg_exp.serial_offset + pkg_exp.serial_size].to_vec();
        added_exports.push(AddedExportSpec {
            name: "RLSwapper_Sky".into(),
            template_exp_idx: pkg_tmpl_idx,
            override_class: Some(pkg_cls_imp),
            override_outer: Some(0),
            clear_archetype: true,
            serial_bytes: pkg_serial,
        });

        // Export 2: RLSwapper_Sky.Sky_D (Engine.Texture2D, single mip, inline)
        let tex_exp = &upk.exports[tex_tmpl_idx];
        let tex_orig_ser = &upk.file_bytes[tex_exp.serial_offset..tex_exp.serial_offset + tex_exp.serial_size];
        let (sky_tex_ser, _, _) = build_single_mip_texture2d_serial_with_names(
            &upk,
            tex_orig_ser,
            &bright_sky,
            SKY_TEXTURE.0,
            SKY_TEXTURE.1,
            false,
            &mut added_names,
        )?;
        added_exports.push(AddedExportSpec {
            name: "Sky_D".into(),
            template_exp_idx: tex_tmpl_idx,
            override_class: Some(tex_cls_imp),
            override_outer: Some(sky_pkg_exp1),
            clear_archetype: true,
            serial_bytes: sky_tex_ser,
        });

        // Export 3: RLSwapper_Sky.Sky_MIC (Engine.MaterialInstanceConstant -> EngineMaterials.EmissiveTexturedMaterial)
        let tpv_n = ensure_name(&upk, &mut added_names, "TextureParameterValues");
        let arr_t = ensure_name(&upk, &mut added_names, "ArrayProperty");
        let pname_n = ensure_name(&upk, &mut added_names, "ParameterName");
        let pval_n = ensure_name(&upk, &mut added_names, "ParameterValue");
        let name_t = ensure_name(&upk, &mut added_names, "NameProperty");
        let obj_t = ensure_name(&upk, &mut added_names, "ObjectProperty");
        let struct_t = ensure_name(&upk, &mut added_names, "StructProperty");
        let guid_p = ensure_name(&upk, &mut added_names, "ExpressionGUID");
        let guid_s = ensure_name(&upk, &mut added_names, "Guid");
        let tex_param_n = ensure_name(&upk, &mut added_names, "Texture");
        let parent_n = ensure_name(&upk, &mut added_names, "Parent");
        let none_i = ensure_name(&upk, &mut added_names, "None");

        let mut tpv_elem = Vec::with_capacity(124);
        push_prop_tag(&mut tpv_elem, pname_n, name_t, 8);
        push_fname(&mut tpv_elem, tex_param_n);
        push_prop_tag(&mut tpv_elem, pval_n, obj_t, 4);
        tpv_elem.extend_from_slice(&sky_tex_exp1.to_le_bytes());
        push_prop_tag(&mut tpv_elem, guid_p, struct_t, 16);
        push_fname(&mut tpv_elem, guid_s);
        tpv_elem.extend_from_slice(&[0u8; 16]);
        push_fname(&mut tpv_elem, none_i);

        let mut mic_ser = Vec::with_capacity(200);
        mic_ser.extend_from_slice(&(-1i32).to_le_bytes()); // NetIndex = -1 (matches CHN_Sky_MAT_INST)
        push_prop_tag(&mut mic_ser, tpv_n, arr_t, (4 + tpv_elem.len()) as i32);
        mic_ser.extend_from_slice(&1i32.to_le_bytes());
        mic_ser.extend_from_slice(&tpv_elem);
        push_prop_tag(&mut mic_ser, parent_n, obj_t, 4);
        mic_ser.extend_from_slice(&emissive_mat_imp.to_le_bytes());
        push_fname(&mut mic_ser, none_i);

        added_exports.push(AddedExportSpec {
            name: "Sky_MIC".into(),
            template_exp_idx: mic_tmpl_idx,
            override_class: Some(mic_cls_imp),
            override_outer: Some(sky_pkg_exp1),
            clear_archetype: true,
            serial_bytes: mic_ser,
        });

        // Rebind every sky dome StaticMeshComponent's Materials slots to Sky_MIC
        let mats_n = ensure_name(&upk, &mut added_names, "Materials");
        for &(smc_idx, _) in &sky_smcs {
            let exp = &upk.exports[smc_idx];
            let props = find_export_properties(&upk, exp, &mod_bytes);
            if let Some(mp) = props.iter().find(|p| p.name == "Materials" && p.tag_type == "ArrayProperty" && p.size >= 8) {
                let abs = exp.serial_offset + mp.value_offset;
                let cnt = read_i32_le(&mod_bytes, abs).clamp(1, 16) as usize;
                for k in 0..cnt {
                    if 4 + (k + 1) * 4 <= mp.size {
                        write_i32_le(&mut mod_bytes, abs + 4 + k * 4, sky_mic_exp1);
                    }
                }
                grafted_domes += 1;
            } else {
                let mut smc_ser = upk.file_bytes[exp.serial_offset..exp.serial_offset + exp.serial_size].to_vec();
                if let Some((_, props_end, _)) = find_props_bounds_extra(&upk, &added_names, &smc_ser) {
                    if props_end >= 8 {
                        let mut mat_prop = Vec::with_capacity(32);
                        push_prop_tag(&mut mat_prop, mats_n, arr_t, 8);
                        mat_prop.extend_from_slice(&1i32.to_le_bytes());
                        mat_prop.extend_from_slice(&sky_mic_exp1.to_le_bytes());
                        let ins = props_end - 8;
                        smc_ser.splice(ins..ins, mat_prop);
                        replacements.push((smc_idx, smc_ser));
                        grafted_domes += 1;
                    }
                }
            }
        }
    }

    // 4. Optional cloud / fog hemisphere hiding & sky light brightness adjustment
    let mut light_hits = 0usize;
    let transparent_cloud = RgbaImage::from_pixel(16, 16, Rgba([0, 0, 0, 0]));
    if hide_clouds {
        let hidden_n = ensure_name(&upk, &mut added_names, "HiddenGame");
        let bool_t = ensure_name(&upk, &mut added_names, "BoolProperty");
        for &fog_idx in &fog_dome_smcs {
            let exp = &upk.exports[fog_idx];
            let mut ser = upk.file_bytes[exp.serial_offset..exp.serial_offset + exp.serial_size].to_vec();
            if let Some((_, props_end, props)) = find_props_bounds_extra(&upk, &added_names, &ser) {
                if let Some(hp) = props.iter().find(|p| p.name == "HiddenGame" && p.tag_type == "BoolProperty") {
                    ser[hp.value_offset] = 1;
                    replacements.push((fog_idx, ser));
                } else if props_end >= 8 {
                    let mut extra = Vec::with_capacity(28);
                    push_prop_tag(&mut extra, hidden_n, bool_t, 0);
                    extra.push(1);
                    let ins = props_end - 8;
                    ser.splice(ins..ins, extra);
                    replacements.push((fog_idx, ser));
                }
            }
        }
        for (idx, exp) in upk.exports.iter().enumerate() {
            if upk.export_class_name(exp) != "Texture2D" || direct_tex_set.contains(&idx) {
                continue;
            }
            let full_low = upk.full_export_path(idx + 1).to_ascii_lowercase();
            let obj_low = upk.resolve_name(exp.object_name).to_ascii_lowercase();
            if full_low.contains("fx_clouds")
                || obj_low.starts_with("clouds_")
                || obj_low.contains("cloudnoise")
                || obj_low.contains("partlycloudy")
            {
                if patch_single_inline_mip_in_place(&upk, idx, &mut mod_bytes, &transparent_cloud).is_err() {
                    let orig_ser = &upk.file_bytes[exp.serial_offset..exp.serial_offset + exp.serial_size];
                    if let Ok((new_ser, _, _)) = build_single_mip_texture2d_serial_with_names(
                        &upk,
                        orig_ser,
                        &transparent_cloud,
                        16,
                        16,
                        true,
                        &mut added_names,
                    ) {
                        replacements.push((idx, new_ser));
                    }
                }
            }
        }
    }

    if (brightness_scale - 1.0).abs() > 0.02 {
        for exp in &upk.exports {
            let cls = upk.export_class_name(exp);
            if cls == "SkyLightComponent" || cls == "SkyLightVolumeComponent_TA" || cls == "DominantDirectionalLightComponent" {
                let props = find_export_properties(&upk, exp, &mod_bytes);
                for p in props {
                    if matches!(p.name.as_str(), "Brightness" | "LowerBrightness")
                        && p.tag_type == "FloatProperty"
                        && p.size == 4
                    {
                        let abs = exp.serial_offset + p.value_offset;
                        if abs + 4 <= mod_bytes.len() {
                            let cur = read_f32_le(&mod_bytes, abs);
                            if cur.is_finite() {
                                write_f32_le(&mut mod_bytes, abs, (cur * brightness_scale).clamp(0.0, 20.0));
                                light_hits += 1;
                            }
                        }
                    }
                }
            }
        }
    }

    if direct_tex_hits == 0 && grafted_domes == 0 {
        return Err(format!("No sky dome mesh or sky texture found in {}", arena_pkg));
    }

    let built = rebuild_upk_full_to_vec(
        &orig_raw,
        &upk,
        &mod_bytes,
        &replacements,
        &added_exports,
        &added_imports,
        &added_names,
        &upk.key,
    )?;
    verify_written_upk(&built, &target_path, None)?;
    ensure_pristine_before_swap(&target_path)?;
    fs::write(&target_path, built).map_err(|e| e.to_string())?;
    clear_rl_texture_cache();

    let mode_lbl = if direct_tex_hits > 0 {
        format!("{} sky tex", direct_tex_hits)
    } else {
        format!("{} sky dome(s)", grafted_domes)
    };
    Ok(format!(
        "Applied Custom Sky to {} ({}, {} lights)",
        arena_pkg, mode_lbl, light_hits
    ))
}

/// Batch-applies `sky_img` to multiple arena packages with live progress callback.
pub fn inject_custom_sky_batch<F>(
    cooked_dir: &Path,
    arenas: &[(String, String)],
    sky_img: &RgbaImage,
    brightness_scale: f32,
    hide_clouds: bool,
    mut on_progress: F,
) -> Result<(Vec<(String, String)>, Vec<String>), String>
where
    F: FnMut(usize, usize, &str),
{
    ensure_rl_closed_for_write(cooked_dir)?;
    let mut succeeded = Vec::new();
    let mut skipped = Vec::new();
    let total = arenas.len();
    for (idx, (title, pkg)) in arenas.iter().enumerate() {
        on_progress(idx + 1, total, title);
        match inject_custom_sky_into_arena(cooked_dir, pkg, sky_img, brightness_scale, hide_clouds) {
            Ok(_) => succeeded.push((title.clone(), pkg.clone())),
            Err(e) => skipped.push(format!("{}: {}", title, e)),
        }
    }
    Ok((succeeded, skipped))
}


#[cfg(test)]
mod zenith_tests {
    use super::*;

    #[test]
    fn one_colour_meets_overhead_and_the_horizon_is_untouched() {
        // Stripes from top to bottom, the worst case at the zenith.
        let src = RgbaImage::from_fn(64, 32, |x, _| if x < 32 { Rgba([200, 20, 80, 255]) } else { Rgba([10, 6, 20, 255]) });
        let mut sky = src.clone();
        settle_zenith(&mut sky);
        assert!((0..64).all(|x| sky.get_pixel(x, 0) == sky.get_pixel(0, 0)), "top row is one colour");
        assert_eq!(*sky.get_pixel(0, 0), Rgba([105, 13, 50, 255]), "and it is the row's average");
        for y in 16..32 {
            assert!((0..64).all(|x| sky.get_pixel(x, y) == src.get_pixel(x, y)), "lower half kept");
        }
        // Contrast only grows on the way down.
        let spread = |y| i32::from(sky.get_pixel(0, y).0[0]) - i32::from(sky.get_pixel(63, y).0[0]);
        assert!((1..16).all(|y| spread(y) >= spread(y - 1)));
        // Odd and tiny sizes do not panic.
        settle_zenith(&mut RgbaImage::new(1, 1));
        settle_zenith(&mut RgbaImage::new(3, 5));
    }

    /// Colour where SkySphere01 shows the shared side of two top triangles, seen from each of them.
    fn both_sides(img: &RgbaImage, seg: u32, t: f32) -> ([f32; 4], [f32; 4]) {
        let n = SPHERE01_SEGMENTS;
        let edge_u = seg as f32 / n;
        let left_u = ((seg as f32 + n - 1.0) % n) / n;
        let v = SPHERE01_CAP_V * t;
        // Triangle `seg` runs down this side at its own u; the triangle before it slants towards it.
        let right = sample_wrapped(img, edge_u + 0.5 / img.width() as f32, v);
        let left = sample_wrapped(img, left_u + t / n - 0.5 / img.width() as f32, v);
        (left, right)
    }

    #[test]
    fn top_triangles_of_sky_sphere01_meet_without_seams() {
        // Colour changing all the way round, like a nebula drawn per direction: the worst case for the old pinwheel.
        let (w, h) = (2048u32, 1024u32);
        let src = RgbaImage::from_fn(w, h, |x, y| {
            let a = (x as f32 + 0.5) / w as f32 * std::f32::consts::TAU;
            let r = (y as f32 + 0.5) / h as f32;
            let c = |k: f32| (128.0 + 110.0 * (a * 3.0 + k).sin() * (r * 9.0).min(1.0)) as u8;
            Rgba([c(0.0), c(2.0), c(4.0), 255])
        });
        let worst = |img: &RgbaImage| {
            let mut m = 0.0f32;
            for seg in 0..20 {
                for i in 1..10 {
                    let (l, r) = both_sides(img, seg, i as f32 / 10.0);
                    m = m.max((0..3).map(|c| (l[c] - r[c]).abs()).fold(0.0, f32::max));
                }
            }
            m
        };
        assert!(worst(&src) > 40.0, "the plain picture does split");
        let mut fitted = src.clone();
        fit_cap_to_sky_sphere01(&mut fitted);
        assert!(worst(&fitted) < 4.0, "fitted picture meets: {}", worst(&fitted));
        let cap_rows = (SPHERE01_CAP_V * h as f32).ceil() as u32;
        assert!((cap_rows..h).all(|y| (0..w).all(|x| fitted.get_pixel(x, y) == src.get_pixel(x, y))), "rest of the sky kept");
        // Straight overhead every triangle shows the same colour.
        let top = (0..20).map(|s| sample_wrapped(&fitted, s as f32 / 20.0 + 0.001, 0.0005)).collect::<Vec<_>>();
        assert!(top.iter().all(|c| (0..3).all(|i| (c[i] - top[0][i]).abs() < 4.0)));
        fit_cap_to_sky_sphere01(&mut RgbaImage::new(1, 1));
        fit_cap_to_sky_sphere01(&mut RgbaImage::new(3, 5));
    }
}
