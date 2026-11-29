//! Building the index: walk the sources, group files into assets, read facts, write the files a search uses.
//!
//! `index.tsv`  one asset a line, made to be grepped
//! `index.bin`  a word index over it, memory mapped by a search
//! `facts.tsv`  measured facts per file, so a re-index only opens what changed
use crate::facts::{self, fbx, godot, Facts};
use crate::same::{Is, Told};
use crate::util::*;
use crate::words;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::Instant;

pub struct Source { pub name: String, pub game: bool, pub path: PathBuf }
pub fn sources() -> Vec<Source> {
    let t = std::fs::read_to_string(home().join("sources.tsv")).unwrap_or_default();
    t.lines().filter_map(|l| {
        let c: Vec<&str> = l.split('\t').collect();
        (c.len() >= 3).then(|| Source { name: c[0].into(), game: c[1] == "game", path: c[2].into() })
    }).collect()
}
pub fn save_sources(s: &[Source]) -> std::io::Result<()> {
    std::fs::create_dir_all(home())?;
    let t: String = s.iter().map(|s| format!("{}\t{}\t{}\n", s.name, if s.game { "game" } else { "library" }, s.path.display())).collect();
    write_atomic(&home().join("sources.tsv"), t.as_bytes())
}

pub const KINDS: &[&str] = &["model", "anim", "sound", "ui", "texture", "material", "font", "scene", "vfx"];
/// `meta`: import settings (`NAME.meta`) lie beside it.
struct File { src: usize, rel: String, size: u64, mtime: u64, meta: bool }

/// Every asset file below `root`. Folder listings run on many threads, which is what makes a network share bearable.
fn walk(src: usize, root: &Path) -> Vec<File> {
    let todo = Mutex::new((vec![(root.to_path_buf(), Vec::<(String, bool)>::new())], 0usize));
    let (cv, out) = (Condvar::new(), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..threads().max(8) * 2 {
            s.spawn(|| loop {
                let (dir, ignore) = {
                    let mut g = todo.lock().unwrap();
                    loop {
                        if let Some(d) = g.0.pop() { g.1 += 1; break d; }
                        if g.1 == 0 { return; }
                        g = cv.wait(g).unwrap();
                    }
                };
                let (mut dirs, mut files) = (Vec::new(), Vec::new());
                let entries = crate::dir::list(&dir);
                let mut ignore = ignore;
                if entries.iter().any(|e| e.name == ".gitignore") {
                    ignore.extend(gitignore(&std::fs::read_to_string(dir.join(".gitignore")).unwrap_or_default()));
                }
                if !entries.iter().any(|e| e.name == ".gdignore" || e.name == ".afkignore") {
                    let base = dir.strip_prefix(root).unwrap_or(&dir).to_string_lossy().replace('\\', "/");
                    let metas: HashSet<String> = entries.iter().filter_map(|e| e.name.strip_suffix(".meta")).map(String::from).collect();
                    for e in entries {
                        let name = e.name;
                        if e.dir {
                            let skip = name.starts_with(['.', '#', '@']) || (name.starts_with('_') && dir == root)
                                || matches!(name.as_str(), "node_modules" | "Library" | "Temp" | "target" | "__MACOSX");
                            if !skip && !ignored(&ignore, &name, true) { dirs.push((dir.join(&name), ignore.clone())); }
                        } else if !name.starts_with("._") && ext(&name).is_some_and(wanted) && !ignored(&ignore, &name, false) {
                            let meta = metas.contains(&name);
                            let rel = if base.is_empty() { name } else { format!("{base}/{name}") };
                            if !rel.contains(['\t', '\n', '|']) { files.push(File { src, rel, size: e.size, mtime: e.mtime, meta }); }
                        }
                    }
                }
                if !files.is_empty() { out.lock().unwrap().extend(files); }
                let mut g = todo.lock().unwrap();
                g.0.extend(dirs);
                g.1 -= 1;
                cv.notify_all();
            });
        }
    });
    let mut v = out.into_inner().unwrap();
    v.sort_by(|a, b| a.rel.cmp(&b.rel));
    v
}
/// The simple part of .gitignore: plain names, `dir/`, `*.ext`. Patterns with a path inside are left alone.
fn gitignore(t: &str) -> Vec<(String, bool)> {
    t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with(['#', '!'])).filter_map(|l| {
        let dir = l.ends_with('/');
        let n = l.trim_matches('/');
        (!n.contains('/') && (!n.contains('*') || (n.starts_with("*.") && !n[1..].contains('*')))).then(|| (n.to_string(), dir))
    }).collect()
}
fn ignored(p: &[(String, bool)], name: &str, dir: bool) -> bool {
    p.iter().any(|(n, d)| (!d || dir) && (n == name || n.strip_prefix('*').is_some_and(|e| name.ends_with(e))))
}
fn ext(name: &str) -> Option<&str> { name.rsplit_once('.').map(|(_, e)| e) }
fn wanted(e: &str) -> bool { crate::exts::kind(e).is_some() }
/// The kind a file is by its ending, name and folders, before anything in it is read. A folder counts by any word of
/// its name (`RPG Icons`, `Character Animations`), except for scenes, whose folder is named for them alone. The first
/// `skip` folders (the pack's own, `depth` of them, and those every file of the pack sits in) count only by their whole
/// name: they are the pack's, not the file's; the folder a file sits in counts unless it is the pack's own. So is a
/// folder named with the pack's words alone.
fn kind_of(rel: &str, e: &str, pack: &str, depth: usize, skip: usize) -> &'static str {
    let k = crate::exts::kind(e).unwrap_or("model");
    let low = rel.to_ascii_lowercase();
    let dirs: Vec<&str> = low.split('/').rev().skip(1).collect();
    let n = dirs.len();
    // a folder named only with the pack's words (a product's folder) is the pack's too
    let own = crate::util::words(pack);
    let theirs = |d: &str| { let w = crate::util::words(d); !w.is_empty() && w.iter().all(|x| own.contains(x)) };
    let said: Vec<String> = rel.split('/').rev().skip(1).enumerate().filter(|(i, d)| (n - i > skip || (*i == 0 && n > depth)) && !theirs(d)).flat_map(|(_, d)| crate::util::words(d)).collect();
    let has = |l: &[&str]| dirs.iter().any(|d| l.contains(d));
    let says = |l: &[&str]| has(l) || said.iter().any(|w| l.contains(&w.as_str()));
    let base = low.rsplit('/').next().unwrap_or("");
    const FX: &[&str] = &["vfx", "fx", "particle", "particles", "effect", "effects"];
    match k {
        "texture" if says(&["ui", "sprite", "sprites", "icon", "icons", "hud", "interface", "gui"]) => "ui",
        "model" if e == "fbx" && (says(&["animation", "animations", "anim", "anims", "motion", "motions", "mocap", "clip", "clips"]) || base.starts_with("a_") || base.contains('@')) => "anim",
        "model" if e == "unity" => "scene",
        "model" if matches!(e, "tscn" | "prefab") && (says(FX) || base.starts_with("fx_")) => "vfx",
        // a mesh a particle system sends out or an effect lays over a thing is no thing of its own
        "model" if matches!(e, "fbx" | "glb" | "gltf" | "obj") && (says(FX) || base.starts_with("fx_") || {
            let s = base.rsplit_once('.').map_or(base, |x| x.0).trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ' || c == '_');
            s.ends_with("_particle") || s.ends_with("_particles") }) => "vfx",
        "model" if matches!(e, "tscn" | "prefab") && has(&["scenes", "demo", "demos", "maps", "levels"]) => "scene",
        "model" if e == "uasset" => match base.split('_').next() { Some("t") => "texture", Some("s" | "sc") => "sound", Some("a" | "am" | "bs") => "anim", Some("m" | "mi" | "mf") => "material", _ => "model" },
        k => k,
    }
}

/// The name an asset goes by, whichever file it came from, and whether this file is only its collision shape. A level
/// of detail (`_LOD0`, ` LOD1`, `-lod2`) and a collision shape (`_Collision`, `_Collider`, `-coll`, `UCX_`) are
/// builds of the thing they are named for.
fn stem(base: &str) -> (String, bool) {
    let (mut s, mut col) = (base.rsplit_once('.').map(|(a, _)| a).unwrap_or(base).to_string(), false);
    let cut = |b: u8| matches!(b, b'_' | b'-' | b' ' | b'.');
    loop {
        let low = s.to_ascii_lowercase();
        if let Some(i) = low.rfind("lod") {
            if i > 0 && cut(low.as_bytes()[i - 1]) && low[i + 3..].bytes().all(|b| b.is_ascii_digit() || cut(b)) { s.truncate(i - 1); continue; }
        }
        if let Some(t) = ["collision", "collider", "convex", "coll", "col"].iter().find(|t| low.ends_with(**t) && low.len() > t.len() + 1 && cut(low.as_bytes()[low.len() - t.len() - 1])) {
            s.truncate(s.len() - t.len() - 1);
            col = true;
            continue;
        }
        if ["ucx_", "ubx_"].iter().any(|t| low.starts_with(t)) { s.drain(..4); col = true; continue; }
        return (s.trim_end().to_string(), col);
    }
}
/// A name without its storage prefix (`SM_`, `SK `), lower case.
fn bare(s: &str) -> String {
    let low = s.to_lowercase();
    ["sm", "sk"].iter().find_map(|p| low.strip_prefix(p).filter(|r| r.starts_with(['_', '-', ' '])).map(|r| &r[1..])).unwrap_or(&low).to_string()
}
/// Numbered variants are one design: `Barrel_01`, `Barrel_02` -> `barrel`. So are a sprite's finishes: `Flag_Clean`, `Flag_Outline`.
fn design(name: &str, kind: &str) -> String {
    // split before it is lower-cased, so `WoodenChair` is two words
    let mut w: Vec<String> = crate::util::words(name);
    if w.len() > 1 && matches!(w[0].as_str(), "sm" | "sk") { w.remove(0); }
    if kind == "ui" { while w.len() > 2 && w.last().is_some_and(|x| is_num(x) || words::FINISH.contains(&x.as_str())) { w.pop(); } }
    // a version is no design of its own: `ChairV2`, `chair_v2`
    let keep: Vec<&str> = w.iter().enumerate().filter(|(k, s)| !is_num(s) && *s != "preset" && !(matches!(s.as_str(), "v" | "ver") && w.get(k + 1).is_some_and(|n| is_num(n)))).map(|(_, s)| s.as_str()).collect();
    if keep.is_empty() { bare(name) } else { keep.join(" ") }
}
/// A family is wider than a design: a trailing letter, finish or `alt` is a variant too: `Wall_A`, `Wall_B_Alt` -> `wall`.
pub fn family(name: &str, kind: &str) -> String {
    let d = design(name, kind);
    let mut w: Vec<&str> = d.split(' ').collect();
    while w.len() > 1 && w.last().is_some_and(|x| x.len() == 1 || words::FINISH.contains(x) || matches!(*x, "alt" | "var" | "variant")) { w.pop(); }
    w.join(" ")
}

