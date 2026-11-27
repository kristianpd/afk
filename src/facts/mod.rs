//! Measured facts read straight from asset files. No engine is started and nothing in a file is run.
pub mod binary;
pub mod fbx;
pub mod feel;
pub mod flat;
pub mod godot;
pub mod gltf;
pub mod look;
pub mod mat;
pub mod media;
pub mod motion;
pub mod res;
pub mod worn;
pub mod solid;
pub mod sound;
pub mod thing;
pub mod unity;
use std::path::Path;

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Facts {
    /// Width, height, depth in metres, y up. All zero when unknown.
    pub size: [f32; 3],
    pub tris: u32,
    /// For example "2 box, 1 convex".
    pub colliders: String,
    pub lods: u32,
    pub ms: u32,
    pub px: [u32; 2],
    pub textures: String,
    pub err: String,
    /// Words for what it is like, and 32 numbers (in hex) that are close for things that are alike.
    pub tags: String,
    pub print: String,
    /// What its pieces, marked places, shapes and takes are called.
    pub parts: String,
    /// What it is, however it was saved: a model's `solid::core`, or the sum of a picture's pixels or a sound's samples.
    pub core: String,
    /// Which version of its reader measured it.
    pub ver: u32,
}
impl Facts {
    pub fn err(e: &str) -> Facts { Facts { err: e.into(), ..Default::default() } }
    pub fn line(&self) -> String {
        let c = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        format!("{:.3}\t{:.3}\t{:.3}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", self.size[0], self.size[1], self.size[2], self.tris,
            c(&self.colliders), self.lods, self.ms, self.px[0], self.px[1], c(&self.textures), c(&self.err), c(&self.tags), self.print, self.ver, c(&self.parts), self.core)
    }
    pub fn parse(c: &[&str]) -> Option<Facts> {
        if c.len() < 11 { return None; }
        let f = |i: usize| c[i].parse().unwrap_or(0.0);
        let u = |i: usize| c[i].parse().unwrap_or(0);
        Some(Facts { size: [f(0), f(1), f(2)], tris: u(3), colliders: c[4].into(), lods: u(5), ms: u(6), px: [u(7), u(8)], textures: c[9].into(), err: c[10].into(), tags: c.get(11).unwrap_or(&"").to_string(), print: c.get(12).unwrap_or(&"").to_string(), ver: c.get(13).and_then(|v| v.parse().ok()).unwrap_or(0), parts: c.get(14).unwrap_or(&"").to_string(), core: c.get(15).unwrap_or(&"").to_string() })
    }
}

/// Raised when a reader learns to say more; files measured by an older one are read again.
pub fn ver(ext: &str) -> u32 { match ext { "tres" | "wav" => 2, "mat" => 5, "png" | "tga" => 5, "jpg" | "jpeg" => 1, "anim" => 2, "glb" | "gltf" | "obj" => 5, "fbx" => 9, "tscn" => 7, "prefab" => 9, "unity" => 3, _ => 0 } }
/// Whether what an older reader measured must be measured again. A reader that learnt to say more of only some files
/// leaves the others as they were: an FBX that draws nothing and has takes, is in text or is of version 6, a prefab
/// whose meshes were not found, a picture with import
/// settings beside it (`meta`), a Unity file saved as binary, a prefab that may be a screen piece (nothing drawn of it,
/// or read only as a scene).
pub fn stale(ext: &str, f: &Facts, meta: bool) -> bool {
    if f.ver >= ver(ext) { return false; }
    // FBX in its text form was not read before FBX 8
    let text = f.err.starts_with("text FBX");
    // nor files of version 6, binary ones of which seemed to hold no mesh, nor the meshes prefabs took from them
    let six = f.err == "no mesh in file" || f.err.starts_with("text FBX 6");
    let lost = f.err.contains("not found in their model") || f.err.contains("mesh was not found");
    // nor were Unity files saved as binary, before these
    let binary = f.err.contains("saved as binary");
    // nor was a screen piece with nothing to draw, or one a demo folder holds, said to be one
    let screen = f.err.contains("user interface") || f.err.is_empty() && f.tags.is_empty() && f.tris == 0 && f.size == [0.0; 3];
    match (ext, f.ver) {
        // one with shapes to collide with and nothing drawn may have taken its mesh from such a file too
        ("prefab", 8) => lost || screen && !f.colliders.is_empty(),
        ("prefab", 7) => screen || lost,
        ("prefab", 6) => binary || screen || lost,
        ("unity", 2) | ("anim", 1) => binary,
        ("fbx", 8) => six,
        ("fbx", 7) => text || six,
        ("fbx", 6) => text || six || (f.tris == 0 && f.ms > 0 && f.print.is_empty() && f.err.is_empty()),
        ("png" | "tga", 4) | ("jpg" | "jpeg", 0) => meta,
        _ => true,
    }
}
/// A print as it is kept in a line.
pub fn hex(p: &[u8; 32]) -> String { p.iter().map(|b| format!("{b:02x}")).collect() }
pub fn unhex(s: &str) -> Option<[u8; 32]> {
    let mut o = [0; 32];
    if s.len() != 64 || !s.is_ascii() { return None; }
    for (i, b) in o.iter_mut().enumerate() { *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?; }
    Some(o)
}
/// How unlike two things are, 0 to 1. None when they are not the same sort of thing.
pub fn apart(a: &[u8], b: &[u8]) -> Option<f32> {
    const SOUND: [u8; 32] = [0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 2, 2, 2, 2, 1, 1];
    const PICTURE: [u8; 32] = [0, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 2, 3, 3, 2, 2, 5];
    const MATERIAL: [u8; 32] = [0, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 2, 3, 4, 3, 4, 3];
    const SHAPE: [u8; 32] = [0, 5, 5, 4, 3, 3, 3, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1];
    const MOTION: [u8; 32] = [0, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 5, 4, 4, 4, 2, 3, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1];
    if a[0] != b[0] { return None; }
    let w = match a[0] { 1 => &SOUND, 2 => &PICTURE, 3 => &SHAPE, 4 => &MATERIAL, 5 => &MOTION, _ => return None };
    let (mut d, mut t) = (0u32, 0u32);
    for i in 1..32 { d += w[i] as u32 * a[i].abs_diff(b[i]) as u32; t += w[i] as u32; }
    Some(d as f32 / (t * 255) as f32)
}

