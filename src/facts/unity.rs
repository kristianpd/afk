//! Unity's prefabs, scenes and models, read as it would show them: each comes out as a `Thing`.
use super::{binary, fbx};
use super::godot::Cache;
use super::mat::{self, Mat};
use super::solid::{Solid, Tri};
use super::thing::{Built, Is, Key, Lamp, Mesh as Of, Node, Shape, Thing};
use super::{counted, Bounds, det, mul, Facts, ID, M};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// Unity's number for something in a model file: XXH64 of what it is and its name.
pub fn xxh(b: &[u8]) -> i64 {
    const P: [u64; 5] = [11400714785074694791, 14029467366897019727, 1609587929392839161, 9650029242287828579, 2870177450012600261];
    let rd = |a: u64, i: u64| a.wrapping_add(i.wrapping_mul(P[1])).rotate_left(31).wrapping_mul(P[0]);
    let u8s = |b: &[u8]| u64::from_le_bytes(b.try_into().unwrap());
    let mut p = b;
    let mut h = if b.len() >= 32 {
        let mut v = [P[0].wrapping_add(P[1]), P[1], 0, 0u64.wrapping_sub(P[0])];
        while p.len() >= 32 { for (k, x) in v.iter_mut().enumerate() { *x = rd(*x, u8s(&p[k * 8..k * 8 + 8])); } p = &p[32..]; }
        let mut h = v[0].rotate_left(1).wrapping_add(v[1].rotate_left(7)).wrapping_add(v[2].rotate_left(12)).wrapping_add(v[3].rotate_left(18));
        for x in v { h = (h ^ rd(0, x)).wrapping_mul(P[0]).wrapping_add(P[3]); }
        h
    } else { P[4] };
    h = h.wrapping_add(b.len() as u64);
    while p.len() >= 8 { h = (h ^ rd(0, u8s(&p[..8]))).rotate_left(27).wrapping_mul(P[0]).wrapping_add(P[3]); p = &p[8..]; }
    if p.len() >= 4 { h = (h ^ (u32::from_le_bytes(p[..4].try_into().unwrap()) as u64).wrapping_mul(P[0])).rotate_left(23).wrapping_mul(P[1]).wrapping_add(P[2]); p = &p[4..]; }
    for x in p { h = (h ^ (*x as u64).wrapping_mul(P[4])).rotate_left(11).wrapping_mul(P[0]); }
    h ^= h >> 33; h = h.wrapping_mul(P[1]); h ^= h >> 29; h = h.wrapping_mul(P[2]); h ^= h >> 32;
    h as i64
}
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Ref { pub id: i64, pub guid: String }
pub fn rf(v: &str) -> Ref { Ref { id: v.split_once("fileID:").and_then(|x| x.1.trim_start().split(|c: char| c != '-' && !c.is_ascii_digit()).next()?.parse().ok()).unwrap_or(0), guid: mat::guid(v).unwrap_or_default() } }
pub struct Doc { pub class: u32, pub id: i64, pub stripped: bool, pub text: Vec<String> }
/// The parts of a Unity text file. A line its writer broke inside braces is put together again.
pub fn docs(t: &str) -> Vec<Doc> {
    let mut out: Vec<Doc> = Vec::new();
    for l in t.lines() {
        if let Some(h) = l.strip_prefix("--- !u!") {
            let mut w = h.split(' ');
            let class = w.next().and_then(|x| x.parse().ok()).unwrap_or(0);
            let id = w.next().and_then(|x| x.strip_prefix('&')?.parse().ok()).unwrap_or(0);
            out.push(Doc { class, id, stripped: w.next() == Some("stripped"), text: vec![] });
            continue;
        }
        let Some(d) = out.last_mut() else { continue };
        match d.text.last_mut() {
            Some(p) if p.len() < 4096 && p.matches('{').count() > p.matches('}').count() => { p.push(' '); p.push_str(l.trim()); }
            _ => d.text.push(l.into()),
        }
    }
    out
}
impl Doc {
    pub fn get(&self, k: &str) -> Option<&str> { self.text.iter().find_map(|l| l.trim_start().strip_prefix(k)?.strip_prefix(':').map(str::trim)) }
    pub fn num(&self, k: &str, or: f64) -> f64 { self.get(k).and_then(|v| v.parse().ok()).filter(|x: &f64| x.is_finite()).unwrap_or(or) }
    pub fn rf(&self, k: &str) -> Ref { self.get(k).map(rf).unwrap_or_default() }
    /// What older writers call by another name.
    pub fn older(&self, k: &str, was: &str) -> Ref { self.rf(if self.get(k).is_some() { k } else { was }) }
    pub fn xyz<const N: usize>(&self, k: &str, or: [f64; N]) -> [f64; N] { self.get(k).map_or(or, |v| flow(v, or)) }
    /// The `- ` lines under a key.
    pub fn list(&self, k: &str) -> Vec<&str> {
        let Some(i) = self.text.iter().position(|l| l.trim_start().strip_prefix(k).is_some_and(|r| r.trim_end() == ":")) else { return vec![] };
        self.text[i + 1..].iter().map(|l| l.trim_start()).map_while(|l| l.strip_prefix("- ")).collect()
    }
}
pub fn flow<const N: usize>(v: &str, or: [f64; N]) -> [f64; N] {
    let mut o = or;
    for (x, s) in o.iter_mut().zip(v.split(',')) { if let Some(n) = s.split_once(':').and_then(|q| q.1.trim_matches(['}', ' ']).parse::<f64>().ok()).filter(|n| n.is_finite()) { *x = n; } }
    o
}
/// Place, turn and scale as Unity holds them.
#[derive(Clone, Copy, Debug)]
pub struct Trs { pub p: [f64; 3], pub q: [f64; 4], pub s: [f64; 3] }
impl Default for Trs { fn default() -> Trs { Trs { p: [0.0; 3], q: [0.0, 0.0, 0.0, 1.0], s: [1.0; 3] } } }
impl Trs {
    pub fn of(d: &Doc) -> Trs { let o = Trs::default(); Trs { p: d.xyz("m_LocalPosition", o.p), q: d.xyz("m_LocalRotation", o.q), s: d.xyz("m_LocalScale", o.s) } }
    /// Mirrored along x, which is how Unity's left-handed space lies in everyone else's.
    pub fn m(&self) -> M {
        let l = self.q.iter().map(|x| x * x).sum::<f64>().sqrt();
        let [x, y, z, w] = if l > 1e-9 { [self.q[0] / l, -self.q[1] / l, -self.q[2] / l, self.q[3] / l] } else { [0.0, 0.0, 0.0, 1.0] };
        let r = [[1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)], [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)], [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)]];
        let p = [-self.p[0], self.p[1], self.p[2]];
        std::array::from_fn(|i| [r[i][0] * self.s[0], r[i][1] * self.s[1], r[i][2] * self.s[2], p[i]])
    }
    /// One value of a list of changes.
    pub fn set(&mut self, k: &str, v: f64) -> bool {
        let Some((a, c)) = k.rsplit_once('.') else { return false };
        let Some(i) = ["x", "y", "z", "w"].iter().position(|x| *x == c) else { return false };
        let t = match a { "m_LocalPosition" => self.p.get_mut(i), "m_LocalRotation" => self.q.get_mut(i), "m_LocalScale" => self.s.get_mut(i), _ => None };
        match t { Some(t) if v.is_finite() => { *t = v; true } _ => false }
    }
}
pub fn is_id(m: &M) -> bool { m.iter().flatten().zip(crate::facts::ID.iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-6) }
/// Every file a text points at.
pub fn guids_in(t: &str) -> impl Iterator<Item = String> + '_ {
    t.match_indices("guid: ").filter_map(|x| t.get(x.0 + 6..x.0 + 38)).filter(|g| g.bytes().all(|b| b.is_ascii_hexdigit())).map(|g| g.to_ascii_lowercase())
}
/// A name every engine takes for a node.
pub fn node(s: &str) -> String { let t: String = s.chars().map(|c| if c.is_control() || matches!(c, '.' | ':' | '@' | '/' | '"' | '%' | '\\') { '_' } else { c }).collect(); if t.trim().is_empty() { "Node".into() } else { t } }
const ROOT_T: i64 = -8679921383154817045;
const ROOT_GO: i64 = 919132149155446097;

