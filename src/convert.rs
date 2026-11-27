//! Assets made ready for an engine. What the engine reads itself is copied as it is; the rest is made from the
//! original when asked for, and what could not be carried over is said. The library is only ever read.
use crate::art::{self, Pic};
use crate::photo;
use crate::facts::godot::Cache;
use crate::facts::mat::{self, fl, Alpha, Mat, Slot};
use crate::facts::solid::{Solid, Tri};
use crate::facts::{self, fbx};
use crate::project::file;
use crate::util::{fnv, json_str};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum To { Godot, Unity, Unreal, Gltf }
pub fn to(s: &str) -> Result<To, String> {
    Ok(match s { "godot" => To::Godot, "unity" => To::Unity, "unreal" => To::Unreal, "gltf" | "glb" => To::Gltf, _ => return Err(format!("--for {s}: godot, unity, unreal or gltf")) })
}
impl To {
    /// Its letter in `exts::TABLE`'s engines; glTF takes the pictures Godot reads.
    pub fn letter(self) -> char { match self { To::Unity => 'u', To::Unreal => 'r', _ => 'g' } }
    /// The files an asset may have, the one this engine takes best first.
    pub fn wants(self) -> &'static [&'static str] {
        match self {
            To::Godot => &["tscn", "prefab", "unity", "glb", "gltf", "fbx", "obj"],
            To::Unity => &["prefab", "unity", "fbx", "obj", "tscn", "glb", "gltf"],
            To::Unreal => &["fbx", "glb", "gltf", "tscn", "prefab", "obj"],
            To::Gltf => &["glb", "gltf", "tscn", "prefab", "fbx", "obj"],
        }
    }
    /// Material files it reads.
    pub fn surface(self) -> &'static str { match self { To::Godot => "tres", To::Unity => "mat", _ => "" } }
}

/// A picture a material names: a file, or one inside a model file.
#[derive(Clone)]
pub enum Src { File(PathBuf), Held(Vec<u8>, String) }
impl Src {
    fn key(&self) -> String { match self { Src::File(p) => p.to_string_lossy().into_owned(), Src::Held(b, n) => format!("{n}#{}", b.len()) } }
    fn name(&self) -> String { match self { Src::File(p) => p.file_name().unwrap_or_default().to_string_lossy().into_owned(), Src::Held(_, n) => n.clone() } }
    fn bytes(&self) -> Option<Vec<u8>> { match self { Src::File(p) => std::fs::read(p).ok(), Src::Held(b, _) => Some(b.clone()) } }
    fn pic(&self) -> Option<Pic> { match self { Src::File(p) => photo::load(p), Src::Held(b, _) => art::decode(b) } }
}
pub type Find<'a> = dyn Fn(&str) -> Option<Src> + 'a;

pub struct Job {
    pub to: To, pub dest: PathBuf, root: PathBuf, pub force: bool,
    /// Where textures and materials go under DEST.
    pub textures: String, pub materials: String,
    pub wrote: Vec<PathBuf>, pub kept: Vec<PathBuf>,
    pub exact: BTreeSet<String>, pub near: BTreeSet<String>, pub left: BTreeSet<String>,
    put: HashMap<String, String>, taken: HashMap<String, String>,
    script: Vec<String>,
    /// Meshes of the next FBX that Godot is to keep as files of their own: name and place.
    pub meshes: Vec<(String, String)>,
    /// A scale for the next model's import settings (Godot's root scale); the model's file is never changed.
    pub scale: Option<f32>,
}
fn stem(n: &str) -> &str { n.rsplit_once('.').map_or(n, |x| x.0) }
fn absolute(p: &Path) -> PathBuf { if p.is_absolute() { p.into() } else { std::env::current_dir().unwrap_or_default().join(p) } }
impl Job {
    pub fn new(to: To, dest: &Path, force: bool) -> Job {
        let full = absolute(dest);
        let root = full.ancestors().find(|a| match to { To::Godot => a.join("project.godot").is_file(), To::Unity => a.join("Assets").is_dir() && a.join("ProjectSettings").is_dir(), _ => false }).unwrap_or(&full).to_path_buf();
        Job { to, dest: full, root, force, textures: "Textures".into(), materials: "Materials".into(), wrote: vec![], kept: vec![], exact: Default::default(), near: Default::default(), left: Default::default(), put: Default::default(), taken: Default::default(), script: vec![], meshes: vec![], scale: None }
    }
    /// Its place in the project.
    fn rel(&self, at: &str) -> String { self.dest.join(at).strip_prefix(&self.root).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or(at.into()) }
    pub fn res(&self, at: &str) -> String { format!("res://{}", self.rel(at)) }
    pub fn guid(&self, at: &str) -> String {
        let there = std::fs::read_to_string(self.dest.join(format!("{at}.meta"))).ok();
        there.as_deref().and_then(|t| t.lines().find_map(|l| l.strip_prefix("guid:"))).map(|g| g.trim().to_string()).filter(|g| g.len() == 32)
            .unwrap_or_else(|| { let r = self.rel(at); format!("{:016x}{:016x}", fnv(&format!("afk:{r}")), fnv(&format!("{r}:afk"))) })
    }
    /// `at` is made of names that went through `project::file`, so it stays under DEST.
    pub fn write(&mut self, at: &str, b: &[u8]) -> Result<(), String> {
        let p = self.dest.join(at);
        if at.split('/').any(|c| c == ".." || c.is_empty()) { return Err(format!("{at}: not a place under DEST")); }
        if p.exists() && !self.force { self.kept.push(p); return Ok(()); }
        if let Some(d) = p.parent() { std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?; }
        std::fs::write(&p, b).map_err(|e| format!("{}: {e}", p.display()))?;
        self.wrote.push(p);
        Ok(())
    }
    pub fn copy(&mut self, from: &Path, at: &str) -> Result<(), String> {
        let p = self.dest.join(at);
        if p.exists() && !self.force { self.kept.push(p); return Ok(()); }
        let b = std::fs::read(from).map_err(|e| format!("{}: {e}", from.display()))?;
        self.write(at, &b)
    }
    /// Unity's note beside a file. One that is there is kept: other files know it by its guid.
    fn meta(&mut self, at: &str, body: &str) -> Result<(), String> {
        if self.to != To::Unity || self.dest.join(format!("{at}.meta")).exists() { return Ok(()); }
        let t = format!("fileFormatVersion: 2\nguid: {}\n{body}", self.guid(at));
        self.write(&format!("{at}.meta"), t.as_bytes())
    }
    /// A place for `name` in a folder no other file has taken.
    fn free(&mut self, dir: &str, name: &str, key: &str) -> String {
        let n = file(name);
        for k in 1.. {
            let t = if k == 1 { n.clone() } else { match n.rsplit_once('.') { Some((s, e)) => format!("{s}_{k}.{e}"), None => format!("{n}_{k}") } };
            let at = if dir.is_empty() { t } else { format!("{dir}/{t}") };
            let low = at.to_lowercase();
            match self.taken.get(&low) { Some(x) if x != key => continue, _ => { self.taken.insert(low, key.into()); return at; } }
        }
        unreachable!()
    }
    /// Whether this engine reads a file of this class (`exts`) as it is.
    fn reads(&self, name: &str, class: &str) -> bool {
        crate::exts::of(&crate::exts::ending(name)).is_some_and(|x| x.class == class && x.engines.contains(self.to.letter()))
    }
    /// A texture put in place once. `role`: normal, data (not a colour) or colour.
    pub fn texture(&mut self, s: &Src, role: &str) -> Result<Option<String>, String> {
        let key = format!("{}|{}", s.key(), if self.to == To::Unreal { role } else { "" });
        if let Some(at) = self.put.get(&key) { return Ok(Some(at.clone())); }
        let name = s.name();
        let flip = self.to == To::Unreal && role == "normal";
        let reads = self.reads(&name, "picture");
        // what the engine does not read is given as a PNG, where afk can read it
        if !reads && !photo::is(&name) { self.left.insert(format!("{name}: a kind of picture {:?} does not read", self.to)); return Ok(None); }
        let dir = self.textures.clone();
        let mut at = None;
        if flip || !reads {
            match s.pic() {
                Some(p) => {
                    let p = if flip { art::remade(p, None, true, true).0 } else { p };
                    let t = self.free(&dir, &format!("{}{}.png", stem(&name), if flip { "_dx" } else { "" }), &key);
                    self.write(&t, &art::encode(&p))?;
                    if flip { self.exact.insert("normal maps: green flipped for Unreal".into()); }
                    if !reads { self.near.insert("TIFF and PSD pictures: written as PNG, 8 bits a colour".into()); }
                    at = Some(t);
                }
                None if !reads => { self.left.insert(format!("{name}: a kind of picture {:?} does not read, and no PNG could be made of this one", self.to)); return Ok(None); }
                None => { self.near.insert(format!("{name}: its green could not be flipped; turn on Flip Green Channel in Unreal")); }
            }
        }
        let at = match at { Some(t) => t, None => {
            let t = self.free(&dir, &name, &key);
            self.write(&t, &s.bytes().ok_or(format!("{name}: cannot be read"))?)?;
            t
        } };
        self.meta(&at, &match role {
            "normal" => "TextureImporter:\n  serializedVersion: 12\n  mipmaps:\n    sRGBTexture: 0\n    enableMipMap: 1\n  textureType: 1\n  textureShape: 1\n".to_string(),
            "data" => "TextureImporter:\n  serializedVersion: 12\n  mipmaps:\n    sRGBTexture: 0\n    enableMipMap: 1\n  textureType: 0\n  textureShape: 1\n".into(),
            "sprite" => "TextureImporter:\n  serializedVersion: 12\n  mipmaps:\n    sRGBTexture: 1\n    enableMipMap: 0\n  spriteMode: 1\n  alphaIsTransparency: 1\n  textureType: 8\n  textureShape: 1\n".into(),
            _ => "TextureImporter:\n  serializedVersion: 12\n  mipmaps:\n    sRGBTexture: 1\n    enableMipMap: 1\n  textureType: 0\n  textureShape: 1\n".into(),
        })?;
        self.put.insert(key, at.clone());
        Ok(Some(at))
    }
    /// A sound: every engine reads WAV.
    pub fn sound(&mut self, from: &Path, at: &str) -> Result<(), String> {
        self.copy(from, at)?;
        self.meta(at, "AudioImporter:\n  serializedVersion: 7\n")?;
        if self.to != To::Gltf && !self.reads(at, "sound") { self.left.insert(format!("{at}: a kind of sound {:?} does not read", self.to)); }
        Ok(())
    }
    pub fn asis(&mut self, from: &Path, at: &str) -> Result<(), String> { self.copy(from, at)?; self.meta(at, "DefaultImporter:\n  externalObjects: {}\n") }

