//! Collider fitting: the cheapest few simple shapes that stay within a wanted distance of a model.
//! Split (bones, parts, loose pieces, then cuts) -> cheapest shape for each -> merge -> measure.
//! Distances come from a grid made once per model, so the cost hardly depends on its triangle count.
use std::collections::{HashMap, HashSet};

pub type P = [f64; 3];
pub type Tri = [P; 3];
fn sub(a: P, b: P) -> P { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn add(a: P, b: P) -> P { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn mulf(a: P, k: f64) -> P { [a[0] * k, a[1] * k, a[2] * k] }
fn dot(a: P, b: P) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: P, b: P) -> P { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn len(a: P) -> f64 { dot(a, a).sqrt() }
fn unit(a: P) -> P { let l = len(a); if l > 1e-12 { mulf(a, 1.0 / l) } else { [0.0, 1.0, 0.0] } }
fn bounds<'a>(it: impl Iterator<Item = &'a P>) -> (P, P) {
    let (mut l, mut h) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in it { for i in 0..3 { l[i] = l[i].min(p[i]); h[i] = h[i].max(p[i]); } }
    (l, h)
}
fn area(t: &Tri) -> f64 { len(cross(sub(t[1], t[0]), sub(t[2], t[0]))) / 2.0 }
/// Evenly scattered points on a triangle list, about `n` of them, and the area each stands for.
fn scatter(t: &[Tri], n: usize) -> Vec<P> {
    let total: f64 = t.iter().map(area).sum();
    if total <= 0.0 { return Vec::new(); }
    let (mut out, mut carry, mut k) = (Vec::new(), 0.5, 0u32);
    for q in t {
        carry += area(q) / total * n as f64;
        while carry >= 1.0 {
            carry -= 1.0;
            k += 1;
            let (mut u, mut v) = ((k as f64 * 0.7548776662466927).fract(), (k as f64 * 0.5698402909980532).fract());
            if u + v > 1.0 { u = 1.0 - u; v = 1.0 - v; }
            out.push(add(q[0], add(mulf(sub(q[1], q[0]), u), mulf(sub(q[2], q[0]), v))));
        }
    }
    out
}

// ---------------------------------------------------------------- shapes

#[derive(Clone, Debug)]
pub struct Hull { pub v: Vec<P>, pub f: Vec<[usize; 3]>, pub n: Vec<(P, f64)> }
#[derive(Clone, Debug)]
pub enum Shape {
    Sphere { c: P, r: f64 },
    Capsule { a: P, b: P, r: f64 },
    Cylinder { c: P, axis: P, half: f64, r: f64 },
    Box { c: P, ax: [P; 3], h: P },
    Hull(Hull),
}
impl Shape {
    pub fn name(&self) -> &'static str {
        match self { Shape::Sphere { .. } => "sphere", Shape::Capsule { .. } => "capsule", Shape::Cylinder { .. } => "cylinder", Shape::Box { .. } => "box", Shape::Hull(_) => "hull" }
    }
    /// What the shape costs a physics engine, a sphere being 1 (timed in Jolt: ray casts against 4000 of each).
    pub fn cost(&self) -> f64 {
        match self { Shape::Sphere { .. } => 1.0, Shape::Capsule { .. } => 1.05, Shape::Box { .. } => 1.1, Shape::Cylinder { .. } => 1.2, Shape::Hull(h) => 1.3 + 0.04 * h.v.len() as f64 }
    }
    /// Signed distance, below zero inside. For a hull it is a lower bound outside.
    pub fn sdf(&self, p: P) -> f64 {
        match self {
            Shape::Sphere { c, r } => len(sub(p, *c)) - r,
            Shape::Capsule { a, b, r } => {
                let d = sub(*b, *a);
                let t = (dot(sub(p, *a), d) / dot(d, d).max(1e-12)).clamp(0.0, 1.0);
                len(sub(p, add(*a, mulf(d, t)))) - r
            }
            Shape::Cylinder { c, axis, half, r } => {
                let q = sub(p, *c);
                let y = dot(q, *axis);
                let x = len(sub(q, mulf(*axis, y))) - r;
                let y = y.abs() - half;
                if x <= 0.0 && y <= 0.0 { x.max(y) } else { (x.max(0.0).powi(2) + y.max(0.0).powi(2)).sqrt() }
            }
            Shape::Box { c, ax, h } => {
                let q = sub(p, *c);
                let d = [0, 1, 2].map(|i| dot(q, ax[i]).abs() - h[i]);
                let m = d[0].max(d[1]).max(d[2]);
                if m <= 0.0 { m } else { len(d.map(|x| x.max(0.0))) }
            }
            Shape::Hull(h) => h.n.iter().map(|(n, d)| dot(*n, p) - d).fold(f64::NEG_INFINITY, f64::max),
        }
    }
    pub fn volume(&self) -> f64 {
        use std::f64::consts::PI;
        match self {
            Shape::Sphere { r, .. } => 4.0 / 3.0 * PI * r.powi(3),
            Shape::Capsule { a, b, r } => PI * r * r * len(sub(*b, *a)) + 4.0 / 3.0 * PI * r.powi(3),
            Shape::Cylinder { half, r, .. } => PI * r * r * half * 2.0,
            Shape::Box { h, .. } => 8.0 * h[0] * h[1] * h[2],
            Shape::Hull(h) => h.f.iter().map(|f| dot(h.v[f[0]], cross(h.v[f[1]], h.v[f[2]])) / 6.0).sum::<f64>().abs(),
        }
    }
    /// The surface as triangles, for sampling and drawing.
    pub fn tris(&self) -> Vec<Tri> {
        let ring = |c: P, u: P, v: P, r: f64, i: usize, n: usize| { let a = i as f64 / n as f64 * std::f64::consts::TAU; add(c, add(mulf(u, a.cos() * r), mulf(v, a.sin() * r))) };
        let side = |w: P| { let u = unit(cross(w, if w[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] })); (u, cross(w, u)) };
        let n = 16;
        match self {
            Shape::Box { c, ax, h } => {
                let k = |x: f64, y: f64, z: f64| add(*c, add(mulf(ax[0], x * h[0]), add(mulf(ax[1], y * h[1]), mulf(ax[2], z * h[2]))));
                let mut o = Vec::new();
                for s in [-1.0, 1.0] {
                    for q in [[k(s, -1.0, -1.0), k(s, 1.0, -1.0), k(s, 1.0, 1.0), k(s, -1.0, 1.0)], [k(-1.0, s, -1.0), k(1.0, s, -1.0), k(1.0, s, 1.0), k(-1.0, s, 1.0)], [k(-1.0, -1.0, s), k(1.0, -1.0, s), k(1.0, 1.0, s), k(-1.0, 1.0, s)]] {
                        o.push([q[0], q[1], q[2]]);
                        o.push([q[0], q[2], q[3]]);
                    }
                }
                o
            }
            Shape::Cylinder { c, axis, half, r } => {
                let (u, v) = side(*axis);
                let (a, b) = (sub(*c, mulf(*axis, *half)), add(*c, mulf(*axis, *half)));
                let mut o = Vec::new();
                for i in 0..n {
                    let (p, q, s, t) = (ring(a, u, v, *r, i, n), ring(a, u, v, *r, i + 1, n), ring(b, u, v, *r, i, n), ring(b, u, v, *r, i + 1, n));
                    o.extend([[p, q, s], [q, t, s], [a, p, q], [b, s, t]]);
                }
                o
            }
            Shape::Sphere { c, r } => Shape::Capsule { a: *c, b: *c, r: *r }.tris(),
            Shape::Capsule { a, b, r } => {
                let w = unit(sub(*b, *a));
                let (u, v) = side(w);
                let m = 10;
                let at = |j: usize, i: usize| {
                    let t = (j as f64 / m as f64 - 0.5) * std::f64::consts::PI;
                    let c = if j * 2 <= m { *a } else { *b };
                    ring(add(c, mulf(w, t.sin() * r)), u, v, t.cos() * r, i, n)
                };
                let mut o = Vec::new();
                for j in 0..m { for i in 0..n { o.extend([[at(j, i), at(j, i + 1), at(j + 1, i)], [at(j, i + 1), at(j + 1, i + 1), at(j + 1, i)]]); } }
                // the straight part, between the two middle rings
                for i in 0..n { let (p, q) = (ring(*a, u, v, *r, i, n), ring(*a, u, v, *r, i + 1, n)); let (s, t) = (ring(*b, u, v, *r, i, n), ring(*b, u, v, *r, i + 1, n)); o.extend([[p, q, s], [q, t, s]]); }
                o.retain(|t| area(t) > 0.0);
                o
            }
            Shape::Hull(h) => h.f.iter().map(|f| f.map(|i| h.v[i])).collect(),
        }
    }
}

