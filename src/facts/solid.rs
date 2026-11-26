//! What a model is like: its proportions, how boxy or round, how symmetric, how many loose parts, what colours it is
//! drawn in. Worked out from its triangles, which are also what a sheet draws.
use super::look;
use super::mat::{Alpha, Mat};
use crate::art::Pic;
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct Tri { pub p: [[f32; 3]; 3], pub uv: [[f32; 2]; 3], pub mat: usize }
/// Metres, y up. A corner's place on its picture is counted from the picture's top left.
#[derive(Clone, Debug, Default)]
pub struct Solid {
    pub tris: Vec<Tri>, pub mats: Vec<Mat>, pub rigged: bool,
    /// Names of its separate pieces and marked places, of its joints, of its face and body shapes, of the takes in it.
    pub nodes: Vec<String>, pub joints: Vec<String>, pub morphs: Vec<String>, pub takes: Vec<String>,
}
#[derive(Debug, Default)]
pub struct Shape {
    pub size: [f32; 3],
    /// Share of the surface that faces along an axis; how many ways the surface faces, 0 to 1.
    pub boxy: f32, pub ways: f32,
    /// How alike its halves are, left to right and front to back.
    pub sides: f32,
    pub parts: usize,
    /// Where its own zero is, and the step its width, height and depth are whole multiples of.
    pub origin: &'static str, pub grid: f32,
    /// It can be gone into: walls face inwards too.
    pub inside: bool,
    /// Which of a body's shape its joints make, how many joints, face shapes and takes there are.
    pub human: bool, pub joints: usize, pub morphs: usize, pub takes: usize,
    pub colours: Vec<(&'static str, f32)>,
    pub glass: bool, pub glow: bool, pub rigged: bool, pub mats: usize,
    pub print: [u8; 32],
}
const N: usize = 2048;
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn len(a: [f32; 3]) -> f32 { (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt() }
/// Twice a triangle's area, its direction the way the triangle faces.
fn face(t: &Tri) -> [f32; 3] { cross(sub(t.p[1], t.p[0]), sub(t.p[2], t.p[0])) }

/// The colour of one point of a material.
pub fn point(m: Option<&Mat>, pic: Option<&Pic>, uv: [f32; 2]) -> [f32; 4] {
    let base = m.map_or([0.7, 0.7, 0.7, 1.0], |m| m.base);
    let Some((p, m)) = pic.filter(|p| p.w > 0 && p.h > 0).zip(m) else { return base };
    let wrap = |x: f32, n: usize| { let x = x.rem_euclid(1.0); ((if x.is_finite() { x } else { 0.0 }) * n as f32) as usize % n };
    let c = p.px[wrap(uv[1] * m.uv[1] + m.uv[3], p.h) * p.w + wrap(uv[0] * m.uv[0] + m.uv[2], p.w)];
    let mut o = [0, 1, 2, 3].map(|k| c[k] as f32 / 255.0 * base[k]);
    if m.alpha == Alpha::Solid { o[3] = 1.0; }
    if let Alpha::Cut(a) = m.alpha { o[3] = (o[3] > a) as u8 as f32; }
    o
}
/// Numbers that stay the same when a model is moved, turned or made larger, and when its triangles come in another
/// order: how many triangles, the root of its surface (its own scale), then six of its form, three of where its
/// corners fall on its picture, and one whose sign is turned about in its mirror image. The same model saved twice is a hair off in each, so they are compared, never hashed.
pub fn core(s: &Solid) -> Option<Vec<f64>> {
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let len = |a: [f64; 3]| (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    let (mut n, mut area, mut edges, mut mid) = (0u32, 0f64, 0f64, [0f64; 3]);
    let (mut uv, mut on) = ([0f64; 3], Vec::with_capacity(s.tris.len()));
    for t in &s.tris {
        let q = t.p.map(|p| p.map(|x| x as f64));
        let a = len(cross(sub(q[1], q[0]), sub(q[2], q[0]))) / 2.0;
        if !(a.is_finite() && a > 0.0) { continue; }
        n += 1;
        area += a;
        for k in 0..3 { edges += len(sub(q[(k + 1) % 3], q[k])); mid[k] += a * (q[0][k] + q[1][k] + q[2][k]) / 3.0; }
        for c in t.uv { let (u, v) = (c[0] as f64, c[1] as f64); if u.is_finite() && v.is_finite() { uv[0] += a * u; uv[1] += a * v; uv[2] += a * (u * u + v * v); } }
        on.push((a, q));
    }
    if n == 0 { return None; }
    let root = area.sqrt();
    let mid = mid.map(|x| x / area);
    // the spread of its surface about its middle; what of it no turn changes
    let (mut m, mut four, mut vol, mut lean) = ([[0f64; 3]; 3], 0f64, 0f64, [0f64; 3]);
    for (a, q) in &on {
        let q = q.map(|x| sub(x, mid));
        let c = [0, 1, 2].map(|k| (q[0][k] + q[1][k] + q[2][k]) / 3.0);
        for x in q.iter().chain([&c]) {
            for i in 0..3 { for j in 0..3 { m[i][j] += a * x[i] * x[j] / 4.0; } }
            four += a * len(*x).powi(4) / 4.0;
            let far = len(*x).powi(2);
            for k in 0..3 { lean[k] += a * far * x[k] / 4.0; }
        }
        let z = cross(q[1], q[2]);
        vol += q[0][0] * z[0] + q[0][1] * z[1] + q[0][2] * z[2];
    }
    // along its three main ways: worked out so that a hair's difference in a corner stays one
    let t = (m[0][0] + m[1][1] + m[2][2]) / 3.0;
    let off = m[0][1] * m[0][1] + m[0][2] * m[0][2] + m[1][2] * m[1][2];
    let r = (((0..3).map(|k| (m[k][k] - t).powi(2)).sum::<f64>() + 2.0 * off) / 6.0).sqrt();
    let b = |i: usize, j: usize| if r > 0.0 { (m[i][j] - if i == j { t } else { 0.0 }) / r } else { 0.0 };
    let det = b(0, 0) * (b(1, 1) * b(2, 2) - b(1, 2) * b(2, 1)) - b(0, 1) * (b(1, 0) * b(2, 2) - b(1, 2) * b(2, 0)) + b(0, 2) * (b(1, 0) * b(2, 1) - b(1, 1) * b(2, 0));
    let turn = (det / 2.0).clamp(-1.0, 1.0).acos() / 3.0;
    let (one, three) = (t + 2.0 * r * turn.cos(), t + 2.0 * r * (turn + 2.0 * std::f64::consts::FRAC_PI_3).cos());
    let two = area * area;
    // which way it leans, against its three main ways: a thing with two like halves has no hand
    let lean = lean.map(|x| x / (area * area * root));
    let by = |v: [f64; 3]| [0, 1, 2].map(|i| b(i, 0) * v[0] + b(i, 1) * v[1] + b(i, 2) * v[2]);
    let (l1, w) = (by(lean), len(lean));
    let z = cross(l1, by(l1));
    let hand = (lean[0] * z[0] + lean[1] * z[1] + lean[2] * z[2]) / (w * w * w + 1e-9);
    let o = vec![n as f64, root, edges / root / n as f64, one / two, (3.0 * t - one - three) / two, three / two, (four / (two * area)).sqrt(), vol.abs() / 6.0 / (area * root), uv[0] / area / 3.0, uv[1] / area / 3.0, uv[2] / area / 3.0, hand];
    o.iter().all(|x| x.is_finite()).then_some(o)
}
pub fn shape(s: &Solid, pics: &[Option<Arc<Pic>>]) -> Option<Shape> {
    let mut sum = Vec::with_capacity(s.tris.len());
    let (mut area, mut lo, mut hi) = (0f64, [f32::MAX; 3], [f32::MIN; 3]);
    let (mut flat, mut ways) = (0f64, [0f64; 26]);
    for t in &s.tris {
        let n = face(t);
        let a = len(n);
        let a = if a.is_finite() { a as f64 } else { 0.0 };
        area += a;
        sum.push(area);
        for p in &t.p { for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]); } }
        if a > 0.0 {
            let u = n.map(|x| x / a as f32);
            if u.iter().any(|x| x.abs() > 0.985) { flat += a; }
            // the nearest of the 26 ways a cube's faces, edges and corners point
            let c = u.map(|x| if x > 0.414 { 2 } else if x < -0.414 { 0 } else { 1 });
            let k = c[0] * 9 + c[1] * 3 + c[2];
            ways[if k > 13 { k - 1 } else { k }.min(25) as usize] += a;
        }
    }
    if area <= 0.0 { return None; }
    let size = [0, 1, 2].map(|k| hi[k] - lo[k]);
    let most = size.iter().copied().fold(0.0, f32::max);
    if most <= 0.0 || !most.is_finite() { return None; }
    let spread: f64 = ways.iter().filter(|w| **w > 0.0).map(|w| { let p = w / area; -p * p.ln() }).sum::<f64>() / 26f64.ln();
    // points spread evenly over the surface; the same model always gives the same ones
    let (mut pts, mut colours, mut glass, mut glow) = (Vec::with_capacity(N), std::collections::BTreeMap::<&str, f32>::new(), 0, 0);
    let (mut seen, mut known) = (0f32, 0f32);
    for k in 0..N {
        let at = (k as f64 + 0.5) / N as f64 * area;
        let t = &s.tris[sum.partition_point(|x| *x < at).min(s.tris.len() - 1)];
        let (mut a, mut b) = ((k as f32 * 0.754_877_7).fract(), (k as f32 * 0.569_840_3).fract());
        if a + b > 1.0 { (a, b) = (1.0 - a, 1.0 - b); }
        let c = 1.0 - a - b;
        pts.push([0, 1, 2].map(|i| t.p[0][i] * c + t.p[1][i] * a + t.p[2][i] * b));
        let m = s.mats.get(t.mat);
        let q = point(m, pics.get(t.mat).and_then(|p| p.as_deref()), [0, 1].map(|i| t.uv[0][i] * c + t.uv[1][i] * a + t.uv[2][i] * b));
        if m.is_some_and(|m| matches!(m.alpha, Alpha::Blend | Alpha::Add)) && q[3] < 0.95 { glass += 1; }
        if m.is_some_and(|m| m.emit != [0.0; 3] && (m.emit_tex.is_none())) { glow += 1; }
        // no picture and no colour of its own is not "grey"
        let told = m.is_some_and(|m| m.base_tex.is_none() && (m.sure || m.base[..3] != [1.0; 3] && m.base[..3] != [0.8; 3])) || pics.get(t.mat).is_some_and(|p| p.is_some());
        if told { known += 1.0; }
        if told && q[3] > 0.1 { *colours.entry(look::name(look::lab([0, 1, 2, 3].map(|i| (q[i] * 255.0) as u8)))).or_default() += 1.0; seen += 1.0; }
    }
    let mut colours: Vec<_> = colours.into_iter().map(|(k, v)| (k, v / seen.max(1.0))).collect();
    colours.sort_by(|a, b| b.1.total_cmp(&a.1));
    // nor is one plain paint all over, which is what a file is saved with when its picture is kept elsewhere
    let paint = |m: &Mat| (m.base[..3].iter().copied().fold(0.0, f32::max) - m.base[..3].iter().copied().fold(1.0, f32::min) < 0.02 && m.base[0] > 0.3).then_some(m.base[0]);
    let plain = pics.iter().all(|p| p.is_none()) && s.mats.first().and_then(paint).is_some_and(|b| s.mats.iter().all(|m| paint(m) == Some(b) && !m.sure));
    // of what is cut out of a picture, as leaves are, little may be left to see
    if plain || known < N as f32 * 0.3 || seen < N as f32 * 0.02 { colours.clear(); }
    // two halves are alike when the points of one fall where the points of the other do
    let half = |ax: usize| {
        let mut g = vec![[0f32; 2]; 6 * 6 * 6];
        for p in &pts {
            let mid = (lo[ax] + hi[ax]) / 2.0;
            let mut q = *p;
            let side = (q[ax] > mid) as usize;
            q[ax] = mid + (q[ax] - mid).abs();
            let c = [0, 1, 2].map(|i| { let (l, e) = if i == ax { (mid, size[i] / 2.0) } else { (lo[i], size[i]) }; if e > 0.0 { (((q[i] - l) / e * 6.0) as usize).min(5) } else { 0 } });
            g[c[0] * 36 + c[1] * 6 + c[2]][side] += 1.0;
        }
        let d: f32 = g.iter().map(|x| (x[0] - x[1]).abs()).sum();
        1.0 - d / N as f32
    };
    let (sides, ends) = (half(0), half(2));
    let parts = parts(s);
    let mut o = [0u8; 32];
    o[0] = 3;
    let q = |x: f32| (x * 255.0).clamp(0.0, 255.0) as u8;
    let (wide, deep) = (size[0].max(size[2]), size[0].min(size[2]));
    let boxy = (flat / area) as f32;
    let inside = (area as f32 / 2.0) / (2.0 * (size[0] * size[1] + size[1] * size[2] + size[0] * size[2])).max(1e-9);
    for (i, v) in [size[1] / most, deep / wide.max(1e-9), wide / most, boxy, spread as f32, (inside / 3.0).min(1.0), sides, ends].into_iter().enumerate() { o[1 + i] = q(v); }
    // how far apart its points are: the same for a thing however it is turned
    let mut d = [0f32; 15];
    for k in 0..N * 8 { let (a, b) = (pts[k % N], pts[(k * 7 + k / N * 331 + 1013) % N]); d[((len(sub(a, b)) / (most * 1.5) * 15.0) as usize).min(14)] += 1.0; }
    for k in 0..15 { o[9 + k] = q((d[k] / (N * 8) as f32).sqrt()); }
    // how far it reaches from its middle, floor to top
    let mut w = [(0f32, 0f32); 8];
    let mid = [(lo[0] + hi[0]) / 2.0, (lo[2] + hi[2]) / 2.0];
    for p in &pts { let k = (((p[1] - lo[1]) / size[1].max(1e-9) * 8.0) as usize).min(7); w[k].0 += (p[0] - mid[0]).hypot(p[2] - mid[1]); w[k].1 += 1.0; }
    for k in 0..8 { o[24 + k] = q(w[k].0 / w[k].1.max(1.0) / most * 1.6); }
    let (origin, grid, inside) = (origin(lo, hi), grid(size), self::inside(s, lo, hi));
    Some(Shape { origin, grid, inside, human: super::motion::human(s.joints.iter().map(|j| j.as_str())), joints: s.joints.len(), morphs: s.morphs.len(), takes: s.takes.len(), size, boxy, ways: spread as f32, sides, parts, colours, glass: glass > N / 50, glow: glow > N / 50, rigged: s.rigged, mats: s.mats.len(), print: o })
}
fn origin(lo: [f32; 3], hi: [f32; 3]) -> &'static str {
    let most = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f32::max);
    // 0 at the low side, 1 at the high one; what is far too thin to say counts as the middle
    let at = [0, 1, 2].map(|k| if hi[k] - lo[k] < most * 0.02 { 0.5 } else { -lo[k] / (hi[k] - lo[k]) });
    let mid = |x: f32| (x - 0.5).abs() < 0.12;
    let edge = |x: f32| x.abs() < 0.06 || (x - 1.0).abs() < 0.06;
    if at.iter().any(|x| !(-0.1..=1.1).contains(x)) { return if at.iter().any(|x| !(-1.0..=2.0).contains(x)) { "far off" } else { "outside it" }; }
    let flat = [at[0], at[2]];
    match (flat.map(mid), flat.map(edge), at[1]) {
        ([true, true], _, y) if y < 0.1 => "middle of its base",
        ([true, true], _, y) if mid(y) => "its middle",
        ([true, true], _, y) if y > 0.9 => "middle of its top",
        (_, [true, true], y) if y < 0.1 => "a corner of its base",
        (_, _, y) if y < 0.1 && flat.iter().any(|x| edge(*x)) && flat.iter().any(|x| mid(*x)) => "middle of one side of its base",
        _ => "inside it",
    }
}
/// The largest usual step all three sizes are whole multiples of; thin sides do not count.
fn grid(size: [f32; 3]) -> f32 {
    let big: Vec<f32> = size.iter().copied().filter(|x| *x >= 0.9).collect();
    if big.len() < 2 { return 0.0; }
    [5.0, 4.0, 3.0, 2.5, 2.0, 1.5, 1.0, 0.5].into_iter().find(|g| big.iter().all(|x| ((x / g).round() * g - x).abs() < 0.012 * g.min(1.0) && x / g > 0.9)).unwrap_or(0.0)
}
/// Whether someone could be in it: from points inside, the surfaces around face them.
fn inside(s: &Solid, lo: [f32; 3], hi: [f32; 3]) -> bool {
    if hi[1] - lo[1] < 2.0 || hi[0] - lo[0] < 2.0 || hi[2] - lo[2] < 2.0 || s.tris.len() > 60_000 || s.rigged { return false; }
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // files differ in which way round corners run; a closed body's volume tells
    let mid = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0);
    let vol: f32 = s.tris.iter().map(|t| dot(sub(t.p[0], mid), cross(sub(t.p[1], mid), sub(t.p[2], mid)))).sum();
    let out = if vol < 0.0 { -1.0 } else { 1.0 };
    let (mut rooms, mut asked) = (0, 0);
    for k in 0..9 {
        let f = [0.3, 0.5, 0.7];
        let o = [lo[0] + (hi[0] - lo[0]) * f[k % 3], lo[1] + (hi[1] - lo[1]).min(3.0) * 0.5, lo[2] + (hi[2] - lo[2]) * f[k / 3]];
        asked += 1;
        let (mut facing, mut hits) = (0, 0);
        for d in [[1.0, 0.013, 0.021], [-1.0, 0.017, 0.011], [0.014, 1.0, 0.019], [0.012, 0.016, 1.0], [0.018, 0.015, -1.0]] {
            let mut best = (f32::MAX, 0.0);
            for t in &s.tris {
                let (e1, e2) = (sub(t.p[1], t.p[0]), sub(t.p[2], t.p[0]));
                let h = cross(d, e2);
                let a = dot(e1, h);
                if a.abs() < 1e-9 { continue; }
                let v = sub(o, t.p[0]);
                let u = dot(v, h) / a;
                if !(0.0..=1.0).contains(&u) { continue; }
                let q = cross(v, e1);
                let w = dot(d, q) / a;
                if w < 0.0 || u + w > 1.0 { continue; }
                let at = dot(e2, q) / a;
                if at > 1e-4 && at < best.0 { best = (at, dot(cross(e1, e2), d) * out); }
            }
            if best.0 < f32::MAX { hits += 1; if best.1 < 0.0 { facing += 1; } }
        }
        if hits >= 4 && facing >= 4 { rooms += 1; }
    }
    rooms * 3 >= asked
}
/// What its pieces are called, without its own name, numbers and how it was stored.
pub fn pieces(s: &Solid, name: &str) -> Vec<String> {
    let own = crate::util::words(name);
    let mut v: Vec<String> = Vec::new();
    for n in &s.nodes {
        let w: Vec<String> = crate::util::words(n.rsplit([':', '|']).next().unwrap_or(n)).into_iter().filter(|w| !own.contains(w) && !crate::util::is_num(w) && !matches!(w.as_str(), "sm" | "sk" | "lod" | "lod0" | "mesh" | "geo" | "geometry" | "root" | "node" | "group" | "grp" | "polysurface" | "pcube" | "null" | "collision" | "convex" | "collider" | "ucx" | "mdl" | "object" | "default" | "scene" | "transform")).collect();
        let w = w.join(" ");
        if w.len() > 1 && !v.contains(&w) { v.push(w); }
    }
    v.truncate(40);
    v
}
/// How many pieces have no corner in common.
fn parts(s: &Solid) -> usize {
    if s.tris.len() > 200_000 { return 0; }
    let mut id = std::collections::HashMap::<[u32; 3], usize>::new();
    let mut up: Vec<usize> = Vec::new();
    fn root(up: &mut [usize], mut a: usize) -> usize { while up[a] != a { up[a] = up[up[a]]; a = up[a]; } a }
    for t in &s.tris {
        let k = t.p.map(|p| { let n = up.len(); let i = *id.entry(p.map(|x| (x + 0.0).to_bits())).or_insert(n); if i == n { up.push(n); } i });
        for j in 1..3 { let (a, b) = (root(&mut up, k[0]), root(&mut up, k[j])); up[a] = b; }
    }
    (0..up.len()).filter(|i| up[*i] == *i).count()
}
impl Shape {
    pub fn tags(&self) -> Vec<&'static str> {
        let mut t = Vec::new();
        let mut put = |on: bool, w: &'static str| if on { t.push(w) };
        let (h, wide, deep) = (self.size[1], self.size[0].max(self.size[2]), self.size[0].min(self.size[2]));
        put(h > wide * 2.2, "tall");
        put(h < wide * 0.12 && deep > wide * 0.2, "flat");
        put(wide > deep * 3.0 && wide > h * 1.5, "long");
        put(deep < wide * 0.15 && deep < h * 0.15 && h > wide * 0.2, "thin");
        put(h < wide * 1.35 && h > wide * 0.65 && deep > wide * 0.7, "chunky");
        put(self.boxy > 0.8, "boxy");
        put(self.boxy < 0.35 && self.ways > 0.8, "rounded");
        put(self.sides > 0.82, "symmetric");
        put(self.rigged, "rigged");
        put(self.human, "humanoid");
        put(self.morphs > 0, "morphs");
        put(self.inside, "interior");
        put(self.grid >= 1.0 && self.boxy > 0.5, "modular");
        put(self.glass, "glass");
        put(self.glow, "glowing");
        for (c, a) in self.colours.iter().take(3) { put(*a >= 0.18, c); }
        t
    }
    pub fn text(&self) -> String {
        let mut v = vec![format!("{:.0}% flat faces, halves {:.0}% alike, {} loose parts, {} materials", self.boxy * 100.0, self.sides * 100.0, self.parts, self.mats), format!("its zero is at {}", self.origin)];
        if self.grid > 0.0 && self.boxy > 0.5 { v.push(format!("fits a {} m grid", self.grid)); }
        if self.inside { v.push("has an inside".into()); }
        if self.joints > 0 { v.push(format!("{} joints{}", self.joints, if self.human { " of a two-legged body" } else { "" })); }
        if self.morphs > 0 { v.push(format!("{} face or body shapes", self.morphs)); }
        if self.takes > 1 { v.push(format!("{} animations in it", self.takes)); }
        let c: Vec<String> = self.colours.iter().take(5).filter(|c| c.1 > 0.04).map(|c| format!("{} {:.0}%", c.0, c.1 * 100.0)).collect();
        v.push(if c.is_empty() { "colours unknown: its picture was not found".into() } else { c.join(", ") });
        v.join("; ")
    }
}

