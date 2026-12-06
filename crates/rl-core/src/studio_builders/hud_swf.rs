//! "Full boost colour" for the boost meter, done in the HUD's own ActionScript (`SwfMovie HUD` in `GFX_Hud_SF.upk`).
//!
//! Why this is needed: the game draws the top segments of the meter (boost 81 to 100) from `boostmeter_filltintableportion`,
//! and `BoostMeterView` (tagame.hud) puts a colour transform on it at run time: the player's team colour
//! (`m_teamStyle.colorTransform`, built by `ColorUtils.getColorTransformFromHex(team, COLOR_MODE_ADD)`: multipliers 1 and the
//! team colour as the offset, so the game ADDS the team colour to whatever colour the picture has). A recoloured picture
//! therefore comes out as picture colour + team colour (a green picture on the blue team gives sky blue) and the player cannot
//! pick the result. The same transform also colours the number's outline, the BOOST label and the glow behind the meter.
//!
//! What we do (all edits keep every length, so no offset in the movie moves):
//! 1. `onTeamColorChanged` and `onBoostChanged` read `m_teamStyle.colorTransform` (7 bytes). We make them read the class's
//!    own static `COLOR_BOOST_MAX` instead (`getlex`, then nops).
//! 2. The static initialiser builds `COLOR_BOOST_MAX = new ColorTransform(0, .6, .49, 1, 255, 64, 64, 0)` with 8 pushes in
//!    17 bytes. We rewrite those pushes to `(1, 1, 1, 1, R, G, B, 0)`: the same adding transform the team style uses, with
//!    the player's colour. The picture is then drawn black (plus highlights), so the segments come out as exactly that colour.
//!
//! Every spot is found by parsing the movie (SWF tags, then the ABC constant pool, classes and method bodies) and checked
//! against the exact instruction sequence we expect. If anything differs (a game update), nothing is written and the caller
//! gets an error, so a changed game never gets a half patched file.

use std::collections::HashMap;

type Res<T> = Result<T, String>;

struct Rd<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Rd<'a> {
    fn new(b: &'a [u8], i: usize) -> Self {
        Self { b, i }
    }
    fn u8(&mut self) -> Res<u8> {
        let v = *self.b.get(self.i).ok_or("movie ends early")?;
        self.i += 1;
        Ok(v)
    }
    fn u30(&mut self) -> Res<u32> {
        let (mut r, mut s) = (0u32, 0u32);
        loop {
            let b = self.u8()?;
            if s < 35 {
                r |= ((b & 0x7f) as u32) << s;
            }
            s += 7;
            if b & 0x80 == 0 {
                return Ok(r);
            }
            if s > 35 {
                return Err("bad variable length number".into());
            }
        }
    }
    fn skip(&mut self, n: usize) -> Res<()> {
        if self.i + n > self.b.len() {
            return Err("movie ends early".into());
        }
        self.i += n;
        Ok(())
    }
}

#[derive(Clone, Debug)]
enum Mn {
    Q { ns: u32, name: u32 },
    Multi { name: u32 },
    Other,
}

struct Trait {
    kind: u8,
    name: u32,
    /// Method index for method, getter and setter traits.
    method: u32,
}

struct Abc {
    strings: Vec<String>,
    ns: Vec<(u8, u32)>,
    mns: Vec<Mn>,
    /// (name multiname, traits) per class.
    instances: Vec<(u32, Vec<Trait>)>,
    /// (static initialiser method, static traits) per class.
    classes: Vec<(u32, Vec<Trait>)>,
    /// method index -> (code start, code length) relative to the ABC block.
    bodies: HashMap<u32, (usize, usize)>,
}

fn read_traits(r: &mut Rd) -> Res<Vec<Trait>> {
    let n = r.u30()?;
    let mut out = Vec::new();
    for _ in 0..n {
        let name = r.u30()?;
        let kb = r.u8()?;
        let kind = kb & 0x0f;
        let mut method = 0;
        match kind {
            0 | 6 => {
                r.u30()?;
                r.u30()?;
                if r.u30()? != 0 {
                    r.u8()?;
                }
            }
            1 | 2 | 3 => {
                r.u30()?;
                method = r.u30()?;
            }
            4 | 5 => {
                r.u30()?;
                r.u30()?;
            }
            _ => return Err(format!("unknown trait kind {kind}")),
        }
        if (kb >> 4) & 4 != 0 {
            let c = r.u30()?;
            for _ in 0..c {
                r.u30()?;
            }
        }
        out.push(Trait { kind, name, method });
    }
    Ok(out)
}

