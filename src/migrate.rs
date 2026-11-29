//! A project carried to another engine. What both engines read is copied; materials, model notes and scenes are
//! written anew; what does not cross is counted and named. The project itself is only read.
use crate::convert::{self, find_of, Job, Src, To};
use crate::facts::godot::{self, Cache};
use crate::facts::mat::{self, fl};
use crate::facts::thing::{Built, Is, Lamp, Mesh, Node, Shape};
use crate::facts::unity::{self, Model, Note, Project};
use crate::facts::{self, binary, fbx, look, M};
use crate::exts::{self, ending as ext};
use crate::project::file;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

const FILES: usize = 400_000;

/// Carries `src` to `dest`. The answer says what was done.
pub fn migrate(src: &Path, dest: &Path, to: To, force: bool) -> Result<(Job, String), String> {
    let full = std::fs::canonicalize(src).map_err(|e| format!("{}: {e}", src.display()))?;
    let (mut root, mut temp) = (full.clone(), None);
    if full.is_file() {
        if !full.extension().is_some_and(|e| e.eq_ignore_ascii_case("unitypackage")) { return Err("a project folder or a .unitypackage".into()); }
        let t = Temp::new(dest)?;
        unpack(&full, &t.0)?;
        root = t.0.clone();
        temp = Some(t);
    } else {
        // the folder may not be there yet: where it would be is what counts
        let d = std::env::current_dir().unwrap_or_default().join(dest);
        let near = d.ancestors().find(|a| a.exists()).unwrap_or(&d);
        if d.strip_prefix(near).is_ok_and(|r| r.components().any(|c| c == std::path::Component::ParentDir)) { return Err(format!("{}: no such folder", dest.display())); }
        if std::fs::canonicalize(near).is_ok_and(|d| d.starts_with(&full)) { return Err("DEST is inside the project".into()); }
    }
    let unity = temp.is_some() || (root.join("Assets").is_dir() && root.join("ProjectSettings").is_dir()) || !root.join("project.godot").is_file() && any(&root, 4, &|n| n.ends_with(".meta"));
    let godot = !unity && root.join("project.godot").is_file();
    let from = if unity { "Unity" } else if godot { "Godot" } else { "plain files" };
    if unity && to == To::Unity || godot && to == To::Godot { return Err(format!("it is {from} already, and keeps as it is: copy it")); }
    let base = if unity && root.join("Assets").is_dir() { root.join("Assets") } else { root.clone() };
    let mut job = Job::new(to, dest, force);
    let n = Carry::new(&base, unity, &mut job).all(&root)?;
    let say = if n.is_empty() { "nothing in it is of a kind afk carries".into() } else { n };
    drop(temp);
    Ok((job, format!("from {from}: {say}\n")))
}
/// One prefab or scene of Unity's, and only what it leads to, for Godot. Gives the place its scene is written at. Its
/// scene's root is made `grow` times larger, all that it holds with it; the files it uses are as they were.
pub fn one(file: &Path, job: &mut Job, grow: f64) -> Result<String, String> {
    let root = godot::unity_root(file).ok_or("no .meta file beside it, so what it is made of cannot be found")?;
    let base = if root.join("Assets").is_dir() { root.join("Assets") } else { root.clone() };
    let at = scene_at(&place(&file.strip_prefix(&base).map_err(|_| "outside its project")?.to_string_lossy().replace('\\', "/")));
    let mut c = Carry::new(&base, true, job);
    c.only = Some(file.to_path_buf());
    if grow != 1.0 { c.grow = Some((file.strip_prefix(&base).map_err(|_| "outside its project")?.to_string_lossy().replace('\\', "/"), grow)); }
    c.all(&root).map(|_| at)
}
/// The Godot scene a prefab or scene at this place becomes.
fn scene_at(at: &str) -> String { format!("{}.tscn", at.rsplit_once('.').map_or(at, |x| x.0)) }
/// Unpacks a package into a folder of its own in `into`. A file another pack there has at the same place, byte for byte,
/// is the same file on disk. Gives how many files there are and how many of them are shared.
pub fn keep(pkg: &Path, into: &Path, name: &str, force: bool) -> Result<(usize, usize), String> {
    let io = |e: std::io::Error| format!("{}: {e}", pkg.display());
    const MARK: &str = godot::PACKAGE;
    let at = into.join(name);
    if at.exists() {
        if !force { return Err("already there; --force unpacks it again".into()); }
        if !at.join(MARK).is_file() { return Err(format!("{} was not made by afk add", at.display())); }
    }
    let t = Temp::new(into)?;
    let mut held = unpack(pkg, &t.0)?;
    held.sort();
    let list: String = held.iter().map(|(g, r)| format!("{}\t{r}\n", g.to_ascii_lowercase())).collect();
    std::fs::write(t.0.join(godot::GUIDS), list).map_err(io)?;
    let others: Vec<PathBuf> = crate::dir::list(into).into_iter().filter(|e| e.dir && e.name != name && !e.name.starts_with('.')).map(|e| into.join(e.name)).filter(|p| p.join(MARK).is_file()).collect();
    let (mut todo, mut n, mut shared) = (vec![PathBuf::new()], 0, 0);
    while let Some(d) = todo.pop() {
        let near: Vec<&PathBuf> = others.iter().filter(|o| o.join(&d).is_dir()).collect();
        for e in crate::dir::list(&t.0.join(&d)) {
            let p = d.join(&e.name);
            if e.name.starts_with(".afk") { continue; }
            if e.dir { todo.push(p); continue; }
            n += 1;
            let f = t.0.join(&p);
            let Ok(size) = std::fs::metadata(&f).map(|m| m.len()) else { continue };
            let Some(o) = near.iter().map(|o| o.join(&p)).find(|o| std::fs::symlink_metadata(o).is_ok_and(|m| m.is_file() && m.len() == size) && alike(o, &f)) else { continue };
            // where the disk cannot link, the copy stays
            let l = f.with_extension("afk-link");
            if std::fs::hard_link(&o, &l).is_ok() { if std::fs::rename(&l, &f).is_ok() { shared += 1; } else { let _ = std::fs::remove_file(&l); } }
        }
    }
    if n == 0 { return Err("nothing in the package".into()); }
    std::fs::write(t.0.join(MARK), format!("{}\n", pkg.file_name().unwrap_or_default().to_string_lossy())).map_err(io)?;
    if at.exists() { std::fs::remove_dir_all(&at).map_err(io)?; }
    std::fs::rename(&t.0, &at).map_err(io)?;
    Ok((n, shared))
}
fn alike(a: &Path, b: &Path) -> bool {
    let (Ok(a), Ok(b)) = (std::fs::File::open(a), std::fs::File::open(b)) else { return false };
    let (mut a, mut b) = (std::io::BufReader::with_capacity(1 << 16, a), std::io::BufReader::with_capacity(1 << 16, b));
    use std::io::BufRead;
    loop {
        let (Ok(x), Ok(y)) = (a.fill_buf(), b.fill_buf()) else { return false };
        let n = x.len().min(y.len());
        if n == 0 { return x.len() == y.len(); }
        if x[..n] != y[..n] { return false; }
        a.consume(n);
        b.consume(n);
    }
}
fn any(d: &Path, deep: u32, f: &dyn Fn(&str) -> bool) -> bool {
    let l = crate::dir::list(d);
    l.iter().any(|e| !e.dir && f(&e.name)) || deep > 0 && l.iter().filter(|e| e.dir && !e.name.starts_with('.')).take(40).any(|e| any(&d.join(&e.name), deep - 1, f))
}
/// A folder of ours that is gone when we are.
struct Temp(PathBuf);
impl Temp {
    fn new(dest: &Path) -> Result<Temp, String> {
        let p = dest.join(format!(".afk-unpack-{}", std::process::id()));
        std::fs::create_dir_all(dest).and_then(|_| std::fs::create_dir(&p)).map_err(|e| format!("{}: {e}", p.display()))?;
        Ok(Temp(std::fs::canonicalize(&p).unwrap_or(p)))
    }
}
impl Drop for Temp { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

// ---- a .unitypackage: a gzipped tar of guid/asset, guid/asset.meta and guid/pathname

pub(crate) struct Gz { f: std::fs::File, buf: Vec<u8>, at: usize, end: usize, state: Box<miniz_oxide::inflate::stream::InflateState>, over: bool }
impl Gz {
    pub(crate) fn open(p: &Path) -> Result<Gz, String> {
        let bad = |e: &str| format!("{}: {e}", p.display());
        let mut f = std::fs::File::open(p).map_err(|e| bad(&e.to_string()))?;
        let mut h = [0u8; 10];
        f.read_exact(&mut h).map_err(|e| bad(&e.to_string()))?;
        if h[..3] != [0x1f, 0x8b, 8] { return Err(bad("not a package")); }
        let mut skip = 10u64;
        let mut two = [0u8; 2];
        if h[3] & 4 != 0 { f.read_exact(&mut two).map_err(|e| bad(&e.to_string()))?; skip += 2 + u16::from_le_bytes(two) as u64; }
        for bit in [8, 16] { if h[3] & bit != 0 {
            f.seek(SeekFrom::Start(skip)).map_err(|e| bad(&e.to_string()))?;
            let mut one = [0u8];
            loop { f.read_exact(&mut one).map_err(|e| bad(&e.to_string()))?; skip += 1; if one[0] == 0 { break; } }
        } }
        if h[3] & 2 != 0 { skip += 2; }
        f.seek(SeekFrom::Start(skip)).map_err(|e| bad(&e.to_string()))?;
        Ok(Gz { f, buf: vec![0; 1 << 18], at: 0, end: 0, state: miniz_oxide::inflate::stream::InflateState::new_boxed(miniz_oxide::DataFormat::Raw), over: false })
    }
}
impl Read for Gz {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        use miniz_oxide::{inflate::stream::inflate, MZFlush, MZStatus};
        if out.is_empty() { return Ok(0); }
        let mut dry = 0;
        while !self.over {
            if self.at == self.end { self.end = self.f.read(&mut self.buf)?; self.at = 0; if self.end == 0 { dry += 1; } }
            let r = inflate(&mut self.state, &self.buf[self.at..self.end], out, MZFlush::None);
            self.at += r.bytes_consumed;
            if matches!(r.status, Ok(MZStatus::StreamEnd)) { self.over = true; }
            if r.bytes_written > 0 { return Ok(r.bytes_written); }
            if self.over { break; }
            if dry > 1 || r.status.is_err_and(|e| e != miniz_oxide::MZError::Buf) { return Err(std::io::Error::other("the package is damaged")); }
        }
        Ok(0)
    }
}
fn unpack(p: &Path, into: &Path) -> Result<Vec<(String, String)>, String> {
    let mut z = Gz::open(p)?;
    let io = |e: std::io::Error| format!("{}: {e}", p.display());
    let mut names: HashMap<String, String> = HashMap::new();
    let mut buf = vec![0u8; 1 << 16];
    let (mut total, mut count) = (0u64, 0usize);
    let mut h = [0u8; 512];
    loop {
        match z.read_exact(&mut h) { Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break, r => r.map_err(io)? }
        if h.iter().all(|b| *b == 0) { break; }
        let name = String::from_utf8_lossy(h[..100].split(|b| *b == 0).next().unwrap_or(b"")).into_owned();
        let size = h[124..136].iter().filter(|b| b.is_ascii_digit()).try_fold(0u64, |n, b| n.checked_mul(8)?.checked_add((*b - b'0') as u64)).ok_or("the package is damaged")?;
        total = total.saturating_add(size);
        count += 1;
        if total > 64 << 30 || count > FILES * 4 { return Err(format!("{}: too large", p.display())); }
        let parts: Vec<&str> = name.split('/').filter(|x| !x.is_empty() && *x != ".").collect();
        let want = h[156] == b'0' || h[156] == 0;
        let out = match parts[..] { [g, k] if want && g.len() == 32 && g.bytes().all(|b| b.is_ascii_hexdigit()) && matches!(k, "asset" | "asset.meta" | "pathname") => Some((g, k)), _ => None };
        let mut held = Vec::new();
        let mut f = match out { Some((g, k @ ("asset" | "asset.meta"))) => Some(std::fs::File::create(into.join(format!("{g}.{k}"))).map_err(io)?), _ => None };
        let mut left = size;
        while left > 0 {
            let n = left.min(buf.len() as u64) as usize;
            z.read_exact(&mut buf[..n]).map_err(io)?;
            if let Some(f) = &mut f { f.write_all(&buf[..n]).map_err(io)?; } else if held.len() < 4096 { held.extend(&buf[..n.min(4096)]); }
            left -= n as u64;
        }
        let pad = (512 - size % 512) % 512;
        z.read_exact(&mut buf[..pad as usize]).map_err(io)?;
        if let Some((g, "pathname")) = out { if names.len() < FILES { names.insert(g.into(), String::from_utf8_lossy(&held).lines().next().unwrap_or("").into()); } }
    }
    let mut out = Vec::new();
    for (g, n) in names {
        // every part is made a plain name, so none can lead out of the folder
        let parts: Vec<String> = n.split('/').filter(|x| !x.is_empty() && *x != "." && *x != "..").map(file).collect();
        let (Some(last), true) = (parts.last(), parts.len() < 40) else { continue };
        let dir = parts[..parts.len() - 1].iter().fold(into.to_path_buf(), |d, x| d.join(x));
        std::fs::create_dir_all(&dir).map_err(io)?;
        let a = into.join(format!("{g}.asset"));
        if a.is_file() { std::fs::rename(a, dir.join(last)).map_err(io)?; out.push((g.clone(), parts.join("/"))); }
        let m = into.join(format!("{g}.asset.meta"));
        if m.is_file() { std::fs::rename(m, dir.join(format!("{last}.meta"))).map_err(io)?; }
    }
    Ok(out)
}