/// Convex hull that takes the farthest point each time, so stopping at `max` points leaves the best rough one.
pub fn hull(q: &[P], max: usize, eps: f64) -> Option<Hull> {
    if q.len() < 4 { return None; }
    // points moved by a hair, so no four lie in one plane; the answer uses them where they were
    let real = q;
    let (lo, hi) = bounds(q.iter());
    let hair = len(sub(hi, lo)) * 1e-6;
    let mut k = 0u64;
    let mut jog = || { k = k.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((k >> 33) as f64 / (1u64 << 31) as f64 - 0.5) * hair };
    let moved: Vec<P> = q.iter().map(|p| p.map(|x| x + jog())).collect();
    let q = &moved[..];
    let mut src: Vec<usize> = Vec::new();
    let far = |f: &dyn Fn(P) -> f64| q.iter().copied().max_by(|a, b| f(*a).total_cmp(&f(*b))).unwrap();
    let big = len(sub(hi, lo));
    let a = far(&|p| -p[0] - 0.3 * p[1]);
    let b = far(&|p| len(sub(p, a)));
    let ab = unit(sub(b, a));
    let c = far(&|p| { let d = sub(p, a); len(sub(d, mulf(ab, dot(d, ab)))) });
    let n = unit(cross(sub(b, a), sub(c, a)));
    let d = far(&|p| dot(sub(p, a), n).abs());
    let h = dot(sub(d, a), n);
    if h.abs() < big * 1e-4 || len(cross(ab, sub(c, a))) < big * 1e-5 { return None; }
    let mut v = vec![a, b, c, d];
    for x in &v { src.push(q.iter().position(|p| p == x).unwrap()); }
    let mid = mulf(add(add(a, b), add(c, d)), 0.25);
    let plane = |v: &[P], f: [usize; 3]| {
        let n = cross(sub(v[f[1]], v[f[0]]), sub(v[f[2]], v[f[0]]));
        if len(n) < 1e-24 { return ([0.0; 3], f64::INFINITY); }
        let n = unit(n);
        (n, dot(n, v[f[0]]))
    };
    let orient = |v: &[P], f: [usize; 3]| { let (n, d) = plane(v, f); if dot(n, mid) > d { [f[0], f[2], f[1]] } else { f } };
    let mut f: Vec<[usize; 3]> = [[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]].iter().map(|x| orient(&v, *x)).collect();
    let mut pl: Vec<(P, f64)> = f.iter().map(|x| plane(&v, *x)).collect();
    let tiny = big * 1e-9;
    let mut best: Vec<(f64, usize)> = q.iter().map(|p| far_face(&pl, *p)).collect();
    while v.len() < max {
        let Some(k) = (0..q.len()).max_by(|a, b| best[*a].0.total_cmp(&best[*b].0)) else { break };
        if best[k].0 <= eps.max(big * 3e-6) { break; }
        let p = q[k];
        let seen: Vec<bool> = pl.iter().map(|(n, d)| dot(*n, p) - d > tiny).collect();
        let mut edge: HashMap<(usize, usize), i32> = HashMap::new();
        for (i, x) in f.iter().enumerate() {
            if !seen[i] { continue; }
            for e in [(x[0], x[1]), (x[1], x[2]), (x[2], x[0])] { *edge.entry(e).or_default() += 1; }
        }
        let mut rim: Vec<_> = edge.keys().copied().filter(|e| !edge.contains_key(&(e.1, e.0))).collect();
        if rim.len() < 3 { break; }
        rim.sort();
        v.push(p);
        src.push(k);
        let (of, op) = (std::mem::take(&mut f), std::mem::take(&mut pl));
        let mut to = vec![usize::MAX; of.len()];
        for (i, (x, y)) in of.into_iter().zip(op).enumerate() { if !seen[i] { to[i] = f.len(); f.push(x); pl.push(y); } }
        let kept = f.len();
        for e in rim { let x = [e.0, e.1, v.len() - 1]; f.push(x); pl.push(plane(&v, x)); }
        // only the new faces need looking at, unless a point's own face went
        for (b, p) in best.iter_mut().zip(q) {
            if b.0 <= 0.0 { continue; }
            if to[b.1] == usize::MAX { *b = far_face(&pl, *p); continue; }
            b.1 = to[b.1];
            let n = far_face(&pl[kept..], *p);
            if n.0 > b.0 { *b = (n.0, n.1 + kept); }
        }
    }
    // drop points no face uses any more
    let mut map = vec![usize::MAX; v.len()];
    let mut nv = Vec::new();
    for x in f.iter_mut() { for i in x.iter_mut() { if map[*i] == usize::MAX { map[*i] = nv.len(); nv.push(real[src[*i]]); } *i = map[*i]; } }
    Some(Hull { v: nv, f, n: pl })
}
fn far_face(pl: &[(P, f64)], p: P) -> (f64, usize) {
    let mut b = (f64::NEG_INFINITY, 0);
    for (i, (n, d)) in pl.iter().enumerate() { let x = dot(*n, p) - d; if x > b.0 { b = (x, i); } }
    b
}