impl Abc {
    fn parse(b: &[u8]) -> Res<Abc> {
        let mut r = Rd::new(b, 4);
        let n = r.u30()?;
        for _ in 1..n.max(1) {
            r.u30()?;
        }
        let n = r.u30()?;
        for _ in 1..n.max(1) {
            r.u30()?;
        }
        let n = r.u30()?;
        r.skip(8 * (n.max(1) as usize - 1))?;
        let n = r.u30()?;
        let mut strings = vec![String::new()];
        for _ in 1..n.max(1) {
            let l = r.u30()? as usize;
            let s = b.get(r.i..r.i + l).ok_or("movie ends early")?;
            strings.push(String::from_utf8_lossy(s).into_owned());
            r.skip(l)?;
        }
        let n = r.u30()?;
        let mut ns = vec![(0u8, 0u32)];
        for _ in 1..n.max(1) {
            let k = r.u8()?;
            ns.push((k, r.u30()?));
        }
        let n = r.u30()?;
        for _ in 1..n.max(1) {
            let c = r.u30()?;
            for _ in 0..c {
                r.u30()?;
            }
        }
        let n = r.u30()?;
        let mut mns = vec![Mn::Other];
        for _ in 1..n.max(1) {
            let k = r.u8()?;
            mns.push(match k {
                0x07 | 0x0D => {
                    let ns = r.u30()?;
                    let name = r.u30()?;
                    Mn::Q { ns, name }
                }
                0x0F | 0x10 => {
                    r.u30()?;
                    Mn::Other
                }
                0x11 | 0x12 => Mn::Other,
                0x09 | 0x0E => {
                    let name = r.u30()?;
                    r.u30()?;
                    Mn::Multi { name }
                }
                0x1B | 0x1C => {
                    r.u30()?;
                    Mn::Other
                }
                0x1D => {
                    r.u30()?;
                    let c = r.u30()?;
                    for _ in 0..c {
                        r.u30()?;
                    }
                    Mn::Other
                }
                _ => return Err(format!("unknown multiname kind {k}")),
            });
        }
        // Methods.
        let n = r.u30()?;
        for _ in 0..n {
            let pc = r.u30()?;
            r.u30()?;
            for _ in 0..pc {
                r.u30()?;
            }
            r.u30()?;
            let flags = r.u8()?;
            if flags & 0x08 != 0 {
                let oc = r.u30()?;
                for _ in 0..oc {
                    r.u30()?;
                    r.u8()?;
                }
            }
            if flags & 0x80 != 0 {
                for _ in 0..pc {
                    r.u30()?;
                }
            }
        }
        // Metadata.
        let n = r.u30()?;
        for _ in 0..n {
            r.u30()?;
            let c = r.u30()?;
            for _ in 0..c {
                r.u30()?;
                r.u30()?;
            }
        }
        // Classes.
        let nclass = r.u30()?;
        let mut instances = Vec::new();
        for _ in 0..nclass {
            let name = r.u30()?;
            r.u30()?;
            let fl = r.u8()?;
            if fl & 0x08 != 0 {
                r.u30()?;
            }
            let ic = r.u30()?;
            for _ in 0..ic {
                r.u30()?;
            }
            r.u30()?;
            instances.push((name, read_traits(&mut r)?));
        }
        let mut classes = Vec::new();
        for _ in 0..nclass {
            let init = r.u30()?;
            classes.push((init, read_traits(&mut r)?));
        }
        let ns_count = r.u30()?;
        for _ in 0..ns_count {
            r.u30()?;
            read_traits(&mut r)?;
        }
        let nb = r.u30()?;
        let mut bodies = HashMap::new();
        for _ in 0..nb {
            let m = r.u30()?;
            for _ in 0..4 {
                r.u30()?;
            }
            let cl = r.u30()? as usize;
            let start = r.i;
            r.skip(cl)?;
            bodies.insert(m, (start, cl));
            let ec = r.u30()?;
            for _ in 0..ec {
                for _ in 0..5 {
                    r.u30()?;
                }
            }
            read_traits(&mut r)?;
        }
        Ok(Abc { strings, ns, mns, instances, classes, bodies })
    }

    fn local(&self, mn: u32) -> Option<&str> {
        match self.mns.get(mn as usize)? {
            Mn::Q { name, .. } | Mn::Multi { name } => self.strings.get(*name as usize).map(|s| s.as_str()),
            Mn::Other => None,
        }
    }

