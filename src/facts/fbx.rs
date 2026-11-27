//! FBX, binary and text, from version 6: size, triangles, collision meshes, LODs, materials and their textures, animation length.
use super::mat::{Alpha, Mat, Slot};
use super::solid::{Solid, Tri};
use super::motion::{self, Motion, Take};
use super::{counted, mul, Bounds, Facts, ID, M};
use std::collections::{BTreeSet, HashMap, HashSet};
mod old;
mod text;

/// A value of a node. `A` is a binary file's array, `T` a text file's, `V` a version 6 list gathered into one.
enum P<'a> { I(i64), F(f64), S(&'a [u8]), A { t: u8, n: usize, enc: u32, data: &'a [u8] }, T { n: usize, text: &'a [u8] }, V(Vec<f64>) }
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
    if let P::T { n, text } = p { return text::numbers(*n, text); }
    if let P::V(v) = p { return Some(v.clone()); }
    let (t, b) = raw(p)?;
    Some(match t {
        b'd' => b.chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect(),
        b'f' => b.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap()) as f64).collect(),
        _ => return None,
    })
}
fn ints(p: &P) -> Option<Vec<i32>> {
    if let P::T { n, text } = p { return text::numbers(*n, text); }
    if let P::V(v) = p { return Some(v.iter().map(|x| *x as i32).collect()); }
    let (t, b) = raw(p)?;
    if t != b'i' { return None; }
    Some(b.chunks_exact(4).map(|c| i32::from_le_bytes(c.try_into().unwrap())).collect())
}
fn longs(p: &P) -> Option<Vec<i64>> {
    if let P::T { n, text } = p { return text::numbers(*n, text); }
    let (t, b) = raw(p)?;
    if t != b'l' { return None; }
    Some(b.chunks_exact(8).map(|c| i64::from_le_bytes(c.try_into().unwrap())).collect())
}
fn first_of<'a, 'b>(n: Option<&'a N<'b>>, k: &[u8]) -> Option<&'a P<'b>> { n?.k.iter().find(|q| q.name == k)?.p.first() }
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

/// What is drawn, in file units, and how the file's units and axes relate to metres and y up.
struct Geo { name: String, v: Vec<f64>, ix: Vec<i32>, tris: u32, uv: Vec<f64>, uvix: Vec<i32>, corner: bool, mat: Vec<i32> }
struct Scene { geo: HashMap<i64, Geo>, models: HashMap<i64, (String, Props)>, parent: HashMap<i64, i64>, inst: Vec<(i64, i64)>, skin: HashMap<i64, Vec<Bone>>, unit: f64, z_up: bool, ms: u32, textures: String, mats: Vec<Mat>, uses: HashMap<i64, Vec<usize>>, sort: HashMap<i64, Vec<u8>>, morphs: Vec<String>, takes: Vec<String>, curves: HashMap<(i64, u8, u8), Curve> }
/// Moments in seconds and the value at each.
type Curve = Vec<(f64, f64)>;
/// A bone, and how much it moves each point.
struct Bone { model: i64, ix: Vec<i32>, w: Vec<f64> }

/// The nodes at the top of a file, binary or text, as far as it can be read.
fn nodes(b: &[u8]) -> Result<Vec<N<'_>>, &'static str> {
    if !b.starts_with(b"Kaydara FBX Binary") { return text::top(b).map(old::lift); }
    if b.len() < 64 { return Err("damaged FBX"); }
    let ver = u32::from_le_bytes(b[23..27].try_into().unwrap());
    let r = R { b, big: ver >= 7500 };
    let mut p = 27;
    Ok(old::lift(std::iter::from_fn(|| r.node(&mut p, 0).flatten()).collect()))
}