/// Main directions of a triangle list, longest first (Jacobi on the area-weighted spread).
fn pca(q: &[P]) -> [P; 3] {
    let n = q.len().max(1) as f64;
    let m = mulf(q.iter().fold([0.0; 3], |a, b| add(a, *b)), 1.0 / n);
    let mut a = [[0.0f64; 3]; 3];
    for p in q { let d = sub(*p, m); for i in 0..3 { for j in 0..3 { a[i][j] += d[i] * d[j]; } } }
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..24 {
        let (mut i, mut j) = (0, 1);
        for (x, y) in [(0, 2), (1, 2)] { if a[x][y].abs() > a[i][j].abs() { i = x; j = y; } }
        if a[i][j].abs() < 1e-12 { break; }
        let t = 0.5 * (2.0 * a[i][j]).atan2(a[i][i] - a[j][j]);
        let (s, c) = t.sin_cos();
        for k in 0..3 { let (x, y) = (a[k][i], a[k][j]); a[k][i] = c * x + s * y; a[k][j] = -s * x + c * y; }
        for k in 0..3 { let (x, y) = (a[i][k], a[j][k]); a[i][k] = c * x + s * y; a[j][k] = -s * x + c * y; }
        for k in 0..3 { let (x, y) = (v[k][i], v[k][j]); v[k][i] = c * x + s * y; v[k][j] = -s * x + c * y; }
    }
    let mut o = [0, 1, 2];
    o.sort_by(|x, y| a[*y][*y].total_cmp(&a[*x][*x]));
    let e = o.map(|k| unit([v[0][k], v[1][k], v[2][k]]));
    [e[0], e[1], cross(e[0], e[1])]
}
const WORLD: [P; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
fn box_in(q: &[P], ax: [P; 3], thin: f64) -> Shape {
    let (mut l, mut h) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in q { for i in 0..3 { let d = dot(*p, ax[i]); l[i] = l[i].min(d); h[i] = h[i].max(d); } }
    let c = (0..3).fold([0.0; 3], |c, i| add(c, mulf(ax[i], (l[i] + h[i]) / 2.0)));
    Shape::Box { c, ax, h: [0, 1, 2].map(|i| ((h[i] - l[i]) / 2.0).max(thin)) }
}
/// The smallest rectangle around the points seen along `up`.
fn turned(q: &[P], up: P) -> [P; 3] {
    let u = unit(cross(up, if up[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] }));
    let v = cross(up, u);
    let f: Vec<(f64, f64)> = q.iter().map(|p| (dot(*p, u), dot(*p, v))).collect();
    let at = |a: f64| {
        let (s, c) = a.sin_cos();
        let (mut l, mut h) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for (x, y) in &f { for (i, d) in [x * c + y * s, y * c - x * s].into_iter().enumerate() { l[i] = l[i].min(d); h[i] = h[i].max(d); } }
        (h[0] - l[0]) * (h[1] - l[1])
    };
    let (mut b, mut w) = (0.0, std::f64::consts::FRAC_PI_2 / 12.0);
    for i in 0..12 { if at(i as f64 * w) < at(b) * (1.0 - 1e-9) { b = i as f64 * w; } }
    for _ in 0..8 { w /= 2.0; for t in [b - w, b + w] { if at(t) < at(b) { b = t; } } }
    let (s, c) = b.sin_cos();
    let x = add(mulf(u, c), mulf(v, s));
    [x, up, cross(x, up)]
}
/// Centre of the smallest ball around the points, near enough (Badoiu and Clarkson).
fn ball(q: &[P]) -> P {
    let mut c = { let (l, h) = bounds(q.iter()); mulf(add(l, h), 0.5) };
    for i in 1..40 {
        let (mut far, mut f) = (-1.0, c);
        for p in q { let d = sub(*p, c); let d = dot(d, d); if d > far { far = d; f = *p; } }
        c = add(c, mulf(sub(f, c), 1.0 / (i as f64 + 1.0)));
    }
    c
}
/// Every simple shape that holds the points, each the smallest of its kind that was found.
fn simple(q: &[P], thin: f64) -> Vec<Shape> {
    let e = pca(q);
    let mut boxes: Vec<[P; 3]> = vec![WORLD, e];
    for u in [WORLD[1], WORLD[0], WORLD[2], e[0], e[2]] { boxes.push(turned(q, u)); }
    let best = |v: Vec<Shape>| v.into_iter().min_by(|a, b| a.volume().total_cmp(&b.volume()));
    // a tilted box must be clearly smaller than a straight one: straight ones are easier to read and reuse
    let straight = box_in(q, WORLD, thin);
    let tilted = best(boxes.iter().map(|a| box_in(q, *a, thin)).collect()).unwrap();
    let mut out = vec![if tilted.volume() < straight.volume() * 0.93 { tilted } else { straight }];
    let c = ball(q);
    out.push(Shape::Sphere { c, r: q.iter().map(|p| len(sub(*p, c))).fold(0.0, f64::max) });
    let (mut cy, mut ca) = (Vec::new(), Vec::new());
    for w in [WORLD[0], WORLD[1], WORLD[2], e[0], e[1], e[2]] {
        let flat: Vec<P> = q.iter().map(|p| sub(*p, mulf(w, dot(*p, w)))).collect();
        let c = ball(&flat);
        let r = flat.iter().map(|p| len(sub(*p, c))).fold(0.0, f64::max).max(thin);
        let (mut l, mut h) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in q { let d = dot(*p, w); l = l.min(d); h = h.max(d); }
        cy.push(Shape::Cylinder { c: add(c, mulf(w, (l + h) / 2.0)), axis: w, half: ((h - l) / 2.0).max(thin), r });
        let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in q {
            let d = dot(*p, w);
            let x = len(sub(sub(*p, mulf(w, d)), c));
            let y = (r * r - x * x).max(0.0).sqrt();
            a = a.min(d + y);
            b = b.max(d - y);
        }
        if a > b { a = (a + b) / 2.0; b = a; }
        ca.push(Shape::Capsule { a: add(c, mulf(w, a)), b: add(c, mulf(w, b)), r });
    }
    out.extend(best(cy));
    out.extend(best(ca));
    out
}

// ---------------------------------------------------------------- the distance grid

