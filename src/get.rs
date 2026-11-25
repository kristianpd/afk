//! Copying an asset and what it needs into a game.
use crate::facts::godot;
use crate::index::{sources, Rec};
use crate::search::Index;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub struct Got { pub copied: Vec<PathBuf>, pub kept: Vec<PathBuf>, pub missing: Vec<String>, pub rooted: bool, pub credit: String }

pub fn get(ix: &Index, r: &Rec, dest: &Path, format: Option<&str>, force: bool) -> Result<Got, String> {
    let src = sources().into_iter().find(|s| s.name == r.src).ok_or("its source folder is no longer listed")?;
    let has = |p: &str, e: &str| p.rsplit('.').next().is_some_and(|x| x.eq_ignore_ascii_case(e));
    let main = match format {
        Some(f) => r.paths.iter().find(|p| has(p, f)).ok_or(format!("no {f} build; it has: {}", r.builds))?,
        None => &r.paths[0],
    };
    let mut want: BTreeSet<(PathBuf, PathBuf)> = BTreeSet::new(); // from, place under dest
    let mut missing = Vec::new();
    let full = src.path.join(main);
    if !full.is_file() { return Err(format!("{} is gone; run afk index", full.display())); }
    let name = |p: &Path| PathBuf::from(p.file_name().unwrap_or_default());
    if has(main, "tscn") {
        // res:// paths only work if the files keep their places, so they are copied with their folders
        let cache = godot::Cache::default();
        // without a project file the root is where the first path the scene names exists
        let deps = res_paths(&full);
        let base = full.parent().unwrap_or(&full);
        let first = deps.iter().find(|d| !d.starts_with('/') && !d.contains("..") && base.ancestors().take(12).any(|a| a.join(d).is_file()));
        let root = godot::root(&full, first.map_or("", |d| d.as_str()), &cache);
        let mut todo = vec![full.clone()];
        while let Some(p) = todo.pop() {
            let Ok(rel) = p.strip_prefix(&root) else { continue };
            if !want.insert((p.clone(), rel.to_path_buf())) { continue; }
            for dep in res_paths(&p) {
                let q = root.join(&dep);
                if dep.split('/').any(|c| c == "..") { continue; }
                if q.is_file() { todo.push(q); } else { missing.push(dep); }
            }
        }
    } else {
        let ext = main.rsplit('.').next().unwrap_or("").to_string();
        for p in r.paths.iter().filter(|p| *p == main || (has(p, &ext) && p.rsplit_once('/').map(|x| x.0) == main.rsplit_once('/').map(|x| x.0))) {
            let f = src.path.join(p);
            want.insert((f.clone(), name(&f)));
        }
        if has(main, "gltf") {
            // the .bin beside it
            let bin = full.with_extension("bin");
            if bin.is_file() { want.insert((bin.clone(), name(&bin))); }
        }
        for t in r.facts.textures.split(';').filter(|t| !t.is_empty() && !t.ends_with(".tres")) {
            match texture(ix, &src.path, r, &full, t) {
                Some(f) => { want.insert((f.clone(), name(&f))); }
                None => missing.push(t.to_string()),
            }
        }
    }
    let e = |e: std::io::Error| e.to_string();
    let (mut copied, mut kept) = (Vec::new(), Vec::new());
    for (from, rel) in want {
        let to = dest.join(rel);
        let same = std::fs::metadata(&to).ok().map(|m| m.len());
        if same.is_some() && !force { kept.push(to); continue; }
        if let Some(d) = to.parent() { std::fs::create_dir_all(d).map_err(e)?; }
        std::fs::copy(&from, &to).map_err(|x| format!("{}: {x}", from.display()))?;
        copied.push(to);
    }
    let pack = pack_dir(&src.path, main, &r.pack);
    let licence = std::fs::read_dir(&pack).map(|d| d.flatten().map(|f| f.file_name().to_string_lossy().into_owned()).find(|n| { let n = n.to_lowercase(); n.contains("licen") || n.contains("eula") || n == "pack.md" })).unwrap_or(None);
    let credit = format!("- {} from {}{}", r.name, r.pack, licence.map(|l| format!(" (see {} in the pack)", l)).unwrap_or_else(|| " (licence not found in the pack)".into()));
    Ok(Got { copied, kept, missing, rooted: has(main, "tscn"), credit })
}
pub fn pack_dir(root: &Path, rel: &str, pack: &str) -> PathBuf {
    let mut d = root.to_path_buf();
    for c in rel.split('/') {
        d.push(c);
        if c == pack { return d; }
    }
    root.to_path_buf()
}
/// A texture named in a model file: near the model, else in the same pack by name.
fn texture(ix: &Index, root: &Path, r: &Rec, model: &Path, name: &str) -> Option<PathBuf> {
    let dir = model.parent()?;
    for d in [dir.join(name), dir.join("Textures").join(name), dir.parent()?.join("Textures").join(name), dir.parent()?.join(name)] {
        if d.is_file() { return Some(d); }
    }
    let stem = name.rsplit_once('.').map(|x| x.0).unwrap_or(name);
    let mut p: Vec<u32> = ix.in_pack(&r.pack).into_iter().collect();
    p.sort();
    let mut other = None;
    for n in p {
        if !matches!(ix.row(n).bits & 15, 3 | 4) { continue; }
        let t = ix.rec(n);
        if t.src != r.src || !t.name.eq_ignore_ascii_case(stem) { continue; }
        for f in &t.paths {
            if f.rsplit('/').next().is_some_and(|b| b.eq_ignore_ascii_case(name)) { return Some(root.join(f)); }
            other.get_or_insert(root.join(f));
        }
    }
    other
}
/// Every res:// path a Godot file mentions, in text or inside a binary resource.
fn res_paths(p: &Path) -> Vec<String> {
    let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if !matches!(ext.as_str(), "tscn" | "tres" | "res" | "scn" | "material" | "mesh" | "gdshader") { return vec![]; }
    let Some(b) = std::fs::read(p).ok().and_then(godot::plain) else { return vec![] };
    let mut out = BTreeSet::new();
    let mut at = 0;
    while let Some(k) = b[at..].windows(6).position(|w| w == b"res://") {
        let s = at + k + 6;
        let e = s + b[s..].iter().position(|c| matches!(c, b'"' | 0 | b'\n' | b':')).unwrap_or(0);
        if e > s { if let Ok(t) = std::str::from_utf8(&b[s..e]) { out.insert(t.to_string()); } }
        at = s;
    }
    out.into_iter().collect()
}