fn scene(b: &[u8]) -> Result<Scene, &'static str> {
    let top: HashMap<&[u8], N> = nodes(b)?.into_iter().map(|n| (n.name, n)).collect();
    let objects = top.get(&b"Objects"[..]).ok_or("no objects in file")?;
    let gs = top.get(&b"GlobalSettings"[..]).map(|n| p70(&n.k)).unwrap_or_default();
    let first = |k: &str, d: f64| gs.get(k.as_bytes()).and_then(|v| v.first().copied()).unwrap_or(d);
    let unit = first("UnitScaleFactor", 1.0) / 100.0;
    let z_up = first("UpAxis", 1.0) == 2.0;

    let mut geo: HashMap<i64, Geo> = HashMap::new();
    let mut clus: HashMap<i64, (Vec<i32>, Vec<f64>)> = HashMap::new();
    let mut skins: HashSet<i64> = HashSet::new();
    let mut models: HashMap<i64, (String, Props)> = HashMap::new();
    let mut tex = BTreeSet::new();
    let (mut tex_name, mut mat_at, mut mats) = (HashMap::<i64, String>::new(), HashMap::<i64, usize>::new(), Vec::<Mat>::new());
    let mut ms = 0u32;
    let (mut sort, mut morphs, mut takes) = (HashMap::new(), Vec::new(), Vec::<(i64, String)>::new());
    let (mut curve, mut nodes, mut layers) = (HashMap::<i64, Curve>::new(), HashSet::new(), HashSet::new());
    for n in &objects.k {
        let Some(id) = n.p.first().and_then(|x| x.i()) else { continue };
        match n.name {
            b"Geometry" if n.p.get(2).and_then(|x| x.s()) == Some(b"Mesh") => {
                let find = |k: &[u8]| n.k.iter().find(|q| q.name == k).and_then(|q| q.p.first());
                if let Some(v) = find(b"Vertices").and_then(floats).filter(|v| v.len() >= 3) {
                    let (mut t, mut c) = (0u32, 0u32);
                    let ix = find(b"PolygonVertexIndex").and_then(ints).unwrap_or_default();
                    for i in &ix {
                        c += 1;
                        if *i < 0 { t += c.saturating_sub(2); c = 0; }
                    }
                    let layer = |k: &[u8]| n.k.iter().find(|q| q.name == k);
                    let uvl = layer(b"LayerElementUV");
                    let corner = first_of(uvl, b"MappingInformationType").and_then(|p| p.s()) == Some(b"ByPolygonVertex");
                    let uv = first_of(uvl, b"UV").and_then(floats).unwrap_or_default();
                    let uvix = first_of(uvl, b"UVIndex").and_then(ints).unwrap_or_default();
                    let mat = first_of(layer(b"LayerElementMaterial"), b"Materials").and_then(ints).unwrap_or_default();
                    geo.insert(id, Geo { name: n.p.get(1).and_then(|x| x.s()).map(name_of).unwrap_or_default(), v, ix, tris: t, uv, uvix, corner, mat });
                }
            }
            b"Model" => { sort.insert(id, n.p.get(2).and_then(|x| x.s()).unwrap_or(b"").to_vec()); models.insert(id, (n.p.get(1).and_then(|x| x.s()).map(name_of).unwrap_or_default(), p70(&n.k))); }
            b"Deformer" => match n.p.get(2).and_then(|x| x.s()) {
                Some(b"BlendShapeChannel") => morphs.push(n.p.get(1).and_then(|x| x.s()).map(name_of).unwrap_or_default()),
                Some(b"Skin") => { skins.insert(id); }
                Some(b"Cluster") => {
                    let find = |k: &[u8]| n.k.iter().find(|q| q.name == k).and_then(|q| q.p.first());
                    if let (Some(i), Some(w)) = (find(b"Indexes").and_then(ints), find(b"Weights").and_then(floats)) { clus.insert(id, (i, w)); }
                }
                _ => {}
            },
            b"Texture" => for q in &n.k {
                if matches!(q.name, b"RelativeFilename" | b"FileName") {
                    if let Some(s) = q.p.first().and_then(|x| x.s()).filter(|s| !s.is_empty()) {
                        let s = String::from_utf8_lossy(s);
                        let base = s.rsplit(['/', '\\']).next().unwrap_or("").replace([';', '|'], "_");
                        if !base.is_empty() { tex_name.insert(id, base.clone()); tex.insert(base); }
                    }
                }
            },
            b"Material" => {
                let d = p70(&n.k);
                let one = |k: &str| d.get(k.as_bytes()).and_then(|v| v.first().copied());
                let c = v3(&d, if d.contains_key(&b"DiffuseColor"[..]) { "DiffuseColor" } else { "Diffuse" }, 0.8);
                let e = v3(&d, "EmissiveColor", 0.0);
                let ef = one("EmissiveFactor").unwrap_or(1.0);
                let seen = 1.0 - one("TransparencyFactor").unwrap_or(0.0);
                // some writers say how solid it is, some how clear
                let solid = one("Opacity").unwrap_or(if seen <= 0.0 { 1.0 } else { seen });
                let mut m = Mat { name: n.p.get(1).and_then(|x| x.s()).map(name_of).unwrap_or_default(), rough: one("ShininessExponent").or(one("Shininess")).map_or(0.8, |s| (1.0 - s.max(0.0).sqrt() / 10.0).clamp(0.0, 1.0) as f32), ..Default::default() };
                for k in 0..3 { m.base[k] = (c[k] as f32).clamp(0.0, 1.0); m.emit[k] = (e[k] * ef).clamp(0.0, 1.0) as f32; }
                m.base[3] = (solid as f32).clamp(0.0, 1.0);
                if m.base[3] < 0.99 { m.alpha = Alpha::Blend; }
                mat_at.insert(id, mats.len());
                mats.push(m);
            }
            b"AnimationLayer" => { layers.insert(id); }
            b"AnimationCurveNode" => { nodes.insert(id); }
            b"AnimationCurve" => {
                let find = |k: &[u8]| n.k.iter().find(|q| q.name == k).and_then(|q| q.p.first());
                if let (Some(t), Some(v)) = (find(b"KeyTime").and_then(longs), find(b"KeyValueFloat").and_then(floats)) {
                    curve.insert(id, t.iter().zip(v).map(|(t, v)| (*t as f64 / 46186158000.0, v)).filter(|x| x.1.is_finite()).collect());
                }
            }
            b"AnimationStack" => {
                takes.push((id, n.p.get(1).and_then(|x| x.s()).map(name_of).unwrap_or_default()));
                let d = p70(&n.k);
                let g = |k: &str| d.get(k.as_bytes()).and_then(|v| v.first().copied()).unwrap_or(0.0);
                let t = (g("LocalStop") - g("LocalStart")) / 46186158.0;
                if t > 0.0 && t < 3.6e6 { ms = ms.max(t.round() as u32); }
            }
            _ => {}
        }
    }
    let (mut parent, mut inst, mut uses) = (HashMap::new(), Vec::new(), HashMap::<i64, Vec<usize>>::new());
    let (mut stack_of, mut layer_of, mut moves, mut axis) = (HashMap::new(), HashMap::new(), Vec::new(), Vec::new());
    let (mut bone_of, mut skin_of, mut geo_of) = (HashMap::new(), HashMap::new(), HashMap::new());
    if let Some(c) = top.get(&b"Connections"[..]) {
        for n in &c.k {
            let (Some(a), Some(z)) = (n.p.get(1).and_then(|x| x.i()), n.p.get(2).and_then(|x| x.i())) else { continue };
            if let (Some(t), Some(m)) = (tex_name.get(&a), mat_at.get(&z)) {
                let (m, t) = (&mut mats[*m], t.clone());
                match n.p.get(3).and_then(|x| x.s()).unwrap_or(b"") {
                    b"DiffuseColor" | b"Diffuse" | b"Maya|baseColor" | b"Maya|TEX_color_map" | b"3dsMax|Parameters|base_color_map" => { m.base_tex = Some(t); for k in 0..3 { m.base[k] = 1.0; } }
                    b"NormalMap" | b"Bump" | b"Maya|normalCamera" | b"Maya|TEX_normal_map" => m.normal = Some(t),
                    b"EmissiveColor" | b"Maya|emissionColor" | b"Maya|TEX_emissive_map" => { m.emit_tex = Some(t); if m.emit == [0.0; 3] { m.emit = [1.0; 3]; } }
                    b"ShininessExponent" | b"Maya|TEX_roughness_map" => m.rough_tex = Some(Slot { tex: t, ch: 4, inv: false }),
                    b"ReflectionFactor" | b"Maya|TEX_metallic_map" => { m.metal = 1.0; m.metal_tex = Some(Slot { tex: t, ch: 4, inv: false }); }
                    b"TransparentColor" | b"TransparencyFactor" => if m.alpha == Alpha::Solid { m.alpha = Alpha::Cut(0.5); },
                    _ => {}
                }
                continue;
            }
            if n.p[0].s() == Some(b"OP") {
                let on = n.p.get(3).and_then(|x| x.s()).unwrap_or(b"");
                if nodes.contains(&a) && models.contains_key(&z) { if let Some(k) = [&b"Lcl Translation"[..], b"Lcl Rotation", b"Lcl Scaling"].iter().position(|x| *x == on) { moves.push((a, z, k as u8)); } }
                else if curve.contains_key(&a) && nodes.contains(&z) { if let Some(k) = [&b"d|X"[..], b"d|Y", b"d|Z"].iter().position(|x| *x == on) { axis.push((a, z, k as u8)); } }
                continue;
            }
            if n.p[0].s() != Some(b"OO") { continue; }
            if nodes.contains(&a) && layers.contains(&z) { layer_of.insert(a, z); }
            if layers.contains(&a) { stack_of.insert(a, z); }
            if let (Some(m), true) = (mat_at.get(&a), models.contains_key(&z)) { uses.entry(z).or_default().push(*m); continue; }
            if models.contains_key(&a) && models.contains_key(&z) { parent.insert(a, z); }
            else if geo.contains_key(&a) && models.contains_key(&z) { inst.push((a, z)); }
            else if models.contains_key(&a) && clus.contains_key(&z) { bone_of.insert(z, a); }
            else if clus.contains_key(&a) && skins.contains(&z) { skin_of.insert(a, z); }
            else if skins.contains(&a) && geo.contains_key(&z) { geo_of.insert(a, z); }
        }
    }
    let textures = tex.into_iter().collect::<Vec<_>>().join(";");
    let mut skin: HashMap<i64, Vec<Bone>> = HashMap::new();
    let mut cl: Vec<_> = clus.into_iter().collect();
    cl.sort_by_key(|x| x.0);
    for (id, (ix, w)) in cl {
        let (Some(m), Some(g)) = (bone_of.get(&id), skin_of.get(&id).and_then(|s| geo_of.get(s))) else { continue };
        skin.entry(*g).or_default().push(Bone { model: *m, ix, w });
    }
    // a file may hold many takes; the first speaks for it
    let first_take = takes.first().map(|t| t.0);
    let mut by_node: HashMap<i64, Vec<(i64, u8)>> = HashMap::new();
    for (c, n, k) in axis { by_node.entry(n).or_default().push((c, k)); }
    let mut curves = HashMap::new();
    for (n, m, k) in moves {
        let stack = layer_of.get(&n).and_then(|l| stack_of.get(l));
        if stack.is_some() && stack.copied() != first_take { continue; }
        for (c, x) in by_node.get(&n).into_iter().flatten() { if let Some(v) = curve.get(c).filter(|v| !v.is_empty()) { curves.insert((m, k, *x), v.clone()); } }
    }
    let takes = takes.into_iter().map(|t| t.1).collect();
    Ok(Scene { geo, models, parent, inst, skin, unit, z_up, ms, textures, mats, uses, sort, morphs, takes, curves })
}
impl Geo {
    /// Where a corner lies on the picture.
    fn uv_of(&self, vi: usize, corner: usize) -> [f32; 2] {
        let k = if self.corner { corner } else { vi };
        let k = if self.uvix.is_empty() { k } else { self.uvix.get(k).copied().unwrap_or(0).max(0) as usize };
        let q = |j: usize| self.uv.get(k.saturating_mul(2).saturating_add(j)).copied().unwrap_or(0.0) as f32;
        [q(0), 1.0 - q(1)]
    }
}
impl Scene {
    /// A node and what it lies in, from the top.
    fn line(&self, m: i64) -> Vec<i64> {
        let (mut l, mut at) = (vec![m], m);
        while let Some(q) = self.parent.get(&at).filter(|_| l.len() < 60) { l.push(*q); at = *q; }
        l.reverse();
        l
    }
    fn joint(&self, m: i64) -> bool { self.sort.get(&m).is_some_and(|t| t == b"LimbNode") }
    fn nm(&self, m: &i64) -> &str { self.models[m].0.as_str() }
    fn place(&self, m: i64) -> M {
        let d = &self.models[&m].1;
        let gm = mul(&tr(v3(d, "GeometricTranslation", 0.0)), &mul(&rot(v3(d, "GeometricRotation", 0.0)), &sc(v3(d, "GeometricScaling", 1.0))));
        let (mut w, mut at, mut n) = (local(d), m, 0);
        while let Some(q) = self.parent.get(&at) {
            w = mul(&local(&self.models[q].1), &w);
            at = *q;
            n += 1;
            if n > 60 { break; }
        }
        mul(&w, &gm)
    }
    /// The instances to draw: no collision meshes, the nearest LOD only.
    fn draw(&self) -> Vec<(i64, i64)> {
        let seen: Vec<_> = self.inst.iter().copied().filter(|(_, m)| !is_collision(self.nm(m))).collect();
        let mut d: Vec<_> = seen.iter().copied().filter(|(_, m)| lod(self.nm(m)).unwrap_or(0) == 0).collect();
        if d.is_empty() { d = seen; }
        if d.is_empty() { d = self.inst.clone(); }
        d
    }
}

