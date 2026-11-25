//! A project carried to another engine. What both engines read is copied; materials, model notes and scenes are
//! written anew; what does not cross is counted and named. The project itself is only read.
use crate::convert::{self, find_of, Job, Src, To};
use crate::facts::godot::{self, Cache};
use crate::facts::mat::{self, fl};
use crate::facts::{self, fbx, look, M};
use crate::project::file;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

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
    let n = Carry { base: &base, unity, job: &mut job, files: vec![], guid: HashMap::new(), mats: HashMap::new(), stems: HashMap::new(), fbx: HashMap::new(), docs: HashMap::new(), loose: HashMap::new(), scenes: HashMap::new(), doing: HashSet::new(), shapes: HashSet::new(), other: BTreeMap::new(), done: BTreeMap::new(), cache: Cache::default() }.all(&root)?;
    job.done()?;
    let say = if n.is_empty() { "nothing in it is of a kind afk carries".into() } else { n };
    drop(temp);
    Ok((job, format!("from {from}: {say}\n")))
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
fn unpack(p: &Path, into: &Path) -> Result<(), String> {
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
    for (g, n) in names {
        // every part is made a plain name, so none can lead out of the folder
        let parts: Vec<String> = n.split('/').filter(|x| !x.is_empty() && *x != "." && *x != "..").map(file).collect();
        let (Some(last), true) = (parts.last(), parts.len() < 40) else { continue };
        let dir = parts[..parts.len() - 1].iter().fold(into.to_path_buf(), |d, x| d.join(x));
        std::fs::create_dir_all(&dir).map_err(io)?;
        let a = into.join(format!("{g}.asset"));
        if a.is_file() { std::fs::rename(a, dir.join(last)).map_err(io)?; } 
        let m = into.join(format!("{g}.asset.meta"));
        if m.is_file() { std::fs::rename(m, dir.join(format!("{last}.meta"))).map_err(io)?; }
    }
    Ok(())
}

// ---- reading what Unity writes

/// Unity's number for something in a model file: XXH64 of what it is and its name.
fn xxh(b: &[u8]) -> i64 {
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
struct Ref { id: i64, guid: String }
fn rf(v: &str) -> Ref { Ref { id: v.split_once("fileID:").and_then(|x| x.1.trim_start().split(|c: char| c != '-' && !c.is_ascii_digit()).next()?.parse().ok()).unwrap_or(0), guid: mat::guid(v).unwrap_or_default() } }
struct Doc { class: u32, id: i64, stripped: bool, text: Vec<String> }
/// The parts of a Unity text file. A line its writer broke inside braces is put together again.
fn docs(t: &str) -> Vec<Doc> {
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
    fn get(&self, k: &str) -> Option<&str> { self.text.iter().find_map(|l| l.trim_start().strip_prefix(k)?.strip_prefix(':').map(str::trim)) }
    fn num(&self, k: &str, or: f64) -> f64 { self.get(k).and_then(|v| v.parse().ok()).filter(|x: &f64| x.is_finite()).unwrap_or(or) }
    fn rf(&self, k: &str) -> Ref { self.get(k).map(rf).unwrap_or_default() }
    /// What older writers call by another name.
    fn older(&self, k: &str, was: &str) -> Ref { self.rf(if self.get(k).is_some() { k } else { was }) }
    fn xyz<const N: usize>(&self, k: &str, or: [f64; N]) -> [f64; N] { self.get(k).map_or(or, |v| flow(v, or)) }
    /// The `- ` lines under a key.
    fn list(&self, k: &str) -> Vec<&str> {
        let Some(i) = self.text.iter().position(|l| l.trim_start().strip_prefix(k).is_some_and(|r| r.trim_end() == ":")) else { return vec![] };
        self.text[i + 1..].iter().map(|l| l.trim_start()).map_while(|l| l.strip_prefix("- ")).collect()
    }
}
fn flow<const N: usize>(v: &str, or: [f64; N]) -> [f64; N] {
    let mut o = or;
    for (x, s) in o.iter_mut().zip(v.split(',')) { if let Some(n) = s.split_once(':').and_then(|q| q.1.trim_matches(['}', ' ']).parse::<f64>().ok()).filter(|n| n.is_finite()) { *x = n; } }
    o
}
/// Place, turn and scale as Unity holds them.
#[derive(Clone, Copy, Debug)]
struct Trs { p: [f64; 3], q: [f64; 4], s: [f64; 3] }
impl Default for Trs { fn default() -> Trs { Trs { p: [0.0; 3], q: [0.0, 0.0, 0.0, 1.0], s: [1.0; 3] } } }
impl Trs {
    fn of(d: &Doc) -> Trs { let o = Trs::default(); Trs { p: d.xyz("m_LocalPosition", o.p), q: d.xyz("m_LocalRotation", o.q), s: d.xyz("m_LocalScale", o.s) } }
    /// Mirrored along x, which is how Unity's left-handed space lies in everyone else's.
    fn m(&self) -> M {
        let l = self.q.iter().map(|x| x * x).sum::<f64>().sqrt();
        let [x, y, z, w] = if l > 1e-9 { [self.q[0] / l, -self.q[1] / l, -self.q[2] / l, self.q[3] / l] } else { [0.0, 0.0, 0.0, 1.0] };
        let r = [[1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)], [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)], [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)]];
        let p = [-self.p[0], self.p[1], self.p[2]];
        std::array::from_fn(|i| [r[i][0] * self.s[0], r[i][1] * self.s[1], r[i][2] * self.s[2], p[i]])
    }
    /// One value of a list of changes.
    fn set(&mut self, k: &str, v: f64) -> bool {
        let Some((a, c)) = k.rsplit_once('.') else { return false };
        let Some(i) = ["x", "y", "z", "w"].iter().position(|x| *x == c) else { return false };
        let t = match a { "m_LocalPosition" => self.p.get_mut(i), "m_LocalRotation" => self.q.get_mut(i), "m_LocalScale" => self.s.get_mut(i), _ => None };
        match t { Some(t) if v.is_finite() => { *t = v; true } _ => false }
    }
}
fn is_id(m: &M) -> bool { m.iter().flatten().zip(facts::ID.iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-6) }
fn text_of(m: &M) -> String {
    let f = |x: f64| fl(x as f32);
    let mut v: Vec<String> = m.iter().flat_map(|r| r[..3].iter().map(|x| if x.abs() < 1e-5 && *x != 0.0 { format!("{x:e}") } else { f(*x) })).collect();
    v.extend(m.iter().map(|r| f(r[3])));
    format!("Transform3D({})", v.join(", "))
}
/// A name Godot takes for a node.
fn node(s: &str) -> String { let t: String = s.chars().map(|c| if c.is_control() || matches!(c, '.' | ':' | '@' | '/' | '"' | '%' | '\\') { '_' } else { c }).collect(); if t.trim().is_empty() { "Node".into() } else { t } }
fn quoted(s: &str) -> String { s.replace('\\', "\\\\").replace('"', "\\\"").replace(['\n', '\r'], " ") }
const ROOT_T: i64 = -8679921383154817045;
const ROOT_GO: i64 = 919132149155446097;

