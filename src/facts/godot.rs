//! Godot text scenes and the mesh resources they point at, and what is shared while many files are read.
use crate::art::{self, Pic};
use super::look;
use super::mat::Mat;
use super::res::{self, Surface};
use super::solid::{Solid, Tri};
use super::{counted, fbx, mul, Bounds, Facts, ID, M};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// Meshes and project folders are shared by many scenes; each is worked out once.
#[derive(Default)]
pub struct Cache {
    mesh: Mutex<HashMap<PathBuf, Option<(Bounds, u32)>>>, root: Mutex<HashMap<PathBuf, PathBuf>>,
    /// Textures by pack and lower case name without its ending.
    textures: HashMap<String, BTreeMap<String, PathBuf>>,
    meant: Mutex<HashMap<(String, String), Option<PathBuf>>>,
    pics: Mutex<HashMap<PathBuf, Arc<OnceLock<Option<Arc<Pic>>>>>>,
    guids: Mutex<HashMap<PathBuf, Arc<HashMap<String, PathBuf>>>>,
    solid: Mutex<HashMap<PathBuf, Arc<Vec<Surface>>>>,
    worn: Mutex<HashMap<PathBuf, Arc<OnceLock<Option<Arc<super::worn::List>>>>>>,
}
impl Cache {
    /// The file a model or material means by a texture's name.
    pub fn texture(&self, pack: &str, name: &str) -> Option<PathBuf> {
        let stem = name.rsplit(['/', '\\']).next()?.rsplit_once('.').map_or(name, |x| x.0).to_lowercase();
        let all = self.textures.get(pack)?;
        let at = |s: &str| all.get(s).cloned();
        // packs number their colourings: without a letter the first is meant
        if let Some(p) = at(&stem).or_else(|| at(&format!("{stem}_a"))).or_else(|| at(stem.strip_suffix("_a")?)) { return Some(p); }
        let key = (pack.to_string(), stem);
        if let Some(p) = self.meant.lock().unwrap_or_else(|e| e.into_inner()).get(&key) { return p.clone(); }
        // models often name a working file; the picture shipped has a longer name: `Texture_01` is `PackTexture_01`
        let stem = &key.1;
        let words = |s: &str| crate::util::words(&s.replace("texture", " texture "));
        let w = words(stem);
        let odd = |s: &str| look::role(s).is_some_and(|r| r != "colour");
        let mut v: Vec<(&String, &PathBuf)> = if stem.len() >= 6 && !odd(stem) { all.iter().filter(|(k, _)| k.ends_with(stem.as_str()) && !odd(k)).collect() } else { vec![] };
        if v.is_empty() && stem.len() >= 6 && !odd(stem) { v = all.iter().filter(|(k, _)| { let h = words(k); !odd(k) && w.iter().all(|x| h.contains(x)) }).collect(); }
        v.sort_by_key(|(k, _)| (k.len(), k.to_string()));
        let p = v.first().map(|x| x.1.clone());
        self.meant.lock().unwrap_or_else(|e| e.into_inner()).insert(key, p.clone());
        p
    }
    /// A picture a model may use. Of two with one name a PNG comes first, then the one with the shorter path.
    pub fn add(&mut self, pack: &str, p: PathBuf) {
        let Some(stem) = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()) else { return };
        let rank = |p: &Path| (!p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")), p.as_os_str().len());
        let m = self.textures.entry(pack.to_string()).or_default();
        if m.get(&stem).is_none_or(|o| rank(o) > rank(&p)) { m.insert(stem, p); }
    }
    /// The list of pictures a folder has; each is read once.
    pub fn worn(&self, dir: &Path, get: impl FnOnce() -> Option<super::worn::List>) -> Option<Arc<super::worn::List>> {
        let cell = self.worn.lock().unwrap_or_else(|e| e.into_inner()).entry(dir.to_path_buf()).or_default().clone();
        cell.get_or_init(|| get().map(Arc::new)).clone()
    }
    /// The surfaces of a mesh file. Scenes share them, and one scene often uses one many times.
    fn surfaces(&self, p: &Path) -> Arc<Vec<Surface>> {
        if let Some(s) = self.solid.lock().unwrap_or_else(|e| e.into_inner()).get(p) { return s.clone(); }
        let read = || std::fs::metadata(p).ok().filter(|m| m.len() < 1 << 29).and_then(|_| std::fs::read(p).ok()).and_then(plain).and_then(|b| res::surfaces(&b));
        let s = Arc::new(read().unwrap_or_default());
        let mut m = self.solid.lock().unwrap_or_else(|e| e.into_inner());
        if m.len() > 400 { m.clear(); }
        m.insert(p.to_path_buf(), s.clone());
        s
    }
    /// A small copy of a picture. Models share a few, so each is read once.
    pub fn pic(&self, p: &Path) -> Option<Arc<Pic>> { self.kept(p, || art::load(p).ok()) }
    /// One inside a glTF file.
    pub fn inside(&self, p: &Path, i: usize) -> Option<Arc<Pic>> { self.kept(&p.join(i.to_string()), || art::decode(&super::gltf::image(p, i)?)) }
    fn kept(&self, p: &Path, get: impl FnOnce() -> Option<Pic>) -> Option<Arc<Pic>> {
        let cell = {
            let mut m = self.pics.lock().unwrap_or_else(|e| e.into_inner());
            if m.len() > 600 { m.clear(); }
            m.entry(p.to_path_buf()).or_default().clone()
        };
        cell.get_or_init(|| get().map(|p| Arc::new(art::points(&p, 256)))).clone()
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
/// The outermost folder above that Unity keeps a `.meta` file for; where folders lost theirs, the project's `Assets`.
pub fn unity_root(file: &Path) -> Option<PathBuf> {
    let meta = |p: &Path| { let mut s = p.as_os_str().to_owned(); s.push(".meta"); PathBuf::from(s).is_file() };
    file.ancestors().skip(1).take(16).filter(|a| meta(a)).last().and_then(|a| a.parent()).map(|p| p.to_path_buf())
        .or_else(|| file.ancestors().skip(1).take(16).find(|a| meta(file) && a.file_name().is_some_and(|n| n == "Assets")).map(|p| p.to_path_buf()))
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
    let m = std::fs::read(p).ok().and_then(plain).and_then(|b| {
        let (bb, n) = mesh(&b)?;
        // read in full it is known which of its meshes are drawn
        let t = res::surfaces(&b).map_or(0, |s| s.iter().map(|s| s.ix.len() / 3).sum::<usize>() as u32);
        Some((bb, if t > 0 { t } else { n }))
    });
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

/// The triangles, materials and named pieces of a scene. Meshes are read from the files it points at.
pub fn solid(path: &Path, c: &Cache) -> Result<Solid, String> {
    let (mut o, mut mats) = (Solid::default(), HashMap::new());
    whole(path, c, &ID, 0, &mut o, &mut mats).map_err(|e| e.to_string())?;
    if o.tris.is_empty() { return Err("no mesh that can be read".into()); }
    Ok(o)
}
fn whole(path: &Path, c: &Cache, by: &M, depth: u32, o: &mut Solid, mats: &mut HashMap<String, usize>) -> std::io::Result<()> {
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);
    let tags = tags(&text);
    let ext: HashMap<&str, &str> = tags.iter().filter(|t| t.tag == "ext_resource").filter_map(|t| Some((attr(t.head, "id")?, attr(t.head, "path")?.trim_start_matches("res://")))).collect();
    let file = |p: &str| (!p.split('/').any(|x| x == "..")).then(|| root(path, p, c).join(p));
    let mut at = HashMap::<String, M>::new();
    for t in tags.iter().filter(|t| t.tag == "node") {
        let (name, parent) = (attr(t.head, "name").unwrap_or(""), attr(t.head, "parent"));
        let get = |k: &str| t.body.iter().find(|(n, _)| *n == k).map(|(_, v)| *v);
        let mut m = get("transform").and_then(xform).unwrap_or(ID);
        let key = match parent { None => ".".into(), Some(".") => name.to_string(), Some(p) => format!("{p}/{name}") };
        m = match parent.and_then(|p| at.get(p)) { Some(w) => mul(w, &m), None => mul(by, &m) };
        at.insert(key, m);
        let kind = attr(t.head, "type").unwrap_or("");
        for (k, v) in &t.body { if k.starts_with("bones/") && k.ends_with("/name") { o.joints.push(v.trim_matches(|c| c == '"' || c == '&').to_string()); o.rigged = true; } }
        if get("visible") == Some("false") || fbx::is_collision(name) || fbx::lod(name).unwrap_or(0) > 0 { continue; }
        if matches!(kind, "MeshInstance3D" | "Node3D" | "Marker3D") && o.nodes.len() < 400 { o.nodes.push(name.to_string()); }
        let id = |v: &str| v.starts_with("ExtResource").then(|| quoted(v)).flatten().and_then(|id| ext.get(id)).copied();
        if let Some(f) = get("mesh").and_then(id).and_then(file) {
            for (k, s) in c.surfaces(&f).iter().enumerate() {
                let own = get(&format!("surface_material_override/{k}")).or(get("material_override")).and_then(id);
                let mat = match own.map(String::from).or(s.mat.as_ref().map(|m| m.trim_start_matches("res://").to_string())) {
                    None => usize::MAX,
                    Some(p) => match mats.get(&p) {
                        Some(n) => *n,
                        None => {
                            let mut r = file(&p).and_then(|f| super::material(&f).ok()).unwrap_or(Mat { base: [0.8, 0.8, 0.8, 1.0], ..Default::default() });
                            if r.name.is_empty() { r.name = p.rsplit('/').next().unwrap_or(&p).trim_end_matches(".tres").into(); }
                            o.mats.push(r);
                            mats.insert(p, o.mats.len() - 1);
                            o.mats.len() - 1
                        }
                    },
                };
                // Godot's front is the clockwise side; everywhere else here it is the other
                let turn = super::det(&m) > 0.0;
                for t in s.ix.chunks_exact(3) {
                    if o.tris.len() > 2_000_000 { return Ok(()); }
                    let t = if turn { [t[0] as usize, t[2] as usize, t[1] as usize] } else { [t[0] as usize, t[1] as usize, t[2] as usize] };
                    if t.iter().any(|i| *i >= s.p.len()) { continue; }
                    let p = t.map(|i| { let q = s.p[i].map(|x| x as f64); [0, 1, 2].map(|r| (m[r][0] * q[0] + m[r][1] * q[1] + m[r][2] * q[2] + m[r][3]) as f32) });
                    if p.iter().flatten().all(|x| x.is_finite()) { o.tris.push(Tri { p, uv: t.map(|i| s.uv.get(i).copied().unwrap_or([0.0; 2])), mat }); }
                }
            }
        }
        if let Some(p) = t.head.split_once("instance=ExtResource(").and_then(|(_, v)| quoted(v)).and_then(|id| ext.get(id)) {
            if o.nodes.len() < 400 { o.nodes.push(name.to_string()); }
            if p.to_ascii_lowercase().ends_with(".tscn") && depth < 4 { if let Some(f) = file(p) { let _ = whole(&f, c, &m, depth + 1, o, mats); } }
        }
    }
    Ok(())
}
/// What a scene holds and where: the file name of each scene it places, or of a mesh that lies in it bare.
pub fn placed(text: &str) -> Vec<(&str, [f64; 3])> {
    let tags = tags(text);
    let ext: HashMap<&str, &str> = tags.iter().filter(|t| t.tag == "ext_resource").filter_map(|t| Some((attr(t.head, "id")?, attr(t.head, "path")?))).collect();
    let (mut at, mut out) = (HashMap::<String, M>::new(), vec![]);
    for t in tags.iter().filter(|t| t.tag == "node") {
        let (name, parent) = (attr(t.head, "name").unwrap_or(""), attr(t.head, "parent"));
        let m = t.body.iter().find(|(k, _)| *k == "transform").and_then(|(_, v)| xform(v)).unwrap_or(ID);
        let key = match parent { None => ".".into(), Some(".") => name.to_string(), Some(p) => format!("{p}/{name}") };
        let m = match parent.and_then(|p| at.get(p)) { Some(w) => mul(w, &m), None => m };
        at.insert(key, m);
        let by = t.head.split_once("instance=ExtResource(").map(|x| x.1).or_else(|| t.body.iter().find(|(k, v)| *k == "mesh" && v.starts_with("ExtResource")).map(|x| x.1));
        let Some(p) = by.and_then(quoted).and_then(|id| ext.get(id)) else { continue };
        let file = p.rsplit('/').next().unwrap_or(p);
        if parent.is_some() { out.push((file.rsplit_once('.').map_or(file, |x| x.0), [m[0][3], m[1][3], m[2][3]])); }
    }
    out
}
/// For each thing a scene places, what stands near it more often than chance: `thing>near,near;thing>near`.
/// A showroom, where most things stand once, says nothing.
pub fn beside(text: &str) -> Option<String> {
    let p = placed(text);
    let mut names: Vec<&str> = p.iter().map(|x| x.0).collect();
    names.sort_unstable();
    names.dedup();
    if names.len() < 6 || p.len() < names.len() * 2 || p.len() > 60_000 { return None; }
    let of: Vec<usize> = p.iter().map(|x| names.binary_search(&x.0).unwrap()).collect();
    let mut times = vec![0f64; names.len()];
    for k in &of { times[*k] += 1.0; }
    const NEAR: f64 = 6.0;
    let cell = |q: &[f64; 3]| q.map(|x| (x / NEAR).floor() as i64);
    let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    for (i, x) in p.iter().enumerate() { grid.entry(cell(&x.1)).or_default().push(i); }
    let mut met: HashMap<(usize, usize), f64> = HashMap::new();
    for (i, x) in p.iter().enumerate() {
        let c = cell(&x.1);
        let mut best: Vec<(f64, usize)> = vec![];
        for a in -1..=1 { for b in -1..=1 { for d in -1..=1 {
            for j in grid.get(&[c[0] + a, c[1] + b, c[2] + d]).into_iter().flatten().take(400) {
                if of[*j] == of[i] { continue; }
                let y = &p[*j].1;
                let s: f64 = (0..3).map(|k| (x.1[k] - y[k]).powi(2)).sum();
                if s < NEAR * NEAR { best.push((s, of[*j])); }
            }
        } } }
        best.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut seen = vec![];
        for (_, k) in best { if !seen.contains(&k) { seen.push(k); } if seen.len() == 8 { break; } }
        for k in seen { *met.entry((of[i], k)).or_default() += 1.0; }
    }
    let mut by: Vec<Vec<(f64, usize)>> = vec![vec![]; names.len()];
    // what is everywhere, like floor tiles, counts for less
    for ((a, b), n) in met { if n >= 2.0 || times[a] < 2.0 { by[a].push((n / times[b].sqrt(), b)); } }
    let said: Vec<String> = by.iter_mut().enumerate().filter(|x| !x.1.is_empty()).map(|(a, v)| {
        v.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)));
        format!("{}>{}", names[a], v.iter().take(6).map(|x| names[x.1]).collect::<Vec<_>>().join(","))
    }).collect();
    (!said.is_empty()).then(|| said.join(";").replace(['\t', '\n'], " "))
}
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
        // a mesh read in full: what only casts the shadow does not count
        std::fs::write(d.join("m/a.res"), super::super::res::tests::shadowed(0)).unwrap();
        assert_eq!(read(&d.join("m/a.tscn"), &Cache::default()).unwrap().tris, 2);
        std::fs::write(d.join("m/a.res"), super::super::res::tests::shadowed(9)).unwrap();
        assert_eq!(read(&d.join("m/a.tscn"), &Cache::default()).unwrap().tris, 4);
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
    fn neighbours_in_a_scene() {
        let mut t = String::from("[gd_scene]\n");
        for (i, n) in ["table", "chair", "floor", "lamp", "tree", "rock"].iter().enumerate() { t += &format!("[ext_resource type=\"PackedScene\" path=\"res://x/{n}.tscn\" id=\"{i}\"]\n"); }
        t += "[node name=\"R\" type=\"Node3D\"]\n[node name=\"Room\" type=\"Node3D\" parent=\".\"]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 1000, 0, 0)\n";
        let mut n = 0;
        let mut put = |k: usize, x: f32, room: bool| { n += 1; t += &format!("[node name=\"n{n}\" parent=\"{}\" instance=ExtResource(\"{k}\")]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, {x}, 0, 0)\n", if room { "Room" } else { "." }); };
        for s in 0..4 { let x = s as f32 * 50.0; put(0, x, true); put(1, x + 1.0, true); put(2, x + 2.0, true); put(4, x, false); put(5, x + 1.0, false); put(2, x + 2.0, false); }
        put(3, 0.5, true);
        let b = beside(&t).unwrap();
        let of = |n: &str| b.split(';').find_map(|l| l.strip_prefix(&format!("{n}>"))).unwrap_or("").to_string();
        assert!(of("table").starts_with("chair,"), "{b}");
        assert!(of("tree").starts_with("rock,"), "{b}");
        assert!(!of("table").contains("tree") && of("lamp").contains("table"), "{b}");
        // everything once, in rows: a showroom
        let once: String = t.lines().scan(0, |n, l| { if l.contains("instance=") { *n += 1; } Some(if *n <= 6 { format!("{l}\n") } else { String::new() }) }).collect();
        assert_eq!(beside(&once), None);
        for k in 0..t.len() { let _ = beside(&t[..k]); }
    }
    #[test]
    fn attributes() {
        assert_eq!(attr(r#"uid="uid://x" id="3""#, "id"), Some("3"));
        assert_eq!(attr(r#"type="A" path="res://b c.res""#, "path"), Some("res://b c.res"));
    }
}