/// Triangles, by the part or bone they are of.
pub type Parts = Vec<(String, Vec<[[f64; 3]; 3]>)>;
/// A file's unit in metres.
pub fn unit(b: &[u8]) -> Result<f64, &'static str> { scene(b).map(|s| s.unit) }
/// The drawn triangles in metres, y up: one group a part, or one a bone for a skinned mesh. With them, the file's unit.
pub fn mesh(b: &[u8]) -> Result<(Parts, f64), &'static str> {
    let s = scene(b)?;
    if s.inst.is_empty() { return Err("no mesh in file"); }
    let mut out = Parts::new();
    for (g, m) in s.draw() {
        let (geo, w) = (&s.geo[&g], s.place(m));
        let at = |vi: usize| {
            let q = |j: usize| geo.v.get(vi * 3 + j).copied().unwrap_or(0.0);
            let p = [0, 1, 2].map(|i| (w[i][0] * q(0) + w[i][1] * q(1) + w[i][2] * q(2) + w[i][3]) * s.unit);
            if s.z_up { [p[0], p[2], -p[1]] } else { p }
        };
        let groups = s.skin.get(&g).map(|bones| limbs(&s, bones, geo.v.len() / 3));
        let mut by: std::collections::BTreeMap<String, Vec<[[f64; 3]; 3]>> = Default::default();
        let mut poly: Vec<usize> = Vec::new();
        for i in &geo.ix {
            poly.push(if *i < 0 { !*i } else { *i } as usize);
            if *i >= 0 { continue; }
            for j in 1..poly.len().saturating_sub(1) {
                let k = [poly[0], poly[j], poly[j + 1]];
                let name = match &groups {
                    Some(gs) => { let n = k.map(|v| gs.get(v).cloned().unwrap_or_default()); if n[1] == n[2] { n[1].clone() } else { n[0].clone() } }
                    None => s.nm(&m).to_string(),
                };
                by.entry(name).or_default().push(k.map(at));
            }
            poly.clear();
        }
        out.extend(by);
    }
    Ok((out, s.unit))
}
/// Which limb each point of a skinned mesh belongs to: its heaviest bone, small bones counted with the one they hang from.
fn limbs(s: &Scene, bones: &[Bone], n: usize) -> Vec<String> {
    let mut top = vec![(0.0, usize::MAX); n];
    for (k, b) in bones.iter().enumerate() {
        for (i, w) in b.ix.iter().zip(&b.w) { if let Some(t) = top.get_mut(*i as usize) { if *w > t.0 { *t = (*w, k); } } }
    }
    let mut count: HashMap<i64, usize> = HashMap::new();
    for t in &top { if let Some(b) = bones.get(t.1) { *count.entry(b.model).or_default() += 1; } }
    // left and right are judged together, so one arm is not split and the other whole
    let twin = |m: &i64| {
        let s = s.nm(m).to_ascii_lowercase().replace("left", "").replace("right", "");
        s.strip_suffix("_l").or(s.strip_suffix("_r")).or(s.strip_suffix(".l")).or(s.strip_suffix(".r")).unwrap_or(&s).to_string()
    };
    let mut most: HashMap<String, usize> = HashMap::new();
    for (m, k) in &count { let e = most.entry(twin(m)).or_default(); *e = (*e).max(*k); }
    let small = (n / 60).max(6);
    let home = |m: i64| {
        let mut at = m;
        for _ in 0..40 {
            let name = s.nm(&at).to_ascii_lowercase();
            let bit = ["finger", "thumb", "toe", "index", "middle", "ring", "pinky", "eye", "jaw", "brow", "twist", "clav"].iter().any(|x| name.contains(x));
            if !bit && most.get(&twin(&at)).copied().unwrap_or(0) >= small { return at; }
            match s.parent.get(&at) { Some(p) => at = *p, None => return m }
        }
        m
    };
    top.iter().map(|t| bones.get(t.1).map(|b| s.nm(&home(b.model)).to_string()).unwrap_or_default()).collect()
}