/// How a picture looks at a model: turned about the upright, then tipped towards the viewer.
fn turn(p: [f32; 3]) -> [f32; 3] {
    let (sy, cy) = 0.65f32.sin_cos();
    let (sx, cx) = 0.42f32.sin_cos();
    let (x, z) = (p[0] * cy + p[2] * sy, p[2] * cy - p[0] * sy);
    [x, p[1] * cx - z * sx, p[1] * sx + z * cx]
}
/// How far up from the bottom of a picture drawn to scale the ground is, in its pixels.
const GROUND: usize = 2;
/// The longest a box of this size (width, height, depth in metres) is across or up in the picture.
pub fn reach(size: [f32; 3]) -> f32 {
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for i in 0..8 {
        let q = turn([0, 1, 2].map(|k| if i >> k & 1 == 1 { size[k] } else { 0.0 }));
        for k in 0..2 { lo[k] = lo[k].min(q[k]); hi[k] = hi[k].max(q[k]); }
    }
    (hi[0] - lo[0]).max(hi[1] - lo[1])
}
/// The pixels a metre takes so that boxes of all these sizes fit a picture `side` across; none if none has a size.
pub fn scale_for(sizes: &[[f32; 3]], side: usize) -> Option<f32> {
    let most = sizes.iter().map(|s| reach(*s)).filter(|r| r.is_finite()).fold(0f32, f32::max);
    (most > 0.0).then(|| (side as f32 - 2.0 * GROUND as f32 - 1.0) / most)
}
/// A picture of it from the front, above and to one side, lit from over the left shoulder. `ppm`: pixels a metre in the picture, the same for every model drawn with it, standing on the ground line;
/// else as large as it fits.
pub fn draw_at(s: &Solid, pics: &[Option<Arc<Pic>>], side: usize, ppm: Option<f32>) -> Pic {
    let n = side * 2;
    let mut out = Pic::new(n, n, [0; 4]);
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    let mut tris: Vec<(&Tri, [[f32; 3]; 3])> = s.tris.iter().map(|t| (t, t.p.map(turn))).collect();
    for (_, p) in &tris { for q in p { for k in 0..3 { lo[k] = lo[k].min(q[k]); hi[k] = hi[k].max(q[k]); } } }
    let most = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    if ppm.is_some() { ground(&mut out); }
    if tris.is_empty() || !most.is_finite() || most <= 0.0 { return out.shrunk(side); }
    let scale = match ppm { Some(k) if k.is_finite() && k > 0.0 => k * 2.0, _ => (n as f32 - 4.0) / most };
    // drawn to scale, its lowest point is on the ground line
    let mid = [(lo[0] + hi[0]) / 2.0, if ppm.is_some() { lo[1] + (n as f32 / 2.0 - (2 * GROUND) as f32) / scale } else { (lo[1] + hi[1]) / 2.0 }];
    let mut depth = vec![f32::MIN; n * n];
    // what is see-through is drawn last, over the rest
    let clear = |t: &Tri| s.mats.get(t.mat).is_some_and(|m| matches!(m.alpha, Alpha::Blend | Alpha::Add));
    tris.sort_by_key(|(t, _)| clear(t));
    for (t, p) in tris {
        let nrm = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let l = len(nrm);
        if l <= 0.0 { continue; }
        // which way round the corners run differs between files, so both faces are lit
        let nz = if nrm[2] < 0.0 { nrm.map(|x| -x / l) } else { nrm.map(|x| x / l) };
        let light = 0.45 + 0.6 * (nz[0] * -0.35 + nz[1] * 0.75 + nz[2] * 0.56).max(0.0);
        let q = p.map(|v| [(v[0] - mid[0]) * scale + n as f32 / 2.0, n as f32 / 2.0 - (v[1] - mid[1]) * scale, v[2]]);
        let e = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]);
        if e.abs() < 1e-6 { continue; }
        let r = |k: usize, f: fn(f32, f32) -> f32| f(f(q[0][k], q[1][k]), q[2][k]);
        let (x0, x1, y0, y1) = (r(0, f32::min).max(0.0) as usize, (r(0, f32::max) as usize).min(n - 1), r(1, f32::min).max(0.0) as usize, (r(1, f32::max) as usize).min(n - 1));
        let (m, pic) = (s.mats.get(t.mat), pics.get(t.mat).and_then(|p| p.as_deref()));
        for y in y0..=y1 { for x in x0..=x1 {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let w = [1, 2].map(|k| { let (a, b) = (if k == 1 { 2 } else { 0 }, if k == 1 { 0 } else { 1 }); ((q[b][0] - q[a][0]) * (py - q[a][1]) - (q[b][1] - q[a][1]) * (px - q[a][0])) / e });
            let w = [1.0 - w[0] - w[1], w[0], w[1]];
            if w.iter().any(|v| *v < -1e-4) { continue; }
            let z = (0..3).map(|k| q[k][2] * w[k]).sum::<f32>();
            let i = y * n + x;
            if z <= depth[i] { continue; }
            let c = point(m, pic, [0, 1].map(|j| (0..3).map(|k| t.uv[k][j] * w[k]).sum()));
            if c[3] < 0.02 { continue; }
            let glow = m.map_or([0.0; 3], |m| if m.emit_tex.is_none() { m.emit } else { [0.0; 3] });
            let a = if clear(t) { c[3].max(0.25) } else { 1.0 };
            let old = out.px[i];
            let mut new = [0u8; 4];
            for k in 0..3 { let v = (c[k] * light + glow[k] * 0.8).min(1.0) * 255.0; new[k] = (v * a + old[k] as f32 * (1.0 - a)) as u8; }
            new[3] = ((a + old[3] as f32 / 255.0 * (1.0 - a)) * 255.0) as u8;
            out.px[i] = new;
            if a >= 1.0 { depth[i] = z; }
        } }
    }
    out.shrunk(side)
}