/// Counted list of kinds: ["box","box","mesh"] -> "2 box, 1 mesh".
pub fn counted(v: &[String]) -> String {
    let mut k: Vec<&String> = v.iter().collect();
    k.sort();
    k.dedup();
    k.iter().map(|x| format!("{} {}", v.iter().filter(|y| y == x).count(), x)).collect::<Vec<_>>().join(", ")
}

pub fn can_read(ext: &str) -> bool { crate::exts::of(ext).is_some_and(|x| x.read) }

/// A file larger than this is not a model or material.
const MOST: u64 = 1 << 30;
fn bytes(path: &Path) -> Result<Vec<u8>, String> {
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > MOST { return Err("too large to read".into()); }
    std::fs::read(path).map_err(|e| e.to_string())
}
/// The triangles and materials of a model file.
pub fn solid(path: &Path, c: &godot::Cache) -> Result<solid::Solid, String> {
    match path.extension().unwrap_or_default().to_string_lossy().to_lowercase().as_str() {
        "fbx" => fbx::all(&bytes(path)?).map(|(f, mut s, unit)| { imported(path, unit, f, &mut s); s }).map_err(|e| e.into()),
        "glb" | "gltf" => gltf::solid(path),
        "tscn" => godot::solid(path, c),
        "prefab" => unity::solid(path, c),
        "obj" => Ok(solid::Solid { tris: media::obj_mesh(path)?.into_iter().flat_map(|g| g.1).map(|t| solid::Tri { p: t.map(|p| p.map(|x| x as f32)), uv: [[0.0; 2]; 3], mat: usize::MAX }).collect(), ..Default::default() }),
        _ => Err("no triangles can be read from it".into()),
    }
}
/// How much larger or smaller the Unity import settings beside a model file make it than its own unit says: 1 with none.
pub fn import_scale(path: &Path, unit: f64) -> f32 {
    let mut meta = path.as_os_str().to_owned();
    meta.push(".meta");
    let Some(t) = std::fs::metadata(&meta).ok().filter(|m| m.len() < 4 << 20).and_then(|_| std::fs::read(&meta).ok()) else { return 1.0 };
    let k = unity::Note::new(&String::from_utf8_lossy(&t)).scale(unit) as f32;
    if k.is_finite() && k > 0.0 { k } else { 1.0 }
}
/// A model file as Unity brings it in.
fn imported(path: &Path, unit: f64, f: Facts, s: &mut solid::Solid) -> Facts {
    let k = import_scale(path, unit);
    if k == 1.0 { return f; }
    for p in s.tris.iter_mut().flat_map(|t| t.p.iter_mut()) { for x in p.iter_mut() { *x *= k; } }
    Facts { size: f.size.map(|x| x * k), ..f }
}
type Pics = Vec<Option<std::sync::Arc<crate::art::Pic>>>;
/// A small copy of the picture each material is drawn with.
pub fn pics(path: &Path, s: &solid::Solid, pack: &str, c: &godot::Cache) -> Pics {
    s.mats.iter().map(|m| {
        let p = pic(path, m.base_tex.as_deref()?, pack, c)?;
        let masks: Vec<_> = m.masks.iter().filter_map(|(t, k)| Some((pic(path, t, pack, c)?, *k))).collect();
        Some(if masks.is_empty() { p } else { std::sync::Arc::new(masked(&p, &masks)) })
    }).collect()
}
/// A picture with the parts a shader colours from masks coloured in: each mask's red says how much.
pub fn masked(p: &crate::art::Pic, masks: &[(std::sync::Arc<crate::art::Pic>, [f32; 4])]) -> crate::art::Pic {
    let mut o = p.clone();
    for (mk, k) in masks.iter().filter(|m| m.0.w > 0 && m.0.h > 0) {
        for y in 0..o.h {
            for x in 0..o.w {
                let v = mk.px[(y * mk.h / o.h) * mk.w + x * mk.w / o.w][0] as f32 / 255.0 * k[3];
                let c = &mut o.px[y * o.w + x];
                for i in 0..3 { c[i] = (c[i] as f32 * (1.0 - v + v * k[i].clamp(0.0, 1.0))).clamp(0.0, 255.0) as u8; }
            }
        }
    }
    o
}
/// A picture a model's material names.
fn pic(path: &Path, t: &str, pack: &str, c: &godot::Cache) -> Option<std::sync::Arc<crate::art::Pic>> {
    {
        if let Some(i) = t.strip_prefix("image:") { return c.inside(path, i.parse().ok()?); }
        if let Some(g) = t.strip_prefix("guid:") { return c.pic(&c.guid(path, g)?); }
        if let Some(r) = t.strip_prefix("res://") {
            let f = (!r.split('/').any(|x| x == "..")).then(|| godot::root(path, r, c).join(r)).filter(|f| f.is_file());
            return c.pic(&f.or_else(|| c.texture(pack, t))?);
        }
        let beside = path.parent()?.join(t);
        // a glTF file says where its pictures are
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gltf")) && !t.contains("..") && !t.starts_with('/') && beside.is_file() { return c.pic(&beside); }
        c.pic(&c.texture(pack, t)?)
    }
}
fn shaped(path: &Path, f: Facts, s: &mut solid::Solid, pack: &str, c: &godot::Cache) -> Facts {
    worn::dress(s, path, pack, c);
    let s = &*s;
    let pics = pics(path, s, pack, c);
    let f = Facts { core: solid::core(s).map(|c| c.iter().map(|x| format!("{x:.6}")).collect::<Vec<_>>().join(":")).unwrap_or_default(), ..f };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| solid::shape(s, &pics))) {
        Ok(Some(o)) => {
            let mut v = solid::pieces(s, &path.file_stem().unwrap_or_default().to_string_lossy());
            let more = |v: &mut Vec<String>, n: &[String]| for m in n.iter().take(30) { let m = crate::util::words(m.rsplit(['.', '|']).next().unwrap_or(m)).join(" "); if !m.is_empty() && !v.contains(&m) { v.push(m); } };
            more(&mut v, &s.morphs);
            if s.takes.len() > 1 { more(&mut v, &s.takes); }
            Facts { tags: o.tags().join(" "), print: hex(&o.print), parts: v.join(";"), ..f }
        }
        _ => f,
    }
}
/// A material file: Godot's or Unity's.
pub fn material(path: &Path) -> Result<mat::Mat, String> {
    let b = bytes(path)?;
    if b.len() > 64 << 20 { return Err("too large to be a material".into()); }
    let t = binary::said(&b)?;
    let m = if t.starts_with("[gd_resource") { mat::from_godot(&t).map_err(|k| format!("not a material: {k}"))? } else { mat::from_unity(&t)? };
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    Ok(mat::Mat { name: if m.name.is_empty() { stem } else { m.name.clone() }, ..m })
}
/// The file a material means by a texture.
pub fn texture_of(material: &Path, pack: &str, t: &str, c: &godot::Cache) -> Option<std::path::PathBuf> {
    if let Some(g) = t.strip_prefix("guid:") { return c.guid(material, g); }
    let Some(rel) = t.strip_prefix("res://") else { return c.texture(pack, t) };
    if rel.split('/').any(|x| x == "..") { return None; }
    let p = godot::root(material, rel, c).join(rel);
    if p.is_file() { Some(p) } else { c.texture(pack, t) }
}
fn surface(path: &Path, pack: &str, c: &godot::Cache) -> Result<Facts, String> {
    let m = match material(path) {
        Err(e) if e.ends_with(": Environment") || e.ends_with("Sky") || e.ends_with("SkyMaterial") => return Ok(Facts { tags: "environment lighting sky".into(), ..Default::default() }),
        m => m?,
    };
    let mut t: Vec<String> = m.tags().into_iter().map(String::from).collect();
    let feel = feel::Feel::of(&m, &|t| art_of(path, pack, t, c));
    t.extend(feel.tags().into_iter().map(String::from));
    let pic = m.base_tex.as_deref().and_then(|t| art_of(path, pack, t, c)).map(|p| tinted(&p, m.base));
    let plain = pic.is_none() && m.base_tex.is_none() && m.shader.is_none();
    let name = m.base_tex.as_deref().map(|t| t.rsplit('/').next().unwrap_or(t).to_string()).unwrap_or_default();
    let p = pic.or_else(|| plain.then(|| crate::art::Pic::new(8, 8, m.base.map(|x| (x * 255.0).clamp(0.0, 255.0) as u8))));
    let mut print = [0u8; 32];
    if let Some(p) = &p {
        let l = look::look(p);
        print = l.print;
        for w in l.tags(&name) { if !matches!(w, "map" | "colour" | "cutout" | "see-through" | "plain" | "smooth") && !t.iter().any(|x| x == w) { t.push(w.into()); } }
    }
    let q = |x: f32| (x * 255.0).clamp(0.0, 255.0) as u8;
    print[0] = 4;
    let seen = match m.alpha { mat::Alpha::Solid => 0.0, mat::Alpha::Cut(_) => 0.4, _ => 1.0 };
    for (k, v) in [q(feel.metal.unwrap_or(m.metal)), q(feel.rough.unwrap_or(m.rough)), q(seen), q(m.emit.iter().copied().fold(0.0, f32::max))].into_iter().enumerate() { print[28 + k] = v; }
    let textures: Vec<String> = { let mut v: Vec<String> = m.textures().iter().filter(|t| !t.1.starts_with("guid:")).map(|t| t.1.rsplit('/').next().unwrap_or(t.1).replace([';', '|'], "_")).collect(); v.sort(); v.dedup(); v };
    print[26] = q(feel.bump / 30.0);
    Ok(Facts { tags: t.join(" "), print: if p.is_some() { hex(&print) } else { String::new() }, textures: textures.join(";"), ..Default::default() })
}
/// The first picture a scene or prefab's materials wear, or that it names itself: what an effect that cannot be laid out looks like.
pub fn worn_by(path: &Path, pack: &str, c: &godot::Cache) -> Option<std::sync::Arc<crate::art::Pic>> {
    let b = std::fs::metadata(path).ok().filter(|m| m.len() < 64 << 20).and_then(|_| std::fs::read(path).ok())?;
    let t = binary::said(&b).ok()?;
    let files: Vec<std::path::PathBuf> = if t.starts_with("[gd_") {
        t.lines().filter(|l| l.starts_with("[ext_resource")).filter_map(|l| l.split_once("path=\"res://")?.1.split('"').next()).filter(|r| !r.split('/').any(|x| x == ".."))
            .map(|r| godot::root(path, r, c).join(r)).collect()
    } else { unity::guids_in(&t).filter_map(|g| c.guid(path, &g)).collect() };
    for f in files.iter().take(200) {
        match f.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).as_deref() {
            Some("png" | "tga" | "jpg" | "jpeg") => if let Some(p) = c.pic(f) { return Some(p); },
            Some("mat" | "tres") => if let Some((m, p)) = material(f).ok().and_then(|m| { let p = art_of(f, pack, m.base_tex.as_deref()?, c)?; Some((m, p)) }) { return Some(std::sync::Arc::new(tinted(&p, m.base))); },
            _ => {}
        }
    }
    None
}
fn art_of(path: &Path, pack: &str, t: &str, c: &godot::Cache) -> Option<std::sync::Arc<crate::art::Pic>> { c.pic(&texture_of(path, pack, t, c)?) }
/// A picture as a colour laid over it makes it.
pub fn tinted(p: &crate::art::Pic, by: [f32; 4]) -> crate::art::Pic {
    let mut p = p.clone();
    if by != [1.0; 4] { for c in p.px.iter_mut() { for k in 0..4 { c[k] = (c[k] as f32 * by[k]).clamp(0.0, 255.0) as u8; } } }
    p
}