fn at_time(c: &Curve, t: f64) -> f64 {
    let k = c.partition_point(|x| x.0 <= t);
    if k == 0 { return c[0].1; }
    let Some(b) = c.get(k) else { return c[c.len() - 1].1 };
    let a = c[k - 1];
    a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0).max(1e-9)
}
/// Where every joint is at up to 60 moments of the first take.
pub fn take(b: &[u8]) -> Result<Take, &'static str> { moved(&scene(b)?).ok_or("nothing moves in it") }
fn moved(s: &Scene) -> Option<Take> {
    if s.curves.is_empty() { return None; }
    let (lo, hi) = s.curves.values().fold((f64::MAX, f64::MIN), |(a, z), c| (a.min(c[0].0), z.max(c[c.len() - 1].0)));
    let secs = hi - lo;
    if !(secs > 0.0 && secs < 3600.0) { return None; }
    let bone = |m: &i64| s.sort.get(m).is_some_and(|t| t == b"LimbNode" || t == b"Root");
    let any = s.models.keys().any(bone);
    // joints in the order their parents come
    let mut ids: Vec<i64> = s.models.keys().copied().filter(|m| if any { bone(m) } else { true }).collect();
    let deep = |m: i64| { let (mut at, mut n) = (m, 0); while let Some(p) = s.parent.get(&at) { at = *p; n += 1; if n > 200 { break; } } n };
    ids.sort_by_key(|m| (deep(*m), *m));
    if ids.len() < 2 || ids.len() > 2000 { return None; }
    let place: HashMap<i64, usize> = ids.iter().enumerate().map(|(i, m)| (*m, i)).collect();
    let up: Vec<Option<usize>> = ids.iter().map(|m| s.parent.get(m).and_then(|p| place.get(p)).copied()).collect();
    // what stands above the skeleton does not move
    let above: Vec<M> = ids.iter().zip(&up).map(|(m, u)| if u.is_some() { ID } else { s.parent.get(m).filter(|p| s.models.contains_key(p)).map_or(ID, |p| s.place(*p)) }).collect();
    let n = ((secs * 30.0) as usize).clamp(2, 60);
    let mut frames = Vec::with_capacity(n + 1);
    for k in 0..=n {
        let t = lo + secs * k as f64 / n as f64;
        let mut w: Vec<M> = Vec::with_capacity(ids.len());
        for (i, m) in ids.iter().enumerate() {
            let mut d = s.models[m].1.clone();
            for (j, (key, df)) in [("Lcl Translation", 0.0), ("Lcl Rotation", 0.0), ("Lcl Scaling", 1.0)].iter().enumerate() {
                let mut v = v3(&d, key, *df);
                for x in 0..3 { if let Some(c) = s.curves.get(&(*m, j as u8, x as u8)) { v[x] = at_time(c, t); } }
                d.insert(key.as_bytes().to_vec(), v.to_vec());
            }
            let l = local(&d);
            w.push(match up[i] { Some(p) if p < i => mul(&w[p], &l), _ => mul(&above[i], &l) });
        }
        frames.push(w.iter().map(|m| { let p = [0, 1, 2].map(|i| (m[i][3] * s.unit) as f32); if s.z_up { [p[0], p[2], -p[1]] } else { p } }).collect());
    }
    Some(Take { joints: ids.iter().map(|m| s.nm(m).to_string()).zip(up).collect(), frames, secs: secs as f32 })
}
/// Animation facts, when there is something that moves.
pub fn motion(b: &[u8]) -> Option<(Motion, Vec<String>)> {
    let s = scene(b).ok()?;
    Some((motion::measure(&moved(&s)?)?, s.takes))
}

