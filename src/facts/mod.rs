//! Measured facts read straight from asset files. No engine is started and nothing in a file is run.
pub mod fbx;
pub mod godot;
pub mod gltf;
pub mod look;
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
}
impl Facts {
    pub fn err(e: &str) -> Facts { Facts { err: e.into(), ..Default::default() } }
    pub fn line(&self) -> String {
        let c = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        format!("{:.3}\t{:.3}\t{:.3}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", self.size[0], self.size[1], self.size[2], self.tris,
            c(&self.colliders), self.lods, self.ms, self.px[0], self.px[1], c(&self.textures), c(&self.err))
    }
    pub fn parse(c: &[&str]) -> Option<Facts> {
        if c.len() < 11 { return None; }
        let f = |i: usize| c[i].parse().unwrap_or(0.0);
        let u = |i: usize| c[i].parse().unwrap_or(0);
        Some(Facts { size: [f(0), f(1), f(2)], tris: u(3), colliders: c[4].into(), lods: u(5), ms: u(6), px: [u(7), u(8)], textures: c[9].into(), err: c[10].into() })
    }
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
        _ => media::read(path, ext),
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(go)) {
        Ok(Ok(f)) => f,
        Ok(Err(e)) => Facts::err(&e),
        Err(_) => Facts::err("reader failed"),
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