#[derive(Default, Clone)]
pub struct Rec {
    pub id: u32, pub kind: String, pub name: String, pub pack: String, pub facts: Facts, pub flags: String, pub builds: String,
    pub variants: u32, pub also: String, pub games: String, pub src: String, pub paths: Vec<String>, pub beside: String, pub kin: String,
    /// Other ids it answers to, a comma between: what it would be called were it listed under another of its packs.
    pub also_ids: String,
}
impl Rec {
    /// Column order of index.tsv; its first line repeats it.
    pub const HEAD: &'static str = "id\tkind\tname\tpack\tw\th\td\ttris\tcolliders\tlods\tms\tpx\tvariants\tflags\tbuilds\tin_game\talso_in\tsource\ttextures\tpaths\ttags\tprint\tparts\tbeside\tkin\talso_ids";
    pub fn line(&self) -> String {
        let f = &self.facts;
        let n = |x: f32| if x > 0.0 { format!("{x:.2}") } else { String::new() };
        let u = |x: u32| if x > 0 { x.to_string() } else { String::new() };
        let px = if f.px[0] > 0 { format!("{}x{}", f.px[0], f.px[1]) } else { String::new() };
        [format!("{:08x}", self.id), self.kind.clone(), self.name.clone(), self.pack.clone(), n(f.size[0]), n(f.size[1]), n(f.size[2]), u(f.tris),
            f.colliders.clone(), u(f.lods), u(f.ms), px, u(self.variants), self.flags.clone(), self.builds.clone(), self.games.clone(),
            self.also.clone(), self.src.clone(), f.textures.clone(), self.paths.join("|"), f.tags.clone(), f.print.clone(), f.parts.clone(), self.beside.clone(), self.kin.clone(), self.also_ids.clone()].join("\t")
    }
    pub fn parse(l: &str) -> Option<Rec> {
        let c: Vec<&str> = l.trim_end_matches('\n').split('\t').collect();
        if c.len() < 20 { return None; }
        let f = |i: usize| c[i].parse().unwrap_or(0.0);
        let u = |i: usize| c[i].parse().unwrap_or(0);
        let px = c[11].split_once('x').map(|(a, b)| [a.parse().unwrap_or(0), b.parse().unwrap_or(0)]).unwrap_or([0, 0]);
        Some(Rec { id: u32::from_str_radix(c[0], 16).ok()?, kind: c[1].into(), name: c[2].into(), pack: c[3].into(),
            facts: Facts { size: [f(4), f(5), f(6)], tris: u(7), colliders: c[8].into(), lods: u(9), ms: u(10), px, textures: c[18].into(), err: String::new(), tags: c.get(20).unwrap_or(&"").to_string(), print: c.get(21).unwrap_or(&"").to_string(), parts: c.get(22).unwrap_or(&"").to_string(), core: String::new(), ver: 0 },
            variants: u(12), flags: c[13].into(), builds: c[14].into(), games: c[15].into(), also: c[16].into(), src: c[17].into(),
            paths: c[19].split('|').map(|s| s.into()).collect(), beside: c.get(23).unwrap_or(&"").to_string(), kin: c.get(24).unwrap_or(&"").to_string(), also_ids: c.get(25).unwrap_or(&"").to_string() })
    }
    pub fn has(&self, flag: &str) -> bool { self.flags.split(' ').any(|f| f == flag) }
    /// The source a path of it is in and the path inside that source. A path in another source that holds its pack
    /// (a further build of it) is written `:SOURCE/PATH`; the rest are inside its own source.
    pub fn at<'a>(&'a self, p: &'a str) -> (&'a str, &'a str) { p.strip_prefix(':').and_then(|q| q.split_once('/')).unwrap_or((self.src.as_str(), p)) }
    /// The folders its first file sits in inside its pack, from the outermost.
    pub fn folders(&self) -> Vec<String> {
        let Some(p) = self.paths.first() else { return vec![] };
        let dir = p.rsplit_once('/').map_or("", |x| x.0);
        let segs: Vec<&str> = dir.split('/').collect();
        let start = segs.iter().position(|s| *s == self.pack).map_or(0, |i| i + 1);
        segs[start..].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect()
    }
    /// The sort of thing it is (`words::sort_of`): as a word of its name says, short or in full (`Veh_Pickup`); else as
    /// a folder it sits in says in full (`Characters/Knight`); else a character when it is measured rigged and humanoid.
    pub fn sort(&self) -> Option<&'static str> {
        // a prop that is a weapon is a weapon
        let named = crate::util::words(&self.name).into_iter().filter_map(|w| words::sort_of(&w)).min_by_key(|s| matches!(*s, "prop" | "item" | "environment"));
        let full = |w: &String| words::sort_of(w).filter(|s| singular(w) == *s);
        let tags = |t: &str| self.facts.tags.split(' ').any(|x| x == t);
        named.or_else(|| self.folders().iter().rev().flat_map(|f| crate::util::words(f)).find_map(|w| full(&w)))
            .or_else(|| (self.kind == "model" && tags("rigged") && tags("humanoid")).then_some("character"))
    }
}