    fn find_boost_class(&self) -> Option<usize> {
        self.instances.iter().position(|(mn, _)| match self.mns.get(*mn as usize) {
            Some(Mn::Q { ns, name }) => {
                self.strings.get(*name as usize).map(|s| s == "BoostMeterView").unwrap_or(false)
                    && self.ns.get(*ns as usize).and_then(|(_, n)| self.strings.get(*n as usize)).map(|s| s == "tagame.hud").unwrap_or(false)
            }
            _ => false,
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Ins {
    pos: usize,
    len: usize,
    op: u8,
    a: u32,
    b: u32,
}

/// Splits a method body into instructions (positions relative to the body).
fn walk(code: &[u8]) -> Res<Vec<Ins>> {
    let mut out = Vec::new();
    let mut r = Rd::new(code, 0);
    while r.i < code.len() {
        let pos = r.i;
        let op = r.u8()?;
        let (mut a, mut b) = (0, 0);
        match op {
            0x04 | 0x05 | 0x59 | 0x5D | 0x5E | 0x5F | 0x60 | 0x61 | 0x66 | 0x68 | 0x6A | 0x80 | 0x86 | 0xB2 => a = r.u30()?,
            0x45 | 0x46 | 0x4A | 0x4C | 0x4E | 0x4F => {
                a = r.u30()?;
                b = r.u30()?;
            }
            0x06 | 0x08 | 0x25 | 0x2C | 0x2D | 0x2E | 0x2F | 0x31 | 0x40 | 0x41 | 0x42 | 0x49 | 0x55 | 0x56 | 0x58 | 0x5A | 0x62 | 0x63 | 0x6C
            | 0x6D | 0x6E | 0x6F | 0x92 | 0x94 | 0xC2 | 0xC3 | 0xF0 | 0xF1 | 0xF2 => a = r.u30()?,
            0x24 | 0x65 => a = r.u8()? as u32,
            0x43 | 0x44 | 0x32 => {
                a = r.u30()?;
                b = r.u30()?;
            }
            0x0C..=0x1A => r.skip(3)?,
            0x1B => {
                r.skip(3)?;
                let c = r.u30()? as usize;
                r.skip(3 * (c + 1))?;
            }
            0xEF => {
                r.u8()?;
                r.u30()?;
                r.u8()?;
                r.u30()?;
            }
            _ => {}
        }
        out.push(Ins { pos, len: r.i - pos, op, a, b });
    }
    Ok(out)
}

fn enc_u30(mut v: u32) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return out;
        }
        out.push(b | 0x80);
    }
}

/// Pushes one 0..255 number the way the game's own code does: `pushbyte` up to 127, `pushshort` above.
fn push_small(out: &mut Vec<u8>, v: u8) {
    if v <= 127 {
        out.extend([0x24, v]);
    } else {
        out.push(0x25);
        out.extend(enc_u30(v as u32));
    }
}

/// The 8 arguments of `new ColorTransform(1, 1, 1, 1, r, g, b, 0)`: 1 and three dups, the colour, then 0.
fn adding_args(rgb: [u8; 3]) -> Vec<u8> {
    let mut out = vec![0x24, 0x01, 0x2A, 0x2A, 0x2A];
    for v in rgb {
        push_small(&mut out, v);
    }
    out.extend([0x24, 0x00]);
    out
}

/// One edit: absolute offset into the ABC block and the bytes to write over the same length.
struct Edit {
    at: usize,
    bytes: Vec<u8>,
}

fn plan_abc(abc: &Abc, block: &[u8], rgb: [u8; 3]) -> Res<Vec<Edit>> {
    let ci = abc.find_boost_class().ok_or("no BoostMeterView")?;
    let body_of = |m: u32| -> Res<(usize, &[u8])> {
        let (s, l) = *abc.bodies.get(&m).ok_or("method has no body")?;
        Ok((s, &block[s..s + l]))
    };
    let mut edits = Vec::new();

    // 1. m_teamStyle.colorTransform -> COLOR_BOOST_MAX, in both methods that colour the meter.
    for method_name in ["onTeamColorChanged", "onBoostChanged"] {
        let t = abc.instances[ci]
            .1
            .iter()
            .find(|t| t.kind == 1 && abc.local(t.name) == Some(method_name))
            .ok_or_else(|| format!("{method_name} not found"))?;
        let (start, code) = body_of(t.method)?;
        let ins = walk(code)?;
        // The game's own `getlex COLOR_BOOST_MAX` in this method gives the exact operand to reuse.
        let getlex = ins
            .iter()
            .find(|i| i.op == 0x60 && abc.local(i.a) == Some("COLOR_BOOST_MAX"))
            .ok_or_else(|| format!("{method_name}: COLOR_BOOST_MAX not read"))?;
        let mut new_code = vec![0x60];
        new_code.extend_from_slice(&code[getlex.pos + 1..getlex.pos + getlex.len]);
        let mut found = 0;
        for w in ins.windows(3) {
            if w[0].op == 0xD0
                && w[1].op == 0x66
                && abc.local(w[1].a) == Some("m_teamStyle")
                && w[2].op == 0x66
                && abc.local(w[2].a) == Some("colorTransform")
            {
                let old_len = w[2].pos + w[2].len - w[0].pos;
                if old_len < new_code.len() {
                    return Err(format!("{method_name}: no room for the colour read"));
                }
                let mut bytes = new_code.clone();
                bytes.resize(old_len, 0x02); // nop
                edits.push(Edit { at: start + w[0].pos, bytes });
                found += 1;
            }
        }
        if found != 1 {
            return Err(format!("{method_name}: expected 1 team colour read, found {found}"));
        }
    }

    // 2. COLOR_BOOST_MAX = new ColorTransform(1, 1, 1, 1, r, g, b, 0) in the static initialiser.
    let (start, code) = body_of(abc.classes[ci].0)?;
    let ins = walk(code)?;
    let j = ins
        .iter()
        .position(|i| i.op == 0x5E && abc.local(i.a) == Some("COLOR_BOOST_MAX"))
        .ok_or("COLOR_BOOST_MAX is not set up where expected")?;
    let (Some(new_ct), Some(_)) = (ins.get(j + 1), ins.get(j + 2)) else { return Err("static initialiser ends early".into()) };
    if new_ct.op != 0x5D || abc.local(new_ct.a) != Some("ColorTransform") {
        return Err("COLOR_BOOST_MAX is not a new ColorTransform".into());
    }
    let k = ins[j + 2..]
        .iter()
        .position(|i| i.op == 0x4A && abc.local(i.a) == Some("ColorTransform") && i.b == 8)
        .ok_or("ColorTransform call with 8 numbers not found")?
        + j
        + 2;
    let area_start = new_ct.pos + new_ct.len;
    let area_end = ins[k].pos;
    let mut args = adding_args(rgb);
    if args.len() > area_end - area_start {
        return Err("no room for the colour numbers".into());
    }
    args.resize(area_end - area_start, 0x02);
    edits.push(Edit { at: start + area_start, bytes: args });
    Ok(edits)
}

/// Finds the movie inside an export's bytes and returns its start. Only the uncompressed form can be edited in place.
fn find_movie(export: &[u8]) -> Res<usize> {
    let limit = export.len().min(4096);
    for i in 0..limit.saturating_sub(8) {
        let sig = &export[i..i + 3];
        if (sig == b"GFX" || sig == b"FWS") && export[i + 3] >= 1 && export[i + 3] <= 60 {
            return Ok(i);
        }
        if sig == b"CFX" || sig == b"CWS" {
            return Err("the HUD movie is compressed, cannot edit it in place".into());
        }
    }
    Err("no movie found in the export".into())
}

/// The DoABC blocks of a movie: (start, end) inside `movie`.
fn abc_blocks(movie: &[u8]) -> Res<Vec<(usize, usize)>> {
    let nbits = (*movie.get(8).ok_or("movie ends early")? >> 3) as usize;
    let mut pos = 8 + (5 + 4 * nbits + 7) / 8 + 4;
    let mut out = Vec::new();
    while pos + 2 <= movie.len() {
        let h = u16::from_le_bytes([movie[pos], movie[pos + 1]]);
        pos += 2;
        let (ty, mut len) = ((h >> 6) as u32, (h & 63) as usize);
        if len == 63 {
            len = u32::from_le_bytes(movie.get(pos..pos + 4).ok_or("movie ends early")?.try_into().unwrap()) as usize;
            pos += 4;
        }
        if ty == 0 {
            break;
        }
        let end = pos + len;
        if end > movie.len() {
            return Err("tag runs past the movie".into());
        }
        if ty == 82 {
            // flags (4 bytes), then the name, zero ended.
            let mut q = pos + 4;
            while q < end && movie[q] != 0 {
                q += 1;
            }
            out.push((q + 1, end));
        }
        pos = end;
    }
    Ok(out)
}

/// Makes the full boost part of the meter use `rgb` instead of the team colour. `export` is the raw serial data of the
/// `SwfMovie` export. Returns how many places were edited: 0 when this movie has no boost meter (other HUD packages),
/// 3 on success. On `Err` nothing was changed.
pub fn recolour_full_boost(export: &mut [u8], rgb: [u8; 3]) -> Res<usize> {
    let start = find_movie(export)?;
    let movie_len = export.len() - start;
    let blocks = abc_blocks(&export[start..start + movie_len])?;
    let mut all: Vec<usize> = Vec::new();
    let mut writes: Vec<(usize, Vec<u8>)> = Vec::new();
    for (s, e) in blocks {
        let block = &export[start + s..start + e];
        let abc = Abc::parse(block)?;
        if abc.find_boost_class().is_none() {
            continue;
        }
        for ed in plan_abc(&abc, block, rgb)? {
            all.push(ed.at);
            writes.push((start + s + ed.at, ed.bytes));
        }
    }
    for (at, bytes) in &writes {
        export[*at..*at + bytes.len()].copy_from_slice(bytes);
    }
    Ok(all.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn u30_roundtrip() {
        for v in [0u32, 1, 127, 128, 255, 16383, 16384, 1 << 29] {
            let e = enc_u30(v);
            assert_eq!(Rd::new(&e, 0).u30().unwrap(), v);
        }
    }

    #[test]
    fn adding_args_fit_and_decode() {
        for rgb in [[0u8, 0, 0], [255, 255, 255], [60, 200, 9], [128, 127, 129]] {
            let a = adding_args(rgb);
            assert!(a.len() <= 17, "{rgb:?} needs {} bytes", a.len());
            let ins = walk(&a).unwrap();
            // 1, dup, dup, dup, r, g, b, 0
            assert_eq!(ins.len(), 8);
            let shown: Vec<u32> = ins.iter().filter(|i| i.op == 0x24 || i.op == 0x25).map(|i| i.a).collect();
            assert_eq!(shown, vec![1, rgb[0] as u32, rgb[1] as u32, rgb[2] as u32, 0]);
        }
    }

    #[test]
    fn compressed_movie_is_refused() {
        let mut data = vec![0u8; 64];
        data[10..14].copy_from_slice(b"CFX\x14");
        assert!(recolour_full_boost(&mut data, [1, 2, 3]).is_err());
    }

    /// With the real HUD package: `UNDERGLOW_TEST_HUD_UPK=/path/GFX_Hud_SF.upk cargo test -p rl_swapper hud_swf`.
    #[test]
    fn patches_real_hud_movie() {
        let Ok(path) = std::env::var("UNDERGLOW_TEST_HUD_UPK") else { return };
        let (upk, _) = crate::upk_engine::unpack_upk_from_disk(std::path::Path::new(&path)).unwrap();
        let exp = upk.exports.iter().find(|e| upk.export_class_name(e) == "SwfMovie").expect("SwfMovie");
        let mut bytes = upk.file_bytes[exp.serial_offset..exp.serial_offset + exp.serial_size].to_vec();
        let before = bytes.clone();
        assert_eq!(recolour_full_boost(&mut bytes, [60, 200, 9]).unwrap(), 3);
        assert_eq!(before.len(), bytes.len());
        let changed = before.iter().zip(&bytes).filter(|(a, b)| a != b).count();
        assert!(changed > 0 && changed < 60, "changed {changed} bytes");
        // The spots are gone now, so a second run must refuse and leave the bytes alone (it always starts from the pristine file).
        let once = bytes.clone();
        assert!(recolour_full_boost(&mut bytes, [60, 200, 9]).is_err());
        assert_eq!(once, bytes);
        // The patched movie still parses, and the static initialiser now builds the colour we asked for.
        let start = find_movie(&bytes).unwrap();
        let (s, e) = abc_blocks(&bytes[start..]).unwrap()[0];
        let block = &bytes[start + s..start + e];
        let abc = Abc::parse(block).unwrap();
        let ci = abc.find_boost_class().unwrap();
        let (cs, cl) = abc.bodies[&abc.classes[ci].0];
        let ins = walk(&block[cs..cs + cl]).unwrap();
        let j = ins.iter().position(|i| i.op == 0x5E && abc.local(i.a) == Some("COLOR_BOOST_MAX")).unwrap();
        let nums: Vec<u32> = ins[j + 2..].iter().take_while(|i| i.op != 0x4A).filter(|i| i.op == 0x24 || i.op == 0x25).map(|i| i.a).collect();
        assert_eq!(nums, vec![1, 60, 200, 9, 0]);
    }
}
