//! glTF and GLB: size from accessor bounds through the node tree, triangles, animation length.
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
