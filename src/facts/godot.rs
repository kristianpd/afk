//! Godot text scenes and the mesh resources they point at, and what is shared while many files are read.
use crate::art::{self, Pic};
use super::look;
use super::mat::Mat;
use super::res::{self, Surface};
use super::solid::{Solid, Tri};
use super::{counted, fbx, mul, Bounds, Facts, ID, M};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read;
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
    projects: Mutex<HashMap<PathBuf, Arc<super::unity::Project>>>, roots: Mutex<HashMap<PathBuf, Option<PathBuf>>>,
    solid: Mutex<HashMap<PathBuf, Arc<Vec<Surface>>>>,
    parts: Mutex<HashMap<PathBuf, Option<Arc<(Solid, Vec<fbx::Part>)>>>>,
    worn: Mutex<HashMap<PathBuf, Arc<OnceLock<Option<Arc<super::worn::List>>>>>>,
    names: Mutex<HashMap<PathBuf, Arc<Vec<(String, bool)>>>>,
    /// Where small copies of pictures are kept between runs, by the file's path, size and time.
    small: Option<PathBuf>,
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
        // or a working copy of it, named with words after the shipped one's: `Pack_01_A_Skin_Test`
        let cut = || std::iter::successors(Some(stem.as_str()), |s| Some(s.rsplit_once(['_', '-', ' '])?.0)).skip(1).take_while(|s| s.len() >= 6 && !odd(s)).find_map(at);
        let p = v.first().map(|x| x.1.clone()).or_else(|| if odd(stem) { None } else { cut() });
        self.meant.lock().unwrap_or_else(|e| e.into_inner()).insert(key, p.clone());
        p
    }
    /// A picture a model may use. Of two with one name a PNG comes first, then a TGA, then a JPEG, then any other,
    /// and of one kind the one with the shorter path.
    pub fn add(&mut self, pack: &str, p: PathBuf) {
        let Some(stem) = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()) else { return };
        let rank = |p: &Path| (["png", "tga", "jpg", "jpeg"].iter().position(|e| p.extension().is_some_and(|x| x.eq_ignore_ascii_case(e))).unwrap_or(4), p.as_os_str().len());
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
    /// The meshes of a model file, for a scene that stands it somewhere; many stand the same one.
    fn parts(&self, p: &Path) -> Option<Arc<(Solid, Vec<fbx::Part>)>> {
        if let Some(s) = self.parts.lock().unwrap_or_else(|e| e.into_inner()).get(p) { return s.clone(); }
        let s = std::fs::metadata(p).ok().filter(|m| m.len() < 1 << 29).and_then(|_| std::fs::read(p).ok()).and_then(|b| fbx::parts(&b).ok()).map(Arc::new);
        let mut m = self.parts.lock().unwrap_or_else(|e| e.into_inner());
        if m.len() > 40 { m.clear(); }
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
        cell.get_or_init(|| {
            // a large picture takes most of a second to read; its small copy is kept, the same to the byte
            let at = self.small.as_ref().and_then(|d| Some(d.join(format!("{}.png", file_key(p)?))));
            if let Some(q) = at.as_ref().and_then(|f| std::fs::read(f).ok()).and_then(|b| art::decode(&b)) { return Some(Arc::new(q)); }
            let q = art::points(&get()?, 256);
            if let (Some(f), Some(d)) = (&at, &self.small) { keep(d, f, &art::encode(&q), MOST_SMALL); }
            Some(Arc::new(q))
        }).clone()
    }
    /// Keeps small copies of pictures in `dir` between runs.
    pub fn keep_small(&mut self, dir: PathBuf) { self.small = Some(dir); }
    /// The pictures of a pack models may wear.
    pub fn pack_pictures(&self, pack: &str) -> impl Iterator<Item = &PathBuf> { self.textures.get(pack).into_iter().flat_map(|m| m.values()) }
    /// A folder's names, and which are folders; each folder is listed once.
    fn names(&self, d: &Path) -> Arc<Vec<(String, bool)>> {
        if let Some(v) = self.names.lock().unwrap_or_else(|e| e.into_inner()).get(d) { return v.clone(); }
        let v = Arc::new(crate::dir::list(d).into_iter().map(|e| (e.name, e.dir)).collect::<Vec<_>>());
        let mut m = self.names.lock().unwrap_or_else(|e| e.into_inner());
        if m.len() > 4000 { m.clear(); }
        m.insert(d.to_path_buf(), v.clone());
        v
    }
    /// Every file of a Unity project by its guid.
    pub fn guids(&self, file: &Path) -> Arc<HashMap<String, PathBuf>> { self.project(file).map(|p| p.guid.clone()).unwrap_or_default() }
    /// The file a guid means, in the file's project or a pack unpacked beside it.
    pub fn guid(&self, file: &Path, g: &str) -> Option<PathBuf> { self.project(file)?.file(g).cloned() }
    /// The files of the packs `afk add` unpacked beside this one, by guid: a pack may use what another holds.
    pub fn beside(&self, root: &Path) -> Arc<HashMap<String, PathBuf>> { guids_beside(root) }
    /// The Unity project a file is in.
    pub fn project(&self, file: &Path) -> Option<Arc<super::unity::Project>> {
        let dir = file.parent()?.to_path_buf();
        let known = self.roots.lock().unwrap_or_else(|e| e.into_inner()).get(&dir).cloned();
        let root = match known { Some(r) => r, None => { let r = unity_root(file); self.roots.lock().unwrap_or_else(|e| e.into_inner()).insert(dir, r.clone()); r } }?;
        let mut m = self.projects.lock().unwrap_or_else(|e| e.into_inner());
        // a project takes memory for as long as it is kept
        if !m.contains_key(&root) && m.len() >= 12 { m.clear(); }
        if let Some(p) = m.get(&root) { return Some(p.clone()); }
        drop(m);
        let p = Arc::new(super::unity::Project::new(Arc::new(guids(&root))).near(&root));
        Some(self.projects.lock().unwrap_or_else(|e| e.into_inner()).entry(root).or_insert(p).clone())
    }
}
/// The files of the packs `afk add` unpacked beside `root`, by guid. Kept for the life of the process while the
/// folder of packs holds the same names (its time), so a server reads them once and not each sheet.
pub fn guids_beside(root: &Path) -> Arc<HashMap<String, PathBuf>> {
    type Kept = HashMap<PathBuf, (Option<std::time::SystemTime>, Arc<HashMap<String, PathBuf>>)>;
    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
    let Some(top) = root.ancestors().take(4).find(|a| a.join(PACKAGE).is_file()).and_then(Path::parent) else { return Default::default() };
    let when = std::fs::metadata(top).and_then(|m| m.modified()).ok();
    let mut m = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let m = m.get_or_insert_with(HashMap::new);
    if let Some((t, all)) = m.get(top) { if *t == when && when.is_some() { return all.clone(); } }
    let packs: Vec<PathBuf> = crate::dir::list(top).into_iter().filter(|e| e.dir && !e.name.starts_with('.')).map(|e| top.join(e.name)).collect();
    let read = |d: &PathBuf| if d.join(PACKAGE).is_file() { listed(d).unwrap_or_else(|| noted(d).into_iter().collect()) } else { vec![] };
    // one small file a pack, and over a network each waits its turn: several are read at once
    let each: Vec<Vec<(String, PathBuf)>> = std::thread::scope(|s| {
        let at: Vec<_> = packs.chunks(packs.len().div_ceil(16).max(1)).map(|c| s.spawn(move || c.iter().map(read).collect::<Vec<_>>())).collect();
        at.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    // of two packs with one file the first listed keeps it
    let mut all = HashMap::new();
    for (g, p) in each.into_iter().flatten() { if all.len() < 4_000_000 { all.entry(g).or_insert(p); } }
    let all = Arc::new(all);
    if m.len() >= 4 { m.clear(); }
    m.insert(top.to_path_buf(), (when, all.clone()));
    all
}
/// Past this many small pictures kept, they are all let go.
const MOST_SMALL: usize = 4000;
/// What a file's contents are taken to be by: its path, size and time, and the program reading it. A new afk draws
/// anew.
pub fn file_key(p: &Path) -> Option<String> {
    let m = std::fs::metadata(p).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    let mut s = crate::util::Sum::new();
    s.add(program().as_bytes());
    s.add(format!("\0{}\0{}\0{}.{}", p.display(), m.len(), t.as_secs(), t.subsec_nanos()).as_bytes());
    Some(s.end())
}
/// This program, by its file's size and time: what it draws changes only with it.
pub fn program() -> &'static str {
    static P: OnceLock<String> = OnceLock::new();
    P.get_or_init(|| {
        let m = std::env::current_exe().and_then(std::fs::metadata);
        let t = m.as_ref().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).unwrap_or_default();
        format!("{}\0{}\0{}.{}", env!("CARGO_PKG_VERSION"), m.map(|m| m.len()).unwrap_or(0), t.as_secs(), t.subsec_nanos())
    })
}
/// Writes `b` to `f` in `dir`, a folder of kept copies, emptied once it holds `most`. Never fails: what is not kept
/// is drawn again.
pub fn keep(dir: &Path, f: &Path, b: &[u8], most: usize) {
    if std::fs::create_dir_all(dir).is_err() { return; }
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    // counted now and then, not each time
    if N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 64 == 0 && std::fs::read_dir(dir).map(|d| d.count()).unwrap_or(0) >= most {
        let _ = std::fs::remove_dir_all(dir);
        if std::fs::create_dir_all(dir).is_err() { return; }
    }
    let _ = crate::util::write_atomic(f, b);
}
/// Marks a folder `afk add` made, and lists what is in it by guid.
pub const PACKAGE: &str = ".afk-package";
pub const GUIDS: &str = ".afk-guids";
/// The outermost folder above that Unity keeps a `.meta` file for; where folders lost theirs, the project's `Assets`.
pub fn unity_root(file: &Path) -> Option<PathBuf> {
    let meta = |p: &Path| { let mut s = p.as_os_str().to_owned(); s.push(".meta"); PathBuf::from(s).is_file() };
    file.ancestors().skip(1).take(16).filter(|a| meta(a)).last().and_then(|a| a.parent()).map(|p| p.to_path_buf())
        .or_else(|| file.ancestors().skip(1).take(16).find(|a| meta(file) && a.file_name().is_some_and(|n| n == "Assets")).map(|p| p.to_path_buf()))
        .or_else(|| meta(file).then(|| file.parent().map(|p| p.to_path_buf())).flatten())
}
/// The files under `root` by guid. A package `afk add` unpacked lists them in one file; elsewhere each `.meta` is read.
pub fn guids(root: &Path) -> HashMap<String, PathBuf> {
    if let Some(all) = root.ancestors().take(8).find(|a| a.join(PACKAGE).is_file()).and_then(listed) {
        let under: HashMap<String, PathBuf> = all.into_iter().filter(|x| x.1.starts_with(root)).collect();
        if !under.is_empty() { return under; }
    }
    noted(root)
}
/// What a package's own list says it holds; nothing where there is no list that can be read.
fn listed(pack: &Path) -> Option<Vec<(String, PathBuf)>> {
    let mut t = String::new();
    std::fs::File::open(pack.join(GUIDS)).ok()?.take(64 << 20).read_to_string(&mut t).ok()?;
    let plain = |r: &str| r.split('/').all(|x| !x.is_empty() && x != "." && x != "..");
    Some(t.lines().take(400_000).filter_map(|l| l.split_once('\t')).filter(|x| plain(x.1)).map(|(g, r)| (g.to_ascii_lowercase(), pack.join(r))).collect())
}
/// The same read from the `.meta` beside each file.
fn noted(root: &Path) -> HashMap<String, PathBuf> {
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
    let found = up().find(|a| a.join("project.godot").exists()).or_else(|| up().find(|a| a.join(rel).exists())).or_else(|| up().find(|a| under(a, rel, c).is_some())).map(|p| p.to_path_buf());
    let Some(r) = found else { return dir };
    c.root.lock().unwrap().insert(dir, r.clone());
    r
}