    /// Metal, roughness and occlusion as this engine wants them: as they are if they fit, else made into one picture.
    fn masks(&mut self, m: &mut Mat, find: &Find) -> Result<Option<(String, Vec<u8>)>, String> {
        let slots = [m.occ_tex.clone(), m.rough_tex.clone(), m.metal_tex.clone()];
        let [o, r, me] = &slots;
        if slots.iter().all(|s| s.is_none()) { return Ok(None); }
        let is = |s: &Option<Slot>, ch: u8, inv: bool| s.as_ref().is_none_or(|s| s.ch == ch && s.inv == inv);
        let same = |a: &Option<Slot>, b: &Option<Slot>| match (a, b) { (Some(a), Some(b)) => a.tex == b.tex, (None, None) => true, _ => false };
        let one = || { let mut t: Vec<&str> = slots.iter().flatten().map(|s| s.tex.as_str()).collect(); t.dedup(); t.len() == 1 };
        let fits = match self.to {
            To::Godot => slots.iter().flatten().all(|s| !s.inv),
            To::Unity => is(o, 1, false) && is(me, 0, false) && is(r, 3, true) && same(r, me) && (r.is_none() || m.rough == 1.0 || m.rough == 0.0),
            _ => is(o, 0, false) && is(r, 1, false) && is(me, 2, false) && one(),
        };
        if fits { return Ok(None); }
        let pics: Vec<Option<Pic>> = slots.iter().map(|s| s.as_ref().and_then(|s| find(&s.tex)?.pic())).collect();
        let lost: Vec<&str> = slots.iter().zip(&pics).filter(|(s, p)| s.is_some() && p.is_none()).map(|(s, _)| s.as_ref().unwrap().tex.as_str()).collect();
        for t in &lost { self.left.insert(format!("{}: mask {} not found or not readable", m.name, t.rsplit('/').next().unwrap_or(t))); }
        if pics.iter().all(|p| p.is_none()) { (m.occ_tex, m.rough_tex, m.metal_tex) = (None, None, None); return Ok(None); }
        let (w, h) = pics.iter().flatten().fold((1, 1), |a, p| (a.0.max(p.w), a.1.max(p.h)));
        let at = |k: usize, x: usize, y: usize| -> Option<f32> {
            let (s, p) = (slots[k].as_ref()?, pics[k].as_ref()?);
            let c = p.px[y * p.h / h * p.w + x * p.w / w];
            let v = if s.ch < 4 { c[s.ch as usize] as f32 } else { (c[0] as f32 + c[1] as f32 + c[2] as f32) / 3.0 } / 255.0;
            Some(if s.inv { 1.0 - v } else { v })
        };
        let (rf, mf) = (m.rough, m.metal);
        let q = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
        let mut out = Pic::new(w, h, [255; 4]);
        for y in 0..h { for x in 0..w {
            let (o, r, me) = (at(0, x, y).unwrap_or(1.0), at(1, x, y), at(2, x, y));
            out.px[y * w + x] = if self.to == To::Unity { [q(me.map_or(mf, |v| v * mf)), q(o), 0, q(1.0 - r.map_or(rf, |v| v * rf))] } else { [q(o), q(r.map_or(1.0, |v| v)), q(me.map_or(1.0, |v| v)), 255] };
        } }
        let name = format!("{}_{}.png", file(&m.name), if self.to == To::Unity { "metal_smooth" } else { "orm" });
        let key = format!("made:{name}");
        let put = |ch: u8, inv: bool| Some(Slot { tex: key.clone(), ch, inv });
        if self.to == To::Unity {
            (m.metal_tex, m.rough_tex, m.metal, m.rough) = (put(0, false), put(3, true), 1.0, 1.0);
            if o.is_some() { m.occ_tex = put(1, false); }
        } else {
            (m.rough_tex, m.metal_tex) = (r.as_ref().and(put(1, false)), me.as_ref().and(put(2, false)));
            if o.is_some() { m.occ_tex = put(0, false); }
            // in one picture the unused channel is white, so a plain number still counts
            if self.to != To::Godot { (m.rough_tex, m.metal_tex) = (put(1, false), put(2, false)); }
        }
        self.exact.insert("metal, roughness and occlusion repacked into one picture".into());
        Ok(Some((name, art::encode(&out))))
    }
    /// What is said of a material, whichever engine it goes to.
    fn said(&mut self, m: &Mat) {
        let n = if m.name.is_empty() { "a material" } else { &m.name };
        if let Some(s) = &m.shader { self.near.insert(format!("{n}: custom shader{}, carried over by what its inputs are called", if s.starts_with("guid:") || s == "its own" { String::new() } else { format!(" {}", s.rsplit('/').next().unwrap_or(s)) })); }
        if !m.left.is_empty() { self.left.insert(format!("{n}: {}", m.left.join(", "))); }
        match (self.to, m.alpha) { (To::Gltf | To::Unreal, Alpha::Add) => { self.near.insert(format!("{n}: adds its light; made see-through")); } _ => {} }
        if self.to == To::Unity {
            if m.two { self.left.insert(format!("{n}: two-sided (Unity's Standard shader draws one side)")); }
            if m.unlit { self.left.insert(format!("{n}: unlit")); }
        }
    }
    /// A material file for this engine, and where it is. `stem` sets it apart from another of the same name.
    pub fn surface(&mut self, m: &Mat, stem: &str, find: &Find) -> Result<Option<String>, String> {
        let mut m = m.clone();
        if m.name.is_empty() { m.name = stem.into(); }
        self.said(&m);
        let baked = self.masks(&mut m, find)?;
        let mut at: HashMap<String, String> = HashMap::new();
        if let Some((n, b)) = baked { if let Some(p) = self.texture(&Src::Held(b, n.clone()), "data")? { at.insert(format!("made:{n}"), p); } }
        for (role, t) in m.textures() {
            if at.contains_key(t) { continue; }
            let placed = match find(t) { Some(s) => self.texture(&s, match role { "normal" => "normal", "colour" | "emission" => "colour", _ => "data" })?, None => None };
            match placed { Some(p) => { at.insert(t.into(), p); self.exact.insert(format!("{role} textures")); } None => { self.left.insert(format!("{}: {role} texture {} not found", m.name, t.rsplit('/').next().unwrap_or(t))); } }
        }
        self.exact.insert("colours, metal, roughness, glow, transparency and texture repeat".into());
        let text = match self.to {
            To::Godot => mat::to_godot(&m, &|t| at.get(t).map(|p| self.res(p))),
            To::Unity => mat::to_unity(&m, &|t| at.get(t).map(|p| self.guid(p))),
            _ => {
                let t = |t: Option<&str>| t.and_then(|t| at.get(t)).map_or("null".into(), |p| json_str(p));
                let j = format!("{{\"name\":{},\"color\":[{}],\"color_texture\":{},\"normal_texture\":{},\"normal_scale\":{},\"metal\":{},\"roughness\":{},\"orm_texture\":{},\"emission\":[{}],\"emission_power\":{},\"emission_texture\":{},\"alpha\":\"{}\",\"cutoff\":{},\"two_sided\":{},\"unlit\":{},\"uv\":[{}]}}",
                    json_str(&m.name), m.base.map(fl).join(","), t(m.base_tex.as_deref()), t(m.normal.as_deref()), fl(m.bump), fl(m.metal), fl(m.rough), t(m.rough_tex.as_ref().or(m.metal_tex.as_ref()).or(m.occ_tex.as_ref()).map(|s| s.tex.as_str())), m.emit.map(fl).join(","), fl(m.power), t(m.emit_tex.as_deref()),
                    match m.alpha { Alpha::Solid => "solid", Alpha::Cut(_) => "cutout", _ => "blend" }, if let Alpha::Cut(c) = m.alpha { fl(c) } else { "0.5".into() }, m.two, m.unlit, m.uv.map(fl).join(","));
                self.script.push(format!("{{\"material\":{j}}}"));
                return Ok(Some(m.name));
            }
        };
        let ext = self.to.surface();
        let dir = self.materials.clone();
        // beside what it dresses, which may be at the top of DEST
        let place = |n: String| if dir.is_empty() { n } else { format!("{dir}/{n}") };
        let mut name = place(format!("{}.{ext}", file(&m.name)));
        // two models may mean different things by one name
        let other = |p: &Path| std::fs::read(p).is_ok_and(|b| b != text.as_bytes());
        if other(&self.dest.join(&name)) && !(self.force && !self.wrote.contains(&self.dest.join(&name))) { name = place(format!("{}_{}.{ext}", file(stem), file(&m.name))); }
        self.write(&name, text.as_bytes())?;
        self.meta(&name, "NativeFormatImporter:\n  externalObjects: {}\n  mainObjectFileID: 2100000\n")?;
        Ok(Some(name))
    }
    /// An FBX as it is, with materials this engine reads tied to it.
    pub fn fbx(&mut self, from: &Path, at: &str, find: &Find) -> Result<(), String> {
        let b = std::fs::read(from).map_err(|e| format!("{}: {e}", from.display()))?;
        let name = at.rsplit('/').next().unwrap_or(at);
        let s = fbx::solid(&b).unwrap_or_default();
        let mut seen = BTreeSet::new();
        let mut ties: Vec<(String, String)> = Vec::new();
        for m in &s.mats { if seen.insert(m.name.clone()) && !m.name.is_empty() { if let Some(p) = self.surface(m, stem(name), find)? { ties.push((m.name.clone(), p)); } } }
        self.tied(&b, at, &ties)
    }
    /// An FBX and which material file each of its materials stands for.
    pub fn tied(&mut self, b: &[u8], at: &str, ties: &[(String, String)]) -> Result<(), String> {
        self.write(at, b)?;
        self.exact.insert("mesh, skeleton and animation (the FBX as it is)".into());
        let meshes = std::mem::take(&mut self.meshes);
        match self.to {
            To::Godot => {
                let list: Vec<String> = ties.iter().map(|(n, p)| format!("\"{}\": {{\n\"use_external/enabled\": true,\n\"use_external/fallback_path\": \"{q}\",\n\"use_external/path\": \"{q}\"\n}}", n.replace(['"', '\\'], ""), q = self.res(p))).collect();
                let t = format!("[remap]\n\nimporter=\"scene\"\nimporter_version=1\ntype=\"PackedScene\"\n\n[deps]\n\nsource_file=\"{}\"\n\n[params]\n\nnodes/use_name_suffixes=false\nnodes/use_node_type_suffixes=false\n_subresources={{\n\"materials\": {{\n{}\n}}{}\n}}\nfbx/importer=0\n{}", self.res(at), list.join(",\n"), if meshes.is_empty() { String::new() } else { format!(",\n\"meshes\": {{\n{}\n}}", meshes.iter().map(|(n, p)| format!("\"{}\": {{\n\"save_to_file/enabled\": true,\n\"save_to_file/path\": \"{}\"\n}}", n.replace(['"', '\\'], ""), self.res(p))).collect::<Vec<_>>().join(",\n")) }, self.root_scale());
                self.write(&format!("{at}.import"), t.as_bytes())?;
            }
            To::Unity => {
                let list: String = ties.iter().map(|(n, p)| format!("  - first:\n      type: UnityEngine:Material\n      assembly: UnityEngine.CoreModule\n      name: {}\n    second: {{fileID: 2100000, guid: {}, type: 2}}\n", yaml(n), self.guid(p))).collect();
                let t = format!("ModelImporter:\n  serializedVersion: 22200\n  externalObjects:{}\n  materials:\n    materialImportMode: 2\n    materialName: 0\n    materialSearch: 1\n    materialLocation: 1\n  meshes:\n    globalScale: 1\n    useFileScale: 1\n", if list.is_empty() { " {}".into() } else { format!("\n{}", list.trim_end()) });
                self.meta(at, &t)?;
            }
            To::Unreal => {
                let list: Vec<String> = ties.iter().map(|(n, p)| format!("{}:{}", json_str(n), json_str(p))).collect();
                self.script.push(format!("{{\"mesh\":{},\"materials\":{{{}}}}}", json_str(at), list.join(",")));
            }
            To::Gltf => {}
        }
        Ok(())
    }
    /// A model with no file this engine reads, made from its triangles.
    pub fn made(&mut self, s: &Solid, at: &str, find: &Find) -> Result<(), String> {
        let name = stem(at.rsplit('/').next().unwrap_or(at)).to_string();
        if s.rigged { self.left.insert(format!("{name}: skeleton and animation (made as a still mesh)")); }
        self.near.insert("edges: which are smooth and which sharp is worked out again (45 degrees)".into());
        let s = &plain(s);
        if self.to == To::Unity {
            let used: BTreeSet<usize> = s.tris.iter().map(|t| t.mat).filter(|m| *m < s.mats.len()).collect();
            let mut ties = Vec::new();
            for k in used { if let Some(p) = self.surface(&s.mats[k], &name, find)? { ties.push((file(&s.mats[k].name), p)); } }
            let had = self.exact.clone();
            self.tied(&fbx_of(s, &name), at, &ties)?;
            self.exact = had;
            self.exact.insert("triangles and texture places".into());
            return Ok(());
        }
        let b = self.glb(s, &name, find)?;
        self.write(at, &b)?;
        self.exact.insert("triangles and texture places".into());
        Ok(())
    }
    /// One GLB file with its pictures inside.
    fn glb(&mut self, s: &Solid, name: &str, find: &Find) -> Result<Vec<u8>, String> {
        let was = std::mem::replace(&mut self.to, To::Gltf);
        let out = self.glb_of(s, name, find);
        self.to = was;
        out
    }
    fn glb_of(&mut self, s: &Solid, name: &str, find: &Find) -> Result<Vec<u8>, String> {
        let n = normals(s);
        let mut bin: Vec<u8> = Vec::new();
        let (mut views, mut acc, mut prims, mut mats, mut pics): (Vec<String>, Vec<String>, Vec<String>, Vec<String>, Vec<(String, usize)>) = Default::default();
        let view = |bin: &mut Vec<u8>, views: &mut Vec<String>, b: &[u8], target: &str| {
            while bin.len() % 4 > 0 { bin.push(0); }
            views.push(format!("{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{}{target}}}", bin.len(), b.len()));
            bin.extend(b);
            views.len() - 1
        };
        let used: BTreeSet<usize> = s.tris.iter().map(|t| t.mat).collect();
        for k in used {
            let (mut p, mut no, mut uv, mut ix, mut at): (Vec<f32>, Vec<f32>, Vec<f32>, Vec<u32>, HashMap<[u32; 8], u32>) = Default::default();
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for (t, n) in s.tris.iter().zip(&n).filter(|x| x.0.mat == k) { for c in 0..3 {
                let v = [t.p[c][0], t.p[c][1], t.p[c][2], n[c][0], n[c][1], n[c][2], t.uv[c][0], t.uv[c][1]];
                let i = *at.entry(v.map(f32::to_bits)).or_insert_with(|| {
                    p.extend(&v[..3]); no.extend(&v[3..6]); uv.extend(&v[6..]);
                    for q in 0..3 { lo[q] = lo[q].min(v[q]); hi[q] = hi[q].max(v[q]); }
                    (p.len() / 3 - 1) as u32
                });
                ix.push(i);
            } }
            let le = |v: &[f32]| v.iter().flat_map(|x| if x.is_finite() { *x } else { 0.0 }.to_le_bytes()).collect::<Vec<u8>>();
            let count = p.len() / 3;
            let at0 = acc.len();
            for (b, kind, more) in [(le(&p), "VEC3", format!(",\"min\":[{}],\"max\":[{}]", lo.map(|x| x.to_string()).join(","), hi.map(|x| x.to_string()).join(","))), (le(&no), "VEC3", String::new()), (le(&uv), "VEC2", String::new())] {
                let v = view(&mut bin, &mut views, &b, ",\"target\":34962");
                acc.push(format!("{{\"bufferView\":{v},\"componentType\":5126,\"count\":{count},\"type\":\"{kind}\"{more}}}"));
            }
            let b: Vec<u8> = ix.iter().flat_map(|x| x.to_le_bytes()).collect();
            let v = view(&mut bin, &mut views, &b, ",\"target\":34963");
            acc.push(format!("{{\"bufferView\":{v},\"componentType\":5125,\"count\":{},\"type\":\"SCALAR\"}}", ix.len()));
            let mut m = String::new();
            if let Some(x) = s.mats.get(k) {
                let j = self.gmat(x, name, find, &mut |b: Vec<u8>, key: String| {
                    if let Some(i) = pics.iter().position(|p| p.0 == key) { return i; }
                    let v = view(&mut bin, &mut views, &b, "");
                    pics.push((key, v));
                    pics.len() - 1
                })?;
                mats.push(j);
                m = format!(",\"material\":{}", mats.len() - 1);
            }
            prims.push(format!("{{\"attributes\":{{\"POSITION\":{at0},\"NORMAL\":{},\"TEXCOORD_0\":{}}},\"indices\":{}{m}}}", at0 + 1, at0 + 2, at0 + 3));
        }
        let list = |k: &str, v: Vec<String>| if v.is_empty() { String::new() } else { format!(",\"{k}\":[{}]", v.join(",")) };
        let mime = |v: usize, views: &[String], bin: &[u8]| { let o: usize = views[v].split("byteOffset\":").nth(1).and_then(|x| x.split(',').next()?.parse().ok()).unwrap_or(0); if bin.get(o) == Some(&0xff) { "image/jpeg" } else { "image/png" } };
        let images: Vec<String> = pics.iter().map(|(_, v)| format!("{{\"bufferView\":{v},\"mimeType\":\"{}\"}}", mime(*v, &views, &bin))).collect();
        let textures: Vec<String> = (0..images.len()).map(|i| format!("{{\"source\":{i}}}")).collect();
        let ext: Vec<&str> = ["KHR_materials_unlit", "KHR_materials_emissive_strength"].into_iter().filter(|e| mats.iter().any(|m| m.contains(e))).collect();
        let ext = if ext.is_empty() { String::new() } else { format!(",\"extensionsUsed\":[{}]", ext.iter().map(|e| format!("\"{e}\"")).collect::<Vec<_>>().join(",")) };
        while bin.len() % 4 > 0 { bin.push(0); }
        let mut j = format!("{{\"asset\":{{\"version\":\"2.0\",\"generator\":\"afk\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[0]}}],\"nodes\":[{{\"mesh\":0,\"name\":{n}}}],\"meshes\":[{{\"name\":{n},\"primitives\":[{}]}}]{}{}{}{}{}{ext},\"buffers\":[{{\"byteLength\":{}}}]}}", prims.join(","), list("accessors", acc), list("materials", mats), list("textures", textures), list("images", images), list("bufferViews", views), bin.len(), n = json_str(name));
        while j.len() % 4 > 0 { j.push(' '); }
        let mut o = b"glTF\x02\0\0\0".to_vec();
        o.extend(((28 + j.len() + bin.len()) as u32).to_le_bytes());
        o.extend((j.len() as u32).to_le_bytes()); o.extend(b"JSON"); o.extend(j.as_bytes());
        o.extend((bin.len() as u32).to_le_bytes()); o.extend(b"BIN\0"); o.extend(&bin);
        Ok(o)
    }
    fn gmat(&mut self, m: &Mat, stem: &str, find: &Find, put: &mut dyn FnMut(Vec<u8>, String) -> usize) -> Result<String, String> {
        let mut m = m.clone();
        if m.name.is_empty() { m.name = stem.into(); }
        self.said(&m);
        let baked = self.masks(&mut m, find)?;
        let mut img = |job: &mut Job, t: Option<&str>, role: &str| -> Option<usize> {
            let t = t?;
            if let Some((n, b)) = baked.as_ref().filter(|b| t == format!("made:{}", b.0)) { return Some(put(b.clone(), format!("made:{n}"))); }
            let b = find(t).and_then(|s| { let b = s.bytes()?; if b.starts_with(b"\x89PNG") || b.starts_with(&[0xff, 0xd8]) { Some(b) } else { Some(art::encode(&s.pic()?)) } });
            match b { Some(b) => { job.exact.insert(format!("{role} textures")); Some(put(b, t.into())) } None => { job.left.insert(format!("{}: {role} texture {} not found or not readable", m.name, t.rsplit('/').next().unwrap_or(t))); None } }
        };
        let tex = |i: Option<usize>, k: &str, more: &str| i.map_or(String::new(), |i| format!(",\"{k}\":{{\"index\":{i}{more}}}"));
        let lin = |x: f32| if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) };
        let b = [lin(m.base[0]), lin(m.base[1]), lin(m.base[2]), m.base[3]].map(|x| fl(x.clamp(0.0, 1.0))).join(",");
        let base = tex(img(self, m.base_tex.as_deref(), "colour"), "baseColorTexture", "");
        let mr = tex(img(self, m.rough_tex.as_ref().or(m.metal_tex.as_ref()).map(|s| s.tex.as_str()), "metal and roughness"), "metallicRoughnessTexture", "");
        let normal = tex(img(self, m.normal.as_deref(), "normal"), "normalTexture", &format!(",\"scale\":{}", fl(m.bump)));
        let occ = tex(img(self, m.occ_tex.as_ref().map(|s| s.tex.as_str()), "occlusion"), "occlusionTexture", "");
        let glow = m.emit != [0.0; 3];
        let emit = if glow { format!("{},\"emissiveFactor\":[{}]", tex(img(self, m.emit_tex.as_deref(), "emission"), "emissiveTexture", ""), m.emit.map(|x| fl(lin(x.clamp(0.0, 1.0)))).join(",")) } else { String::new() };
        let alpha = match m.alpha { Alpha::Solid => String::new(), Alpha::Cut(c) => format!(",\"alphaMode\":\"MASK\",\"alphaCutoff\":{}", fl(c)), _ => ",\"alphaMode\":\"BLEND\"".into() };
        let mut ext = Vec::new();
        if m.unlit { ext.push("\"KHR_materials_unlit\":{}".to_string()); }
        if glow && m.power != 1.0 { ext.push(format!("\"KHR_materials_emissive_strength\":{{\"emissiveStrength\":{}}}", fl(m.power))); }
        let ext = if ext.is_empty() { String::new() } else { format!(",\"extensions\":{{{}}}", ext.join(",")) };
        self.exact.insert("colours, metal, roughness, glow, transparency and texture repeat".into());
        Ok(format!("{{\"name\":{},\"pbrMetallicRoughness\":{{\"baseColorFactor\":[{b}],\"metallicFactor\":{},\"roughnessFactor\":{}{base}{mr}}}{normal}{occ}{emit}{alpha}{}{ext}}}", json_str(&m.name), fl(m.metal), fl(m.rough), if m.two { ",\"doubleSided\":true" } else { "" }))
    }
    /// A model file for this engine. `at` has no ending yet; what it became is given back.
    /// The import setting line for `scale`, when there is one.
    fn root_scale(&self) -> String { self.scale.map_or(String::new(), |s| format!("nodes/root_scale={s}\n")) }
    /// Godot's import settings for a glTF it reads as it is, when they must say a scale.
    fn scaled(&mut self, at: &str) -> Result<(), String> {
        if self.to != To::Godot || self.scale.is_none() { return Ok(()); }
        let t = format!("[remap]\n\nimporter=\"scene\"\nimporter_version=1\ntype=\"PackedScene\"\n\n[deps]\n\nsource_file=\"{}\"\n\n[params]\n\n{}", self.res(at), self.root_scale());
        self.write(&format!("{at}.import"), t.as_bytes())
    }
    pub fn model(&mut self, from: &Path, at: &str, pack: &str, c: &Cache) -> Result<String, String> {
        let ext = from.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        let find = |t: &str| find_of(from, pack, t, c);
        let as_is = matches!((self.to, ext.as_str()), (To::Godot | To::Unreal | To::Gltf, "glb" | "gltf") | (To::Godot | To::Unity | To::Unreal, "obj"));
        if ext == "fbx" && self.to != To::Gltf { let at = format!("{at}.fbx"); self.fbx(from, &at, &find)?; return Ok(at); }
        if as_is {
            let t = format!("{at}.{ext}");
            self.copy(from, &t)?;
            self.exact.insert(format!("the {ext} as it is"));
            for m in facts::gltf::beside(from) { let d = at.rsplit_once('/').map_or(String::new(), |x| format!("{}/", x.0)); let p = from.parent().unwrap_or(from).join(&m); if p.is_file() { self.copy(&p, &format!("{d}{m}"))?; } else { self.left.insert(format!("{m}: not found beside {}", from.display())); } }
            if ext == "obj" { self.meta(&t, "ModelImporter:\n  serializedVersion: 22200\n  externalObjects: {}\n")?; }
            self.scaled(&t)?;
            return Ok(t);
        }
        let s = facts::solid(from, c)?;
        if self.to == To::Unity && s.rigged && matches!(ext.as_str(), "glb" | "gltf") {
            let t = format!("{at}.{ext}");
            self.asis(from, &t)?;
            self.near.insert(format!("{t}: copied as it is to keep its skeleton; Unity reads it with its glTFast package"));
            return Ok(t);
        }
        let at = format!("{at}.{}", if self.to == To::Unity { "fbx" } else { "glb" });
        self.made(&s, &at, &find)?;
        self.scaled(&at)?;
        Ok(at)
    }
    /// glTF has no material files, so a material comes on a square.
    pub fn square(&mut self, m: &Mat, at: &str, find: &Find) -> Result<(), String> {
        let p = [[-0.5, 0.0, -0.5], [-0.5, 0.0, 0.5], [0.5, 0.0, 0.5], [0.5, 0.0, -0.5]];
        let uv = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];
        let tri = |i: [usize; 3]| Tri { p: i.map(|k| p[k]), uv: i.map(|k| uv[k]), mat: 0 };
        let s = plain(&Solid { tris: vec![tri([0, 1, 2]), tri([0, 2, 3])], mats: vec![m.clone()], ..Default::default() });
        let b = self.glb(&s, stem(at), find)?;
        self.near.insert("glTF has no material files: it comes on a square metre".into());
        self.write(at, &b)
    }
    /// What was said of all of it, and Unreal's script if there is one.
    pub fn done(&mut self) -> Result<(), String> {
        if self.script.is_empty() || self.to != To::Unreal { return Ok(()); }
        let list = self.dest.join("afk_import.json");
        let mut all: BTreeSet<String> = std::fs::read_to_string(&list).unwrap_or_default().lines().map(|l| l.trim_end_matches(',').to_string()).filter(|l| l.starts_with('{')).collect();
        all.extend(std::mem::take(&mut self.script));
        let t = format!("[\n{}\n]\n", all.into_iter().collect::<Vec<_>>().join(",\n"));
        let was = std::mem::replace(&mut self.force, true);
        let r = self.write("afk_import.json", t.as_bytes()).and_then(|_| self.write("afk_import.py", UNREAL.as_bytes()));
        self.force = was;
        self.near.insert("Unreal: run afk_import.py in the editor (Tools, Execute Python Script); it imports the files and makes the materials".into());
        r
    }
    pub fn report(&self) -> String { self.told(12, "; ") }
    pub fn told(&self, most: usize, between: &str) -> String {
        let mut o = String::new();
        let nl = between.starts_with('\n');
        for (k, v) in [("carried over", &self.exact), ("approximated", &self.near), ("left behind", &self.left)] {
            if v.is_empty() { continue; }
            o += &format!("{k}:{}{}\n", if nl { between } else { " " }, v.iter().take(most).cloned().collect::<Vec<_>>().join(between));
            if v.len() > most { o += &format!("  and {} more\n", v.len() - most); }
        }
        o
    }
}
/// The picture a file means by a texture.
pub fn find_of(from: &Path, pack: &str, t: &str, c: &Cache) -> Option<Src> {
    if let Some(i) = t.strip_prefix("image:") {
        let b = facts::gltf::image(from, i.parse().ok()?)?;
        let e = if b.starts_with(&[0xff, 0xd8]) { "jpg" } else { "png" };
        return Some(Src::Held(b, format!("{}_{i}.{e}", from.file_stem()?.to_string_lossy())));
    }
    if !t.contains("..") && !t.starts_with('/') && !t.contains(':') && !t.contains('\\') { let p = from.parent()?.join(t); if p.is_file() { return Some(Src::File(p)); } }
    facts::texture_of(from, pack, t, c).or_else(|| {
        // a working file's name, beside the model or in the Textures folder next to it
        if t.starts_with("guid:") { return None; }
        let (n, dir) = (t.rsplit(['/', '\\']).next()?, from.parent()?);
        let n = stem(n);
        let up = dir.parent()?;
        [dir.to_path_buf(), dir.join("Textures"), up.join("Textures"), up.to_path_buf()].iter().find_map(|d| ["png", "tga", "jpg", "tif", "psd"].iter().map(|e| d.join(format!("{n}.{e}"))).find(|p| p.is_file()))
    }).map(Src::File)
}
fn yaml(s: &str) -> String { if s.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | ' ' | '-' | '.')) && !s.is_empty() && !s.starts_with([' ', '-']) { s.into() } else { format!("'{}'", s.replace('\'', "''").replace(['\n', '\r'], " ")) } }
/// Texture repeat and offset worked into the corners.
fn plain(s: &Solid) -> Solid {
    let mut o = s.clone();
    for t in &mut o.tris { if let Some(m) = s.mats.get(t.mat) { for u in &mut t.uv { *u = [u[0] * m.uv[0] + m.uv[2], u[1] * m.uv[1] + m.uv[3]]; } } else { t.mat = usize::MAX; } }
    for m in &mut o.mats { m.uv = [1.0, 1.0, 0.0, 0.0]; }
    o
}
fn cross(t: &Tri) -> [f32; 3] {
    let (a, b) = ([0, 1, 2].map(|k| t.p[1][k] - t.p[0][k]), [0, 1, 2].map(|k| t.p[2][k] - t.p[0][k]));
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(v: [f32; 3]) -> [f32; 3] { let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(); if l > 1e-20 && l.is_finite() { v.map(|x| x / l) } else { [0.0, 1.0, 0.0] } }
/// Which way each corner faces: faces that meet at less than 45 degrees are smooth.
fn normals(s: &Solid) -> Vec<[[f32; 3]; 3]> {
    let key = |p: [f32; 3]| p.map(|x| (x * 10000.0).round() as i64);
    let n: Vec<([f32; 3], [f32; 3])> = s.tris.iter().map(|t| { let c = cross(t); (c, unit(c)) }).collect();
    let mut at: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    for (i, t) in s.tris.iter().enumerate() { for p in t.p { at.entry(key(p)).or_default().push(i as u32); } }
    s.tris.iter().enumerate().map(|(i, t)| t.p.map(|p| {
        let mut v = [0f32; 3];
        for j in at[&key(p)].iter().take(64) { let (a, b) = (n[*j as usize], n[i].1); if a.1[0] * b[0] + a.1[1] * b[1] + a.1[2] * b[2] > 0.707 { for k in 0..3 { v[k] += a.0[k]; } } }
        let v = unit(v);
        if v == [0.0, 1.0, 0.0] { n[i].1 } else { v }
    })).collect()
}

// ---- a still mesh as FBX 7.4, binary, in centimetres

enum V<'a> { I(i32), L(i64), D(f64), S(&'a str), Raw(Vec<u8>), Ds(Vec<f64>), Is(Vec<i32>) }
struct Nd<'a>(&'a str, Vec<V<'a>>, Vec<Nd<'a>>);
fn put(o: &mut Vec<u8>, n: &Nd) {
    let at = o.len();
    o.extend([0; 12]); o.push(n.0.len() as u8); o.extend(n.0.as_bytes());
    let p0 = o.len();
    for v in &n.1 { match v {
        V::I(x) => { o.push(b'I'); o.extend(x.to_le_bytes()); }
        V::L(x) => { o.push(b'L'); o.extend(x.to_le_bytes()); }
        V::D(x) => { o.push(b'D'); o.extend(x.to_le_bytes()); }
        V::S(x) => { o.push(b'S'); o.extend((x.len() as u32).to_le_bytes()); o.extend(x.as_bytes()); }
        V::Raw(x) => { o.push(b'R'); o.extend((x.len() as u32).to_le_bytes()); o.extend(x); }
        V::Ds(x) => { o.push(b'd'); for k in [x.len() as u32, 0, x.len() as u32 * 8] { o.extend(k.to_le_bytes()); } for y in x { o.extend(y.to_le_bytes()); } }
        V::Is(x) => { o.push(b'i'); for k in [x.len() as u32, 0, x.len() as u32 * 4] { o.extend(k.to_le_bytes()); } for y in x { o.extend(y.to_le_bytes()); } }
    } }
    let p1 = o.len();
    for k in &n.2 { put(o, k); }
    // a block with blocks in it, or with nothing at all, is closed by an empty one
    if !n.2.is_empty() || n.1.is_empty() { o.extend([0; 13]); }
    let end = o.len() as u32;
    for (k, v) in [end, n.1.len() as u32, (p1 - p0) as u32].into_iter().enumerate() { o[at + k * 4..at + k * 4 + 4].copy_from_slice(&v.to_le_bytes()); }
}
pub fn fbx_of(s: &Solid, name: &str) -> Vec<u8> {
    let n = normals(s);
    let (mut v, mut ix, mut nor, mut uv, mut uvix, mut mats): (Vec<f64>, Vec<i32>, Vec<f64>, Vec<f64>, Vec<i32>, Vec<i32>) = Default::default();
    let (mut at, mut uat): (HashMap<[u32; 3], i32>, HashMap<[u32; 2], i32>) = Default::default();
    let used: Vec<usize> = s.tris.iter().map(|t| t.mat).filter(|m| *m < s.mats.len()).collect::<BTreeSet<_>>().into_iter().collect();
    for (t, n) in s.tris.iter().zip(&n) {
        for c in 0..3 {
            let i = *at.entry(t.p[c].map(f32::to_bits)).or_insert_with(|| { v.extend(t.p[c].map(|x| x as f64 * 100.0)); (v.len() / 3 - 1) as i32 });
            ix.push(if c == 2 { !i } else { i });
            nor.extend(n[c].map(|x| x as f64));
            uvix.push(*uat.entry(t.uv[c].map(f32::to_bits)).or_insert_with(|| { uv.extend([t.uv[c][0] as f64, 1.0 - t.uv[c][1] as f64]); (uv.len() / 2 - 1) as i32 }));
        }
        mats.push(used.iter().position(|u| *u == t.mat).unwrap_or(0) as i32);
    }
    let int = |k: &'static str, x: i32| Nd("P", vec![V::S(k), V::S("int"), V::S("Integer"), V::S(""), V::I(x)], vec![]);
    let dbl = |k: &'static str, x: f64| Nd("P", vec![V::S(k), V::S("double"), V::S("Number"), V::S(""), V::D(x)], vec![]);
    let one = |k: &'static str, x: V<'static>| Nd(k, vec![x], vec![]);
    let of = |n: &str, k: &str| format!("{n}\0\x01{k}");
    let (gn, mn) = (of(name, "Geometry"), of(name, "Model"));
    let names: Vec<String> = used.iter().map(|k| of(&file(&s.mats[*k].name), "Material")).collect();
    let layer = |k: &'static str| Nd("LayerElement", vec![], vec![one("Type", V::S(k)), one("TypedIndex", V::I(0))]);
    let mut objects = vec![
        Nd("Geometry", vec![V::L(1000), V::S(&gn), V::S("Mesh")], vec![
            Nd("Vertices", vec![V::Ds(v)], vec![]), Nd("PolygonVertexIndex", vec![V::Is(ix)], vec![]), one("GeometryVersion", V::I(124)),
            Nd("LayerElementNormal", vec![V::I(0)], vec![one("Version", V::I(101)), one("Name", V::S("")), one("MappingInformationType", V::S("ByPolygonVertex")), one("ReferenceInformationType", V::S("Direct")), Nd("Normals", vec![V::Ds(nor)], vec![])]),
            Nd("LayerElementUV", vec![V::I(0)], vec![one("Version", V::I(101)), one("Name", V::S("UVMap")), one("MappingInformationType", V::S("ByPolygonVertex")), one("ReferenceInformationType", V::S("IndexToDirect")), Nd("UV", vec![V::Ds(uv)], vec![]), Nd("UVIndex", vec![V::Is(uvix)], vec![])]),
            Nd("LayerElementMaterial", vec![V::I(0)], vec![one("Version", V::I(101)), one("Name", V::S("")), one("MappingInformationType", V::S("ByPolygon")), one("ReferenceInformationType", V::S("IndexToDirect")), Nd("Materials", vec![V::Is(mats)], vec![])]),
            Nd("Layer", vec![V::I(0)], vec![one("Version", V::I(100)), layer("LayerElementNormal"), layer("LayerElementUV"), layer("LayerElementMaterial")]),
        ]),
        Nd("Model", vec![V::L(1001), V::S(&mn), V::S("Mesh")], vec![one("Version", V::I(232)), Nd("Properties70", vec![], vec![]), one("Shading", V::S("Y")), one("Culling", V::S("CullingOff"))]),
    ];
    let mut joins = vec![Nd("C", vec![V::S("OO"), V::L(1001), V::L(0)], vec![]), Nd("C", vec![V::S("OO"), V::L(1000), V::L(1001)], vec![])];
    for (i, nm) in names.iter().enumerate() {
        let c = s.mats[used[i]].base;
        objects.push(Nd("Material", vec![V::L(2000 + i as i64), V::S(nm), V::S("")], vec![one("Version", V::I(102)), one("ShadingModel", V::S("phong")), one("MultiLayer", V::I(0)), Nd("Properties70", vec![], vec![Nd("P", vec![V::S("DiffuseColor"), V::S("Color"), V::S(""), V::S("A"), V::D(c[0] as f64), V::D(c[1] as f64), V::D(c[2] as f64)], vec![])])]));
        joins.push(Nd("C", vec![V::S("OO"), V::L(2000 + i as i64), V::L(1001)], vec![]));
    }
    let count = |k: &'static str, n: i32| Nd("ObjectType", vec![V::S(k)], vec![one("Count", V::I(n))]);
    let mut types = vec![one("Version", V::I(100)), one("Count", V::I(3 + names.len() as i32)), count("GlobalSettings", 1), count("Geometry", 1), count("Model", 1)];
    if !names.is_empty() { types.push(count("Material", names.len() as i32)); }
    let top = vec![
        Nd("FBXHeaderExtension", vec![], vec![one("FBXHeaderVersion", V::I(1003)), one("FBXVersion", V::I(7400)), one("EncryptionType", V::I(0)),
            Nd("CreationTimeStamp", vec![], [("Version", 1000), ("Year", 1970), ("Month", 1), ("Day", 1), ("Hour", 10), ("Minute", 0), ("Second", 0), ("Millisecond", 0)].map(|(k, x)| one(k, V::I(x))).into()), one("Creator", V::S("afk"))]),
        Nd("FileId", vec![V::Raw(vec![0x28, 0xb3, 0x2a, 0xeb, 0xb6, 0x24, 0xcc, 0xc2, 0xbf, 0xc8, 0xb0, 0x2a, 0xa9, 0x2b, 0xfc, 0xf1])], vec![]),
        one("CreationTime", V::S("1970-01-01 10:00:00:000")), one("Creator", V::S("afk")),
        Nd("GlobalSettings", vec![], vec![one("Version", V::I(1000)), Nd("Properties70", vec![], vec![int("UpAxis", 1), int("UpAxisSign", 1), int("FrontAxis", 2), int("FrontAxisSign", 1), int("CoordAxis", 0), int("CoordAxisSign", 1), int("OriginalUpAxis", 1), int("OriginalUpAxisSign", 1), dbl("UnitScaleFactor", 1.0), dbl("OriginalUnitScaleFactor", 1.0)])]),
        Nd("Documents", vec![], vec![one("Count", V::I(1)), Nd("Document", vec![V::L(9000), V::S(""), V::S("Scene")], vec![Nd("Properties70", vec![], vec![]), one("RootNode", V::L(0))])]),
        Nd("References", vec![], vec![]),
        Nd("Definitions", vec![], types), Nd("Objects", vec![], objects), Nd("Connections", vec![], joins),
    ];
    let mut o = b"Kaydara FBX Binary  \0\x1a\0".to_vec();
    o.extend(7400u32.to_le_bytes());
    for n in &top { put(&mut o, n); }
    o.extend([0; 13]);
    o.extend([0xfa, 0xbc, 0xab, 0x09, 0xd0, 0xc8, 0xd4, 0x66, 0xb1, 0x76, 0xfb, 0x83, 0x1c, 0xf7, 0x26, 0x7e]);
    o.extend([0; 4]);
    let pad = (16 - o.len() % 16) % 16;
    o.extend(vec![0; if pad == 0 { 16 } else { pad }]);
    o.extend(7400u32.to_le_bytes());
    o.extend([0; 120]);
    o.extend([0xf8, 0x5a, 0x8c, 0x6a, 0xde, 0xf5, 0xd9, 0x7e, 0xec, 0xe9, 0x0c, 0xe3, 0x75, 0x8f, 0x29, 0x0b]);
    o
}