/// A model file carried: where it is now, where each of its meshes is saved, and which material file each of its own stands for.
struct Done { at: String, res: Vec<String>, ties: HashMap<String, String>, m: Arc<Model> }

struct Carry<'a> {
    base: &'a Path, unity: bool, job: &'a mut Job, only: Option<PathBuf>, files: Vec<String>, project: Arc<Project>,
    guid: HashMap<String, String>, mats: HashMap<String, String>, stems: HashMap<String, String>,
    fbx: HashMap<String, Rc<Done>>, loose: HashMap<String, String>, scenes: HashMap<String, String>, shapes: HashSet<String>,
    /// the one scene made larger, and by how much
    grow: Option<(String, f64)>,
    other: BTreeMap<String, u32>, done: BTreeMap<&'static str, u32>, cache: Cache,
}
fn dir(p: &str) -> String { p.rsplit_once('/').map(|x| x.0.to_string()).unwrap_or_default() }
fn stem(p: &str) -> &str { let n = p.rsplit('/').next().unwrap_or(p); n.rsplit_once('.').map_or(n, |x| x.0) }
/// The same place under DEST, every part a plain name.
fn place(rel: &str) -> String { rel.split('/').filter(|x| !x.is_empty() && *x != "." && *x != "..").map(file).collect::<Vec<_>>().join("/") }
fn under(d: &str, n: &str) -> String { if d.is_empty() { n.into() } else { format!("{d}/{n}") } }