/// `place`: the folder that tells it from a same-named thing of its pack, when there is one (it is part of its id).
/// `inside`: how many folders of its paths are the pack's own and those every file of the pack sits in.
struct Group { src: usize, kind: &'static str, pack: String, name: String, files: Vec<usize>, col: bool, place: String, depth: usize, inside: usize }

/// Folder names inside one pack, never the name of a pack in a folder of packs.
const PACK_INSIDE: &[&str] = &["assets", "fbx", "obj", "gltf", "glb", "prefabs", "meshes", "mesh", "source", "sources", "misc", "base", "sprites", "scenes", "prefab", "texture", "model", "sound", "art", "content"];

/// Whether a source is one pack (named after the source) or a folder of packs (named after their folders).
/// One pack: it says so (PACK.md, project.godot), it holds assets at its top, it has one folder, or a folder in it is named for what it holds.
fn one_pack(root: &Path, i: usize, files: &[File]) -> bool {
    if ["PACK.md", "project.godot"].iter().any(|m| root.join(m).is_file()) { return true; }
    let mut dirs: Vec<&str> = Vec::new();
    for f in files.iter().filter(|f| f.src == i) {
        match f.rel.split_once('/') {
            None => return true,
            Some((d, rest)) => {
                // models/x.fbx is a pack's own folder; models/forest/x.fbx is a folder of packs sorted by kind
                if !rest.contains('/') && words::KIND_DIRS.contains(&d.to_ascii_lowercase().as_str()) { return true; }
                if !dirs.contains(&d) { dirs.push(d); }
            }
        }
    }
    (dirs.len() == 1 && !words::KIND_DIRS.contains(&dirs[0].to_ascii_lowercase().as_str())) || dirs.iter().any(|d| PACK_INSIDE.contains(&d.to_ascii_lowercase().as_str()))
}

fn pack_of(s: &Source, one: bool, rel: &str) -> String {
    if s.game || one { return s.name.clone(); }
    let mut c = rel.split('/');
    let (a, b, third) = (c.next().unwrap_or(""), c.next(), c.next());
    match (b, third) {
        (Some(b), Some(_)) if words::KIND_DIRS.contains(&a.to_ascii_lowercase().as_str()) => b.into(),
        (Some(_), _) => a.into(),
        _ => s.name.clone(),
    }
}

/// How many leading folders of a path are a pack's folder, under a folder of packs.
fn pack_depth(s: &Source, one: bool, rel: &str) -> usize {
    if s.game || one { return 0; }
    let c: Vec<&str> = rel.split('/').collect();
    match c.len() {
        n if n >= 3 && words::KIND_DIRS.contains(&c[0].to_ascii_lowercase().as_str()) => 2,
        n if n >= 2 => 1,
        _ => 0,
    }
}
/// The folders, after `skip`, that every one of these paths sits in.
fn shared(paths: &[&str], skip: usize) -> usize {
    let Some(first) = paths.first() else { return 0 };
    fn dirs(p: &str, skip: usize) -> Vec<&str> { let mut v: Vec<&str> = p.split('/').collect(); v.pop(); v.into_iter().skip(skip).collect() }
    let mut n = dirs(first, skip);
    for p in &paths[1..] {
        let d = dirs(p, skip);
        let k = n.iter().zip(&d).take_while(|(a, b)| a == b).count();
        n.truncate(k);
        if n.is_empty() { break; }
    }
    n.len()
}

fn group(src: &[Source], files: &[File]) -> Vec<Group> {
    let one: Vec<bool> = src.iter().enumerate().map(|(i, s)| !s.game && one_pack(&s.path, i, files)).collect();
    let packs: Vec<String> = files.iter().map(|f| pack_of(&src[f.src], one[f.src], &f.rel)).collect();
    // the folders a whole pack sits in (a package's Assets, its maker's and its product's folders) are the pack's
    let mut of_pack: HashMap<(usize, &str, usize), Vec<&str>> = HashMap::new();
    for (i, f) in files.iter().enumerate() { of_pack.entry((f.src, packs[i].as_str(), pack_depth(&src[f.src], one[f.src], &f.rel))).or_default().push(&f.rel); }
    let inside: HashMap<(usize, &str, usize), usize> = of_pack.iter().map(|(k, v)| (*k, k.2 + if v.len() > 1 { shared(v, k.2) } else { 0 })).collect();
    // a pack two library sources hold is one pack: things are keyed by the first source that holds it
    let mut owner: HashMap<&str, usize> = HashMap::new();
    for (i, f) in files.iter().enumerate() { if !src[f.src].game { owner.entry(packs[i].as_str()).or_insert(f.src); } }
    let mut by: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<Group> = Vec::new();
    let mut cols = Vec::new();
    for (i, f) in files.iter().enumerate() {
        let (dir, base) = f.rel.rsplit_once('/').unwrap_or(("", &f.rel));
        let e = ext(base).unwrap_or("").to_ascii_lowercase();
        let depth = pack_depth(&src[f.src], one[f.src], &f.rel);
        let skip = inside[&(f.src, packs[i].as_str(), depth)];
        let kind = kind_of(&f.rel, &e, &packs[i], depth, skip);
        let (name, col) = stem(base);
        let pack = packs[i].clone();
        // the builds of one model sit in different folders; same-named sounds and pictures in two folders are two things
        let place = if matches!(kind, "model" | "vfx") { "" } else { dir };
        let held = if src[f.src].game || !place.is_empty() { f.src } else { owner.get(pack.as_str()).copied().unwrap_or(f.src) };
        let key = format!("{}\0{}\0{}\0{}\0{}", src[held].name, pack, kind, place, bare(&name));
        if col && kind == "model" { cols.push((key, i)); continue; }
        let g = *by.entry(key).or_insert_with(|| {
            out.push(Group { src: f.src, kind, pack, name, files: vec![], col: false, place: String::new(), depth, inside: skip });
            out.len() - 1
        });
        out[g].files.push(i);
    }
    for (k, i) in cols { if let Some(g) = by.get(&k) { if files[i].src == out[*g].src { out[*g].col = true; } out[*g].files.push(i); } }
    joined(src, files, &owner, &mut out);
    let mut split = Vec::new();
    let skips: Vec<usize> = files.iter().enumerate().map(|(i, f)| inside[&(f.src, packs[i].as_str(), pack_depth(&src[f.src], one[f.src], &f.rel))]).collect();
    for g in out.iter_mut().filter(|g| matches!(g.kind, "model" | "vfx")) { split.extend(apart(g, files, &skips)); }
    out.extend(split);
    out
}
/// A sound, picture or other thing told apart by its folder, of a pack a source added before holds too, is that source's
/// thing of its kind and name whose folder ends with the most of the same folders (two builds of a pack keep it under
/// different folders); with no folder alike, the only one of that name. A sole file at a source's top has an empty folder.
fn joined(src: &[Source], files: &[File], owner: &HashMap<&str, usize>, out: &mut Vec<Group>) {
    let dir = |g: &Group| g.files.first().map_or("", |i| files[*i].rel.rsplit_once('/').map_or("", |x| x.0));
    let mut theirs: HashMap<(&str, &str, String), Vec<usize>> = HashMap::new();
    for (k, g) in out.iter().enumerate() {
        if matches!(g.kind, "model" | "vfx") || src[g.src].game || owner.get(g.pack.as_str()) != Some(&g.src) { continue; }
        theirs.entry((g.pack.as_str(), g.kind, bare(&g.name))).or_default().push(k);
    }
    let tail = |a: &str, b: &str| a.rsplit('/').zip(b.rsplit('/')).take_while(|(x, y)| !x.is_empty() && x.eq_ignore_ascii_case(y)).count();
    let mut moves = Vec::new();
    for (k, g) in out.iter().enumerate() {
        if matches!(g.kind, "model" | "vfx") || src[g.src].game || owner.get(g.pack.as_str()).is_none_or(|o| *o == g.src) { continue; }
        let Some(v) = theirs.get(&(g.pack.as_str(), g.kind, bare(&g.name))) else { continue };
        let best = v.iter().copied().max_by_key(|o| (tail(dir(&out[*o]), dir(g)), std::cmp::Reverse(*o)));
        if let Some(o) = best.filter(|o| tail(dir(&out[*o]), dir(g)) > 0 || v.len() == 1) { moves.push((k, o)); }
    }
    for (k, o) in &moves { let f = std::mem::take(&mut out[*k].files); out[*o].files.extend(f); }
    out.retain(|g| !g.files.is_empty());
}
/// A model's builds sit in different folders, but two files of one format in two folders are two things (unless they
/// are one file twice, as large as each other). Each folder of the format found in the most folders keeps one; the
/// other files join the one whose folder they share the most of. The one that holds the file it was named by keeps
/// the id it had; each other is told apart by its folder. Its level-of-detail and collision files are not counted.
/// Only the files of the group's own source are split; those of another source of the pack join the part whose folders
/// inside the pack (after `skips[file]` of them) they share the most of, else the one that keeps the id.
fn apart(g: &mut Group, files: &[File], skips: &[usize]) -> Vec<Group> {
    let dir = |i: usize| files[i].rel.rsplit_once('/').map_or("", |x| x.0);
    let plain = |i: usize| { let b = files[i].rel.rsplit('/').next().unwrap_or(""); let s = b.rsplit_once('.').map_or(b, |x| x.0); !stem(b).1 && fbx::lod(s).is_none() };
    let own = |i: &usize| files[*i].src == g.src;
    let mut by_ext: BTreeMap<String, Vec<(&str, u64)>> = BTreeMap::new();
    for &i in g.files.iter().filter(|i| own(i) && plain(**i)) {
        let v = by_ext.entry(ext(&files[i].rel).unwrap_or("").to_ascii_lowercase()).or_default();
        if !v.iter().any(|x| x.0 == dir(i)) { v.push((dir(i), files[i].size)); }
    }
    let Some((_, anchors)) = by_ext.into_iter().filter(|(_, v)| v.len() > 1 && v.iter().any(|x| x.1 != v[0].1)).max_by_key(|(e, v)| (v.len(), std::cmp::Reverse(rank(&format!(".{e}"))))) else { return vec![] };
    let mut anchors: Vec<&str> = anchors.into_iter().map(|x| x.0).collect();
    anchors.sort();
    // a folder inside another (`FBX/` and `FBX/Vehicles/`, `Prefabs/` and `Prefabs/FixedScale/`) is another layer of one thing
    let within = |a: &str, b: &str| a.is_empty() || b.strip_prefix(a).is_some_and(|r| r.starts_with('/'));
    let all = anchors.clone();
    anchors.retain(|a| !all.iter().any(|b| b != a && (within(a, b) || within(b, a))));
    if anchors.len() < 2 { return vec![]; }
    let common = |a: &str, b: &str| a.split('/').zip(b.split('/')).take_while(|(x, y)| x == y).count();
    let mut parts: Vec<Vec<usize>> = vec![vec![]; anchors.len()];
    let mut others = Vec::new();
    for &i in &g.files {
        if !own(&i) { others.push(i); continue; }
        let d = dir(i);
        let k = anchors.iter().position(|a| *a == d).unwrap_or_else(|| (0..anchors.len()).max_by_key(|k| (common(anchors[*k], d), std::cmp::Reverse(*k))).unwrap_or(0));
        parts[k].push(i);
    }
    // the record keeps the id of the build that speaks for the whole
    let first = g.files.iter().copied().filter(own).min_by_key(|i| (rank(&files[*i].rel), files[*i].rel.len())).unwrap_or(0);
    let keep = parts.iter().position(|p| p.contains(&first)).unwrap_or(0);
    let inner = |d: &str, skip: usize| d.split('/').skip(skip).collect::<Vec<_>>().join("/");
    let held: Vec<String> = anchors.iter().map(|a| inner(a, g.inside)).collect();
    for i in others {
        let d = inner(dir(i), skips[i]);
        let k = (0..held.len()).max_by_key(|k| (common(&held[*k], &d), *k == keep, std::cmp::Reverse(*k))).unwrap_or(keep);
        parts[k].push(i);
    }
    let mut out = Vec::new();
    for (k, p) in parts.into_iter().enumerate() {
        if p.is_empty() { continue; }
        let col = p.iter().filter(|i| own(i)).any(|i| stem(files[*i].rel.rsplit('/').next().unwrap_or("")).1);
        if k == keep { g.files = p; g.col = col; continue; }
        let name = p.iter().filter(|i| own(i) && plain(**i)).map(|i| stem(files[*i].rel.rsplit('/').next().unwrap_or("")).0).next().unwrap_or_else(|| g.name.clone());
        out.push(Group { src: g.src, kind: g.kind, pack: g.pack.clone(), name, files: p, col, place: anchors[k].to_string(), depth: g.depth, inside: g.inside });
    }
    out
}

pub fn run(read_facts: bool) -> Result<(), String> {
    let src = sources();
    if src.is_empty() { return Err("no folders yet: afk add <folder>".into()); }
    let t0 = Instant::now();
    let mut files = Vec::new();
    for (i, s) in src.iter().enumerate() {
        if !s.path.is_dir() {
            return Err(format!("{} is not there ({}). Connect it, or take it out with: afk remove {}", s.path.display(), s.name, s.name));
        }
        files.extend(walk(i, &s.path));
    }
    eprintln!("{} files listed in {:.1}s", files.len(), t0.elapsed().as_secs_f32());
    let groups = group(&src, &files);
    let fpath = home().join("facts.tsv");
    let mut known = load_facts(&fpath);
    let key = |f: &File| format!("{}/{}", src[f.src].name, f.rel);
    let t1 = Instant::now();
    // a file another source's build of the same thing stands for: not compared, and measured only where that one is not
    let mut joins = vec![false; files.len()];
    for g in &groups { for i in &g.files { joins[*i] = files[*i].src != g.src; } }
    let was = known_sums(&src, &files, &joins);
    let n = write(&src, &files, &groups, &known, &was)?;
    eprintln!("{n} assets can be searched by name ({:.1}s)", t1.elapsed().as_secs_f32());
    if !read_facts { return Ok(()); }

    let mut todo: Vec<usize> = Vec::new();
    for g in &groups {
        let measured = g.files.iter().any(|i| matches!(ext(&files[*i].rel), Some("fbx" | "glb" | "gltf" | "tscn" | "prefab")));
        let said = g.files.iter().any(|i| !joins[*i] && known.get(&key(&files[*i])).is_some_and(|k| k.2.err.is_empty()));
        for i in &g.files {
            if joins[*i] && said { continue; }
            let f = &files[*i];
            let e = ext(&f.rel).unwrap_or("").to_ascii_lowercase();
            if !facts::can_read(&e) || (e == "obj" && measured) { continue; }
            let base = f.rel.rsplit('/').next().unwrap_or("");
            if stem(base).1 { continue; }
            if known.get(&key(f)).is_some_and(|k| k.0 == f.size && k.1 == f.mtime && !facts::stale(&e, &k.2, f.meta)) { continue; }
            todo.push(*i);
        }
    }
    if !todo.is_empty() {
        eprintln!("{} files to measure; stopping loses nothing, run `afk index` again to carry on", todo.len());
        let t2 = Instant::now();
        let mut log = std::fs::OpenOptions::new().create(true).append(true).open(&fpath).map_err(|e| e.to_string())?;
        let mut cache = godot::Cache::default();
        let mut pack = vec![""; files.len()];
        let mut what = vec![""; files.len()];
        for g in &groups { for i in &g.files { pack[*i] = &g.pack; what[*i] = g.kind; } }
        for (i, f) in files.iter().enumerate() {
            let Some(e) = ext(&f.rel) else { continue };
            if joins[i] || !matches!(e.to_ascii_lowercase().as_str(), "png" | "tga") { continue; }
            cache.add(pack[i], src[f.src].path.join(&f.rel));
        }
        let (mut buf, mut done, mut last) = (String::new(), 0usize, Instant::now());
        par(&todo, threads().max(8) * 2, |i| {
            let f = &files[*i];
            facts::read(&src[f.src].path.join(&f.rel), &ext(&f.rel).unwrap_or("").to_ascii_lowercase(), pack[*i], what[*i], &cache)
        }, |k, r| {
            let f = &files[todo[k]];
            buf.push_str(&format!("{}\t{}\t{}\t{}\n", key(f), f.size, f.mtime, r.line()));
            known.insert(key(f), (f.size, f.mtime, r));
            done += 1;
            if last.elapsed().as_secs() >= 3 {
                let _ = log.write_all(buf.as_bytes());
                buf.clear();
                eprint!("\r{done} of {} measured", todo.len());
                last = Instant::now();
            }
        });
        let _ = log.write_all(buf.as_bytes());
        eprintln!("\r{done} files measured in {:.1}s", t2.elapsed().as_secs_f32());
    }
    let sums = sums(&src, &files, &joins, was.clone())?;
    if !todo.is_empty() || sums != was { write(&src, &files, &groups, &known, &sums)?; }
    // drop lines for files that are gone, and older lines for files that changed
    let live: HashSet<String> = files.iter().map(key).collect();
    let mut t: Vec<String> = known.iter().filter(|(k, _)| live.contains(*k)).map(|(k, v)| format!("{k}\t{}\t{}\t{}\n", v.0, v.1, v.2.line())).collect();
    t.sort();
    write_atomic(&fpath, t.concat().as_bytes()).map_err(|e| e.to_string())?;
    eprintln!("done in {:.1}s", t0.elapsed().as_secs_f32());
    Ok(())
}

type Sums = Vec<String>;
fn coloured(tags: &str) -> bool { tags.split(' ').any(|t| facts::look::COLOURS.contains(&t)) }
fn known_sums(src: &[Source], files: &[File], joins: &[bool]) -> Sums {
    let old = std::fs::read_to_string(home().join("sums.tsv")).unwrap_or_default();
    let mut known: HashMap<&str, (u64, u64, &str)> = HashMap::new();
    for l in old.lines() {
        let c: Vec<&str> = l.split('\t').collect();
        if let [k, s, m, h] = c[..] { if let (Ok(s), Ok(m)) = (s.parse(), m.parse()) { known.insert(k, (s, m, h)); } }
    }
    let of = alike(files, joins);
    files.iter().zip(of).map(|(f, many)| match known.get(format!("{}/{}", src[f.src].name, f.rel).as_str()) { Some(k) if many && k.0 == f.size && k.1 == f.mtime => k.2.into(), _ => String::new() }).collect()
}
/// Which files are as large as another of their kind. One that is not cannot be a copy, and is not read.
/// A file in `joins` is neither.
fn alike(files: &[File], joins: &[bool]) -> Vec<bool> {
    let of = |f: &File| (ext(&f.rel).unwrap_or("").to_ascii_lowercase(), f.size);
    let mut many: HashMap<(String, u64), u32> = HashMap::new();
    for (f, _) in files.iter().zip(joins).filter(|x| !*x.1) { *many.entry(of(f)).or_default() += 1; }
    files.iter().zip(joins).map(|(f, j)| !*j && f.size > 0 && many[&of(f)] > 1).collect()
}
/// The sums of files that could be copies of one another.
fn sums(src: &[Source], files: &[File], joins: &[bool], mut out: Sums) -> Result<Sums, String> {
    let path = home().join("sums.tsv");
    let key = |f: &File| format!("{}/{}", src[f.src].name, f.rel);
    let of = alike(files, joins);
    let todo: Vec<usize> = (0..files.len()).filter(|i| of[*i] && out[*i].is_empty()).collect();
    if todo.is_empty() { return Ok(out); }
    let t = Instant::now();
    let mut log = std::fs::OpenOptions::new().create(true).append(true).open(&path).map_err(|e| e.to_string())?;
    let (mut buf, mut done, mut last) = (String::new(), 0usize, Instant::now());
    par(&todo, threads().max(8) * 2, |i| sum_of(&src[files[*i].src].path.join(&files[*i].rel)), |k, r| {
        done += 1;
        if let Some(h) = r {
            let f = &files[todo[k]];
            buf.push_str(&format!("{}\t{}\t{}\t{h}\n", key(f), f.size, f.mtime));
            out[todo[k]] = h;
        }
        if last.elapsed().as_secs() >= 3 {
            let _ = log.write_all(buf.as_bytes());
            buf.clear();
            eprint!("\r{done} of {} files as large as another compared", todo.len());
            last = Instant::now();
        }
    });
    let _ = log.write_all(buf.as_bytes());
    let mut all: Vec<String> = files.iter().zip(&out).filter(|x| !x.1.is_empty()).map(|(f, h)| format!("{}\t{}\t{}\t{h}\n", key(f), f.size, f.mtime)).collect();
    all.sort();
    write_atomic(&path, all.concat().as_bytes()).map_err(|e| e.to_string())?;
    eprintln!("\r{done} files as large as another compared in {:.1}s", t.elapsed().as_secs_f32());
    Ok(out)
}

type Known = HashMap<String, (u64, u64, Facts)>;
fn load_facts(p: &Path) -> Known {
    let t = std::fs::read_to_string(p).unwrap_or_default();
    t.lines().filter_map(|l| {
        let c: Vec<&str> = l.split('\t').collect();
        Some((c[0].to_string(), (c.get(1)?.parse().ok()?, c.get(2)?.parse().ok()?, Facts::parse(&c[3..])?)))
    }).collect()
}

fn write(src: &[Source], files: &[File], groups: &[Group], known: &Known, sums: &[String]) -> Result<usize, String> {
    let mut variants: HashMap<String, u32> = HashMap::new();
    let mut states: HashMap<String, [bool; 2]> = HashMap::new();
    let dkey: Vec<String> = groups.iter().map(|g| format!("{}\0{}\0{}", g.pack, g.kind, design(&g.name, g.kind))).collect();
    let split: Vec<(String, bool)> = groups.iter().map(|g| {
        let w = crate::util::words(&bare(&g.name));
        let (b, k): (Vec<_>, Vec<_>) = w.into_iter().filter(|x| !is_num(x)).partition(|x| words::BROKEN.contains(&x.as_str()));
        (format!("{}\0{}\0{}", g.pack, g.kind, k.join(" ")), !b.is_empty())
    }).collect();
    for i in 0..groups.len() {
        *variants.entry(dkey[i].clone()).or_default() += 1;
        states.entry(split[i].0.clone()).or_default()[split[i].1 as usize] = true;
    }
    let told: Vec<Told> = groups.iter().map(|g| {
        let mut t = Told::default();
        for i in g.files.iter().filter(|i| files[**i].src == g.src) { let f = &files[*i]; t.file(ext(&f.rel).unwrap_or(""), f.size, &sums[*i], known.get(&format!("{}/{}", src[f.src].name, f.rel)).map(|k| &k.2)); }
        t
    }).collect();
    let (in_game, taken) = games(src, groups, &told);
    let mut same: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
    let mut recs: Vec<Rec> = Vec::with_capacity(groups.len());
    let mut folders: Vec<String> = Vec::with_capacity(groups.len());
    // what each asset's id is made of, and the ids it would have under its other packs
    let (mut keys, mut others): (Vec<String>, Vec<Vec<u32>>) = (Vec::new(), Vec::new());
    for (i, g) in groups.iter().enumerate() {
        // a game's copy of a library asset is a mark on that asset, not a second result
        if taken[i] { continue; }
        // its own source's files speak for it; another source's of the same pack are further builds of it
        let (mut paths, mut joined): (Vec<&File>, Vec<&File>) = g.files.iter().map(|f| &files[*f]).partition(|f| f.src == g.src);
        paths.sort_by_key(|f| (rank(&f.rel), f.rel.len()));
        joined.sort_by_key(|f| (rank(&f.rel), f.rel.len()));
        let at = |f: &File, of: &str| if src[f.src].name == of { f.rel.clone() } else { format!(":{}/{}", src[f.src].name, f.rel) };
        if paths.is_empty() { continue; }
        // an engine keeps skeletons, shapes and more in the same kind of file as materials
        if g.kind == "material" && paths.iter().all(|f| known.get(&format!("{}/{}", src[f.src].name, f.rel)).is_some_and(|k| k.2.err.starts_with("not a material"))) { continue; }
        // the same file shipped in several packs is listed once
        let big = paths.iter().map(|f| f.size).max().unwrap_or(0);
        let tailed = |p: &str, pack: &str| p.strip_prefix(&format!("models/{pack}/")).unwrap_or(p).rsplit('/').take(3).collect::<Vec<_>>().join("/");
        let tail = tailed(&paths[0].rel, &g.pack);
        let sized_as = |g: &Group, n: u64| g.files.iter().map(|f| files[*f].size).max() == Some(n);
        let skins = |paths: &[&File]| paths.iter().filter_map(|f| known.get(&format!("{}/{}", src[f.src].name, f.rel))).map(|k| k.2.textures.clone()).find(|t| !t.is_empty());
        let dup = format!("{}\0{}", g.kind, bare(&g.name));
        let place = if matches!(g.kind, "model" | "vfx") { g.place.as_str() } else { paths[0].rel.rsplit_once('/').map(|x| x.0).unwrap_or("") };
        let key = format!("{}/{}/{}/{}/{}", src[g.src].name, g.pack, g.kind, place, bare(&g.name));
        let mine = in_game.get(&i).map(|v| v.as_slice()).unwrap_or_default();
        let twin = if src[g.src].game { None } else { same.get(&dup).into_iter().flatten().find(|(k, o)| {
            let was: &Group = &groups[*o];
            was.pack != g.pack && !src[was.src].game && match told[*o].is(&told[i]) {
                // painted from another picture it is another thing to look at
                Is::Same => g.kind != "model" || recs[*k].facts.textures.is_empty() || skins(&paths).is_none_or(|t| t == recs[*k].facts.textures),
                Is::Unknown => sized_as(was, big) && (big >= 4096 || tailed(&recs[*k].paths[0], &was.pack) == tail),
                _ => false,
            }
        }).copied() };
        if let Some((k, _)) = twin {
            others[k].push(id_of(&key));
            let r: &mut Rec = &mut recs[k];
            if !r.also.split(',').any(|p| p == g.pack) { r.also = if r.also.is_empty() { g.pack.clone() } else { format!("{},{}", r.also, g.pack) }; }
            // its own files too, so it can be handed out from the pack it was asked under (after the first pack's, which name it)
            if r.src == src[g.src].name { for f in paths.iter().chain(&joined) { let p = at(f, &r.src); if !r.paths.contains(&p) { r.paths.push(p); } } }
            for m in mine { if !r.games.split(',').any(|x| x == *m) { r.games = if r.games.is_empty() { m.to_string() } else { format!("{},{m}", r.games) }; } }
            continue;
        }
        same.entry(dup).or_default().push((recs.len(), i));
        let mut facts = Facts::default();
        let mut errs = 0;
        // another source's builds are read only when its own say nothing
        let read = |f: &&File| known.get(&format!("{}/{}", src[f.src].name, f.rel)).map(|k| &k.2);
        let said = paths.iter().filter_map(read).any(|k| k.err.is_empty());
        for f in paths.iter().chain(joined.iter().filter(|_| !said)) {
            let Some(k) = read(f) else { continue };
            if !k.err.is_empty() { errs += 1; }
            if facts.size == [0.0; 3] { facts.size = k.size; }
            if facts.tris == 0 { facts.tris = k.tris; }
            if facts.colliders.is_empty() { facts.colliders = k.colliders.clone(); }
            if facts.textures.is_empty() { facts.textures = k.textures.clone(); }
            if facts.px[0] == 0 { facts.px = k.px; }
            if facts.tags.is_empty() { facts.tags = k.tags.clone(); }
            // one file of a model may lack the picture another has
            else if g.kind == "model" && !coloured(&facts.tags) { for w in k.tags.split(' ').filter(|w| coloured(w)) { facts.tags += " "; facts.tags += w; } }
            if facts.core.is_empty() { facts.core = k.core.clone(); }
            if facts.parts.is_empty() { facts.parts = k.parts.clone(); }
            if facts.print.is_empty() { facts.print = k.print.clone(); }
            facts.lods = facts.lods.max(k.lods);
            facts.ms = facts.ms.max(k.ms);
        }
        if g.col && facts.colliders.is_empty() { facts.colliders = "separate".into(); }
        let by_name: HashSet<u32> = paths.iter().filter_map(|f| fbx::lod(f.rel.rsplit('/').next()?.rsplit_once('.')?.0)).collect();
        facts.lods = facts.lods.max(by_name.len() as u32);
        let mut builds: Vec<&str> = paths.iter().chain(&joined).filter_map(|f| ext(&f.rel)).collect();
        builds.dedup();
        builds.sort();
        builds.dedup();
        let mut flags = Vec::new();
        let st = states[&split[i].0];
        if split[i].1 { flags.push("broken"); }
        if st[0] && st[1] { flags.push("twin"); }
        // a prefab that only draws flat is a screen piece or an effect, whatever folder it sits in; its id stays as it was
        // so is a model file that draws nothing and has takes an animation, and a picture brought in as a sprite a sprite
        let tagged = |t: &str| facts.tags.split(' ').any(|x| x == t);
        let kind: &str = match (g.kind, facts.tags.split(' ').next()) {
            ("model" | "scene", Some("interface")) => "ui",
            ("model", Some("effect")) => "vfx",
            ("model", _) if facts.tris == 0 && facts.ms > 0 && paths.iter().any(|f| ext(&f.rel).is_some_and(|e| e.eq_ignore_ascii_case("fbx"))) => "anim",
            ("texture", _) if tagged("sprite") => "ui",
            (k, _) => k,
        };
        if kind == "model" && facts.size == [0.0; 3] { flags.push(if errs > 0 { "unmeasured" } else { "nosize" }); }
        let games = if src[g.src].game { g.pack.clone() } else { mine.join(",") };
        let first = &paths[0].rel;
        let id = id_of(&key);
        // the folders the whole pack sits in say nothing of this one; the one it sits in does, unless it is the pack's own
        let dirs: Vec<&str> = first.rsplit_once('/').map_or(vec![], |x| x.0.split('/').collect());
        folders.push(dirs[g.inside.min(dirs.len().saturating_sub(1)).max(g.depth).min(dirs.len())..].join("/"));
        recs.push(Rec { id, kind: kind.into(), name: g.name.clone(), pack: g.pack.clone(), facts, flags: flags.join(" "), builds: builds.join(" "),
            variants: variants[&dkey[i]], also: String::new(), games, src: src[g.src].name.clone(), paths: paths.iter().chain(&joined).map(|f| at(f, &src[g.src].name)).collect(), beside: String::new(), kin: String::new(), also_ids: String::new() });
        keys.push(key);
        others.push(Vec::new());
    }
    claim(&mut recs, &keys, others);
    scales(&mut recs);
    for r in recs.iter_mut() { let w = sized(r); if !w.is_empty() { if !r.facts.tags.is_empty() { r.facts.tags.push(' '); } r.facts.tags += &w.join(" "); } }
    felt(&mut recs);
    styled(&mut recs);
    near(&mut recs);
    crate::kin::kin(&mut recs);
    crate::same::link(&mut recs);
    store(&recs, &folders, &labels())
}
/// Settles ids. An asset answers to its own id and to those it would have under its other packs, so one saved earlier
/// holds when a pack earlier in order comes to ship the same file. An id is 32 bits: where two assets would have one
/// for their own, neither is called by it; each gets another, and asked for the shared one afk lists both. Another
/// asset's other id takes none away: looked up, an asset's own comes first.
fn claim(recs: &mut [Rec], keys: &[String], others: Vec<Vec<u32>>) {
    let mut own: HashMap<u32, u32> = HashMap::new();
    for r in recs.iter() { *own.entry(r.id).or_default() += 1; }
    // what a new id has to keep clear of
    let mut taken: HashSet<u32> = own.keys().copied().chain(others.iter().flatten().copied()).collect();
    for ((i, r), mut also) in recs.iter_mut().enumerate().zip(others) {
        if own.get(&r.id).is_some_and(|n| *n > 1) {
            also.push(r.id);
            r.id = (1..).map(|n: u32| id_of(&format!("{}\0{n}", keys[i]))).find(|x| !taken.contains(x)).unwrap();
            taken.insert(r.id);
        }
        also.retain(|x| *x != r.id);
        also.sort_unstable();
        also.dedup();
        r.also_ids = also.iter().map(|x| format!("{x:08x}")).collect::<Vec<_>>().join(",");
    }
}
/// Which library assets each game holds, and which of a game's things are copies of one. Of the assets called as it is,
/// the one that is the same; failing that, one of the same form; a name alone will do when nothing can be compared
/// and there is one asset of it. Files with the same sum are the same whatever they are called.
fn games<'a>(src: &[Source], groups: &'a [Group], told: &[Told]) -> (HashMap<usize, Vec<&'a str>>, Vec<bool>) {
    // a game may keep a sprite where its textures are
    let sort = |k: &'static str| if k == "ui" { "texture" } else { k };
    let mut called: HashMap<(&str, String), Vec<usize>> = HashMap::new();
    let mut summed: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, g) in groups.iter().enumerate().filter(|(_, g)| !src[g.src].game) {
        called.entry((sort(g.kind), bare(&g.name))).or_default().push(i);
        for s in told[i].sums() { summed.entry(s).or_default().push(i); }
    }
    let (mut out, mut taken): (HashMap<usize, Vec<&str>>, _) = (HashMap::new(), vec![false; groups.len()]);
    for (i, g) in groups.iter().enumerate().filter(|(_, g)| src[g.src].game) {
        let named = called.get(&(sort(g.kind), bare(&g.name))).map(|v| v.as_slice()).unwrap_or_default();
        let is: Vec<(Is, usize)> = named.iter().map(|o| (told[*o].is(&told[i]), *o)).collect();
        let best = is.iter().map(|x| x.0).fold(Is::Not, |a, b| if b > a { b } else { a });
        let mut of: Vec<usize> = match best {
            Is::Not => vec![],
            Is::Unknown if is.len() > 1 => vec![],
            _ => is.iter().filter(|x| x.0 == best).map(|x| x.1).collect(),
        };
        if of.is_empty() { of = told[i].sums().flat_map(|s| summed.get(s).into_iter().flatten().copied()).filter(|o| sort(groups[*o].kind) == sort(g.kind)).collect(); of.sort(); of.dedup(); }
        taken[i] = !of.is_empty();
        for o in of { let v = out.entry(o).or_default(); if !v.contains(&g.pack.as_str()) { v.push(&g.pack); } }
    }
    (out, taken)
}
/// How big a model is to a person. Not said where the file's scale is in doubt.
fn sized(r: &Rec) -> Vec<&'static str> {
    if r.kind != "model" || r.facts.size == [0.0; 3] || r.flags.contains("scale?") || r.flags.contains("x100?") || r.flags.contains("x0.01?") { return vec![]; }
    let [w, h, d] = r.facts.size;
    let (most, side) = (w.max(h).max(d), w.max(d));
    let mut v = Vec::new();
    v.push(match most { x if x < 0.06 => "coin-sized", x if x < 0.45 => "hand-sized", x if x < 1.3 => "furniture-sized", x if x < 2.6 => "person-sized", x if x < 7.0 => "car-sized", x if x < 30.0 => "building-sized", _ => "terrain-sized" });
    if most >= 0.45 { match h { x if (0.3..0.65).contains(&x) => v.push("knee-high"), x if (0.75..1.35).contains(&x) => v.push("waist-high"), x if (1.5..2.2).contains(&x) => v.push("head-high"), x if x < 0.12 && side > 0.9 => v.push("ground-level"), _ => {} } }
    v
}
/// afk's own tags of two words (`sized`, `STYLE` and the facts readers'). The index has each as one word (carsized),
/// and only the whole of it answers: never one half (a car-sized table is no car, a see-through window no see).
pub const TWO_WORD_TAGS: &[&str] = &[
    "coin-sized", "hand-sized", "furniture-sized", "person-sized", "car-sized", "building-sized", "terrain-sized",
    "knee-high", "waist-high", "head-high", "ground-level", "flat-coloured", "see-through", "custom-shader", "double-sided",
    "part-metal", "arms-raised", "gets-up", "in-place", "left-handed", "right-handed", "upper-body",
];
/// Whether an index word is one of `TWO_WORD_TAGS`.
pub fn two_word_tag(term: &[u8]) -> bool {
    static JOINED: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    JOINED.get_or_init(|| TWO_WORD_TAGS.iter().map(|t| singular(&crate::util::words(t).concat())).collect()).iter().any(|j| j.as_bytes() == term)
}
/// Tags of a model's style, from what is measured of it and of the materials and pictures it wears. Tags, not a genre.
pub const STYLE: &[&str] = &["flat-coloured", "detailed", "vivid", "muted", "dark", "light"];
/// A model's style, worked out at index time from facts already measured, so nothing is measured again:
/// - what it wears is the materials and pictures of its pack its file names (Barrel_Mat.tres is the material Barrel_Mat);
/// - `flat-coloured`: one of them is a colour chart (palette) or has no picture (untextured), and none is a detail picture;
/// - `detailed`: one of them is a detail picture (bumpy, a normal map), or it has six times the triangles that
///   models of its size (its `-sized` tag) have in the middle of the library, and at least 1500;
/// - `vivid`, `dark`, `light`: as one of them is tagged, else from its own colours, the most first: a strong hue is
///   vivid, black dark, white light;
/// - `muted`: one of them is muted or greyscale, and it is not vivid.
const ATLAS: u32 = 20;
fn styled(recs: &mut [Rec]) {
    // a name is matched as its bare name, any extension, any case: first in the model's own pack (or one that also has the file), then anywhere
    let bare = |n: &str| n.rsplit_once('.').filter(|(_, e)| !e.is_empty() && e.chars().all(|c| c.is_ascii_alphanumeric())).map_or(n, |x| x.0).to_ascii_lowercase();
    let looks = |t: &str| t.split(' ').any(|x| matches!(x, "palette" | "untextured" | "bumpy" | "normal" | "vivid" | "muted" | "greyscale" | "dark" | "light"));
    let mut named: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, r) in recs.iter().enumerate().filter(|(_, r)| matches!(r.kind.as_str(), "material" | "texture")) { named.entry(bare(&r.name)).or_default().push(i); }
    let resolve = |pack: &str, name: &str| -> Option<usize> {
        let all = named.get(&bare(name))?;
        let own: Vec<usize> = all.iter().copied().filter(|&i| recs[i].pack == pack || recs[i].also.split(',').any(|p| p == pack)).collect();
        let pool = if own.is_empty() { all } else { &own };
        pool.iter().copied().find(|&i| recs[i].kind == "material" && looks(&recs[i].facts.tags)).or_else(|| pool.iter().copied().find(|&i| recs[i].kind == "texture")).or_else(|| pool.first().copied())
    };
    // what each material or picture says of a look; a material that only says colours takes the look of the pictures it uses
    let mut eff: Vec<String> = recs.iter().map(|r| r.facts.tags.clone()).collect();
    for (i, r) in recs.iter().enumerate().filter(|(_, r)| r.kind == "material" && !looks(&r.facts.tags)) {
        for j in r.facts.textures.split(';').filter(|t| !t.is_empty()).filter_map(|t| resolve(&r.pack, t)).filter(|&j| recs[j].kind == "texture") {
            let t = if recs[j].facts.tags.split(' ').any(|x| matches!(x, "bumpy" | "normal")) { "normal" } else { recs[j].facts.tags.as_str() };
            if !t.is_empty() { eff[i].push(' '); eff[i] += t; }
        }
    }
    // a name no record answers to still counts: models of one pack that wear it are told apart by the name alone
    let mut gone: HashMap<String, usize> = HashMap::new();
    let mut gone_names: Vec<String> = Vec::new();
    let mut wears: Vec<Vec<usize>> = Vec::with_capacity(recs.len());
    for r in recs.iter() {
        let mut v: Vec<usize> = Vec::new();
        if r.kind == "model" {
            for t in r.facts.textures.split(';').filter(|t| !t.is_empty()) {
                let j = resolve(&r.pack, t).unwrap_or_else(|| { let k = format!("{}\0{}", r.pack, bare(t)); *gone.entry(k).or_insert_with(|| { gone_names.push(bare(t)); recs.len() + gone_names.len() - 1 }) });
                v.push(j);
            }
            v.sort_unstable(); v.dedup();
        }
        wears.push(v);
    }
    eff.resize(recs.len() + gone_names.len(), String::new());
    let name_of = |j: usize| if j < recs.len() { recs[j].name.to_ascii_lowercase() } else { gone_names[j - recs.len()].clone() };
    // one picture or material worn by a pack's many models is that pack's atlas: its models are flat in look, as painted
    let mut count: HashMap<(String, usize), u32> = HashMap::new();
    for (r, w) in recs.iter().zip(&wears) { for &j in w { *count.entry((r.pack.clone(), j)).or_default() += 1; } }
    let atlas: std::collections::HashSet<(String, usize)> = count.into_iter().filter(|&((_, j), n)| n >= ATLAS && !eff[j].split(' ').any(|x| matches!(x, "bumpy" | "normal")) && !["normal", "bump"].iter().any(|w| name_of(j).contains(w))).map(|(k, _)| k).collect();
    let flat = String::from("palette");
    let size_of = |r: &Rec| r.facts.tags.split(' ').find(|t| t.ends_with("-sized")).map(String::from);
    let mut by: HashMap<String, Vec<u32>> = HashMap::new();
    for r in recs.iter().filter(|r| r.kind == "model" && r.facts.tris > 0) { if let Some(s) = size_of(r) { by.entry(s).or_default().push(r.facts.tris); } }
    let mid: HashMap<String, u32> = by.into_iter().map(|(k, mut v)| { v.sort_unstable(); (k, v[v.len() / 2]) }).collect();
    for (ri, r) in recs.iter_mut().enumerate().filter(|(_, r)| r.kind == "model") {
        let mut on: Vec<&str> = Vec::new();
        let tags: Vec<&String> = wears[ri].iter().flat_map(|&j| std::iter::once(&eff[j]).chain(atlas.contains(&(r.pack.clone(), j)).then_some(&flat))).collect();
        let any = |w: &[&str]| tags.iter().any(|t| t.split(' ').any(|x| w.contains(&x)));
        let detail = any(&["bumpy", "normal"]);
        if any(&["palette", "untextured"]) && !detail { on.push("flat-coloured"); }
        let dense = r.facts.tris >= 1500 && size_of(r).and_then(|s| mid.get(&s).copied()).is_some_and(|m| r.facts.tris >= m.saturating_mul(6));
        if detail || dense { on.push("detailed"); }
        let first = r.facts.tags.split(' ').find(|t| facts::look::COLOURS.contains(t));
        let strong = |c: &str| matches!(c, "red" | "orange" | "yellow" | "green" | "teal" | "blue" | "purple" | "pink");
        let vivid = any(&["vivid"]) || first.is_some_and(strong);
        if vivid { on.push("vivid"); }
        else if any(&["muted", "greyscale"]) { on.push("muted"); }
        if any(&["dark"]) || first == Some("black") { on.push("dark"); }
        if any(&["light"]) || first == Some("white") { on.push("light"); }
        for w in on { if !r.facts.tags.split(' ').any(|t| t == w) { if !r.facts.tags.is_empty() { r.facts.tags.push(' '); } r.facts.tags += w; } }
    }
}
/// What each pack is about: the words its names use that other packs' seldom do.
fn looks(recs: &[Rec]) -> HashMap<&str, String> {
    let mut named: BTreeMap<&str, BTreeMap<String, std::collections::HashSet<String>>> = BTreeMap::new(); // pack -> word -> designs
    for r in recs.iter().filter(|r| matches!(r.kind.as_str(), "model" | "sound" | "ui" | "anim")) {
        let d = design(&r.name, &r.kind);
        for w in crate::util::words(&d) { if w.len() > 2 && !is_num(&w) { named.entry(&r.pack).or_default().entry(singular(&w)).or_default().insert(d.clone()); } }
    }
    let mut in_packs: HashMap<&str, u32> = HashMap::new();
    for w in named.values().flat_map(|v| v.keys()) { *in_packs.entry(w).or_default() += 1; }
    let mut out: HashMap<&str, Vec<String>> = HashMap::new();
    for (pack, v) in &named {
        let own = crate::util::words(pack);
        let mut t: Vec<(f32, &str)> = v.iter().filter(|(w, d)| d.len() > 1 && !own.iter().any(|o| singular(o) == **w) && !words::SHORT.iter().any(|s| s.0 == *w) && !words::STOP.contains(&w.as_str()) && !words::kind_word(w))
            .map(|(w, d)| (d.len() as f32 * (named.len() as f32 / in_packs[w.as_str()] as f32 + 1.0).ln(), w.as_str())).collect();
        t.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
        if !t.is_empty() { out.entry(pack).or_default().push(format!("about: {}", t.iter().take(12).map(|x| x.1).collect::<Vec<_>>().join(" "))); }
    }
    out.into_iter().map(|(p, v)| (p, v.join("; "))).collect()
}
/// What demo scenes put beside each model, the packs' own scenes voting. A scene keeps only what it holds.
fn near(recs: &mut [Rec]) {
    let mut votes: HashMap<(String, String), HashMap<String, f32>> = HashMap::new();
    for r in recs.iter_mut().filter(|r| r.kind == "scene") {
        let said = std::mem::take(&mut r.facts.parts);
        let mut held = vec![];
        for l in said.split(';') {
            let Some((a, n)) = l.split_once('>') else { continue };
            held.push(a);
            let e = votes.entry((r.pack.clone(), bare(a))).or_default();
            for (k, b) in n.split(',').enumerate() { *e.entry(b.to_string()).or_default() += 1.0 / (k + 2) as f32; }
        }
        r.facts.parts = held.into_iter().take(200).collect::<Vec<_>>().join(";");
    }
    for r in recs.iter_mut().filter(|r| r.kind == "model") {
        let Some(v) = votes.get(&(r.pack.clone(), bare(&r.name))) else { continue };
        let mut v: Vec<(&String, &f32)> = v.iter().collect();
        v.sort_by(|a, b| b.1.total_cmp(a.1).then(a.0.cmp(b.0)));
        r.beside = v.into_iter().take(6).map(|x| x.0.as_str()).collect::<Vec<_>>().join(",");
    }
}
/// A surface's picture takes the words its normal, roughness and metal pictures got: they are one surface.
fn felt(recs: &mut [Rec]) {
    let stem = |n: &str| crate::util::words(n).into_iter().filter(|w| !matches!(w.as_str(), "t" | "tex" | "texture" | "normal" | "normals" | "nrm" | "norm" | "n" | "r" | "m" | "bump" | "roughness" | "rough" | "gloss" | "smoothness" | "metallic" | "metalness" | "orm" | "arm" | "albedo" | "diffuse" | "basecolor" | "basecolour" | "base" | "color" | "colour" | "map" | "ao" | "occlusion" | "height" | "mask" | "opengl" | "directx" | "gl" | "dx")).collect::<Vec<_>>().join(" ");
    let mut by: HashMap<(String, String), Vec<&'static str>> = HashMap::new();
    let of = |r: &Rec| (r.pack.clone(), stem(&r.name));
    for r in recs.iter().filter(|r| r.kind == "texture" && r.facts.tags.split(' ').any(|t| t == "map")) {
        let e = by.entry(of(r)).or_default();
        for w in facts::feel::WORDS { if r.facts.tags.split(' ').any(|t| t == *w) && !e.contains(w) { e.push(w); } }
    }
    for r in recs.iter_mut().filter(|r| r.kind == "texture" && !r.facts.tags.split(' ').any(|t| matches!(t, "map" | "palette"))) {
        for w in by.get(&of(r)).into_iter().flatten() { if !r.facts.tags.split(' ').any(|t| t == *w) { r.facts.tags.push(' '); r.facts.tags += w; } }
    }
}
/// Which build speaks for an asset: the one an engine would load as it is comes first.
fn rank(rel: &str) -> u32 {
    match ext(rel).unwrap_or("").to_ascii_lowercase().as_str() { "tscn" => 0, "prefab" | "unity" => 1, "fbx" => 2, "glb" | "gltf" => 3, "obj" => 4, "uasset" => 5, "png" => 0, _ => 6 }
}
/// Files are often saved a hundred times too small or too big, one pack mixing both. Each model is held against
/// what its name's words measure in other packs. Where a tenth of a pack is far out, its far models are marked
/// `x100?` or `x0.01?`, and those it cannot tell `scale?`. The size itself stays as the file has it.
fn scales(recs: &mut [Rec]) {
    struct M { rec: usize, pack: usize, words: Vec<String>, log: f32, fix: f32, off: Option<f32> }
    let mut packs: HashMap<String, usize> = HashMap::new();
    let mut models: Vec<M> = Vec::new();
    for (rec, r) in recs.iter().enumerate().filter(|(_, r)| r.kind == "model") {
        let m = r.facts.size.iter().copied().fold(0.0, f32::max);
        if m <= 0.0 { continue; }
        let n = packs.len();
        let pack = *packs.entry(r.pack.clone()).or_insert(n);
        let mut words: Vec<String> = crate::util::words(&r.name).into_iter().filter(|w| w.len() > 2 && !is_num(w)).collect();
        words.sort();
        words.dedup();
        models.push(M { rec, pack, words, log: m.ln(), fix: 0.0, off: None });
    }
    let mid = |v: &mut Vec<f32>| { v.sort_by(f32::total_cmp); v[v.len() / 2] };
    let (hundred, far, ten) = (100f32.ln(), 25f32.ln(), 10f32.ln());
    for _ in 0..3 {
        let mut by: HashMap<&str, HashMap<usize, Vec<f32>>> = HashMap::new();
        for m in &models { for w in &m.words { by.entry(w).or_default().entry(m.pack).or_default().push(m.log + m.fix); } }
        // one vote a pack, so a big pack does not decide what a word means
        let usual: HashMap<String, f32> = by.into_iter().filter(|(_, p)| p.len() >= 4)
            .map(|(w, p)| (w.to_string(), mid(&mut p.into_values().map(|mut v| mid(&mut v)).collect()))).collect();
        for m in models.iter_mut() {
            let t: Vec<f32> = m.words.iter().filter_map(|w| usual.get(w).copied()).collect();
            m.off = (!t.is_empty()).then(|| m.log - t.iter().sum::<f32>() / t.len() as f32);
            m.fix = match m.off { Some(d) if d < -far => hundred, Some(d) if d > far => -hundred, _ => 0.0 };
        }
    }
    let mut seen: Vec<(usize, usize, usize, Vec<f32>)> = vec![Default::default(); packs.len()];
    for m in &models {
        let s = &mut seen[m.pack];
        s.0 += 1;
        if m.fix > 0.0 { s.1 += 1; }
        if m.fix < 0.0 { s.2 += 1; }
        s.3.push(m.log.exp());
    }
    let odd: Vec<(bool, bool, bool)> = seen.iter_mut().map(|(n, up, down, v)| {
        let most = mid(v);
        (*up >= 3 && *up * 10 >= *n, *down >= 3 && *down * 10 >= *n, *n >= 8 && !(0.08..=200.0).contains(&most))
    }).collect();
    // a pack where next to nothing measures right was saved wrong as a whole, so its unclear ones were too
    let mut fine = vec![0; packs.len()];
    for m in &models { if odd[m.pack].0 && m.off.is_some_and(|d| d >= 0.0) { fine[m.pack] += 1; } }
    for m in &models {
        let (up, down, far_out) = odd[m.pack];
        let all = up && fine[m.pack] * 20 <= seen[m.pack].0 && seen[m.pack].1 * 4 >= seen[m.pack].0;
        let mark = match m.off {
            Some(d) if all && d < 0.0 => "x100?",
            None if all => "x100?",
            Some(d) if up && d < -ten => "x100?",
            Some(d) if down && d > ten => "x0.01?",
            Some(d) if up && d < 0.0 => "scale?",
            None if up || far_out => "scale?",
            _ => continue,
        };
        let r = &mut recs[m.rec];
        r.flags = format!("{} {mark}", r.flags).trim().into();
    }
}

