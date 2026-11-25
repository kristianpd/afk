//! Binary FBX: size, triangles, collision meshes, LODs, texture names, animation length.
use super::{counted, mul, Bounds, Facts, ID, M};
use std::collections::{BTreeSet, HashMap, HashSet};

enum P<'a> { I(i64), F(f64), S(&'a [u8]), A { t: u8, n: usize, enc: u32, data: &'a [u8] } }
impl P<'_> {
    fn f(&self) -> Option<f64> { match self { P::I(i) => Some(*i as f64), P::F(f) => Some(*f), _ => None } }
    fn i(&self) -> Option<i64> { match self { P::I(i) => Some(*i), _ => None } }
    fn s(&self) -> Option<&[u8]> { match self { P::S(s) => Some(s), _ => None } }
}
struct N<'a> { name: &'a [u8], p: Vec<P<'a>>, k: Vec<N<'a>> }

struct R<'a> { b: &'a [u8], big: bool }
impl<'a> R<'a> {
    fn take(&self, p: &mut usize, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(*p..p.checked_add(n)?)?;
        *p += n;
        Some(s)
    }
    fn u32(&self, p: &mut usize) -> Option<u32> { Some(u32::from_le_bytes(self.take(p, 4)?.try_into().ok()?)) }
    fn i64(&self, p: &mut usize) -> Option<i64> { Some(i64::from_le_bytes(self.take(p, 8)?.try_into().ok()?)) }
    fn word(&self, p: &mut usize) -> Option<usize> {
        if self.big { Some(self.i64(p)? as usize) } else { Some(self.u32(p)? as usize) }
    }
    /// A node, or None in the outer option for damage and in the inner one for the end-of-list marker.
    fn node(&self, p: &mut usize, depth: usize) -> Option<Option<N<'a>>> {
        let (end, np, pl) = (self.word(p)?, self.word(p)?, self.word(p)?);
        let nl = self.take(p, 1)?[0] as usize;
        if end == 0 { return Some(None); }
        if depth > 64 || end > self.b.len() || end < *p { return None; }
        let name = self.take(p, nl)?;
        let start = *p;
        let mut props = Vec::new();
        for _ in 0..np {
            let t = self.take(p, 1)?[0];
            props.push(match t {
                b'Y' => P::I(i16::from_le_bytes(self.take(p, 2)?.try_into().ok()?) as i64),
                b'C' | b'B' => P::I(self.take(p, 1)?[0] as i64),
                b'I' => P::I(self.u32(p)? as i32 as i64),
                b'F' => P::F(f32::from_bits(self.u32(p)?) as f64),
                b'D' => P::F(f64::from_bits(self.i64(p)? as u64)),
                b'L' => P::I(self.i64(p)?),
                b'S' | b'R' => { let n = self.u32(p)? as usize; P::S(self.take(p, n)?) }
                b'f' | b'd' | b'l' | b'i' | b'b' => {
                    let (n, enc, cl) = (self.u32(p)? as usize, self.u32(p)?, self.u32(p)? as usize);
                    let len = if enc != 0 { cl } else { n.checked_mul(width(t))? };
                    P::A { t, n, enc, data: self.take(p, len)? }
                }
                _ => return None,
            });
        }
        *p = start.checked_add(pl)?;
        let mut k = Vec::new();
        while *p < end {
            match self.node(p, depth + 1)? { Some(n) => k.push(n), None => break }
        }
        *p = end;
        Some(Some(N { name, p: props, k }))
    }
}
fn width(t: u8) -> usize { match t { b'd' | b'l' => 8, b'b' => 1, _ => 4 } }