/// A mesh Unity wrote out as text. Its points are mirrored as everything is.
#[derive(Default, Clone)]
struct Mesh { pos: Vec<[f32; 3]>, normal: Vec<[f32; 3]>, uv: Vec<[f32; 2]>, parts: Vec<Vec<u32>> }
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
    fn tris(&self) -> Vec<[[f32; 3]; 3]> { self.parts.iter().flat_map(|p| p.chunks_exact(3)).map(|t| [self.pos[t[0] as usize], self.pos[t[2] as usize], self.pos[t[1] as usize]]).collect() }
    /// As a plain mesh file every engine reads.
    fn obj(&self) -> String {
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

/// A model file as scenes speak of it.
struct Model { at: String, pieces: Vec<fbx::Piece>, res: Vec<String>, ids: HashMap<i64, usize>, k: f64, z_up: bool, ties: HashMap<String, String> }
/// Meshes in an .asset: place, number, mesh.
struct Loose { at: String, list: Vec<(i64, Mesh)> }
/// A scene file written: what is at which of Unity's numbers.
#[derive(Default)]
struct Scene { at: String, name: String, paths: HashMap<i64, String>, base: HashMap<i64, Trs>, root_t: i64, root: Trs }

struct Carry<'a> {
    base: &'a Path, unity: bool, job: &'a mut Job, files: Vec<String>,
    guid: HashMap<String, String>, mats: HashMap<String, String>, stems: HashMap<String, String>,
    fbx: HashMap<String, std::rc::Rc<Model>>, docs: HashMap<String, std::rc::Rc<Vec<Doc>>>, loose: HashMap<String, std::rc::Rc<Loose>>, scenes: HashMap<String, std::rc::Rc<Scene>>, doing: HashSet<String>, shapes: HashSet<String>,
    other: BTreeMap<String, u32>, done: BTreeMap<&'static str, u32>, cache: Cache,
}
fn ext(p: &str) -> String { p.rsplit('/').next().and_then(|n| n.rsplit_once('.')).map(|x| x.1.to_ascii_lowercase()).unwrap_or_default() }
fn dir(p: &str) -> String { p.rsplit_once('/').map(|x| x.0.to_string()).unwrap_or_default() }
fn stem(p: &str) -> &str { let n = p.rsplit('/').next().unwrap_or(p); n.rsplit_once('.').map_or(n, |x| x.0) }
/// The same place under DEST, every part a plain name.
fn place(rel: &str) -> String { rel.split('/').filter(|x| !x.is_empty() && *x != "." && *x != "..").map(file).collect::<Vec<_>>().join("/") }
fn under(d: &str, n: &str) -> String { if d.is_empty() { n.into() } else { format!("{d}/{n}") } }

