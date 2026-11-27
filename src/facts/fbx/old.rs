//! Version 6 files, binary or text: a mesh lies inside its model, objects go by name where later ones number them, and a
//! list is one value after another. They are laid out again as version 7 lays them out, so one reader serves both. Their
//! takes are not read.
use super::{N, P};
use std::collections::{HashMap, HashSet};

fn node<'a>(name: &'a [u8], p: Vec<P<'a>>, k: Vec<N<'a>>) -> N<'a> { N { name, p, k } }
fn s<'a>(p: Option<&P<'a>>) -> &'a [u8] { match p { Some(P::S(s)) => s, _ => b"" } }
/// An object's name without its class, as a text file writes it; a binary one's class follows a zero byte.
fn bare(s: &[u8]) -> &[u8] { s.windows(2).position(|w| w == b"::").map_or(s, |i| &s[i + 2..]) }
/// A list kept as one value after another, as one array.
fn list(mut n: N<'_>) -> N<'_> {
    if !matches!(n.p.as_slice(), [P::A { .. }]) { n.p = vec![P::V(n.p.iter().filter_map(|x| x.f()).collect())]; }
    n
}
/// `Properties60` as `Properties70`: a later file's property says one thing more before its values.
fn props(n: N<'_>) -> N<'_> {
    let k = n.k.into_iter().filter(|q| q.name == b"Property" && q.p.len() >= 3).map(|mut q| { q.p.insert(2, P::S(b"")); node(b"P", q.p, Vec::new()) }).collect();
    node(b"Properties70", Vec::new(), k)
}
fn only_props(k: Vec<N<'_>>) -> Vec<N<'_>> { k.into_iter().filter(|c| c.name == b"Properties60").map(props).collect() }

/// The same file laid out as version 7 lays one out; a later file is given back as it is.
pub(super) fn lift(top: Vec<N<'_>>) -> Vec<N<'_>> {
    if !top.iter().any(|n| n.name == b"Connections" && n.k.iter().any(|c| c.name == b"Connect")) { return top; }
    let (mut out, mut objects, mut links, mut settings) = (Vec::new(), Vec::new(), Vec::new(), None);
    for n in top {
        match n.name {
            b"Objects" => objects = n.k,
            b"Connections" => links = n.k,
            b"GlobalSettings" => settings = Some(n),
            _ => out.push(n),
        }
    }
    let (mut ids, mut lifted, mut joins, mut next) = (HashMap::<&[u8], i64>::new(), Vec::new(), Vec::new(), 0i64);
    let (mut mesh_of, mut skins, mut textures, mut materials, mut models) = (HashMap::new(), HashSet::new(), HashSet::new(), HashSet::new(), HashSet::new());
    let join = |a: i64, z: i64, kind: &'static [u8]| node(b"C", vec![P::S(kind), P::I(a), P::I(z)], Vec::new());
    for o in objects {
        if o.name == b"GlobalSettings" { settings = Some(o); continue; }
        let full = s(o.p.first());
        if full.is_empty() { continue; }
        let mut sort = s(o.p.get(1));
        next += 1;
        let id = next;
        ids.insert(full, id);
        let k = match o.name {
            b"Model" => {
                models.insert(id);
                if sort == b"Limb" { sort = b"LimbNode"; }
                let (mut own, mut mesh) = (Vec::new(), Vec::new());
                for mut c in o.k {
                    match c.name {
                        b"Properties60" => own.push(props(c)),
                        b"Vertices" | b"PolygonVertexIndex" => mesh.push(list(c)),
                        b"LayerElementUV" | b"LayerElementMaterial" => {
                            c.k = c.k.into_iter().map(|q| if matches!(q.name, b"UV" | b"UVIndex" | b"Materials") { list(q) } else { q }).collect();
                            mesh.push(c);
                        }
                        _ => {}
                    }
                }
                if mesh.iter().any(|c| c.name == b"Vertices") {
                    next += 1;
                    mesh_of.insert(id, next);
                    lifted.push(node(b"Geometry", vec![P::I(next), P::S(bare(full)), P::S(b"Mesh")], mesh));
                    joins.push(join(next, id, b"OO"));
                }
                own
            }
            b"Material" => { materials.insert(id); only_props(o.k) }
            b"Texture" => { textures.insert(id); o.k }
            b"Deformer" => {
                if sort == b"Skin" { skins.insert(id); }
                o.k.into_iter().map(|c| if matches!(c.name, b"Indexes" | b"Weights") { list(c) } else { c }).collect()
            }
            _ => continue,
        };
        lifted.push(node(o.name, vec![P::I(id), P::S(bare(full)), P::S(sort)], k));
    }
    let pairs: Vec<(&[u8], i64, i64, &[u8])> = links.iter().filter(|c| c.name == b"Connect").filter_map(|c| {
        Some((s(c.p.first()), *ids.get(s(c.p.get(1)))?, *ids.get(s(c.p.get(2)))?, s(c.p.get(3))))
    }).collect();
    let mut worn: HashMap<i64, Vec<i64>> = HashMap::new();
    for (_, a, z, _) in &pairs { if materials.contains(a) && models.contains(z) { worn.entry(*z).or_default().push(*a); } }
    for (kind, a, mut z, on) in pairs {
        // a picture is hung on the model here: it is the colour of its one material
        if textures.contains(&a) && models.contains(&z) {
            if let Some([m]) = worn.get(&z).map(|m| m.as_slice()) { joins.push(node(b"C", vec![P::S(b"OP"), P::I(a), P::I(*m), P::S(b"DiffuseColor")], Vec::new())); }
            continue;
        }
        // a skin is hung on the model too, where a later file hangs it on the mesh
        if skins.contains(&a) { if let Some(g) = mesh_of.get(&z) { z = *g; } }
        let mut p = vec![P::S(if kind == b"OP" { b"OP" } else { b"OO" }), P::I(a), P::I(z)];
        if !on.is_empty() { p.push(P::S(on)); }
        joins.push(node(b"C", p, Vec::new()));
    }
    out.push(node(b"Objects", Vec::new(), lifted));
    out.push(node(b"Connections", Vec::new(), joins));
    if let Some(g) = settings { out.push(node(b"GlobalSettings", Vec::new(), only_props(g.k))); }
    out
}