/// A mesh Unity wrote out as text. Its points are mirrored as everything is.
#[derive(Default, Clone)]
pub struct Mesh { pos: Vec<[f32; 3]>, normal: Vec<[f32; 3]>, uv: Vec<[f32; 2]>, parts: Vec<Vec<u32>> }
fn hex(s: &str) -> Option<Vec<u8>> {
    let b = s.trim().as_bytes();
    if b.len() % 2 != 0 { return None; }
    let d = |c: u8| (c as char).to_digit(16).map(|x| x as u8);
    b.chunks(2).map(|c| Some(d(c[0])? << 4 | d(c[1])?)).collect()
}
fn half(h: u16) -> f32 {
    let (s, e, m) = (if h >> 15 == 1 { -1.0 } else { 1.0 }, (h >> 10 & 31) as i32, (h & 1023) as f32);
    s * match e { 0 => m * 2f32.powi(-24), 31 => 0.0, _ => (1.0 + m / 1024.0) * 2f32.powi(e - 15) }
}
impl Mesh {
    fn read(d: &Doc) -> Option<Mesh> {
        let n: usize = d.get("m_VertexCount")?.parse().ok().filter(|n| *n > 0 && *n < 5_000_000)?;
        let data = hex(d.get("_typelessdata")?)?;
        let idx = hex(d.get("m_IndexBuffer")?)?;
        let wide = d.get("m_IndexFormat") == Some("1");
        let idx: Vec<u32> = if wide { idx.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect() } else { idx.chunks_exact(2).map(|c| u16::from_le_bytes(c.try_into().unwrap()) as u32).collect() };
        // what each point holds, and where
        let i = d.text.iter().position(|l| l.trim() == "m_Channels:")?;
        let mut ch: Vec<[usize; 4]> = Vec::new();
        for l in d.text[i + 1..].iter().map(|l| l.trim()) {
            let (k, v) = l.trim_start_matches("- ").split_once(':')?;
            let Ok(v) = v.trim().parse::<usize>() else { break };
            match k { "stream" => ch.push([v, 0, 0, 0]), "offset" => ch.last_mut()?[1] = v, "format" => ch.last_mut()?[2] = v, "dimension" => ch.last_mut()?[3] = v & 15, _ => break }
        }
        let wide_of = |f: usize| match f { 0 | 10 | 11 => 4, 1 | 4 | 5 | 8 | 9 => 2, _ => 1 };
        let mut at = [0usize; 4];
        let mut stride = [0usize; 4];
        for c in &ch { if c[0] < 4 && c[3] > 0 { stride[c[0]] = stride[c[0]].max(c[1].checked_add(c[3] * wide_of(c[2]))?); } }
        for s in stride.iter_mut() { *s = s.checked_add(3)? / 4 * 4; }
        for k in 1..4 { at[k] = (at[k - 1].checked_add(stride[k - 1].checked_mul(n)?)? + 15) / 16 * 16; }
        let take = |c: usize, dim: usize| -> Option<Vec<Vec<f32>>> {
            let c = ch.get(c).filter(|c| c[0] < 4 && c[3] >= dim && c[2] < 2)?;
            (0..n).map(|v| (0..dim).map(|k| {
                let o = at[c[0]] + v * stride[c[0]] + c[1] + k * wide_of(c[2]);
                let x = if c[2] == 0 { f32::from_le_bytes(data.get(o..o + 4)?.try_into().ok()?) } else { half(u16::from_le_bytes(data.get(o..o + 2)?.try_into().ok()?)) };
                Some(if x.is_finite() { x } else { 0.0 })
            }).collect()).collect()
        };
        let three = |v: Vec<Vec<f32>>| v.into_iter().map(|p| [-p[0], p[1], p[2]]).collect();
        let mut m = Mesh { pos: three(take(0, 3)?), normal: take(1, 3).map(three).unwrap_or_default(), uv: take(4, 2).unwrap_or_default().into_iter().map(|p| [p[0], p[1]]).collect(), parts: vec![] };
        let w = if wide { 4 } else { 2 };
        let (mut first, mut count, mut base, mut kind) = (0, 0, 0u32, 0);
        for l in &d.text {
            let l = l.trim().trim_start_matches("- ");
            let num = || l.rsplit(' ').next()?.parse::<usize>().ok();
            if l.starts_with("firstByte:") { first = num()? / w; } else if l.starts_with("indexCount:") { count = num()?; } else if l.starts_with("topology:") { kind = num()?; } else if l.starts_with("baseVertex:") { base = num()? as u32; }
            else if l.starts_with("firstVertex:") && kind == 0 {
                let p: Vec<u32> = idx.get(first..first.checked_add(count)?)?.iter().map(|i| i.wrapping_add(base)).collect();
                if p.iter().any(|i| *i as usize >= n) { return None; }
                m.parts.push(p);
            }
        }
        Some(m)
    }
    pub fn tris(&self) -> Vec<[[f32; 3]; 3]> { self.parts.iter().flat_map(|p| p.chunks_exact(3)).map(|t| [self.pos[t[0] as usize], self.pos[t[2] as usize], self.pos[t[1] as usize]]).collect() }
    /// As a plain mesh file every engine reads.
    pub fn obj(&self) -> String {
        let mut o = String::new();
        for p in &self.pos { let _ = writeln!(o, "v {} {} {}", p[0], p[1], p[2]); }
        for p in &self.uv { let _ = writeln!(o, "vt {} {}", p[0], p[1]); }
        for p in &self.normal { let _ = writeln!(o, "vn {} {} {}", p[0], p[1], p[2]); }
        let c = |i: u32| { let i = i + 1; match (self.uv.is_empty(), self.normal.is_empty()) { (true, true) => format!("{i}"), (false, true) => format!("{i}/{i}"), (true, false) => format!("{i}//{i}"), _ => format!("{i}/{i}/{i}") } };
        for (k, p) in self.parts.iter().enumerate() {
            let _ = writeln!(o, "usemtl part_{k}");
            for t in p.chunks_exact(3) { let _ = writeln!(o, "f {} {} {}", c(t[0]), c(t[2]), c(t[1])); }
        }
        o
    }
}