impl Carry<'_> {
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
        if self.unity { for (g, p) in godot::guids(root) { if let Ok(r) = p.strip_prefix(self.base) { self.guid.insert(g, r.to_string_lossy().replace('\\', "/")); } } }
        let files = std::mem::take(&mut self.files);
        let is = |p: &str, l: &[&str]| l.contains(&ext(p).as_str());
        for f in files.iter().filter(|f| is(f, &["png", "tga", "jpg", "jpeg", "psd", "tif", "tiff", "bmp", "exr", "hdr", "webp", "svg"])) { self.picture(f)?; }
        for f in &files {
            let at = place(f);
            if is(f, &["wav", "ogg", "mp3", "flac", "aif", "aiff"]) { let p = self.base.join(f); self.job.sound(&p, &at)?; self.count("sounds"); }
            if is(f, &["ttf", "otf", "woff2"]) { let p = self.base.join(f); self.job.asis(&p, &at)?; self.count("fonts"); }
        }
        for f in files.iter().filter(|f| is(f, &["mat", "tres"])) { self.material(f)?; }
        // a mesh is only saved by itself if a scene asks for it
        let mut asked: HashSet<String> = HashSet::new();
        if self.unity && self.job.to == To::Godot {
            for f in files.iter().filter(|f| is(f, &["prefab", "unity"])) {
                let Ok(t) = std::fs::read(self.base.join(f)) else { continue };
                let t = String::from_utf8_lossy(&t);
                if !t.contains("--- !u!") { self.lost(format!(".{} saved as binary (set Asset Serialization to Force Text in Unity)", ext(f))); continue; }
                for g in t.match_indices("guid: ").map(|x| &t[x.0 + 6..]).filter_map(|s| s.get(..32)) { if self.guid.get(g).is_some_and(|p| ext(p) == "fbx") { asked.insert(g.into()); } }
                let d = std::rc::Rc::new(docs(&t));
                self.docs.insert(f.clone(), d);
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
                "png" | "tga" | "jpg" | "jpeg" | "psd" | "tif" | "tiff" | "bmp" | "exr" | "hdr" | "webp" | "svg" | "wav" | "ogg" | "mp3" | "flac" | "aif" | "aiff" | "ttf" | "otf" | "woff2" | "mat" | "tres" | "meta" | "import" | "uid" | "godot" | "bin" => {}
                "cs" | "gd" | "asmdef" => self.lost(format!(".{e} scripts")),
                "uasset" | "umap" => self.lost(format!(".{e} (only Unreal itself can read these; export them from the editor)")),
                "shader" | "shadergraph" | "shadersubgraph" | "gdshader" | "cginc" | "hlsl" => self.lost(format!(".{e} shaders (a material that uses one keeps what its inputs say)")),
                _ => self.lost(if e.is_empty() { "files with no ending".into() } else { format!(".{e}") }),
            }
        }
        let mut scenes: Vec<String> = self.docs.keys().cloned().collect();
        scenes.sort();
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
        // a shader changed for another keeps the pictures of the one before
        if m.base_tex.as_deref().is_some_and(|t| self.src(&p, t).is_none()) {
            if let Some((t, uv)) = std::mem::take(&mut m.others).into_iter().find(|o| self.src(&p, &o.0).is_some()) { m.base_tex = Some(t); m.uv = uv; }
        }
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
        let p = self.base.join(f);
        if std::fs::metadata(&p).map_or(0, |m| m.len()) > 256 << 20 { return false; }
        let Ok(t) = std::fs::read_to_string(&p) else { return false };
        let list: Vec<(i64, Mesh)> = docs(&t).iter().filter(|d| d.class == 43).filter_map(|d| Some((d.id, Mesh::read(d)?))).collect();
        let Some(g) = self.meta(f).lines().find_map(|l| l.strip_prefix("guid:")).map(|g| g.trim().to_ascii_lowercase()) else { return false };
        if list.is_empty() { return false; }
        let at = place(f);
        let l = std::rc::Rc::new(Loose { at: at.rsplit_once('.').map_or(at.clone(), |x| x.0.into()), list });
        if self.job.to != To::Godot { for i in 0..l.list.len() { self.loose_obj(&l, i); } }
        self.loose.insert(g, l);
        self.count("loose meshes");
        true
    }
    /// The place of a loose mesh, written out when a scene first shows it.
    fn loose_obj(&mut self, l: &Loose, i: usize) -> Option<String> {
        let at = format!("{}{}.obj", l.at, if l.list.len() == 1 { String::new() } else { format!(".{i}") });
        if !self.job.wrote.iter().any(|w| w.ends_with(&at)) { self.job.write(&at, l.list[i].1.obj().as_bytes()).ok()?; }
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
        let has = |k: &str| meta.lines().any(|l| l.trim() == k);
        let (pieces, z_up, unit) = fbx::pieces(&b).unwrap_or_default();
        // which of the project's materials each of the file's stands for: as its note says, else by name
        let mut ties: HashMap<String, String> = HashMap::new();
        let joined = docs(&format!("--- !u!0 &0\n{meta}"));
        let lines: &[String] = joined.first().map_or(&[], |d| &d.text);
        for w in lines.windows(5) { if let (Some(n), Some(s)) = (w[2].trim().strip_prefix("name: "), w.iter().find_map(|l| l.trim().strip_prefix("second: "))) { if let Some(a) = self.mats.get(&rf(s).guid) { ties.insert(n.trim_matches(['\'', '"']).into(), a.clone()); } } }
        let used: HashSet<String> = pieces.iter().flat_map(|p| p.mats.iter().cloned()).filter(|n| !n.is_empty()).collect();
        for n in &used { if !ties.contains_key(n) { if let Some(a) = self.stems.get(&n.to_lowercase()) { ties.insert(n.clone(), a.clone()); } } }
        if !has("materialImportMode: 0") && !has("importMaterials: 0") && used.iter().any(|n| !ties.contains_key(n)) {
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
            let n = node(&n);
            if save && !name(p).is_empty() && !p.skinned && seen.insert(n.clone()) && self.job.to == To::Godot { self.job.meshes.push((n, r.clone())); }
            res.push(r);
        }
        let mut list: Vec<(String, String)> = ties.iter().map(|(a, b)| (a.clone(), b.clone())).collect();
        list.sort();
        self.job.tied(&b, &at, &list)?;
        self.count("models");
        if !save { return Ok(()); }
        let mut ids = HashMap::new();
        for (i, p) in pieces.iter().enumerate() { for n in [p.path.last(), Some(&p.mesh)].into_iter().flatten() { ids.entry(xxh(format!("Type:Mesh->{n}0").as_bytes())).or_insert(i); } }
        // numbers from before that, listed in the note
        for w in lines.windows(3) { if let (Some(i), Some(n)) = (w[1].trim().strip_prefix("43: ").or_else(|| w[0].trim().strip_prefix("43: ")).and_then(|x| x.parse::<i64>().ok()), w.iter().find_map(|l| l.trim().strip_prefix("second: "))) { if let Some(k) = pieces.iter().position(|p| p.path.last().is_some_and(|x| x == n)) { ids.entry(i).or_insert(k); } } }
        for l in lines { if let Some((i, n)) = l.trim().split_once(": ").and_then(|(a, n)| Some((a.parse::<i64>().ok().filter(|i| (4300000..4400000).contains(i))?, n))) { if let Some(k) = pieces.iter().position(|p| p.path.last().is_some_and(|x| x == n)) { ids.entry(i).or_insert(k); } } }
        for i in 0..pieces.len() { ids.entry(4300000 + 2 * i as i64).or_insert(i); }
        let scale: f64 = joined.first().map_or(1.0, |d| d.num("globalScale", 1.0));
        let k = if meta.is_empty() || !has("useFileScale: 0") { scale } else { scale / unit.max(1e-9) };
        self.fbx.insert(guid.into(), std::rc::Rc::new(Model { at, pieces, res, ids, k, z_up: z_up && !has("bakeAxisConversion: 1"), ties }));
        Ok(())
    }
    /// A prefab or scene of Unity's as a Godot scene.
    fn scene(&mut self, f: &str) -> Result<std::rc::Rc<Scene>, String> {
        if let Some(s) = self.scenes.get(f) { return Ok(s.clone()); }
        let d = self.docs.get(f).cloned().ok_or("not read")?;
        if self.doing.len() > 60 || !self.doing.insert(f.into()) { return Err("holds itself".into()); }
        let mut w = Writer::new(f, &d);
        let r = w.all(self, f);
        self.doing.remove(f);
        r?;
        let mut s = w.out;
        let base = place(f);
        s.at = format!("{}.tscn", base.rsplit_once('.').map_or(base.as_str(), |x| x.0));
        if s.paths.len() > 200_000 { s.paths.clear(); s.base.clear(); }
        let t = w.text;
        let head: String = w.ext.iter().map(|(p, kind, id)| format!("[ext_resource type=\"{kind}\" path=\"{}\" id=\"{id}\"]\n", quoted(&self.job.res(p)))).collect();
        let text = format!("[gd_scene format=3]\n\n{head}\n{}{t}", w.subs.concat());
        self.job.write(&s.at, text.as_bytes())?;
        self.count(if ext(f) == "unity" { "scenes" } else { "prefabs" });
        let s = std::rc::Rc::new(s);
        self.scenes.insert(f.into(), s.clone());
        Ok(s)
    }
    /// The shape of a mesh, kept once beside its model.
    fn shape(&mut self, m: &Model, i: usize, convex: bool) -> Result<Option<String>, String> {
        let at = format!("{}.{}.tres", m.res[i].trim_end_matches(".mesh.res"), if convex { "hull" } else { "trimesh" });
        self.shaped(at, &m.pieces[i].tris, m.k, convex)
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

/// One change a prefab makes to another it holds.
struct Change { of: i64, key: String, value: String, rf: Ref }
fn changes(d: &Doc) -> Vec<Change> {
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
struct Writer<'a> {
    name: String, docs: &'a [Doc], by: HashMap<i64, &'a Doc>, comps: HashMap<i64, Vec<&'a Doc>>, kids: HashMap<i64, Vec<i64>>, insts: HashMap<i64, Vec<&'a Doc>>,
    bones: HashSet<i64>, dim: HashSet<i64>, keep: HashMap<i64, bool>, seen: HashSet<i64>,
    ext: Vec<(String, &'static str, usize)>, subs: Vec<String>, text: String, out: Scene, taken: HashSet<String>, skins: BTreeMap<String, Vec<(i64, Vec<Ref>, bool)>>,
}
impl<'a> Writer<'a> {
    fn new(f: &str, docs: &'a [Doc]) -> Writer<'a> {
        let mut w = Writer { name: stem(f).into(), docs, by: docs.iter().map(|d| (d.id, d)).collect(), comps: Default::default(), kids: Default::default(), insts: Default::default(), bones: Default::default(), dim: Default::default(), keep: Default::default(), seen: Default::default(), ext: vec![], subs: vec![], text: String::new(), out: Default::default(), taken: Default::default(), skins: Default::default() };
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
            }
        }
        w.bones.remove(&0);
        w
    }
    fn res(&mut self, p: &str, kind: &'static str) -> String {
        let id = match self.ext.iter().find(|e| e.0 == p) { Some(e) => e.2, None => { self.ext.push((p.into(), kind, self.ext.len() + 1)); self.ext.len() } };
        format!("ExtResource(\"{id}\")")
    }
    fn sub(&mut self, kind: &str, body: &str) -> String {
        let id = self.subs.len() + 1;
        self.subs.push(format!("[sub_resource type=\"{kind}\" id=\"s{id}\"]\n{body}\n"));
        format!("SubResource(\"s{id}\")")
    }
    /// A name no brother has, and the path to it.
    fn path(&mut self, parent: Option<&str>, name: &str) -> (String, String) {
        let n = node(name);
        let Some(p) = parent else { return (n, ".".into()) };
        for k in 1.. {
            let t = if k == 1 { n.clone() } else { format!("{n}_{k}") };
            let full = if p == "." { t.clone() } else { format!("{p}/{t}") };
            if self.taken.insert(full.clone()) { return (t, full); }
        }
        unreachable!()
    }
    fn head(&mut self, name: &str, what: &str, parent: Option<&str>) {
        let _ = writeln!(self.text, "\n[node name=\"{}\"{what}{}]", quoted(name), parent.map_or(String::new(), |p| format!(" parent=\"{}\"", quoted(p))));
    }
    fn all(&mut self, c: &mut Carry, f: &str) -> Result<(), String> {
        let roots: Vec<i64> = self.kids.get(&0).cloned().unwrap_or_default();
        let insts: Vec<&Doc> = self.insts.get(&0).cloned().unwrap_or_default();
        if roots.iter().all(|r| self.by[r].class == 224) && insts.is_empty() { return Err("user interface".into()); }
        let one = roots.len() + insts.len() == 1;
        self.out.name = self.name.clone();
        let whole = if one { None } else { let n = node(&self.name); self.head(&n, " type=\"Node3D\"", None); Some(".") };
        for r in &roots { if one { self.out.root_t = *r; self.out.root = Trs::of(self.by[r]); } self.go(c, *r, whole, 0); }
        for i in insts { self.inst(c, i, whole)?; }
        self.skinned(c);
        let _ = f;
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
    fn go(&mut self, c: &mut Carry, t: i64, parent: Option<&str>, deep: u32) {
        if deep > 200 || !self.seen.insert(t) || !self.kept(t, false, 0) && parent.is_some() { return; }
        let d = self.by[&t];
        let go = d.rf("m_GameObject").id;
        let g = self.by.get(&go).copied();
        let comps = self.comps.get(&go).cloned().unwrap_or_default();
        let name = g.and_then(|g| g.get("m_Name")).unwrap_or("Node").trim_matches(['"', '\'']).to_string();
        let (name, path) = self.path(parent, &name);
        let active = g.is_none_or(|g| g.num("m_IsActive", 1.0) != 0.0);
        let trs = Trs::of(d);
        let filter = comps.iter().find(|x| x.class == 33).map(|x| x.rf("m_Mesh"));
        let show = comps.iter().find(|x| x.class == 23);
        let hidden = show.is_some_and(|r| r.num("m_Enabled", 1.0) == 0.0 || self.dim.contains(&r.id));
        let mats: Vec<Ref> = show.map(|r| r.list("m_Materials").into_iter().map(rf).collect()).unwrap_or_default();
        let mut body = String::new();
        if !is_id(&trs.m()) { let _ = writeln!(body, "transform = {}", text_of(&trs.m())); }
        if !active { body += "visible = false\n"; }
        let mesh = match (filter, show) { (Some(m), Some(_)) if m.id != 0 => self.mesh(c, &m, &mats), _ => None };
        match mesh {
            // its own node if the mesh lies in it as it is
            Some((fix, b)) if is_id(&fix) && !hidden => { self.head(&name, " type=\"MeshInstance3D\"", parent); self.text += &body; self.text += &b; }
            m => {
                self.head(&name, " type=\"Node3D\"", parent);
                self.text += &body;
                if let Some((fix, b)) = m {
                    let (n, _) = self.path(Some(&path), "Mesh");
                    self.head(&n, " type=\"MeshInstance3D\"", Some(&path));
                    let _ = writeln!(self.text, "transform = {}", text_of(&fix));
                    if hidden { self.text += "visible = false\n"; }
                    self.text += &b;
                }
            }
        }
        for id in [t, go].into_iter().chain(comps.iter().map(|x| x.id)) { self.out.paths.insert(id, path.clone()); }
        self.out.base.insert(t, trs);
        self.solid(c, &comps, &path);
        for x in &comps {
            match x.class {
                137 => {
                    let m = x.rf("m_Mesh");
                    let mats = x.list("m_Materials").into_iter().map(rf).collect();
                    let on = active && x.num("m_Enabled", 1.0) != 0.0 && !self.dim.contains(&x.id);
                    self.skins.entry(m.guid).or_default().push((m.id, mats, on));
                }
                108 => self.light(c, x, &path),
                20 => { let (n, _) = self.path(Some(&path), "Camera"); self.head(&n, " type=\"Camera3D\"", Some(&path)); let _ = writeln!(self.text, "{BACK}fov = {}", fl(x.num("field of view", 60.0) as f32)); }
                n => if !class(n).is_empty() { c.lost(class(n)); },
            }
        }
        if comps.iter().any(|x| x.class == 205) { c.job.near.insert("levels of detail: the nearest is shown, the rest are hidden (Godot makes its own)".into()); }
        let kids = self.kids.get(&t).cloned().unwrap_or_default();
        for k in kids { self.go(c, k, Some(&path), deep + 1); }
        for i in self.insts.get(&t).cloned().unwrap_or_default() { if let Err(e) = self.inst(c, i, Some(&path)) { c.lost(format!("held prefabs: {e}")); } }
    }
    /// How a mesh lies in its node, and what the node says of it.
    fn mesh(&mut self, c: &mut Carry, m: &Ref, mats: &[Ref]) -> Option<(M, String)> {
        if m.guid.starts_with("0000000000000000") {
            let (kind, body) = match m.id { 10202 => ("BoxMesh", ""), 10207 => ("SphereMesh", ""), 10208 => ("CapsuleMesh", ""), 10206 => ("CylinderMesh", ""), 10209 => ("PlaneMesh", "size = Vector2(10, 10)\n"), _ => { c.lost("of Unity's built-in meshes"); return None; } };
            let s = self.sub(kind, body);
            return Some((facts::ID, format!("mesh = {s}\n{}", self.over(c, mats, &[], &Default::default()))));
        }
        if let Some(l) = c.loose.get(&m.guid).cloned() {
            if let Some(at) = l.list.iter().position(|q| q.0 == m.id).and_then(|i| c.loose_obj(&l, i)) { let r = self.res(&at, "ArrayMesh"); return Some((facts::ID, format!("mesh = {r}\n{}", self.over(c, mats, &[], &Default::default())))); }
        }
        let Some(x) = c.fbx.get(&m.guid).cloned() else { c.lost("meshes that are not in a model file of the project"); return None; };
        let i = match x.ids.get(&m.id) { Some(i) => *i, None if x.pieces.len() == 1 => 0, None => { c.lost("meshes not found in their model"); return None; } };
        Some((fix(&x), self.drawn(c, &x, i, mats)))
    }
    fn drawn(&mut self, c: &Carry, x: &Model, i: usize, mats: &[Ref]) -> String {
        let r = self.res(&x.res[i], "ArrayMesh");
        format!("mesh = {r}\n{}", self.over(c, mats, &x.pieces[i].mats, &x.ties))
    }
    /// Materials that are not the ones the model brings.
    fn over(&mut self, c: &Carry, mats: &[Ref], own: &[String], ties: &HashMap<String, String>) -> String {
        let mut o = String::new();
        for (i, m) in mats.iter().enumerate().take(64) {
            let Some(at) = c.mats.get(&m.guid) else { continue };
            if own.get(i).and_then(|n| ties.get(n)) == Some(at) { continue; }
            let at = at.clone();
            let _ = writeln!(o, "surface_material_override/{i} = {}", self.res(&at, "Material"));
        }
        o
    }
    fn solid(&mut self, c: &mut Carry, comps: &[&Doc], path: &str) {
        for (trigger, kind, name) in [(false, "StaticBody3D", "Body"), (true, "Area3D", "Area")] {
            let mine: Vec<&&Doc> = comps.iter().filter(|x| matches!(x.class, 64 | 65 | 135 | 136) && (x.num("m_IsTrigger", 0.0) != 0.0) == trigger).collect();
            let mut body: Option<String> = None;
            for x in mine {
                let p = x.xyz("m_Center", [0.0; 3]);
                let mut at = Trs { p, ..Default::default() };
                let f = |v: f64| fl(v.abs() as f32);
                let shape = match x.class {
                    65 => { let s = x.xyz("m_Size", [1.0; 3]); self.sub("BoxShape3D", &format!("size = Vector3({}, {}, {})\n", f(s[0]), f(s[1]), f(s[2]))) }
                    135 => self.sub("SphereShape3D", &format!("radius = {}\n", f(x.num("m_Radius", 0.5)))),
                    136 => {
                        let r = 0.5f64.sqrt();
                        match x.num("m_Direction", 1.0) as i32 { 0 => at.q = [0.0, 0.0, r, r], 2 => at.q = [r, 0.0, 0.0, r], _ => {} }
                        let (rad, h) = (x.num("m_Radius", 0.5).abs(), x.num("m_Height", 2.0).abs());
                        self.sub("CapsuleShape3D", &format!("radius = {}\nheight = {}\n", f(rad), f(h.max(rad * 2.0))))
                    }
                    _ => {
                        let m = x.rf("m_Mesh");
                        let convex = x.num("m_Convex", 0.0) != 0.0;
                        if let Some(l) = c.loose.get(&m.guid).cloned() {
                            let Some(i) = l.list.iter().position(|q| q.0 == m.id) else { c.lost("mesh colliders whose mesh was not found"); continue };
                            let Ok(Some(s)) = c.shaped(format!("{}.{i}.{}.tres", l.at, if convex { "hull" } else { "trimesh" }), &l.list[i].1.tris(), 1.0, convex) else { continue };
                            self.res(&s, "Shape3D")
                        } else {
                        let Some(md) = c.fbx.get(&m.guid).cloned() else { if m.id != 0 { c.lost("mesh colliders whose mesh was not found"); } continue };
                        let Some(i) = md.ids.get(&m.id).copied().or((md.pieces.len() == 1).then_some(0)) else { c.lost("mesh colliders whose mesh was not found"); continue };
                        let Ok(Some(s)) = c.shape(&md, i, convex) else { continue };
                        self.res(&s, "Shape3D")
                        }
                    }
                };
                let b = match &body { Some(b) => b.clone(), None => { let (n, b) = self.path(Some(path), name); self.head(&n, &format!(" type=\"{kind}\""), Some(path)); body = Some(b.clone()); b } };
                let (n, _) = self.path(Some(&b), "Shape");
                self.head(&n, " type=\"CollisionShape3D\"", Some(&b));
                if !is_id(&at.m()) { let _ = writeln!(self.text, "transform = {}", text_of(&at.m())); }
                let _ = writeln!(self.text, "shape = {shape}");
                if x.num("m_Enabled", 1.0) == 0.0 { self.text += "disabled = true\n"; }
            }
        }
    }
    fn light(&mut self, c: &mut Carry, x: &Doc, path: &str) {
        let kind = match x.num("m_Type", 2.0) as i32 { 0 => "SpotLight3D", 1 => "DirectionalLight3D", 2 => "OmniLight3D", _ => { c.lost("area lights"); return; } };
        let (n, _) = self.path(Some(path), "Light");
        let col = x.xyz("m_Color", [1.0; 4]);
        let f = |v: f64| fl(v as f32);
        self.head(&n, &format!(" type=\"{kind}\""), Some(path));
        let _ = write!(self.text, "{BACK}light_color = Color({}, {}, {}, 1)\nlight_energy = {}\n", f(col[0]), f(col[1]), f(col[2]), f(x.num("m_Intensity", 1.0)));
        if x.get("m_Shadows").is_some() && x.text.iter().skip_while(|l| l.trim() != "m_Shadows:").nth(1).is_some_and(|l| !l.ends_with(": 0")) { self.text += "shadow_enabled = true\n"; }
        let r = f(x.num("m_Range", 10.0));
        match kind { "SpotLight3D" => { let _ = writeln!(self.text, "spot_range = {r}\nspot_angle = {}", f(x.num("m_SpotAngle", 30.0) / 2.0)); } "OmniLight3D" => { let _ = writeln!(self.text, "omni_range = {r}"); } _ => {} }
        c.job.near.insert("lights: brightness and fall-off differ between engines".into());
    }
    /// A prefab or model held in this one, with what is changed in it.
    fn inst(&mut self, c: &mut Carry, d: &'a Doc, parent: Option<&str>) -> Result<(), String> {
        if !self.seen.insert(d.id) { return Ok(()); }
        let src = d.older("m_SourcePrefab", "m_ParentPrefab").guid;
        let Some(f) = c.guid.get(&src).cloned() else { return Err("not in the project".into()) };
        let list = changes(d);
        let model = c.fbx.get(&src).cloned();
        let held = match (&model, ext(&f).as_str()) { (Some(m), _) => { let p = (m.pieces.len() == 1 && !m.pieces[0].skinned).then(|| &m.pieces[0]); std::rc::Rc::new(Scene { at: m.at.clone(), name: stem(&f).into(), root_t: ROOT_T, root: Trs { s: p.filter(|p| p.path.len() == 1).map_or([1.0; 3], |p| p.scale), ..Default::default() }, paths: [(ROOT_T, ".".to_string()), (ROOT_GO, ".".into()), (400000, ".".into()), (100000, ".".into())].into(), base: Default::default() }) } (None, "prefab") => c.scene(&f)?, _ => return Err(format!("a .{} file", ext(&f))) };
        let root = |id: i64| id == held.root_t || model.is_some() && matches!(id, ROOT_T | 400000);
        let mut at = held.root;
        let (mut name, mut on, mut mats, mut inner): (String, bool, BTreeMap<usize, Ref>, BTreeMap<i64, Vec<&Change>>) = (held.name.clone(), true, Default::default(), Default::default());
        for x in &list {
            let slot = x.key.strip_prefix("m_Materials.Array.data[").and_then(|r| r.strip_suffix(']')?.parse::<usize>().ok()).filter(|i| *i < 64);
            let at_root = held.paths.get(&x.of).is_some_and(|p| p == ".");
            match x.key.as_str() {
                "m_Name" if at_root => name = x.value.trim_matches(['"', '\'']).into(),
                "m_IsActive" if at_root => on = x.value != "0",
                _ if root(x.of) && x.value.parse().is_ok_and(|v| at.set(&x.key, v)) => {}
                _ if slot.is_some() && (at_root || model.is_some()) => { mats.insert(slot.unwrap(), x.rf.clone()); }
                k if k.starts_with("m_LocalEulerAngles") || k == "m_RootOrder" || k.starts_with("m_LocalPosition") && root(x.of) || k.starts_with("m_StaticEditorFlags") || k.contains("Lightmap") || k == "m_Layer" || k == "m_TagString" => {}
                _ if held.paths.contains_key(&x.of) && (slot.is_some() || x.key == "m_IsActive" || x.key.starts_with("m_Local")) => inner.entry(x.of).or_default().push(x),
                _ => c.lost("changes to parts of a held prefab"),
            }
        }
        let (name, path) = self.path(parent, &name);
        let list: Vec<Ref> = (0..mats.keys().max().map_or(0, |m| m + 1)).map(|i| mats.get(&i).cloned().unwrap_or_default()).collect();
        let one = model.as_ref().filter(|m| m.pieces.iter().filter(|p| !fbx::is_collision(p.path.last().map_or("", |x| x))).count() == 1 && !m.pieces.iter().any(|p| p.skinned));
        let mut body = String::new();
        if !is_id(&at.m()) { let _ = writeln!(body, "transform = {}", text_of(&at.m())); }
        if !on { body += "visible = false\n"; }
        if let Some(m) = one {
            let i = m.pieces.iter().position(|p| !fbx::is_collision(p.path.last().map_or("", |x| x))).unwrap_or(0);
            let (fx, b) = (fix(m), self.drawn(c, m, i, &list));
            if is_id(&fx) { self.head(&name, " type=\"MeshInstance3D\"", parent); self.text += &body; self.text += &b; }
            else { self.head(&name, " type=\"Node3D\"", parent); self.text += &body; let (n, _) = self.path(Some(&path), "Mesh"); self.head(&n, " type=\"MeshInstance3D\"", Some(&path)); let _ = writeln!(self.text, "transform = {}", text_of(&fx)); self.text += &b; }
        } else {
            let r = self.res(&held.at, "PackedScene");
            let what = format!(" instance={r}");
            if let Some(m) = model.as_ref().filter(|m| m.k != 1.0) { let s = m.k; body = format!("transform = {}\n", text_of(&facts::mul(&at.m(), &[[s, 0.0, 0.0, 0.0], [0.0, s, 0.0, 0.0], [0.0, 0.0, s, 0.0]]))) + if on { "" } else { "visible = false\n" }; }
            else if body.is_empty() && !is_id(&held.root.m()) { body = format!("transform = {}\n", text_of(&at.m())); }
            self.head(&name, &what, parent);
            self.text += &body;
            if model.is_none() { let o = self.over(c, &list, &[], &Default::default()); self.text += &o; }
            else if !list.is_empty() { c.lost("materials changed on a held model of several pieces"); }
        }
        let full = |p: &str| if p == "." { path.clone() } else if path == "." { p.to_string() } else { format!("{path}/{p}") };
        let mix = |id: i64| (d.id ^ id) & i64::MAX;
        for (id, p) in &held.paths { self.out.paths.insert(mix(*id), full(p)); self.taken.insert(full(p)); }
        for (id, b) in &held.base { self.out.base.insert(mix(*id), *b); }
        self.out.base.insert(mix(held.root_t), at);
        if path == "." { self.out.root_t = mix(held.root_t); self.out.root = at; self.out.paths.insert(self.out.root_t, ".".into()); }
        for (id, v) in inner {
            let p = full(&held.paths[&id]);
            let mut t = held.base.get(&id).copied();
            let (mut moved, mut o, mut list) = (false, String::new(), Vec::new());
            for x in v {
                if x.key == "m_IsActive" { let _ = writeln!(o, "visible = {}", x.value != "0"); }
                else if let Some(i) = x.key.strip_prefix("m_Materials.Array.data[").and_then(|r| r.strip_suffix(']')?.parse::<usize>().ok()).filter(|i| *i < 64) { if list.len() <= i { list.resize(i + 1, Ref::default()); } list[i] = x.rf.clone(); }
                else if let (Some(t), Ok(v)) = (&mut t, x.value.parse()) { moved |= t.set(&x.key, v); }
            }
            if let (Some(t), true) = (t, moved) { let _ = writeln!(o, "transform = {}", text_of(&t.m())); self.out.base.insert(mix(id), t); }
            o += &self.over(c, &list, &[], &Default::default());
            if o.is_empty() || p == "." { continue; }
            let (up, n) = p.rsplit_once('/').map_or((".", p.as_str()), |x| x);
            let (up, n) = (up.to_string(), n.to_string());
            self.head(&n, "", Some(&up));
            self.text += &o;
        }
        // what hangs on it here
        for s in self.docs.iter().filter(|s| s.stripped && s.older("m_PrefabInstance", "m_PrefabInternal").id == d.id) {
            let p = self.out.paths.get(&s.id).cloned().or_else(|| held.paths.get(&s.older("m_CorrespondingSourceObject", "m_PrefabParentObject").id).map(|p| full(p))).unwrap_or(path.clone());
            if s.class == 4 {
                for k in self.kids.get(&s.id).cloned().unwrap_or_default() { self.go(c, k, Some(&p), 1); }
                for i in self.insts.get(&s.id).cloned().unwrap_or_default() { if let Err(e) = self.inst(c, i, Some(&p)) { c.lost(format!("held prefabs: {e}")); } }
            }
            if s.class == 1 { let v = self.comps.get(&s.id).cloned().unwrap_or_default(); self.solid(c, &v, &p); for x in v { if x.class == 108 { self.light(c, x, &p); } else if !class(x.class).is_empty() { c.lost(class(x.class)); } } }
        }
        Ok(())
    }
    /// Meshes moved by bones come with the skeleton of their file, once for each file.
    fn skinned(&mut self, c: &mut Carry) {
        for (g, v) in std::mem::take(&mut self.skins) {
            let Some(m) = c.fbx.get(&g).cloned() else { c.lost("meshes that are not in a model file of the project"); continue };
            let r = self.res(&m.at, "PackedScene");
            let (n, path) = self.path(Some("."), &format!("{}_rig", stem(&m.at)));
            self.head(&n, &format!(" instance={r}"), Some("."));
            let mut used: HashMap<usize, &(i64, Vec<Ref>, bool)> = HashMap::new();
            for s in &v { if let Some(i) = m.ids.get(&s.0) { used.insert(*i, s); } }
            for (i, p) in m.pieces.iter().enumerate() {
                let mut at: Vec<String> = p.at().iter().map(|x| node(x)).collect();
                let n = at.pop().unwrap_or_default();
                let up = at.iter().fold(path.clone(), |u, x| u + "/" + x);
                let mut o = String::new();
                match used.get(&i) { Some(s) if s.2 => o += &self.over(c, &s.1, &p.mats, &m.ties), _ => o += "visible = false\n" }
                if !o.is_empty() { self.head(&n, "", Some(&up)); self.text += &o; }
            }
            c.job.near.insert("characters: they come with their file's own skeleton in its resting pose; pieces not used are hidden".into());
        }
    }
}
/// Godot looks the other way along z.
const BACK: &str = "transform = Transform3D(-1, 0, 0, 0, 1, 0, 0, 0, -1, 0, 0, 0)\n";
/// What lies between a model's mesh as Godot holds it and as Unity does.
fn fix(m: &Model) -> M {
    let k = m.k;
    if m.z_up { [[k, 0.0, 0.0, 0.0], [0.0, 0.0, -k, 0.0], [0.0, k, 0.0, 0.0]] } else { [[k, 0.0, 0.0, 0.0], [0.0, k, 0.0, 0.0], [0.0, 0.0, k, 0.0]] }
}
pub fn to(s: &str) -> Result<To, String> { convert::to(s).map_err(|e| e.replace("--for", "--to")) }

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
    #[test]
    fn places_are_mirrored() {
        // a quarter turn to the right seen from above, in Unity's hand
        let r = 0.5f64.sqrt();
        let m = Trs { p: [1.0, 2.0, 3.0], q: [0.0, r, 0.0, r], s: [1.0, 1.0, 2.0] }.m();
        assert_eq!([m[0][3], m[1][3], m[2][3]], [-1.0, 2.0, 3.0]);
        // Unity sends its +z to +x there, which is -x here
        assert!((m[0][2] + 2.0).abs() < 1e-9 && m[2][2].abs() < 1e-9, "{m:?}");
        assert!(facts::det(&m) > 0.0);
    }
}
