//! Godot's binary mesh resources: corners, their places on a picture, and triangles.

/// One surface of a mesh: corners, places on the picture from its top left, triangles, and the path of its material.
#[derive(Debug, Default)]
pub struct Surface { pub p: Vec<[f32; 3]>, pub uv: Vec<[f32; 2]>, pub ix: Vec<u32>, pub mat: Option<String> }
enum V<'a> { No, I(i64), F(Vec<f32>), S(&'a str), B(&'a [u8]), D(Vec<(V<'a>, V<'a>)>), A(Vec<V<'a>>), Ext(usize), In(usize) }
impl V<'_> {
    fn get(&self, k: &str) -> Option<&V<'_>> { let V::D(d) = self else { return None }; d.iter().find(|x| matches!(x.0, V::S(s) if s == k)).map(|x| &x.1) }
    fn int(&self, k: &str) -> Option<i64> { match self.get(k)? { V::I(i) => Some(*i), _ => None } }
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
            31 => { let n = self.u32()? as usize; let s = self.take(n)?; self.take((4 - n % 4) % 4)?; Some(V::B(s)) }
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
    let (mut out, mut shadows) = (vec![], vec![]);
    for (me, a) in at {
        r.at = a;
        if r.text()? != "ArrayMesh" { continue; }
        for _ in 0..r.u32()? {
            let k = r.name()?;
            let v = r.value(0)?;
            if k == "_surfaces" { if let V::A(l) = v { out.extend(l.iter().filter_map(|s| Some((me, surface(s, &ext)?)))); } }
            // a plainer copy that only casts the shadow
            else if k == "shadow_mesh" { if let V::In(i) = v { shadows.push(i); } }
        }
    }
    Some(out.into_iter().filter(|x| !shadows.contains(&x.0)).map(|x| x.1).collect())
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
    #[test]
    fn damage_never_panics() {
        let b = square(true);
        for n in 0..b.len() { let _ = surfaces(&b[..n]); }
        for n in 4..b.len() { for x in [0, 0x7f, 0xff] { let mut c = b.clone(); c[n] = x; let _ = surfaces(&c); } }
    }
}
