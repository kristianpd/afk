//! Copying an asset and what it needs into a game.
use crate::facts::{binary, godot};
use crate::index::{sources, Rec};
use crate::search::Index;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

/// `at` is where the asset's main file went, under the destination; `broke` says each file that could not be
/// copied, the rest copied all the same. For a Unity file: `code`, the scripts it uses, which are not copied, and
/// `lost`, how many of its references lead to no file, by what they are.
#[derive(Default)]
pub struct Got { pub at: PathBuf, pub copied: Vec<PathBuf>, pub kept: Vec<PathBuf>, pub broke: Vec<String>, pub missing: Vec<String>, pub rooted: bool, pub credit: String, pub code: Vec<String>, pub lost: BTreeMap<&'static str, usize>, pub project: bool,
    /// materials whose shader needs a scriptable render pipeline: their names, and whether they were made Standard ones
    pub piped: Vec<(String, bool)>, /** what the project it went into lacks for them */ pub lacks: Option<String> }

pub fn get(ix: &Index, r: &Rec, dest: &Path, format: Option<&str>, force: bool) -> Result<Got, String> {
    let has = |p: &str, e: &str| p.rsplit('.').next().is_some_and(|x| x.eq_ignore_ascii_case(e));
    let at = match format {
        Some(f) => r.paths.iter().find(|p| has(p, f)).ok_or(format!("no {f} build; it has: {}", r.builds))?,
        None => r.paths.first().ok_or("it has no files")?,
    };
    // the build may be in another source of its pack
    let (from, main) = r.at(at);
    let src = sources().into_iter().find(|s| s.name == from).ok_or("its source folder is no longer listed")?;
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
        let first = deps.iter().find(|d| base.ancestors().take(12).any(|a| godot::under(a, d, &cache).is_some()));
        let root = godot::root(&full, first.map_or("", |d| d.as_str()), &cache);
        let Ok(rel) = full.strip_prefix(&root) else { return Err("its project folder could not be found".into()) };
        // a file goes where the scene says it is, in the letter case the scene says: Godot on Linux minds it
        let mut todo = vec![(full.clone(), rel.to_path_buf())];
        let mut read = HashSet::new();
        while let Some((p, at)) = todo.pop() {
            if !want.insert((p.clone(), at)) || !read.insert(p.clone()) { continue; }
            for dep in res_paths(&p) {
                if dep.split('/').any(|c| c == "..") { continue; }
                match godot::under(&root, &dep, &cache) { Some(q) => todo.push((q, PathBuf::from(&dep))), None => missing.push(dep) }
            }
        }
    } else {
        let ext = main.rsplit('.').next().unwrap_or("").to_string();
        for p in r.paths.iter().filter(|p| *p == at || (has(p, &ext) && p.rsplit_once('/').map(|x| x.0) == at.rsplit_once('/').map(|x| x.0))) {
            let f = src.path.join(r.at(p).1);
            want.insert((f.clone(), name(&f)));
        }
        if has(main, "gltf") {
            // the .bin beside it
            let bin = full.with_extension("bin");
            if bin.is_file() { want.insert((bin.clone(), name(&bin))); }
        }
        for t in r.facts.textures.split(';').filter(|t| !t.is_empty() && !t.ends_with(".tres")) {
            match texture(ix, (from, &src.path), r, &full, t) {
                Some(f) => { want.insert((f.clone(), name(&f))); }
                None => missing.push(t.to_string()),
            }
        }
    }
    let main_at = want.iter().find(|w| w.0 == full).map(|w| w.1.clone()).unwrap_or_else(|| name(&full));
    let (mut copied, mut kept, mut broke) = (Vec::new(), Vec::new(), Vec::new());
    for (from, rel) in want {
        let to = dest.join(rel);
        match crate::dest::copy(dest, &to, &from, force) { Ok(true) => copied.push(to), Ok(false) => kept.push(to), Err(e) => broke.push(e) }
    }
    Ok(Got { at: main_at, copied, kept, broke, missing, rooted: has(main, "tscn"), credit: credit(r, &src.path, main), ..Default::default() })
}
/// Where DEST sits in a Godot project: DEST's path from the folder that holds project.godot ("" at its root).
pub fn in_project(dest: &Path) -> Option<String> { place_in(dest, false) }
/// Where DEST sits in a Godot project, or a Unity one (a folder with Assets and ProjectSettings): its path from there.
pub fn place_in(dest: &Path, unity: bool) -> Option<String> {
    let d = crate::dest::real(dest);
    let top = d.ancestors().take(32).find(|a| if unity { a.join("Assets").is_dir() && a.join("ProjectSettings").is_dir() } else { a.join("project.godot").is_file() })?;
    let rel = d.strip_prefix(top).ok()?;
    Some(rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/"))
}
/// A Godot file's res:// paths start at its project's root. What was copied into DEST, a folder deeper in a
/// project, is rewritten to say where it now is: in the text files written, each res:// path whose first folder
/// is one that the copy put in DEST. What was already there is not touched; a binary resource cannot be rewritten
/// and is named. The line to say, if any.
pub fn rebase(dest: &Path, wrote: &[PathBuf], kept: &[PathBuf]) -> Option<String> {
    let pre = in_project(dest)?;
    if pre.is_empty() { return None; }
    let rel = |p: &PathBuf| p.strip_prefix(dest).ok().map(Path::to_path_buf);
    let tops: BTreeSet<String> = wrote.iter().chain(kept).filter_map(rel).filter(|r| r.components().count() > 1)
        .filter_map(|r| r.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned())).collect();
    if tops.is_empty() { return None; }
    if !pre.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_./ ".contains(&b)) {
        return Some(format!("its res:// paths still start at the project's root: {pre} is not a folder name they can hold"));
    }
    let ext = |p: &Path| p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let (mut moved, mut stuck) = (0, Vec::new());
    for f in wrote {
        let e = ext(f);
        if !matches!(e.as_str(), "tscn" | "tres" | "import" | "gdshader" | "res" | "scn") { continue; }
        if std::fs::metadata(f).map_or(true, |m| m.len() > 64 << 20) { continue; }
        let Ok(b) = std::fs::read(f) else { continue };
        let text = matches!(e.as_str(), "tscn" | "tres" | "import" | "gdshader");
        let Some(t) = text.then(|| String::from_utf8(b.clone()).ok()).flatten() else {
            if b.windows(6).any(|w| w == b"res://") { stuck.push(rel(f).unwrap_or_default().to_string_lossy().replace('\\', "/")); }
            continue;
        };
        let mut o = String::with_capacity(t.len() + 64);
        let mut rest = t.as_str();
        while let Some(i) = rest.find("res://") {
            o.push_str(&rest[..i + 6]);
            rest = &rest[i + 6..];
            let first = rest.split(['/', '"', '\'', '\n', ']', ')']).next().unwrap_or("");
            if rest[first.len()..].starts_with('/') && tops.contains(first) { o.push_str(&pre); o.push('/'); }
        }
        o.push_str(rest);
        if o != t && crate::dest::own(dest, f, o.as_bytes()).is_ok() { moved += 1; }
    }
    let mut said = String::new();
    if moved > 0 { said = format!("res:// paths in {moved} files now start at res://{pre}/, where DEST is in its project"); }
    if !stuck.is_empty() {
        if !said.is_empty() { said.push('\n'); }
        said.push_str(&format!("binary, so its res:// paths still start at the project's root: {}", stuck.join(", ")));
    }
    (!said.is_empty()).then_some(said)
}
pub fn credit(r: &Rec, root: &Path, main: &str) -> String {
    let pack = pack_dir(root, main, &r.pack);
    let licence = std::fs::read_dir(&pack).map(|d| d.flatten().map(|f| f.file_name().to_string_lossy().into_owned()).find(|n| { let n = n.to_lowercase(); n.contains("licen") || n.contains("eula") || n == "pack.md" })).unwrap_or(None);
    format!("- {} from {}{}", r.name, r.pack, licence.map(|l| format!(" (see {} in the pack)", l)).unwrap_or_else(|| " (licence not found in the pack)".into()))
}
/// The lit shader of Unity's universal render pipeline, which a project on the built-in one cannot draw.
const PIPELINE_SHADERS: [&str; 1] = ["933532a4fcc9baf4fa0491de14d08ed7"];
/// Files of code. A script without the ones it uses stops a Unity project compiling, so none is copied.
fn code(p: &Path) -> bool { p.extension().is_some_and(|e| matches!(e.to_string_lossy().to_lowercase().as_str(), "cs" | "js" | "boo" | "asmdef" | "asmref" | "dll" | "rsp")) }
/// What a reference in a Unity file is, by the name it is kept under.
fn kind(key: &str) -> &'static str {
    let k = key.trim().trim_start_matches("m_").to_ascii_lowercase();
    match k.as_str() {
        "script" => "script",
        "shader" => "shader",
        "texture" | "maintexture" => "picture",
        "sprite" | "overridesprite" => "sprite",
        "mesh" | "sharedmesh" => "mesh",
        "material" | "materials" | "sharedmaterial" | "sharedmaterials" | "fontsharedmaterial" => "material",
        "font" | "fontasset" | "fontdata" => "font",
        "controller" | "avatar" => "animation",
        "sourceprefab" | "correspondingsourceobject" | "prefabparentobject" => "prefab",
        "audioclip" | "clip" => "sound",
        _ => "other",
    }
}
/// The Unity project a folder is in: the one above it with Assets and ProjectSettings.
pub fn unity_project(dest: &Path) -> Option<PathBuf> {
    let d = crate::dest::real(dest);
    d.ancestors().take(32).find(|a| a.join("Assets").is_dir() && a.join("ProjectSettings").is_dir()).map(Path::to_path_buf)
}
/// The guids a Unity project's own files and packages have, from their notes.
fn project_guids(top: &Path) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut todo: Vec<(PathBuf, u32)> = ["Assets", "Packages", "Library/PackageCache"].iter().map(|d| (top.join(d), 0)).collect();
    let mut n = 0;
    while let Some((d, deep)) = todo.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(t) = e.file_type() else { continue };
            n += 1;
            if n > 400_000 { return out; }
            if t.is_dir() { if deep < 24 { todo.push((e.path(), deep + 1)); } continue; }
            if !t.is_file() || !e.file_name().to_string_lossy().ends_with(".meta") { continue; }
            let mut head = [0u8; 256];
            let Ok(k) = std::fs::File::open(e.path()).and_then(|mut f| std::io::Read::read(&mut f, &mut head)) else { continue };
            let head = String::from_utf8_lossy(&head[..k]);
            if let Some(g) = head.lines().find_map(|l| l.strip_prefix("guid:")).map(|g| g.trim().to_ascii_lowercase()).filter(|g| g.len() == 32) { out.insert(g); }
        }
    }
    out
}
/// What a Unity project lacks to draw a Shader Graph or a render pipeline's shader: none when it has Shader Graph and a
/// scriptable render pipeline is set.
pub fn lacks_pipeline(top: &Path) -> Option<String> {
    let read = |p: &str| { let b = std::fs::metadata(top.join(p)).ok().filter(|m| m.len() < 8 << 20).and_then(|_| std::fs::read(top.join(p)).ok()).unwrap_or_default(); binary::said(&b).map(|t| t.into_owned()).unwrap_or_else(|_| String::from_utf8_lossy(&b).into_owned()) };
    let packages = read("Packages/manifest.json") + &read("Packages/packages-lock.json");
    let pipe = packages.contains("\"com.unity.render-pipelines.universal\"") || packages.contains("\"com.unity.render-pipelines.high-definition\"");
    let graph = pipe || packages.contains("\"com.unity.shadergraph\"");
    // a pipeline asset set for the project or for a quality level
    let set = |t: &str, key: &str| t.lines().filter(|l| l.trim_start().starts_with(key)).any(|l| crate::facts::mat::guid(l).is_some_and(|g| !g.starts_with("0000000000000000")));
    let used = set(&read("ProjectSettings/GraphicsSettings.asset"), "m_CustomRenderPipeline:") || set(&read("ProjectSettings/QualitySettings.asset"), "customRenderPipeline:");
    match (graph, used) {
        (true, true) => None,
        (false, false) => Some("neither Shader Graph nor a scriptable render pipeline".into()),
        (true, false) => Some("no scriptable render pipeline set (it draws with the built-in one)".into()),
        (false, true) => Some("no Shader Graph package".into()),
    }
}
/// A Unity file and everything it points at by guid, each with its note, all byte for byte in their places. Scripts
/// are not copied, nor what only they lead to. A material whose shader is a Shader Graph or a render pipeline's, going
/// into a project that cannot draw it, is made a Standard material of what its inputs say, under the same guid.
pub fn unity(full: &Path, dest: &Path, c: &godot::Cache, force: bool) -> Result<Got, String> {
    let root = godot::unity_root(full).ok_or("no .meta file beside it")?;
    let guids = c.guids(full);
    let (mut todo, mut seen, mut missing) = (vec![full.to_path_buf()], BTreeSet::new(), BTreeMap::new());
    let mut scripts = BTreeSet::new();
    let project = unity_project(dest);
    let lacks = project.as_deref().and_then(lacks_pipeline);
    // materials drawn by a shader a pipeline brings
    let mut piped = BTreeSet::new();
    let meta = |p: &Path| { let mut s = p.as_os_str().to_owned(); s.push(".meta"); PathBuf::from(s) };
    let text = |p: &Path| p.extension().is_some_and(|e| matches!(e.to_string_lossy().to_lowercase().as_str(), "mat" | "prefab" | "unity" | "asset" | "controller" | "overridecontroller" | "anim" | "meta" | "shadergraph" | "shadersubgraph" | "playable" | "mask"));
    while let Some(p) = todo.pop() {
        if code(&p) { scripts.insert(p.file_name().unwrap_or_default().to_string_lossy().into_owned()); continue; }
        if !seen.insert(p.clone()) { continue; }
        for f in [p.clone(), meta(&p)] {
            if !text(&f) || std::fs::metadata(&f).is_ok_and(|m| m.len() > 64 << 20) { continue; }
            let t = std::fs::read(&f).unwrap_or_default();
            let t = binary::said(&t).unwrap_or_else(|_| String::from_utf8_lossy(&t));
            // the name a reference is kept under; one in a list is under the line before it
            let mut key = String::new();
            for l in t.lines().filter(|l| !l.starts_with("guid:")) {
                let t = l.trim_start();
                if let Some((k, _)) = t.strip_prefix("- ").unwrap_or(t).split_once(':') { if !k.is_empty() && !k.contains(['{', ' ', '"']) { key = k.to_string(); } }
                for g in l.match_indices("guid").filter_map(|(i, _)| { let g: String = l[i + 4..].trim_start_matches(['"', '\\', ':', ' ']).chars().take_while(|c| c.is_ascii_hexdigit()).collect(); (g.len() == 32).then_some(g) }) {
                    // Unity's own start with zeros
                    if g.starts_with("0000000000000000") { continue; }
                    let at = guids.get(&g.to_ascii_lowercase());
                    let mat = f == p && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mat")) && key == "m_Shader";
                    if mat && (at.is_some_and(|q| q.extension().is_some_and(|e| matches!(e.to_string_lossy().to_lowercase().as_str(), "shadergraph" | "shadersubgraph"))) || PIPELINE_SHADERS.contains(&g.to_ascii_lowercase().as_str())) {
                        piped.insert(p.clone());
                        // a shader the project cannot draw is not brought
                        if lacks.is_some() { continue; }
                    }
                    match at { Some(q) => todo.push(q.clone()), None => { missing.entry(g.to_ascii_lowercase()).or_insert(kind(&key)); } }
                }
            }
        }
    }
    // what the project it goes into has is not missing
    if let Some(top) = project.as_ref().filter(|_| !missing.is_empty()) { let have = project_guids(top); missing.retain(|g, _| !have.contains(g)); }
    let mut lost = BTreeMap::new();
    for k in missing.values() { *lost.entry(*k).or_default() += 1; }
    let (mut copied, mut kept, mut broke) = (Vec::new(), Vec::new(), Vec::new());
    let mut made = Vec::new();
    for p in &seen { for f in [p.clone(), meta(p)] {
        let Ok(rel) = f.strip_prefix(&root) else { continue };
        if !f.is_file() { continue; }
        let at = dest.join(rel);
        // the same guid, so what uses it finds it; textures are known by theirs
        let standard = (lacks.is_some() && piped.contains(&f)).then(|| std::fs::read(&f).ok().and_then(|b| crate::facts::mat::from_unity(&String::from_utf8_lossy(&b)).ok())).flatten();
        if lacks.is_some() && piped.contains(&f) { made.push((f.file_name().unwrap_or_default().to_string_lossy().into_owned(), standard.is_some())); }
        let done = match &standard {
            Some(m) => crate::dest::write(dest, &at, crate::facts::mat::to_unity(m, &|t| t.strip_prefix("guid:").map(String::from)).as_bytes(), force),
            None => crate::dest::copy(dest, &at, &f, force),
        };
        match done { Ok(true) => copied.push(at), Ok(false) => kept.push(at), Err(e) => broke.push(e) }
    } }
    // where the project could not be read, each is said
    if lacks.is_none() { made = piped.iter().filter(|_| project.is_none()).map(|p| (p.file_name().unwrap_or_default().to_string_lossy().into_owned(), false)).collect(); }
    Ok(Got { copied, kept, broke, code: scripts.into_iter().collect(), lost, project: project.is_some(), piped: made, lacks, ..Default::default() })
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
/// `root`: the source the model is in, and its folder.
fn texture(ix: &Index, root: (&str, &Path), r: &Rec, model: &Path, name: &str) -> Option<PathBuf> {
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
        if !t.name.eq_ignore_ascii_case(stem) { continue; }
        for f in t.paths.iter().map(|p| t.at(p)).filter(|x| x.0 == root.0).map(|x| x.1) {
            if f.rsplit('/').next().is_some_and(|b| b.eq_ignore_ascii_case(name)) { return Some(root.1.join(f)); }
            other.get_or_insert(root.1.join(f));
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
