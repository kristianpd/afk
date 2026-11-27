//! Writes the small files the tests read, so no real assets are kept here.
#![allow(dead_code)]
pub enum V { L(i64), D(f64), S(&'static str), Ds(Vec<f64>), Is(Vec<i32>), Ls(Vec<i64>), Fs(Vec<f32>) }
pub struct Nd(pub &'static str, pub Vec<V>, pub Vec<Nd>);
fn put(o: &mut Vec<u8>, n: &Nd, big: bool, zip: bool) {
    let at = o.len();
    let w = if big { 8 } else { 4 };
    o.extend(vec![0; w * 3]);
    o.push(n.0.len() as u8);
    o.extend(n.0.as_bytes());
    let ps = o.len();
    for v in &n.1 {
        match v {
            V::L(x) => { o.push(b'L'); o.extend(x.to_le_bytes()); }
            V::D(x) => { o.push(b'D'); o.extend(x.to_le_bytes()); }
            V::S(x) => { o.push(b'S'); o.extend((x.len() as u32).to_le_bytes()); o.extend(x.as_bytes()); }
            V::Ds(x) => arr(o, b'd', x.len(), x.iter().flat_map(|f| f.to_le_bytes()).collect(), zip),
            V::Is(x) => arr(o, b'i', x.len(), x.iter().flat_map(|f| f.to_le_bytes()).collect(), zip),
            V::Ls(x) => arr(o, b'l', x.len(), x.iter().flat_map(|f| f.to_le_bytes()).collect(), zip),
            V::Fs(x) => arr(o, b'f', x.len(), x.iter().flat_map(|f| f.to_le_bytes()).collect(), zip),
        }
    }
    let pl = o.len() - ps;
    for k in &n.2 { put(o, k, big, zip); }
    if !n.2.is_empty() { o.extend(vec![0; w * 3 + 1]); }
    let end = o.len();
    for (i, x) in [end, n.1.len(), pl].into_iter().enumerate() {
        let s = at + i * w;
        o[s..s + w].copy_from_slice(&(x as u64).to_le_bytes()[..w]);
    }
}
fn arr(o: &mut Vec<u8>, t: u8, n: usize, raw: Vec<u8>, zip: bool) {
    let d = if zip { miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6) } else { raw };
    o.push(t);
    for x in [n as u32, zip as u32, d.len() as u32] { o.extend(x.to_le_bytes()); }
    o.extend(d);
}
pub fn p(name: &'static str, v: Vec<V>) -> Nd {
    let mut a = vec![V::S(name), V::S(""), V::S(""), V::S("")];
    a.extend(v);
    Nd("P", a, vec![])
}
/// A box of w x h x d file units (a centimetre each unless `unit` says otherwise) on a node that doubles the width, under one that turns it a quarter, so width and depth change places.
pub fn cube(w: f64, h: f64, d: f64, unit: f64, big: bool, zip: bool) -> Vec<u8> { boxed(w, h, d, unit, big, zip, &[], None) }
/// The box with materials, one after another on its six sides by halves: the first half of them the first.
#[allow(dead_code)]
pub fn worn(w: f64, h: f64, d: f64, mats: &[&'static str]) -> Vec<u8> { boxed(w, h, d, 1.0, true, true, mats, None) }
/// The box in one material, `Skin`, whose colour is the picture of this name.
#[allow(dead_code)]
pub fn skinned(picture: &'static str) -> Vec<u8> { boxed(50.0, 90.0, 50.0, 1.0, true, true, &["Skin"], Some(picture)) }
#[allow(clippy::too_many_arguments)]
fn boxed(w: f64, h: f64, d: f64, unit: f64, big: bool, zip: bool, mats: &[&'static str], picture: Option<&'static str>) -> Vec<u8> {
    let mut v = Vec::new();
    for i in 0..8 { v.extend([if i & 1 > 0 { w } else { 0.0 }, if i & 2 > 0 { h } else { 0.0 }, if i & 4 > 0 { d } else { 0.0 }]); }
    let mut ix = Vec::new();
    for q in [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]] { ix.extend([q[0], q[1], q[2], -q[3] - 1]); }
    let hull = vec![Nd("Vertices", vec![V::Ds(vec![0.0, 0.0, 0.0, 9999.0, 9999.0, 9999.0])], vec![])];
    let mut g = vec![Nd("Vertices", vec![V::Ds(v)], vec![]), Nd("PolygonVertexIndex", vec![V::Is(ix)], vec![])];
    if !mats.is_empty() { g.push(Nd("LayerElementMaterial", vec![], vec![Nd("Materials", vec![V::Is((0..6).map(|f| (f * mats.len() / 6) as i32).collect())], vec![])])); }
    let mut top = vec![
        Nd("GlobalSettings", vec![], vec![Nd("Properties70", vec![], vec![p("UnitScaleFactor", vec![V::D(unit)])])]),
        Nd("Objects", vec![], vec![
            Nd("Geometry", vec![V::L(1), V::S("g"), V::S("Mesh")], g),
            Nd("Geometry", vec![V::L(5), V::S("g"), V::S("Mesh")], hull),
            Nd("Model", vec![V::L(2), V::S("Cube"), V::S("Mesh")], vec![Nd("Properties70", vec![], vec![p("Lcl Scaling", vec![V::D(2.0), V::D(1.0), V::D(1.0)])])]),
            Nd("Model", vec![V::L(6), V::S("Root"), V::S("Null")], vec![Nd("Properties70", vec![], vec![p("Lcl Scaling", vec![V::D(1.0), V::D(1.0), V::D(1.0)]), p("Lcl Rotation", vec![V::D(0.0), V::D(90.0), V::D(0.0)])])]),
            Nd("Model", vec![V::L(3), V::S("UCX_Cube"), V::S("Mesh")], vec![]),
            Nd("Texture", vec![V::L(4)], vec![Nd("RelativeFilename", vec![V::S(picture.unwrap_or("..\\tex\\atlas.png"))], vec![])]),
        ]),
        Nd("Connections", vec![], vec![
            Nd("C", vec![V::S("OO"), V::L(1), V::L(2)], vec![]),
            Nd("C", vec![V::S("OO"), V::L(5), V::L(3)], vec![]),
            Nd("C", vec![V::S("OO"), V::L(2), V::L(6)], vec![]),
        ]),
    ];
    for (k, m) in mats.iter().enumerate() {
        top[1].2.push(Nd("Material", vec![V::L(20 + k as i64), V::S(m), V::S("")], vec![]));
        top[2].2.push(Nd("C", vec![V::S("OO"), V::L(20 + k as i64), V::L(2)], vec![]));
    }
    if picture.is_some() { top[2].2.push(Nd("C", vec![V::S("OP"), V::L(4), V::L(20), V::S("DiffuseColor")], vec![])); }
    file(&top, big, zip)
}
fn file(top: &[Nd], big: bool, zip: bool) -> Vec<u8> {
    let mut o = b"Kaydara FBX Binary  \0\x1a\0".to_vec();
    o.extend((if big { 7500u32 } else { 7400 }).to_le_bytes());
    for n in top { put(&mut o, n, big, zip); }
    o.extend(vec![0; 64]);
    o
}
/// Two boxes of a metre under one node, as a modelling tool leaves them: the second lies two metres along x where it was
/// made, its node at zero with its pivot at its middle.
pub fn pivoted() -> Vec<u8> {
    let boxed = |id: i64, x: f64| {
        let mut v = Vec::new();
        for i in 0..8 { v.extend([x + if i & 1 > 0 { 100.0 } else { 0.0 }, if i & 2 > 0 { 100.0 } else { 0.0 }, if i & 4 > 0 { 100.0 } else { 0.0 }]); }
        let mut ix = Vec::new();
        for q in [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]] { ix.extend([q[0], q[1], q[2], -q[3] - 1]); }
        Nd("Geometry", vec![V::L(id), V::S("g"), V::S("Mesh")], vec![Nd("Vertices", vec![V::Ds(v)], vec![]), Nd("PolygonVertexIndex", vec![V::Is(ix)], vec![])])
    };
    let pivot = |x: f64| Nd("Properties70", vec![], vec![p("RotationPivot", vec![V::D(x), V::D(50.0), V::D(50.0)]), p("ScalingPivot", vec![V::D(x), V::D(50.0), V::D(50.0)])]);
    file(&[
        Nd("Objects", vec![], vec![boxed(10, 0.0), boxed(11, 200.0),
            Nd("Model", vec![V::L(1), V::S("Body"), V::S("Mesh")], vec![]), Nd("Model", vec![V::L(2), V::S("Lid"), V::S("Mesh")], vec![pivot(250.0)])]),
        Nd("Connections", vec![], [(10, 1), (11, 2), (2, 1)].iter().map(|(a, z)| Nd("C", vec![V::S("OO"), V::L(*a), V::L(*z)], vec![])).collect()),
    ], true, true)
}
/// One box of a metre made two metres along x, its node at zero, turning about its own middle; with `grows`, growing
/// about that point too.
#[allow(dead_code)]
pub fn stood(grows: bool) -> Vec<u8> {
    let mut v = Vec::new();
    for i in 0..8 { v.extend([if i & 1 > 0 { 300.0 } else { 200.0 }, if i & 2 > 0 { 100.0 } else { 0.0 }, if i & 4 > 0 { 100.0 } else { 0.0 }]); }
    let mut ix = Vec::new();
    for q in [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]] { ix.extend([q[0], q[1], q[2], -q[3] - 1]); }
    let pivots = ["RotationPivot", "ScalingPivot"].iter().take(if grows { 2 } else { 1 }).map(|n| p(n, vec![V::D(250.0), V::D(50.0), V::D(50.0)])).collect();
    file(&[
        Nd("Objects", vec![], vec![Nd("Geometry", vec![V::L(10), V::S("g"), V::S("Mesh")], vec![Nd("Vertices", vec![V::Ds(v)], vec![]), Nd("PolygonVertexIndex", vec![V::Is(ix)], vec![])]),
            Nd("Model", vec![V::L(1), V::S("Lid"), V::S("Mesh")], vec![Nd("Properties70", vec![], pivots)])]),
        Nd("Connections", vec![], [(10, 1), (1, 0)].iter().map(|(a, z)| Nd("C", vec![V::S("OO"), V::L(*a), V::L(*z)], vec![])).collect()),
    ], true, true)
}
/// A body that two bones move, under a node of its own; a hat on the upper bone with a plume on it, and a post that hangs on none.
pub fn man() -> Vec<u8> {
    let geo = |id: i64| Nd("Geometry", vec![V::L(id), V::S("g"), V::S("Mesh")], vec![Nd("Vertices", vec![V::Ds(vec![0.0, 0.0, 0.0, 100.0, 0.0, 0.0, 0.0, 100.0, 0.0])], vec![]), Nd("PolygonVertexIndex", vec![V::Is(vec![0, 1, -3])], vec![])]);
    let model = |id: i64, n: &'static str, t: &'static str| Nd("Model", vec![V::L(id), V::S(n), V::S(t)], vec![]);
    let bone = |id: i64, v: Vec<i32>| Nd("Deformer", vec![V::L(id), V::S(""), V::S("Cluster")], vec![Nd("Weights", vec![V::Ds(vec![1.0; v.len()])], vec![]), Nd("Indexes", vec![V::Is(v)], vec![])]);
    let ties = [(10, 1), (11, 5), (12, 6), (13, 7), (1, 2), (3, 2), (4, 3), (5, 4), (6, 5), (7, 2), (20, 10), (21, 20), (22, 20), (3, 21), (4, 22)];
    file(&[
        Nd("Objects", vec![], vec![geo(10), geo(11), geo(12), geo(13), model(1, "Body", "Mesh"), model(2, "Man", "Null"), model(3, "Hip", "LimbNode"), model(4, "Neck", "LimbNode"), model(5, "Hat.big", "Mesh"), model(6, "Plume", "Mesh"), model(7, "Post", "Mesh"),
            Nd("Deformer", vec![V::L(20), V::S(""), V::S("Skin")], vec![]), bone(21, vec![0, 1]), bone(22, vec![2])]),
        Nd("Connections", vec![], ties.iter().map(|(a, z)| Nd("C", vec![V::S("OO"), V::L(*a), V::L(*z)], vec![])).collect()),
    ], true, true)
}

/// A take of two seconds that swings a knee on a hip, as an animation file holds it; with `mesh`, a triangle drawn too.
pub fn take(mesh: bool) -> Vec<u8> {
    const SEC: i64 = 46_186_158_000;
    let model = |id: i64, n: &'static str, t: &'static str| Nd("Model", vec![V::L(id), V::S(n), V::S(t)], vec![]);
    let mut objs = vec![model(3, "Hip", "LimbNode"), model(4, "Knee", "LimbNode"),
        Nd("AnimationStack", vec![V::L(30), V::S("Take 001"), V::S("")], vec![Nd("Properties70", vec![], vec![p("LocalStart", vec![V::L(0)]), p("LocalStop", vec![V::L(2 * SEC)])])]),
        Nd("AnimationLayer", vec![V::L(31), V::S("Base"), V::S("")], vec![]),
        Nd("AnimationCurveNode", vec![V::L(32), V::S("R"), V::S("")], vec![]),
        Nd("AnimationCurve", vec![V::L(33), V::S(""), V::S("")], vec![Nd("KeyTime", vec![V::Ls(vec![0, SEC, 2 * SEC])], vec![]), Nd("KeyValueFloat", vec![V::Fs(vec![0.0, 60.0, 0.0])], vec![])])];
    let mut ties = vec![Nd("C", vec![V::S("OO"), V::L(4), V::L(3)], vec![]), Nd("C", vec![V::S("OO"), V::L(31), V::L(30)], vec![]), Nd("C", vec![V::S("OO"), V::L(32), V::L(31)], vec![]),
        Nd("C", vec![V::S("OP"), V::L(32), V::L(4), V::S("Lcl Rotation")], vec![]), Nd("C", vec![V::S("OP"), V::L(33), V::L(32), V::S("d|X")], vec![])];
    if mesh {
        objs.push(Nd("Geometry", vec![V::L(10), V::S("g"), V::S("Mesh")], vec![Nd("Vertices", vec![V::Ds(vec![0.0, 0.0, 0.0, 100.0, 0.0, 0.0, 0.0, 100.0, 0.0])], vec![]), Nd("PolygonVertexIndex", vec![V::Is(vec![0, 1, -3])], vec![])]));
        objs.push(model(1, "Body", "Mesh"));
        ties.push(Nd("C", vec![V::S("OO"), V::L(10), V::L(1)], vec![]));
    }
    file(&[Nd("Objects", vec![], objs), Nd("Connections", vec![], ties)], true, true)
}
/// A silent 8 kHz 16-bit mono WAV.
pub fn wav_bytes(ms: u32) -> Vec<u8> { wav(8000, 1, &vec![0; (8 * ms) as usize]) }
/// A 16-bit WAV of these samples.
pub fn wav(rate: u32, ch: u16, s: &[i16]) -> Vec<u8> {
    let n = s.len() as u32 * 2;
    let mut b = b"RIFF".to_vec();
    b.extend((36 + n).to_le_bytes());
    b.extend(b"WAVEfmt \x10\0\0\0\x01\0");
    b.extend(ch.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * ch as u32 * 2).to_le_bytes());
    b.extend((ch * 2).to_le_bytes());
    b.extend([16, 0]);
    b.extend(b"data");
    b.extend(n.to_le_bytes());
    for x in s { b.extend(x.to_le_bytes()); }
    b
}
/// A low tone, both sides the same.
pub fn tone(secs: f32, level: f32) -> Vec<u8> { tone_at(secs, level, 440.0) }
pub fn tone_at(secs: f32, level: f32, hz: f32) -> Vec<u8> {
    wav(44100, 2, &(0..(secs * 44100.0) as usize).flat_map(|i| { let v = ((i as f32 * hz * std::f32::consts::TAU / 44100.0).sin() * level * 32000.0) as i16; [v, v] }).collect::<Vec<_>>())
}
/// Hiss from a fixed seed.
pub fn hiss(secs: f32, level: f32) -> Vec<u8> {
    let mut x = 12345u32;
    wav(44100, 1, &(0..(secs * 44100.0) as usize).map(|_| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; (((x >> 16) as f32 / 32768.0 - 1.0) * level * 32000.0) as i16 }).collect::<Vec<_>>())
}
/// A picture of these pixels.
pub fn png(w: u32, h: u32, at: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut raw = Vec::new();
    for y in 0..h { raw.push(0); for x in 0..w { raw.extend(at(x, y)); } }
    let mut o = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut put = |t: &[u8], d: &[u8]| { o.extend((d.len() as u32).to_be_bytes()); o.extend(t); o.extend(d); o.extend([0; 4]); };
    let mut head = [w.to_be_bytes(), h.to_be_bytes()].concat();
    head.extend([8, 6, 0, 0, 0]);
    put(b"IHDR", &head);
    put(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
    put(b"IEND", &[]);
    o
}
/// The same picture as an uncompressed TGA, stored bottom up.
pub fn tga(w: u32, h: u32, at: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut o = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, w as u8, (w >> 8) as u8, h as u8, (h >> 8) as u8, 32, 8];
    for y in (0..h).rev() { for x in 0..w { let c = at(x, y); o.extend([c[2], c[1], c[0], c[3]]); } }
    o
}
/// The same picture as a TIFF that is not packed: eight bits of colour and alpha, from the top.
pub fn tiff(w: u32, h: u32, at: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut o = b"II*\0\0\0\0\0".to_vec();
    for y in 0..h { for x in 0..w { o.extend(at(x, y)); } }
    let (n, depths) = (w * h * 4, o.len() as u32);
    for _ in 0..4 { o.extend(8u16.to_le_bytes()); }
    let dir = o.len() as u32;
    o[4..8].copy_from_slice(&dir.to_le_bytes());
    let tags: [(u16, u16, u32, u32); 8] = [(256, 4, 1, w), (257, 4, 1, h), (258, 3, 4, depths), (259, 3, 1, 1), (262, 3, 1, 2), (273, 4, 1, 8), (277, 3, 1, 4), (279, 4, 1, n)];
    o.extend((tags.len() as u16).to_le_bytes());
    for (id, kind, count, v) in tags { o.extend(id.to_le_bytes()); o.extend(kind.to_le_bytes()); o.extend(count.to_le_bytes()); o.extend(v.to_le_bytes()); }
    o.extend([0; 4]);
    o
}
/// A white frame with nothing inside it.
pub fn frame_png(w: u32, h: u32, edge: u32) -> Vec<u8> {
    png(w, h, |x, y| [255, 255, 255, if x < edge || y < edge || x >= w - edge || y >= h - edge { 255 } else { 0 }])
}
/// A folder of the test's own in the temp folder, made empty, and gone when the test ends, passed or failed.
pub struct Tmp(std::path::PathBuf);
impl Drop for Tmp { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
impl std::ops::Deref for Tmp { type Target = std::path::Path; fn deref(&self) -> &std::path::Path { &self.0 } }
impl AsRef<std::path::Path> for Tmp { fn as_ref(&self) -> &std::path::Path { &self.0 } }
pub fn tmp(name: &str) -> Tmp {
    let d = std::env::temp_dir().join(format!("afk-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    Tmp(d)
}

/// A value in a file saved as binary, with the layout it is saved under.
#[derive(Clone)]
pub enum Y { I(i32), F(f32), B(bool), T(String), V(Vec<(&'static str, f32)>), P(i32, i64), Bytes(Vec<u8>), L(Vec<Y>), Pair(Box<Y>, Box<Y>), S(&'static str, Vec<(&'static str, Y)>) }
impl Y { pub fn s(kind: &'static str, f: Vec<(&'static str, Y)>) -> Y { Y::S(kind, f) } }
struct Part { kind: &'static str, name: &'static str, size: i32, flags: u32, kids: Vec<Part> }
fn layout(v: &Y, name: &'static str, version: u32) -> Part {
    let n = |kind, name, size, flags, kids| Part { kind, name, size, flags, kids };
    let list = |name, item: Part| n("vector", name, -1, 0, vec![n("Array", "Array", -1, 0x4000, vec![n("int", "size", 4, 0, vec![]), item])]);
    match v {
        Y::I(_) => n("int", name, 4, 0, vec![]),
        Y::F(_) => n("float", name, 4, 0, vec![]),
        Y::B(_) => n("bool", name, 1, 0x4000, vec![]),
        Y::T(_) => Part { kind: "string", ..list(name, n("char", "data", 1, 0, vec![])) },
        Y::V(f) => n("Vector3f", name, 4 * f.len() as i32, 0, f.iter().map(|x| n("float", x.0, 4, 0, vec![])).collect()),
        Y::P(..) => n("PPtr<Object>", name, -1, 0, vec![n("int", "m_FileID", 4, 0, vec![]), if version < 14 { n("int", "m_PathID", 4, 0, vec![]) } else { n("SInt64", "m_PathID", 8, 0, vec![]) }]),
        Y::Bytes(_) => list(name, n("UInt8", "data", 1, 0, vec![])),
        Y::L(l) => list(name, l.first().map_or_else(|| n("int", "data", 4, 0, vec![]), |x| layout(x, "data", version))),
        Y::Pair(a, b) => n("pair", name, -1, 0, vec![layout(a, "first", version), layout(b, "second", version)]),
        Y::S(kind, f) => n(kind, name, if f.is_empty() { 0 } else { -1 }, 0, f.iter().map(|(k, v)| layout(v, k, version)).collect()),
    }
}
fn value(o: &mut Vec<u8>, v: &Y, version: u32) {
    let align = |o: &mut Vec<u8>| while o.len() % 4 != 0 { o.push(0) };
    let run = |o: &mut Vec<u8>, b: &[u8]| { o.extend((b.len() as u32).to_le_bytes()); o.extend(b); };
    match v {
        Y::I(x) => o.extend(x.to_le_bytes()),
        Y::F(x) => o.extend(x.to_le_bytes()),
        Y::B(x) => { o.push(*x as u8); align(o); }
        Y::T(x) => { run(o, x.as_bytes()); align(o); }
        Y::V(f) => for x in f { o.extend(x.1.to_le_bytes()) },
        Y::P(f, id) => { o.extend(f.to_le_bytes()); if version < 14 { o.extend((*id as i32).to_le_bytes()) } else { o.extend(id.to_le_bytes()) } }
        Y::Bytes(b) => { run(o, b); align(o); }
        Y::L(l) => { o.extend((l.len() as u32).to_le_bytes()); for x in l { value(o, x, version) } align(o); }
        Y::Pair(a, b) => { value(o, a, version); value(o, b, version) }
        Y::S(_, f) => for (_, x) in f { value(o, x, version) },
    }
}
fn word(o: &mut Vec<u8>, s: &str) { o.extend(s.as_bytes()); o.push(0); }
fn tree(o: &mut Vec<u8>, p: &Part, version: u32) {
    if version == 9 {
        word(o, p.kind); word(o, p.name);
        for x in [p.size, 0, 0, 1, p.flags as i32, p.kids.len() as i32] { o.extend(x.to_le_bytes()); }
        for k in &p.kids { tree(o, k, version); }
        return;
    }
    fn row(p: &Part, deep: u8, rows: &mut Vec<u8>, words: &mut Vec<u8>, n: &mut u32) {
        *n += 1;
        rows.extend([1, 0, deep, 0]);
        // two of the names every file may use are pointed at, the rest are held
        for s in [p.kind, p.name] { let at = match s { "Array" => 0x8000_0000u32 | 49, "m_Name" => 0x8000_0000 | 427, _ => { let at = words.len() as u32; word(words, s); at } }; rows.extend(at.to_le_bytes()); }
        for x in [p.size, 0, p.flags as i32] { rows.extend(x.to_le_bytes()); }
        for k in &p.kids { row(k, deep + 1, rows, words, n); }
    }
    let (mut rows, mut words, mut n) = (vec![], vec![], 0);
    row(p, 0, &mut rows, &mut words, &mut n);
    for x in [n, words.len() as u32] { o.extend(x.to_le_bytes()); }
    o.extend(rows);
    o.extend(words);
}
/// A Unity file saved as binary by format 9, 15 or 17: (class, number, value) for each object, and (guid, type) for each file it points at.
pub fn saved(version: u32, objects: &[(i32, i64, Y)], files: &[(&str, i32)]) -> Vec<u8> {
    let kind = |v: &Y| match v { Y::S(k, _) => *k, _ => "Base" };
    // a type for each class, and one for what only stands for another
    let key = |o: &(i32, i64, Y)| if kind(&o.2) == "EditorExtension" { (-1, kind(&o.2)) } else { (o.0, kind(&o.2)) };
    let mut types: Vec<((i32, &str), i32, &Y)> = vec![];
    for o in objects { if !types.iter().any(|t| t.0 == key(o)) { types.push((key(o), o.0, &o.2)); } }
    let mut data = vec![];
    let mut at = vec![];
    for o in objects {
        while data.len() % 8 != 0 { data.push(0); }
        let mut one = vec![];
        value(&mut one, &o.2, version);
        at.push((data.len() as u32, one.len() as u32));
        data.extend(one);
    }
    let mut o = vec![0u8; 20];
    let num = |o: &mut Vec<u8>, x: i32| o.extend(x.to_le_bytes());
    let align = |o: &mut Vec<u8>| while o.len() % 4 != 0 { o.push(0) };
    word(&mut o, "5.0.0");
    num(&mut o, -2);
    if version >= 15 { o.push(1); }
    num(&mut o, types.len() as i32);
    for (k, class, v) in &types {
        if version == 17 { num(&mut o, *class); o.extend([0, 0xff, 0xff]); if *class == 114 { o.extend([0; 16]); } o.extend([0; 16]); }
        else { num(&mut o, k.0); if version == 15 { if k.0 < 0 { o.extend([0; 16]); } o.extend([0; 16]); } }
        tree(&mut o, &layout(v, "Base", version), version);
    }
    if version < 14 { num(&mut o, 0); }
    num(&mut o, objects.len() as i32);
    for (x, at) in objects.iter().zip(&at) {
        if version >= 14 { align(&mut o); o.extend(x.1.to_le_bytes()); } else { num(&mut o, x.1 as i32); }
        num(&mut o, at.0 as i32);
        num(&mut o, at.1 as i32);
        num(&mut o, if version == 17 { types.iter().position(|t| t.0 == key(x)).unwrap() as i32 } else { key(x).0 });
        if version < 17 { o.extend((x.0 as u16).to_le_bytes()); o.extend([0; 2]); if version == 15 { o.push(0); } }
    }
    if version >= 11 { num(&mut o, 0); }
    num(&mut o, files.len() as i32);
    for (g, t) in files {
        o.push(0);
        let g = g.as_bytes();
        let d = |c: u8| (c as char).to_digit(16).unwrap() as u8;
        o.extend(g.chunks(2).map(|c| d(c[0]) | d(c[1]) << 4));
        num(&mut o, *t);
        o.push(0);
    }
    o.push(0);
    let meta = o.len() - 16;
    while o.len() % 16 != 0 { o.push(0); }
    let start = o.len();
    o.extend(data);
    for (i, x) in [meta as u32, o.len() as u32, version, start as u32].into_iter().enumerate() { o[i * 4..i * 4 + 4].copy_from_slice(&x.to_be_bytes()); }
    o
}