/// Run inside the Unreal editor: imports what is listed beside it and makes the materials.
const UNREAL: &str = r#"import json, os, unreal
here = os.path.dirname(os.path.abspath(__file__))
game = "/Game/" + os.path.basename(here)
tools = unreal.AssetToolsHelpers.get_asset_tools()
lib = unreal.MaterialEditingLibrary
with open(os.path.join(here, "afk_import.json")) as f:
    items = json.load(f)
done = {}

def bring(path):
    if path in done:
        return done[path]
    t = unreal.AssetImportTask()
    t.filename = os.path.join(here, path)
    t.destination_path = game + ("/" + os.path.dirname(path) if os.path.dirname(path) else "")
    t.automated, t.save, t.replace_existing = True, True, True
    tools.import_asset_tasks([t])
    got = [unreal.load_asset(p) for p in t.imported_object_paths]
    done[path] = got[0] if got else None
    return done[path]

def sample(m, path, kind, uv, y):
    t = bring(path)
    if t is None:
        return None
    if kind == "normal":
        t.set_editor_property("compression_settings", unreal.TextureCompressionSettings.TC_NORMALMAP)
    if kind != "color":
        t.set_editor_property("srgb", False)
    n = lib.create_material_expression(m, unreal.MaterialExpressionTextureSample, -600, y)
    n.texture = t
    n.sampler_type = {"normal": unreal.MaterialSamplerType.SAMPLERTYPE_NORMAL, "color": unreal.MaterialSamplerType.SAMPLERTYPE_COLOR}.get(kind, unreal.MaterialSamplerType.SAMPLERTYPE_LINEAR_COLOR)
    if uv[0] != 1 or uv[1] != 1:
        c = lib.create_material_expression(m, unreal.MaterialExpressionTextureCoordinate, -900, y)
        c.u_tiling, c.v_tiling = uv[0], uv[1]
        lib.connect_material_expressions(c, "", n, "UVs")
    return n