fn raw(p: &P) -> Option<(u8, std::borrow::Cow<'static, [u8]>)> {
    let P::A { t, n, enc, data } = p else { return None };
    let want = n.checked_mul(width(*t))?;
    let v = if *enc == 0 { data.to_vec() } else { miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(data, want).ok()? };
    if v.len() != want { return None; }
    Some((*t, v.into()))
}
fn floats(p: &P) -> Option<Vec<f64>> {
    let (t, b) = raw(p)?;
    Some(match t {
        b'd' => b.chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect(),
        b'f' => b.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap()) as f64).collect(),
        _ => return None,
    })
}
fn ints(p: &P) -> Option<Vec<i32>> {
    let (t, b) = raw(p)?;
    if t != b'i' { return None; }
    Some(b.chunks_exact(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect())
}
fn name_of(b: &[u8]) -> String { String::from_utf8_lossy(b.split(|c| *c == 0).next().unwrap_or(b"")).into_owned() }

type Props = HashMap<Vec<u8>, Vec<f64>>;
fn p70(k: &[N]) -> Props {
    let mut d = Props::new();
    for n in k.iter().filter(|n| n.name == b"Properties70") {
        for q in n.k.iter().filter(|q| q.name == b"P") {
            if let Some(key) = q.p.first().and_then(|x| x.s()) {
                d.insert(key.to_vec(), q.p.iter().skip(4).filter_map(|x| x.f()).collect());
            }
        }
    }
    d
}
fn v3(d: &Props, k: &str, df: f64) -> [f64; 3] {
    match d.get(k.as_bytes()) { Some(v) if v.len() >= 3 => [v[0], v[1], v[2]], _ => [df; 3] }
}
fn tr(v: [f64; 3]) -> M { let mut m = ID; for i in 0..3 { m[i][3] = v[i]; } m }
fn sc(v: [f64; 3]) -> M { let mut m = ID; for i in 0..3 { m[i][i] = v[i]; } m }
fn rot(v: [f64; 3]) -> M {
    let (sx, cx) = v[0].to_radians().sin_cos();
    let (sy, cy) = v[1].to_radians().sin_cos();
    let (sz, cz) = v[2].to_radians().sin_cos();
    let x = [[1.0, 0.0, 0.0, 0.0], [0.0, cx, -sx, 0.0], [0.0, sx, cx, 0.0]];
    let y = [[cy, 0.0, sy, 0.0], [0.0, 1.0, 0.0, 0.0], [-sy, 0.0, cy, 0.0]];
    let z = [[cz, -sz, 0.0, 0.0], [sz, cz, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
    mul(&z, &mul(&y, &x))
}
fn neg(v: [f64; 3]) -> [f64; 3] { v.map(|a| -a) }
fn local(d: &Props) -> M {
    let (rp, sp) = (v3(d, "RotationPivot", 0.0), v3(d, "ScalingPivot", 0.0));
    [tr(v3(d, "RotationOffset", 0.0)), tr(rp), rot(v3(d, "PreRotation", 0.0)), rot(v3(d, "Lcl Rotation", 0.0)), tr(neg(rp)),
        tr(v3(d, "ScalingOffset", 0.0)), tr(sp), sc(v3(d, "Lcl Scaling", 1.0)), tr(neg(sp))]
        .iter().fold(tr(v3(d, "Lcl Translation", 0.0)), |a, b| mul(&a, b))
}

pub fn is_collision(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("collision") || n.contains("collider") || n.ends_with("_convex") || ["ucx_", "ubx_", "usp_", "ucp_"].iter().any(|p| n.starts_with(p))
}
/// The level in a `_LODn` suffix.
pub fn lod(name: &str) -> Option<u32> {
    let n = name.to_ascii_lowercase();
    let i = n.rfind("lod")?;
    if i > 0 && !matches!(n.as_bytes()[i - 1], b'_' | b'-' | b' ' | b'.') { return None; }
    n[i + 3..].trim_start_matches('_').parse().ok()
}

pub fn read(b: &[u8]) -> Result<Facts, &'static str> {
    if !b.starts_with(b"Kaydara FBX Binary") || b.len() < 64 { return Err("text FBX, not measured"); }
    let ver = u32::from_le_bytes(b[23..27].try_into().unwrap());
    let r = R { b, big: ver >= 7500 };
    let mut p = 27;
    let mut top: HashMap<&[u8], N> = HashMap::new();
    while let Some(Some(n)) = r.node(&mut p, 0) { top.insert(n.name, n); }
    let objects = top.get(&b"Objects"[..]).ok_or("no objects in file")?;
    let gs = top.get(&b"GlobalSettings"[..]).map(|n| p70(&n.k)).unwrap_or_default();
    let first = |k: &str, d: f64| gs.get(k.as_bytes()).and_then(|v| v.first().copied()).unwrap_or(d);
    let unit = first("UnitScaleFactor", 1.0) / 100.0;
    let z_up = first("UpAxis", 1.0) == 2.0;

    let mut geo: HashMap<i64, (Vec<f64>, u32)> = HashMap::new();
    let mut models: HashMap<i64, (String, Props)> = HashMap::new();
    let mut tex = BTreeSet::new();
    let mut ms = 0u32;
    for n in &objects.k {
        let Some(id) = n.p.first().and_then(|x| x.i()) else { continue };
        match n.name {
            b"Geometry" if n.p.get(2).and_then(|x| x.s()) == Some(b"Mesh") => {
                let find = |k: &[u8]| n.k.iter().find(|q| q.name == k).and_then(|q| q.p.first());
                if let Some(v) = find(b"Vertices").and_then(floats).filter(|v| v.len() >= 3) {
                    let (mut t, mut c) = (0u32, 0u32);
                    for i in find(b"PolygonVertexIndex").and_then(ints).unwrap_or_default() {
                        c += 1;
                        if i < 0 { t += c.saturating_sub(2); c = 0; }
                    }
                    geo.insert(id, (v, t));
                }
            }
            b"Model" => { models.insert(id, (n.p.get(1).and_then(|x| x.s()).map(name_of).unwrap_or_default(), p70(&n.k))); }
            b"Texture" => for q in &n.k {
                if matches!(q.name, b"RelativeFilename" | b"FileName") {
                    if let Some(s) = q.p.first().and_then(|x| x.s()).filter(|s| !s.is_empty()) {
                        let s = String::from_utf8_lossy(s);
                        let base = s.rsplit(['/', '\\']).next().unwrap_or("").replace([';', '|'], "_");
                        if !base.is_empty() { tex.insert(base); }
                    }
                }
            },
            b"AnimationStack" => {
                let d = p70(&n.k);
                let g = |k: &str| d.get(k.as_bytes()).and_then(|v| v.first().copied()).unwrap_or(0.0);
                let t = (g("LocalStop") - g("LocalStart")) / 46186158.0;
                if t > 0.0 && t < 3.6e6 { ms = ms.max(t.round() as u32); }
            }
            _ => {}
        }
    }
    let (mut parent, mut inst) = (HashMap::new(), Vec::new());
    if let Some(c) = top.get(&b"Connections"[..]) {
        for n in &c.k {
            let (Some(a), Some(z)) = (n.p.get(1).and_then(|x| x.i()), n.p.get(2).and_then(|x| x.i())) else { continue };
            if n.p[0].s() != Some(b"OO") { continue; }
            if models.contains_key(&a) && models.contains_key(&z) { parent.insert(a, z); }
            else if geo.contains_key(&a) && models.contains_key(&z) { inst.push((a, z)); }
        }
    }
    let textures = tex.into_iter().collect::<Vec<_>>().join(";");
    if inst.is_empty() {
        return if ms > 0 { Ok(Facts { ms, textures, ..Default::default() }) } else { Err("no mesh in file") };
    }
    let world = |m: i64| {
        let (mut w, mut at, mut n) = (local(&models[&m].1), m, 0);
        while let Some(q) = parent.get(&at) {
            w = mul(&local(&models[q].1), &w);
            at = *q;
            n += 1;
            if n > 60 { break; }
        }
        w
    };
    let nm = |m: &i64| models[m].0.as_str();
    let cols: Vec<String> = inst.iter().filter(|(_, m)| is_collision(nm(m))).map(|_| "mesh".to_string()).collect();
    let seen: Vec<_> = inst.iter().filter(|(_, m)| !is_collision(nm(m))).collect();
    let mut draw: Vec<_> = seen.iter().copied().filter(|(_, m)| lod(nm(m)).unwrap_or(0) == 0).collect();
    if draw.is_empty() { draw = seen.clone(); }
    if draw.is_empty() { draw = inst.iter().collect(); }
    let lods = seen.iter().filter_map(|(_, m)| lod(nm(m))).collect::<HashSet<_>>().len() as u32;
    let (mut bb, mut tris) = (Bounds::empty(), 0u32);
    for (g, m) in draw {
        let (v, t) = &geo[g];
        let d = &models[m].1;
        let gm = mul(&tr(v3(d, "GeometricTranslation", 0.0)), &mul(&rot(v3(d, "GeometricRotation", 0.0)), &sc(v3(d, "GeometricScaling", 1.0))));
        let w = mul(&world(*m), &gm);
        for c in v.chunks_exact(3) { bb.add(&w, [c[0], c[1], c[2]]); }
        tris = tris.saturating_add(*t);
    }
    let mut size = bb.size(unit);
    if z_up { size = [size[0], size[2], size[1]]; }
    if size.iter().any(|x| !x.is_finite()) { return Err("size is not a number"); }
    Ok(Facts { size, tris, colliders: counted(&cols), lods, ms, textures, ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    #[test]
    fn measures_both_header_sizes_and_packing() {
        for (big, zip) in [(false, false), (false, true), (true, false), (true, true)] {
            let f = read(&fixture::cube(100.0, 200.0, 300.0, 1.0, big, zip)).unwrap();
            assert_eq!(f.size.map(|x| (x * 1000.0).round() / 1000.0), [3.0, 2.0, 2.0], "node scale doubles the width, its parent turns it; the collision mesh is not counted");
            assert_eq!((f.tris, f.colliders.as_str(), f.textures.as_str()), (12, "1 mesh", "atlas.png"));
        }
        assert_eq!(read(&fixture::cube(1.0, 2.0, 3.0, 100.0, true, true)).unwrap().size.map(|x| x.round()), [3.0, 2.0, 2.0]);
    }
    #[test]
    fn damage_never_panics() {
        let b = fixture::cube(1.0, 2.0, 3.0, 1.0, true, true);
        for n in 0..b.len() { let _ = read(&b[..n]); }
        for n in 27..b.len() { for x in [0, 0x7f, 0xff] { let mut c = b.clone(); c[n] = x; let _ = read(&c); } }
        assert!(read(b"; FBX 7.4 text").is_err());
    }
    #[test]
    fn lod_names() {
        assert_eq!(lod("Tree_LOD2"), Some(2));
        assert_eq!(lod("Tree_LOD_1"), Some(1));
        assert_eq!(lod("Melody"), None);
        assert_eq!(lod("Explode1"), None);
    }
}