/// The ground line of a picture drawn to scale.
fn ground(p: &mut Pic) {
    let y = p.h.saturating_sub(2 * GROUND);
    for x in 0..p.w { for t in 0..2 { if let Some(c) = p.px.get_mut((y + t).min(p.h.saturating_sub(1)) * p.w + x) { *c = [150, 150, 150, 255]; } } }
}
/// A person 1.8 m tall, as an outline at the left of a picture drawn to scale, standing on its ground line. `ppm`: the picture's pixels a metre.
pub fn person(p: &mut Pic, ppm: f32) {
    if !(ppm.is_finite() && ppm > 0.0) || p.h < 8 { return; }
    // upright lengths look shorter by the tilt of the view
    let up = 0.42f32.cos() * ppm;
    let foot = (p.h - GROUND) as f32;
    let (x0, k) = (2.0 + 0.3 * ppm, (p.w as f32 / 200.0).max(1.0));
    let mut dot = |x: f32, y: f32| {
        if x < 0.0 || y < 0.0 { return; }
        let (x, y) = (x as usize, y as usize);
        for j in 0..k as usize { for i in 0..k as usize { if let Some(c) = (x + i < p.w && y + j < p.h).then(|| y + j).and_then(|r| p.px.get_mut(r * p.w + x + i)) { *c = [255, 210, 40, 255]; } } }
    };
    let mut line = |a: [f32; 2], b: [f32; 2]| {
        let steps = ((b[0] - a[0]).abs().max((b[1] - a[1]).abs()) / (k * 0.5)).ceil().max(1.0) as usize;
        for i in 0..=steps { let t = i as f32 / steps as f32; dot(a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t); }
    };
    let at = |x: f32, h: f32| [x0 + x * ppm, foot - h * up];
    // legs, body, arms, then the head as a ring
    for (a, b) in [((-0.15, 0.0), (0.0, 0.9)), ((0.15, 0.0), (0.0, 0.9)), ((0.0, 0.9), (0.0, 1.5)), ((-0.25, 0.85), (0.0, 1.45)), ((0.25, 0.85), (0.0, 1.45))] { line(at(a.0, a.1), at(b.0, b.1)); }
    let (r, c) = (0.15f32, 1.65f32);
    for i in 0..24 {
        let (s0, c0) = (i as f32 / 24.0 * std::f32::consts::TAU).sin_cos();
        let (s1, c1) = ((i + 1) as f32 / 24.0 * std::f32::consts::TAU).sin_cos();
        line(at(r * c0, c + r * s0), at(r * c1, c + r * s1));
    }
}