/// `pack`: the pack its textures are looked for in.
/// `anim`: it is kept as an animation, so what moves in it matters more than what it is drawn as.
pub fn read(path: &Path, ext: &str, pack: &str, what: &str, cache: &godot::Cache) -> Facts {
    let go = || match ext {
        "fbx" => {
            let b = bytes(path)?;
            let o = fbx::all(&b).map(|(f, mut s, unit)| { let f = imported(path, unit, f, &mut s); shaped(path, f, &mut s, pack, cache) }).map_err(|e| e.to_string());
            // a file that draws nothing and has takes is an animation wherever it sits
            if what != "anim" && !o.as_ref().is_ok_and(|f| f.tris == 0 && f.ms > 0) { return o; }
            let f = o.unwrap_or_default();
            match fbx::motion(&b) {
                Some((m, _)) => Ok(Facts { tags: m.tags().join(" "), print: hex(&m.print), ms: f.ms.max((m.secs * 1000.0) as u32), ..f }),
                None if f.ms > 0 || f.tris > 0 => Ok(f),
                None => Err("nothing moves in it".into()),
            }
        }
        "glb" | "gltf" => gltf::read(path).map(|f| match gltf::solid(path) { Ok(mut s) => shaped(path, f, &mut s, pack, cache), _ => f }),
        "obj" => media::obj(path).map(|f| match solid(path, cache) { Ok(mut s) => shaped(path, f, &mut s, pack, cache), _ => f }),
        "tres" | "mat" => surface(path, pack, cache),
        "tscn" if what == "scene" => {
            if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > 64 << 20 { return Err("too big a scene".into()); }
            Ok(Facts { parts: godot::beside(&godot::placed(&String::from_utf8_lossy(&bytes(path)?))).unwrap_or_default(), ..Default::default() })
        }
        "unity" | "prefab" if what == "scene" => {
            if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > 64 << 20 { return Err("too big a scene".into()); }
            // a demo folder holds screen pieces beside its scenes
            if let Some(f) = (ext == "prefab").then(|| flat::screen(path, cache)).flatten() { return Ok(f); }
            Ok(Facts { parts: godot::beside(&unity::placed(path, cache)?).unwrap_or_default(), ..Default::default() })
        }
        // what draws nothing in three dimensions may be drawn flat
        // what holds particle systems and nothing else to see is an effect, whether or not it can be drawn flat
        "prefab" => unity::whole(path, cache).map(|(f, mut s)| shaped(path, f, &mut s, pack, cache)).or_else(|e| flat::facts(path, cache).or_else(|_| {
            if e.starts_with("nothing in it can be seen: particle systems") { Ok(Facts { tags: "effect".into(), ..Default::default() }) } else { flat::screen(path, cache).ok_or(e) }
        })),
        "anim" => unity::clip(path),
        "tscn" => godot::read(path, cache).map(|f| match solid(path, cache) { Ok(mut s) => shaped(path, f, &mut s, pack, cache), _ => f }),
        _ => media::read(path, ext).map(|f| sprite(path, ext, described(path, ext, f))),
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(go)) {
        Ok(Ok(f)) => Facts { ver: ver(ext), ..f },
        Ok(Err(e)) => Facts { ver: ver(ext), ..Facts::err(&e) },
        Err(_) => Facts { ver: ver(ext), ..Facts::err("reader failed") },
    }
}
/// A picture its import settings bring in as a sprite is tagged `sprite`, and the sprites it is cut into are its parts.
fn sprite(path: &Path, ext: &str, f: Facts) -> Facts {
    if !crate::exts::is(ext, "picture") { return f; }
    let mut meta = path.as_os_str().to_owned();
    meta.push(".meta");
    let Some(t) = std::fs::metadata(&meta).ok().filter(|m| m.len() < 16 << 20).and_then(|_| std::fs::read(&meta).ok()) else { return f };
    let (on, names) = unity::sprites(&String::from_utf8_lossy(&t));
    if !on { return f; }
    let tags = if f.tags.is_empty() { "sprite".to_string() } else { format!("{} sprite", f.tags) };
    Facts { tags, parts: if names.len() > 1 { names.join(";") } else { f.parts }, ..f }
}
/// What its samples or pixels say. A file whose header is fine and whose body is not keeps what the header said.
fn described(path: &Path, ext: &str, f: Facts) -> Facts {
    use std::io::Read;
    static BIG: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let go = || -> Option<(Vec<String>, [u8; 32], String)> {
        match ext {
            "wav" => {
                let mut b = Vec::new();
                std::fs::File::open(path).ok()?.take(48 << 20).read_to_end(&mut b).ok()?;
                let (t, p, core) = sound::read(&b)?;
                Some((t, p, format!("{core}:{}", f.ms)))
            }
            "png" | "tga" => {
                // only one very large picture at a time: each takes hundreds of megabytes
                let area = f.px[0] as u64 * f.px[1] as u64;
                let _one = (area > 4096 * 2048).then(|| BIG.lock().unwrap_or_else(|e| e.into_inner()));
                let p = crate::art::load(path).ok()?;
                let name = path.file_stem()?.to_string_lossy();
                let l = look::look(&p);
                let mut t: Vec<String> = l.tags(&name).into_iter().map(String::from).collect();
                if let Some(r) = look::role(&name).or(l.normal.then_some("normal")) { for w in feel::Feel::map(r, &name, &p).tags() { if !t.iter().any(|x| x == w) { t.push(w.into()); } } }
                Some((t, l.print, p.sum()))
            }
            _ => None,
        }
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(go)) {
        Ok(Some((t, p, core))) => Facts { tags: t.join(" "), print: hex(&p), core, ..f },
        _ => f,
    }
}