/// What a model's note in the project says.
pub struct Note { doc: Doc }
impl Note {
    pub fn new(meta: &str) -> Note { Note { doc: docs(&format!("--- !u!0 &0\n{meta}")).pop().unwrap_or(Doc { class: 0, id: 0, stripped: false, text: vec![] }) } }
    pub fn has(&self, k: &str) -> bool { self.doc.text.iter().any(|l| l.trim() == k) }
    /// How much larger Unity makes a model file than its own unit says: `unit` is that unit in metres.
    pub fn scale(&self, unit: f64) -> f64 {
        let scale: f64 = self.doc.num("globalScale", 1.0);
        let k = if !self.has("useFileScale: 0") { scale } else { scale / unit.max(1e-9) };
        if k.is_finite() && k > 0.0 { k } else { 1.0 }
    }
    /// Which of the project's materials each of the file's stands for.
    pub fn ties(&self) -> Vec<(String, Key)> {
        self.doc.text.windows(5).filter_map(|w| Some((w[2].trim().strip_prefix("name: ")?.trim_matches(['\'', '"']).to_string(), rf(w.iter().find_map(|l| l.trim().strip_prefix("second: "))?).guid))).collect()
    }
    /// The numbers it gave things by a list: class, number, name.
    fn listed(&self) -> Vec<(i64, i64, String)> {
        let plain = |n: &str| n.trim_matches(['\'', '"']).to_string();
        let mut o: Vec<(i64, i64, String)> = self.doc.text.windows(3).filter_map(|w| {
            let (k, i) = w[1].trim().split_once(": ").filter(|_| w[0].trim() == "- first:")?;
            Some((k.parse().ok()?, i.parse().ok()?, plain(w[2].trim().strip_prefix("second: ")?)))
        }).collect();
        for l in &self.doc.text { if let Some((i, n)) = l.trim().split_once(": ").and_then(|(a, n)| Some((a.parse::<i64>().ok().filter(|i| (100_000..20_000_000).contains(i))?, n))) { o.push((i / 100_000, i, plain(n))); } }
        o
    }
}
/// A part of a model file a number stands for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part { Root, Piece(usize) }
/// A model file as scenes speak of it: `meshes` and `parts` are Unity's numbers for what is in it, `k` how much larger it is made.
pub struct Model { pub file: PathBuf, pub pieces: Vec<fbx::Piece>, pub meshes: HashMap<i64, usize>, parts: HashMap<i64, Part>, pub k: f64, pub z_up: bool, pub ties: Vec<(String, Key)>, mats: Vec<Mat> }
impl Model {
    fn read(file: &Path) -> Option<Model> {
        let b = std::fs::metadata(file).ok().filter(|m| m.len() < 1 << 29).and_then(|_| std::fs::read(file).ok())?;
        let mut s = file.as_os_str().to_owned();
        s.push(".meta");
        Some(Model::of(file, &b, &std::fs::read_to_string(s).unwrap_or_default()))
    }
    fn of(file: &Path, b: &[u8], meta: &str) -> Model {
        let (pieces, z_up, unit) = fbx::pieces(b).unwrap_or_default();
        let note = Note::new(meta);
        let mut meshes = HashMap::new();
        for (i, p) in pieces.iter().enumerate() { for n in [p.path.last(), Some(&p.mesh)].into_iter().flatten() { meshes.entry(xxh(format!("Type:Mesh->{n}0").as_bytes())).or_insert(i); } }
        let mut parts: HashMap<i64, Part> = [(ROOT_T, Part::Root), (ROOT_GO, Part::Root), (400_000, Part::Root), (100_000, Part::Root)].into();
        let kinds = ["GameObject", "Transform", "MeshRenderer", "MeshFilter", "SkinnedMeshRenderer"];
        // a single node at the top is the model itself
        let top: HashSet<&str> = pieces.iter().filter_map(|p| p.path.first()).map(String::as_str).collect();
        for (i, p) in pieces.iter().enumerate() {
            let from = (top.len() == 1 && !note.has("preserveHierarchy: 1") && !pieces.iter().any(|p| p.skinned)) as usize;
            let at: String = p.path[from.min(p.path.len())..].iter().map(|x| format!("/{x}")).collect();
            for k in kinds { let own = if k == "GameObject" { String::new() } else { format!("/{k}") }; parts.entry(xxh(format!("Type:{k}->//RootNode/root{at}{own}0").as_bytes())).or_insert(if at.is_empty() && matches!(k, "GameObject" | "Transform") { Part::Root } else { Part::Piece(i) }); }
        }
        // numbers from before that, listed in the note
        for (class, i, n) in note.listed() {
            let Some(k) = pieces.iter().position(|p| p.path.last().is_some_and(|x| *x == n)) else { if n == "//RootNode" { parts.entry(i).or_insert(Part::Root); } continue };
            if class == 43 { meshes.entry(i).or_insert(k); } else if matches!(class, 1 | 4 | 23 | 33 | 137) { parts.entry(i).or_insert(Part::Piece(k)); }
        }
        for i in 0..pieces.len() { meshes.entry(4300000 + 2 * i as i64).or_insert(i); }
        let k = note.scale(unit);
        Model { file: file.into(), pieces, meshes, parts, k, z_up: z_up && !note.has("bakeAxisConversion: 1"), ties: note.ties(), mats: fbx::solid(b).map(|s| s.mats).unwrap_or_default() }
    }
    /// Which piece a mesh's number means.
    pub fn piece(&self, id: i64) -> Option<usize> { self.meshes.get(&id).copied().or((self.pieces.len() == 1).then_some(0)) }
    /// The one piece, if there is one to see and no bones move it.
    fn one(&self) -> Option<usize> {
        let mut seen = self.pieces.iter().enumerate().filter(|(_, p)| !fbx::is_collision(p.path.last().map_or("", |x| x))).map(|x| x.0);
        seen.next().filter(|_| seen.next().is_none() && !self.pieces.iter().any(|p| p.skinned))
    }
    /// What lies between a mesh stood y up and as Unity holds it.
    pub fn fix(&self) -> M {
        let k = self.k;
        if self.z_up { [[k, 0.0, 0.0, 0.0], [0.0, 0.0, -k, 0.0], [0.0, k, 0.0, 0.0]] } else { [[k, 0.0, 0.0, 0.0], [0.0, k, 0.0, 0.0], [0.0, 0.0, k, 0.0]] }
    }
    /// What lies between a piece's mesh as Godot holds it and as Unity does.
    pub fn lay(&self, i: usize) -> M { mul(&self.fix(), &self.pieces[i].rest) }
    /// The path of a piece below the model, as engines that show the file itself have it.
    pub fn at(&self, i: usize) -> String { self.pieces[i].at().iter().map(|x| node(x)).collect::<Vec<_>>().join("/") }
}
/// What a prefab or scene holds, and where each of Unity's numbers is in it.
#[derive(Default)]
pub struct Read { pub thing: Thing, pub name: String, ids: HashMap<i64, String>, base: HashMap<i64, Trs>, root_t: i64, root: Trs, pub lods: u32, pub lost: BTreeMap<String, u32>, pub near: BTreeSet<&'static str> }
type Seen<T> = Mutex<HashMap<String, Option<Arc<T>>>>;
/// A project's files by guid. What is read of them is kept for the next that asks.
#[derive(Default)]
pub struct Project { pub guid: Arc<HashMap<String, PathBuf>>, also: OnceLock<Arc<HashMap<String, PathBuf>>>, near: Option<PathBuf>, models: Seen<Model>, loose: Seen<Vec<(i64, Mesh)>>, things: Mutex<HashMap<PathBuf, Result<Arc<Read>, String>>>, stems: OnceLock<HashMap<String, Key>>, mats: Mutex<HashMap<String, Option<Mat>>>, pub flats: Mutex<HashMap<PathBuf, Option<Arc<super::flat::Tree>>>> }
fn kept<T>(m: &Seen<T>, k: &str, most: usize, get: impl FnOnce() -> Option<T>) -> Option<Arc<T>> {
    if let Some(x) = m.lock().unwrap_or_else(|e| e.into_inner()).get(k) { return x.clone(); }
    let x = get().map(Arc::new);
    let mut m = m.lock().unwrap_or_else(|e| e.into_inner());
    if m.len() >= most { m.clear(); }
    m.insert(k.into(), x.clone());
    x
}
fn ending(p: &Path) -> String { p.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase() }
impl Project {
    pub fn new(guid: Arc<HashMap<String, PathBuf>>) -> Project { Project { guid, ..Default::default() } }
    /// With the files of other packs, for what this one does not have.
    pub fn with(self, also: Arc<HashMap<String, PathBuf>>) -> Project { Project { also: OnceLock::from(also), ..self } }
    /// With the files of the packs unpacked beside `root`, read only when this one lacks a guid: reading them all
    /// takes most of a second in a large library.
    pub fn near(self, root: &Path) -> Project { Project { near: Some(root.to_path_buf()), ..self } }
    pub fn file(&self, g: &str) -> Option<&PathBuf> {
        self.guid.get(g).or_else(|| self.also.get_or_init(|| self.near.as_deref().map(super::godot::guids_beside).unwrap_or_default()).get(g))
    }
    pub fn model(&self, g: &str) -> Option<Arc<Model>> { kept(&self.models, g, 300, || { let f = self.file(g).filter(|f| ending(f) == "fbx")?; Model::read(f) }) }
    /// The meshes of a file Unity wrote out as text.
    pub fn loose(&self, g: &str) -> Option<Arc<Vec<(i64, Mesh)>>> {
        kept(&self.loose, g, 60, || {
            let f = self.file(g).filter(|f| ending(f) == "asset")?;
            if std::fs::metadata(f).map_or(true, |m| m.len() > 256 << 20) { return None; }
            let b = std::fs::read(f).ok()?;
            let l: Vec<(i64, Mesh)> = docs(&binary::said(&b).ok()?).iter().filter(|d| d.class == 43).filter_map(|d| Some((d.id, Mesh::read(d)?))).collect();
            (!l.is_empty()).then_some(l)
        })
    }
    pub fn thing(&self, f: &Path) -> Result<Arc<Read>, String> { self.deep(f, &mut vec![]) }
    fn deep(&self, f: &Path, doing: &mut Vec<PathBuf>) -> Result<Arc<Read>, String> {
        if let Some(r) = self.things.lock().unwrap_or_else(|e| e.into_inner()).get(f) { return r.clone(); }
        if doing.len() > 60 || doing.iter().any(|d| d == f) { return Err("holds itself".into()); }
        doing.push(f.into());
        let r = self.fresh(f, doing).map(Arc::new);
        doing.pop();
        let mut m = self.things.lock().unwrap_or_else(|e| e.into_inner());
        if m.len() > 4000 { m.clear(); }
        m.insert(f.into(), r.clone());
        r
    }
    fn fresh(&self, f: &Path, doing: &mut Vec<PathBuf>) -> Result<Read, String> {
        if std::fs::metadata(f).map_err(|e| e.to_string())?.len() > 1 << 29 { return Err("too large".into()); }
        let t = std::fs::read(f).map_err(|e| e.to_string())?;
        let t = binary::said(&t)?;
        if !t.contains("--- !u!") { return Err("saved as binary".into()); }
        let d = docs(&t);
        let mut r = Reader::new(self, &f.file_stem().unwrap_or_default().to_string_lossy(), &d);
        r.all(doing)?;
        let mut o = r.out;
        if o.ids.len() > 200_000 { o.ids.clear(); o.base.clear(); }
        Ok(o)
    }
    /// The material a model's own means, where its note is silent: the one of that name.
    fn named(&self, n: &str) -> Option<&Key> {
        self.stems.get_or_init(|| {
            let mut v: Vec<(&PathBuf, &String)> = self.guid.iter().filter(|x| ending(x.1) == "mat").map(|x| (x.1, x.0)).collect();
            v.sort();
            v.into_iter().map(|(p, g)| (p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase(), g.clone())).collect()
        }).get(&n.to_lowercase())
    }
    /// A material, its pictures those the project has.
    pub fn material(&self, g: &str) -> Option<Mat> {
        if let Some(m) = self.mats.lock().unwrap_or_else(|e| e.into_inner()).get(g) { return m.clone(); }
        let m = self.file(g).filter(|f| ending(f) == "mat").and_then(|f| {
            let mut m = super::material(f).ok()?;
            let there = |t: &str| t.strip_prefix("guid:").is_none_or(|g| self.file(g).is_some());
            m.settle(there);
            m.name = f.file_stem()?.to_string_lossy().into_owned();
            Some(m)
        });
        self.mats.lock().unwrap_or_else(|e| e.into_inner()).insert(g.into(), m.clone());
        m
    }
}

/// One change a prefab makes to another it holds.
pub struct Change { pub of: i64, pub key: String, pub value: String, pub rf: Ref }
pub fn changes(d: &Doc) -> Vec<Change> {
    let (mut out, mut key, mut value, mut of) = (Vec::new(), String::new(), String::new(), 0);
    for l in &d.text {
        let t = l.trim_start();
        if let Some(v) = t.strip_prefix("- target:") { of = rf(v).id; key.clear(); value.clear(); }
        else if let Some(v) = t.strip_prefix("propertyPath: ") { key = v.trim().into(); }
        else if let Some(v) = t.strip_prefix("value:") { value = v.trim().into(); }
        else if let Some(v) = t.strip_prefix("objectReference:") { if !key.is_empty() { out.push(Change { of, key: std::mem::take(&mut key), value: std::mem::take(&mut value), rf: rf(v) }); } }
    }
    out
}
fn class(n: u32) -> &'static str {
    match n { 95 => "animators", 111 => "animations", 198 | 199 => "particle systems", 114 => "script components", 54 => "rigid bodies (their shapes are kept, standing still)", 82 => "sounds in the scene", 96 | 120 => "trails and lines", 212 => "sprites in the scene", 218 | 154 => "terrains", 222..=225 => "user interface", 108 => "area lights", 143 => "character controllers", 146 => "wheel colliders", 59 | 138 | 144 | 145 | 153 => "joints", 119 | 215 | 220 => "light and reflection probes", 182 | 102 => "text and wind", 195 | 208 => "navigation", _ => "" }
}
struct Reader<'a> {
    p: &'a Project, name: String, docs: &'a [Doc], by: HashMap<i64, &'a Doc>, comps: HashMap<i64, Vec<&'a Doc>>, kids: HashMap<i64, Vec<i64>>, insts: HashMap<i64, Vec<&'a Doc>>,
    bones: HashSet<i64>, dim: HashSet<i64>, keep: HashMap<i64, bool>, seen: HashSet<i64>, out: Read, taken: HashSet<String>, skins: BTreeMap<Key, Vec<(i64, Vec<Key>, bool)>>,
}
/// What a held model lies behind: the file itself, or another prefab.
enum Inside { Model(Arc<Model>), Thing(Arc<Read>) }
impl Inside {
    fn at(&self, id: i64) -> Option<String> {
        match self {
            Inside::Thing(t) => t.ids.get(&id).cloned(),
            Inside::Model(m) => match m.parts.get(&id)? { Part::Root => Some(".".into()), Part::Piece(_) if m.one().is_some() => Some(".".into()), Part::Piece(i) => Some(m.at(*i)) },
        }
    }
}
fn slot(k: &str) -> Option<usize> { k.strip_prefix("m_Materials.Array.data[")?.strip_suffix(']')?.parse().ok().filter(|i| *i < 64) }
fn put(l: &mut Vec<Key>, i: usize, k: Key) { if l.len() <= i { l.resize(i + 1, Key::new()); } l[i] = k; }
impl<'a> Reader<'a> {
    fn new(p: &'a Project, name: &str, docs: &'a [Doc]) -> Reader<'a> {
        let mut w = Reader { p, name: name.into(), docs, by: docs.iter().map(|d| (d.id, d)).collect(), comps: Default::default(), kids: Default::default(), insts: Default::default(), bones: Default::default(), dim: Default::default(), keep: Default::default(), seen: Default::default(), out: Default::default(), taken: Default::default(), skins: Default::default() };
        for d in docs {
            match d.class {
                4 | 224 if !d.stripped => w.kids.entry(d.rf("m_Father").id).or_default().push(d.id),
                // an older prefab has a note of itself
                1001 if d.num("m_IsPrefabParent", 0.0) == 1.0 => {}
                1001 => w.insts.entry(d.rf("m_TransformParent").id).or_default().push(d),
                1 | 4 | 224 => {}
                _ => if !d.stripped { w.comps.entry(d.rf("m_GameObject").id).or_default().push(d) },
            }
            if d.class == 137 { for b in d.list("m_Bones") { w.bones.insert(rf(b).id); } w.bones.insert(d.rf("m_RootBone").id); }
            if d.class == 205 {
                let mut level = 0;
                for l in &d.text { let t = l.trim_start(); if t.contains("screenRelativeHeight") { level += 1; } else if let (Some(v), true) = (t.strip_prefix("- renderer:"), level > 1) { w.dim.insert(rf(v).id); } }
                w.out.lods = w.out.lods.max(level);
            }
        }
        w.bones.remove(&0);
        w
    }
    fn lost(&mut self, k: impl Into<String>) { *self.out.lost.entry(k.into()).or_default() += 1; }
    /// A name no brother has, and the path to it.
    fn path(&mut self, up: Option<&str>, name: &str) -> (String, String) {
        let n = node(name);
        let Some(p) = up else { return (n, ".".into()) };
        for k in 1.. {
            let t = if k == 1 { n.clone() } else { format!("{n}_{k}") };
            let full = if p == "." { t.clone() } else { format!("{p}/{t}") };
            if self.taken.insert(full.clone()) { return (t, full); }
        }
        unreachable!()
    }
    fn put(&mut self, name: &str, up: Option<&str>, at: M, on: bool, is: Is) {
        self.out.thing.nodes.push(Node { name: name.into(), up: up.map(String::from), at: (!is_id(&at)).then_some(at), on: (!on).then_some(false), is });
    }
    fn all(&mut self, doing: &mut Vec<PathBuf>) -> Result<(), String> {
        let roots: Vec<i64> = self.kids.get(&0).cloned().unwrap_or_default();
        let insts: Vec<&Doc> = self.insts.get(&0).cloned().unwrap_or_default();
        if roots.iter().all(|r| self.by[r].class == 224) && insts.is_empty() { return Err("user interface".into()); }
        let one = roots.len() + insts.len() == 1;
        self.out.name = self.name.clone();
        let whole = if one { None } else { let n = node(&self.name); self.put(&n, None, ID, true, Is::Empty); Some(".") };
        for r in &roots { if one { self.out.root_t = *r; self.out.root = Trs::of(self.by[r]); } self.go(doing, *r, whole, 0); }
        for i in insts { self.inst(doing, i, whole)?; }
        self.skinned();
        Ok(())
    }
    /// Whether anything under it would be seen or run into, unless it is a plain empty, which is kept for its place.
    fn kept(&mut self, t: i64, bone: bool, deep: u32) -> bool {
        if let Some(k) = self.keep.get(&t) { return *k; }
        self.keep.insert(t, false);
        let bone = bone || self.bones.contains(&t);
        let go = self.by.get(&t).map_or(0, |d| d.rf("m_GameObject").id);
        let mut k = !bone || self.insts.contains_key(&t) || self.comps.get(&go).is_some_and(|v| v.iter().any(|d| matches!(d.class, 33 | 64 | 65 | 108 | 135 | 136)));
        if deep < 200 { for x in self.kids.get(&t).cloned().unwrap_or_default() { k |= self.kept(x, bone, deep + 1); } }
        self.keep.insert(t, k);
        k
    }
    fn go(&mut self, doing: &mut Vec<PathBuf>, t: i64, up: Option<&str>, deep: u32) {
        if deep > 200 || !self.seen.insert(t) || !self.kept(t, false, 0) && up.is_some() { return; }
        let d = self.by[&t];
        let go = d.rf("m_GameObject").id;
        let g = self.by.get(&go).copied();
        let comps = self.comps.get(&go).cloned().unwrap_or_default();
        let name = g.and_then(|g| g.get("m_Name")).unwrap_or("Node").trim_matches(['"', '\'']).to_string();
        let (name, path) = self.path(up, &name);
        let active = g.is_none_or(|g| g.num("m_IsActive", 1.0) != 0.0);
        let trs = Trs::of(d);
        let filter = comps.iter().find(|x| x.class == 33).map(|x| x.rf("m_Mesh"));
        let show = comps.iter().find(|x| x.class == 23);
        let hidden = show.is_some_and(|r| r.num("m_Enabled", 1.0) == 0.0 || self.dim.contains(&r.id));
        let mats: Vec<Key> = show.map(|r| r.list("m_Materials").into_iter().map(|m| rf(m).guid).collect()).unwrap_or_default();
        let mesh = match (filter, show) { (Some(m), Some(_)) if m.id != 0 => self.mesh(&m), _ => None };
        match mesh {
            // its own node if the mesh lies in it as it is
            Some((fix, mesh)) if is_id(&fix) && !hidden => self.put(&name, up, trs.m(), active, Is::Mesh { mesh, mats }),
            m => {
                self.put(&name, up, trs.m(), active, Is::Empty);
                if let Some((fix, mesh)) = m {
                    let (n, _) = self.path(Some(&path), "Mesh");
                    self.put(&n, Some(&path), fix, !hidden, Is::Mesh { mesh, mats });
                }
            }
        }
        for id in [t, go].into_iter().chain(comps.iter().map(|x| x.id)) { self.out.ids.insert(id, path.clone()); }
        self.out.base.insert(t, trs);
        self.solid(&comps, &path);
        for x in &comps {
            match x.class {
                137 => {
                    let m = x.rf("m_Mesh");
                    let mats = x.list("m_Materials").into_iter().map(|m| rf(m).guid).collect();
                    let on = active && x.num("m_Enabled", 1.0) != 0.0 && !self.dim.contains(&x.id);
                    self.skins.entry(m.guid).or_default().push((m.id, mats, on));
                }
                108 => self.light(x, &path),
                20 => { let (n, _) = self.path(Some(&path), "Camera"); self.put(&n, Some(&path), ID, true, Is::Camera { angle: x.num("field of view", 60.0) }); }
                n => if !class(n).is_empty() { self.lost(class(n)); },
            }
        }
        if comps.iter().any(|x| x.class == 205) { self.out.near.insert("levels of detail: the nearest is shown, the rest are hidden (Godot makes its own)"); }
        let kids = self.kids.get(&t).cloned().unwrap_or_default();
        for k in kids { self.go(doing, k, Some(&path), deep + 1); }
        for i in self.insts.get(&t).cloned().unwrap_or_default() { if let Err(e) = self.inst(doing, i, Some(&path)) { self.lost(format!("held prefabs: {e}")); } }
    }
    /// A mesh, and how it lies in its node.
    fn mesh(&mut self, m: &Ref) -> Option<(M, Of)> {
        if m.guid.starts_with("0000000000000000") {
            let b = match m.id { 10202 => Built::Box, 10207 => Built::Ball, 10208 => Built::Capsule, 10206 => Built::Cylinder, 10209 => Built::Plane, _ => { self.lost("of Unity's built-in meshes"); return None; } };
            return Some((ID, Of::Built(b)));
        }
        if let Some(i) = self.p.loose(&m.guid).and_then(|l| l.iter().position(|q| q.0 == m.id)) { return Some((ID, Of::Loose(m.guid.clone(), i))); }
        let Some(x) = self.p.model(&m.guid) else { self.lost("meshes that are not in a model file of the project"); return None; };
        let Some(i) = x.piece(m.id) else { self.lost("meshes not found in their model"); return None };
        // Unity keeps a mesh about its pivot and stands its node there
        let fix = x.lay(i);
        Some((if is_id(&fix) { ID } else { fix }, Of::Piece(m.guid.clone(), i)))
    }
    fn solid(&mut self, comps: &[&Doc], path: &str) {
        for (area, name) in [(false, "Body"), (true, "Area")] {
            let mut body: Option<String> = None;
            for x in comps.iter().filter(|x| matches!(x.class, 64 | 65 | 135 | 136) && (x.num("m_IsTrigger", 0.0) != 0.0) == area) {
                let p = x.xyz("m_Center", [0.0; 3]);
                let mut at = Trs { p, ..Default::default() };
                let shape = match x.class {
                    65 => Shape::Box(x.xyz("m_Size", [1.0; 3]).map(f64::abs)),
                    135 => Shape::Ball(x.num("m_Radius", 0.5).abs()),
                    136 => {
                        let r = 0.5f64.sqrt();
                        match x.num("m_Direction", 1.0) as i32 { 0 => at.q = [0.0, 0.0, r, r], 2 => at.q = [r, 0.0, 0.0, r], _ => {} }
                        let (rad, h) = (x.num("m_Radius", 0.5).abs(), x.num("m_Height", 2.0).abs());
                        Shape::Capsule(rad, h.max(rad * 2.0))
                    }
                    _ => {
                        let m = x.rf("m_Mesh");
                        let l = self.p.loose(&m.guid).map(|l| l.iter().position(|q| q.0 == m.id).map(|i| (Of::Loose(m.guid.clone(), i), l[i].1.parts.is_empty())));
                        let got = l.unwrap_or_else(|| { let md = self.p.model(&m.guid)?; let i = md.piece(m.id)?; Some((Of::Piece(m.guid.clone(), i), md.pieces[i].tris.is_empty())) });
                        let Some((of, none)) = got else { if m.id != 0 { self.lost("mesh colliders whose mesh was not found"); } continue };
                        if none { continue; }
                        Shape::Of(of, x.num("m_Convex", 0.0) != 0.0)
                    }
                };
                let b = match &body { Some(b) => b.clone(), None => { let (n, b) = self.path(Some(path), name); self.put(&n, Some(path), ID, true, Is::Body { area }); body = Some(b.clone()); b } };
                let (n, _) = self.path(Some(&b), "Shape");
                self.put(&n, Some(&b), at.m(), true, Is::Shape { shape, off: x.num("m_Enabled", 1.0) == 0.0 });
            }
        }
    }
    fn light(&mut self, x: &Doc, path: &str) {
        let lamp = match x.num("m_Type", 2.0) as i32 { 0 => Lamp::Spot, 1 => Lamp::Sun, 2 => Lamp::Point, _ => { self.lost("area lights"); return; } };
        let (n, _) = self.path(Some(path), "Light");
        let c = x.xyz("m_Color", [1.0; 4]);
        let shadow = x.get("m_Shadows").is_some() && x.text.iter().skip_while(|l| l.trim() != "m_Shadows:").nth(1).is_some_and(|l| !l.ends_with(": 0"));
        self.put(&n, Some(path), ID, true, Is::Lamp { lamp, color: [c[0], c[1], c[2]], power: x.num("m_Intensity", 1.0), shadow, range: x.num("m_Range", 10.0), angle: x.num("m_SpotAngle", 30.0) });
        self.out.near.insert("lights: brightness and fall-off differ between engines");
    }
    /// A prefab or model held in this one, with what is changed in it.
    fn inst(&mut self, doing: &mut Vec<PathBuf>, d: &'a Doc, up: Option<&str>) -> Result<(), String> {
        if !self.seen.insert(d.id) { return Ok(()); }
        let src = d.older("m_SourcePrefab", "m_ParentPrefab").guid;
        let Some(f) = self.p.file(&src) else { return Err("not in the project".into()) };
        let list = changes(d);
        let (inside, root_t, root, held_name) = match (self.p.model(&src), ending(f).as_str()) {
            (Some(m), _) => {
                let s = m.pieces.first().filter(|p| m.pieces.len() == 1 && !p.skinned && p.path.len() == 1).map_or([1.0; 3], |p| p.scale);
                (Inside::Model(m), ROOT_T, Trs { s, ..Default::default() }, f.file_stem().unwrap_or_default().to_string_lossy().into_owned())
            }
            (None, "prefab") => { let t = self.p.deep(f, doing)?; let x = (t.root_t, t.root, t.name.clone()); (Inside::Thing(t), x.0, x.1, x.2) }
            (_, e) => return Err(format!("a .{e} file")),
        };
        let model = match &inside { Inside::Model(m) => Some(m.clone()), _ => None };
        let held = match &inside { Inside::Thing(t) => Some(t.clone()), _ => None };
        let is_root = |id: i64| id == root_t || model.is_some() && matches!(id, ROOT_T | 400_000);
        let mut at = root;
        let (mut name, mut on, mut mats, mut inner): (String, bool, Vec<Key>, BTreeMap<String, Vec<&Change>>) = (held_name, true, Default::default(), Default::default());
        for x in &list {
            let (slot, p) = (slot(&x.key), inside.at(x.of));
            let at_root = p.as_deref() == Some(".");
            match x.key.as_str() {
                "m_Name" if at_root => name = x.value.trim_matches(['"', '\'']).into(),
                "m_IsActive" if at_root => on = x.value != "0",
                _ if is_root(x.of) && x.value.parse().is_ok_and(|v| at.set(&x.key, v)) => {}
                _ if slot.is_some() && (at_root || model.as_ref().is_some_and(|m| m.one().is_some())) => put(&mut mats, slot.unwrap(), x.rf.guid.clone()),
                k if k.starts_with("m_LocalEulerAngles") || k == "m_RootOrder" || k.starts_with("m_LocalPosition") && is_root(x.of) || k.starts_with("m_StaticEditorFlags") || k.contains("Lightmap") || k == "m_Layer" || k == "m_TagString" => {}
                _ => match p { Some(p) if slot.is_some() || x.key == "m_IsActive" || x.key.starts_with("m_Local") || x.key == "m_Enabled" && model.is_some() => inner.entry(p).or_default().push(x), _ => self.lost("changes to parts of a held prefab") },
            }
        }
        let (name, path) = self.path(up, &name);
        if let (Some(m), Some(i)) = (&model, model.as_ref().and_then(|m| m.one())) {
            let (fx, mesh) = (m.lay(i), Of::Piece(src.clone(), i));
            if is_id(&fx) { self.put(&name, up, at.m(), on, Is::Mesh { mesh, mats }); }
            else { self.put(&name, up, at.m(), on, Is::Empty); let (n, _) = self.path(Some(&path), "Mesh"); self.put(&n, Some(&path), fx, true, Is::Mesh { mesh, mats }); }
        } else {
            let k = model.as_ref().map_or(1.0, |m| m.k);
            let w = if k != 1.0 { mul(&at.m(), &[[k, 0.0, 0.0, 0.0], [0.0, k, 0.0, 0.0], [0.0, 0.0, k, 0.0]]) } else { at.m() };
            // a place that is none is said where what is held has one
            let own = held.as_ref().is_some_and(|h| !is_id(&h.root.m()));
            self.put(&name, up, w, on, Is::Held { what: src.clone(), model: model.is_some(), mats });
            if own { if let Some(n) = self.out.thing.nodes.last_mut() { n.at = Some(w); } }
        }
        let full = |p: &str| if p == "." { path.clone() } else if path == "." { p.to_string() } else { format!("{path}/{p}") };
        let mix = |id: i64| (d.id ^ id) & i64::MAX;
        let (mut ids, mut base): (Vec<(i64, String)>, Vec<(i64, Trs)>) = Default::default();
        match &inside {
            Inside::Thing(h) => {
                ids.extend(h.ids.iter().map(|(i, p)| (*i, p.clone())));
                base.extend(h.base.iter().map(|x| (*x.0, *x.1)));
            }
            Inside::Model(m) => ids.extend(m.parts.keys().filter_map(|i| Some((*i, inside.at(*i)?)))),
        }
        for (id, p) in ids { self.out.ids.insert(mix(id), full(&p)); self.taken.insert(full(&p)); }
        for (id, b) in base { self.out.base.insert(mix(id), b); }
        self.out.base.insert(mix(root_t), at);
        if path == "." { self.out.root_t = mix(root_t); self.out.root = at; self.out.ids.insert(self.out.root_t, ".".into()); }
        for (p, v) in inner {
            let p = full(&p);
            let (mut t, mut moved, mut on, mut list) = (None::<Trs>, false, None, vec![]);
            for x in v {
                let b = held.as_ref().and_then(|h| h.base.get(&x.of));
                if matches!(x.key.as_str(), "m_IsActive" | "m_Enabled") { on = Some(on.unwrap_or(true) && x.value != "0"); }
                else if let Some(i) = slot(&x.key) { put(&mut list, i, x.rf.guid.clone()); }
                else if let (Some(b), Ok(v)) = (b, x.value.parse()) { moved |= t.get_or_insert(*b).set(&x.key, v); if moved { self.out.base.insert(mix(x.of), t.unwrap()); } }
                else if b.is_none() { self.lost("moves of parts inside a held model"); }
            }
            if !moved && on.is_none() && list.iter().all(|l| l.is_empty()) || p == "." { continue; }
            let (u, n) = p.rsplit_once('/').map_or((".", p.as_str()), |x| x);
            self.out.thing.nodes.push(Node { name: n.into(), up: Some(u.into()), at: t.filter(|_| moved).map(|t| t.m()), on, is: Is::Within { mats: list, of: None } });
        }
        // what hangs on it here
        for s in self.docs.iter().filter(|s| s.stripped && s.older("m_PrefabInstance", "m_PrefabInternal").id == d.id) {
            let p = self.out.ids.get(&s.id).cloned().or_else(|| inside.at(s.older("m_CorrespondingSourceObject", "m_PrefabParentObject").id).map(|p| full(&p))).unwrap_or(path.clone());
            if s.class == 4 {
                for k in self.kids.get(&s.id).cloned().unwrap_or_default() { self.go(doing, k, Some(&p), 1); }
                for i in self.insts.get(&s.id).cloned().unwrap_or_default() { if let Err(e) = self.inst(doing, i, Some(&p)) { self.lost(format!("held prefabs: {e}")); } }
            }
            if s.class == 1 { let v = self.comps.get(&s.id).cloned().unwrap_or_default(); self.solid(&v, &p); for x in v { if x.class == 108 { self.light(x, &p); } else if !class(x.class).is_empty() { self.lost(class(x.class)); } } }
        }
        Ok(())
    }
    /// Meshes moved by bones come with the skeleton of their file, once for each file.
    fn skinned(&mut self) {
        for (g, v) in std::mem::take(&mut self.skins) {
            let Some(m) = self.p.model(&g) else { self.lost("meshes that are not in a model file of the project"); continue };
            let (n, path) = self.path(Some("."), &format!("{}_rig", m.file.file_stem().unwrap_or_default().to_string_lossy()));
            self.put(&n, Some("."), ID, true, Is::Held { what: g.clone(), model: true, mats: vec![] });
            let mut used: HashMap<usize, &(i64, Vec<Key>, bool)> = HashMap::new();
            for s in &v { if let Some(i) = m.meshes.get(&s.0) { used.insert(*i, s); } }
            for i in 0..m.pieces.len() {
                let p = format!("{path}/{}", m.at(i));
                let (u, n) = p.rsplit_once('/').unwrap_or((".", &p));
                let (on, mats) = match used.get(&i) { Some(s) if s.2 => (None, s.1.clone()), _ => (Some(false), vec![]) };
                self.out.thing.nodes.push(Node { name: n.into(), up: Some(u.into()), at: None, on, is: Is::Within { mats, of: Some((g.clone(), i)) } });
            }
            self.out.near.insert("characters: they come with their file's own skeleton in its resting pose; pieces not used are hidden");
        }
    }
}