/// A ball of a material.
pub fn ball(m: &Mat, pic: Option<&Pic>, side: usize) -> Pic {
    let mut o = Pic::new(side, side, [0; 4]);
    let unit = |v: [f32; 3]| { let l = len(v); v.map(|x| x / l) };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (sun, half) = (unit([-0.4, 0.7, 0.6]), unit([-0.4, 0.7, 1.6]));
    // a wide picture is stretched less when it goes round once
    let round = if pic.is_some_and(|p| p.w > p.h) { 1.0 } else { 2.0 };
    for y in 0..side { for x in 0..side {
        let r = side as f32 / 2.0;
        let (a, b) = ((x as f32 + 0.5 - r) / r * 1.03, (r - y as f32 - 0.5) / r * 1.03);
        if a * a + b * b > 1.0 { continue; }
        let n = [a, b, (1.0 - a * a - b * b).sqrt()];
        let c = point(Some(m), pic, [(n[0].atan2(n[2]) / std::f32::consts::TAU + 0.5) * round, n[1].acos() / std::f32::consts::PI]);
        let light = if m.unlit { 1.0 } else { 0.35 + 0.7 * dot(n, sun).max(0.0) };
        let shine = if m.unlit { 0.0 } else { dot(n, half).max(0.0).powf(2.0 + 120.0 * (1.0 - m.rough).powi(2)) * (1.0 - m.rough) };
        let glow = if m.emit_tex.is_none() { m.emit } else { [0.0; 3] };
        let mut px = [0u8; 4];
        for k in 0..3 { px[k] = ((c[k] * light * (1.0 - m.metal * 0.4) + shine * (1.0 - m.metal + m.metal * c[k]) * 0.8 + glow[k] * 0.8).clamp(0.0, 1.0) * 255.0) as u8; }
        px[3] = ((if c[3] > 0.02 && m.alpha != Alpha::Solid { c[3].max(shine).max(0.15) } else { c[3] }).clamp(0.0, 1.0) * 255.0) as u8;
        o.px[y * side + x] = px;
    } }
    o
}