/// How far any point is from the model's surface, and whether it is inside it.
pub struct Field { o: P, pub cell: f64, d: [usize; 3], dist: Vec<f32>, solid: Vec<bool> }
impl Field {
    pub fn new(t: &[Tri], res: usize) -> Field {
        let (lo, hi) = bounds(t.iter().flatten());
        let s = sub(hi, lo);
        let big = s[0].max(s[1]).max(s[2]).max(1e-9);
        let cell = big / res as f64;
        let pad = res / 8 + 3;
        let o = sub(lo, [cell * pad as f64; 3]);
        let d = s.map(|x| (x / cell).ceil() as usize + pad * 2 + 1);
        let (nx, nxy, n) = (d[0], d[0] * d[1], d[0] * d[1] * d[2]);
        let mut dist = vec![1e12f32; n];
        for q in t {
            let l = len(sub(q[1], q[0])).max(len(sub(q[2], q[0]))).max(len(sub(q[2], q[1])));
            let k = ((l / cell * 1.6).ceil() as usize).clamp(1, res * 3);
            for i in 0..=k { for j in 0..=k - i {
                let (u, v) = (i as f64 / k as f64, j as f64 / k as f64);
                let p = add(q[0], add(mulf(sub(q[1], q[0]), u), mulf(sub(q[2], q[0]), v)));
                let g = [0, 1, 2].map(|a| (((p[a] - o[a]) / cell) as usize).min(d[a] - 1));
                dist[g[2] * nxy + g[1] * nx + g[0]] = 0.0;
            } }
        }
        // air reached from outside, through any opening wider than a cell
        let mut open = vec![false; n];
        let mut st = vec![0usize];
        open[0] = true;
        while let Some(i) = st.pop() {
            let g = [i % nx, i / nx % d[1], i / nxy];
            for (a, w) in [1, nx, nxy].into_iter().enumerate() {
                for (ok, j) in [(g[a] > 0, i.wrapping_sub(w)), (g[a] + 1 < d[a], i + w)] {
                    if ok && !open[j] && dist[j] > 0.0 { open[j] = true; st.push(j); }
                }
            }
        }
        // inside by counting crossings along each axis; two of three must agree, so a hole in the mesh spoils little
        let mut votes = vec![0u8; n];
        for a in 0..3 {
            let (b, c) = ((a + 1) % 3, (a + 2) % 3);
            let st = [1, nx, nxy];
            let mut hits: HashMap<usize, Vec<(f64, i32)>> = HashMap::new();
            for q in t {
                let (l, h) = bounds(q.iter());
                let g = |x: f64, k: usize, up: bool| { let y = (x - o[k]) / cell - 0.5; if up { y.floor() as isize } else { y.ceil() as isize } };
                let e = |x: &P, y: &P, p: f64, r: f64| (y[b] - x[b]) * (r - x[c]) - (y[c] - x[c]) * (p - x[b]);
                for ci in g(l[c], c, false).max(0)..=g(h[c], c, true).min(d[c] as isize - 1) {
                    for bi in g(l[b], b, false).max(0)..=g(h[b], b, true).min(d[b] as isize - 1) {
                        // a hair off centre, so a ray never runs exactly along an edge
                        let (p, r) = (o[b] + (bi as f64 + 0.500013) * cell, o[c] + (ci as f64 + 0.500037) * cell);
                        let w = [e(&q[1], &q[2], p, r), e(&q[2], &q[0], p, r), e(&q[0], &q[1], p, r)];
                        let s = w[0] + w[1] + w[2];
                        if s == 0.0 || !(w.iter().all(|x| *x >= 0.0) || w.iter().all(|x| *x <= 0.0)) { continue; }
                        let x = (w[0] * q[0][a] + w[1] * q[1][a] + w[2] * q[2][a]) / s;
                        hits.entry(bi as usize * st[b] + ci as usize * st[c]).or_default().push((x, if s > 0.0 { 1 } else { -1 }));
                    }
                }
            }
            for (row, mut h) in hits {
                h.sort_by(|x, y| x.0.total_cmp(&y.0));
                let (mut w, mut k) = (0, 0);
                for i in 0..d[a] {
                    let x = o[a] + (i as f64 + 0.5) * cell;
                    while k < h.len() && h[k].0 <= x { w += h[k].1; k += 1; }
                    if w != 0 && k < h.len() { votes[row + i * st[a]] += 1; }
                }
            }
        }
        let solid: Vec<bool> = (0..n).map(|i| dist[i] == 0.0 || !open[i] || votes[i] >= 2).collect();
        // exact distance between cells, one axis at a time (Felzenszwalb and Huttenlocher)
        let m = d[0].max(d[1]).max(d[2]);
        let (mut f, mut v, mut z) = (vec![0f32; m], vec![0usize; m], vec![0f32; m + 1]);
        for (a, w) in [1, nx, nxy].into_iter().enumerate() {
            for s in 0..n {
                if (s / w) % d[a] != 0 { continue; }
                let k = d[a];
                for i in 0..k { f[i] = dist[s + i * w]; }
                let mut j = 0;
                v[0] = 0;
                z[0] = f32::NEG_INFINITY;
                z[1] = f32::INFINITY;
                for i in 1..k {
                    let cross = |v: usize| ((f[i] + (i * i) as f32) - (f[v] + (v * v) as f32)) / (2.0 * (i - v) as f32);
                    let mut x = cross(v[j]);
                    while j > 0 && x <= z[j] { j -= 1; x = cross(v[j]); }
                    if x <= z[j] { v[j] = i; } else { j += 1; v[j] = i; z[j] = x; }
                    z[j + 1] = f32::INFINITY;
                }
                j = 0;
                for i in 0..k {
                    while z[j + 1] < i as f32 { j += 1; }
                    let q = i as f32 - v[j] as f32;
                    dist[s + i * w] = q * q + f[v[j]];
                }
            }
        }
        for x in dist.iter_mut() { *x = (x.sqrt() - 0.5).max(0.0) * cell as f32; }
        Field { o, cell, d, dist, solid }
    }
    /// How far in the open air this point is from the model: nothing when inside it.
    pub fn gap(&self, p: P) -> f64 {
        let (mut out, mut i, mut w) = (0.0f64, 0, 1);
        for a in 0..3 {
            let x = (p[a] - self.o[a]) / self.cell;
            let y = x.clamp(0.0, self.d[a] as f64 - 1.0);
            out += ((x - y) * self.cell).powi(2);
            i += y as usize * w;
            w *= self.d[a];
        }
        if self.solid[i] { out.sqrt() } else { self.dist[i] as f64 + out.sqrt() }
    }
}

// ---------------------------------------------------------------- pieces

#[derive(Clone)]
struct Piece { t: Vec<Tri>, q: Vec<P>, lo: P, hi: P, best: Option<(Shape, f64)> }
impl Piece {
    fn new(t: Vec<Tri>, cell: f64) -> Piece {
        let q = thin_out(&mut || t.iter().flatten(), cell);
        let (lo, hi) = bounds(q.iter());
        Piece { t, q, lo, hi, best: None }
    }
    /// Both together, as far as fitting goes: the triangles are not needed any more.
    fn join(&self, o: &Piece, cell: f64) -> Piece {
        let q = thin_out(&mut || self.q.iter().chain(&o.q), cell);
        let (lo, hi) = bounds(q.iter());
        Piece { t: Vec::new(), q, lo, hi, best: None }
    }
    fn near(&self, o: &Piece) -> f64 { len([0, 1, 2].map(|i| (self.lo[i] - o.hi[i]).max(o.lo[i] - self.hi[i]).max(0.0))) }
}
/// One point a cell is enough to fit to and keeps a dense mesh as cheap as a simple one. The outermost points always stay.
fn thin_out<'a, I: Iterator<Item = &'a P>>(all: &mut dyn FnMut() -> I, cell: f64) -> Vec<P> {
    let n = all().count();
    let mut k = if n > 6000 { cell * 0.3 } else { cell * 0.01 };
    let first = k;
    let mut q: Vec<P> = Vec::new();
    for _ in 0..10 {
        let mut seen = HashSet::new();
        q.clear();
        for p in all() { if seen.insert(p.map(|x| (x / k).round() as i64)) { q.push(*p); } if q.len() > 300 { break; } }
        if q.len() <= 300 { break; }
        k *= 2.0;
    }
    if k > first || n > 6000 {
        let mut top = [(f64::NEG_INFINITY, [0.0; 3]); 74];
        let dir = dirs();
        for p in all() { for (t, n) in top.iter_mut().zip(&dir) { let d = dot(*p, *n); if d > t.0 { *t = (d, *p); } } }
        q.extend(top.iter().filter(|t| t.0.is_finite()).map(|t| t.1));
    }
    q
}
/// Directions all round: the axes, the cube's corners and edges are among them.
fn dirs() -> Vec<P> {
    let mut o = Vec::new();
    for x in -1..=1 { for y in -1..=1 { for z in -1..=1 { if (x, y, z) != (0, 0, 0) { o.push(unit([x as f64, y as f64, z as f64])); } } } }
    for i in 0..48 {
        let y = 1.0 - 2.0 * (i as f64 + 0.5) / 48.0;
        let (r, a) = ((1.0 - y * y).sqrt(), i as f64 * 2.399963);
        o.push([a.cos() * r, y, a.sin() * r]);
    }
    o
}
/// Triangles that share points belong together.
fn loose(t: &[Tri], eps: f64) -> Vec<Vec<Tri>> {
    let mut id: HashMap<[i64; 3], usize> = HashMap::new();
    let mut up: Vec<usize> = Vec::new();
    fn root(up: &mut [usize], mut i: usize) -> usize { while up[i] != i { up[i] = up[up[i]]; i = up[i]; } i }
    let mut first = Vec::with_capacity(t.len());
    for q in t {
        let k = q.map(|p| { let n = up.len(); let i = *id.entry(p.map(|x| (x / eps).round() as i64)).or_insert(n); if i == n { up.push(n); } i });
        for x in &k[1..] { let (a, b) = (root(&mut up, k[0]), root(&mut up, *x)); up[a] = b; }
        first.push(k[0]);
    }
    let mut by: HashMap<usize, usize> = HashMap::new();
    let mut out: Vec<Vec<Tri>> = Vec::new();
    for (q, k) in t.iter().zip(first) {
        let r = root(&mut up, k);
        let i = *by.entry(r).or_insert_with(|| { out.push(Vec::new()); out.len() - 1 });
        out[i].push(*q);
    }
    out
}
/// Where the triangles facing along `n` lie, the largest flat first.
fn flats(t: &[Tri], n: P, eps: f64) -> Vec<f64> {
    let mut by: HashMap<i64, (f64, f64)> = HashMap::new();
    for q in t {
        let c = cross(sub(q[1], q[0]), sub(q[2], q[0]));
        let a = len(c);
        if a <= 0.0 || dot(c, n).abs() < a * 0.98 { continue; }
        let d = dot(add(q[0], add(q[1], q[2])), n) / 3.0;
        let e = by.entry((d / eps).round() as i64).or_default();
        e.0 += a;
        e.1 += a * d;
    }
    let mut v: Vec<(f64, f64)> = by.into_values().map(|x| (x.0, x.1 / x.0)).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.total_cmp(&b.1)));
    v.into_iter().take(6).map(|x| x.1).collect()
}
fn cut(t: &[Tri], n: P, d: f64) -> (Vec<Tri>, Vec<Tri>) {
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for q in t {
        let s = q.map(|p| dot(p, n) - d);
        let e = 1e-9 * (1.0 + d.abs());
        if s.iter().all(|x| *x <= e) { a.push(*q); continue; }
        if s.iter().all(|x| *x >= -e) { b.push(*q); continue; }
        let (mut x, mut y) = (Vec::with_capacity(4), Vec::with_capacity(4));
        for i in 0..3 {
            let j = (i + 1) % 3;
            if s[i] <= e { x.push(q[i]); }
            if s[i] >= -e { y.push(q[i]); }
            if (s[i] < -e && s[j] > e) || (s[i] > e && s[j] < -e) {
                let m = add(q[i], mulf(sub(q[j], q[i]), s[i] / (s[i] - s[j])));
                x.push(m);
                y.push(m);
            }
        }
        for (v, o) in [(&x, &mut a), (&y, &mut b)] { for i in 1..v.len().saturating_sub(1) { o.push([v[0], v[i], v[i + 1]]); } }
    }
    (a, b)
}