pub type M = [[f64; 4]; 3];
/// Below zero for a place that mirrors.
pub fn det(m: &M) -> f64 { m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]) }
pub const ID: M = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
pub fn mul(a: &M, b: &M) -> M {
    let mut o = [[0.0; 4]; 3];
    for i in 0..3 {
        for j in 0..4 {
            o[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j] + if j == 3 { a[i][3] } else { 0.0 };
        }
    }
    o
}
#[derive(Clone, Copy, Debug)]
pub struct Bounds { pub lo: [f64; 3], pub hi: [f64; 3] }
impl Bounds {
    pub fn empty() -> Bounds { Bounds { lo: [f64::INFINITY; 3], hi: [f64::NEG_INFINITY; 3] } }
    pub fn is_empty(&self) -> bool { self.hi[0] < self.lo[0] }
    pub fn add(&mut self, m: &M, p: [f64; 3]) {
        for i in 0..3 {
            let q = m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2] + m[i][3];
            if q < self.lo[i] { self.lo[i] = q; }
            if q > self.hi[i] { self.hi[i] = q; }
        }
    }
    pub fn add_box(&mut self, m: &M, b: &Bounds) {
        if b.is_empty() { return; }
        for c in 0..8 {
            let s = |i: usize| if c >> i & 1 == 0 { b.lo[i] } else { b.hi[i] };
            self.add(m, [s(0), s(1), s(2)]);
        }
    }
    pub fn size(&self, unit: f64) -> [f32; 3] {
        if self.is_empty() { return [0.0; 3]; }
        [0, 1, 2].map(|i| ((self.hi[i] - self.lo[i]) * unit) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A model file is measured as Unity brings it in when the settings beside it say how: a hundred times larger, or in its own units as metres.
    #[test]
    fn a_model_file_is_as_large_as_its_import_settings_make_it() {
        let d = crate::fixture::tmp("imported");
        std::fs::create_dir_all(&d).unwrap();
        let c = godot::Cache::default();
        // 3 x 4 x 5 file units, a centimetre each
        let one = |name: &str, meta: Option<&str>| {
            let f = d.join(name);
            std::fs::write(&f, crate::fixture::cube(1.5, 4.0, 5.0, 1.0, true, false)).unwrap();
            if let Some(m) = meta { std::fs::write(d.join(format!("{name}.meta")), format!("fileFormatVersion: 2\nguid: {}\nModelImporter:\n  meshes:\n{m}", "a".repeat(32))).unwrap(); }
            let r = read(&f, "fbx", "p", "model", &c);
            let s = solid(&f, &c).unwrap();
            let top = s.tris.iter().flat_map(|t| t.p).map(|p| p[1]).fold(0.0f32, f32::max);
            (r.size.map(|x| (x * 100.0).round() / 100.0), (top * 100.0).round() / 100.0)
        };
        assert_eq!(one("plain.fbx", None), ([0.05, 0.04, 0.03], 0.04));
        assert_eq!(one("same.fbx", Some("    globalScale: 1\n    useFileScale: 1\n")), ([0.05, 0.04, 0.03], 0.04));
        assert_eq!(one("large.fbx", Some("    globalScale: 100\n    useFileScale: 1\n")), ([5.0, 4.0, 3.0], 4.0));
        assert_eq!(one("units.fbx", Some("    globalScale: 1\n    useFileScale: 0\n")), ([5.0, 4.0, 3.0], 4.0));
        assert_eq!(one("bad.fbx", Some("    globalScale: 0\n")), ([0.05, 0.04, 0.03], 0.04));
    }
    /// A model file that draws nothing and holds a take is measured as an animation, whatever folder it is in.
    #[test]
    fn a_take_with_nothing_drawn_is_measured_as_a_motion() {
        let d = crate::fixture::tmp("take");
        std::fs::create_dir_all(&d).unwrap();
        let c = godot::Cache::default();
        let (bare, drawn) = (d.join("Idle.fbx"), d.join("Wave.fbx"));
        std::fs::write(&bare, crate::fixture::take(false)).unwrap();
        std::fs::write(&drawn, crate::fixture::take(true)).unwrap();
        let f = read(&bare, "fbx", "p", "model", &c);
        assert_eq!((f.tris, f.ms, f.err.as_str()), (0, 2000, ""));
        assert!(!f.print.is_empty(), "its motion is measured: {f:?}");
        let g = read(&drawn, "fbx", "p", "model", &c);
        assert!(g.tris > 0, "a drawn model keeps its model's facts: {g:?}");
        // an older reader's facts stand unless the new one says more of that file
        assert!(stale("fbx", &Facts { ms: 2000, ver: 6, ..Default::default() }, false));
        assert!(!stale("fbx", &Facts { ms: 2000, tris: 4, ver: 6, ..Default::default() }, false));
        assert!(stale("png", &Facts { ver: 4, ..Default::default() }, true) && !stale("png", &Facts { ver: 4, ..Default::default() }, false));
        // a prefab may hold a mesh of a text FBX, found or not, so all are measured again
        assert!(stale("prefab", &Facts { ver: 5, ..Default::default() }, false));
        let text = Facts { ver: 7, err: "text FBX, not measured".into(), ..Default::default() };
        assert!(stale("fbx", &text, false) && stale("fbx", &Facts { ver: 6, ..text.clone() }, false) && !stale("fbx", &Facts { ver: 7, tris: 4, ..Default::default() }, false));
        assert!(!stale("fbx", &Facts { ver: 8, ..text }, false), "one the new reader cannot read either is left");
        let said = |ver: u32, err: &str| Facts { ver, err: err.into(), ..Default::default() };
        assert!([6, 7, 8].iter().all(|v| stale("fbx", &said(*v, "no mesh in file"), false) && stale("fbx", &said(*v, "text FBX 6, not measured"), false)));
        assert!(!stale("fbx", &said(9, "no mesh in file"), false) && !stale("fbx", &Facts { ver: 8, tris: 4, ..Default::default() }, false));
        for e in ["nothing in it can be seen: meshes not found in their model", "nothing in it can be seen: mesh colliders whose mesh was not found"] {
            assert!([6, 7, 8].iter().all(|v| stale("prefab", &said(*v, e), false)) && !stale("prefab", &said(9, e), false));
        }
        assert!(!stale("prefab", &Facts { ver: 8, tris: 4, ..Default::default() }, false));
        let shapes = Facts { ver: 8, colliders: "1 convex".into(), ..Default::default() };
        assert!(stale("prefab", &shapes, false) && !stale("prefab", &Facts { tris: 4, ..shapes.clone() }, false) && !stale("prefab", &Facts { ver: 8, ..Default::default() }, false));
        assert!(stale("glb", &Facts { ver: 4, ..Default::default() }, false) && !stale("anim", &Facts { ver: 1, ..Default::default() }, false));
    }
    /// What was left unread because it was saved as binary is read again; what was read is left.
    #[test]
    fn what_was_saved_as_binary_is_read_again() {
        let said = |ver: u32, err: &str| Facts { ver, err: err.into(), tris: if err.is_empty() { 4 } else { 0 }, ..Default::default() };
        for (ext, ver, err) in [("prefab", 6, "saved as binary"), ("prefab", 6, "nothing in it can be seen: held prefabs: saved as binary"), ("unity", 2, "saved as binary"), ("anim", 1, "saved as binary (set Asset Serialization to Force Text in Unity)")] {
            assert!(stale(ext, &said(ver, err), false), "{ext}");
            assert!(!stale(ext, &said(ver, ""), false), "{ext} that was read");
            assert!(!stale(ext, &said(super::ver(ext), err), false), "{ext} the new reader cannot read either");
            assert!(stale(ext, &said(ver - 1, ""), false), "{ext} older still");
        }
    }
    /// A prefab that may be a screen piece is read again: one with nothing drawn of it, and one only read as a scene.
    #[test]
    fn what_may_be_a_screen_piece_is_read_again() {
        let said = |ver: u32, err: &str, tris: u32, tags: &str| Facts { ver, err: err.into(), tris, tags: tags.into(), ..Default::default() };
        for ver in [6, 7] {
            for f in [said(ver, "user interface", 0, ""), said(ver, "nothing in it can be seen: user interface", 0, ""), said(ver, "", 0, "")] { assert!(stale("prefab", &f, false), "{f:?}"); }
            for f in [said(ver, "", 4, ""), said(ver, "", 0, "interface red"), said(ver, "nothing in it can be seen", 0, ""), said(super::ver("prefab"), "user interface", 0, "")] { assert!(!stale("prefab", &f, false), "{f:?}"); }
        }
        // an older reader took the colour and pictures of some materials for none, and what it said does not tell which
        assert!([3, 4].iter().all(|v| stale("mat", &said(*v, "", 0, ""), false) && stale("mat", &said(*v, "not a Unity material", 0, ""), false)) && !stale("mat", &said(super::ver("mat"), "", 0, ""), false));
        // a scene file is not a prefab
        assert!(!stale("unity", &said(super::ver("unity"), "", 0, ""), false));
    }
    /// A Unity clip says how long it is, whether it loops and whether it moves a person; a damaged binary one says it cannot be read.
    #[test]
    fn a_unity_clip_says_its_length_and_loop() {
        let d = crate::fixture::tmp("clip");
        std::fs::create_dir_all(&d).unwrap();
        let clip = |name: &str, body: &str| { let p = d.join(name); std::fs::write(&p, body).unwrap(); read(&p, "anim", "p", "anim", &godot::Cache::default()) };
        let run = clip("Run Cycle.anim", "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!74 &7400000\nAnimationClip:\n  m_Name: Run Cycle\n  m_FloatCurves:\n  - curve:\n      m_Curve: []\n    attribute: RootT.x\n    path: \n  m_AnimationClipSettings:\n    serializedVersion: 2\n    m_StartTime: 0.25\n    m_StopTime: 1.05\n    m_LoopTime: 1\n");
        assert_eq!((run.ms, run.tags.as_str(), run.err.as_str()), (800, "looping humanoid", ""));
        let door = clip("door-open.anim", "%YAML 1.1\n--- !u!74 &7400000\nAnimationClip:\n  m_EditorCurves:\n  - attribute: m_LocalRotation.y\n  m_AnimationClipSettings:\n    m_StopTime: 2\n    m_LoopTime: 0\n");
        assert_eq!((door.ms, door.tags.as_str()), (2000, ""));
        // one saved as binary says the same
        use crate::fixture::Y;
        let saved = crate::fixture::saved(15, &[(74, 7400000, Y::s("AnimationClip", vec![("m_AnimationClipSettings", Y::s("AnimationClipSettings", vec![("m_StopTime", Y::F(1.5)), ("m_LoopTime", Y::B(true))]))]))], &[]);
        std::fs::write(d.join("Saved.anim"), saved).unwrap();
        let f = read(&d.join("Saved.anim"), "anim", "p", "anim", &godot::Cache::default());
        assert_eq!((f.ms, f.tags.as_str(), f.err.as_str()), (1500, "looping", ""));
        let bin = clip("Binary Clip.anim", "\0\0\0\x14\0\0\0\x11UnityFS");
        assert!(bin.err.contains("binary") && bin.ms == 0, "{bin:?}");
        for bad in ["%YAML 1.1\n--- !u!74 &1\nAnimationClip:\n    m_StopTime: 1e999\n", "%YAML 1.1\n--- !u!74 &1\nAnimationClip:\n    m_StartTime: 5\n    m_StopTime: x\n", "%YAML", "--- !u!"] { let f = clip("bad.anim", bad); assert_eq!(f.ms, 0, "{bad}"); }
    }
    /// A picture brought into Unity as a sprite says so, and a sliced sheet names its sprites.
    #[test]
    fn a_sliced_sheet_names_its_sprites() {
        let sheet = "fileFormatVersion: 2\nTextureImporter:\n  spriteMode: 2\n  spriteSheet:\n    serializedVersion: 2\n    sprites:\n    - serializedVersion: 2\n      name: button_ok\n      rect:\n        x: 0\n      bones:\n      - name: not a sprite\n        position: {x: 0}\n    - name: 'button_cancel'\n      rect:\n        x: 64\n    outline: []\n  name: not one either\n  textureType: 8\n";
        assert_eq!(unity::sprites(sheet), (true, vec!["button_ok".to_string(), "button_cancel".into()]));
        assert_eq!(unity::sprites("TextureImporter:\n  spriteMode: 0\n  textureType: 0\n  spriteSheet:\n    sprites: []\n"), (false, vec![]));
        assert_eq!(unity::sprites("TextureImporter:\n  textureType: 8\n"), (true, vec![]));
        assert_eq!(unity::sprites("sprites:\n- name: a\n- name: b\nspriteMode: 1\n"), (true, vec!["a".to_string(), "b".into()]));
        for bad in ["", "sprites:", "    sprites:\n  -\n -   name:\n", "\u{0}\u{ffff}"] { unity::sprites(bad); }
    }
    /// A shader that colours skin from a mask: the picture leaves the skin white, the material says its colour.
    #[test]
    fn skin_a_mask_colours_is_drawn_in_its_colour() {
        let d = crate::fixture::tmp("masked");
        let put = |rel: &str, b: &[u8], g: char| { let p = d.join("Assets").join(rel); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(&p, b).unwrap(); std::fs::write(format!("{}.meta", p.display()), format!("fileFormatVersion: 2\nguid: {}\n", g.to_string().repeat(32))).unwrap(); p };
        std::fs::create_dir_all(d.join("Assets")).unwrap();
        std::fs::write(d.join("Assets.meta"), "guid: ffffffffffffffffffffffffffffffff\n").unwrap();
        // white on the left, red on the right; the masks cover the left
        put("T/Atlas.png", &crate::fixture::png(8, 8, |x, _| if x < 4 { [255; 4] } else { [255, 0, 0, 255] }), 'a');
        let left = crate::fixture::png(8, 8, |x, _| if x < 4 { [255, 255, 255, 255] } else { [0, 0, 0, 255] });
        put("T/Skin.png", &left, 'b');
        put("T/Glow.png", &left, 'c');
        let tex = |k: &str, g: char| format!("    - {k}:\n        m_Texture: {{fileID: 2800000, guid: {}, type: 3}}\n        m_Scale: {{x: 1, y: 1}}\n        m_Offset: {{x: 0, y: 0}}\n", g.to_string().repeat(32));
        let mat = format!("%YAML 1.1\n--- !u!21 &2100000\nMaterial:\n  m_Name: Skin\n  m_Shader: {{fileID: -6, guid: {}, type: 3}}\n  m_SavedProperties:\n    m_TexEnvs:\n{}{}{}{}    m_Floats:\n    - _Metallic: 0\n    m_Colors:\n    - _BaseColor: {{r: 1, g: 1, b: 1, a: 1}}\n    - _Skin_Color: {{r: 1, g: 0.5, b: 0.25, a: 0}}\n    - _Emissive_Color: {{r: 0, g: 0, b: 1, a: 0}}\n",
            "9".repeat(32), tex("_Albedo_Map", 'a'), tex("_Skin_Mask", 'b'), tex("_Hair_Mask", 'b'), tex("_Emissive_Mask", 'c'));
        let f = put("M/Skin.mat", mat.as_bytes(), 'd');
        let m = material(&f).unwrap();
        assert_eq!(m.masks.iter().map(|x| (x.0.as_str(), x.1)).collect::<Vec<_>>(), [(format!("guid:{}", "b".repeat(32)).as_str(), [1.0, 0.5, 0.25, 1.0])], "a mask with no colour of its own, or one that glows, paints nothing");
        let s = solid::Solid { mats: vec![m], ..Default::default() };
        let c = godot::Cache::default();
        let p = pics(&f, &s, "pack", &c)[0].clone().unwrap();
        let at = |x: usize| p.px[p.h / 2 * p.w + x * p.w / 8];
        assert_eq!((at(1), at(6)), ([255, 127, 63, 255], [255, 0, 0, 255]));
        // an amount of none paints nothing
        let none = format!("{mat}    m_Floats:\n    - _SkinAmount: 0\n").replace("_Skin_Color", "_SkinColor").replace("_Skin_Mask", "_SkinMaskTexture").replace("    m_Floats:\n    - _Metallic: 0\n", "");
        assert!(mat::from_unity(&none).unwrap().masks.is_empty());
        assert_eq!(mat::from_unity(&none.replace("_SkinAmount: 0", "_SkinAmount: 0.5")).unwrap().masks.len(), 1);
    }
}
