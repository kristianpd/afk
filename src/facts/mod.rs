//! Measured facts read straight from asset files. No engine is started and nothing in a file is run.
pub mod fbx;
pub mod godot;
pub mod gltf;
pub mod look;
pub mod mat;
pub mod media;
pub mod sound;
use std::path::Path;

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Facts {
    /// Width, height, depth in metres, y up. All zero when unknown.
    pub size: [f32; 3],
    pub tris: u32,
    /// For example "2 box, 1 convex".
    pub colliders: String,
    pub lods: u32,
    pub ms: u32,
    pub px: [u32; 2],
    pub textures: String,
    pub err: String,
    /// Words for what it is like, and 32 numbers (in hex) that are close for things that are alike.
    pub tags: String,
    pub print: String,
    /// Which version of its reader measured it.
    pub ver: u32,
}
impl Facts {
    pub fn err(e: &str) -> Facts { Facts { err: e.into(), ..Default::default() } }
    pub fn line(&self) -> String {
        let c = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        format!("{:.3}\t{:.3}\t{:.3}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", self.size[0], self.size[1], self.size[2], self.tris,
            c(&self.colliders), self.lods, self.ms, self.px[0], self.px[1], c(&self.textures), c(&self.err), c(&self.tags), self.print, self.ver)
    }
    pub fn parse(c: &[&str]) -> Option<Facts> {
        if c.len() < 11 { return None; }
        let f = |i: usize| c[i].parse().unwrap_or(0.0);
        let u = |i: usize| c[i].parse().unwrap_or(0);
        Some(Facts { size: [f(0), f(1), f(2)], tris: u(3), colliders: c[4].into(), lods: u(5), ms: u(6), px: [u(7), u(8)], textures: c[9].into(), err: c[10].into(), tags: c.get(11).unwrap_or(&"").to_string(), print: c.get(12).unwrap_or(&"").to_string(), ver: c.get(13).and_then(|v| v.parse().ok()).unwrap_or(0) })
    }
}

/// Raised when a reader learns to say more; files measured by an older one are read again.
pub fn ver(ext: &str) -> u32 { match ext { "wav" | "png" | "tga" => 1, _ => 0 } }
/// A print as it is kept in a line.
pub fn hex(p: &[u8; 32]) -> String { p.iter().map(|b| format!("{b:02x}")).collect() }
pub fn unhex(s: &str) -> Option<[u8; 32]> {
    let mut o = [0; 32];
    if s.len() != 64 || !s.is_ascii() { return None; }
    for (i, b) in o.iter_mut().enumerate() { *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?; }
    Some(o)
}
/// How unlike two things are, 0 to 1. None when they are not the same sort of thing.
pub fn apart(a: &[u8], b: &[u8]) -> Option<f32> {
    const SOUND: [u8; 32] = [0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 2, 2, 2, 2, 1, 1];
    const PICTURE: [u8; 32] = [0, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 2, 3, 3, 2, 2, 5];
    const SHAPE: [u8; 32] = [0, 5, 5, 4, 3, 3, 3, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1];
    if a[0] != b[0] { return None; }
    let w = match a[0] { 1 => &SOUND, 2 => &PICTURE, 3 => &SHAPE, _ => return None };
    let (mut d, mut t) = (0u32, 0u32);
    for i in 1..32 { d += w[i] as u32 * a[i].abs_diff(b[i]) as u32; t += w[i] as u32; }
    Some(d as f32 / (t * 255) as f32)
}

/// Counted list of kinds: ["box","box","mesh"] -> "2 box, 1 mesh".
pub fn counted(v: &[String]) -> String {
    let mut k: Vec<&String> = v.iter().collect();
    k.sort();
    k.dedup();
    k.iter().map(|x| format!("{} {}", v.iter().filter(|y| y == x).count(), x)).collect::<Vec<_>>().join(", ")
}

pub fn can_read(ext: &str) -> bool {
    matches!(ext, "fbx" | "glb" | "gltf" | "obj" | "tscn" | "wav" | "ogg" | "flac" | "png" | "tga" | "jpg" | "jpeg")
}

pub fn read(path: &Path, ext: &str, cache: &godot::Cache) -> Facts {
    let go = || match ext {
        "fbx" => fbx::read(&std::fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string()),
        "glb" | "gltf" => gltf::read(path),
        "obj" => media::obj(path),
        "tscn" => godot::read(path, cache),
        _ => media::read(path, ext).map(|f| described(path, ext, f)),
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(go)) {
        Ok(Ok(f)) => Facts { ver: ver(ext), ..f },
        Ok(Err(e)) => Facts { ver: ver(ext), ..Facts::err(&e) },
        Err(_) => Facts { ver: ver(ext), ..Facts::err("reader failed") },
    }
}
/// What its samples or pixels say. A file whose header is fine and whose body is not keeps what the header said.
fn described(path: &Path, ext: &str, f: Facts) -> Facts {
    use std::io::Read;
    static BIG: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let go = || -> Option<(Vec<String>, [u8; 32])> {
        match ext {
            "wav" => {
                let mut b = Vec::new();
                std::fs::File::open(path).ok()?.take(48 << 20).read_to_end(&mut b).ok()?;
                sound::read(&b)
            }
            "png" | "tga" => {
                // only one very large picture at a time: each takes hundreds of megabytes
                let area = f.px[0] as u64 * f.px[1] as u64;
                let _one = (area > 4096 * 2048).then(|| BIG.lock().unwrap_or_else(|e| e.into_inner()));
                let l = look::look(&crate::art::load(path).ok()?);
                Some((l.tags(&path.file_stem()?.to_string_lossy()).into_iter().map(String::from).collect(), l.print))
            }
            _ => None,
        }
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(go)) {
        Ok(Some((t, p))) => Facts { tags: t.join(" "), print: hex(&p), ..f },
        _ => f,
    }
}

pub type M = [[f64; 4]; 3];
pub const ID: M = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
pub fn mul(a: &M, b: &M) -> M {
    let mut o = [[0.0; 4]; 3];
    for i in 0..3 {
        for j in 0..4 {
            o[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j] + if j == 3 { a[i][3] } else { 0.0 };
        }
    }
    o
}
#[derive(Clone, Copy, Debug)]
pub struct Bounds { pub lo: [f64; 3], pub hi: [f64; 3] }
impl Bounds {
    pub fn empty() -> Bounds { Bounds { lo: [f64::INFINITY; 3], hi: [f64::NEG_INFINITY; 3] } }
    pub fn is_empty(&self) -> bool { self.hi[0] < self.lo[0] }
    pub fn add(&mut self, m: &M, p: [f64; 3]) {
        for i in 0..3 {
            let q = m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2] + m[i][3];
            if q < self.lo[i] { self.lo[i] = q; }
            if q > self.hi[i] { self.hi[i] = q; }
        }
    }
    pub fn add_box(&mut self, m: &M, b: &Bounds) {
        if b.is_empty() { return; }
        for c in 0..8 {
            let s = |i: usize| if c >> i & 1 == 0 { b.lo[i] } else { b.hi[i] };
            self.add(m, [s(0), s(1), s(2)]);
        }
    }
    pub fn size(&self, unit: f64) -> [f32; 3] {
        if self.is_empty() { return [0.0; 3]; }
        [0, 1, 2].map(|i| ((self.hi[i] - self.lo[i]) * unit) as f32)
    }
}
