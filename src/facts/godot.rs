//! Godot text scenes and the mesh resources they point at, and what is shared while many files are read.
use crate::art::{self, Pic};
use super::{counted, fbx, mul, Bounds, Facts, ID, M};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// Meshes and project folders are shared by many scenes; each is worked out once.
#[derive(Default)]
pub struct Cache {
    mesh: Mutex<HashMap<PathBuf, Option<(Bounds, u32)>>>, root: Mutex<HashMap<PathBuf, PathBuf>>,
    /// Textures by pack and lower case name without its ending.
    pub textures: HashMap<(String, String), PathBuf>,
    pics: Mutex<HashMap<PathBuf, Arc<OnceLock<Option<Arc<Pic>>>>>>,
    guids: Mutex<HashMap<PathBuf, Arc<HashMap<String, PathBuf>>>>,
}
impl Cache {
    /// The file a model or material means by a texture's name.
    pub fn texture(&self, pack: &str, name: &str) -> Option<PathBuf> {
        let stem = name.rsplit(['/', '\\']).next()?.rsplit_once('.').map_or(name, |x| x.0).to_lowercase();
        let at = |s: &str| self.textures.get(&(pack.to_string(), s.to_string())).cloned();
        // packs number their colourings: without a letter the first is meant
        at(&stem).or_else(|| at(&format!("{stem}_a"))).or_else(|| at(stem.strip_suffix("_a")?))
    }
    /// A small copy of a picture. Models share a few, so each is read once.
    pub fn pic(&self, p: &Path) -> Option<Arc<Pic>> {
        let cell = {
            let mut m = self.pics.lock().unwrap_or_else(|e| e.into_inner());
            if m.len() > 600 { m.clear(); }
            m.entry(p.to_path_buf()).or_default().clone()
        };
        cell.get_or_init(|| art::load(p).ok().map(|p| Arc::new(art::points(&p, 256)))).clone()
    }
    /// Every file of a Unity project by its guid.
    pub fn guids(&self, file: &Path) -> Arc<HashMap<String, PathBuf>> {
        let Some(root) = unity_root(file) else { return Default::default() };
        if let Some(g) = self.guids.lock().unwrap_or_else(|e| e.into_inner()).get(&root) { return g.clone(); }
        let g = Arc::new(guids(&root));
        self.guids.lock().unwrap_or_else(|e| e.into_inner()).insert(root, g.clone());
        g
    }
}
/// The outermost folder above that Unity keeps a `.meta` file for.
pub fn unity_root(file: &Path) -> Option<PathBuf> {
    let meta = |p: &Path| { let mut s = p.as_os_str().to_owned(); s.push(".meta"); PathBuf::from(s).is_file() };
    file.ancestors().skip(1).take(16).filter(|a| meta(a)).last().and_then(|a| a.parent()).map(|p| p.to_path_buf())
        .or_else(|| meta(file).then(|| file.parent().map(|p| p.to_path_buf())).flatten())
}
pub fn guids(root: &Path) -> HashMap<String, PathBuf> {
    let (mut out, mut todo, mut left) = (HashMap::new(), vec![root.to_path_buf()], 400_000u32);
    while let Some(d) = todo.pop() {
        for e in crate::dir::list(&d) {
            left = left.saturating_sub(1);
            if left == 0 { return out; }
            if e.dir { if !e.name.starts_with('.') && e.name != "Library" && e.name != "Temp" { todo.push(d.join(&e.name)); } continue; }
            let Some(of) = e.name.strip_suffix(".meta") else { continue };
            if e.size > 1 << 20 { continue; }
            let t = std::fs::read(d.join(&e.name)).unwrap_or_default();
            let t = String::from_utf8_lossy(&t[..t.len().min(400)]).into_owned();
            if let Some(g) = t.lines().find_map(|l| l.strip_prefix("guid:")) { out.insert(g.trim().to_ascii_lowercase(), d.join(of)); }
        }
    }
    out
}

/// The folder `res://` stands for: the nearest one above with a project file, else the first where the path exists.
pub fn root(scene: &Path, rel: &str, c: &Cache) -> PathBuf {
    let dir = scene.parent().unwrap_or(Path::new("")).to_path_buf();
    if let Some(r) = c.root.lock().unwrap().get(&dir) { return r.clone(); }
    let up = || dir.ancestors().take(12);
    let found = up().find(|a| a.join("project.godot").exists()).or_else(|| up().find(|a| a.join(rel).exists())).map(|p| p.to_path_buf());
    let Some(r) = found else { return dir };
    c.root.lock().unwrap().insert(dir, r.clone());
    r
}