// ---- measuring

/// What one part is told by what holds it.
#[derive(Clone, Default)]
struct Told { at: Option<M>, on: Option<bool>, mats: Vec<Key> }
/// What a thing comes to when all it holds is put in its place.
struct Sum<'a> { p: &'a Project, solid: Solid, cols: Vec<String>, mats: HashMap<String, usize>, lods: u32 }
/// A mesh whose z points up, stood y up as a `Thing` has it.
const UP: M = [[1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, -1.0, 0.0, 0.0]];
const MOST: usize = 2_000_000;
impl Sum<'_> {
    fn mat(&mut self, key: String, get: impl FnOnce() -> Option<Mat>) -> usize {
        if let Some(i) = self.mats.get(&key) { return *i; }
        self.solid.mats.push(get().unwrap_or(Mat { base: [0.8, 0.8, 0.8, 1.0], ..Default::default() }));
        self.mats.insert(key, self.solid.mats.len() - 1);
        self.solid.mats.len() - 1
    }
    fn by_guid(&mut self, g: &str) -> Option<usize> { if g.is_empty() { return None; } let p = self.p; Some(self.mat(g.into(), || p.material(g))) }
    fn tris(&mut self, m: &M, list: impl Iterator<Item = ([[f32; 3]; 3], [[f32; 2]; 3], usize)>) {
        let turn = det(m) < 0.0;
        for (p, mut uv, mat) in list {
            if self.solid.tris.len() >= MOST { return; }
            let mut p = p.map(|q| [0, 1, 2].map(|r| (m[r][0] * q[0] as f64 + m[r][1] * q[1] as f64 + m[r][2] * q[2] as f64 + m[r][3]) as f32));
            if turn { p.swap(1, 2); uv.swap(1, 2); }
            if p.iter().flatten().all(|x| x.is_finite()) { self.solid.tris.push(Tri { p, uv, mat }); }
        }
    }
    /// A piece of a model, worn as told, else as its note says, else as the file does.
    fn piece(&mut self, g: &str, x: &Model, i: usize, m: &M, mats: &[Key]) {
        let (pc, p) = (&x.pieces[i], self.p);
        let wears: Vec<usize> = pc.slots.iter().enumerate().map(|(k, s)| {
            let n = pc.mats.get(*s).map_or("", |n| n);
            let tie = || x.ties.iter().find(|t| t.0 == n).map(|t| t.1.clone()).filter(|g| p.file(g).is_some()).or_else(|| p.named(n).cloned());
            match mats.get(k).filter(|g| p.file(g).is_some()).cloned().or_else(tie) {
                Some(k) => self.by_guid(&k).unwrap_or(usize::MAX),
                None => match x.mats.iter().find(|m| m.name == n && !n.is_empty()) { Some(own) => self.mat(format!("{g}#{n}"), || Some(own.clone())), None => usize::MAX },
            }
        }).collect();
        self.tris(m, pc.tris.iter().zip(&pc.faces).map(|(t, f)| (*t, f.1, wears.get(f.0).copied().unwrap_or(usize::MAX))));
        self.solid.rigged |= pc.skinned;
    }
    fn mesh(&mut self, of: &Of, m: &M, mats: &[Key]) {
        match of {
            Of::Built(b) => { let k = self.first(mats); self.tris(m, b.tris().into_iter().map(|t| (t, [[0.0; 2]; 3], k))); }
            Of::Loose(g, i) => if let Some(l) = self.p.loose(g) {
                for (k, part) in l[*i].1.parts.iter().enumerate() {
                    let (q, mat) = (&l[*i].1, mats.get(k).and_then(|g| self.by_guid(g)).unwrap_or(usize::MAX));
                    let uv = |i: u32| q.uv.get(i as usize).map_or([0.0; 2], |u| [u[0], 1.0 - u[1]]);
                    self.tris(m, part.chunks_exact(3).map(|t| { let t = [t[0], t[2], t[1]]; (t.map(|i| q.pos[i as usize]), t.map(uv), mat) }));
                }
            },
            Of::Piece(g, i) => if let Some(x) = self.p.model(g) { let m = if x.z_up { mul(m, &UP) } else { *m }; self.piece(g, &x, *i, &mul(&m, &x.pieces[*i].held), mats); },
        }
    }
    fn first(&mut self, mats: &[Key]) -> usize { mats.first().and_then(|g| self.by_guid(g)).unwrap_or(usize::MAX) }
    fn model(&mut self, g: &str, m: &M, told: &HashMap<String, Told>) {
        let Some(x) = self.p.model(g) else { return };
        let name = |p: &fbx::Piece| p.path.last().cloned().unwrap_or_default();
        let shown = x.pieces.iter().any(|p| !fbx::is_collision(&name(p)) && fbx::lod(&name(p)).unwrap_or(0) == 0);
        for (i, pc) in x.pieces.iter().enumerate() {
            if shown && (fbx::is_collision(&name(pc)) || fbx::lod(&name(pc)).unwrap_or(0) > 0) { continue; }
            let at = x.at(i);
            let hid = std::iter::successors(Some(at.as_str()), |p| p.rsplit_once('/').map(|x| x.0)).any(|p| told.get(p).is_some_and(|t| t.on == Some(false)));
            if hid { continue; }
            self.solid.nodes.push(name(pc));
            self.piece(g, &x, i, &mul(m, &pc.place), told.get(&at).map_or(&[], |t| &t.mats));
        }
    }
    fn add(&mut self, t: &Read, by: &M, told: &HashMap<String, Told>, deep: u32) {
        self.lods = self.lods.max(t.lods);
        let mut at: HashMap<String, (M, bool)> = HashMap::new();
        let mut within: HashMap<&str, Vec<&Node>> = HashMap::new();
        let holders: HashSet<String> = t.thing.nodes.iter().filter(|n| matches!(n.is, Is::Held { .. })).map(Node::path).collect();
        for n in t.thing.nodes.iter().filter(|n| matches!(n.is, Is::Within { .. })) {
            let up = n.up.as_deref().unwrap_or(".");
            let h = std::iter::successors(Some(up), |p| p.rsplit_once('/').map(|x| x.0).or((*p != ".").then_some("."))).find(|p| holders.contains(*p));
            if let Some(h) = h { within.entry(h).or_default().push(n); }
        }
        for n in &t.thing.nodes {
            let (path, said) = (n.path(), told.get(&n.path()));
            let (up, seen) = n.up.as_ref().and_then(|u| at.get(u)).copied().unwrap_or((*by, true));
            let own = said.and_then(|s| s.at).or(n.at);
            // where the first node stands is told by what holds it
            let m = if n.up.is_none() && deep > 0 { *by } else { own.map_or(up, |o| mul(&up, &o)) };
            let on = seen && said.and_then(|s| s.on).or(n.on).unwrap_or(true);
            let low = n.name.to_ascii_lowercase();
            let over = |mats: &[Key]| { let mut v = mats.to_vec(); for (i, k) in said.iter().flat_map(|s| s.mats.iter().enumerate()).filter(|k| !k.1.is_empty()) { put(&mut v, i, k.clone()); } v };
            match &n.is {
                Is::Within { .. } => continue,
                Is::Mesh { mesh, mats } if on && !fbx::is_collision(&low) => { self.name(&n.name); let v = over(mats); self.mesh(mesh, &m, &v); }
                Is::Empty if on => self.name(&n.name),
                Is::Shape { shape, off: false } if on => self.cols.push(match shape { Shape::Box(_) => "box", Shape::Ball(_) => "sphere", Shape::Capsule(..) => "capsule", Shape::Of(_, true) => "convex", _ => "mesh" }.into()),
                Is::Held { what, model, mats } if on && deep < 20 => {
                    self.name(&n.name);
                    let mut inner: HashMap<String, Told> = HashMap::new();
                    let cut = |p: &str| if path == "." { Some(p.to_string()) } else { p.strip_prefix(path.as_str())?.strip_prefix('/').map(String::from) };
                    for w in within.get(path.as_str()).into_iter().flatten() { if let (Some(p), Is::Within { mats, .. }) = (cut(&w.path()), &w.is) { inner.insert(p, Told { at: w.at, on: w.on, mats: mats.clone() }); } }
                    // who holds it last has the last word
                    for (p, t) in told { if let Some(p) = cut(p) { let e = inner.entry(p).or_default(); e.at = t.at.or(e.at); e.on = t.on.or(e.on); for (i, k) in t.mats.iter().enumerate().filter(|k| !k.1.is_empty()) { put(&mut e.mats, i, k.clone()); } } }
                    let v = over(mats);
                    if !v.is_empty() { inner.entry(".".into()).or_default().mats = v; }
                    if *model { self.model(what, &m, &inner); }
                    else if let Some(h) = self.p.file(what).and_then(|f| self.p.thing(f).ok()) { self.add(&h, &m, &inner, deep + 1); }
                }
                _ => {}
            }
            at.insert(path, (m, on));
        }
    }
    fn name(&mut self, n: &str) { if self.solid.nodes.len() < 400 { self.solid.nodes.push(n.into()); } }
}
/// A Unity animation clip: its length and whether it loops, told as an FBX take's are; it moves a person
/// when it drives Unity's humanoid root (`RootT`, `RootQ`). One saved as binary is read as the text it stands for.
pub fn clip(path: &Path) -> Result<Facts, String> {
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > 64 << 20 { return Err("too big a clip".into()); }
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let t = binary::said(&b)?;
    if !t.starts_with("%YAML") && !t.starts_with("--- !u!") { return Err("saved as binary (set Asset Serialization to Force Text in Unity)".into()); }
    let d = docs(&t).into_iter().find(|d| d.class == 74).ok_or("no animation clip in it")?;
    let secs = d.num("m_StopTime", 0.0) - d.num("m_StartTime", 0.0);
    let mut tags = vec![];
    if d.get("m_LoopTime") == Some("1") { tags.push("looping"); }
    if d.text.iter().any(|l| l.trim_start_matches([' ', '-']).strip_prefix("attribute: ").is_some_and(|a| a.starts_with("RootT.") || a.starts_with("RootQ."))) { tags.push("humanoid"); }
    Ok(Facts { ms: if (0.0..1e6).contains(&secs) { (secs * 1000.0).round() as u32 } else { 0 }, tags: tags.join(" "), ..Default::default() })
}
/// What a picture's import settings say of it: whether it is brought in as a sprite (`textureType: 8`, or a
/// `spriteMode` other than none), and the names of the sprites it is cut into.
pub fn sprites(meta: &str) -> (bool, Vec<String>) {
    let mut sprite = false;
    let mut names = vec![];
    let (mut list, mut key): (Option<usize>, Option<usize>) = (None, None);
    let indent = |l: &str| l.len() - l.trim_start().len();
    for l in meta.lines() {
        let t = l.trim();
        if t.is_empty() { continue; }
        let i = indent(l);
        if let Some(at) = list {
            if i < at || (i == at && !t.starts_with("- ")) { list = None; key = None; }
            else {
                // a sprite's own keys stand two in from its dash; a list inside it (its bones) further in
                let (at, t) = match t.strip_prefix("- ") { Some(r) => (i + 2, r), None => (i, t) };
                if t.len() < l.trim().len() && key.is_none_or(|k| at < k) { key = Some(at); }
                if key == Some(at) {
                    if let Some(n) = t.strip_prefix("name:") { if names.len() < 4096 { names.push(n.trim().trim_matches(['"', '\'']).replace([';', '|', '\t'], "_")); } }
                }
                continue;
            }
        }
        match t.split_once(':').map(|(k, v)| (k.trim(), v.trim())) {
            Some(("textureType", "8")) => sprite = true,
            Some(("spriteMode", v)) if v != "0" => sprite = true,
            Some(("sprites", "")) => { list = Some(i); key = None; }
            _ => {}
        }
    }
    names.retain(|n| !n.is_empty());
    (sprite, names)
}
/// A prefab's triangles, materials and named pieces, with what is told of it.
pub fn whole(path: &Path, c: &Cache) -> Result<(Facts, Solid), String> {
    let p = c.project(path).ok_or("not in a project")?;
    let t = p.thing(path)?;
    let mut s = Sum { p: &p, solid: Solid::default(), cols: vec![], mats: HashMap::new(), lods: 0 };
    s.add(&t, &ID, &HashMap::new(), 0);
    let solid = s.solid;
    let mut b = Bounds::empty();
    for q in solid.tris.iter().flat_map(|t| &t.p) { b.add(&ID, q.map(|x| x as f64)); }
    let names: BTreeSet<&str> = solid.mats.iter().map(|m| m.name.as_str()).filter(|n| !n.is_empty()).collect();
    let f = Facts { size: b.size(1.0), tris: solid.tris.len() as u32, colliders: counted(&s.cols), lods: s.lods, textures: names.into_iter().map(|n| n.replace([';', '|'], "_")).collect::<Vec<_>>().join(";"), ..Default::default() };
    // an effect says so first
    let mut lost: Vec<&str> = t.lost.keys().map(String::as_str).collect();
    lost.sort_by_key(|k| *k != "particle systems");
    if solid.tris.is_empty() && s.cols.is_empty() { return Err(if lost.is_empty() { "nothing in it can be seen".into() } else { format!("nothing in it can be seen: {}", lost[..lost.len().min(2)].join(", ")) }); }
    Ok((f, solid))
}
pub fn solid(path: &Path, c: &Cache) -> Result<Solid, String> { whole(path, c).map(|x| x.1) }
/// What a scene places and where, by the name of its file.
pub fn placed(path: &Path, c: &Cache) -> Result<Vec<(String, [f64; 3])>, String> {
    let p = c.project(path).ok_or("not in a project")?;
    let t = p.thing(path)?;
    let mut at: HashMap<String, M> = HashMap::new();
    let mut out = vec![];
    for n in &t.thing.nodes {
        let up = n.up.as_ref().and_then(|u| at.get(u)).copied().unwrap_or(ID);
        let m = n.at.map_or(up, |o| mul(&up, &o));
        if let (Is::Held { what, .. } | Is::Mesh { mesh: Of::Piece(what, _), .. }, Some(_)) = (&n.is, &n.up) {
            if let Some(f) = p.file(what) { out.push((f.file_stem().unwrap_or_default().to_string_lossy().into_owned(), [m[0][3], m[1][3], m[2][3]])); }
        }
        if !matches!(n.is, Is::Within { .. }) { at.insert(n.path(), m); }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_unity_gives_meshes() {
        assert_eq!((xxh(b"") as u64, xxh(b"abc") as u64), (0xef46db3751d8e999, 0x44bc2cf5ad770999));
        // longer than a block of 32, as xxHash's own reference has it
        assert_eq!(xxh(b"Nobody inspects the spammish repetition") as u64, 0xfbcea83c8a378bf1);
    }
    #[test]
    fn a_line_broken_in_braces_is_one() {
        let d = docs("%YAML 1.1\n--- !u!1001 &5\nPrefabInstance:\n    - target: {fileID: -7, guid: 134640d0dfc077740ba34ab255e6de91,\n        type: 3}\n      propertyPath: m_LocalPosition.x\n      value: 2\n      objectReference: {fileID: 0}\n--- !u!4 &-9 stripped\nTransform:\n");
        assert_eq!((d.len(), d[1].id, d[1].stripped), (2, -9, true));
        let c = changes(&d[0]);
        assert_eq!((c.len(), c[0].of, c[0].key.as_str(), c[0].value.as_str()), (1, -7, "m_LocalPosition.x", "2"));
        assert_eq!(rf("{fileID: -7, guid: 134640d0dfc077740ba34ab255e6de91,   type: 3}"), Ref { id: -7, guid: "134640d0dfc077740ba34ab255e6de91".into() });
    }
    /// A prefab stands a model file's pieces at their pivots; their meshes lie about them, not where they were made.
    #[test]
    fn a_piece_stood_at_its_pivot_is_not_moved_twice() {
        let d = crate::fixture::tmp("pivoted");
        let put = |rel: &str, b: &[u8], g: char, meta: &str| { let p = d.join("Assets").join(rel); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(&p, b).unwrap(); std::fs::write(format!("{}.meta", p.display()), format!("fileFormatVersion: 2\nguid: {}\n{meta}", g.to_string().repeat(32))).unwrap(); p };
        std::fs::create_dir_all(d.join("Assets")).unwrap();
        std::fs::write(d.join("Assets.meta"), "guid: ffffffffffffffffffffffffffffffff\n").unwrap();
        put("Models/Thing.fbx", &crate::fixture::pivoted(), 'a', "ModelImporter:\n  fileIDToRecycleName:\n    4300000: Body\n    4300002: Lid\n");
        let fbx = "a".repeat(32);
        let node = |go: u32, name: &str, t: u32, at: &str, father: u32, mesh: u32| format!("--- !u!1 &{go}\nGameObject:\n  m_Name: {name}\n  m_IsActive: 1\n--- !u!4 &{t}\nTransform:\n  m_GameObject: {{fileID: {go}}}\n  m_LocalRotation: {{x: 0, y: 0, z: 0, w: 1}}\n  m_LocalPosition: {{{at}}}\n  m_LocalScale: {{x: 1, y: 1, z: 1}}\n  m_Father: {{fileID: {father}}}\n--- !u!33 &{}\nMeshFilter:\n  m_GameObject: {{fileID: {go}}}\n  m_Mesh: {{fileID: {mesh}, guid: {fbx}, type: 3}}\n--- !u!23 &{}\nMeshRenderer:\n  m_GameObject: {{fileID: {go}}}\n  m_Enabled: 1\n  m_Materials: []\n", go + 2, go + 3);
        // Unity's x is the other way: the lid's pivot, 2.5 m along the file's x, is at -2.5
        let f = put("Prefabs/Thing.prefab", format!("%YAML 1.1\n{}{}", node(1, "Thing", 2, "x: 0, y: 0, z: 0", 0, 4300000), node(11, "Lid", 12, "x: -2.5, y: 0.5, z: 0.5", 2, 4300002)).as_bytes(), 'b', "");
        let (f, s) = whole(&f, &Cache::default()).unwrap();
        assert_eq!((s.tris.len(), f.size.map(|x| (x * 100.0).round() / 100.0)), (24, [3.0, 1.0, 1.0]), "the body and the lid a metre apart, as made");
    }
    #[test]
    fn places_are_mirrored() {
        // a quarter turn to the right seen from above, in Unity's hand
        let r = 0.5f64.sqrt();
        let m = Trs { p: [1.0, 2.0, 3.0], q: [0.0, r, 0.0, r], s: [1.0, 1.0, 2.0] }.m();
        assert_eq!([m[0][3], m[1][3], m[2][3]], [-1.0, 2.0, 3.0]);
        // Unity sends its +z to +x there, which is -x here
        assert!((m[0][2] + 2.0).abs() < 1e-9 && m[2][2].abs() < 1e-9, "{m:?}");
        assert!(crate::facts::det(&m) > 0.0);
    }
}