def number(m, x, y):
    n = lib.create_material_expression(m, unreal.MaterialExpressionConstant, -600, y)
    n.r = x
    return n

def times(m, a, aout, b, y):
    n = lib.create_material_expression(m, unreal.MaterialExpressionMultiply, -300, y)
    lib.connect_material_expressions(a, aout, n, "A")
    lib.connect_material_expressions(b, "", n, "B")
    return n

def linear(c):
    return [x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in c[:3]]

def colour(m, c, by, y):
    n = lib.create_material_expression(m, unreal.MaterialExpressionConstant3Vector, -600, y)
    r, g, b = [x * by for x in linear(c)]
    n.constant = unreal.LinearColor(r, g, b, 1)
    return n

made = {}
P = unreal.MaterialProperty
for x in [i["material"] for i in items if "material" in i]:
    m = tools.create_asset("M_" + x["name"], game + "/Materials", unreal.Material, unreal.MaterialFactoryNew())
    if m is None:
        made[x["name"]] = unreal.load_asset(game + "/Materials/M_" + x["name"])
        continue
    m.set_editor_property("two_sided", x["two_sided"])
    if x["unlit"]:
        m.set_editor_property("shading_model", unreal.MaterialShadingModel.MSM_UNLIT)
    if x["alpha"] != "solid":
        m.set_editor_property("blend_mode", unreal.BlendMode.BLEND_MASKED if x["alpha"] == "cutout" else unreal.BlendMode.BLEND_TRANSLUCENT)
        m.set_editor_property("opacity_mask_clip_value", x["cutoff"])
    tint = colour(m, x["color"], 1, 0)
    out, base = P.MP_EMISSIVE_COLOR if x["unlit"] else P.MP_BASE_COLOR, tint
    t = sample(m, x["color_texture"], "color", x["uv"], -200) if x["color_texture"] else None
    if t:
        base = times(m, t, "RGB", tint, -100)
        if x["alpha"] != "solid":
            lib.connect_material_property(t, "A", P.MP_OPACITY_MASK if x["alpha"] == "cutout" else P.MP_OPACITY)
    elif x["alpha"] == "blend":
        lib.connect_material_property(number(m, x["color"][3], 900), "", P.MP_OPACITY)
    lib.connect_material_property(base, "", out)
    orm = sample(m, x["orm_texture"], "data", x["uv"], 300) if x["orm_texture"] else None
    for key, channel, prop, y in (("roughness", "G", P.MP_ROUGHNESS, 350), ("metal", "B", P.MP_METALLIC, 450)):
        n = number(m, x[key], y)
        lib.connect_material_property(times(m, orm, channel, n, y) if orm else n, "", prop)
    if orm:
        lib.connect_material_property(orm, "R", P.MP_AMBIENT_OCCLUSION)
    n = sample(m, x["normal_texture"], "normal", x["uv"], 600) if x["normal_texture"] else None
    if n:
        lib.connect_material_property(n, "RGB", P.MP_NORMAL)
    if any(x["emission"]) and not x["unlit"]:
        e = colour(m, x["emission"], x["emission_power"], 750)
        t = sample(m, x["emission_texture"], "color", x["uv"], 800) if x["emission_texture"] else None
        lib.connect_material_property(times(m, t, "RGB", e, 780) if t else e, "", P.MP_EMISSIVE_COLOR)
    lib.recompile_material(m)
    unreal.EditorAssetLibrary.save_loaded_asset(m)
    made[x["name"]] = m