/// A compressed or plain resource file as plain bytes.
pub fn plain(b: Vec<u8>) -> Option<Vec<u8>> {
    if !b.starts_with(b"RSCC") { return Some(b); }
    let u = |o: usize| Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?) as usize);
    let (mode, block, total) = (u(4)?, u(8)?, u(12)?);
    if block == 0 || total > 1 << 30 { return None; }
    let n = total.div_ceil(block).max(1);
    let (mut at, mut out) = (16 + 4 * n, Vec::with_capacity(total));
    for i in 0..n {
        let len = u(16 + 4 * i)?;
        let c = b.get(at..at.checked_add(len)?)?;
        at += len;
        match mode {
            2 => {
                use std::io::Read;
                ruzstd::decoding::StreamingDecoder::new(c).ok()?.take(block as u64).read_to_end(&mut out).ok()?;
            }
            1 => out.extend(miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(c, block).ok()?),
            // gzip: a fixed ten byte header, then the same stream
            3 => out.extend(miniz_oxide::inflate::decompress_to_vec_with_limit(c.get(10..)?, block).ok()?),
            _ => return None,
        }
    }
    Some(out)
}

/// Bounds and triangles of every surface in a mesh resource, found by key instead of decoding the format.
pub fn mesh(b: &[u8]) -> Option<(Bounds, u32)> {
    let f = |o: usize| Some(f32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?) as f64);
    let int = |o: usize| Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?));
    let (mut bb, mut tris, mut verts) = (Bounds::empty(), 0u32, 0u32);
    for i in keys(b, b"aabb\0") {
        for o in [i + 5, (i + 5).next_multiple_of(4), i + 8] {
            let v: Option<Vec<f64>> = (0..6).map(|k| f(o + 4 + 4 * k)).collect();
            let Some(v) = v else { continue };
            let ok = v.iter().all(|x| x.is_finite() && x.abs() < 1e5) && v[3..].iter().all(|x| *x >= 0.0) && v[3..].iter().any(|x| *x > 1e-4);
            if ok {
                bb.add(&ID, [v[0], v[1], v[2]]);
                bb.add(&ID, [v[0] + v[3], v[1] + v[4], v[2] + v[5]]);
                break;
            }
        }
    }
    for (key, sum) in [(&b"index_count\0"[..], &mut tris), (&b"vertex_count\0"[..], &mut verts)] {
        for i in keys(b, key) {
            let o = i + key.len();
            for o in [o, o.next_multiple_of(4)] {
                if int(o) == Some(3) { *sum = sum.saturating_add(int(o + 4).filter(|n| *n < 1 << 26).unwrap_or(0)); break; }
            }
        }
    }
    if bb.is_empty() { return None; }
    Some((bb, if tris > 0 { tris / 3 } else { verts / 3 }))
}
fn keys<'a>(b: &'a [u8], k: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    b.windows(k.len()).enumerate().filter(move |(_, w)| *w == k).map(|(i, _)| i)
}
fn load_mesh(p: &Path, c: &Cache) -> Option<(Bounds, u32)> {
    if let Some(m) = c.mesh.lock().unwrap().get(p) { return *m; }
    let m = std::fs::read(p).ok().and_then(plain).and_then(|b| mesh(&b));
    c.mesh.lock().unwrap().insert(p.to_path_buf(), m);
    m
}

