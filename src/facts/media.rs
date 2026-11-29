//! Sound length, picture size, OBJ size. Pictures and sounds read only the header or the tail.
use super::{Bounds, Facts, ID};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

pub fn read(path: &Path, ext: &str) -> Result<Facts, String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let len = f.metadata().map_err(|e| e.to_string())?.len();
    let cap = if matches!(ext, "jpg" | "jpeg") { 262144 } else { 4096 };
    let mut b = Vec::new();
    (&mut f).take(cap).read_to_end(&mut b).map_err(|e| e.to_string())?;
    let px = |p: Option<[u32; 2]>| p.map(|px| Facts { px, ..Default::default() });
    let ms = |m: Option<u32>| m.map(|ms| Facts { ms, ..Default::default() });
    match ext {
        "png" => px(png(&b)),
        "tga" => px(tga(&b)),
        "jpg" | "jpeg" => px(jpg(&b)),
        "wav" => ms(wav(&b, len)),
        "flac" => ms(flac(&b)),
        "ogg" => {
            let mut t = Vec::new();
            f.seek(SeekFrom::Start(len.saturating_sub(65536))).map_err(|e| e.to_string())?;
            f.read_to_end(&mut t).map_err(|e| e.to_string())?;
            ms(ogg(&b, &t))
        }
        _ => None,
    }.ok_or_else(|| "header not understood".into())
}
fn le(b: &[u8], o: usize) -> Option<u32> { Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?)) }
fn be(b: &[u8], o: usize) -> Option<u32> { Some(u32::from_be_bytes(b.get(o..o + 4)?.try_into().ok()?)) }
fn le16(b: &[u8], o: usize) -> Option<u32> { Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?) as u32) }
fn png(b: &[u8]) -> Option<[u32; 2]> {
    if !b.starts_with(b"\x89PNG") { return None; }
    Some([be(b, 16)?, be(b, 20)?])
}
fn tga(b: &[u8]) -> Option<[u32; 2]> { Some([le16(b, 12)?, le16(b, 14)?]) }
fn jpg(b: &[u8]) -> Option<[u32; 2]> {
    let mut p = 2;
    loop {
        if *b.get(p)? != 0xff { return None; }
        let m = *b.get(p + 1)?;
        let h = |o: usize| Some(u16::from_be_bytes(b.get(o..o + 2)?.try_into().ok()?) as u32);
        if (0xc0..=0xcf).contains(&m) && !matches!(m, 0xc4 | 0xc8 | 0xcc) { return Some([h(p + 7)?, h(p + 5)?]); }
        p += 2 + h(p + 2)? as usize;
    }
}
fn wav(b: &[u8], len: u64) -> Option<u32> {
    if !b.starts_with(b"RIFF") { return None; }
    let (mut p, mut rate) = (12usize, 0u64);
    while p + 8 <= b.len() {
        let n = le(b, p + 4)? as u64;
        match &b[p..p + 4] {
            b"fmt " => rate = le(b, p + 16)? as u64,
            b"data" => return Some((n.min(len.saturating_sub(p as u64 + 8)) * 1000).checked_div(rate)? as u32),
            _ => {}
        }
        p = p.checked_add(8 + (n + (n & 1)) as usize)?;
    }
    // a long header chunk before the sound: everything after the part read is close enough
    (len * 1000).checked_div(rate).map(|x| x as u32)
}
fn flac(b: &[u8]) -> Option<u32> {
    if !b.starts_with(b"fLaC") { return None; }
    let w = u64::from_be_bytes(b.get(18..26)?.try_into().ok()?);
    ((w & 0xf_ffff_ffff) * 1000).checked_div(w >> 44).map(|x| x as u32)
}
fn ogg(head: &[u8], tail: &[u8]) -> Option<u32> {
    let find = |b: &[u8], n: &[u8]| b.windows(n.len()).position(|w| w == n);
    let rate = match find(head, b"\x01vorbis") { Some(i) => le(head, i + 12)?, None => { find(head, b"OpusHead")?; 48000 } };
    let last = tail.windows(4).rposition(|w| w == b"OggS")?;
    let g = u64::from_le_bytes(tail.get(last + 6..last + 14)?.try_into().ok()?);
    g.checked_mul(1000)?.checked_div(rate as u64).map(|x| x as u32)
}
pub fn obj(path: &Path) -> Result<Facts, String> {
    let f = BufReader::new(File::open(path).map_err(|e| e.to_string())?);
    let (mut bb, mut tris) = (Bounds::empty(), 0u32);
    for l in f.split(b'\n') {
        let l = l.map_err(|e| e.to_string())?;
        let l = String::from_utf8_lossy(&l);
        let mut t = l.split_ascii_whitespace();
        match t.next() {
            Some("v") => {
                let v: Vec<f64> = t.take(3).filter_map(|x| x.parse().ok()).collect();
                if let [x, y, z] = v[..] { bb.add(&ID, [x, y, z]); }
            }
            Some("f") => tris += (t.count() as u32).saturating_sub(2),
            _ => {}
        }
    }
    if bb.is_empty() { return Err("no mesh in file".into()); }
    Ok(Facts { size: bb.size(1.0), tris, ..Default::default() })
}