#[derive(Clone, Copy)]
pub struct Want {
    /// How far the collider may stand off the model, as a share of its longest side.
    pub tol: f64,
    /// The same in metres, when it matters more than the model's size (a doorway is a doorway in any house).
    pub within: Option<f64>,
    pub max: usize,
    /// Most points in one hull.
    pub points: usize,
}
impl Want { pub const LOOSE: Want = Want { within: None, tol: 0.08, max: 4, points: 16 }; pub const NORMAL: Want = Want { within: None, tol: 0.04, max: 12, points: 24 }; pub const TIGHT: Want = Want { within: None, tol: 0.02, max: 32, points: 32 }; }
#[derive(Default, Debug)]
pub struct Score {
    /// Where the collider's outside stands off the model: 95 of 100 places are nearer than this (metres).
    pub gap: f64,
    /// The share of the model's surface that sticks out of the collider by more than the wanted distance.
    pub bare: f64,
}
struct Fitter<'a> { f: &'a Field, w: Want, tol: f64, thin: f64 }
impl Fitter<'_> {
    fn err(&self, s: &Shape) -> f64 {
        let mut g: Vec<f64> = scatter(&s.tris(), 160).into_iter().map(|p| self.f.gap(p)).collect();
        if g.is_empty() { return f64::INFINITY; }
        g.sort_by(f64::total_cmp);
        g[g.len() * 95 / 100].max(g[g.len() - 1] / 2.5)
    }
    /// The cheapest shape within the wanted distance, or the nearest one and how far off it is.
    fn best(&self, p: &Piece) -> (Shape, f64) {
        let h = hull(&p.q, self.w.points, self.tol * 0.15).map(Shape::Hull);
        let mut all: Vec<Shape> = Vec::new();
        // no convex shape is nearer than the hull: when that fails the others are not worth trying
        let he = h.as_ref().map(|s| self.err(s));
        if he.map_or(true, |e| e <= self.tol * 1.1) { all = simple(&p.q, self.thin); }
        // a hull that ran out of points leaves some of the model outside it, which counts against it too
        let out = |s: &Shape| p.q.iter().map(|q| s.sdf(*q)).fold(0.0, f64::max);
        let he = he.map(|e| e.max(out(h.as_ref().unwrap()) * 1.3));
        let mut pick: Option<(Shape, f64)> = h.zip(he);
        for s in all {
            let e = self.err(&s);
            let take = match &pick {
                None => true,
                Some((o, oe)) => match (e <= self.tol, *oe <= self.tol) { (true, false) => true, (false, true) => false, (true, true) => s.cost() + 0.3 * e / self.tol < o.cost() + 0.3 * oe / self.tol, _ => e < *oe },
            };
            if take { pick = Some((s, e)); }
        }
        pick.unwrap_or_else(|| (box_in(&p.q, WORLD, self.thin), f64::INFINITY))
    }
    fn fill(&self, p: &mut Piece) -> f64 {
        if p.best.is_none() { p.best = Some(self.best(p)); }
        p.best.as_ref().unwrap().1
    }
    /// The cut that leaves the two sides' hulls smallest together.
    fn split(&self, p: &Piece) -> Option<(Piece, Piece)> {
        let e = pca(&p.q);
        let mut ax = WORLD.to_vec();
        ax.extend(e.iter().copied().filter(|v| WORLD.iter().all(|w| dot(*v, *w).abs() < 0.97)));
        // corners and points spread over the faces stand in for the triangles
        let mut pts = p.q.clone();
        pts.extend(scatter(&p.t, 400));
        let mut best: Option<(f64, P, f64)> = None;
        let size = |q: &[P]| hull(&q.iter().copied().step_by(q.len() / 250 + 1).collect::<Vec<_>>(), 18, 0.0).map(|h| Shape::Hull(h).volume()).unwrap_or(0.0);
        // where the model's own flat faces lie, biggest first: jambs, ledges, the underside of a top
        let faces: Vec<Vec<f64>> = ax.iter().map(|n| flats(&p.t, *n, self.tol * 0.5)).collect();
        for (n, flat) in ax.iter().copied().zip(&faces) {
            let mut at: Vec<(f64, usize)> = pts.iter().enumerate().map(|(i, x)| (dot(*x, n), i)).collect();
            at.sort_by(|a, b| a.0.total_cmp(&b.0));
            let m = at.len();
            let (lo, hi) = (at[0].0, at[m - 1].0);
            let keep = self.tol.max(self.f.cell * 2.0) * 0.5;
            if hi - lo < keep * 4.0 { continue; }
            // the boxes of everything up to each point, from both ends: ranks every cut in one pass
            let grow = |it: &mut dyn Iterator<Item = usize>| {
                let (mut l, mut h) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
                let mut o = Vec::with_capacity(m);
                for i in it {
                    for a in 0..3 { l[a] = l[a].min(pts[i][a]); h[a] = h[a].max(pts[i][a]); }
                    o.push((0..3).map(|a| (h[a] - l[a]).max(self.thin)).product::<f64>());
                }
                o
            };
            let below = grow(&mut at.iter().map(|x| x.1));
            let above = grow(&mut at.iter().rev().map(|x| x.1));
            let mut c: Vec<(f64, f64)> = Vec::new();
            for i in 1..m {
                let d = at[i].0;
                if d < lo + keep || d > hi - keep || d - at[i - 1].0 < 1e-9 { continue; }
                // at a corner, and just before it
                c.push((below[i - 1] + above[m - 1 - i], if d - at[i - 1].0 > keep { (d + at[i - 1].0) / 2.0 } else { d }));
            }
            for d in flat { if *d > lo + keep && *d < hi - keep { c.push((0.0, *d)); } }
            for k in 1..6 { let d = lo + (hi - lo) * k as f64 / 6.0; let i = at.partition_point(|x| x.0 < d).clamp(1, m - 1); c.push((below[i - 1] + above[m - 1 - i], d)); }
            c.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut tried: Vec<f64> = Vec::new();
            for (_, d) in c {
                if tried.len() == 6 { break; }
                if tried.iter().any(|x| (x - d).abs() < keep) { continue; }
                tried.push(d);
                let i = at.partition_point(|x| x.0 <= d);
                let v = |r: &[(f64, usize)]| size(&r.iter().map(|x| pts[x.1]).collect::<Vec<_>>());
                let (x, y) = (v(&at[..i]), v(&at[i..]));
                let s = x + y + 0.02 * (x - y).abs();
                if best.map_or(true, |o| s < o.0) { best = Some((s, n, d)); }
            }
        }
        let (got, n, d) = best?;
        let (mut n, mut d) = (n, d);
        // a ring, a tube or an open box: no one cut helps, two do. Halve it where halving again helps most.
        if got > size(&pts) * 0.9 {
            let few = |q: &[P]| hull(&q.iter().copied().step_by(q.len() / 110 + 1).collect::<Vec<_>>(), 12, 0.0).map(|h| Shape::Hull(h).volume()).unwrap_or(0.0);
            let places = |q: &[P], i: usize| {
                let (l, h) = q.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |o, p| (o.0.min(dot(*p, ax[i])), o.1.max(dot(*p, ax[i]))));
                let mut v: Vec<f64> = faces[i].iter().copied().filter(|d| *d > l + self.tol && *d < h - self.tol).take(4).collect();
                if h - l > self.tol * 2.0 { v.push((l + h) / 2.0); }
                v
            };
            let part = |q: &[P], n: P, d: f64| -> (Vec<P>, Vec<P>) {
                // what lies on the cut belongs to both sides
                (q.iter().copied().filter(|p| dot(*p, n) <= d + 1e-9).collect(), q.iter().copied().filter(|p| dot(*p, n) >= d - 1e-9).collect())
            };
            let mut top: Option<(f64, P, f64)> = None;
            for i in 0..ax.len() {
                for m in places(&pts, i) {
                    let (a, b) = part(&pts, ax[i], m);
                    let next = |q: &[P]| (0..ax.len()).flat_map(|j| places(q, j).into_iter().map(move |x| (j, x))).map(|(j, x)| { let (c, d) = part(q, ax[j], x); few(&c) + few(&d) }).fold(few(q), f64::min);
                    let s = next(&a) + next(&b);
                    if top.map_or(true, |o| s < o.0 * 0.999) { top = Some((s, ax[i], m)); }
                }
            }
            if let Some((_, x, m)) = top { n = x; d = m; }
        }
        let (a, b) = cut(&p.t, n, d);
        if a.is_empty() || b.is_empty() { return None; }
        Some((Piece::new(a, self.f.cell), Piece::new(b, self.f.cell)))
    }
}