#[cfg(test)]
pub mod tests {
    use super::*;
    pub fn block(w: f32, h: f32, d: f32) -> Solid {
        let c = |i: usize| [if i & 1 > 0 { w } else { 0.0 }, if i & 2 > 0 { h } else { 0.0 }, if i & 4 > 0 { d } else { 0.0 }];
        let mut s = Solid::default();
        for q in [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]] {
            for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] { s.tris.push(Tri { p: t.map(c), uv: [[0.1, 0.1], [0.2, 0.1], [0.2, 0.2]], mat: 0 }); }
        }
        s.mats.push(Mat { base: [0.8, 0.1, 0.1, 1.0], ..Default::default() });
        s
    }
    fn ball() -> Solid {
        let mut s = Solid::default();
        let at = |i: usize, j: usize| { let (a, b) = (i as f32 / 16.0 * std::f32::consts::TAU, j as f32 / 8.0 * std::f32::consts::PI); [b.sin() * a.cos(), b.cos(), b.sin() * a.sin()] };
        for i in 0..16 { for j in 0..8 { let q = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]; for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] { s.tris.push(Tri { p: t, uv: [[0.0; 2]; 3], mat: 9 }); } } }
        s
    }
    #[test]
    fn to_scale_a_model_twice_as_tall_is_drawn_twice_as_tall() {
        // the rows a red thing covers, top and bottom
        let rows = |p: &Pic| { let v: Vec<usize> = (0..p.h).filter(|y| (0..p.w).any(|x| { let c = p.px[y * p.w + x]; c[3] > 0 && c[0] > c[1].saturating_add(40) })).collect(); (v[0], *v.last().unwrap()) };
        let (one, two) = (block(0.3, 1.0, 0.3), block(0.6, 2.0, 0.6));
        let k = scale_for(&[[0.6, 2.0, 0.6]], 200).unwrap();
        let (a, b) = (rows(&draw_at(&one, &[], 200, Some(k))), rows(&draw_at(&two, &[], 200, Some(k))));
        let (ha, hb) = ((a.1 - a.0 + 1) as i32, (b.1 - b.0 + 1) as i32);
        assert!((hb - 2 * ha).abs() <= 3, "{ha} {hb}");
        assert!(a.1.abs_diff(b.1) <= 1, "both stand on the ground line: {a:?} {b:?}");
        // each drawn on its own, both fill the picture
        let (c, d) = (rows(&draw_at(&one, &[], 200, None)), rows(&draw_at(&two, &[], 200, None)));
        assert!((c.1 - c.0).abs_diff(d.1 - d.0) <= 3, "{c:?} {d:?}");
        // a person of 1.8 m is as tall as a column of 1.8 m
        let mut p = Pic::new(200, 200, [0; 4]);
        person(&mut p, k);
        let y: Vec<usize> = (0..p.h).filter(|y| (0..p.w).any(|x| p.px[y * p.w + x][3] > 0)).collect();
        let man = (y.last().unwrap() - y[0] + 1) as f32;
        let col = rows(&draw_at(&block(0.1, 1.8, 0.1), &[], 200, Some(k)));
        assert!((man - (col.1 - col.0 + 1) as f32).abs() <= 4.0, "{man} {col:?}");
    }
    #[test]
    fn shapes_have_words() {
        let t = |s: &Solid| shape(s, &[]).unwrap().tags();
        assert_eq!(t(&block(1.03, 4.07, 1.03)), ["tall", "boxy", "symmetric", "red"]);
        assert!(t(&block(4.0, 2.0, 0.2)).contains(&"thin"));
        assert!(t(&block(4.0, 0.2, 3.0)).contains(&"flat"));
        assert!(t(&block(8.0, 1.0, 1.0)).contains(&"long"));
        let b = t(&ball());
        assert!(b.contains(&"rounded") && b.contains(&"symmetric") && !b.contains(&"boxy") && !b.contains(&"grey"), "{b:?}");
        // half of it gone: no longer the same left and right
        let mut half = block(1.0, 1.0, 1.0);
        half.tris.extend(block(0.2, 0.2, 0.2).tris.into_iter().map(|mut t| { for p in &mut t.p { p[0] *= 4.0; p[1] = p[1] * 4.0 + 1.5; } t }));
        assert!(!t(&half).contains(&"symmetric"), "{:?}", shape(&half, &[]));
        assert_eq!(shape(&half, &[]).unwrap().parts, 2);
        assert!(shape(&Solid::default(), &[]).is_none());
    }
    #[test]
    fn a_core_stays_when_a_model_is_moved_turned_or_grown() {
        let mut odd = block(3.0, 1.0, 0.4);
        odd.tris.extend(ball().tris.into_iter().map(|mut t| { for p in &mut t.p { for k in 0..3 { p[k] = p[k] * 0.6 + 1.0; } } t }));
        let was = core(&odd).unwrap();
        let near = |a: &[f64], b: &[f64]| a.iter().zip(b).enumerate().all(|(k, (x, y))| k == 1 || (x - y).abs() < 2e-5 * x.abs().max(1.0));
        let (s, c) = 0.7f32.sin_cos();
        let mut o = odd.clone();
        o.tris.reverse();
        for t in &mut o.tris { t.p.rotate_left(1); t.uv.rotate_left(1); for p in &mut t.p { *p = [p[0] * c - p[1] * s, -p[2], p[0] * s + p[1] * c].map(|x| x * 100.0 + 7.0); } }
        let is = core(&o).unwrap();
        assert!(near(&was, &is), "{was:?} {is:?}");
        assert!((is[1] / was[1] - 100.0).abs() < 0.01);
        // its mirror image differs in its hand alone
        let mut o = odd.clone();
        for t in &mut o.tris { for p in &mut t.p { p[0] = -p[0]; } }
        let is = core(&o).unwrap();
        assert!(was[11].abs() > 0.004 && (was[11] + is[11]).abs() < 1e-5 && near(&was[..11], &is[..11]), "{was:?} {is:?}");
        assert!(core(&block(3.0, 1.0, 0.4)).unwrap()[11].abs() < 1e-5, "two like halves have no hand");
        // a corner moved a little, or a picture's place, is another thing
        let mut o = odd.clone();
        o.tris[20].p[0][1] += 0.05;
        assert!(!near(&was, &core(&o).unwrap()));
        let mut o = odd.clone();
        for t in &mut o.tris { for u in &mut t.uv { u[0] += 0.1; } }
        let is = core(&o).unwrap();
        assert!(near(&was[..8], &is[..8]) && !near(&was, &is));
        // a flat thing's third way is nothing, however it lies
        let flat = |turn: f32| { let mut f = Solid::default(); let (s, c) = turn.sin_cos(); f.tris = block(2.0, 0.0, 1.0).tris.into_iter().map(|mut t| { for p in &mut t.p { *p = [p[0] * c, p[0] * s, p[2]]; } t }).collect(); core(&f).unwrap() };
        assert!(near(&flat(0.0), &flat(0.9)), "{:?} {:?}", flat(0.0), flat(0.9));
        assert!(core(&Solid::default()).is_none());
    }
    #[test]
    fn origins_grids_rooms_and_pieces() {
        let at = |s: &Solid, d: [f32; 3]| { let mut s = s.clone(); for t in &mut s.tris { for p in &mut t.p { for k in 0..3 { p[k] += d[k]; } } } shape(&s, &[]).unwrap().origin };
        let b = block(5.0, 3.0, 2.5);
        assert_eq!([at(&b, [0.0; 3]), at(&b, [-2.5, 0.0, -1.25]), at(&b, [-2.5, -1.5, -1.25]), at(&b, [-2.5, 0.0, 0.0]), at(&b, [90.0, 0.0, 0.0])], ["a corner of its base", "middle of its base", "its middle", "middle of one side of its base", "far off"]);
        assert_eq!((shape(&block(5.0, 2.5, 0.2), &[]).unwrap().grid, shape(&block(5.1, 2.5, 0.2), &[]).unwrap().grid), (2.5, 0.0));
        // a closed block has no room; with a second skin facing inwards it has
        let turned = |mut s: Solid, by: bool| { let c = [2.5, 1.5, 1.25]; for t in &mut s.tris { let n = face(t); let out = (0..3).map(|k| n[k] * (t.p[0][k] + t.p[1][k] + t.p[2][k] - 3.0 * c[k])).sum::<f32>() > 0.0; if out != by { t.p.swap(1, 2); } } s };
        let solid = turned(b.clone(), true);
        assert!(!shape(&solid, &[]).unwrap().inside);
        let mut room = turned(block(4.8, 2.8, 2.3), false);
        for t in &mut room.tris { for p in &mut t.p { *p = [p[0] + 0.1, p[1] + 0.1, p[2] + 0.1]; } }
        room.tris.extend(solid.tris);
        assert!(shape(&room, &[]).unwrap().inside);
        let s = Solid { nodes: ["SM_Veh_Tank_01", "SM_Veh_Tank_01_Turret", "SM_Veh_Tank_01_Wheel_L", "SM_Veh_Tank_01_Wheel_L_02", "Muzzle"].map(String::from).to_vec(), ..Default::default() };
        assert_eq!(pieces(&s, "SM_Veh_Tank_01"), ["turret", "wheel l", "muzzle"]);
    }
    #[test]
    fn like_shapes_are_near() {
        let p = |s: &Solid| shape(s, &[]).unwrap().print;
        let (a, b, c) = (p(&block(1.0, 4.0, 1.0)), p(&block(10.0, 41.0, 10.0)), p(&block(6.0, 1.0, 6.0)));
        let d = |x: &[u8], y: &[u8]| super::super::apart(x, y).unwrap();
        assert!(d(&a, &b) < 0.02 && d(&a, &c) > d(&a, &b) * 5.0, "{} {}", d(&a, &b), d(&a, &c));
        assert!(d(&p(&ball()), &p(&block(2.0, 2.0, 2.0))) > 0.1);
    }
    /// A big block with a small one beside it, each with its own material, the small one `side` wide.
    fn two(big: Mat, small: Mat, side: f32) -> Solid {
        let mut s = block(1.0, 1.0, 1.0);
        s.tris.extend(block(side, side, side).tris.into_iter().map(|mut t| { for p in &mut t.p { p[0] += 3.0; } t.mat = 1; t }));
        s.mats = vec![big, small];
        s
    }
    #[test]
    fn colours_need_enough_seen_and_told() {
        let red = |a: f32| Mat { base: [0.8, 0.1, 0.1, a], ..Default::default() };
        let c = |s: &Solid| shape(s, &[]).unwrap().colours.iter().map(|c| c.0).collect::<Vec<_>>();
        // cut out of a picture, as leaves are: about one point in a hundred left to see is too few, four is enough
        assert!(c(&two(red(0.05), red(1.0), 0.1)).is_empty());
        assert_eq!(c(&two(red(0.05), red(1.0), 0.2)), ["red"]);
        // most of it with no colour of its own: what little has one does not speak for it
        let blank = Mat { base: [1.0; 4], ..Default::default() };
        assert!(c(&two(blank.clone(), red(1.0), 0.5)).is_empty());
        assert_eq!(c(&two(blank, red(1.0), 1.0)), ["red"]);
        // white that was chosen is a colour, even as one plain paint all over
        let mut b = block(1.0, 1.0, 1.0);
        b.mats[0] = Mat { base: [1.0; 4], sure: true, ..Default::default() };
        assert_eq!(c(&b), ["white"]);
    }
    #[test]
    fn it_is_drawn_in_its_colours() {
        let mut s = block(1.0, 1.0, 1.0);
        s.mats[0] = Mat { base_tex: Some("a".into()), ..Default::default() };
        let mut p = Pic::new(10, 10, [200, 0, 0, 255]);
        p.px[11] = [0, 0, 220, 255]; // where every corner of the block lies
        for k in 0..10 { p.px[20 + k] = [0, 0, 220, 255]; p.px[10 + k] = [0, 0, 220, 255]; }
        let pics = [Some(Arc::new(p))];
        assert_eq!(shape(&s, &pics).unwrap().colours[0].0, "blue");
        let d = draw_at(&s, &pics, 40, None);
        let c = d.px[20 * 40 + 20];
        assert!(d.w == 40 && c[2] > 90 && c[0] < 20 && c[3] == 255 && d.px[0][3] == 0, "{c:?}");
    }
}
