//! Godot's meshes, in binary resources or written out in a scene: corners, their places on a picture, and triangles.
use super::mat::{self, Mat};
use std::borrow::Cow;
use std::sync::Arc;

/// One surface of a mesh: corners, places on the picture from its top left, triangles, and the path of its material or one that lies beside it.
#[derive(Debug, Default)]
pub struct Surface { pub p: Vec<[f32; 3]>, pub uv: Vec<[f32; 2]>, pub ix: Vec<u32>, pub mat: Option<String>, pub own: Option<Arc<Mat>> }
enum V<'a> { No, I(i64), F(Vec<f32>), S(&'a str), B(Cow<'a, [u8]>), D(Vec<(V<'a>, V<'a>)>), A(Vec<V<'a>>), Ext(usize), In(usize) }
impl V<'_> {
    fn get(&self, k: &str) -> Option<&V<'_>> { let V::D(d) = self else { return None }; d.iter().find(|x| matches!(x.0, V::S(s) if s == k)).map(|x| &x.1) }
    fn int(&self, k: &str) -> Option<i64> { match self.get(k)? { V::I(i) => Some(*i), _ => None } }
    /// As a text resource writes it.
    fn said(&self, k: &str, ext: &[String]) -> Option<String> {
        Some(match self {
            V::I(i) if k.ends_with("_enabled") => (*i != 0).to_string(),
            V::I(i) => i.to_string(),
            V::F(f) => { let l = f.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", "); match f.len() { 1 => l, 3 => format!("Vector3({l})"), _ => format!("Color({l})") } }
            V::S(s) => format!("\"{s}\""),
            V::Ext(i) => format!("ExtResource(\"{}\")", ext.get(*i)?),
            _ => return None,
        })
    }
    fn bytes(&self, k: &str) -> &[u8] { match self.get(k) { Some(V::B(b)) => b, _ => &[] } }
    fn nums(&self, k: &str) -> &[f32] { match self.get(k) { Some(V::F(f)) => f, _ => &[] } }
}
struct R<'a> { b: &'a [u8], at: usize, names: Vec<&'a str>, left: u32 }
impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> { let s = self.b.get(self.at..self.at.checked_add(n)?)?; self.at += n; Some(s) }
    fn u32(&mut self) -> Option<u32> { Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?)) }
    fn u64(&mut self) -> Option<u64> { Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?)) }
    fn text(&mut self) -> Option<&'a str> { let n = self.u32()? as usize; Some(std::str::from_utf8(self.take(n)?).ok()?.trim_end_matches('\0')) }
    fn name(&mut self) -> Option<&'a str> {
        let n = self.u32()?;
        if n & 0x8000_0000 == 0 { return self.names.get(n as usize).copied(); }
        Some(std::str::from_utf8(self.take((n & 0x7fff_ffff) as usize)?).ok()?.trim_end_matches('\0'))
    }
    fn floats(&mut self, n: usize) -> Option<V<'a>> { Some(V::F(self.take(n * 4)?.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect())) }
    fn skip(&mut self, n: usize) -> Option<V<'a>> { self.take(n)?; Some(V::No) }
    fn value(&mut self, depth: u32) -> Option<V<'a>> {
        self.left = self.left.checked_sub(1)?;
        if depth > 24 { return None; }
        match self.u32()? {
            1 => Some(V::No),
            2 | 3 => Some(V::I(self.u32()? as i32 as i64)),
            4 => self.floats(1),
            5 | 44 => Some(V::S(self.text()?)),
            10 => self.floats(2),
            11 | 13 | 14 | 20 | 50 => self.floats(4),
            12 => self.floats(3),
            15 | 18 => self.floats(6),
            16 => self.floats(9),
            17 => self.floats(12),
            52 => self.floats(16),
            22 => {
                let n = u32::from_le_bytes(self.take(4)?.try_into().ok()?);
                for _ in 0..(n & 0xffff) + (n >> 16 & 0x7fff) { self.name()?; }
                Some(V::No)
            }
            23 | 25 => self.skip(4),
            24 => match self.u32()? {
                0 => Some(V::No),
                1 => { self.text()?; self.text()?; Some(V::No) }
                2 => Some(V::In(self.u32()? as usize)),
                3 => Some(V::Ext(self.u32()? as usize)),
                _ => None,
            },
            26 => { let n = self.u32()? & 0x7fff_ffff; let mut d = vec![]; for _ in 0..n { d.push((self.value(depth + 1)?, self.value(depth + 1)?)); } Some(V::D(d)) }
            30 => { let n = self.u32()? & 0x7fff_ffff; let mut d = vec![]; for _ in 0..n { d.push(self.value(depth + 1)?); } Some(V::A(d)) }
            31 => { let n = self.u32()? as usize; let s = self.take(n)?; self.take((4 - n % 4) % 4)?; Some(V::B(Cow::Borrowed(s))) }
            32 | 33 => { let n = self.u32()? as usize; self.skip(n.checked_mul(4)?) }
            34 => { let n = self.u32()?; for _ in 0..n { self.text()?; } Some(V::No) }
            35 => { let n = self.u32()? as usize; self.skip(n.checked_mul(12)?) }
            36 | 53 => { let n = self.u32()? as usize; self.skip(n.checked_mul(16)?) }
            37 | 48 | 49 => { let n = self.u32()? as usize; self.skip(n.checked_mul(8)?) }
            40 => Some(V::I(self.u64()? as i64)),
            41 | 45 => self.skip(8),
            46 | 51 => self.skip(16),
            47 => self.skip(12),
            42 | 43 => Some(V::No),
            _ => None,
        }
    }
}
/// The surfaces of a mesh file's plain bytes.
pub fn surfaces(b: &[u8]) -> Option<Vec<Surface>> {
    // what was packed carries no mark of its own
    let mut r = R { b, at: if b.starts_with(b"RSRC") { 4 } else { 0 }, names: vec![], left: 2_000_000 };
    if r.u32()? != 0 || r.u32()? != 0 { return None; }
    r.take(12)?;
    r.text()?;
    r.take(8)?;
    let flags = r.u32()?;
    r.take(8)?;
    if flags & 4 != 0 { return None; }
    if flags & 8 != 0 { r.text()?; }
    r.take(44)?;
    for _ in 0..r.u32()? { let s = r.text()?; r.names.push(s); }
    let mut ext = vec![];
    for _ in 0..r.u32()? { r.text()?; ext.push(r.text()?.to_string()); if flags & 2 != 0 { r.take(8)?; } }
    let mut at = vec![];
    // parts name each other by place, older files by number
    for _ in 0..r.u32()? { let n = r.text()?; at.push((n.strip_prefix("local://").filter(|_| flags & 1 == 0).and_then(|n| n.parse().ok()).unwrap_or(at.len()), r.u64()? as usize)); }
    let (mut out, mut shadows, mut mats) = (vec![], vec![], vec![]);
    for (me, a) in at {
        r.at = a;
        let kind = r.text()?;
        if matches!(kind, "StandardMaterial3D" | "ORMMaterial3D" | "ShaderMaterial") {
            let mut said = vec![];
            // one that cannot be read does not cost the mesh
            let mut all = || { for _ in 0..r.u32()? { let k = r.name()?; let v = r.value(0)?; if let Some(v) = v.said(k, &ext) { said.push((k, v)); } } Some(()) };
            if all().is_some() {
                let body: Vec<(&str, &str)> = said.iter().map(|(k, v)| (*k, v.as_str())).collect();
                mats.push((me, Arc::new(mat::godot_said(kind, &body, &|v| v.strip_prefix("ExtResource(\"")?.strip_suffix("\")").map(String::from)))));
            }
            continue;
        }
        if kind != "ArrayMesh" { continue; }
        for _ in 0..r.u32()? {
            let k = r.name()?;
            let v = r.value(0)?;
            if k == "_surfaces" { if let V::A(l) = v { out.extend(l.iter().filter_map(|s| Some((me, if let Some(V::In(i)) = s.get("material") { *i } else { usize::MAX }, surface(s, &ext)?)))); } }
            // a plainer copy that only casts the shadow
            else if k == "shadow_mesh" { if let V::In(i) = v { shadows.push(i); } }
        }
    }
    Some(out.into_iter().filter(|x| !shadows.contains(&x.0)).map(|(_, m, s)| Surface { own: mats.iter().find(|x| x.0 == m).map(|x| x.1.clone()), ..s }).collect())
}