/// One `[tag key="v" ...]` line and the `key = value` lines after it.
pub struct Tag<'a> { pub tag: &'a str, pub head: &'a str, pub body: Vec<(&'a str, &'a str)> }
pub fn tags(t: &str) -> Vec<Tag<'_>> {
    let mut out: Vec<Tag> = Vec::new();
    for l in t.lines() {
        // long arrays run over many lines that start with a digit, a quote or a bracket pair; only tags matter here
        if l.starts_with('[') && l.ends_with(']') && l.as_bytes().get(1).is_some_and(|c| c.is_ascii_lowercase()) {
            let inner = &l[1..l.len() - 1];
            let (tag, head) = inner.split_once(' ').unwrap_or((inner, ""));
            out.push(Tag { tag, head, body: vec![] });
        } else if let (Some(o), Some((k, v))) = (out.last_mut(), l.split_once(" = ")) { o.body.push((k, v)); }
    }
    out
}
pub fn attr<'a>(head: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("{key}=\"");
    let mut from = 0;
    loop {
        let i = from + head[from..].find(&pat)?;
        if i == 0 || head.as_bytes()[i - 1] == b' ' {
            let s = &head[i + pat.len()..];
            return s.find('"').map(|e| &s[..e]);
        }
        from = i + 1;
    }
}
fn quoted(v: &str) -> Option<&str> { v.split('"').nth(1) }

