//! glTF and GLB: size from accessor bounds through the node tree, triangles, animation length.
use super::mat;
use super::solid::{Solid, Tri};
use super::{fbx, mul, Bounds, Facts, ID, M};
use crate::util::Json;
use std::path::Path;

pub fn read(path: &Path) -> Result<Facts, String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    parse(&b).ok_or_else(|| "not readable as glTF".into())
}
fn parse(b: &[u8]) -> Option<Facts> {
    let j = if b.starts_with(b"glTF") {
        let n = u32::from_le_bytes(b.get(12..16)?.try_into().ok()?) as usize;
        Json::parse(b.get(20..20usize.checked_add(n)?)?)?
    } else { Json::parse(b)? };
    let (acc, meshes, nodes) = (j.list("accessors"), j.list("meshes"), j.list("nodes"));
    let mut bb = Bounds::empty();
    let (mut tris, mut cols) = (0u32, 0);
    let mut child = vec![false; nodes.len()];
    for n in nodes { for c in n.list("children") { if let Some(x) = c.num().and_then(|c| child.get_mut(c as usize)) { *x = true; } } }
    let mut todo: Vec<(usize, M, u32)> = (0..nodes.len()).filter(|i| !child[*i]).map(|i| (i, ID, 0)).collect();
    while let Some((i, up, depth)) = todo.pop() {
        let Some(n) = nodes.get(i) else { continue };
        let m = mul(&up, &local(n));
        if depth < 60 { for c in n.list("children") { if let Some(c) = c.num() { todo.push((c as usize, m, depth + 1)); } } }
        let Some(mesh) = n.index("mesh").and_then(|k| meshes.get(k)) else { continue };
        let name = n.get("name").and_then(|s| s.str()).unwrap_or("");
        if fbx::is_collision(name) { cols += 1; continue; }
        if fbx::lod(name).unwrap_or(0) > 0 { continue; }
        for p in mesh.list("primitives") {
            let Some(a) = p.get("attributes").and_then(|a| a.index("POSITION")).and_then(|k| acc.get(k)) else { continue };
            let v = |k: &str| { let l = a.list(k); Some([l.first()?.num()?, l.get(1)?.num()?, l.get(2)?.num()?]) };
            if let (Some(lo), Some(hi)) = (v("min"), v("max")) { bb.add_box(&m, &Bounds { lo, hi }); }
            let count = p.index("indices").and_then(|k| acc.get(k)).unwrap_or(a).index("count").unwrap_or(0);
            tris = tris.saturating_add((count / 3) as u32);
        }
    }
    let mut ms = 0f64;
    for an in j.list("animations") {
        for s in an.list("samplers") {
            if let Some(t) = s.index("input").and_then(|k| acc.get(k)).and_then(|a| a.list("max").first()?.num()) { ms = ms.max(t * 1000.0); }
        }
    }
    let tex: Vec<&str> = j.list("images").iter().filter_map(|i| i.get("uri")?.str()).filter(|u| !u.starts_with("data:")).collect();
    Some(Facts { size: bb.size(1.0), tris, ms: ms as u32, colliders: if cols > 0 { format!("{cols} mesh") } else { String::new() }, textures: tex.join(";"), ..Default::default() })
}
/// The drawn triangles, a group a node. A skinned mesh comes as one group.
pub fn mesh(path: &Path) -> Result<Vec<(String, Vec<[[f64; 3]; 3]>)>, String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let g = triangles(&b, path).ok_or("not readable as glTF")?.0;
    Ok(g.into_iter().map(|(n, t)| (n, t.into_iter().map(|t| t.p.map(|p| p.map(|x| x as f64))).collect())).collect())
}
pub fn solid(path: &Path) -> Result<Solid, String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let (g, mats, rigged) = triangles(&b, path).ok_or("not readable as glTF")?;
    let mut o = Solid { tris: g.into_iter().flat_map(|g| g.1).collect(), mats, rigged, ..Default::default() };
    if let Some((j, _)) = split(&b) {
        let joint: std::collections::HashSet<usize> = j.list("skins").iter().flat_map(|s| s.list("joints")).filter_map(|x| x.num()).map(|x| x as usize).collect();
        let name = |x: &Json| x.get("name").and_then(|s| s.str()).unwrap_or("").to_string();
        for (i, n) in j.list("nodes").iter().enumerate().take(5000) { if joint.contains(&i) { o.joints.push(name(n)); } else { o.nodes.push(name(n)); } }
        o.morphs = j.list("meshes").iter().filter_map(|m| m.get("extras")).flat_map(|e| e.list("targetNames")).filter_map(|x| x.str()).map(String::from).collect();
        o.takes = j.list("animations").iter().map(name).collect();
    }
    Ok(o)
}
/// The text of a glTF file, and the binary part that came with it.
fn split(b: &[u8]) -> Option<(Json, &[u8])> {
    if !b.starts_with(b"glTF") { return Some((Json::parse(b)?, &[])); }
    let n = u32::from_le_bytes(b.get(12..16)?.try_into().ok()?) as usize;
    let bin = b.get(20usize.checked_add(n)?.checked_add(8)?..).unwrap_or(&[]);
    Some((Json::parse(b.get(20..20 + n)?)?, bin))
}
/// The files a .gltf names, its buffers and pictures, as it names them: untrusted (`data:` ones are inside it).
pub fn beside(path: &Path) -> Vec<String> {
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gltf")) { return vec![]; }
    if std::fs::metadata(path).map_or(true, |m| m.len() > 64 << 20) { return vec![]; }
    let Some(j) = std::fs::read(path).ok().and_then(|b| Json::parse(&b)) else { return vec![] };
    let mut v: Vec<String> = ["buffers", "images"].iter().flat_map(|k| j.list(k)).filter_map(|x| x.get("uri")?.str()).filter(|u| !u.starts_with("data:")).map(String::from).take(1000).collect();
    v.sort();
    v.dedup();
    v
}
/// An embedded picture's bytes.
pub fn image(path: &Path, i: usize) -> Option<Vec<u8>> {
    let b = std::fs::read(path).ok()?;
    let (j, bin) = split(&b)?;
    let v = j.list("bufferViews").get(j.list("images").get(i)?.index("bufferView")?)?;
    let at = v.index("byteOffset").unwrap_or(0);
    Some(bin.get(at..at.checked_add(v.index("byteLength")?)?)?.to_vec())
}
type Groups = Vec<(String, Vec<Tri>)>;
fn triangles(b: &[u8], path: &Path) -> Option<(Groups, Vec<mat::Mat>, bool)> {
    let (j, bin) = split(b)?;
    let mut bufs: Vec<Vec<u8>> = Vec::new();
    for x in j.list("buffers") {
        bufs.push(match x.get("uri").and_then(|u| u.str()) {
            None => bin.to_vec(),
            // only a plain file beside this one
            Some(u) if !u.contains(':') && !u.contains("..") && !u.starts_with('/') => std::fs::read(path.parent()?.join(u)).ok()?,
            Some(_) => return None,
        });
    }
    // the numbers of one accessor, `k` a row
    let nums = |a: usize, k: usize| -> Option<Vec<f64>> {
        let a = j.list("accessors").get(a)?;
        let v = j.list("bufferViews").get(a.index("bufferView")?)?;
        let d = bufs.get(v.index("buffer").unwrap_or(0))?;
        let (ty, count) = (a.index("componentType")?, a.index("count")?);
        let size = match ty { 5120 | 5121 => 1, 5122 | 5123 => 2, 5125 | 5126 => 4, _ => return None };
        let step = v.index("byteStride").unwrap_or(size * k);
        let at = v.index("byteOffset").unwrap_or(0) + a.index("byteOffset").unwrap_or(0);
        if count.checked_mul(step.max(1))? > d.len().checked_add(step)? { return None; }
        let mut o = Vec::with_capacity(count * k);
        for i in 0..count { for c in 0..k {
            let q = at + i * step + c * size;
            let q = d.get(q..q + size)?;
            o.push(match ty { 5120 => q[0] as i8 as f64, 5121 => q[0] as f64, 5122 => i16::from_le_bytes([q[0], q[1]]) as f64, 5123 => u16::from_le_bytes([q[0], q[1]]) as f64, 5125 => u32::from_le_bytes(q.try_into().ok()?) as f64, _ => f32::from_le_bytes(q.try_into().ok()?) as f64 });
        } }
        Some(o)
    };
    let (meshes, nodes) = (j.list("meshes"), j.list("nodes"));
    let mut child = vec![false; nodes.len()];
    for n in nodes { for c in n.list("children") { if let Some(x) = c.num().and_then(|c| child.get_mut(c as usize)) { *x = true; } } }
    let mut todo: Vec<(usize, M, u32)> = (0..nodes.len()).filter(|i| !child[*i]).map(|i| (i, ID, 0)).collect();
    let mut out = Vec::new();
    while let Some((i, up, depth)) = todo.pop() {
        let Some(n) = nodes.get(i) else { continue };
        let m = mul(&up, &local(n));
        if depth < 60 { for c in n.list("children") { if let Some(c) = c.num() { todo.push((c as usize, m, depth + 1)); } } }
        let Some(mesh) = n.index("mesh").and_then(|k| meshes.get(k)) else { continue };
        let name = n.get("name").and_then(|s| s.str()).unwrap_or("");
        if fbx::is_collision(name) || fbx::lod(name).unwrap_or(0) > 0 { continue; }
        let mut t = Vec::new();
        for p in mesh.list("primitives") {
            if p.index("mode").unwrap_or(4) != 4 { continue; }
            let v = nums(p.get("attributes")?.index("POSITION")?, 3)?;
            let ix: Vec<usize> = match p.index("indices") { Some(a) => nums(a, 1)?.iter().map(|x| *x as usize).collect(), None => (0..v.len() / 3).collect() };
            let uv = p.get("attributes")?.index("TEXCOORD_0").and_then(|a| nums(a, 2)).unwrap_or_default();
            let mat = p.index("material").unwrap_or(usize::MAX);
            for c in ix.chunks_exact(3) {
                if c.iter().any(|k| k.saturating_mul(3) + 2 >= v.len()) { continue; }
                let c = [c[0], c[1], c[2]];
                t.push(Tri { p: c.map(|k| [0, 1, 2].map(|r| (m[r][0] * v[k * 3] + m[r][1] * v[k * 3 + 1] + m[r][2] * v[k * 3 + 2] + m[r][3]) as f32)),
                    uv: c.map(|k| [0, 1].map(|r| uv.get(k * 2 + r).copied().unwrap_or(0.0) as f32)), mat });
            }
        }
        if !t.is_empty() { out.push((name.to_string(), t)); }
    }
    Some((out, mat::from_gltf(&j), !j.list("skins").is_empty()))
}
fn local(n: &Json) -> M {
    let l = |k: &str| n.list(k).iter().filter_map(|x| x.num()).collect::<Vec<f64>>();
    let m = l("matrix");
    if m.len() == 16 { return [0, 1, 2].map(|i| [m[i], m[4 + i], m[8 + i], m[12 + i]]); }
    let (t, q, s) = (l("translation"), l("rotation"), l("scale"));
    let mut o = ID;
    if let [x, y, z, w] = q[..] {
        o = [[1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w), 0.0],
            [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w), 0.0],
            [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y), 0.0]];
    }
    for r in o.iter_mut() { for (i, k) in s.iter().take(3).enumerate() { r[i] *= k; } }
    for (i, k) in t.iter().take(3).enumerate() { o[i][3] = *k; }
    o
}

#[cfg(test)]
mod tests {
    #[test]
    fn size_through_nodes() {
        let j = br#"{"accessors":[{"count":36,"min":[0,0,0],"max":[1,2,3]}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
        "nodes":[{"children":[1],"scale":[2,2,2]},{"mesh":0,"name":"a","translation":[5,0,0]},{"mesh":0,"name":"UCX_a"}]}"#;
        let f = super::parse(j).unwrap();
        assert_eq!((f.size, f.tris, f.colliders.as_str()), ([2.0, 4.0, 6.0], 12, "1 mesh"));
    }
}