/// Three directions at right angles, the middle one given.
pub fn frame(y: P) -> (P, P, P) {
    let x = unit(cross(y, if y[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }));
    (x, y, cross(x, y))
}
/// Volume, centre of mass and longest side of a model taken as solid. A thin shell counts as filled where it is closed.
pub fn solid(t: &[Tri]) -> (f64, P, f64) {
    let t: Vec<Tri> = t.iter().copied().filter(|t| t.iter().flatten().all(|x| x.is_finite())).collect();
    let (lo, hi) = bounds(t.iter().flatten());
    let s = sub(hi, lo);
    let f = Field::new(&t, 64);
    let (mut n, mut c) = (0.0, [0.0; 3]);
    for (i, _) in f.solid.iter().enumerate().filter(|x| *x.1) {
        // a cell the surface runs through is half full
        let w = if f.dist[i] == 0.0 { 0.5 } else { 1.0 };
        let g = [i % f.d[0], i / f.d[0] % f.d[1], i / (f.d[0] * f.d[1])];
        n += w;
        for a in 0..3 { c[a] += w * (f.o[a] + (g[a] as f64 + 0.5) * f.cell); }
    }
    (n * f.cell.powi(3), mulf(c, 1.0 / f64::max(n, 1e-9)), s[0].max(s[1]).max(s[2]))
}
/// One simple shape a group, for things that move by bones: long limbs get capsules, round ones balls, the rest upright boxes.
pub fn limbs(parts: &[(String, Vec<Tri>)]) -> Vec<(String, Shape)> {
    let mut out = Vec::new();
    for (name, t) in parts {
        let t: Vec<Tri> = t.iter().copied().filter(|t| t.iter().flatten().all(|x| x.is_finite()) && area(t) > 0.0).collect();
        let s = scatter(&t, 600);
        if s.len() < 8 { continue; }
        // leave out the outermost few: a strap or a cuff should not make the whole arm fat
        let span = |n: P, cut: usize| { let mut d: Vec<f64> = s.iter().map(|x| dot(*x, n)).collect(); d.sort_by(f64::total_cmp); (d[d.len() / cut], d[d.len() - 1 - d.len() / cut]) };
        let e = pca(&s);
        let r = e.map(|n| span(n, 33));
        let w = r.map(|x| x.1 - x.0);
        let c = (0..3).fold([0.0; 3], |c, i| add(c, mulf(e[i], (r[i].0 + r[i].1) / 2.0)));
        let off = |n: P| { let mut d: Vec<f64> = s.iter().map(|x| { let q = sub(*x, c); len(sub(q, mulf(n, dot(q, n)))) }).collect(); d.sort_by(f64::total_cmp); d[d.len() * 85 / 100] };
        let shape = if w[0] > w[1] * 1.5 && w[1] < w[2] * 2.5 {
            let r = off(e[0]);
            let half = (w[0] / 2.0 - r).max(0.0);
            Shape::Capsule { a: sub(c, mulf(e[0], half)), b: add(c, mulf(e[0], half)), r }
        } else if w[0] < w[2] * 1.45 {
            let mut d: Vec<f64> = s.iter().map(|x| len(sub(*x, c))).collect();
            d.sort_by(f64::total_cmp);
            Shape::Sphere { c, r: d[d.len() * 85 / 100] }
        } else {
            let r = WORLD.map(|n| span(n, 33));
            Shape::Box { c: r.map(|x| (x.0 + x.1) / 2.0), ax: WORLD, h: r.map(|x| ((x.1 - x.0) / 2.0).max(1e-4)) }
        };
        out.push((name.clone(), shape));
    }
    out
}
/// Fits a model, asking for a little more when the whole comes out looser than its pieces did. `parts` are groups that should not be mixed at first: bones, or named parts.
pub fn fit(parts: &[Vec<Tri>], w: Want) -> (Vec<Shape>, Score) {
    let all: Vec<Tri> = parts.iter().flatten().copied().filter(|t| t.iter().flatten().all(|x| x.is_finite()) && area(t) > 0.0).collect();
    if all.is_empty() { return (Vec::new(), Score::default()); }
    let f = Field::new(&all, 64);
    let (lo, hi) = bounds(all.iter().flatten());
    let s = sub(hi, lo);
    let big = s[0].max(s[1]).max(s[2]);
    let ask = w.within.unwrap_or(w.tol * big).max(big * 0.004);
    let mut out: Option<(Vec<Shape>, Score)> = None;
    for tighter in [1.0, 0.7, 0.5] {
        let r = once(parts, &all, &Fitter { f: &f, w, tol: ask * tighter, thin: big * 0.002 }, big, ask);
        let (n, good) = (r.0.len(), r.1.gap <= ask && r.1.bare < 0.02);
        if out.as_ref().map_or(true, |o| r.1.gap < o.1.gap) { out = Some(r); }
        // no better by asking for more when every shape allowed is already in use
        if good || n >= w.max { break; }
    }
    out.unwrap()
}
fn once(parts: &[Vec<Tri>], all: &[Tri], k: &Fitter, big: f64, ask: f64) -> (Vec<Shape>, Score) {
    let (f, w) = (k.f, k.w);
    let mut whole = Piece::new(all.to_vec(), f.cell);
    if k.fill(&mut whole) <= k.tol { let v = vec![whole.best.unwrap().0]; let s = score(&v, all, f, ask); return (v, s); }
    let mut p: Vec<Piece> = Vec::new();
    for part in parts { for t in loose(part, big * 1e-5) { p.push(Piece::new(t, f.cell)); } }
    gather(&mut p, k.tol, f.cell, 96);
    // cut what no single shape follows, worst first
    for q in p.iter_mut() { k.fill(q); }
    let bad = |q: &Piece| q.best.as_ref().unwrap().1 > k.tol;
    let mut last = usize::MAX;
    // cutting makes more pieces than are wanted and merging takes them back; a few rounds settle it
    for _ in 0..4 {
        let cap = p.len().min(w.max * 2) + w.max * 2 + 6;
        let mut stuck: Vec<Piece> = Vec::new();
        while p.len() + stuck.len() < cap {
            let Some(i) = (0..p.len()).filter(|i| bad(&p[*i])).max_by(|a, b| weight(&p[*a]).total_cmp(&weight(&p[*b]))) else { break };
            let q = p.swap_remove(i);
            match k.split(&q) {
                Some((mut a, mut b)) => { k.fill(&mut a); k.fill(&mut b); p.push(a); p.push(b); }
                None => stuck.push(q),
            }
        }
        p.extend(stuck);
        merge(k, &mut p);
        let left = p.iter().filter(|q| bad(q)).count();
        if left == 0 || p.len() >= w.max || (p.len(), left) == (last / 1000, last % 1000) { break; }
        last = p.len() * 1000 + left.min(999);
    }
    let mut v: Vec<Shape> = p.into_iter().map(|q| q.best.unwrap().0).collect();
    tidy(&mut v, k.tol);
    let s = score(&v, all, f, ask);
    (v, s)
}
fn weight(p: &Piece) -> f64 { p.best.as_ref().unwrap().1 * len(sub(p.hi, p.lo)) }
/// Too many pieces, or ones too small to matter: each joins its nearest neighbour.
fn gather(p: &mut Vec<Piece>, tol: f64, cell: f64, most: usize) {
    let size = |q: &Piece| len(sub(q.hi, q.lo));
    if p.len() > 600 {
        let (lo, hi) = bounds(p.iter().flat_map(|q| [&q.lo, &q.hi]));
        let n = sub(hi, lo).map(|x| (x / (len(sub(hi, lo)) / 10.0)).max(1.0));
        let mut by: HashMap<[i64; 3], Vec<Tri>> = HashMap::new();
        let mut keep = Vec::new();
        for q in p.drain(..) {
            if size(&q) > len(sub(hi, lo)) * 0.2 { keep.push(q); continue; }
            let c = mulf(add(q.lo, q.hi), 0.5);
            by.entry([0, 1, 2].map(|i| ((c[i] - lo[i]) / (hi[i] - lo[i]).max(1e-9) * n[i] * 0.999) as i64)).or_default().extend(q.t);
        }
        let mut b: Vec<_> = by.into_iter().collect();
        b.sort_by_key(|x| x.0);
        *p = keep;
        p.extend(b.into_iter().map(|x| Piece::new(x.1, cell)));
    }
    loop {
        if p.len() < 2 { return; }
        let i = (0..p.len()).min_by(|a, b| size(&p[*a]).total_cmp(&size(&p[*b]))).unwrap();
        if p.len() <= most && size(&p[i]) > tol * 1.5 { return; }
        let q = p.swap_remove(i);
        let j = (0..p.len()).min_by(|a, b| (p[*a].near(&q), size(&p[*a])).partial_cmp(&(p[*b].near(&q), size(&p[*b]))).unwrap()).unwrap();
        let mut t = std::mem::take(&mut p[j].t);
        t.extend(q.t);
        p[j] = Piece::new(t, cell);
    }
}
fn merge(k: &Fitter, p: &mut Vec<Piece>) {
    let mut seen: HashMap<(usize, usize), Piece> = HashMap::new();
    let mut ids: Vec<usize> = (0..p.len()).collect();
    let mut next = p.len();
    loop {
        let over = p.len() > k.w.max;
        let mut pick: Option<(f64, usize, usize)> = None;
        // each piece with its nearest few
        let mut pairs: HashSet<(usize, usize)> = HashSet::new();
        for i in 0..p.len() {
            let mut near: Vec<(f64, usize)> = (0..p.len()).filter(|j| *j != i).map(|j| (p[i].near(&p[j]), j)).filter(|x| over || x.0 <= k.tol * 2.0).collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            for (_, j) in near.into_iter().take(8) { pairs.insert((i.min(j), i.max(j))); }
        }
        let mut pairs: Vec<_> = pairs.into_iter().collect();
        pairs.sort();
        for (i, j) in pairs {
            let m = seen.entry((ids[i], ids[j])).or_insert_with(|| { let mut m = p[i].join(&p[j], k.f.cell); k.fill(&mut m); m });
            let (s, e) = m.best.as_ref().unwrap();
            let (a, b) = (p[i].best.as_ref().unwrap(), p[j].best.as_ref().unwrap());
            let gain = a.0.cost() + b.0.cost() - s.cost();
            if gain <= 0.0 && !over { continue; }
            let was = a.1.max(b.1);
            let v = if *e <= k.tol { 1000.0 + gain - e / k.tol } else if over && *e <= was { 500.0 + gain } else if over { -e / k.tol } else { continue };
            if pick.map_or(true, |o| v > o.0) { pick = Some((v, i, j)); }
        }
        let Some((_, i, j)) = pick else { return };
        let mut m = seen.remove(&(ids[i], ids[j])).unwrap();
        m.t = std::mem::take(&mut p[i].t);
        m.t.append(&mut p[j].t);
        let gone = [ids[i], ids[j]];
        seen.retain(|x, _| !gone.contains(&x.0) && !gone.contains(&x.1));
        p[i] = m;
        ids[i] = next;
        next += 1;
        p.remove(j);
        ids.remove(j);
    }
}
/// A shape that lies inside the others adds nothing.
fn tidy(v: &mut Vec<Shape>, tol: f64) {
    v.sort_by(|a, b| b.volume().total_cmp(&a.volume()));
    let mut i = v.len();
    while i > 1 {
        i -= 1;
        let hid = scatter(&v[i].tris(), 120).iter().all(|q| v.iter().enumerate().any(|(j, s)| j != i && s.sdf(*q) < tol * 0.1));
        if hid { v.remove(i); }
    }
}
/// Measures any set of shapes against a model.
pub fn score(v: &[Shape], t: &[Tri], f: &Field, tol: f64) -> Score {
    let mut g = Vec::new();
    for (i, s) in v.iter().enumerate() {
        let t = s.tris();
        let each = t.iter().map(area).sum::<f64>();
        for q in scatter(&t, 300) {
            if v.iter().enumerate().any(|(j, o)| j != i && o.sdf(q) < -1e-4) { continue; }
            g.push((f.gap(q), each));
        }
    }
    g.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: f64 = g.iter().map(|x| x.1).sum();
    let (mut run, mut gap) = (0.0, 0.0);
    for x in &g { run += x.1; gap = x.0; if run >= total * 0.95 { break; } }
    let m = scatter(t, 3000);
    let bare = m.iter().filter(|q| v.iter().all(|s| s.sdf(**q) > tol)).count() as f64 / m.len().max(1) as f64;
    Score { gap, bare }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cuboid(c: P, h: P) -> Vec<Tri> { Shape::Box { c, ax: WORLD, h }.tris() }
    fn ball_of(n: usize) -> Vec<Tri> {
        let at = |i: usize, j: usize| { let (a, b) = (i as f64 / n as f64 * std::f64::consts::TAU, j as f64 / n as f64 * std::f64::consts::PI); [b.sin() * a.cos(), b.cos(), b.sin() * a.sin()] };
        (0..n).flat_map(|i| (0..n).flat_map(move |j| [[at(i, j), at(i + 1, j), at(i + 1, j + 1)], [at(i, j), at(i + 1, j + 1), at(i, j + 1)]])).collect()
    }
    fn names(v: &[Shape]) -> Vec<&str> { v.iter().map(|s| s.name()).collect() }
    #[test]
    fn plain_things_get_the_plain_shape() {
        assert_eq!(names(&fit(&[cuboid([0.0; 3], [1.0, 2.0, 0.5])], Want::TIGHT).0), ["box"]);
        assert_eq!(names(&fit(&[ball_of(24)], Want::NORMAL).0), ["sphere"]);
        assert_eq!(names(&fit(&[Shape::Cylinder { c: [0.0; 3], axis: [1.0, 0.0, 0.0], half: 1.0, r: 0.6 }.tris()], Want::TIGHT).0), ["cylinder"]);
        assert_eq!(names(&fit(&[Shape::Capsule { a: [0.0; 3], b: [0.0, 3.0, 0.0], r: 0.4 }.tris()], Want::TIGHT).0), ["capsule"]);
    }
    #[test]
    fn a_turned_box_is_still_one_box() {
        let (x, y, z) = frame(unit([0.3, 1.0, 0.2]));
        let (v, s) = fit(&[Shape::Box { c: [4.0, 1.0, 0.0], ax: [x, y, z], h: [1.0, 2.0, 0.5] }.tris()], Want::TIGHT);
        assert_eq!(names(&v), ["box"]);
        assert!(s.bare < 0.01, "{s:?}");
    }
    #[test]
    fn a_table_is_a_top_and_legs_with_room_under_it() {
        let mut t = cuboid([0.0, 1.0, 0.0], [1.0, 0.05, 0.6]);
        for (x, z) in [(-0.9, -0.5), (0.9, -0.5), (-0.9, 0.5), (0.9, 0.5)] { t.extend(cuboid([x, 0.48, z], [0.05, 0.48, 0.05])); }
        let (v, s) = fit(&[t], Want::TIGHT);
        assert_eq!(v.len(), 5, "{v:?}");
        assert!(v.iter().all(|s| s.sdf([0.0, 0.5, 0.0]) > 0.4));
        assert!(s.gap < 0.04 && s.bare < 0.01, "{s:?}");
    }
    #[test]
    fn a_doorway_stays_open() {
        // one wall in one piece, with a hole: no parts to go by
        let o = [[-2.0, 0.0], [-0.5, 0.0], [-0.5, 2.0], [0.5, 2.0], [0.5, 0.0], [2.0, 0.0], [2.0, 3.0], [-2.0, 3.0]];
        let mut t = Vec::new();
        for (z, flip) in [(-0.1, true), (0.1, false)] {
            for q in [[0, 1, 2], [0, 2, 7], [2, 3, 6], [2, 6, 7], [3, 4, 5], [3, 5, 6]] {
                let p = q.map(|i: usize| [o[i][0], o[i][1], z]);
                t.push(if flip { [p[0], p[2], p[1]] } else { p });
            }
        }
        for i in 0..8 { let (a, b) = (o[i], o[(i + 1) % 8]); let (p, q, r, s) = ([a[0], a[1], -0.1], [b[0], b[1], -0.1], [b[0], b[1], 0.1], [a[0], a[1], 0.1]); t.extend([[p, q, r], [p, r, s]]); }
        let (v, s) = fit(&[t], Want { within: Some(0.08), ..Want::NORMAL });
        assert!(v.len() <= 4, "{v:?}");
        assert!(v.iter().all(|s| s.sdf([0.0, 1.0, 0.0]) > 0.3), "{v:?}");
        assert!(s.bare < 0.01);
    }
    #[test]
    fn a_tube_is_cut_into_staves() {
        let mut t = Vec::new();
        let p = |i: usize, y: f64, r: f64| { let a = i as f64 / 24.0 * std::f64::consts::TAU; [a.cos() * r, y, a.sin() * r] };
        for i in 0..24 {
            for (r, f) in [(1.0, false), (0.92, true)] { let (a, b, c, d) = (p(i, 0.0, r), p(i + 1, 0.0, r), p(i + 1, 2.0, r), p(i, 2.0, r)); if f { t.extend([[a, b, c], [a, c, d]]); } else { t.extend([[a, c, b], [a, d, c]]); } }
            for (y, f) in [(0.0, true), (2.0, false)] { let (a, b, c, d) = (p(i, y, 1.0), p(i + 1, y, 1.0), p(i + 1, y, 0.92), p(i, y, 0.92)); if f { t.extend([[a, b, c], [a, c, d]]); } else { t.extend([[a, c, b], [a, d, c]]); } }
        }
        let (v, s) = fit(&[t], Want { max: 16, ..Want::NORMAL });
        assert!(v.iter().all(|s| s.sdf([0.0, 1.0, 0.0]) > 0.4), "{v:?}");
        assert!(s.bare < 0.02 && s.gap < 0.1, "{s:?}");
    }
    #[test]
    fn dense_and_odd_meshes_are_safe() {
        assert_eq!(names(&fit(&[ball_of(300)], Want::NORMAL).0), ["sphere"]);
        assert!(fit(&[], Want::NORMAL).0.is_empty());
        assert!(fit(&[vec![[[f64::NAN; 3]; 3], [[1.0; 3]; 3]]], Want::NORMAL).0.is_empty());
        let (v, s) = fit(&[vec![[[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]]], Want::NORMAL);
        assert!(!v.is_empty() && s.bare < 0.01, "{v:?}");
        let many: Vec<Tri> = (0..900).flat_map(|i| cuboid([(i % 30) as f64, (i / 30) as f64, 0.0], [0.2; 3])).collect();
        assert!(fit(&[many], Want::NORMAL).0.len() <= Want::NORMAL.max);
    }
    #[test]
    fn same_in_same_out() {
        let t = || { let mut t = cuboid([0.0; 3], [1.0, 0.2, 1.0]); t.extend(ball_of(12)); t };
        assert_eq!(format!("{:?}", fit(&[t()], Want::TIGHT).0), format!("{:?}", fit(&[t()], Want::TIGHT).0));
    }
    #[test]
    fn solid_numbers() {
        let (v, c, l) = solid(&cuboid([1.0, 2.0, 3.0], [1.0, 2.0, 0.5]));
        assert!((v - 8.0).abs() < 0.5 && (l - 4.0).abs() < 1e-9, "{v}");
        assert!((0..3).all(|a| (c[a] - [1.0, 2.0, 3.0][a]).abs() < 0.05), "{c:?}");
    }
    #[test]
    fn limbs_by_form() {
        let arm = ("arm".to_string(), Shape::Capsule { a: [0.0; 3], b: [1.0, 0.0, 0.0], r: 0.1 }.tris());
        let chest = ("chest".to_string(), cuboid([0.0; 3], [0.25, 0.3, 0.14]));
        let v = limbs(&[arm, chest, ("head".into(), ball_of(16))]);
        assert_eq!(v.iter().map(|x| x.1.name()).collect::<Vec<_>>(), ["capsule", "box", "sphere"]);
    }
}