/// The file a scene's `res://` path (without `res://`) names.
pub fn find(scene: &Path, rel: &str, c: &Cache) -> Option<PathBuf> { under(&root(scene, rel, c), rel, c) }
/// The file a `res://` path names under the folder it stands for. A project saved where letter case does not matter
/// may say `Models/Hut.res` of `models/hut.res`; then each folder is searched without case, the same spelling first.
/// None for a path with `..` or one from the top of the disk: nothing outside `root` is named.
pub fn under(root: &Path, rel: &str, c: &Cache) -> Option<PathBuf> {
    if rel.is_empty() || rel.starts_with(['/', '\\']) || rel.split(['/', '\\']).any(|x| x == "..") { return None; }
    let p = root.join(rel);
    if p.is_file() { return Some(p); }
    let parts: Vec<&str> = rel.split('/').filter(|x| !x.is_empty() && *x != ".").collect();
    let mut at = root.to_path_buf();
    for (i, part) in parts.iter().enumerate() {
        let dir = i + 1 < parts.len();
        let names = c.names(&at);
        let low = part.to_lowercase();
        let hit = names.iter().filter(|n| n.1 == dir).map(|n| &n.0).filter(|n| n.to_lowercase() == low).min_by_key(|n| (*n != part, n.as_str()))?;
        at.push(hit);
    }
    at.is_file().then_some(at)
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

fn inner(v: &str) -> Option<&str> { v.starts_with("SubResource").then(|| quoted(v)).flatten() }
/// A material written in the scene itself.
fn within_mat(tags: &[Tag], ext: &HashMap<&str, &str>, id: &str) -> Option<Arc<Mat>> {
    let t = tags.iter().find(|t| t.tag == "sub_resource" && attr(t.head, "id") == Some(id))?;
    let kind = attr(t.head, "type").filter(|k| matches!(*k, "StandardMaterial3D" | "ORMMaterial3D" | "ShaderMaterial"))?;
    Some(Arc::new(super::mat::godot_said(kind, &t.body, &|v| v.starts_with("ExtResource").then(|| quoted(v)).flatten().and_then(|i| ext.get(i)).map(|p| format!("res://{p}")))))
}
/// A mesh written in the scene itself.
fn within(text: &str, tags: &[Tag], ext: &HashMap<&str, &str>, id: &str) -> Option<Arc<Vec<Surface>>> {
    let t = tags.iter().find(|t| t.tag == "sub_resource" && attr(t.head, "id") == Some(id))?;
    let kind = attr(t.head, "type")?;
    if kind != "ArrayMesh" {
        let mut s = res::made(kind, &t.body)?;
        let m = t.body.iter().find(|x| x.0 == "material").map(|x| x.1);
        s.own = m.and_then(inner).and_then(|i| within_mat(tags, ext, i));
        s.mat = m.filter(|v| v.starts_with("ExtResource")).and_then(quoted).and_then(|i| ext.get(i)).map(|p| p.to_string());
        return Some(Arc::new(vec![s]));
    }
    let from = t.head.as_ptr() as usize - text.as_ptr() as usize + t.head.len();
    let mut s = vec![];
    let rest = &text[from..];
    let end = rest.match_indices("\n[").find(|(i, _)| ["sub_resource ", "node ", "resource]", "ext_resource ", "connection ", "editable "].iter().any(|t| rest[i + 2..].starts_with(t))).map_or(rest.len(), |x| x.0);
    for (mut f, m) in res::written(&rest[..end])? {
        f.own = m.and_then(|i| within_mat(tags, ext, &i));
        f.mat = f.mat.and_then(|i| ext.get(i.as_str())).map(|p| p.to_string());
        s.push(f);
    }
    Some(Arc::new(s))
}

/// A name as Godot gives it to a node.
fn as_node(s: &str) -> String { s.chars().map(|c| if matches!(c, '.' | ':' | '@' | '/' | '"' | '%') { '_' } else { c }).collect() }
fn at_key(parent: Option<&str>, name: &str) -> String { match parent { None => ".".into(), Some(".") => name.to_string(), Some(p) => format!("{p}/{name}") } }
/// What a scene says of a piece of a model it stands at `key`.
fn said_of<'a, 'b>(tags: &'b [Tag<'a>], key: &str) -> HashMap<&'a str, &'b Tag<'a>> {
    tags.iter().filter(|t| t.tag == "node" && attr(t.head, "type").is_none() && !t.head.contains("instance=")).filter(|t| attr(t.head, "parent").is_some_and(|p| p == key || p.strip_prefix(key).is_some_and(|r| r.starts_with('/'))))
        .filter_map(|t| Some((attr(t.head, "name")?, t))).collect()
}
/// Which material a model file's import note gives each of its own.
fn tied(fbx: &Path) -> HashMap<String, String> {
    let mut p = fbx.as_os_str().to_owned();
    p.push(".import");
    let t = std::fs::metadata(&p).ok().filter(|m| m.len() < 4 << 20).and_then(|_| std::fs::read_to_string(&p).ok()).unwrap_or_default();
    let mut of = HashMap::new();
    let Some((_, t)) = t.split_once("\"materials\": {") else { return of };
    let mut name = "";
    for l in t.lines().map(str::trim) {
        if l == "}" && name.is_empty() || l == "\"meshes\": {" { break; }
        if let Some(n) = l.strip_suffix(": {") { name = n.trim_matches('"'); }
        // an id in place of a path has the path beside it
        if let Some(v) = l.strip_prefix("\"use_external/path\": ").or_else(|| l.strip_prefix("\"use_external/fallback_path\": ")) { let v = v.trim_matches([',', '"']); if v.starts_with("res://") && !name.is_empty() { of.insert(name.into(), v[6..].into()); } }
    }
    of
}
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
    let file = |p: &str| find(path, p, c);
    let mut own: HashMap<&str, Option<Arc<Vec<Surface>>>> = HashMap::new();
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
        let mesh = get("mesh").unwrap_or("");
        let faces = match id(mesh) { Some(p) => file(p).map(|f| c.surfaces(&f)), None => inner(mesh).and_then(|i| own.entry(i).or_insert_with(|| within(&text, &tags, &ext, i)).clone()) };
        if let Some(faces) = faces {
            for (k, s) in faces.iter().enumerate() {
                let said = get(&format!("surface_material_override/{k}")).or(get("material_override"));
                // one by its file; one that lies in the scene or beside its mesh by where it lies
                let (key, lies) = match said {
                    Some(v) => match (id(v), inner(v)) { (Some(p), _) => (Some(p.to_string()), None), (None, Some(i)) => (Some(format!("{}#{i}", path.display())), within_mat(&tags, &ext, i)), _ => (None, None) },
                    None => match (&s.own, &s.mat) { (Some(m), _) => (Some(format!("{m:?}")), Some(m.clone())), (None, p) => (p.as_ref().map(|m| m.trim_start_matches("res://").to_string()), None) },
                };
                let mat = match key {
                    None => usize::MAX,
                    Some(p) => match mats.get(&p) {
                        Some(n) => *n,
                        None => {
                            let lain = lies.is_some();
                            let mut r = lies.map(|m| (*m).clone()).or_else(|| file(&p).and_then(|f| super::material(&f).ok())).unwrap_or(Mat { base: [0.8, 0.8, 0.8, 1.0], ..Default::default() });
                            if r.name.is_empty() { r.name = if lain { "its own" } else { p.rsplit('/').next().unwrap_or(&p).trim_end_matches(".tres") }.into(); }
                            if let (None, Some(f)) = (&r.base_tex, r.shader.as_deref().and_then(|s| file(s.strip_prefix("res://")?)).filter(|f| f.extension().is_some_and(|x| x == "tres"))) {
                                r.base_tex = std::fs::metadata(&f).ok().filter(|m| m.len() < 4 << 20).and_then(|_| std::fs::read(&f).ok()).and_then(|b| super::mat::shader_picture(&String::from_utf8_lossy(&b)));
                            }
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
            let low = p.to_ascii_lowercase();
            if low.ends_with(".tscn") && depth < 4 { if let Some(f) = file(p) { let _ = whole(&f, c, &m, depth + 1, o, mats); } }
            if let Some((f, all)) = file(p).filter(|_| low.ends_with(".fbx")).and_then(|f| { let all = c.parts(&f)?; Some((f, all)) }) {
                let (said, ties) = (said_of(&tags, at_key(parent, name).as_str()), tied(&f));
                o.rigged |= all.0.rigged;
                if o.joints.is_empty() { o.joints = all.0.joints.clone(); }
                for part in &all.1 {
                    let t = said.get(as_node(&part.name).as_str());
                    let is = |k: &str| t.and_then(|t| t.body.iter().find(|x| x.0 == k)).map(|x| x.1);
                    if is("visible") == Some("false") { continue; }
                    let wears: HashMap<usize, usize> = part.slots.iter().enumerate().map(|(k, s)| {
                        let own = all.0.mats.get(*s);
                        let by = is(&format!("surface_material_override/{k}")).or(is("material_override")).and_then(&id).map(str::to_string).or_else(|| own.and_then(|m| ties.get(&m.name)).cloned());
                        if by.is_none() && own.is_none() { return (*s, usize::MAX); }
                        let key = by.clone().unwrap_or_else(|| format!("{}#{s}", f.display()));
                        (*s, *mats.entry(key).or_insert_with(|| {
                            let mut r = by.as_ref().and_then(|p| file(p)).and_then(|f| super::material(&f).ok()).or_else(|| own.cloned()).unwrap_or(Mat { base: [0.8, 0.8, 0.8, 1.0], ..Default::default() });
                            if let (true, Some(p)) = (r.name.is_empty(), &by) { r.name = p.rsplit('/').next().unwrap_or(p).trim_end_matches(".tres").into(); }
                            o.mats.push(r);
                            o.mats.len() - 1
                        }))
                    }).collect();
                    for t in &part.tris {
                        if o.tris.len() > 2_000_000 { return Ok(()); }
                        let mut p = t.p.map(|q| [0, 1, 2].map(|r| (m[r][0] * q[0] as f64 + m[r][1] * q[1] as f64 + m[r][2] * q[2] as f64 + m[r][3]) as f32));
                        if super::det(&m) < 0.0 { p.swap(1, 2); }
                        if p.iter().flatten().all(|x| x.is_finite()) { o.tris.push(Tri { p, uv: t.uv, mat: wears.get(&t.mat).copied().unwrap_or(usize::MAX) }); }
                    }
                }
            }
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
pub fn beside<N: AsRef<str>>(p: &[(N, [f64; 3])]) -> Option<String> {
    let mut names: Vec<&str> = p.iter().map(|x| x.0.as_ref()).collect();
    names.sort_unstable();
    names.dedup();
    if names.len() < 6 || p.len() < names.len() * 2 || p.len() > 60_000 { return None; }
    let of: Vec<usize> = p.iter().map(|x| names.binary_search(&x.0.as_ref()).unwrap()).collect();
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
    let mut own: HashMap<&str, Option<Arc<Vec<Surface>>>> = HashMap::new();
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
                        if let Some((b, t)) = find(path, p, c).and_then(|f| load_mesh(&f, c)) { o.bb.add_box(&m, &b); o.tris += t; }
                    }
                } else if let Some(i) = get("mesh").filter(|_| !fbx::is_collision(name)).and_then(inner) {
                    for s in own.entry(i).or_insert_with(|| within(&text, &tags, &ext, i)).iter().flat_map(|s| s.iter()) {
                        let mut b = Bounds::empty();
                        for p in &s.p { b.add(&ID, p.map(|x| x as f64)); }
                        if !b.is_empty() { o.bb.add_box(&m, &b); o.tris += s.ix.len() as u32 / 3; }
                    }
                }
                if attr(t.head, "type") == Some("CollisionShape3D") {
                    let kind = get("shape").filter(|v| v.starts_with("SubResource")).and_then(quoted).and_then(|id| sub.get(id)).copied().unwrap_or("mesh");
                    o.cols.push(match kind.trim_end_matches("Shape3D") { "ConvexPolygon" => "convex".into(), "ConcavePolygon" => "mesh".into(), k => k.to_lowercase() });
                }
                if let Some(p) = t.head.split_once("instance=ExtResource(").and_then(|(_, v)| quoted(v)).and_then(|id| ext.get(id)) {
                    let Some(full) = find(path, p, c) else { continue };
                    let low = p.to_ascii_lowercase();
                    if low.ends_with(".tscn") && depth < 4 {
                        if let Ok(k) = scene(&full, c, depth + 1) {
                            o.bb.add_box(&m, &k.bb);
                            o.tris += k.tris;
                            o.cols.extend(k.cols);
                            o.mats.extend(k.mats);
                        }
                    } else if low.ends_with(".fbx") {
                        if let Some(all) = c.parts(&full) {
                            let said = said_of(&tags, &at_key(parent, name));
                            for part in &all.1 {
                                if said.get(as_node(&part.name).as_str()).is_some_and(|t| t.body.iter().any(|x| *x == ("visible", "false"))) { continue; }
                                let mut b = Bounds::empty();
                                for p in part.tris.iter().flat_map(|t| &t.p) { b.add(&ID, p.map(|x| x as f64)); }
                                if !b.is_empty() { o.bb.add_box(&m, &b); o.tris += part.tris.len() as u32; }
                            }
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
    /// A model names the working copy of a picture; the pack ships it under the start of that name.
    #[test]
    fn a_working_copy_finds_the_picture_shipped() {
        let mut c = Cache::default();
        for n in ["Pack_01_A.png", "Pack_01_A_Normal.png", "Rock_01.png"] { c.add("p", PathBuf::from("/x").join(n)); }
        let t = |n: &str| c.texture("p", n).map(|p| p.file_name().unwrap().to_string_lossy().into_owned());
        assert_eq!(t("Pack_01_A_Skin_Test.psd").as_deref(), Some("Pack_01_A.png"));
        assert_eq!(t("Rock_01_old.tga").as_deref(), Some("Rock_01.png"));
        // never a normal map for a colour, never a picture for a part of a name too short to say
        assert_eq!(t("Pack_01_A_Normal_Test.psd"), None);
        assert_eq!(t("Tree_X_Bark"), None);
    }
    /// A package afk unpacked lists its files by guid, so they are found without reading every note: over a network
    /// that is one read in place of thousands. Elsewhere, and where the list is no use, the notes are read.
    #[test]
    fn a_package_is_known_by_its_list() {
        let d = crate::fixture::tmp("listed");
        let put = |rel: &str, b: &str| { let p = d.join(rel); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, b).unwrap(); };
        let (a, b, c) = ("a".repeat(32), "b".repeat(32), "c".repeat(32));
        put("one/.afk-package", "one.unitypackage\n");
        put("one/Assets/X/m.fbx", "m");
        // the note says another guid than the list, which shows which of the two was read
        put("one/Assets/X/m.fbx.meta", &format!("guid: {c}\n"));
        put("one/.afk-guids", &format!("{}\tAssets/X/m.fbx\n{b}\tOther/n.fbx\n{c}\t../out\n{c}\tAssets//out\nnot a line\n", a.to_uppercase()));
        let under = d.join("one/Assets");
        assert_eq!(guids(&under), HashMap::from([(a.clone(), d.join("one/Assets/X/m.fbx"))]));
        // a pack beside it is read from its list, or from its notes where it has none
        put("two/.afk-package", "two.unitypackage\n");
        put("two/Assets/t.mat.meta", &format!("guid: {c}\n"));
        let all = Cache::default().beside(&under);
        assert_eq!((all.get(&a), all.get(&b), all.get(&c)), (Some(&d.join("one/Assets/X/m.fbx")), Some(&d.join("one/Other/n.fbx")), Some(&d.join("two/Assets/t.mat"))));
        // a list that names nothing under the folder, or no list, leaves the notes
        for list in [Some(""), None] {
            match list { Some(l) => put("one/.afk-guids", l), None => std::fs::remove_file(d.join("one/.afk-guids")).unwrap() }
            assert_eq!(guids(&under), HashMap::from([(c.clone(), d.join("one/Assets/X/m.fbx"))]));
        }
    }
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
        let d = crate::fixture::tmp("godot");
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
    fn paths_in_another_letter_case() {
        // saved where case does not matter, read where it does
        for project in [true, false] {
            let d = crate::fixture::tmp(if project { "godot-case" } else { "godot-case-bare" });
            std::fs::create_dir_all(d.join("models")).unwrap();
            std::fs::create_dir_all(d.join("Scenes")).unwrap();
            if project { std::fs::write(d.join("project.godot"), "").unwrap(); }
            std::fs::write(d.join("models/hut.res"), mesh_bytes()).unwrap();
            std::fs::write(d.join("Scenes/Hut.tscn"), "[gd_scene format=3]\n[ext_resource type=\"ArrayMesh\" path=\"res://Models/Hut.res\" id=\"1\"]\n[node name=\"A\" type=\"MeshInstance3D\"]\nmesh = ExtResource(\"1\")\n").unwrap();
            let f = read(&d.join("Scenes/Hut.tscn"), &Cache::default()).unwrap();
            assert_eq!((f.size, f.tris), ([2.0, 3.0, 4.0], 12), "project file: {project}");
            let c = Cache::default();
            // where case does not matter the path as written is the file too
            let low = |p: PathBuf| p.to_string_lossy().to_lowercase();
            assert_eq!(find(&d.join("Scenes/Hut.tscn"), "Models/Hut.res", &c).map(low), Some(low(d.join("models/hut.res"))));
            for bad in ["../models/hut.res", "Models/../models/hut.res", "", "Models"] { assert_eq!(under(&d.join("Scenes"), bad, &c), None, "{bad}"); }
            assert_eq!(under(&d, &d.join("models/hut.res").to_string_lossy(), &c), None, "a path from the top of the disk");
            std::fs::remove_dir_all(&d).unwrap();
        }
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
    /// A scene with its meshes written in it: one square as bytes in base64 or as numbers, a plane, and an empty mesh.
    #[test]
    fn meshes_and_materials_written_in_a_scene() {
        let d = crate::fixture::tmp("within");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("project.godot"), "").unwrap();
        std::fs::write(d.join("glow.tres"), "[gd_resource type=\"VisualShader\" format=3]\n[ext_resource type=\"Texture2D\" path=\"res://sign.png\" id=\"1\"]\n[ext_resource type=\"Texture2D\" path=\"res://sign_normal.png\" id=\"2\"]\n[resource]\n").unwrap();
        std::fs::write(d.join("sign.tres"), "[gd_resource type=\"ShaderMaterial\" format=3]\n[ext_resource type=\"Shader\" path=\"res://glow.tres\" id=\"1\"]\n[resource]\nshader = ExtResource(\"1\")\n").unwrap();
        std::fs::write(d.join("white.tres"), "[gd_resource type=\"StandardMaterial3D\" format=3]\n[resource]\nroughness = 0.5\n").unwrap();
        let v: Vec<u8> = [[0f32, 0.0, 0.0], [3.0, 0.0, 0.0], [3.0, 2.0, 0.0], [0.0, 2.0, 0.0]].iter().flatten().flat_map(|x| x.to_le_bytes()).collect();
        let nums = |b: &[u8]| b.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ");
        let b64 = "AAAAAAAAAAAAAAAAAABAQAAAAAAAAAAAAABAQAAAAEAAAAAAAAAAAAAAAEAAAAAA";
        assert_eq!(crate::util::unbase64(b64).unwrap(), v);
        for bytes in [format!("\"{b64}\""), nums(&v)] {
            let t = format!(r#"[gd_scene format=4]

[ext_resource type="Material" path="res://sign.tres" id="1_a"]
[ext_resource type="Material" path="res://white.tres" id="2_b"]
[ext_resource type="Texture2D" path="res://in.png" id="3_c"]

[sub_resource type="StandardMaterial3D" id="Mat_x"]
albedo_color = Color(0, 0.5, 1, 1)
albedo_texture = ExtResource("3_c")

[sub_resource type="ArrayMesh" id="Mesh_none"]
resource_name = "none"

[sub_resource type="ArrayMesh" id="Mesh_x"]
_surfaces = [{{
"aabb": AABB(0, 0, 0, 3, 2, 0.1),
"format": 34359742465,
"index_count": 6,
"index_data": PackedByteArray({}),
"lods": [0.1, PackedByteArray("AAAA")],
"material": SubResource("Mat_x"),
"primitive": 3,
"vertex_count": 4,
"vertex_data": PackedByteArray({bytes})
}}, {{
"aabb": AABB(0, 0, 0, 3, 2, 0.1),
"format": 34359742465,
"index_data": PackedByteArray({}),
"material": ExtResource("1_a"),
"name": "two",
"primitive": 3,
"vertex_count": 4,
"vertex_data": PackedByteArray({bytes})
}}]

[sub_resource type="PlaneMesh" id="Plane_x"]
size = Vector2(10, 4)

[node name="A" type="MeshInstance3D"]
mesh = SubResource("Mesh_x")

[node name="B" type="MeshInstance3D" parent="."]
transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, -1, 0)
material_override = ExtResource("2_b")
mesh = SubResource("Plane_x")

[node name="C" type="MeshInstance3D" parent="."]
mesh = SubResource("Mesh_none")
"#, nums(&[0, 0, 1, 0, 2, 0, 0, 0, 2, 0, 3, 0]), nums(&[0, 0, 1, 0, 2, 0]));
            let f = d.join("a.tscn");
            std::fs::write(&f, &t).unwrap();
            let c = Cache::default();
            let (a, s) = (read(&f, &c).unwrap(), solid(&f, &c).unwrap());
            assert_eq!((a.size, a.tris, s.tris.len()), ([10.0, 3.0, 4.0], 5, 5));
            assert_eq!(s.mats.iter().map(|m| (m.name.as_str(), m.base_tex.as_deref(), m.base[2], m.sure)).collect::<Vec<_>>(), [("its own", Some("res://in.png"), 1.0, false), ("sign", Some("res://sign.png"), 1.0, false), ("white", None, 1.0, true)]);
            let full = std::fs::read(&f).unwrap();
            for n in (0..full.len()).step_by(7) { std::fs::write(&f, &full[..n]).unwrap(); let _ = (read(&f, &c), solid(&f, &c)); }
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
    /// A scene that places itself is followed four deep and no further; a damaged material it names costs nothing.
    #[test]
    fn scenes_in_scenes_stop_and_damage_is_grey() {
        let d = crate::fixture::tmp("deep");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("project.godot"), "").unwrap();
        std::fs::write(d.join("bad.tres"), b"[gd_reso\xff\x00\x01").unwrap();
        let f = d.join("a.tscn");
        std::fs::write(&f, "[gd_scene format=3]\n[ext_resource type=\"PackedScene\" path=\"res://a.tscn\" id=\"1\"]\n[ext_resource type=\"Material\" path=\"res://bad.tres\" id=\"2\"]\n[sub_resource type=\"PlaneMesh\" id=\"P\"]\n[node name=\"A\" type=\"MeshInstance3D\"]\nmesh = SubResource(\"P\")\nmaterial_override = ExtResource(\"2\")\n[node name=\"B\" parent=\".\" instance=ExtResource(\"1\")]\n").unwrap();
        let c = Cache::default();
        let (a, s) = (read(&f, &c).unwrap(), solid(&f, &c).unwrap());
        // the scene and four below it, two triangles each
        assert_eq!((a.tris, s.tris.len()), (10, 10));
        assert_eq!(s.mats.iter().map(|m| (m.name.as_str(), m.base)).collect::<Vec<_>>(), [("bad", [0.8, 0.8, 0.8, 1.0])]);
        std::fs::remove_dir_all(&d).unwrap();
    }
    /// A scene that stands a model file and says of its pieces what they wear and which are hidden.
    #[test]
    fn a_model_file_dressed_by_a_scene() {
        let d = crate::fixture::tmp("dressed");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("project.godot"), "").unwrap();
        std::fs::write(d.join("box.fbx"), crate::fixture::worn(100.0, 200.0, 300.0, &["paint", "two"])).unwrap();
        std::fs::write(d.join("bare.fbx"), crate::fixture::cube(100.0, 200.0, 300.0, 1.0, true, true)).unwrap();
        std::fs::write(d.join("red.tres"), "[gd_resource type=\"StandardMaterial3D\" format=3]\n[resource]\nalbedo_color = Color(1, 0, 0, 1)\n").unwrap();
        let scene = |name: &str, over: &str| {
            let f = d.join(name);
            std::fs::write(&f, format!("[gd_scene format=3]\n[ext_resource type=\"PackedScene\" path=\"res://box.fbx\" id=\"1\"]\n[ext_resource type=\"Material\" path=\"res://red.tres\" id=\"2\"]\n[node name=\"A\" type=\"Node3D\"]\n[node name=\"rig\" instance=ExtResource(\"1\") parent=\".\"]\n{}{over}", if over.starts_with("transform") { "" } else { "transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 5, 0)\n" })).unwrap();
            let c = Cache::default();
            let a = read(&f, &c).unwrap();
            (a.size, a.tris, solid(&f, &c))
        };
        let worn = |s: &Solid| [0, 5, 6].map(|k| s.mats.get(s.tris[k].mat).map_or("none".to_string(), |m| m.name.clone()));
        let (size, tris, s) = scene("plain.tscn", "");
        let s = s.unwrap();
        assert_eq!((size.map(|x| x.round()), tris, s.tris.len()), ([3.0, 2.0, 2.0], 12, 12));
        assert!(s.tris.iter().flat_map(|t| t.p).all(|p| p[1] >= 4.99), "it stands where the scene puts it");
        assert_eq!(worn(&s), ["paint", "paint", "two"]);
        let on = "[node name=\"Cube\" parent=\"rig/Root\"]\nsurface_material_override/1 = ExtResource(\"2\")\n";
        assert_eq!(worn(&scene("worn.tscn", on).2.unwrap()), ["paint", "paint", "red"]);
        assert_eq!(worn(&scene("cover.tscn", &on.replace("surface_material_override/1", "material_override")).2.unwrap()), ["red", "red", "red"]);
        // turned inside out it still faces out
        let flat = |s: &Solid| { let [a, b, c] = s.tris[0].p; let (u, v) = ([0, 1, 2].map(|k| b[k] - a[k]), [0, 1, 2].map(|k| c[k] - a[k])); [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]].map(|x| x.round()) };
        let (a, b) = (flat(&s), flat(&scene("mirror.tscn", "transform = Transform3D(-1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0)\n").2.unwrap()));
        assert_eq!([-a[0], a[1], a[2]].map(|x| x + 0.0), b.map(|x| x + 0.0));
        // Godot writes a name with a dot as one with an underscore
        let b = std::fs::read(d.join("box.fbx")).unwrap();
        let at = b.windows(9).position(|w| w == b"S\x04\0\0\0Cube").unwrap();
        let mut z = b.clone();
        z[at + 6] = b'.';
        std::fs::write(d.join("box.fbx"), z).unwrap();
        let (_, n, s) = scene("dot.tscn", "[node name=\"C_be\" parent=\"rig/Root\"]\nvisible = false\n");
        assert_eq!((n, s.is_err()), (0, true));
        std::fs::write(d.join("box.fbx"), b).unwrap();
        // one with no material of its own has a surface all the same
        std::fs::rename(d.join("box.fbx"), d.join("kept.fbx")).unwrap();
        std::fs::rename(d.join("bare.fbx"), d.join("box.fbx")).unwrap();
        assert!(scene("bare.tscn", "").2.unwrap().mats.is_empty());
        let s = scene("over.tscn", &on.replace("/1", "/0")).2.unwrap();
        assert!(s.tris.iter().all(|t| s.mats.get(t.mat).is_some_and(|m| m.base == [1.0, 0.0, 0.0, 1.0])) && !s.mats.is_empty(), "{:?}", s.mats);
        std::fs::rename(d.join("kept.fbx"), d.join("box.fbx")).unwrap();
        // one whose name only starts alike is another
        let (_, n, _) = scene("other.tscn", "[node name=\"Cube\" parent=\"rigged\"]\nvisible = false\n");
        assert_eq!(n, 12);
        let (_, n, s) = scene("hidden.tscn", "[node name=\"Cube\" parent=\"rig/Root\"]\nvisible = false\n");
        assert_eq!((n, s.is_err()), (0, true));
        std::fs::write(d.join("box.fbx.import"), "[params]\n_subresources={\n\"materials\": {\n\"paint\": {\n\"use_external/enabled\": true,\n\"use_external/path\": \"res://red.tres\"\n},\n\"two\": {\n\"use_external/fallback_path\": \"res://b.tres\",\n\"use_external/path\": \"uid://abc\"\n}\n},\n\"meshes\": {\n\"three\": {\n\"use_external/path\": \"res://no.tres\"\n}\n}\n}\n").unwrap();
        let mut t: Vec<_> = tied(&d.join("box.fbx")).into_iter().collect();
        t.sort();
        assert_eq!(t, [("paint".into(), "red.tres".into()), ("two".to_string(), "b.tres".to_string())]);
        assert_eq!(worn(&scene("tied.tscn", "").2.unwrap()), ["red", "red", "two"]);
        // what the scene says goes before what the import says
        assert_eq!(worn(&scene("both.tscn", &on.replace("/1", "/0").replace("\"2\"", "\"9\"")).2.unwrap()), ["red", "red", "two"]);
        std::fs::remove_dir_all(&d).unwrap();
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
        let b = beside(&placed(&t)).unwrap();
        let of = |n: &str| b.split(';').find_map(|l| l.strip_prefix(&format!("{n}>"))).unwrap_or("").to_string();
        assert!(of("table").starts_with("chair,"), "{b}");
        assert!(of("tree").starts_with("rock,"), "{b}");
        assert!(!of("table").contains("tree") && of("lamp").contains("table"), "{b}");
        // everything once, in rows: a showroom
        let once: String = t.lines().scan(0, |n, l| { if l.contains("instance=") { *n += 1; } Some(if *n <= 6 { format!("{l}\n") } else { String::new() }) }).collect();
        assert_eq!(beside(&placed(&once)), None);
        for k in 0..t.len() { let _ = beside(&placed(&t[..k])); }
    }
    #[test]
    fn attributes() {
        assert_eq!(attr(r#"uid="uid://x" id="3""#, "id"), Some("3"));
        assert_eq!(attr(r#"type="A" path="res://b c.res""#, "path"), Some("res://b c.res"));
    }
}