/// Words the user gave packs: `labels.tsv`, pack then words.
pub fn labels() -> BTreeMap<String, String> {
    let t = std::fs::read_to_string(home().join("labels.tsv")).unwrap_or_default();
    t.lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// The words a folder's or a material's name gives: no numbers, versions or storage prefixes, shortenings said in full,
/// and none of `known`.
pub fn file_words(s: &str, known: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for (k, w) in crate::util::words(s).into_iter().enumerate() {
        if words::version(&w) || (k == 0 && words::PREFIXES.contains(&w.as_str())) || words::FOLDERS.contains(&w.as_str()) { continue; }
        let long = words::SHORT.iter().find(|x| x.0 == w).map(|x| x.1);
        if w.len() < 3 && long.is_none() && !matches!(w.as_str(), "ui" | "fx") { continue; }
        for l in long.map(|l| l.split(' ').collect::<Vec<_>>()).unwrap_or_default().into_iter().map(String::from).chain(std::iter::once(w)) {
            let l = singular(&l);
            if !known.contains(&l) && !out.contains(&l) { out.push(l); }
        }
    }
    out
}

/// For each word of a name, whether it is one hump of a pair written together (`HotDog`) that some name writes as one
/// word (`Hotdog`, in `solid`).
pub fn inside(name: &str, solid: &HashSet<String>) -> Vec<bool> {
    let mut out = Vec::new();
    for tok in name.split(|c: char| !c.is_alphanumeric()) {
        let ws = crate::util::words(tok);
        let at = out.len();
        out.extend(std::iter::repeat_n(false, ws.len()));
        for k in 0..ws.len().saturating_sub(1) {
            if ws[k].chars().all(|c| c.is_alphabetic()) && ws[k + 1].chars().all(|c| c.is_alphabetic()) && solid.contains(&singular(&format!("{}{}", ws[k], ws[k + 1]))) {
                out[at + k] = true;
                out[at + k + 1] = true;
            }
        }
    }
    out
}

pub const NAME: u32 = 1;
pub const HEAD: u32 = 2;
pub const FOLDER: u32 = 4;
pub const PACK: u32 = 8;
/// A file in more packs than this takes no words from their names and labels.
const SHARED: usize = 3;
pub const TAG: u32 = 16;
/// The name of something it only holds.
pub const PART: u32 = 32;
/// The name of a material or picture it wears.
pub const SKIN: u32 = 64;
/// The sort of thing its name starts by saying (`Veh_` a vehicle, `Chr_` a character): its own, but a weak word.
pub const SORT: u32 = 128;
/// How many of a posting's low bits say where the word stood.
pub const BITS: u32 = 8;
pub const PARTS: usize = 7;
pub const MAGIC: &[u8; 8] = b"AFKIDX08";
/// A row: where its line starts in index.tsv (8 bytes), its size (3 floats), triangles, bits, design and line length.
pub const ROW: usize = 36;

/// Write index.tsv and index.bin.
pub fn store(recs: &[Rec], folders: &[String], labels: &BTreeMap<String, String>) -> Result<usize, String> {
    std::fs::create_dir_all(home()).map_err(|e| e.to_string())?;
    let mut tsv = format!("#{}\n", Rec::HEAD).into_bytes();
    let mut rows: Vec<u8> = Vec::with_capacity(recs.len() * ROW);
    let mut post: HashMap<String, Vec<u32>> = HashMap::new();
    let mut designs: HashMap<String, u32> = HashMap::new();
    let mut packs: HashMap<&str, Vec<String>> = HashMap::new();
    let mut ids: Vec<(u32, u32)> = Vec::with_capacity(recs.len());
    let mut was: Vec<(u32, u32)> = Vec::new();
    let mut prints: Vec<u8> = Vec::with_capacity(recs.len() * 32);
    let mut counts: BTreeMap<&str, BTreeMap<&str, u32>> = BTreeMap::new();
    let add = |post: &mut HashMap<String, Vec<u32>>, w: &str, r: u32, f: u32| {
        let v = match post.get_mut(w) { Some(v) => v, None => post.entry(w.to_string()).or_default() };
        match v.last_mut() { Some(l) if *l >> BITS == r => *l |= f, _ => v.push(r << BITS | f) }
    };
    // a file that holds several of its pack's own models (every character at once) is seldom the one asked for
    let key = |s: &str| crate::util::words(s).into_iter().filter(|w| !is_num(w) && !words::PREFIXES.contains(&w.as_str()) && words::sort_of(w).is_none()).map(|w| singular(&w)).collect::<Vec<_>>().join(" ");
    // they lie on top of each other, each about as big as the file; pieces put together are each smaller than it
    let long = |s: &[f32; 3]| s.iter().copied().fold(0.0, f32::max);
    let mut named: HashMap<(&str, String), [f32; 3]> = HashMap::new();
    for r in recs.iter().filter(|r| r.kind == "model") {
        let e = named.entry((r.pack.as_str(), key(&r.name))).or_insert([0.0; 3]);
        if long(&r.facts.size) > long(e) { *e = r.facts.size; }
    }
    let holds = |r: &Rec| r.kind == "model" && !r.facts.parts.is_empty() && {
        let me = key(&r.name);
        let mut v: Vec<String> = r.facts.parts.split(';').map(key).filter(|k| !k.is_empty() && *k != me).collect();
        v.sort();
        v.dedup();
        let big = |o: &[f32; 3]| long(o) >= 0.7 * long(&r.facts.size) && o[1] >= 0.7 * r.facts.size[1];
        v.iter().filter(|k| named.get(&(r.pack.as_str(), (*k).clone())).is_some_and(big)).count() >= 4
    };
    // words written as one somewhere (Hotdog): where another name writes them in two humps (HotDog), the halves are
    // inside that word, not words of their own
    let mut solid: HashSet<String> = HashSet::new();
    for r in recs {
        for tok in r.name.split(|c: char| !c.is_alphanumeric()) {
            if tok.len() >= 5 && tok.chars().all(|c| c.is_alphabetic()) { if let [w] = crate::util::words(tok).as_slice() { solid.insert(singular(w)); } }
        }
    }
    for (i, r) in recs.iter().enumerate() {
        let n = i as u32;
        ids.push((r.id, n));
        for x in r.also_ids.split(',').filter_map(|x| u32::from_str_radix(x, 16).ok()) { was.push((x, n)); }
        let inside = inside(&r.name, &solid);
        // what a pack ships is in it, whichever pack it is listed under
        for p in std::iter::once(r.pack.as_str()).chain(r.also.split(',').filter(|p| !p.is_empty())) { *counts.entry(p).or_default().entry(&r.kind).or_default() += 1; }
        let all = crate::util::words(&r.name);
        let head = all.iter().rev().find(|w| !is_num(w) && w.len() > 1 && !words::BROKEN.contains(&w.as_str())).cloned();
        // the word a name starts with, after a storage prefix or a pack's two-letter code, may say only what sort of thing it is
        let lead = usize::from(all.first().is_some_and(|w| words::PREFIXES.contains(&w.as_str()) || (w.len() <= 2 && !is_num(w))));
        for (k, w) in all.iter().enumerate() {
            let bits = NAME | if head.as_ref() == Some(w) { HEAD } else { 0 };
            if k == 0 && words::PREFIXES.contains(&w.as_str()) { continue; }
            if let Some(s) = words::sort_of(w).filter(|_| k == lead && all[k + 1..].iter().any(|x| !is_num(x))) {
                add(&mut post, &singular(w), n, SORT);
                add(&mut post, s, n, SORT);
                continue;
            }
            if inside.get(k) == Some(&true) {
                // only the word they are written as one is its own; the halves are found inside it
            } else {
                if !is_num(w) || w.len() > 2 || !w.starts_with('0') { add(&mut post, &singular(w), n, bits); }
                for (s, long) in words::SHORT.iter().filter(|(s, _)| s == w) { let _ = s; for l in long.split(' ') { add(&mut post, l, n, NAME); } }
            }
            if let Some(next) = all.get(k + 1) {
                if !(is_num(next) && next.starts_with('0')) { add(&mut post, &singular(&format!("{w}{next}")), n, bits & NAME | if head.as_ref() == Some(next) { HEAD } else { 0 }); }
            }
        }
        if let Some(f) = folders.get(i) {
            for part in f.split('/').filter(|p| !words::FOLDERS.contains(&p.to_ascii_lowercase().as_str())) {
                for w in file_words(part, &[]) { add(&mut post, &w, n, FOLDER); }
            }
        }
        // what its materials and pictures are called: Rust_Metal_01 is rust and metal; what its pack or name says already is left out
        if !r.facts.textures.is_empty() {
            let known: Vec<String> = crate::util::words(&r.pack).into_iter().chain(all.iter().cloned()).map(|w| singular(&w)).collect();
            for t in r.facts.textures.split(';') {
                let t = t.rsplit_once('.').filter(|(_, e)| e.len() <= 4).map_or(t, |x| x.0);
                for w in file_words(t, &known) { if !words::SKIN_NOISE.contains(&w.as_str()) { add(&mut post, &w, n, SKIN); } }
            }
        }
        // a tag with a hyphen is one word: a car-sized driveway is no car
        for t in r.facts.tags.split(' ').filter(|t| t.contains('-')) { add(&mut post, &singular(&crate::util::words(t).concat()), n, TAG); }
        let plain_tags: String = r.facts.tags.split(' ').filter(|t| !t.contains('-')).collect::<Vec<_>>().join(" ");
        for (said, bit) in [(&plain_tags, TAG), (&r.facts.parts, PART)] { for w in crate::util::words(said) { if !is_num(&w) && w.len() > 1 { add(&mut post, &singular(&w), n, bit); } } }
        for (k, _) in crate::kin::each(&r.kin) { if let Some(t) = crate::kin::term(k) { add(&mut post, &t, n, TAG); } }
        prints.extend(facts::unhex(&r.facts.print).unwrap_or([0; 32]));
        // a file many packs carry (a generic ground tile) is of none of their themes
        let homes: Vec<&str> = std::iter::once(r.pack.as_str()).chain(r.also.split(',').filter(|s| !s.is_empty())).collect();
        for p in homes.iter().copied().filter(|_| homes.len() <= SHARED) {
            let ws = packs.entry(p).or_insert_with(|| {
                let mut v: Vec<String> = crate::util::words(p).into_iter().chain(crate::util::words(labels.get(p).map(|s| s.as_str()).unwrap_or(""))).map(|w| singular(&w)).collect();
                v.sort();
                v.dedup();
                v
            });
            for w in ws.iter() { add(&mut post, w, n, PACK); }
        }
        let key = format!("{}\0{}\0{}", r.pack, r.kind, design(&r.name, &r.kind));
        let dn = designs.len() as u32;
        let d = *designs.entry(key).or_insert(dn);
        let k = KINDS.iter().position(|k| *k == r.kind).unwrap_or(0) as u32;
        let flag = |b: bool, s: u32| (b as u32) << s;
        let bits = k | flag(!r.facts.colliders.is_empty(), 4) | flag(!r.games.is_empty(), 6) | flag(r.has("broken"), 7) | (all.len().min(255) as u32) << 8
            | flag(r.has("x100?"), 16) | flag(r.has("x0.01?"), 17) | flag(r.has("scale?"), 18) | flag(holds(r), 19) | flag(all.iter().any(|w| words::WORN.contains(&w.as_str())), 20)
            // a clip not known to move a person: most games' characters are people
            | flag(r.kind == "anim" && !r.facts.tags.split(' ').any(|t| t == "humanoid"), 21);
        rows.extend((tsv.len() as u64).to_le_bytes());
        let line = r.line();
        tsv.extend(line.as_bytes());
        tsv.push(b'\n');
        for f in r.facts.size { rows.extend(f.to_le_bytes()); }
        for u in [r.facts.tris, bits, d, line.len() as u32] { rows.extend(u.to_le_bytes()); }
    }
    ids.sort();
    was.sort();
    let mut terms: Vec<(String, Vec<u32>)> = post.into_iter().collect();
    terms.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let (mut dict, mut names, mut lists) = (Vec::new(), Vec::new(), Vec::new());
    for (t, l) in &terms {
        dict.extend(((lists.len() / 4) as u64).to_le_bytes());
        dict.extend((l.len() as u32).to_le_bytes());
        dict.extend((names.len() as u32).to_le_bytes());
        names.extend(t.as_bytes());
        names.push(b'\n');
        for x in l { lists.extend(x.to_le_bytes()); }
    }
    let pairs = |v: &[(u32, u32)]| -> Vec<u8> { v.iter().flat_map(|(a, b)| [a.to_le_bytes(), b.to_le_bytes()]).flatten().collect() };
    let (idb, wasb) = (pairs(&ids), pairs(&was));
    // header: magic, counts, then offset and length of each part; every part starts on eight bytes
    let parts: [&[u8]; PARTS] = [&rows, &dict, &names, &lists, &idb, &prints, &wasb];
    let mut head = MAGIC.to_vec();
    head.extend((recs.len() as u64).to_le_bytes());
    head.extend((tsv.len() as u64).to_le_bytes());
    let mut at = 8 * (3 + 2 * parts.len());
    for p in &parts {
        head.extend((at as u64).to_le_bytes());
        head.extend((p.len() as u64).to_le_bytes());
        at = (at + p.len()).next_multiple_of(8);
    }
    for p in &parts { head.extend_from_slice(p); head.resize(head.len().next_multiple_of(8), 0); }
    let e = |e: std::io::Error| e.to_string();
    write_atomic(&home().join("index.tsv"), &tsv).map_err(e)?;
    write_atomic(&home().join("index.bin"), &head).map_err(e)?;
    let looks = looks(recs);
    let pt: String = counts.iter().map(|(p, k)| format!("{p}\t{}\t{}\t{}\n", k.iter().map(|(k, n)| format!("{n} {k}")).collect::<Vec<_>>().join(", "), labels.get(*p).map(|s| s.as_str()).unwrap_or(""), looks.get(*p).map(|s| s.as_str()).unwrap_or(""))).collect();
    write_atomic(&home().join("packs.tsv"), pt.as_bytes()).map_err(e)?;
    // each pack's style, made here where every record is at hand, so asking which packs go together reads one small file
    write_atomic(&home().join(crate::style::FILE), crate::style::table(recs).as_bytes()).map_err(e)?;
    Ok(recs.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_of_builds_meet() {
        assert_eq!(stem("SM_Tower_01_LOD2.fbx"), ("SM_Tower_01".into(), false));
        assert_eq!(stem("SM_Tower_01_Collision.fbx"), ("SM_Tower_01".into(), true));
        assert_eq!(stem("UCX_Tower.fbx"), ("Tower".into(), true));
        assert_eq!(bare("SM_Tower"), bare("tower"));
        assert_eq!(design("SM_Barrel_02", "model"), "barrel");
        assert_eq!(design("ICON_Flag_01_Clean", "ui"), design("ICON_Flag_02_Outline", "ui"));
        assert_ne!(design("SM_Door_Clean", "model"), design("SM_Door", "model"));
        assert_ne!(design("SM_Barrel_Destroyed_02", "model"), "barrel");
        assert_eq!((family("SM_Wall_A", "model"), family("SM_Wall_B_Alt_02", "model"), family("SM_Wall_Clean", "model")), ("wall".into(), "wall".into(), "wall".into()));
        assert_eq!(family("A_01", "model"), "a");
    }
    /// Names written other ways than one maker's: spaces, dashes, brackets, CamelCase, versions.
    #[test]
    fn names_in_other_styles_meet() {
        for (f, want) in [("Wooden Chair 01_LOD0.fbx", "Wooden Chair 01"), ("Wooden Chair 01 LOD1.fbx", "Wooden Chair 01"), ("chair-wood-a-lod2.obj", "chair-wood-a"),
            ("woodenChair_v2.LOD3.FBX", "woodenChair_v2"), ("Crate_LOD_1.fbx", "Crate"), ("Clod.fbx", "Clod"), ("Lod.fbx", "Lod"), ("Pillow_Lodge.fbx", "Pillow_Lodge")] {
            assert_eq!(stem(f), (want.into(), false), "{f}");
        }
        for (f, want) in [("Crate_Collider.fbx", "Crate"), ("Crate_coll.fbx", "Crate"), ("Crate-Collision.obj", "Crate"), ("Crate Col.fbx", "Crate"), ("Crate_LOD0_Collider.fbx", "Crate")] {
            assert_eq!(stem(f), (want.into(), true), "{f}");
        }
        for f in ["Protocol.fbx", "Atoll.fbx", "Col.fbx", "Charcoal.fbx"] { assert!(!stem(f).1, "{f}"); }
        assert_eq!((bare("SM-Chair"), bare("sk Chair"), bare("Smith")), ("chair".into(), "chair".into(), "smith".into()));
        let one = ["Chair (1)", "Chair (2)", "Chair 01", "Chair_02", "ChairV2", "chair_v3", "chair"];
        for n in one { assert_eq!(design(n, "model"), "chair", "{n}"); }
        for n in ["chair-a", "chair-b", "Chair_A_Alt", "Chair (2)"] { assert_eq!(family(n, "model"), "chair", "{n}"); }
        assert_ne!(design("chair-a", "model"), design("chair-b", "model"));
        assert_eq!(design("woodenChair_v2", "model"), "wooden chair");
        assert_eq!(design("Wooden Chair 01", "model"), "wooden chair");
        assert_eq!(crate::util::words("Chair (2) [Red]-big_oneTwo"), ["chair", "2", "red", "big", "one", "two"]);
    }
    #[test]
    fn kinds() {
        for (p, k) in [("models/p/FBX/a.fbx", "model"), ("animation/p/a.fbx", "anim"), ("ui/p/b.png", "ui"), ("models/p/Textures/b.png", "texture"),
            ("x/Prefabs/FX/FX_Fire.tscn", "vfx"), ("x/T_Wood.uasset", "texture"), ("x/y.ogg", "sound"),
            // meshes of effects, which measure as specks
            ("x/Models/FX/SM_LightRay 1.fbx", "vfx"), ("x/Models/FX_Ring_Mesh_01.fbx", "vfx"), ("x/Models/SM_Prop_Lamp_01_Particle.fbx", "vfx"), ("x/Models/SM_Prop_Lamp_01_Particles_02.glb", "vfx"),
            ("x/Models/SM_Prop_Fx_Box_01.fbx", "model"), ("x/Models/SM_Particle_Accelerator.fbx", "model")] {
            assert_eq!(kind_of(p, p.rsplit('.').next().unwrap(), "", 0, 0), k, "{p}");
        }
        // a folder says by any word of its name, for its own kind of file only; a scene's folder by its whole name
        for (p, k) in [("RPG Icons/a.png", "ui"), ("GUI Pack/a.png", "ui"), ("UI_Elements/a.png", "ui"), ("SpriteSheets/a.png", "ui"), ("Character Animations/a.fbx", "anim"),
            ("Motions/a.fbx", "anim"), ("Mocap/a.fbx", "anim"), ("Clips/a.fbx", "anim"), ("Particle Effects/a.prefab", "vfx"), ("Particle Effects/a.fbx", "vfx"),
            ("Demo Scenes/a.prefab", "model"), ("Demo/a.prefab", "scene"), ("RPG Icons/a.wav", "sound"), ("Character Animations/a.png", "texture"), ("Guitars/a.png", "texture"),
            ("Buildings/a.png", "texture"), ("Clipboard/a.fbx", "model")] {
            assert_eq!(kind_of(p, p.rsplit('.').next().unwrap(), "", 0, 0), k, "{p}");
        }
        // the pack's own folders and those all its files sit in are the pack's: only their whole name counts
        assert_eq!(kind_of("Spell Effects/Models/Wand.fbx", "fbx", "", 0, 1), "model");
        assert_eq!(kind_of("Assets/Some Maker/Icon Pack/Props/a.png", "png", "", 0, 3), "texture");
        assert_eq!(kind_of("RPG Icons/a.png", "png", "", 0, 1), "ui", "the folder it sits in counts");
        assert_eq!(kind_of("hud-pack/a.png", "png", "hud-pack", 1, 1), "texture", "unless it is the pack's own");
        assert_eq!(kind_of("ui/hud-pack/a.png", "png", "hud-pack", 2, 2), "ui", "a folder of packs sorted by kind");
        assert_eq!(kind_of("fx-pack/Assets/Shared/Models/a.fbx", "fbx", "fx-pack", 1, 2), "model");
        assert_eq!(kind_of("fx-pack/Assets/Shared/FxPack/Models/a.fbx", "fbx", "fx-pack", 1, 2), "model", "a product folder named as its pack");
        assert_eq!(kind_of("fx-pack/Assets/Shared/FxPack/Smoke FX/a.fbx", "fbx", "fx-pack", 1, 2), "vfx");
    }
    /// What sort of thing a record is: its name, else a folder named in full, else what is measured of a character.
    #[test]
    fn a_things_sort() {
        let r = |name: &str, path: &str, tags: &str| Rec { kind: "model".into(), name: name.into(), pack: "p".into(), paths: vec![path.into()], facts: Facts { tags: tags.into(), ..Default::default() }, ..Default::default() };
        assert_eq!(r("SM_Chr_Knight_01", "p/Models/x.fbx", "").sort(), Some("character"));
        assert_eq!(r("SM_Prop_Weapon_Sword", "p/x.fbx", "").sort(), Some("weapon"));
        assert_eq!(r("Knight", "p/Characters/Knight.fbx", "").sort(), Some("character"));
        assert_eq!(r("Pickup", "p/Assets/Vehicles/Pickup.fbx", "").sort(), Some("vehicle"));
        assert_eq!(r("Hut", "p/Village Buildings/Hut.fbx", "").sort(), Some("building"));
        assert_eq!(r("Hut", "p/Chr/Hut.fbx", "").sort(), None, "a folder says it only in full");
        assert_eq!(r("Hut", "p/Hut.fbx", "").sort(), None);
        assert_eq!(r("Hero", "p/Hero.fbx", "rigged humanoid").sort(), Some("character"));
        assert_eq!(r("Hero", "p/Hero.fbx", "rigged").sort(), None);
    }
    #[test]
    fn records_survive_the_file() {
        let r = Rec { id: 7, kind: "model".into(), name: "a".into(), pack: "p".into(), facts: Facts { size: [1.0, 2.0, 3.5], tris: 9, colliders: "1 box".into(), lods: 2, ms: 3, px: [4, 5], textures: "t.png".into(), err: "".into(), tags: "red tiling".into(), print: "ab".into(), parts: "turret;wheel".into(), core: String::new(), ver: 0 }, beside: "b,c".into(), kin: "part:00000009".into(),
            flags: "twin".into(), builds: "fbx tscn".into(), variants: 3, also: "q".into(), games: "g".into(), src: "s".into(), paths: vec!["x/a.fbx".into(), "y/a.tscn".into()], also_ids: "0000000a,0000000b".into() };
        let l = r.line();
        assert_eq!(l.split('\t').count(), Rec::HEAD.split('\t').count());
        let want = ["00000007", "model", "a", "p", "1.00", "2.00", "3.50", "9", "1 box", "2", "3", "4x5", "3", "twin", "fbx tscn", "g", "q", "s", "t.png", "x/a.fbx|y/a.tscn", "red tiling", "ab", "turret;wheel", "b,c", "part:00000009", "0000000a,0000000b"];
        assert_eq!(l.split('\t').collect::<Vec<_>>(), want);
        assert_eq!(Rec::parse(&l).unwrap().line(), l);
    }
    /// An id two assets would have for their own is neither's; another asset's other id takes none away.
    #[test]
    fn a_claimed_id() {
        let r = |id: u32| Rec { id, ..Default::default() };
        // 1 is two assets' own; 2 is one asset's own and another's other id
        let mut v = vec![r(1), r(1), r(2), r(3)];
        let keys: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
        claim(&mut v, &keys, vec![vec![], vec![], vec![], vec![2, 4, 4, 3]]);
        assert_eq!((v[0].id, v[1].id, v[2].id, v[3].id), (id_of("a\x001"), id_of("b\x001"), 2, 3));
        assert_eq!((v[0].also_ids.as_str(), v[1].also_ids.as_str(), v[2].also_ids.as_str()), ("00000001", "00000001", ""));
        assert_eq!(v[3].also_ids, "00000002,00000004", "its own is no other id");
        // two made of the same key are still told apart, and a new id keeps clear of one that is taken
        let mut v = vec![r(9), r(9), r(id_of("k\x001"))];
        claim(&mut v, &["k".into(), "k".into(), "m".into()], vec![vec![], vec![], vec![id_of("k\x002")]]);
        assert_eq!((v[0].id, v[1].id), (id_of("k\x003"), id_of("k\x004")));
    }
    #[test]
    fn ignore_rules() {
        let g = gitignore("build/\n*.tmp\n# x\n/out\na/b\n");
        assert!(ignored(&g, "build", true) && !ignored(&g, "build", false) && ignored(&g, "x.tmp", false) && ignored(&g, "out", true) && !ignored(&g, "b", true));
    }
}