/// The drawn triangles with where each corner lies on its material's picture.
pub fn solid(b: &[u8]) -> Result<Solid, &'static str> { Ok(whole(&scene(b)?)) }
/// The names of its materials, and what it says of them.
fn whole(s: &Scene) -> Solid {
    let of = |keep: &dyn Fn(&[u8]) -> bool| { let mut v: Vec<(i64, String)> = s.models.iter().filter(|(m, _)| s.sort.get(m).is_some_and(|t| keep(t))).map(|(m, x)| (*m, x.0.clone())).collect(); v.sort(); v.into_iter().map(|x| x.1).collect::<Vec<_>>() };
    let mut o = Solid { tris: Vec::new(), mats: s.mats.clone(), rigged: !s.skin.is_empty(), nodes: of(&|t| t == b"Mesh" || t == b"Null"), joints: of(&|t| t == b"LimbNode"), morphs: s.morphs.clone(), takes: s.takes.clone() };
    for (g, m) in s.draw() { drawn(s, g, m, &mut o.tris); }
    o
}
/// One drawn mesh: the name of its node, its triangles, and its materials in the order of its surfaces.
pub struct Part { pub name: String, pub tris: Vec<Tri>, pub slots: Vec<usize> }
/// A file as its materials and, apart, each drawn mesh.
pub fn parts(b: &[u8]) -> Result<(Solid, Vec<Part>), &'static str> {
    let s = scene(b)?;
    let list = s.draw().into_iter().map(|(g, m)| {
        let mut tris = vec![];
        drawn(&s, g, m, &mut tris);
        let mut slots: Vec<usize> = vec![];
        for k in s.uses.get(&m).into_iter().flatten() { if !slots.contains(k) && tris.iter().any(|t| t.mat == *k) { slots.push(*k); } }
        // with no material of its own it still has a surface
        if slots.is_empty() && !tris.is_empty() { slots.push(usize::MAX); }
        Part { name: s.nm(&m).to_string(), tris, slots }
    }).collect();
    let mut o = whole(&s);
    o.tris.clear();
    Ok((o, list))
}
fn drawn(s: &Scene, g: i64, m: i64, out: &mut Vec<Tri>) {
        let (geo, w, uses) = (&s.geo[&g], s.place(m), s.uses.get(&m));
        let (mut poly, mut face): (Vec<(usize, usize)>, usize) = (Vec::new(), 0);
        let turn = super::det(&w) < 0.0;
        let at = |vi: usize| {
            let q = |j: usize| geo.v.get(vi.saturating_mul(3).saturating_add(j)).copied().unwrap_or(0.0);
            let p = [0, 1, 2].map(|i| ((w[i][0] * q(0) + w[i][1] * q(1) + w[i][2] * q(2) + w[i][3]) * s.unit) as f32);
            if s.z_up { [p[0], p[2], -p[1]] } else { p }
        };
        for (c, i) in geo.ix.iter().enumerate() {
            poly.push((if *i < 0 { !*i } else { *i } as usize, c));
            if *i >= 0 { continue; }
            let k = geo.mat.get(if geo.mat.len() == 1 { 0 } else { face }).copied().unwrap_or(0).max(0) as usize;
            let mat = uses.and_then(|u| u.get(k).or(u.first())).copied().unwrap_or(usize::MAX);
            for j in 1..poly.len().saturating_sub(1) {
                let t = if turn { [poly[0], poly[j + 1], poly[j]] } else { [poly[0], poly[j], poly[j + 1]] };
                let p = t.map(|(v, _)| at(v));
                if p.iter().flatten().all(|x| x.is_finite()) { out.push(Tri { p, uv: t.map(|(v, c)| geo.uv_of(v, c)), mat }); }
            }
            poly.clear();
            face += 1;
        }
}

