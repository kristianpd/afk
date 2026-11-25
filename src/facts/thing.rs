//! A finished object as afk holds it, whichever engine it came from: what stands where, what it is drawn with and
//! what can be run into. One engine's reader makes it; another's writer and the measuring read it.
use super::M;

/// The project's own key for a file. Empty: none.
pub type Key = String;
/// Nodes in order, each after the one it lies in.
#[derive(Clone, Default, Debug)]
pub struct Thing { pub nodes: Vec<Node> }
/// `name` is plain and no brother has it; `up` is the path of what it lies in (`.` the first node, none for that node itself).
#[derive(Clone, Debug)]
pub struct Node { pub name: String, pub up: Option<String>, pub at: Option<M>, pub on: Option<bool>, pub is: Is }
#[derive(Clone, Debug)]
pub enum Is {
    Empty,
    /// A mesh, with the materials that lie over its own.
    Mesh { mesh: Mesh, mats: Vec<Key> },
    /// What shapes belong to; nothing is stopped by an area.
    Body { area: bool },
    Shape { shape: Shape, off: bool },
    Lamp { lamp: Lamp, color: [f64; 3], power: f64, shadow: bool, range: f64, angle: f64 },
    Camera { angle: f64 },
    /// Another thing or a whole model file.
    Held { what: Key, model: bool, mats: Vec<Key> },
    /// What is changed in a part of something held: its place, whether it is seen, its materials. For a part of a model, which.
    Within { mats: Vec<Key>, of: Option<(Key, usize)> },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lamp { Spot, Sun, Point }
#[derive(Clone, Debug)]
pub enum Mesh {
    Built(Built),
    /// One of those in a file of bare meshes.
    Loose(Key, usize),
    /// One piece of a model file.
    Piece(Key, usize),
}
#[derive(Clone, Copy, Debug)]
pub enum Built { Box, Ball, Capsule, Cylinder, Plane }
#[derive(Clone, Debug)]
pub enum Shape { Box([f64; 3]), Ball(f64), Capsule(f64, f64), Of(Mesh, bool) }
impl Node {
    pub fn path(&self) -> String { match self.up.as_deref() { None => ".".into(), Some(".") => self.name.clone(), Some(u) => format!("{u}/{}", self.name) } }
}
impl Built {
    /// Its triangles, as large as engines make it.
    pub fn tris(self) -> Vec<[[f32; 3]; 3]> {
        const N: usize = 16;
        let mut o = vec![];
        let mut quad = |a: [f64; 3], b: [f64; 3], c: [f64; 3], d: [f64; 3]| for t in [[a, b, c], [a, c, d]] { let t = t.map(|p| p.map(|x| x as f32)); if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] { o.push(t); } };
        match self {
            Built::Plane => quad([-5.0, 0.0, 5.0], [5.0, 0.0, 5.0], [5.0, 0.0, -5.0], [-5.0, 0.0, -5.0]),
            Built::Box => for k in 0..3 { for s in [-0.5f64, 0.5] {
                let at = |u: f64, v: f64| { let mut p = [0.0; 3]; p[k] = s; p[(k + 1) % 3] = u * s.signum() * 0.5; p[(k + 2) % 3] = v * 0.5; p };
                quad(at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0));
            } },
            // an outline turned about y
            Built::Ball | Built::Capsule | Built::Cylinder => {
                let mut line: Vec<[f64; 2]> = match self { Built::Cylinder => vec![[0.0, -1.0], [0.5, -1.0], [0.5, 1.0], [0.0, 1.0]], _ => (0..=N).map(|i| { let a = std::f64::consts::PI * (i as f64 / N as f64 - 0.5); [a.cos() * 0.5, a.sin() * 0.5] }).collect() };
                if let Built::Capsule = self { for p in &mut line { p[1] += if p[1] >= 0.0 { 0.5 } else { -0.5 }; } }
                for w in line.windows(2) { for i in 0..N {
                    let at = |p: [f64; 2], i: usize| { let a = std::f64::consts::TAU * (i % N) as f64 / N as f64; let r = if p[0] < 1e-9 { 0.0 } else { p[0] }; [r * a.cos(), p[1], -r * a.sin()] };
                    quad(at(w[0], i), at(w[0], i + 1), at(w[1], i + 1), at(w[1], i));
                } }
            }
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn built_in_meshes_are_closed_and_face_out() {
        for (b, size) in [(Built::Box, [1.0, 1.0, 1.0]), (Built::Ball, [1.0, 1.0, 1.0]), (Built::Capsule, [1.0, 2.0, 1.0]), (Built::Cylinder, [1.0, 2.0, 1.0])] {
            let t = b.tris();
            let (mut lo, mut hi, mut vol) = ([9f32; 3], [-9f32; 3], 0.0);
            for t in &t {
                for p in t { for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]); } }
                let [a, b, c] = t;
                vol += a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0]);
            }
            for k in 0..3 { assert!((hi[k] - lo[k] - size[k]).abs() < 0.01, "{b:?}"); }
            assert!(vol / 6.0 > 0.4, "{b:?} {vol}");
        }
        assert_eq!(Built::Plane.tris().len(), 2);
    }
}