for x in [i for i in items if "mesh" in i]:
    a = bring(x["mesh"])
    if a is None:
        continue
    if isinstance(a, unreal.SkeletalMesh):
        mats = a.materials
        for s in mats:
            k = made.get(x["materials"].get(str(s.material_slot_name)))
            if k:
                s.set_editor_property("material_interface", k)
        a.set_editor_property("materials", mats)
    elif isinstance(a, unreal.StaticMesh):
        for i, s in enumerate(a.static_materials):
            k = made.get(x["materials"].get(str(s.material_slot_name)))
            if k:
                a.set_material(i, k)
    unreal.EditorAssetLibrary.save_loaded_asset(a)
"#;

#[cfg(test)]
mod tests {
    use super::*;
    fn block() -> Solid {
        let mut s = facts::solid::tests::block(2.0, 1.0, 3.0);
        s.mats = vec![Mat { name: "Red".into(), base: [1.0, 0.0, 0.0, 1.0], metal: 0.5, rough: 0.25, uv: [2.0, 1.0, 0.0, 0.0], ..Default::default() }];
        for t in &mut s.tris { t.mat = 0; t.uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]; }
        s
    }
    fn same(a: &Solid, b: &Solid) {
        assert_eq!(a.tris.len(), b.tris.len());
        for (x, y) in a.tris.iter().zip(&b.tris) { for c in 0..3 { for k in 0..3 { assert!((x.p[c][k] - y.p[c][k]).abs() < 1e-5); } for k in 0..2 { assert!((x.uv[c][k] - y.uv[c][k]).abs() < 1e-5, "{:?} {:?}", x.uv, y.uv); } } }
    }
    #[test]
    fn a_mesh_written_as_fbx_reads_back_the_same() {
        let s = plain(&block());
        let r = fbx::solid(&fbx_of(&s, "Box")).unwrap();
        same(&s, &r);
        assert_eq!((r.mats.len(), r.mats[0].name.as_str(), r.mats[0].base), (1, "Red", [1.0, 0.0, 0.0, 1.0]));
        assert_eq!(s.tris[0].uv[1], [2.0, 0.0], "its repeat is in its corners");
    }
    #[test]
    fn a_mesh_written_as_glb_reads_back_the_same() {
        let d = crate::fixture::tmp("glb");
        let s = plain(&block());
        let mut j = Job::new(To::Unreal, &d, true);
        j.made(&block(), "Box.glb", &|_| None).unwrap();
        let r = facts::gltf::solid(&d.join("Box.glb")).unwrap();
        let _ = std::fs::remove_dir_all(&d);
        same(&s, &r);
        assert_eq!((r.mats[0].name.as_str(), r.mats[0].metal, r.mats[0].rough), ("Red", 0.5, 0.25));
        assert!((r.mats[0].base[0] - 1.0).abs() < 1e-3);
    }
    #[test]
    fn faces_that_meet_gently_are_smooth_and_a_box_stays_sharp() {
        let s = block();
        for (n, t) in normals(&s).iter().zip(&s.tris) { let f = unit(cross(t)); for c in n { for k in 0..3 { assert!((c[k] - f[k]).abs() < 1e-4, "{c:?} {f:?}"); } } }
    }
    #[test]
    fn masks_are_repacked_for_each_engine() {
        // Unity's picture: metal in red, smoothness in alpha
        let mut p = Pic::new(2, 1, [255, 10, 20, 0]);
        p.px[1] = [0, 10, 20, 255];
        let held = art::encode(&p);
        let find = |_: &str| Some(Src::Held(held.clone(), "ms.png".into()));
        let m = Mat { name: "M".into(), metal: 1.0, metal_tex: Some(Slot { tex: "a".into(), ch: 0, inv: false }), rough_tex: Some(Slot { tex: "a".into(), ch: 3, inv: true }), ..Default::default() };
        let go = |to: To| { let mut j = Job::new(to, Path::new("/nowhere"), true); let mut n = m.clone(); let b = j.masks(&mut n, &find).unwrap(); (b.map(|b| art::decode(&b.1).unwrap().px), n) };
        assert_eq!(go(To::Unity).0, None, "it is Unity's own");
        for e in [To::Godot, To::Unreal, To::Gltf] { assert_eq!(go(e).0.unwrap(), [[255, 255, 255, 255], [255, 0, 0, 255]], "{e:?}: rough in green, metal in blue"); }
        let g = go(To::Godot).1;
        assert_eq!((g.rough_tex.unwrap().ch, g.metal_tex.unwrap().ch), (1, 2));
        // and the other way, with numbers laid over the pictures
        let m = Mat { name: "M".into(), metal: 0.5, rough: 0.5, rough_tex: Some(Slot { tex: "a".into(), ch: 0, inv: false }), ..Default::default() };
        let mut n = m.clone();
        let b = Job::new(To::Unity, Path::new("/nowhere"), true).masks(&mut n, &find).unwrap().unwrap();
        assert_eq!(art::decode(&b.1).unwrap().px, [[128, 255, 0, 128], [128, 255, 0, 255]]);
        assert!(Job::new(To::Godot, Path::new("/nowhere"), true).masks(&mut m.clone(), &find).unwrap().is_none(), "Godot picks the channel itself");
    }
}