/// One mesh of a file: the names from the top down to it, the materials it uses in order, whether bones move it.
/// `bone` is how far along its path the last bone is, if it hangs on one; `rig` how many of its path lie above the skeleton that moves it.
pub struct Piece { pub path: Vec<String>, pub bone: Option<usize>, pub rig: Option<Vec<String>>, pub mesh: String, pub mats: Vec<String>, pub skinned: bool, pub scale: [f64; 3], pub tris: Vec<[[f32; 3]; 3]>,
    /// Which of its `slots` each triangle is, and where it lies on that one's picture. A slot is one of `mats` that has triangles.
    pub faces: Vec<(usize, [[f32; 2]; 3])>, pub slots: Vec<usize>,
    /// Where it stands in the file, in metres, y up.
    pub place: M,
    /// What Godot has already done to the mesh it holds: its own offset taken in, and moved so its pivot is its zero where it
    /// turns and grows about the same one. In metres, as the file's axes are.
    pub held: M,
    /// What is left to do to that mesh to have the one an engine that keeps no pivots holds, whose zero is the point it turns
    /// about, which the node is then stood at.
    pub rest: M,
}
impl Piece {
    /// Where Godot puts it: what bones move lies in their skeleton, what hangs on one in a holder of its own name there.
    pub fn at(&self) -> Vec<String> {
        let Some(rig) = &self.rig else { return self.path.clone() };
        let own = match self.bone { _ if self.skinned => &self.path[self.path.len() - 1..], Some(k) => &self.path[k + 1..], None => return self.path.clone() };
        let holder = if self.skinned { &[] } else { &own[..1] };
        [rig, ["Skeleton3D".to_string()].as_slice(), holder, own].concat()
    }
}
/// Every mesh of a file with its triangles as they lie in it (not placed, in metres), whether its z points up, and its unit in metres.
pub fn pieces(b: &[u8]) -> Result<(Vec<Piece>, bool, f64), &'static str> {
    let s = scene(b)?;
    let out = s.inst.iter().map(|(g, m)| {
        let line = s.line(*m);
        let path: Vec<String> = line.iter().map(|q| s.nm(q).to_string()).collect();
        let bone = line[..line.len() - 1].iter().rposition(|q| s.joint(*q));
        // the skeleton stands where the topmost of its bones hang
        let tops: Vec<Vec<i64>> = match s.skin.get(g) {
            Some(b) => b.iter().map(|b| s.line(b.model)).collect(),
            None => bone.map(|k| line[..=k].to_vec()).into_iter().collect(),
        };
        let rig = tops.into_iter().map(|l| { let mut n = l.len() - 1; while n > 0 && s.joint(l[n - 1]) { n -= 1; } l[..n].to_vec() })
            .reduce(|a, b| a.iter().zip(&b).take_while(|x| x.0 == x.1).map(|x| *x.0).collect()).map(|l| l.iter().map(|q| s.nm(q).to_string()).collect());
        let geo = &s.geo[g];
        let at = |i: usize| [0, 1, 2].map(|k| (geo.v.get(i.saturating_mul(3).saturating_add(k)).copied().unwrap_or(0.0) * s.unit) as f32);
        let (mut tris, mut faces, mut poly, mut face) = (Vec::new(), Vec::new(), Vec::<(usize, usize)>::new(), 0);
        let mats: Vec<String> = s.uses.get(m).into_iter().flatten().filter_map(|k| s.mats.get(*k)).map(|m| m.name.clone()).collect();
        for (c, i) in geo.ix.iter().enumerate() {
            poly.push((if *i < 0 { !*i } else { *i } as usize, c));
            if *i >= 0 { continue; }
            let k = geo.mat.get(if geo.mat.len() == 1 { 0 } else { face }).copied().unwrap_or(0).max(0) as usize;
            for j in 1..poly.len().saturating_sub(1) {
                let t = [poly[0], poly[j], poly[j + 1]];
                tris.push(t.map(|x| at(x.0)));
                faces.push((if k < mats.len() { k } else { 0 }, t.map(|x| geo.uv_of(x.0, x.1))));
            }
            poly.clear();
            face += 1;
        }
        let slots: Vec<usize> = if mats.is_empty() { vec![0] } else { (0..mats.len()).filter(|k| faces.iter().any(|f| f.0 == *k)).collect() };
        for f in &mut faces { f.0 = slots.iter().position(|k| *k == f.0).unwrap_or(0); }
        let w = s.place(*m);
        let w: M = std::array::from_fn(|i| { let (r, n) = if s.z_up { [(0, 1.0), (2, 1.0), (1, -1.0)][i] } else { (i, 1.0) }; [w[r][0] * n, w[r][1] * n, w[r][2] * n, w[r][3] * n * s.unit] });
        let scale = s.models.get(m).and_then(|x| x.1.get(b"Lcl Scaling".as_slice())).and_then(|v| v.get(..3)?.try_into().ok()).unwrap_or([1.0; 3]);
        let d = &s.models[m].1;
        let own = mul(&tr(v3(d, "GeometricTranslation", 0.0)), &mul(&rot(v3(d, "GeometricRotation", 0.0)), &sc(v3(d, "GeometricScaling", 1.0))));
        let (turns, grows) = (v3(d, "RotationPivot", 0.0), v3(d, "ScalingPivot", 0.0));
        let one = (0..3).map(|i| (turns[i] - grows[i]).abs()).sum::<f64>() <= 1e-3;
        let (mut held, mut rest) = (own, tr(neg(turns)));
        if one { held = mul(&rest, &own); rest = tr([0.0; 3]); }
        for r in held.iter_mut().chain(&mut rest) { r[3] *= s.unit; }
        Piece { path, bone, rig, scale, mesh: geo.name.clone(), tris, faces, slots, place: w, held, rest, mats, skinned: s.skin.contains_key(g) }
    }).collect();
    Ok((out, s.z_up, s.unit))
}
/// Facts, and the triangles they were read from.
#[cfg(test)]
pub fn read(b: &[u8]) -> Result<Facts, &'static str> { all(b).map(|x| x.0) }
/// Facts, the triangles they were read from, and the file's unit in metres.
pub fn all(b: &[u8]) -> Result<(Facts, Solid, f64), &'static str> {
    let s = scene(b)?;
    if s.inst.is_empty() {
        return if s.ms > 0 { Ok((Facts { ms: s.ms, textures: s.textures, ..Default::default() }, Solid::default(), s.unit)) } else { Err("no mesh in file") };
    }
    let cols: Vec<String> = s.inst.iter().filter(|(_, m)| is_collision(s.nm(m))).map(|_| "mesh".to_string()).collect();
    let lods = s.inst.iter().filter(|(_, m)| !is_collision(s.nm(m))).filter_map(|(_, m)| lod(s.nm(m))).collect::<HashSet<_>>().len() as u32;
    let (mut bb, mut tris) = (Bounds::empty(), 0u32);
    for (g, m) in s.draw() {
        let (geo, w) = (&s.geo[&g], s.place(m));
        for c in geo.v.chunks_exact(3) { bb.add(&w, [c[0], c[1], c[2]]); }
        tris = tris.saturating_add(geo.tris);
    }
    let mut size = bb.size(s.unit);
    if s.z_up { size = [size[0], size[2], size[1]]; }
    if size.iter().any(|x| !x.is_finite()) { return Err("size is not a number"); }
    let o = whole(&s);
    Ok((Facts { size, tris, colliders: counted(&cols), lods, ms: s.ms, textures: s.textures, ..Default::default() }, o, s.unit))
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
        let t = spelled(&b);
        for n in 0..t.len() { let _ = read(&t[..n]); }
        for n in 0..t.len() { for x in [0, b'"', b'{', b'}', b'*', b':', b',', 0xff] { let mut c = t.clone(); c[n] = x; let _ = read(&c); } }
        let deep = ["; FBX 7.4\n", &"a: {\n".repeat(100_000)].concat();
        assert!(read(deep.as_bytes()).is_err());
        assert!(read(b"; FBX 7.4\nObjects: {\n Geometry: 1, \"Geometry::\", \"Mesh\" {\n  Vertices: *99999999999999999 {\n   a: 1,2,3\n  }\n }\n}\n").is_err());
    }
    /// A binary file written out as text, the way the usual writer does: lines ending in two bytes, long arrays broken past a comma.
    fn spelled(b: &[u8]) -> Vec<u8> {
        fn list<T: ToString>(v: Vec<T>) -> String { format!("*{} {{\r\n\ta: {}\r\n}} ", v.len(), v.chunks(5).map(|c| c.iter().map(T::to_string).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join(",\r\n")) }
        fn put(o: &mut String, n: &N, class: &str) {
            let name = String::from_utf8_lossy(n.name);
            let values: Vec<String> = n.p.iter().enumerate().map(|(i, p)| match p {
                P::I(x) => x.to_string(),
                P::F(x) => x.to_string(),
                P::S(s) if i == 1 && !class.is_empty() => format!("\"{class}::{}\"", String::from_utf8_lossy(s)),
                P::S(s) => format!("\"{}\"", String::from_utf8_lossy(s)),
                P::A { t: b'i', .. } => list(ints(p).unwrap()),
                P::A { t: b'l', .. } => list(longs(p).unwrap()),
                P::A { .. } => list(floats(p).unwrap()),
                P::T { .. } | P::V(_) => unreachable!(),
            }).collect();
            *o += &format!("{name}: {}", values.join(", "));
            if !n.k.is_empty() {
                *o += " {\r\n";
                for k in &n.k { put(o, k, if n.name == b"Objects" { std::str::from_utf8(k.name).unwrap() } else { "" }); }
                *o += "}";
            }
            *o += "\r\n";
        }
        let mut o = "; FBX 7.4.0 project file\r\n; ----\r\n\r\n".to_string();
        for n in nodes(b).unwrap() { put(&mut o, &n, ""); }
        o.into_bytes()
    }
    #[test]
    fn text_says_what_binary_says() {
        for b in [fixture::cube(100.0, 200.0, 300.0, 1.0, true, true), fixture::worn(1.0, 2.0, 3.0, &["Wood", "Iron"]), fixture::pivoted(), fixture::man(), fixture::take(true), fixture::take(false)] {
            let t = spelled(&b);
            let told = |b: &[u8]| all(b).map(|(f, s, unit)| (format!("{f:?}"), s.tris.iter().map(|t| (t.p, t.uv, t.mat)).collect::<Vec<_>>(), s.mats.iter().map(|m| m.name.clone()).collect::<Vec<_>>(), s.nodes, s.joints, s.rigged, unit));
            assert_eq!(told(&t), told(&b));
            assert_eq!(mesh(&t), mesh(&b));
            let held = |b: &[u8]| pieces(b).map(|x| x.0.into_iter().map(|p| (p.at(), p.mesh, p.mats, p.tris, p.faces, p.place, p.held, p.rest)).collect::<Vec<_>>());
            assert_eq!(held(&t), held(&b));
            assert_eq!(take(&t).map(|t| (t.joints, t.frames)).ok(), take(&b).map(|t| (t.joints, t.frames)).ok());
        }
    }
    #[test]
    fn a_text_file_as_it_is_written() {
        // a mark at the start, comments, arrays of two lines, a word with no quotes, an empty value and a value over lines
        let t = concat!("\u{feff}; FBX 7.3.0 project file\r\n; ----\r\n\r\nFBXHeaderExtension:  {\r\n\tFBXVersion: 7300\r\n}\r\n",
            "GlobalSettings:  {\r\n\tProperties70:  {\r\n\t\tP: \"UnitScaleFactor\", \"double\", \"Number\", \"\",100\r\n\t}\r\n}\r\n",
            "; Object properties\r\nObjects:  {\r\n\tGeometry: 5258072265343969762, \"Geometry::\", \"Mesh\" {\r\n",
            "\t\tVertices: *9 {\r\n\t\t\ta: 0,0,0,2,0,0,\r\n0,1.5E-000,3\r\n\t\t} \r\n\t\tPolygonVertexIndex: *3 {\r\n\t\t\ta: 0,1,-3\r\n\t\t}\r\n",
            "\t\tEdges: *0 {\r\n\t\t}\r\n\t}\r\n\tModel: 7, \"Model::Wall {a, b: c}\", \"Mesh\" {\r\n\t\tShading: T\r\n\t\tCulling: \"CullingOff\"\r\n\t}\r\n",
            "\tVideo: 8, \"Video::v\", \"Clip\" {\r\n\t\tContent: ,\r\n\"abc=\"\r\n, \"def=\"\r\n\t}\r\n}\r\n",
            "Connections:  {\r\n\t\r\n\t;Geometry::, Model::Wall\r\n\tC: \"OO\",5258072265343969762,7\r\n}\r\n");
        let m = mesh(t.as_bytes()).unwrap();
        assert_eq!(m, (vec![("Wall {a, b: c}".to_string(), vec![[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 1.5, 3.0]]])], 1.0));
        let short = t.replace("*9 {", "*12 {");
        assert!(mesh(short.as_bytes()).is_err(), "an array with fewer numbers than it says is not used");
        assert_eq!(mesh(b"PK\x03\x04").err(), Some("not an FBX file"));
    }
    /// A version 6 file as its writers lay it out: the mesh inside the model, objects by name, lists over lines. `class`
    /// writes a name the way a text file does or a binary one.
    fn six(class: impl Fn(&str, &str) -> String) -> String {
        let (wall, red, pic, bone, skin, bend) = (class("Model", "Wall"), class("Material", "Red"), class("Texture", "Pic"), class("Model", "Bone"), class("Deformer", "Skin"), class("SubDeformer", "Bend"));
        let scene = class("Model", "Scene");
        format!(concat!("; FBX 6.1.0 project file\nFBXHeaderExtension:  {{\n\tFBXVersion: 6100\n}}\nObjects:  {{\n",
            "\tModel: \"{wall}\", \"Mesh\" {{\n\t\tProperties60:  {{\n\t\t\tProperty: \"Lcl Scaling\", \"Lcl Scaling\", \"A+\",2,2,2\n\t\t}}\n",
            "\t\tVertices: 0.0,0,0,1,0.0,0,\n\t\t  0,3,0,1,3,0\n\t\tPolygonVertexIndex: 0,1,3\n\t\t  ,-3\n",
            "\t\tLayerElementUV: 0 {{\n\t\t\tMappingInformationType: \"ByPolygonVertex\"\n\t\t\tUV: 0,0,1,0,1,1,0,1\n\t\t\tUVIndex: 0,1,2,3\n\t\t}}\n",
            "\t\tLayerElementMaterial: 0 {{\n\t\t\tMaterials: 0\n\t\t}}\n\t}}\n",
            "\tModel: \"{bone}\", \"Limb\" {{\n\t}}\n",
            "\tMaterial: \"{red}\", \"\" {{\n\t\tProperties60:  {{\n\t\t\tProperty: \"DiffuseColor\", \"ColorRGB\", \"\",1,0,0\n\t\t}}\n\t}}\n",
            "\tTexture: \"{pic}\", \"TextureVideoClip\" {{\n\t\tRelativeFilename: \"maps\\atlas.png\"\n\t}}\n",
            "\tDeformer: \"{skin}\", \"Skin\" {{\n\t}}\n\tDeformer: \"{bend}\", \"Cluster\" {{\n\t\tIndexes: 0,1,2,3\n\t\tWeights: 1,1,1,1\n\t}}\n",
            "\tGlobalSettings:  {{\n\t\tProperties60:  {{\n\t\t\tProperty: \"UnitScaleFactor\", \"double\", \"\",100\n\t\t}}\n\t}}\n}}\n",
            "Connections:  {{\n\tConnect: \"OO\", \"{wall}\", \"{scene}\"\n\tConnect: \"OO\", \"{red}\", \"{wall}\"\n\tConnect: \"OO\", \"{pic}\", \"{wall}\"\n",
            "\tConnect: \"OO\", \"{skin}\", \"{wall}\"\n\tConnect: \"OO\", \"{bend}\", \"{skin}\"\n\tConnect: \"OO\", \"{bone}\", \"{bend}\"\n}}\n"),
            wall = wall, red = red, pic = pic, bone = bone, skin = skin, bend = bend, scene = scene)
    }
    #[test]
    fn a_version_6_file_is_measured() {
        // text writes `Class::name`; a binary file's name comes first, its class after a zero byte
        for t in [six(|c, n| format!("{c}::{n}")), six(|c, n| format!("{n}\u{0}\u{1}{c}"))] {
            let (parts, unit) = mesh(t.as_bytes()).unwrap();
            // one metre by three, drawn at twice the size, as two triangles of the bone that moves them
            assert_eq!((unit, parts.len(), parts[0].0.as_str(), parts[0].1.len()), (1.0, 1, "Bone", 2));
            let (f, s, _) = all(t.as_bytes()).unwrap();
            assert_eq!((f.tris, f.size.map(|x| x.round()), f.textures.as_str(), s.rigged), (2, [2.0, 6.0, 0.0], "atlas.png", true));
            assert_eq!((s.mats[0].name.as_str(), s.mats[0].base_tex.as_deref()), ("Red", Some("atlas.png")));
            assert_eq!(s.joints, ["Bone"]);
            assert!(s.tris.iter().any(|t| t.uv.contains(&[1.0, 0.0])), "{:?}", s.tris.iter().map(|t| t.uv).collect::<Vec<_>>());
        }
        // cut short anywhere, it is an error or less of a mesh, never a panic
        let t = six(|c, n| format!("{c}::{n}"));
        for at in 0..t.len() { let _ = all(&t.as_bytes()[..at]); }
    }
    #[test]
    fn lod_names() {
        assert_eq!(lod("Tree_LOD2"), Some(2));
        assert_eq!(lod("Tree_LOD_1"), Some(1));
        assert_eq!(lod("Melody"), None);
        assert_eq!(lod("Explode1"), None);
    }
}