struct Out { bb: Bounds, tris: u32, cols: Vec<String>, mats: BTreeSet<String> }
pub fn read(path: &Path, c: &Cache) -> Result<Facts, String> {
    let o = scene(path, c, 0).map_err(|e| e.to_string())?;
    Ok(Facts { size: o.bb.size(1.0), tris: o.tris, colliders: counted(&o.cols), textures: o.mats.into_iter().collect::<Vec<_>>().join(";"), ..Default::default() })
}
fn scene(path: &Path, c: &Cache, depth: u32) -> std::io::Result<Out> {
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);
    let (mut ext, mut sub, mut at) = (HashMap::new(), HashMap::new(), HashMap::<String, M>::new());
    let mut o = Out { bb: Bounds::empty(), tris: 0, cols: vec![], mats: BTreeSet::new() };
    let tags = tags(&text);
    for t in &tags {
        match t.tag {
            "ext_resource" => if let (Some(id), Some(p)) = (attr(t.head, "id"), attr(t.head, "path")) {
                let p = p.trim_start_matches("res://");
                if attr(t.head, "type").is_some_and(|k| k.contains("Material")) { o.mats.insert(p.rsplit('/').next().unwrap_or(p).to_string()); }
                ext.insert(id, p);
            },
            "sub_resource" => if let (Some(id), Some(ty)) = (attr(t.head, "id"), attr(t.head, "type")) { sub.insert(id, ty); },
            "node" => {
                let (name, parent) = (attr(t.head, "name").unwrap_or(""), attr(t.head, "parent"));
                let get = |k: &str| t.body.iter().find(|(n, _)| *n == k).map(|(_, v)| *v);
                let mut m = get("transform").and_then(xform).unwrap_or(ID);
                let key = match parent { None => ".".into(), Some(".") => name.to_string(), Some(p) => format!("{p}/{name}") };
                if let Some(w) = parent.and_then(|p| at.get(p)) { m = mul(w, &m); }
                at.insert(key, m);
                if get("visible") == Some("false") { continue; }
                if let Some(v) = get("mesh").filter(|v| v.starts_with("ExtResource") && !fbx::is_collision(name)) {
                    if let Some(p) = quoted(v).and_then(|id| ext.get(id)) {
                        if let Some((b, t)) = load_mesh(&root(path, p, c).join(p), c) { o.bb.add_box(&m, &b); o.tris += t; }
                    }
                }
                if attr(t.head, "type") == Some("CollisionShape3D") {
                    let kind = get("shape").filter(|v| v.starts_with("SubResource")).and_then(quoted).and_then(|id| sub.get(id)).copied().unwrap_or("mesh");
                    o.cols.push(match kind.trim_end_matches("Shape3D") { "ConvexPolygon" => "convex".into(), "ConcavePolygon" => "mesh".into(), k => k.to_lowercase() });
                }
                if let Some(p) = t.head.split_once("instance=ExtResource(").and_then(|(_, v)| quoted(v)).and_then(|id| ext.get(id)) {
                    let full = root(path, p, c).join(p);
                    let low = p.to_ascii_lowercase();
                    if low.ends_with(".tscn") && depth < 4 {
                        if let Ok(k) = scene(&full, c, depth + 1) {
                            o.bb.add_box(&m, &k.bb);
                            o.tris += k.tris;
                            o.cols.extend(k.cols);
                            o.mats.extend(k.mats);
                        }
                    } else if low.ends_with(".fbx") {
                        if let Some(f) = std::fs::read(&full).ok().and_then(|b| fbx::read(&b).ok()) {
                            let h = [0, 1, 2].map(|i| f.size[i] as f64);
                            o.bb.add_box(&m, &Bounds { lo: [-h[0] / 2.0, 0.0, -h[2] / 2.0], hi: [h[0] / 2.0, h[1], h[2] / 2.0] });
                            o.tris += f.tris;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Ok(o)
}
fn xform(v: &str) -> Option<M> {
    let n: Vec<f64> = v.strip_prefix("Transform3D(")?.trim_end_matches(')').split(',').filter_map(|x| x.trim().parse().ok()).collect();
    if n.len() != 12 { return None; }
    Some([[n[0], n[1], n[2], n[9]], [n[3], n[4], n[5], n[10]], [n[6], n[7], n[8], n[11]]])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mesh_bytes() -> Vec<u8> {
        let mut b = b"RSRC....aabb\0\0\0\0".to_vec();
        b.extend(16u32.to_le_bytes());
        for f in [-1f32, 0.0, -2.0, 2.0, 3.0, 4.0] { b.extend(f.to_le_bytes()); }
        b.extend(b"index_count\0");
        b.extend(3u32.to_le_bytes());
        b.extend(36u32.to_le_bytes());
        b
    }
    #[test]
    fn scene_size_and_colliders() {
        let d = std::env::temp_dir().join(format!("afk-godot-{}", std::process::id()));
        std::fs::create_dir_all(d.join("m")).unwrap();
        std::fs::write(d.join("project.godot"), "").unwrap();
        std::fs::write(d.join("m/a.res"), mesh_bytes()).unwrap();
        std::fs::write(d.join("m/a.tscn"), r#"[gd_scene format=3]
[ext_resource type="ArrayMesh" path="res://m/a.res" id="1_x"]
[sub_resource type="BoxShape3D" id="Box_1"]
[node name="A" type="Node3D"]
[node name="Group" type="Node3D" parent="."]
transform = Transform3D(1, 0, 0, 0, 5, 0, 0, 0, 1, 0, 0, 0)
[node name="Mesh" type="MeshInstance3D" parent="Group"]
transform = Transform3D(2, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0)
mesh = ExtResource("1_x")
[node name="Body" type="StaticBody3D" parent="."]
[node name="Shape" type="CollisionShape3D" parent="Body"]
shape = SubResource("Box_1")
"#).unwrap();
        let f = read(&d.join("m/a.tscn"), &Cache::default()).unwrap();
        assert_eq!((f.size, f.tris, f.colliders.as_str()), ([4.0, 15.0, 4.0], 12, "1 box"));
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn unpacks_compressed_resources() {
        let raw = mesh_bytes();
        let gz = |d: &[u8]| { let mut v = vec![0u8; 10]; v.extend(miniz_oxide::deflate::compress_to_vec(d, 6)); v };
        for mode in [1u32, 2, 3] {
            let pack = |d: &[u8]| match mode {
                1 => miniz_oxide::deflate::compress_to_vec_zlib(d, 6),
                2 => ruzstd::encoding::compress_to_vec(d, ruzstd::encoding::CompressionLevel::Fastest),
                _ => gz(d),
            };
            let parts: Vec<Vec<u8>> = raw.chunks(32).map(pack).collect();
            let mut b = b"RSCC".to_vec();
            for x in [mode, 32, raw.len() as u32] { b.extend(x.to_le_bytes()); }
            for p in &parts { b.extend((p.len() as u32).to_le_bytes()); }
            for p in &parts { b.extend(p); }
            assert_eq!(plain(b).as_deref(), Some(&raw[..]), "mode {mode}");
        }
    }
    #[test]
    fn damage_never_panics() {
        for b in [&b"RSCC"[..], b"RSCC\x02\0\0\0\0\x10\0\0\xff\xff\0\0\x05\0\0\0abcde"] { let _ = plain(b.to_vec()); }
        let b = mesh_bytes();
        for n in 0..b.len() { let _ = mesh(&b[..n]); }
    }
    #[test]
    fn attributes() {
        assert_eq!(attr(r#"uid="uid://x" id="3""#, "id"), Some("3"));
        assert_eq!(attr(r#"type="A" path="res://b c.res""#, "path"), Some("res://b c.res"));
    }
}