impl<'a> Carry<'a> {
    fn new(base: &'a Path, unity: bool, job: &'a mut Job) -> Carry<'a> {
        Carry { base, unity, job, only: None, grow: None, files: vec![], guid: HashMap::new(), project: Default::default(), mats: HashMap::new(), stems: HashMap::new(), fbx: HashMap::new(), loose: HashMap::new(), scenes: HashMap::new(), shapes: HashSet::new(), other: BTreeMap::new(), done: BTreeMap::new(), cache: Cache::default() }
    }
    fn count(&mut self, k: &'static str) { *self.done.entry(k).or_default() += 1; }
    fn lost(&mut self, k: impl Into<String>) { *self.other.entry(k.into()).or_default() += 1; }
    fn meta(&self, rel: &str) -> String { std::fs::read_to_string(self.base.join(format!("{rel}.meta"))).unwrap_or_default() }
    fn all(mut self, root: &Path) -> Result<String, String> {
        let mut todo = vec![String::new()];
        while let Some(d) = todo.pop() {
            for e in crate::dir::list(&self.base.join(&d)) {
                let p = under(&d, &e.name);
                if e.name.starts_with('.') { continue; }
                if e.dir { if !(d.is_empty() && matches!(e.name.as_str(), "Library" | "Temp" | "Logs" | "obj" | "UserSettings")) { todo.push(p); } } else if self.files.len() < FILES { self.files.push(p); }
            }
        }
        self.files.sort();
        if self.unity {
            let all = godot::guids(root);
            for (g, p) in &all { if let Ok(r) = p.strip_prefix(self.base) { self.guid.insert(g.clone(), r.to_string_lossy().replace('\\', "/")); } }
            let mut project = Project::new(Arc::new(all));
            // one prefab may be made of what a pack beside it holds: those files are reached from here
            if self.only.is_some() {
                let pack = root.ancestors().take(4).find(|a| a.join(godot::PACKAGE).is_file()).unwrap_or(root);
                let top = pack.parent().unwrap_or(pack);
                let up = self.base.strip_prefix(top).map(|r| r.components().count()).unwrap_or(0);
                for (g, p) in self.cache.beside(root).iter() {
                    if self.guid.contains_key(g) || p.starts_with(pack) { continue; }
                    let Ok(r) = p.strip_prefix(top) else { continue };
                    self.guid.insert(g.clone(), format!("{}{}", "../".repeat(up), r.to_string_lossy().replace('\\', "/")));
                }
                project = project.with(self.cache.beside(root));
            }
            self.project = Arc::new(project);
        }
        if let Some(f) = self.only.take() { self.reach(&f)?; }
        let files = std::mem::take(&mut self.files);
        let is = |p: &str, l: &[&str]| l.contains(&ext(p).as_str());
        let of = |f: &str, c: &str| exts::is(&ext(f), c);
        for f in files.iter().filter(|f| of(f, "picture")) { self.picture(f)?; }
        for f in &files {
            let at = place(f);
            if of(f, "sound") { let p = self.base.join(f); self.job.sound(&p, &at)?; self.count("sounds"); }
            if of(f, "font") { let p = self.base.join(f); self.job.asis(&p, &at)?; self.count("fonts"); }
        }
        // a material afk can read; another engine's binary one is said to be left behind
        let readable = |f: &str| exts::of(&ext(f)).is_some_and(|x| x.class == "material" && x.read);
        for f in files.iter().filter(|f| readable(f)) { self.material(f)?; }
        // a mesh is only saved by itself if a scene asks for it
        let mut asked: HashSet<String> = HashSet::new();
        let mut scenes: Vec<String> = vec![];
        if self.unity && self.job.to == To::Godot {
            for f in files.iter().filter(|f| is(f, &["prefab", "unity"])) {
                let Ok(t) = std::fs::read(self.base.join(f)) else { continue };
                let t = binary::said(&t).unwrap_or_else(|_| String::from_utf8_lossy(&t));
                if !t.contains("--- !u!") { self.lost(format!(".{} saved as binary (set Asset Serialization to Force Text in Unity)", ext(f))); continue; }
                for g in t.match_indices("guid: ").map(|x| &t[x.0 + 6..]).filter_map(|s| s.get(..32)) { if self.guid.get(g).is_some_and(|p| ext(p) == "fbx") { asked.insert(g.into()); } }
                scenes.push(f.clone());
            }
        }
        let back: HashMap<String, String> = self.guid.iter().map(|(g, p)| (p.clone(), g.clone())).collect();
        for f in &files {
            let e = ext(f);
            match e.as_str() {
                "fbx" => { let g = back.get(f).cloned().unwrap_or_default(); let m = asked.contains(&g); self.model(f, &g, m)?; }
                "obj" | "glb" | "gltf" => { self.remade(f)?; }
                "tscn" if !self.unity => { self.remade(f)?; }
                "asset" if self.unity && self.asset(f) => {}
                "prefab" | "unity" if self.unity && self.job.to == To::Godot => {}
                "prefab" | "unity" | "tscn" => self.lost(format!(".{e} (scenes are only carried from Unity to Godot)")),
                _ if matches!(exts::class(&e), Some("picture" | "sound" | "font")) || readable(f) => {}
                "meta" | "import" | "uid" | "godot" | "bin" => {}
                "anim" => self.lost(".anim clips (Unity's own animation; export the take as FBX to carry it)"),
                "cs" | "gd" | "asmdef" => self.lost(format!(".{e} scripts")),
                "uasset" | "umap" => self.lost(format!(".{e} (only Unreal itself can read these; export them from the editor)")),
                "shader" | "shadergraph" | "shadersubgraph" | "gdshader" | "cginc" | "hlsl" => self.lost(format!(".{e} shaders (a material that uses one keeps what its inputs say)")),
                _ => self.lost(if e.is_empty() { "files with no ending".into() } else { format!(".{e}") }),
            }
        }
        for f in &scenes { if let Some(g) = back.get(f) { self.scenes.insert(g.clone(), scene_at(&place(f))); } }
        for f in scenes { if let Err(e) = self.scene(&f) { self.job.left.insert(format!("{f}: {e}")); } }
        // what is said of many is said once
        for set in [&mut self.job.near, &mut self.job.left] {
            let mut by: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for l in set.iter() { if let Some((a, b)) = l.split_once(": ") { by.entry(b.into()).or_default().push(a.into()); } }
            for (b, v) in by.into_iter().filter(|x| x.1.len() > 3) {
                for a in &v { set.remove(&format!("{a}: {b}")); }
                set.insert(format!("{} and {} more: {b}", v[0], v.len() - 1));
            }
        }
        for (k, n) in &self.other { self.job.left.insert(format!("{n} {k}")); }
        Ok(self.done.iter().map(|(k, n)| format!("{n} {k}")).collect::<Vec<_>>().join(", "))
    }
    /// Leaves only the files one leads to. A model's material may be meant by its name alone.
    fn reach(&mut self, f: &Path) -> Result<(), String> {
        let first = f.strip_prefix(self.base).map_err(|_| "outside its project")?.to_string_lossy().replace('\\', "/");
        let mut named: HashMap<String, String> = HashMap::new();
        for f in self.files.iter().filter(|f| ext(f) == "mat") { named.insert(stem(f).to_lowercase(), f.clone()); }
        let (mut todo, mut seen) = (vec![first], HashSet::new());
        while let Some(f) = todo.pop() {
            if !seen.insert(f.clone()) { continue; }
            let full = self.base.join(&f);
            if matches!(ext(&f).as_str(), "prefab" | "unity" | "mat" | "asset") {
                let Ok(b) = std::fs::read(&full) else { continue };
                let t = binary::said(&b).unwrap_or_else(|_| String::from_utf8_lossy(&b));
                todo.extend(unity::guids_in(&t).filter_map(|g| self.guid.get(&g).cloned()));
            }
            if ext(&f) == "fbx" {
                let note = Note::new(&self.meta(&f));
                let ties: HashMap<String, String> = note.ties().into_iter().collect();
                todo.extend(ties.values().filter_map(|g| self.guid.get(g).cloned()));
                for p in std::fs::read(&full).ok().and_then(|b| fbx::pieces(&b).ok()).map(|x| x.0).unwrap_or_default() {
                    todo.extend(p.mats.iter().filter(|m| !ties.contains_key(*m)).filter_map(|m| named.get(&m.to_lowercase()).cloned()));
                }
            }
        }
        let mut kept: Vec<String> = seen.into_iter().filter(|f| f.starts_with("../") || self.files.binary_search(f).is_ok()).collect();
        kept.sort();
        self.files = kept;
        Ok(())
    }
    fn picture(&mut self, f: &str) -> Result<(), String> {
        let meta = if self.unity { self.meta(f) } else { String::new() };
        let has = |k: &str| meta.lines().any(|l| l.trim() == k);
        let named = look::role(stem(f));
        let role = if has("textureType: 1") || named == Some("normal") { "normal" } else if has("textureType: 8") { "sprite" } else if has("sRGBTexture: 0") || meta.is_empty() && matches!(named, Some("roughness" | "metallic" | "occlusion" | "height")) { "data" } else { "colour" };
        self.job.textures = place(&dir(f));
        if self.job.texture(&Src::File(self.base.join(f)), role)?.is_some() { self.count("pictures"); }
        Ok(())
    }
    fn src(&self, from: &Path, t: &str) -> Option<Src> {
        if let Some(g) = t.strip_prefix("guid:") { return self.guid.get(g).map(|p| Src::File(self.base.join(p))).filter(|s| matches!(s, Src::File(p) if p.is_file())); }
        find_of(from, "", t, &self.cache)
    }
    fn surface(&mut self, m: &mat::Mat, at: &str, from: &Path) -> Result<Option<String>, String> {
        let used: HashMap<String, Src> = m.textures().into_iter().filter_map(|(_, t)| Some((t.to_string(), self.src(from, t)?))).collect();
        self.job.materials = place(&dir(at));
        self.job.surface(m, &file(stem(at)), &|t| used.get(t).cloned())
    }
    fn material(&mut self, f: &str) -> Result<(), String> {
        let p = self.base.join(f);
        let Ok(mut m) = facts::material(&p) else { if ext(f) == "tres" { self.lost(".tres that are no materials"); } else { self.job.left.insert(format!("{f}: cannot be read")); } return Ok(()) };
        m.name = stem(f).into();
        m.settle(|t| self.src(&p, t).is_some());
        let at = match self.job.to {
            To::Gltf => {
                let used: HashMap<String, Src> = m.textures().into_iter().filter_map(|(_, t)| Some((t.to_string(), self.src(&p, t)?))).collect();
                self.job.square(&m, &place(&format!("{}.glb", f.rsplit_once('.').map_or(f, |x| x.0))), &|t| used.get(t).cloned())?;
                None
            }
            _ => self.surface(&m, f, &p)?,
        };
        self.count("materials");
        if let Some(at) = at {
            self.stems.insert(stem(f).to_lowercase(), at.clone());
            if let Some(g) = self.meta(f).lines().find_map(|l| l.strip_prefix("guid:")) { self.mats.insert(g.trim().to_ascii_lowercase(), at); }
        }
        Ok(())
    }
    /// Meshes saved by Unity itself, if that is what an .asset holds.
    fn asset(&mut self, f: &str) -> bool {
        let Some(g) = self.meta(f).lines().find_map(|l| l.strip_prefix("guid:")).map(|g| g.trim().to_ascii_lowercase()) else { return false };
        let Some(l) = self.project.loose(&g) else { return false };
        let at = place(f);
        self.loose.insert(g.clone(), at.rsplit_once('.').map_or(at.clone(), |x| x.0.into()));
        if self.job.to != To::Godot { for i in 0..l.len() { self.loose_obj(&g, i); } }
        self.count("loose meshes");
        true
    }
    /// The place of a loose mesh, written out when a scene first shows it.
    fn loose_obj(&mut self, g: &str, i: usize) -> Option<String> {
        let (l, at) = (self.project.loose(g)?, self.loose.get(g)?);
        let at = format!("{at}{}.obj", if l.len() == 1 { String::new() } else { format!(".{i}") });
        if !self.job.wrote.iter().any(|w| w.ends_with(&at)) { self.job.write(&at, l[i].1.obj().as_bytes()).ok()?; }
        Some(at)
    }
    fn remade(&mut self, f: &str) -> Result<(), String> {
        let at = place(f);
        self.job.textures = place(&under(&dir(f), "Textures"));
        self.job.materials = place(&under(&dir(f), "Materials"));
        match self.job.model(&self.base.join(f), at.rsplit_once('.').map_or(&at, |x| x.0), "", &self.cache) { Ok(_) => self.count("models"), Err(e) => { if ext(f) == "tscn" { self.lost(".tscn with no model in them"); } else { self.job.left.insert(format!("{f}: {e}")); } } }
        Ok(())
    }
    fn model(&mut self, f: &str, guid: &str, save: bool) -> Result<(), String> {
        let at = place(f);
        let from = self.base.join(f);
        let b = match std::fs::read(&from) { Ok(b) => b, Err(e) => { self.job.left.insert(format!("{f}: {e}")); return Ok(()) } };
        if self.job.to == To::Gltf { return self.remade(f); }
        let meta = if self.unity { self.meta(f) } else { String::new() };
        let note = Note::new(&meta);
        let (pieces, ..) = fbx::pieces(&b).unwrap_or_default();
        // which of the project's materials each of the file's stands for: as its note says, else by name
        let mut ties: HashMap<String, String> = HashMap::new();
        for (n, g) in note.ties() { if let Some(a) = self.mats.get(&g) { ties.insert(n, a.clone()); } }
        let used: HashSet<String> = pieces.iter().flat_map(|p| p.mats.iter().cloned()).filter(|n| !n.is_empty()).collect();
        for n in &used { if !ties.contains_key(n) { if let Some(a) = self.stems.get(&n.to_lowercase()) { ties.insert(n.clone(), a.clone()); } } }
        if !note.has("materialImportMode: 0") && !note.has("importMaterials: 0") && used.iter().any(|n| !ties.contains_key(n)) {
            self.job.textures = place(&dir(f));
            for m in fbx::solid(&b).unwrap_or_default().mats { if used.contains(&m.name) && !ties.contains_key(&m.name) { if let Some(a) = self.surface(&m, f, &from)? { ties.insert(m.name.clone(), a); } } }
        }
        let name = |p: &fbx::Piece| if p.mesh.is_empty() { p.path.last().cloned().unwrap_or_default() } else { p.mesh.clone() };
        let mut res = Vec::new();
        let mut seen = HashSet::new();
        let base = at.rsplit_once('.').map_or(at.as_str(), |x| x.0).to_string();
        for p in &pieces {
            let n = name(p);
            let r = if pieces.len() == 1 { format!("{base}.mesh.res") } else { format!("{base}.{}.mesh.res", file(&n)) };
            // Godot knows a mesh by the name it would give a node
            let n = unity::node(&n);
            if save && !name(p).is_empty() && !p.skinned && seen.insert(n.clone()) && self.job.to == To::Godot { self.job.meshes.push((n, r.clone())); }
            res.push(r);
        }
        let mut list: Vec<(String, String)> = ties.iter().map(|(a, b)| (a.clone(), b.clone())).collect();
        list.sort();
        self.job.tied(&b, &at, &list)?;
        self.count("models");
        if !save { return Ok(()); }
        if let Some(m) = self.project.model(guid) { self.fbx.insert(guid.into(), Rc::new(Done { at, res, ties, m })); }
        Ok(())
    }
    /// A prefab or scene of Unity's as a Godot scene.
    fn scene(&mut self, f: &str) -> Result<(), String> {
        let t = self.project.clone().thing(&self.base.join(f))?;
        for (k, n) in &t.lost { *self.other.entry(k.clone()).or_default() += n; }
        for k in &t.near { self.job.near.insert((*k).into()); }
        let grow = self.grow.as_ref().filter(|g| g.0 == f).map_or(1.0, |g| g.1);
        let mut w = Writer { c: self, ext: vec![], subs: vec![], text: String::new(), grow };
        for n in &t.thing.nodes { w.node(n); }
        let (ext, subs, text) = (w.ext, w.subs, w.text);
        let at = scene_at(&place(f));
        let head: String = ext.iter().map(|(p, kind, id)| format!("[ext_resource type=\"{kind}\" path=\"{}\" id=\"{id}\"]\n", quoted(&self.job.res(p)))).collect();
        self.job.write(&at, format!("[gd_scene format=3]\n\n{head}\n{}{text}", subs.concat()).as_bytes())?;
        self.count(if self::ext(f) == "unity" { "scenes" } else { "prefabs" });
        Ok(())
    }
    /// The shape of a mesh, kept once beside its model.
    fn shape(&mut self, m: &Mesh, convex: bool) -> Option<String> {
        let kind = if convex { "hull" } else { "trimesh" };
        match m {
            Mesh::Loose(g, i) => { let l = self.project.loose(g)?; let at = format!("{}.{i}.{kind}.tres", self.loose.get(g)?); self.shaped(at, &l[*i].1.tris(), 1.0, convex).ok()? }
            Mesh::Piece(g, i) => {
                let d = self.fbx.get(g).cloned()?;
                // its points as Unity's mesh holds them, which is what the node is stood for
                let (a, b) = (&d.m.pieces[*i].rest, &d.m.pieces[*i].held);
                let moved = |m: &M, q: [f32; 3]| [0, 1, 2].map(|r| (m[r][0] * q[0] as f64 + m[r][1] * q[1] as f64 + m[r][2] * q[2] as f64 + m[r][3]) as f32);
                let tris: Vec<[[f32; 3]; 3]> = d.m.pieces[*i].tris.iter().map(|t| t.map(|q| moved(a, moved(b, q)))).collect();
                self.shaped(format!("{}.{kind}.tres", d.res[*i].trim_end_matches(".mesh.res")), &tris, d.m.k, convex).ok()?
            }
            Mesh::Built(_) => None,
        }
    }
    fn shaped(&mut self, at: String, tris: &[[[f32; 3]; 3]], k: f64, convex: bool) -> Result<Option<String>, String> {
        if tris.is_empty() { return Ok(None); }
        if self.shapes.contains(&at) { return Ok(Some(at)); }
        self.shapes.insert(at.clone());
        if self.job.dest.join(&at).exists() && !self.job.force { return Ok(Some(at)); }
        let mut seen = HashSet::new();
        let pts: Vec<[f32; 3]> = tris.iter().flatten().copied().filter(|v| !convex || seen.insert(v.map(f32::to_bits))).collect();
        let n: Vec<String> = pts.iter().flatten().map(|x| fl(*x * k as f32)).collect();
        let (kind, key) = if convex { ("ConvexPolygonShape3D", "points") } else { ("ConcavePolygonShape3D", "data") };
        self.job.write(&at, format!("[gd_resource type=\"{kind}\" format=3]\n\n[resource]\n{key} = PackedVector3Array({})\n", n.join(", ")).as_bytes())?;
        Ok(Some(at))
    }
}
fn text_of(m: &M) -> String {
    let f = |x: f64| fl(x as f32);
    let mut v: Vec<String> = m.iter().flat_map(|r| r[..3].iter().map(|x| if x.abs() < 1e-5 && *x != 0.0 { format!("{x:e}") } else { f(*x) })).collect();
    v.extend(m.iter().map(|r| f(r[3])));
    format!("Transform3D({})", v.join(", "))
}
fn quoted(s: &str) -> String { s.replace('\\', "\\\\").replace('"', "\\\"").replace(['\n', '\r'], " ") }
/// Godot looks the other way along z.
const BACK: &str = "transform = Transform3D(-1, 0, 0, 0, 1, 0, 0, 0, -1, 0, 0, 0)\n";
/// Writes a thing as a Godot scene, a node after another.
struct Writer<'a, 'b> { c: &'a mut Carry<'b>, ext: Vec<(String, &'static str, usize)>, subs: Vec<String>, text: String, grow: f64 }
impl Writer<'_, '_> {
    fn res(&mut self, p: &str, kind: &'static str) -> String {
        let id = match self.ext.iter().find(|e| e.0 == p) { Some(e) => e.2, None => { self.ext.push((p.into(), kind, self.ext.len() + 1)); self.ext.len() } };
        format!("ExtResource(\"{id}\")")
    }
    fn sub(&mut self, kind: &str, body: &str) -> String {
        let id = self.subs.len() + 1;
        self.subs.push(format!("[sub_resource type=\"{kind}\" id=\"s{id}\"]\n{body}\n"));
        format!("SubResource(\"s{id}\")")
    }
    /// Materials that are not the ones the model brings.
    fn over(&mut self, mats: &[String], of: Option<(&Done, usize)>) -> String {
        let mut o = String::new();
        for (i, m) in mats.iter().enumerate().take(64) {
            let Some(at) = self.c.mats.get(m).cloned() else { continue };
            if of.is_some_and(|(d, k)| d.m.pieces[k].mats.get(i).and_then(|n| d.ties.get(n)) == Some(&at)) { continue; }
            let _ = writeln!(o, "surface_material_override/{i} = {}", self.res(&at, "Material"));
        }
        o
    }
    fn mesh(&mut self, mesh: &Mesh, mats: &[String]) -> Option<String> {
        let (m, of) = match mesh {
            Mesh::Built(b) => { let (k, body) = match b { Built::Box => ("BoxMesh", ""), Built::Ball => ("SphereMesh", ""), Built::Capsule => ("CapsuleMesh", ""), Built::Cylinder => ("CylinderMesh", ""), Built::Plane => ("PlaneMesh", "size = Vector2(10, 10)\n") }; (self.sub(k, body), None) }
            Mesh::Loose(g, i) => { let at = self.c.loose_obj(g, *i)?; (self.res(&at, "ArrayMesh"), None) }
            Mesh::Piece(g, i) => { let d = self.c.fbx.get(g).cloned()?; (self.res(&d.res[*i], "ArrayMesh"), Some((d, *i))) }
        };
        Some(format!("mesh = {m}\n{}", self.over(mats, of.as_ref().map(|(d, i)| (&**d, *i)))))
    }
    fn node(&mut self, n: &Node) {
        let f = |v: f64| fl(v as f32);
        let (mut what, mut body) = (" type=\"Node3D\"".to_string(), String::new());
        match &n.is {
            Is::Empty => {}
            Is::Mesh { mesh, mats } => if let Some(b) = self.mesh(mesh, mats) { what = " type=\"MeshInstance3D\"".into(); body = b; },
            Is::Body { area } => what = format!(" type=\"{}\"", if *area { "Area3D" } else { "StaticBody3D" }),
            Is::Shape { shape, off } => {
                let s = match shape {
                    Shape::Box(s) => self.sub("BoxShape3D", &format!("size = Vector3({}, {}, {})\n", f(s[0]), f(s[1]), f(s[2]))),
                    Shape::Ball(r) => self.sub("SphereShape3D", &format!("radius = {}\n", f(*r))),
                    Shape::Capsule(r, h) => self.sub("CapsuleShape3D", &format!("radius = {}\nheight = {}\n", f(*r), f(*h))),
                    Shape::Of(m, convex) => { let Some(at) = self.c.shape(m, *convex) else { return }; self.res(&at, "Shape3D") }
                };
                what = " type=\"CollisionShape3D\"".into();
                body = format!("shape = {s}\n{}", if *off { "disabled = true\n" } else { "" });
            }
            Is::Lamp { lamp, color: c, power, shadow, range, angle } => {
                what = format!(" type=\"{}\"", match lamp { Lamp::Spot => "SpotLight3D", Lamp::Sun => "DirectionalLight3D", Lamp::Point => "OmniLight3D" });
                body = format!("{BACK}light_color = Color({}, {}, {}, 1)\nlight_energy = {}\n", f(c[0]), f(c[1]), f(c[2]), f(*power));
                if *shadow { body += "shadow_enabled = true\n"; }
                let r = f(*range);
                match lamp { Lamp::Spot => { let _ = writeln!(body, "spot_range = {r}\nspot_angle = {}", f(angle / 2.0)); } Lamp::Point => { let _ = writeln!(body, "omni_range = {r}"); } Lamp::Sun => {} }
            }
            Is::Camera { angle } => { what = " type=\"Camera3D\"".into(); body = format!("{BACK}fov = {}\n", f(*angle)); }
            Is::Held { what: k, model, mats } => {
                let Some(at) = (if *model { self.c.fbx.get(k).map(|d| d.at.clone()) } else { self.c.scenes.get(k).cloned() }) else { return };
                what = format!(" instance={}", self.res(&at, "PackedScene"));
                if !model { body = self.over(mats, None); }
            }
            Is::Within { mats, of } => {
                let d = of.as_ref().and_then(|(g, i)| Some((self.c.fbx.get(g).cloned()?, *i)));
                what = String::new();
                body = self.over(mats, d.as_ref().map(|(d, i)| (&**d, *i)));
                if body.is_empty() && n.at.is_none() && n.on.is_none() { return; }
            }
        }
        let _ = writeln!(self.text, "\n[node name=\"{}\"{what}{}]", quoted(&n.name), n.up.as_ref().map_or(String::new(), |p| format!(" parent=\"{}\"", quoted(p))));
        // the root made larger takes all below it along
        let at = if n.up.is_none() && self.grow != 1.0 { let k = self.grow; Some(n.at.unwrap_or(facts::ID).map(|r| r.map(|x| x * k))) } else { n.at };
        if let Some(m) = &at { let _ = writeln!(self.text, "transform = {}", text_of(m)); }
        if let Some(on) = n.on { let _ = writeln!(self.text, "visible = {on}"); }
        self.text += &body;
    }
}
pub fn to(s: &str) -> Result<To, String> { convert::to(s).map_err(|e| e.replace("--for", "--to")) }