/// The files an OBJ names, as it names them (untrusted): its materials files (`mtllib`), and the pictures each of
/// those names (`map_Kd`, `bump`, `norm` and the like), from the OBJ's folder.
pub fn obj_beside(path: &Path) -> Vec<String> {
    let read = |p: &Path| std::fs::metadata(p).ok().filter(|m| m.is_file() && m.len() <= 64 << 20).and_then(|_| std::fs::read(p).ok()).map(|b| String::from_utf8_lossy(&b).into_owned());
    // a name is the rest of the line, or its last word where options or several names come first
    let named = |rest: &str, base: &Path| -> Vec<String> {
        let rest = rest.trim().replace('\\', "/");
        if rest.is_empty() { return vec![]; }
        if base.join(&rest).is_file() { return vec![rest]; }
        rest.split_ascii_whitespace().last().map(|w| vec![w.to_string()]).unwrap_or_default()
    };
    let Some(dir) = path.parent() else { return vec![] };
    let Some(t) = read(path) else { return vec![] };
    let mut out = Vec::new();
    for l in t.lines().take(2_000_000) {
        let l = l.trim_start();
        let Some(rest) = l.strip_prefix("mtllib").filter(|r| r.starts_with([' ', '\t'])) else { continue };
        let names = { let r = rest.trim().replace('\\', "/"); if dir.join(&r).is_file() { vec![r] } else { r.split_ascii_whitespace().map(String::from).collect() } };
        for m in names {
            out.push(m.clone());
            let plain = !m.contains(':') && !m.contains("..") && !m.starts_with('/');
            let Some(mt) = plain.then(|| read(&dir.join(&m))).flatten() else { continue };
            let up = m.rsplit_once('/').map_or(String::new(), |x| format!("{}/", x.0));
            for ml in mt.lines() {
                let mut w = ml.trim_start().splitn(2, [' ', '\t']);
                let (k, rest) = (w.next().unwrap_or("").to_ascii_lowercase(), w.next().unwrap_or(""));
                if k.starts_with("map_") || matches!(k.as_str(), "bump" | "disp" | "decal" | "refl" | "norm") {
                    for p in named(rest, &dir.join(&up)) { out.push(format!("{up}{p}")); }
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out.truncate(1000);
    out
}

/// The triangles of an OBJ, a group an `o` or `g` line.
pub fn obj_mesh(path: &Path) -> Result<Vec<(String, Vec<[[f64; 3]; 3]>)>, String> {
    let s = std::fs::read(path).map_err(|e| e.to_string())?;
    let (mut v, mut out): (Vec<[f64; 3]>, Vec<(String, Vec<[[f64; 3]; 3]>)>) = (Vec::new(), vec![Default::default()]);
    for l in String::from_utf8_lossy(&s).lines() {
        let mut t = l.split_ascii_whitespace();
        match t.next() {
            Some("v") => {
                let q: Vec<f64> = t.take(3).filter_map(|x| x.parse().ok()).collect();
                if let [x, y, z] = q[..] { v.push([x, y, z]); }
            }
            Some("o" | "g") => out.push((t.collect::<Vec<_>>().join(" "), Vec::new())),
            Some("f") => {
                let at = |x: &str| { let k: i64 = x.split('/').next()?.parse().ok()?; v.get(if k < 0 { v.len() as i64 + k } else { k - 1 } as usize).copied() };
                let q: Vec<_> = t.filter_map(at).collect();
                for i in 1..q.len().saturating_sub(1) { out.last_mut().unwrap().1.push([q[0], q[i], q[i + 1]]); }
            }
            _ => {}
        }
    }
    out.retain(|x| !x.1.is_empty());
    if out.is_empty() { Err("no mesh in file".into()) } else { Ok(out) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::wav_bytes;
    #[test]
    fn headers() {
        let w = wav_bytes(1500);
        assert_eq!(wav(&w, w.len() as u64), Some(1500));
        let mut p = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        p.extend([0, 0, 1, 0, 0, 0, 0, 64]);
        assert_eq!(png(&p), Some([256, 64]));
        assert_eq!(jpg(&[0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xc0, 0, 11, 8, 0, 20, 0, 30]), Some([30, 20]));
        for n in 0..w.len().min(60) { let _ = wav(&w[..n], n as u64); }
    }
    #[test]
    fn ogg_length() {
        let mut h = b"OggS........\x01vorbis".to_vec();
        h.extend([0, 0, 0, 0, 2]);
        h.extend(44100u32.to_le_bytes());
        let mut t = b"OggS\0\0".to_vec();
        t.extend(88200u64.to_le_bytes());
        assert_eq!(ogg(&h, &t), Some(2000));
    }
}