/// What a scene says in text: numbers, names, lists and what it calls by name.
struct T<'a, 'b> { s: &'a str, at: usize, left: u32, ext: &'b mut Vec<String>, sub: &'b mut Vec<String> }
impl<'a> T<'a, '_> {
    fn byte(&mut self) -> Option<u8> { let b = self.s.as_bytes(); while b.get(self.at).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') { self.at += 1; } b.get(self.at).copied() }
    fn text(&mut self) -> Option<&'a str> {
        let from = self.at + 1;
        let b = self.s.as_bytes();
        let mut i = from;
        while *b.get(i)? != b'"' { i += if b[i] == b'\\' { 2 } else { 1 }; }
        self.at = i + 1;
        self.s.get(from..i)
    }
    fn value(&mut self, depth: u32) -> Option<V<'a>> {
        self.left = self.left.checked_sub(1)?;
        if depth > 24 { return None; }
        match self.byte()? {
            b'"' => Some(V::S(self.text()?)),
            b'&' | b'^' => { self.at += 1; self.byte().filter(|b| *b == b'"')?; Some(V::S(self.text()?)) }
            b'[' => { self.at += 1; let mut l = vec![]; while self.byte()? != b']' { l.push(self.value(depth + 1)?); } self.at += 1; Some(V::A(l)) }
            b'{' => {
                self.at += 1;
                let mut d = vec![];
                while self.byte()? != b'}' { let k = self.value(depth + 1)?; if self.byte()? != b':' { return None; } self.at += 1; d.push((k, self.value(depth + 1)?)); }
                self.at += 1;
                Some(V::D(d))
            }
            c if c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.') => {
                let n = self.s[self.at..].find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E'))).unwrap_or(self.s.len() - self.at);
                let t = &self.s[self.at..self.at + n];
                self.at += n;
                t.parse().map(V::I).ok().or_else(|| t.parse().ok().map(|f| V::F(vec![f])))
            }
            c if c.is_ascii_alphabetic() => {
                let n = self.s[self.at..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(self.s.len() - self.at);
                let name = &self.s[self.at..self.at + n];
                self.at += n;
                // `Array[Thing]([...])` says what it holds first
                if self.s.as_bytes().get(self.at) == Some(&b'[') { self.at += self.s[self.at..].find(']')? + 1; }
                if self.s.as_bytes().get(self.at) != Some(&b'(') { return Some(V::No); }
                self.at += 1;
                let bytes = name == "PackedByteArray";
                if self.byte()? == b'"' {
                    let t = self.text()?;
                    if self.byte()? != b')' { return None; }
                    self.at += 1;
                    let put = |l: &mut Vec<String>| { l.push(t.into()); l.len() - 1 };
                    return Some(match name { "ExtResource" => V::Ext(put(self.ext)), "SubResource" => V::In(put(self.sub)), _ if bytes => V::B(Cow::Owned(crate::util::unbase64(t)?)), _ => V::No });
                }
                // numbers are read here, for there can be very many of them
                let n = self.s[self.at..].find(')')?;
                let t = &self.s[self.at..self.at + n];
                if t.contains(['(', '[', '{', '"']) { while self.byte()? != b')' { self.value(depth + 1)?; } self.at += 1; return Some(V::No); }
                self.at += n + 1;
                if bytes { return Some(V::B(Cow::Owned(t.split(',').map(|x| x.trim()).filter(|x| !x.is_empty()).map(|x| x.parse().ok()).collect::<Option<_>>()?))); }
                Some(if name.starts_with("Packed") { V::No } else { V::F(t.split(',').filter_map(|x| x.trim().parse().ok()).collect()) })
            }
            _ => None,
        }
    }
}
/// The surfaces of a mesh written out in a scene, from its first line on, and what each says its material is: a file's id, or one's of the scene's own.
pub fn written(text: &str) -> Option<Vec<(Surface, Option<String>)>> {
    let (mut ext, mut sub) = (vec![], vec![]);
    let at = text.find("_surfaces = ")? + 12;
    let v = T { s: text, at, left: 100_000, ext: &mut ext, sub: &mut sub }.value(0)?;
    let V::A(l) = v else { return None };
    Some(l.iter().filter_map(|s| { let f = surface(s, &ext)?; let id = match s.get("material") { Some(V::In(i)) => sub.get(*i).cloned(), _ => None }; Some((f, id)) }).collect())
}
/// A mesh Godot makes by itself from a few numbers, when it is one with flat faces.
pub fn made(kind: &str, body: &[(&str, &str)]) -> Option<Surface> {
    let get = |k: &str| body.iter().find(|x| x.0 == k).map(|x| x.1.split_once('(').map_or(x.1, |x| x.1));
    let nums = |k: &str, or: &[f32]| -> Vec<f32> { let v: Vec<f32> = get(k).unwrap_or("").split([',', ')']).filter_map(|x| x.trim().parse().ok()).filter(|x: &f32| x.is_finite()).collect(); if v.len() == or.len() { v } else { or.to_vec() } };
    let mut o = Surface::default();
    // a square at `at` whose sides go along `u` and `v`
    let mut put = |at: [f32; 3], u: [f32; 3], v: [f32; 3]| {
        let n = o.p.len() as u32;
        for (a, b) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] { o.p.push([0, 1, 2].map(|i| at[i] + u[i] * a + v[i] * b)); o.uv.push([a + 0.5, b + 0.5]); }
        o.ix.extend([0, 1, 2, 0, 2, 3].map(|i| n + i));
    };
    match kind {
        "PlaneMesh" | "QuadMesh" => {
            let s = nums("size", if kind == "QuadMesh" { &[1.0, 1.0] } else { &[2.0, 2.0] });
            match get("orientation").and_then(|o| o.trim().parse().ok()).unwrap_or(if kind == "QuadMesh" { 2 } else { 1 }) {
                0 => put([0.0; 3], [0.0, 0.0, -s[0]], [0.0, -s[1], 0.0]),
                1 => put([0.0; 3], [s[0], 0.0, 0.0], [0.0, 0.0, s[1]]),
                _ => put([0.0; 3], [s[0], 0.0, 0.0], [0.0, -s[1], 0.0]),
            }
        }
        "BoxMesh" => {
            let s = nums("size", &[1.0, 1.0, 1.0]);
            for k in 0..3 { for d in [-1.0f32, 1.0] {
                let (a, b) = if d > 0.0 { ((k + 2) % 3, (k + 1) % 3) } else { ((k + 1) % 3, (k + 2) % 3) };
                let on = |i: usize, x: f32| { let mut v = [0.0; 3]; v[i] = x; v };
                put(on(k, d * s[k] / 2.0), on(a, s[a]), on(b, s[b]));
            } }
        }
        _ => return None,
    }
    Some(o)
}
fn surface(s: &V, ext: &[String]) -> Option<Surface> {
    let n = usize::try_from(s.int("vertex_count")?).ok()?;
    let format = s.int("format")?;
    let (v, a, ix) = (s.bytes("vertex_data"), s.bytes("attribute_data"), s.bytes("index_data"));
    if s.int("primitive").unwrap_or(3) != 3 || n == 0 || n > v.len() { return None; }
    let (small, two) = (format >> 29 & 1 == 1, format >> 35 & 0xff >= 1);
    if format >> 25 & 1 == 1 { return None; }
    let half = |b: &[u8], o: usize| Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?) as f32 / 65535.0);
    let full = |b: &[u8], o: usize| Some(f32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?));
    let bb = s.nums("aabb");
    if small && bb.len() < 6 { return None; }
    // newer files keep all places first, older ones keep each corner's things together
    let step = if small { 8 } else if two { 12 } else { 12 + if format & 2 > 0 { 4 } else { 0 } + if format & 4 > 0 { 4 } else { 0 } };
    let mut o = Surface::default();
    for i in 0..n {
        let mut p = [0.0; 3];
        for k in 0..3 { p[k] = if small { bb[k] + bb[3 + k] * half(v, i * step + k * 2)? } else { full(v, i * step + k * 4)? }; }
        o.p.push(p);
    }
    if format & 16 > 0 {
        let step = a.len() / n;
        let at = if format & 8 > 0 { 4 } else { 0 };
        let by = s.nums("uv_scale");
        for i in 0..n {
            let mut t = [0.0; 2];
            for k in 0..2 { t[k] = if small { let x = half(a, i * step + at + k * 2)?; match by.get(k) { Some(b) if by.iter().any(|b| *b != 0.0) => (x - 0.5) * b, _ => x } } else { full(a, i * step + at + k * 4)? }; }
            o.uv.push(t);
        }
    }
    let wide = if n <= 65536 { 2 } else { 4 };
    o.ix = if ix.is_empty() { (0..n as u32).collect() } else { ix.chunks_exact(wide).map(|c| if wide == 2 { u16::from_le_bytes([c[0], c[1]]) as u32 } else { u32::from_le_bytes(c.try_into().unwrap()) }).collect() };
    if let Some(V::Ext(k)) = s.get("material") { o.mat = ext.get(*k).cloned(); }
    Some(o)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    fn put(o: &mut Vec<u8>, x: u32) { o.extend(x.to_le_bytes()); }
    fn text(o: &mut Vec<u8>, s: &str) { put(o, s.len() as u32 + 1); o.extend(s.as_bytes()); o.push(0); }
    /// A mesh file with one square, two metres wide and one high. `small`: places and picture places as short numbers.
    pub fn square(small: bool) -> Vec<u8> {
        let mut o = b"RSRC".to_vec();
        for x in [0, 0, 4, 6, 6] { put(&mut o, x); }
        text(&mut o, "ArrayMesh");
        o.extend([0; 8]);
        put(&mut o, 3);
        o.extend([0; 8 + 44]);
        put(&mut o, 1);
        text(&mut o, "_surfaces");
        put(&mut o, 1);
        text(&mut o, "Material");
        text(&mut o, "res://M/wall.tres");
        o.extend([0; 8]);
        put(&mut o, 1);
        text(&mut o, "local://0");
        let at = o.len() as u64 + 8;
        o.extend(at.to_le_bytes());
        text(&mut o, "ArrayMesh");
        put(&mut o, 1);
        put(&mut o, 0); // the first name
        put(&mut o, 30);
        put(&mut o, 1);
        put(&mut o, 26);
        let key = |o: &mut Vec<u8>, s: &str| { put(o, 5); text(o, s); };
        let blob = |o: &mut Vec<u8>, b: Vec<u8>| { put(o, 31); put(o, b.len() as u32); let n = b.len(); o.extend(b); o.extend(vec![0; (4 - n % 4) % 4]); };
        put(&mut o, 8);
        key(&mut o, "aabb"); put(&mut o, 15); for f in [-1f32, 0.0, 0.0, 2.0, 1.0, 0.0] { o.extend(f.to_le_bytes()); }
        key(&mut o, "format"); put(&mut o, 40); o.extend(((1u64 << 35) | if small { 1 << 29 } else { 0 } | 1 | 2 | 8 | 16 | 1 << 12).to_le_bytes());
        key(&mut o, "vertex_count"); put(&mut o, 3); put(&mut o, 4);
        key(&mut o, "primitive"); put(&mut o, 3); put(&mut o, 3);
        key(&mut o, "material"); put(&mut o, 24); put(&mut o, 3); put(&mut o, 0);
        let c = [[0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut v = vec![];
        for p in c { if small { for x in [p[0], p[1], 0.0, 0.0] { v.extend(((x * 65535.0) as u16).to_le_bytes()); } } else { for x in [p[0] * 2.0 - 1.0, p[1], 0.0] { v.extend(x.to_le_bytes()); } } }
        v.extend([0; 32]);
        key(&mut o, "vertex_data"); blob(&mut o, v);
        let mut a = vec![];
        for p in c { a.extend([9; 4]); for x in p { if small { a.extend(((x * 65535.0) as u16).to_le_bytes()); } else { a.extend(x.to_le_bytes()); } } }
        key(&mut o, "attribute_data"); blob(&mut o, a);
        key(&mut o, "index_data"); blob(&mut o, [0u16, 1, 2, 0, 2, 3].iter().flat_map(|x| x.to_le_bytes()).collect());
        o
    }
    #[test]
    fn both_ways_of_keeping_corners() {
        for (small, packed) in [(false, false), (true, false), (true, true)] {
            let mut b = square(small);
            if packed { let n = b.len(); let at = (0..n - 8).find(|i| b[*i..*i + 8] == ((i + 8) as u64).to_le_bytes()).unwrap(); b[at..at + 8].copy_from_slice(&(at as u64 + 4).to_le_bytes()); b.drain(..4); }
            let s = &surfaces(&b).unwrap()[0];
            assert_eq!((s.p.clone(), s.uv.clone(), s.ix.clone()), (vec![[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]], vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], vec![0, 1, 2, 0, 2, 3]), "{small}");
            assert_eq!(s.mat.as_deref(), Some("res://M/wall.tres"));
        }
    }
    /// Two meshes in a file; the second's shadow is mesh `i`.
    pub fn shadowed(i: u32) -> Vec<u8> {
        let one = square(false);
        let u = |o: usize| u64::from_le_bytes(one[o..o + 8].try_into().unwrap());
        let at = (0..one.len() - 8).find(|i| u(*i) == *i as u64 + 8).unwrap();
        // a second mesh, whose shadow the first is
        let mut head = one[..at].to_vec();
        let body = &one[at + 8..];
        let n = head.len() - "local://0\0".len() - 8;
        head[n..n + 4].copy_from_slice(&2u32.to_le_bytes());
        let (a, mut o) = (at as u64 + 8 + 4 + 10 + 8, head);
        o.extend(a.to_le_bytes());
        text(&mut o, "local://1");
        o.extend((a + body.len() as u64).to_le_bytes());
        o.extend(body);
        let k = "ArrayMesh\0".len() + 4;
        o.extend(&body[..k]);
        put(&mut o, 2);
        put(&mut o, 0x8000_0000 | 12); o.extend(b"shadow_mesh\0");
        put(&mut o, 24); put(&mut o, 2); put(&mut o, i);
        o.extend(&body[k + 4..]);
        o
    }
    #[test]
    fn what_only_casts_the_shadow_is_not_drawn() {
        assert_eq!((surfaces(&shadowed(0)).unwrap().len(), surfaces(&shadowed(9)).unwrap().len()), (1, 2));
        for n in 0..shadowed(0).len() { let _ = surfaces(&shadowed(0)[..n]); }
    }
    /// The square with a material of its own, red, that names a picture.
    fn dressed() -> Vec<u8> {
        let one = square(false);
        let u = |o: usize| u64::from_le_bytes(one[o..o + 8].try_into().unwrap());
        let at = (0..one.len() - 8).find(|i| u(*i) == *i as u64 + 8).unwrap();
        let mut o = one[..at].to_vec();
        let n = o.len() - "local://0\0".len() - 8;
        o[n..n + 4].copy_from_slice(&2u32.to_le_bytes());
        let mut body = one[at + 8..].to_vec();
        // its material is the other part, not the file
        let k = body.windows(9).position(|w| w == b"material\0").unwrap() + 9;
        body[k + 4..k + 12].copy_from_slice(&[2, 0, 0, 0, 1, 0, 0, 0]);
        let first = at as u64 + 8 + 4 + 10 + 8;
        o.extend(first.to_le_bytes());
        text(&mut o, "local://1");
        o.extend((first + body.len() as u64).to_le_bytes());
        o.extend(&body);
        text(&mut o, "StandardMaterial3D");
        put(&mut o, 3);
        let key = |o: &mut Vec<u8>, s: &str| { put(o, 0x8000_0000 | (s.len() as u32 + 1)); o.extend(s.as_bytes()); o.push(0); };
        key(&mut o, "resource_name"); put(&mut o, 5); text(&mut o, "paint");
        key(&mut o, "albedo_color"); put(&mut o, 20); for f in [1f32, 0.25, 0.0, 1.0] { o.extend(f.to_le_bytes()); }
        key(&mut o, "albedo_texture"); put(&mut o, 24); put(&mut o, 3); put(&mut o, 0);
        o
    }
    #[test]
    fn a_material_beside_its_mesh_is_read() {
        let s = surfaces(&dressed()).unwrap();
        let m = s[0].own.as_ref().unwrap();
        assert_eq!((m.name.as_str(), m.base, m.base_tex.as_deref(), m.sure), ("paint", [1.0, 0.25, 0.0, 1.0], Some("res://M/wall.tres"), false));
        assert_eq!((s.len(), s[0].mat.as_deref()), (1, None));
        let b = dressed();
        for n in 0..b.len() { let _ = surfaces(&b[..n]); }
        for n in 4..b.len() { for x in [0, 0x7f, 0xff] { let mut c = b.clone(); c[n] = x; let _ = surfaces(&c); } }
        let cut = surfaces(&b[..b.len() - 2]).unwrap();
        assert_eq!(cut[0].p.len(), 4, "one that cannot be read does not cost the mesh");
        assert!(cut[0].own.is_none(), "a damaged material beside the mesh is left out, not half read");
    }
    #[test]
    fn meshes_made_from_numbers() {
        let size = |s: &Surface| [0, 1, 2].map(|k| s.p.iter().map(|p| p[k]).fold(f32::MIN, f32::max) - s.p.iter().map(|p| p[k]).fold(f32::MAX, f32::min));
        for (k, b, want, tris) in [("PlaneMesh", &[][..], [2.0, 0.0, 2.0], 2), ("PlaneMesh", &[("size", "Vector2(10, 4)")][..], [10.0, 0.0, 4.0], 2), ("PlaneMesh", &[("orientation", "2")], [2.0, 2.0, 0.0], 2), ("QuadMesh", &[], [1.0, 1.0, 0.0], 2), ("BoxMesh", &[("size", "Vector3(1, 2, 3)")], [1.0, 2.0, 3.0], 12)] {
            let s = made(k, b).unwrap();
            assert_eq!((size(&s), s.ix.len() / 3), (want, tris), "{k}");
            // every face of a box turns the same way round as its outside
            if k == "BoxMesh" { for t in s.ix.chunks(3) {
                let p = [0, 1, 2].map(|i| s.p[t[i] as usize]);
                let (a, b) = ([0, 1, 2].map(|i| p[1][i] - p[0][i]), [0, 1, 2].map(|i| p[2][i] - p[0][i]));
                let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
                assert!((0..3).map(|i| n[i] * p[0][i]).sum::<f32>() < 0.0, "Godot's front is the clockwise side");
            } }
        }
        assert!(made("TorusMesh", &[]).is_none());
    }
    #[test]
    fn damage_never_panics() {
        for o in ["[", "{1:", "{"] { let t = o.repeat(90_000); let (mut e, mut u) = (vec![], vec![]); let _ = T { s: &t, at: 0, left: 100_000, ext: &mut e, sub: &mut u }.value(0); }
        let b = square(true);
        for n in 0..b.len() { let _ = surfaces(&b[..n]); }
        for n in 4..b.len() { for x in [0, 0x7f, 0xff] { let mut c = b.clone(); c[n] = x; let _ = surfaces(&c); } }
    }
}
