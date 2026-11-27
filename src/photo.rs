//! TIFF and PSD pictures, read to be handed to an engine that does not read them. What is kept is what a game
//! texture is saved as: grey or colour, with or without alpha, 8 or 16 bits (of 16 the upper 8 are kept).
use crate::art::{self, Pic, AREA, SIDE};
use std::path::Path;

/// Whether `load` may make a picture of a file of this name that `art` does not read.
pub fn is(name: &str) -> bool { matches!(crate::exts::ending(name).as_str(), "tif" | "tiff" | "psd") }
/// Any picture afk can read.
pub fn load(p: &Path) -> Option<Pic> {
    let name = p.to_string_lossy();
    if !is(&name) { return art::load(p).ok(); }
    let b = std::fs::read(p).ok()?;
    if crate::exts::ending(&name) == "psd" { psd(&b) } else { tiff(&b) }
}
fn sized(w: usize, h: usize) -> bool { w > 0 && h > 0 && w <= SIDE && h <= SIDE && w * h <= AREA }
/// PackBits, until `want` bytes are made.
fn unpacked(b: &[u8], want: usize, o: &mut Vec<u8>) -> Option<()> {
    let (mut at, end) = (0, o.len() + want);
    while o.len() < end {
        let n = *b.get(at)? as i8;
        at += 1;
        if n >= 0 {
            let many = n as usize + 1;
            o.extend_from_slice(b.get(at..at + many)?);
            at += many;
        } else if n != -128 {
            let c = *b.get(at)?;
            o.resize(o.len() + 1 - n as isize as usize, c);
            at += 1;
        }
    }
    o.truncate(end);
    Some(())
}
/// LZW as TIFF writes it: codes from the top bit, widening one code early.
fn lzw(b: &[u8], want: usize) -> Option<Vec<u8>> {
    // each code past the first 258 is an earlier one and one byte more
    let (mut before, mut last, mut first, mut long) = (vec![0u16; 4096], vec![0u8; 4096], vec![0u8; 4096], vec![1usize; 4096]);
    for i in 0..256 { (last[i], first[i]) = (i as u8, i as u8); }
    let (mut o, mut at, mut held, mut bits) = (Vec::new(), 0, 0u32, 0u32);
    let (mut width, mut next, mut prev) = (9u32, 258usize, None::<usize>);
    while o.len() < want {
        while bits < width { held = held << 8 | *b.get(at)? as u32; bits += 8; at += 1; }
        let code = (held >> (bits - width) & ((1 << width) - 1)) as usize;
        bits -= width;
        if code == 257 { break; }
        if code == 256 { (width, next, prev) = (9, 258, None); continue; }
        if let Some(p) = prev {
            if code > next { return None; }
            if next < 4096 {
                (before[next], first[next], long[next]) = (p as u16, first[p], long[p] + 1);
                last[next] = if code == next { first[p] } else { first[code] };
                next += 1;
                if next == (1 << width) - 1 && width < 12 { width += 1; }
            }
        } else if code > 255 { return None; }
        let from = o.len();
        o.resize(from + long[code], 0);
        let mut c = code;
        for i in (from..o.len()).rev() { o[i] = last[c]; c = before[c] as usize; }
        prev = Some(code);
    }
    o.truncate(want);
    Some(o)
}
/// TIFF: the first picture in it, in strips, its colours side by side.
pub fn tiff(b: &[u8]) -> Option<Pic> {
    let big = match b.get(..4)? { b"II*\0" => false, b"MM\0*" => true, _ => return None };
    let two = |o: usize| -> Option<u16> { let x = b.get(o..o.checked_add(2)?)?.try_into().ok()?; Some(if big { u16::from_be_bytes(x) } else { u16::from_le_bytes(x) }) };
    let four = |o: usize| -> Option<u32> { let x = b.get(o..o.checked_add(4)?)?.try_into().ok()?; Some(if big { u32::from_be_bytes(x) } else { u32::from_le_bytes(x) }) };
    let dir = four(4)? as usize;
    let entries = two(dir)? as usize;
    // a directory cut short would leave what it lost at its usual value
    b.get(dir..dir.checked_add(2 + entries * 12)?)?;
    // the values of a tag; none of the ones read here has more than a picture has rows
    let tag = |id: u16| -> Option<Vec<usize>> {
        let e = (0..entries).map(|i| dir + 2 + i * 12).find(|e| two(*e) == Some(id))?;
        let each = match two(e + 2)? { 1 => 1, 3 => 2, 4 => 4, _ => return None };
        let n = four(e + 4)? as usize;
        if n > SIDE { return None; }
        let from = if n * each <= 4 { e + 8 } else { four(e + 8)? as usize };
        (0..n).map(|i| { let o = from.checked_add(i * each)?; Some(match each { 1 => *b.get(o)? as usize, 2 => two(o)? as usize, _ => four(o)? as usize }) }).collect()
    };
    let one = |id: u16, or: usize| tag(id).and_then(|v| v.first().copied()).unwrap_or(or);
    let (w, h, spp, kind) = (one(256, 0), one(257, 0), one(277, 1), one(262, 9));
    let depths = tag(258)?;
    let depth = *depths.first()?;
    let (how, guess) = (one(259, 1), one(317, 1));
    let colours = match kind { 0 | 1 => 1, 2 => 3, _ => return None };
    // in order: sizes, whole numbers, colours side by side, upright, bits from the top
    if !sized(w, h) || spp < colours || spp > 8 || !matches!(depth, 8 | 16) || depths.iter().any(|d| *d != depth) { return None; }
    if one(339, 1) != 1 || one(284, 1) != 1 && spp > 1 || one(274, 1) != 1 || one(266, 1) != 1 || !matches!(guess, 1 | 2) { return None; }
    let bytes = depth / 8;
    let row = w * spp * bytes;
    if row * h > AREA * 8 { return None; }
    let rows = one(278, h).clamp(1, h);
    let (offs, lens) = (tag(273)?, tag(279)?);
    let mut d: Vec<u8> = Vec::new();
    for s in 0..h.div_ceil(rows) {
        let want = rows.min(h - s * rows) * row;
        // no way of packing makes a strip twice as long
        let (from, n) = (*offs.get(s)?, (*lens.get(s)?).min(want * 2 + 1024));
        let strip = b.get(from..from.checked_add(n)?)?;
        match how {
            1 => d.extend_from_slice(strip.get(..want)?),
            5 => { let o = lzw(strip, want)?; if o.len() < want { return None; } d.extend_from_slice(&o); }
            8 | 32946 => { let o = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(strip, want + 64).ok()?; d.extend_from_slice(o.get(..want)?); }
            32773 => unpacked(strip, want, &mut d)?,
            _ => return None,
        }
    }
    // each sample written as how far it is from the one to its left
    if guess == 2 {
        for r in d.chunks_exact_mut(row) {
            for i in spp..w * spp {
                if bytes == 1 { r[i] = r[i].wrapping_add(r[i - spp]); continue; }
                let get = |r: &[u8], i: usize| { let x = [r[i * 2], r[i * 2 + 1]]; if big { u16::from_be_bytes(x) } else { u16::from_le_bytes(x) } };
                let v = get(r, i).wrapping_add(get(r, i - spp));
                r[i * 2..i * 2 + 2].copy_from_slice(&if big { v.to_be_bytes() } else { v.to_le_bytes() });
            }
        }
    }
    let upper = if bytes == 2 && !big { 1 } else { 0 };
    let mut o = Pic::new(w, h, [0, 0, 0, 255]);
    for (p, s) in o.px.iter_mut().zip(d.chunks_exact(spp * bytes)) {
        let v = |c: usize| s[c * bytes + upper];
        if colours == 3 { *p = [v(0), v(1), v(2), 255]; } else { let g = if kind == 0 { 255 - v(0) } else { v(0) }; *p = [g, g, g, 255]; }
        if spp > colours { p[3] = v(colours); }
    }
    Some(o)
}
/// PSD: the picture of all its layers together, which is saved after them.
pub fn psd(b: &[u8]) -> Option<Pic> {
    let two = |o: usize| Some(u16::from_be_bytes(b.get(o..o.checked_add(2)?)?.try_into().ok()?) as usize);
    let four = |o: usize| Some(u32::from_be_bytes(b.get(o..o.checked_add(4)?)?.try_into().ok()?) as usize);
    if !b.starts_with(b"8BPS\0\x01") { return None; }
    let (channels, h, w, depth, kind) = (two(12)?, four(14)?, four(18)?, two(22)?, two(24)?);
    let colours = match kind { 1 => 1, 3 => 3, _ => return None };
    if !sized(w, h) || channels < colours || channels > 56 || !matches!(depth, 8 | 16) { return None; }
    let mut at = 26usize;
    // the palette, the file's notes and the layers
    for _ in 0..3 { at = at.checked_add(4)?.checked_add(four(at)?)?; }
    let how = two(at)?;
    at += 2;
    // whole channels one after another; the first past the colours is the alpha
    let used = channels.min(colours + 1);
    let bytes = depth / 8;
    let row = w * bytes;
    let mut d: Vec<u8> = Vec::new();
    match how {
        0 => d.extend_from_slice(b.get(at..at.checked_add(used * h * row)?)?),
        1 => {
            // how long each packed row is, then the rows
            let mut from = at.checked_add(channels * h * 2)?;
            if from > b.len() { return None; }
            for y in 0..used * h {
                let n = two(at + y * 2)?;
                unpacked(b.get(from..from + n)?, row, &mut d)?;
                from += n;
            }
        }
        _ => return None,
    }
    let mut o = Pic::new(w, h, [0, 0, 0, 255]);
    for (i, p) in o.px.iter_mut().enumerate() {
        let v = |c: usize| d[(c * w * h + i) * bytes];
        if colours == 3 { *p = [v(0), v(1), v(2), 255]; } else { *p = [v(0), v(0), v(0), 255]; }
        if used > colours { p[3] = v(colours); }
    }
    Some(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// LZW as a TIFF writer makes it, so the table fills, widens and starts over as in a real file.
    fn squeezed(data: &[u8]) -> Vec<u8> {
        let (mut o, mut held, mut bits) = (Vec::new(), 0u64, 0u32);
        let mut put = |code: usize, width: u32| { held = held << width | code as u64; bits += width; while bits >= 8 { o.push((held >> (bits - 8)) as u8); bits -= 8; } };
        let mut known = std::collections::HashMap::new();
        let (mut next, mut width, mut run) = (258usize, 9u32, None::<usize>);
        put(256, width);
        for &c in data {
            let Some(r) = run else { run = Some(c as usize); continue };
            if let Some(&k) = known.get(&(r, c)) { run = Some(k); continue; }
            put(r, width);
            known.insert((r, c), next);
            next += 1;
            if next == 4094 { put(256, width); known.clear(); (next, width) = (258, 9); } else if next == 1 << width { width += 1; }
            run = Some(c as usize);
        }
        if let Some(r) = run { put(r, width); next += 1; if next == 1 << width { width += 1; } }
        put(257, width);
        put(0, 7);
        o
    }
    struct Made { w: u32, h: u32, spp: u16, depth: u16, how: u16, guess: u16, big: bool, rows: u32, kind: u16 }
    /// A TIFF of these samples, given a row at a time from the top.
    fn made(m: &Made, samples: &[u16]) -> Vec<u8> {
        let two = |v: u16| if m.big { v.to_be_bytes() } else { v.to_le_bytes() };
        let four = |v: u32| if m.big { v.to_be_bytes() } else { v.to_le_bytes() };
        let row = (m.w * m.spp as u32) as usize;
        let mut file = if m.big { b"MM\0*".to_vec() } else { b"II*\0".to_vec() };
        file.extend([0; 4]);
        let (mut offs, mut lens) = (Vec::new(), Vec::new());
        for strip in samples.chunks(row * m.rows as usize) {
            let mut raw = Vec::new();
            for r in strip.chunks(row) {
                for i in 0..row {
                    let v = if m.guess == 2 && i >= m.spp as usize { r[i].wrapping_sub(r[i - m.spp as usize]) } else { r[i] };
                    if m.depth == 8 { raw.push(v as u8); } else { raw.extend(two(v)); }
                }
            }
            let packed = match m.how {
                5 => squeezed(&raw),
                8 => miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6),
                // rows of one byte over and over, and rows as they are
                32773 => raw.chunks(100).flat_map(|c| if c.iter().all(|x| *x == c[0]) && c.len() > 1 { vec![(1 - c.len() as isize) as u8, c[0]] } else { let mut v = vec![c.len() as u8 - 1]; v.extend(c); v }).collect(),
                _ => raw,
            };
            offs.push(file.len() as u32);
            lens.push(packed.len() as u32);
            file.extend(packed);
        }
        let mut list = |v: &[u32]| { if v.len() == 1 { return v[0]; } let at = file.len() as u32; for x in v { file.extend(four(*x)); } at };
        let (o, l) = (list(&offs), list(&lens));
        let depths = if m.spp > 2 { let at = file.len() as u32; for _ in 0..m.spp { file.extend(two(m.depth)); } at } else { 0 };
        let dir = file.len() as u32;
        file[4..8].copy_from_slice(&four(dir));
        let n = offs.len() as u32;
        let tags: [(u16, u16, u32, u32); 10] = [(256, 4, 1, m.w), (257, 4, 1, m.h), (258, 3, m.spp as u32, if m.spp > 2 { depths } else { m.depth as u32 }), (259, 3, 1, m.how as u32), (262, 3, 1, m.kind as u32), (273, 4, n, o), (277, 3, 1, m.spp as u32), (278, 4, 1, m.rows), (279, 4, n, l), (317, 3, 1, m.guess as u32)];
        file.extend(two(tags.len() as u16));
        for (id, kind, count, v) in tags {
            file.extend(two(id)); file.extend(two(kind)); file.extend(four(count));
            // a short value held in place sits at the front of its four bytes
            if kind == 3 && count <= 2 { file.extend(two(v as u16)); file.extend(two(if count == 2 { v as u16 } else { 0 })); } else { file.extend(four(v)); }
        }
        file.extend([0; 4]);
        file
    }
    /// Samples with long runs and much change, enough to fill the LZW table more than once.
    fn samples(n: usize, depth: u16) -> Vec<u16> {
        let mut x = 7u32;
        (0..n).map(|i| { x = x.wrapping_mul(1103515245).wrapping_add(12345); let v = if i / 500 % 3 == 0 { 40000 } else if i % 7 == 0 { x >> 16 } else { (i / 3) as u32 * 257 }; if depth == 8 { (v >> 8) as u16 } else { v as u16 } }).collect()
    }
    fn expected(m: &Made, s: &[u16]) -> Vec<[u8; 4]> {
        let up = |v: u16| if m.depth == 16 { (v >> 8) as u8 } else { v as u8 };
        s.chunks(m.spp as usize).map(|c| match (m.kind, m.spp) {
            (2, 3) => [up(c[0]), up(c[1]), up(c[2]), 255],
            (2, _) => [up(c[0]), up(c[1]), up(c[2]), up(c[3])],
            (k, n) => { let g = if k == 0 { 255 - up(c[0]) } else { up(c[0]) }; [g, g, g, if n > 1 { up(c[1]) } else { 255 }] }
        }).collect()
    }
    #[test]
    fn a_tiff_is_read_however_it_is_packed() {
        for (spp, kind) in [(3, 2), (4, 2), (1, 1), (1, 0), (2, 1)] {
            for depth in [8, 16] {
                for how in [1, 5, 8, 32773] {
                    for (guess, big) in [(1, false), (2, false), (2, true)] {
                        let m = Made { w: 97, h: 61, spp, depth, how, guess, big, rows: if how == 1 { 8 } else { 61 }, kind };
                        let s = samples(97 * 61 * spp as usize, depth);
                        let p = tiff(&made(&m, &s)).unwrap_or_else(|| panic!("spp {spp} depth {depth} how {how} guess {guess} big {big}"));
                        assert_eq!((p.w, p.h), (97, 61));
                        assert!(p.px == expected(&m, &s), "spp {spp} depth {depth} how {how} guess {guess} big {big}");
                    }
                }
            }
        }
    }
    /// A PSD of 3 by 2 with these channels, as it is or packed.
    fn layered(channels: u16, depth: u16, kind: u16, how: u16) -> Vec<u8> {
        let mut f = b"8BPS\0\x01\0\0\0\0\0\0".to_vec();
        f.extend(channels.to_be_bytes()); f.extend(2u32.to_be_bytes()); f.extend(3u32.to_be_bytes()); f.extend(depth.to_be_bytes()); f.extend(kind.to_be_bytes());
        for n in [0u32, 3, 5] { f.extend(n.to_be_bytes()); f.extend(vec![9; n as usize]); }
        f.extend(how.to_be_bytes());
        // channel c, pixel i holds 40 c + i
        let rows: Vec<Vec<u8>> = (0..channels as usize * 2).map(|y| (0..3).flat_map(|x| { let v = (y / 2 * 40 + y % 2 * 3 + x) as u8; if depth == 8 { vec![v] } else { vec![v, 200] } }).collect()).collect();
        if how == 0 { for r in &rows { f.extend(r); } return f; }
        let packed: Vec<Vec<u8>> = rows.iter().map(|r| { let mut v = vec![r.len() as u8 - 1]; v.extend(r); v }).collect();
        for p in &packed { f.extend((p.len() as u16).to_be_bytes()); }
        for p in &packed { f.extend(p); }
        f
    }
    #[test]
    fn a_psd_is_read_as_its_layers_look_together() {
        for depth in [8, 16] {
            for how in [0, 1] {
                let p = psd(&layered(3, depth, 3, how)).unwrap();
                assert_eq!((p.w, p.h, p.px[0], p.px[4]), (3, 2, [0, 40, 80, 255], [4, 44, 84, 255]), "depth {depth} how {how}");
                // a fourth channel is the alpha, and one past it is left
                assert_eq!(psd(&layered(5, depth, 3, how)).unwrap().px[5], [5, 45, 85, 125], "depth {depth} how {how}");
                assert_eq!(psd(&layered(1, depth, 1, how)).unwrap().px[2], [2, 2, 2, 255]);
                assert_eq!(psd(&layered(2, depth, 1, how)).unwrap().px[2], [2, 2, 2, 42]);
            }
        }
        assert!(psd(&layered(4, 8, 4, 0)).is_none(), "CMYK is not read");
    }
    #[test]
    fn a_damaged_picture_is_refused_and_never_stops_the_run() {
        let mut files: Vec<Vec<u8>> = [1, 5, 8, 32773].iter().map(|&how| { let m = Made { w: 13, h: 9, spp: 3, depth: 16, how, guess: 2, big: false, rows: 4, kind: 2 }; made(&m, &samples(13 * 9 * 3, 16)) }).collect();
        files.push(layered(4, 8, 3, 0));
        files.push(layered(4, 16, 3, 1));
        for (k, f) in files.iter().enumerate() {
            let read = |b: &[u8]| if k < 4 { tiff(b) } else { psd(b) };
            assert!(read(f).is_some());
            // a TIFF made here ends in its directory and four bytes that say no other follows
            for n in 0..f.len() - 4 { assert!(read(&f[..n]).is_none(), "file {k} cut to {n}"); }
            for at in 0..f.len() {
                for v in [0, 1, 0x7f, 0x80, 0xff] { let mut d = f.clone(); d[at] = v; let _ = read(&d); }
                if at + 4 <= f.len() { let mut d = f.clone(); d[at..at + 4].copy_from_slice(&[0xff; 4]); let _ = read(&d); }
            }
        }
        // sizes no picture has are refused before anything is made for them
        let m = Made { w: 100_000, h: 100_000, spp: 3, depth: 8, how: 1, guess: 1, big: false, rows: 1, kind: 2 };
        assert!(tiff(&made(&m, &vec![0; 300_000])).is_none());
        // even with all its bytes there, a row wider than any picture, or no row at all
        for (h, w) in [(1u32, SIDE as u32 + 1), (1, 0), (0x7fff_ffff, 0x7fff_ffff)] {
            let mut p = layered(3, 8, 3, 0);
            p[14..18].copy_from_slice(&h.to_be_bytes());
            p[18..22].copy_from_slice(&w.to_be_bytes());
            p.resize(p.len() + 3 * (SIDE + 1), 0);
            assert!(psd(&p).is_none(), "{w} by {h}");
        }
    }
}
