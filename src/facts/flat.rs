//! Unity prefabs that draw nothing in three dimensions, drawn flat as one picture: a user interface laid out by its
//! rectangles, back to front, and a particle effect as a few soft billboards of its texture. Sprites and textures are
//! found by guid through the project's `.meta` files, and read through the cache every other picture is read through.
//! Text, masks beyond the simplest, motion and the rest of a particle's life are not drawn.
use super::binary;
use super::godot::Cache;
use super::unity::{self, Doc, Project, Ref, Trs};
use super::{look, mul, Facts, M};
use crate::art::{Pic, Px};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Where a user interface's piece lies in what holds it.
#[derive(Clone)]
struct Rect { amin: [f64; 2], amax: [f64; 2], pos: [f64; 2], size: [f64; 2], pivot: [f64; 2], scale: [f64; 2] }
impl Rect {
    fn of(d: &Doc) -> Rect {
        let s = d.xyz("m_LocalScale", [1.0; 3]);
        Rect { amin: d.xyz("m_AnchorMin", [0.5; 2]), amax: d.xyz("m_AnchorMax", [0.5; 2]), pos: d.xyz("m_AnchoredPosition", [0.0; 2]), size: d.xyz("m_SizeDelta", [100.0; 2]), pivot: d.xyz("m_Pivot", [0.5; 2]), scale: [s[0], s[1]] }
    }
    /// Its corners, low then high, y up, inside the parent's.
    fn place(&self, up: [f64; 4]) -> [f64; 4] {
        let (w, h) = (up[2] - up[0], up[3] - up[1]);
        let a0 = [up[0] + self.amin[0] * w, up[1] + self.amin[1] * h];
        let a1 = [up[0] + self.amax[0] * w, up[1] + self.amax[1] * h];
        let size = [a1[0] - a0[0] + self.size[0], a1[1] - a0[1] + self.size[1]];
        let at = [a0[0] + (a1[0] - a0[0]) * self.pivot[0] + self.pos[0], a0[1] + (a1[1] - a0[1]) * self.pivot[1] + self.pos[1]];
        let lo = |k: usize| at[k] - size[k] * self.pivot[k] * self.scale[k];
        [lo(0), lo(1), lo(0) + size[0] * self.scale[0], lo(1) + size[1] * self.scale[1]]
    }
    fn set(&mut self, k: &str, v: f64) -> bool {
        let Some((a, c)) = k.rsplit_once('.') else { return false };
        let i = match c { "x" => 0, "y" => 1, _ => return false };
        let t = match a { "m_AnchorMin" => &mut self.amin, "m_AnchorMax" => &mut self.amax, "m_AnchoredPosition" => &mut self.pos, "m_SizeDelta" => &mut self.size, "m_Pivot" => &mut self.pivot, "m_LocalScale" => &mut self.scale, _ => return false };
        if v.is_finite() { t[i] = v; }
        true
    }
}
/// A picture of a user interface: a sprite or a texture, tinted.
#[derive(Clone)]
struct Img { sprite: Ref, tex: Ref, color: [f32; 4], kind: i32, center: bool, aspect: bool, fill: f32, method: i32, ppu: f32, on: bool }
impl Img {
    fn of(d: &Doc) -> Img {
        let c = d.xyz("m_Color", [1.0; 4]);
        Img { sprite: d.rf("m_Sprite"), tex: d.rf("m_Texture"), color: c.map(|x| x as f32), kind: d.num("m_Type", 0.0) as i32, center: d.num("m_FillCenter", 1.0) != 0.0, aspect: d.num("m_PreserveAspect", 0.0) != 0.0,
            fill: d.num("m_FillAmount", 1.0).clamp(0.0, 1.0) as f32, method: d.num("m_FillMethod", 4.0) as i32, ppu: d.num("m_PixelsPerUnitMultiplier", 1.0) as f32, on: d.num("m_Enabled", 1.0) != 0.0 }
    }
    fn set(&mut self, x: &unity::Change) {
        let v = || x.value.parse::<f64>().ok().filter(|v| v.is_finite());
        match x.key.as_str() {
            "m_Sprite" => self.sprite = x.rf.clone(),
            "m_Texture" => self.tex = x.rf.clone(),
            "m_Enabled" => self.on = x.value != "0",
            "m_Type" => if let Some(v) = v() { self.kind = v as i32 },
            "m_FillAmount" => if let Some(v) = v() { self.fill = v.clamp(0.0, 1.0) as f32 },
            k => if let (Some(c), Some(v)) = (k.strip_prefix("m_Color."), v()) { if let Some(i) = ["r", "g", "b", "a"].iter().position(|n| *n == c) { self.color[i] = v as f32; } },
        }
    }
}
/// What a particle system starts its particles as, and from where.
#[derive(Clone)]
struct Fx { color: [f32; 4], size: f32, life: f32, speed: f32, rate: f32, shape: i32, radius: f32, boxed: [f32; 3], tiles: [u32; 2] }
/// What draws a particle system: its materials.
#[derive(Clone)]
struct Rend { mats: Vec<String>, on: bool, mesh: bool }
#[derive(Clone, Copy)]
enum Slot { T, Go, Img(usize), Fx(usize), Rend(usize) }
#[derive(Clone)]
struct El { rect: Option<Rect>, trs: Trs, on: bool, hide: bool, imgs: Vec<Img>, fx: Vec<Fx>, rend: Vec<Rend>, kids: Vec<usize>, up: Option<usize> }
/// A prefab as a tree of what can be drawn flat, with every number Unity gave its parts.
#[derive(Clone, Default)]
pub struct Tree { els: Vec<El>, ids: HashMap<i64, (usize, Slot)>, roots: Vec<usize> }
const MOST_ELS: usize = 20_000;

/// A value deep in a document: `InitialModule`, `startSize`, `scalar`. Each key is looked for only one step in.
fn at<'d>(d: &'d Doc, path: &[&str]) -> Option<&'d str> {
    let ind = |l: &str| l.len() - l.trim_start().len();
    let (mut lo, mut hi, mut want, mut val) = (0, d.text.len(), 2, None);
    for k in path {
        let i = (lo..hi).find(|&i| { let l = &d.text[i]; ind(l) == want && l.trim_start().strip_prefix(k).is_some_and(|r| r.starts_with(':')) })?;
        let h = ind(&d.text[i]);
        val = d.text[i].trim_start().get(k.len() + 1..).map(str::trim);
        lo = i + 1;
        hi = (lo..hi).find(|&j| !d.text[j].trim().is_empty() && ind(&d.text[j]) <= h).unwrap_or(hi);
        want = if lo < hi { ind(&d.text[lo]) } else { h + 2 };
    }
    val
}
fn num(d: &Doc, path: &[&str]) -> Option<f32> { at(d, path)?.parse::<f32>().ok().filter(|x| x.is_finite()) }
fn with<'a>(p: &[&'a str], k: &[&'a str]) -> Vec<&'a str> { p.iter().chain(k).copied().collect() }
/// A colour Unity may give as one, two to choose between, or a gradient: what it is on average, at its most seen.
fn colour(d: &Doc, p: &[&str]) -> Option<[f32; 4]> {
    let one = |k: &str| at(d, &with(p, &[k])).map(|v| unity::flow(v, [1.0f64; 4]).map(|x| x as f32));
    let grad = |k: &str| -> Option<[f32; 4]> {
        let n = num(d, &with(p, &[k, "m_NumColorKeys"])).unwrap_or(2.0).clamp(1.0, 8.0) as usize;
        let na = num(d, &with(p, &[k, "m_NumAlphaKeys"])).unwrap_or(2.0).clamp(1.0, 8.0) as usize;
        let keys: Vec<[f32; 4]> = (0..8).map(|i| at(d, &with(p, &[k, &format!("key{i}")])).map_or([1.0; 4], |v| unity::flow(v, [1.0f64; 4]).map(|x| x as f32))).collect();
        let mut o = [0f32; 4];
        for c in &keys[..n] { for i in 0..3 { o[i] += c[i] / n as f32; } }
        o[3] = keys[..na].iter().map(|c| c[3]).fold(0.0, f32::max);
        at(d, &with(p, &[k])).map(|_| o)
    };
    let mid = |a: Option<[f32; 4]>, b: Option<[f32; 4]>| Some(match (a, b) { (Some(a), Some(b)) => [0, 1, 2, 3].map(|i| (a[i] + b[i]) / 2.0), (a, b) => a.or(b)? });
    match num(d, &with(p, &["minMaxState"])).unwrap_or(0.0) as i32 {
        1 | 4 => grad("maxGradient").or_else(|| one("maxColor")),
        2 => mid(one("minColor"), one("maxColor")),
        3 => mid(grad("minGradient"), grad("maxGradient")),
        _ => one("maxColor"),
    }
}
/// A number Unity may give as one, two to choose between, or a curve scaled by it.
fn scalar(d: &Doc, p: &[&str], or: f32) -> f32 {
    let s = num(d, &with(p, &["scalar"])).or_else(|| num(d, p)).unwrap_or(or);
    match num(d, &with(p, &["minMaxState"])).unwrap_or(0.0) as i32 { 3 => (s + num(d, &with(p, &["minScalar"])).unwrap_or(s)) / 2.0, _ => s }
}
impl Fx {
    fn of(d: &Doc) -> Fx {
        let on = |m: &str| at(d, &[m, "enabled"]) == Some("1");
        let start = colour(d, &["InitialModule", "startColor"]).unwrap_or([1.0; 4]);
        let over = if on("ColorModule") { colour(d, &["ColorModule", "gradient"]).unwrap_or([1.0; 4]) } else { [1.0; 4] };
        let shaped = on("ShapeModule");
        let radius = num(d, &["ShapeModule", "radius", "value"]).or_else(|| num(d, &["ShapeModule", "radius"])).unwrap_or(1.0);
        let boxed = at(d, &["ShapeModule", "m_Scale"]).map(|v| unity::flow(v, [1.0f64; 3]).map(|x| x as f32)).unwrap_or([num(d, &["ShapeModule", "boxX"]).unwrap_or(1.0), num(d, &["ShapeModule", "boxY"]).unwrap_or(1.0), num(d, &["ShapeModule", "boxZ"]).unwrap_or(1.0)]);
        let tiles = if on("UVModule") { [0, 1].map(|i| num(d, &["UVModule", ["tilesX", "tilesY"][i]]).unwrap_or(1.0).clamp(1.0, 64.0) as u32) } else { [1, 1] };
        let rate = scalar(d, &["EmissionModule", "rateOverTime"], f32::NAN);
        let rate = if rate.is_finite() { rate } else { scalar(d, &["EmissionModule", "rate"], 10.0) };
        let bursts = num(d, &["EmissionModule", "m_BurstCount"]).unwrap_or(0.0);
        // grown over its life by a curve: about two thirds of the curve's scale, on average
        let grow = if on("SizeModule") { match num(d, &["SizeModule", "curve", "minMaxState"]).unwrap_or(1.0) as i32 { 0 => scalar(d, &["SizeModule", "curve"], 1.0), _ => scalar(d, &["SizeModule", "curve"], 1.0) * 0.65 }.abs().clamp(0.05, 50.0) } else { 1.0 };
        Fx { color: [0, 1, 2, 3].map(|i| start[i] * over[i]), size: scalar(d, &["InitialModule", "startSize"], 1.0).abs() * grow, life: scalar(d, &["InitialModule", "startLifetime"], 5.0).abs(), speed: scalar(d, &["InitialModule", "startSpeed"], 5.0),
            rate: if bursts > 0.0 { rate.max(10.0) } else { rate.max(0.0) }, shape: if shaped { num(d, &["ShapeModule", "type"]).unwrap_or(4.0) as i32 } else { -1 }, radius: if shaped { radius.abs() } else { 0.0 }, boxed, tiles }
    }
}

/// Unity's number for a part of a prefab held in another.
fn mix(a: i64, b: i64) -> i64 { (a ^ b) & i64::MAX }
fn tree(p: &Project, f: &Path, doing: &mut Vec<PathBuf>) -> Option<Arc<Tree>> {
    if let Some(t) = p.flats.lock().unwrap_or_else(|e| e.into_inner()).get(f) { return t.clone(); }
    if doing.len() > 30 || doing.iter().any(|d| d == f) { return None; }
    doing.push(f.into());
    let t = std::fs::metadata(f).ok().filter(|m| m.len() < 64 << 20).and_then(|_| std::fs::read(f).ok()).and_then(|b| binary::said(&b).ok().map(|t| t.into_owned())).filter(|t| t.contains("--- !u!")).map(|t| Arc::new(build(p, &unity::docs(&t), doing)));
    doing.pop();
    let mut m = p.flats.lock().unwrap_or_else(|e| e.into_inner());
    if m.len() > 2000 { m.clear(); }
    m.insert(f.into(), t.clone());
    t
}
fn build(p: &Project, docs: &[Doc], doing: &mut Vec<PathBuf>) -> Tree {
    let mut t = Tree::default();
    let by: HashMap<i64, &Doc> = docs.iter().map(|d| (d.id, d)).collect();
    let mut own: Vec<(usize, &Doc)> = Vec::new();
    for d in docs.iter().filter(|d| matches!(d.class, 4 | 224) && !d.stripped) {
        if t.els.len() >= MOST_ELS { break; }
        let go = d.rf("m_GameObject").id;
        let on = by.get(&go).is_none_or(|g| g.num("m_IsActive", 1.0) != 0.0);
        t.els.push(El { rect: (d.class == 224).then(|| Rect::of(d)), trs: Trs::of(d), on, hide: false, imgs: vec![], fx: vec![], rend: vec![], kids: vec![], up: None });
        let i = t.els.len() - 1;
        t.ids.insert(d.id, (i, Slot::T));
        if go != 0 { t.ids.insert(go, (i, Slot::Go)); }
        own.push((i, d));
    }
    // what is held, with what is changed in it
    let mut held: Vec<(Vec<usize>, i64)> = Vec::new();
    for d in docs.iter().filter(|d| d.class == 1001 && d.num("m_IsPrefabParent", 0.0) != 1.0) {
        let g = d.older("m_SourcePrefab", "m_ParentPrefab").guid;
        let Some(s) = p.file(&g).filter(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("prefab"))).and_then(|f| tree(p, &f.clone(), doing)) else { continue };
        let off = t.els.len();
        if off + s.els.len() > MOST_ELS { break; }
        t.els.extend(s.els.iter().map(|e| El { kids: e.kids.iter().map(|k| k + off).collect(), up: e.up.map(|u| u + off), ..e.clone() }));
        for (id, (i, sl)) in &s.ids { t.ids.insert(mix(d.id, *id), (i + off, *sl)); }
        for x in unity::changes(d) {
            let Some((i, sl)) = s.ids.get(&x.of).copied() else { continue };
            let (e, v) = (&mut t.els[i + off], x.value.parse::<f64>().ok());
            match sl {
                Slot::T => if let Some(v) = v { let _ = e.trs.set(&x.key, v); if let Some(r) = e.rect.as_mut() { let _ = r.set(&x.key, v); } },
                Slot::Go => if x.key == "m_IsActive" { e.on = x.value != "0"; },
                Slot::Img(k) => if let Some(m) = e.imgs.get_mut(k) { m.set(&x) },
                Slot::Rend(k) => if let Some(r) = e.rend.get_mut(k) {
                    if x.key == "m_Enabled" { r.on = x.value != "0"; }
                    if let Some(i) = x.key.strip_prefix("m_Materials.Array.data[").and_then(|k| k.strip_suffix(']')?.parse::<usize>().ok()).filter(|i| *i < 16) { if r.mats.len() <= i { r.mats.resize(i + 1, String::new()); } r.mats[i] = x.rf.guid.clone(); }
                },
                Slot::Fx(k) => if let (Some(f), Some(v)) = (e.fx.get_mut(k), v.map(|v| v as f32).filter(|v| v.is_finite())) {
                    match x.key.as_str() {
                        "InitialModule.startSize.scalar" => f.size = v.abs(),
                        "ShapeModule.radius.value" => f.radius = v.abs(),
                        k => if let Some(i) = k.strip_prefix("InitialModule.startColor.maxColor.").and_then(|c| ["r", "g", "b", "a"].iter().position(|n| *n == c)) { f.color[i] = v; },
                    }
                },
            }
        }
        held.push((s.roots.iter().map(|r| r + off).collect(), d.rf("m_TransformParent").id));
    }
    // what each part holds, on parts of its own and on those of what it holds
    for d in docs.iter().filter(|d| !d.stripped && matches!(d.class, 114 | 198 | 199)) {
        let Some((i, _)) = t.ids.get(&d.rf("m_GameObject").id).copied() else { continue };
        let e = &mut t.els[i];
        let sl = match d.class {
            114 if d.get("m_ShowMaskGraphic") == Some("0") => { e.hide = true; continue; }
            114 if d.get("m_Color").is_some() && (d.get("m_Sprite").is_some() || d.get("m_Texture").is_some()) => { e.imgs.push(Img::of(d)); Slot::Img(e.imgs.len() - 1) }
            198 => { e.fx.push(Fx::of(d)); Slot::Fx(e.fx.len() - 1) }
            199 => { e.rend.push(Rend { mats: d.list("m_Materials").into_iter().map(|m| unity::rf(m).guid).collect(), on: d.num("m_Enabled", 1.0) != 0.0, mesh: d.num("m_RenderMode", 0.0) == 4.0 }); Slot::Rend(e.rend.len() - 1) }
            _ => continue,
        };
        t.ids.insert(d.id, (i, sl));
    }
    // who holds whom, in the order the file lists them
    for (i, d) in &own {
        match t.ids.get(&d.rf("m_Father").id).map(|x| x.0) { Some(u) if u != *i => t.els[*i].up = Some(u), _ => t.roots.push(*i) }
    }
    for (roots, up) in held {
        match t.ids.get(&up).map(|x| x.0) { Some(u) if up != 0 => for r in roots { if r != u { t.els[r].up = Some(u); } }, _ => t.roots.extend(roots) }
    }
    for i in 0..t.els.len() {
        if let Some(u) = t.els[i].up { if !t.els[u].kids.contains(&i) { t.els[u].kids.push(i); } }
    }
    for (i, d) in &own {
        let order: Vec<usize> = d.list("m_Children").into_iter().filter_map(|c| t.ids.get(&unity::rf(c).id).map(|x| x.0)).collect();
        if !order.is_empty() { t.els[*i].kids.sort_by_key(|k| order.iter().position(|o| o == k).unwrap_or(usize::MAX)); }
    }
    t
}

/// A sprite as it is cut from its picture.
struct Spr { pic: Arc<Pic>, rect: [f32; 4], border: [f32; 4], k: [f32; 2], units: f32 }
fn sprite(p: &Project, c: &Cache, r: &Ref, seen: &mut HashMap<(String, i64), Option<Arc<Spr>>>) -> Option<Arc<Spr>> {
    if r.guid.is_empty() || r.guid.starts_with("0000000000000000") { return None; }
    if let Some(s) = seen.get(&(r.guid.clone(), r.id)) { return s.clone(); }
    let s = (|| {
        let f = p.file(&r.guid)?;
        let ext = f.extension()?.to_string_lossy().to_ascii_lowercase();
        if !matches!(ext.as_str(), "png" | "tga") { return None; }
        let pic = c.pic(f)?;
        let px = super::media::read(f, &ext).ok()?.px;
        let (ow, oh) = (px[0].max(1) as f32, px[1].max(1) as f32);
        let mut s = f.as_os_str().to_owned();
        s.push(".meta");
        let meta = std::fs::metadata(&s).ok().filter(|m| m.len() < 8 << 20).and_then(|_| std::fs::read_to_string(&s).ok()).unwrap_or_default();
        let d = unity::docs(&format!("--- !u!0 &0\n{meta}")).pop()?;
        let units = d.num("spritePixelsToUnits", 100.0).max(0.01) as f32;
        let b4 = |v: &str| unity::flow(v, [0f64; 4]).map(|x| x.max(0.0) as f32);
        let (mut rect, mut border) = ([0.0, 0.0, ow, oh], d.get("spriteBorder").map_or([0.0; 4], b4));
        // one of several cut from one picture: by its own number, else by its place in the list
        if d.num("spriteMode", 1.0) == 2.0 {
            let ind = |l: &str| l.len() - l.trim_start().len();
            let ix = d.text.iter().position(|l| l.trim() == "sprites:");
            let deep = ix.map_or(0, |i| ind(&d.text[i]));
            let mut list: Vec<(i64, [f32; 4], [f32; 4])> = Vec::new();
            for l in &d.text[ix.map_or(d.text.len(), |i| i + 1)..] {
                let t = l.trim();
                if !t.is_empty() && ind(l) <= deep && !t.starts_with("- ") || list.len() > 4096 { break; }
                if ind(l) <= deep + 2 && t.starts_with("- ") { list.push((0, [0.0; 4], [0.0; 4])); }
                let Some(last) = list.last_mut() else { continue };
                let n = |k: &str| t.strip_prefix(k).and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite());
                if let Some(v) = n("x:") { last.1[0] = v; } else if let Some(v) = n("y:") { last.1[1] = v; } else if let Some(v) = n("width:") { last.1[2] = v; } else if let Some(v) = n("height:") { last.1[3] = v; }
                else if let Some(v) = t.strip_prefix("border:") { last.2 = b4(v); } else if let Some(v) = t.strip_prefix("internalID:") { last.0 = v.trim().parse().unwrap_or(0); }
            }
            let pick = list.iter().find(|x| x.0 == r.id && r.id != 0).or_else(|| list.get(r.id.checked_sub(21300000)?.checked_div(2)?.clamp(0, 1 << 20) as usize));
            if let Some(x) = pick { rect = x.1; border = x.2; }
        }
        let k = [pic.w as f32 / ow, pic.h as f32 / oh];
        // the cut counted from the picture's top, in the points kept of it
        let r = [rect[0].clamp(0.0, ow), (oh - rect[1] - rect[3]).clamp(0.0, oh), rect[2].clamp(1.0, ow), rect[3].clamp(1.0, oh)];
        Some(Arc::new(Spr { pic, rect: r, border, k, units }))
    })();
    seen.insert((r.guid.clone(), r.id), s.clone());
    s
}
fn blend(out: &mut Px, c: [f32; 4]) {
    let a = c[3].clamp(0.0, 1.0);
    if a <= 0.0 { return; }
    let old = *out;
    for k in 0..3 { out[k] = ((c[k].clamp(0.0, 1.0) * 255.0) * a + old[k] as f32 * (1.0 - a)) as u8; }
    out[3] = ((a + old[3] as f32 / 255.0 * (1.0 - a)) * 255.0) as u8;
}
fn get(p: &Pic, x: f32, y: f32) -> [f32; 4] {
    let (x, y) = ((x.max(0.0) as usize).min(p.w.saturating_sub(1)), (y.max(0.0) as usize).min(p.h.saturating_sub(1)));
    p.px.get(y * p.w + x).map_or([0.0; 4], |c| c.map(|v| v as f32 / 255.0))
}
/// The pixels of a box, clipped to the picture.
fn span(lo: f64, hi: f64, n: usize) -> std::ops::Range<usize> { (lo.max(0.0).min(n as f64) as usize)..(hi.max(0.0).min(n as f64).ceil() as usize) }

/// A user interface laid out flat: its picture, its size in its own units, how many pictures are in it.
/// `hidden`: parts switched off are drawn too, for one that shows nothing until it is used.
fn interface(t: &Tree, p: &Project, c: &Cache, side: usize, hidden: bool) -> Option<(Pic, [u32; 2], usize)> {
    let mut list: Vec<([f64; 4], &Img)> = Vec::new();
    let mut root = None;
    let mut todo: Vec<(usize, [f64; 4], u32)> = t.roots.iter().rev().map(|r| (*r, [0.0, 0.0, 1920.0, 1080.0], 0)).collect();
    while let Some((i, up, deep)) = todo.pop() {
        let Some(e) = t.els.get(i) else { continue };
        if !e.on && !hidden || deep > 200 { continue; }
        let r = e.rect.as_ref().map_or(up, |x| x.place(up));
        if !r.iter().all(|v| v.is_finite()) { continue; }
        if root.is_none() { root = Some(r); }
        if !e.hide { for m in e.imgs.iter().filter(|m| m.on && m.color[3] > 0.01) { list.push((r, m)); } }
        for k in e.kids.iter().rev() { todo.push((*k, r, deep + 1)); }
    }
    let root = root?;
    let size = [(root[2] - root[0]).abs(), (root[3] - root[1]).abs()];
    let mut seen = HashMap::new();
    let mut draws: Vec<([f64; 4], &Img, Option<Arc<Spr>>)> = Vec::new();
    for (r, m) in list {
        let s = sprite(p, c, &m.sprite, &mut seen).or_else(|| sprite(p, c, &m.tex, &mut seen));
        // a picture named and not found is not drawn as a plain box
        if s.is_none() && (!m.sprite.guid.is_empty() && !m.sprite.guid.starts_with("0000") || !m.tex.guid.is_empty() && !m.tex.guid.starts_with("0000")) { continue; }
        if r[2] - r[0] > 0.0 && r[3] - r[1] > 0.0 { draws.push((r, m, s)); }
    }
    let mut lo = [f64::MAX; 2];
    let mut hi = [f64::MIN; 2];
    for (r, _, _) in &draws { for k in 0..2 { lo[k] = lo[k].min(r[k]); hi[k] = hi[k].max(r[k + 2]); } }
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    let n = side * 2;
    let fits = w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 && (w / h).max(h / w) < 1000.0;
    if !fits {
        // the layout cannot be read: the largest of its sprites alone
        let s = seen.into_values().flatten().max_by(|a, b| (a.rect[2] * a.rect[3]).total_cmp(&(b.rect[2] * b.rect[3])))?;
        let (pw, ph) = ((s.rect[2] * s.k[0]).max(1.0), (s.rect[3] * s.k[1]).max(1.0));
        let mut cut = Pic::new(pw as usize, ph as usize, [0; 4]);
        for y in 0..cut.h { for x in 0..cut.w { let v = get(&s.pic, s.rect[0] * s.k[0] + x as f32, s.rect[1] * s.k[1] + y as f32); cut.px[y * cut.w + x] = v.map(|v| (v * 255.0) as u8); } }
        return Some((cut.fit(n, n).shrunk(side), [size[0] as u32, size[1] as u32], 1));
    }
    let k = n as f64 / w.max(h);
    let mut out = Pic::new(((w * k) as usize).clamp(1, n), ((h * k) as usize).clamp(1, n), [0; 4]);
    let count = draws.len();
    for (r, m, s) in draws {
        // in the picture's points, y down
        let mut d = [(r[0] - lo[0]) * k, (hi[1] - r[3]) * k, (r[2] - lo[0]) * k, (hi[1] - r[1]) * k];
        if let (Some(s), true, 0) = (&s, m.aspect, m.kind) {
            let (dw, dh) = (d[2] - d[0], d[3] - d[1]);
            let a = (s.rect[2] / s.rect[3]) as f64;
            if dw / dh > a { let nw = dh * a; d[0] += (dw - nw) / 2.0; d[2] = d[0] + nw; } else { let nh = dw / a; d[1] += (dh - nh) / 2.0; d[3] = d[1] + nh; }
        }
        if m.kind == 3 && m.method == 0 { d[2] = d[0] + (d[2] - d[0]) * m.fill as f64; }
        if m.kind == 3 && m.method == 1 { d[1] = d[3] - (d[3] - d[1]) * m.fill as f64; }
        let (dw, dh) = ((d[2] - d[0]) as f32, (d[3] - d[1]) as f32);
        if dw <= 0.0 || dh <= 0.0 { continue; }
        // a sliced sprite keeps its borders, counted in the interface's units, as large as they fit
        let edge = s.as_ref().filter(|_| matches!(m.kind, 1 | 2) && s.as_ref().is_some_and(|s| s.border.iter().any(|b| *b > 0.0))).map(|s| {
            let u = (100.0 / s.units / m.ppu.max(0.01)) * k as f32;
            let mut b = s.border.map(|x| x * u);
            let (fx, fy) = ((dw / (b[0] + b[2]).max(1e-6)).min(1.0), (dh / (b[1] + b[3]).max(1e-6)).min(1.0));
            b = [b[0] * fx, b[1] * fy, b[2] * fx, b[3] * fy];
            b
        });
        for y in span(d[1], d[3], out.h) {
            for x in span(d[0], d[2], out.w) {
                let (fx, fy) = (x as f32 + 0.5 - d[0] as f32, y as f32 + 0.5 - d[1] as f32);
                let c = match &s {
                    None => [1.0; 4],
                    Some(s) => {
                        let (sw, sh) = (s.rect[2], s.rect[3]);
                        let (u, v, middle) = match edge {
                            Some(b) => {
                                let cut = |f: f32, len: f32, a: f32, z: f32, sa: f32, sz: f32, whole: f32| if f < a { (f / a.max(1e-6) * sa, false) } else if f >= len - z { (whole - sz + (f - (len - z)) / z.max(1e-6) * sz, false) } else { (sa + (f - a) / (len - a - z).max(1e-6) * (whole - sa - sz), true) };
                                let (u, mu) = cut(fx, dw, b[0], b[2], s.border[0], s.border[2], sw);
                                let (v, mv) = cut(fy, dh, b[3], b[1], s.border[3], s.border[1], sh);
                                (u, v, mu && mv)
                            }
                            None => (fx / dw * sw, fy / dh * sh, false),
                        };
                        if middle && !m.center { continue; }
                        get(&s.pic, (s.rect[0] + u.clamp(0.0, sw - 0.01)) * s.k[0], (s.rect[1] + v.clamp(0.0, sh - 0.01)) * s.k[1])
                    }
                };
                blend(&mut out.px[y * out.w + x], [0, 1, 2, 3].map(|i| c[i] * m.color[i]));
            }
        }
    }
    Some((out.shrunk(side), [size[0].round().min(1e6) as u32, size[1].round().min(1e6) as u32], count))
}

/// A particle effect as soft billboards seen from the front: its picture and how many systems are drawn in it.
fn effect(t: &Tree, p: &Project, c: &Cache, side: usize) -> Option<(Pic, usize)> {
    struct Board { sys: usize, at: [f32; 3], half: f32, color: [f32; 4], pic: Option<(Arc<Pic>, bool)>, tiles: [u32; 2] }
    let mut boards: Vec<Board> = Vec::new();
    let mut systems = 0;
    let mut todo: Vec<(usize, M, u32)> = t.roots.iter().rev().map(|r| (*r, super::ID, 0)).collect();
    while let Some((i, up, deep)) = todo.pop() {
        let Some(e) = t.els.get(i) else { continue };
        if !e.on || deep > 200 { continue; }
        let m = mul(&up, &e.trs.m());
        for k in e.kids.iter().rev() { todo.push((*k, m, deep + 1)); }
        let (Some(f), Some(r)) = (e.fx.first(), e.rend.first()) else { continue };
        if !r.on || f.color[3] <= 0.01 || f.size <= 0.0 || boards.len() > 4000 { continue; }
        systems += 1;
        let mat = r.mats.iter().find(|g| !g.is_empty()).and_then(|g| p.material(g));
        let pic = mat.as_ref().and_then(|m| m.base_tex.as_deref()?.strip_prefix("guid:")).and_then(|g| c.pic(p.file(g)?)).map(|q| { let solid = q.px.iter().all(|x| x[3] == 255); (q, solid) });
        let mut base = mat.as_ref().map_or([1.0; 4], |m| m.base);
        // particles that are meshes wear only a little of their picture: its colour on a soft disc
        let pic = match pic {
            Some((q, true)) if r.mesh => { let m = q.fit(1, 1).px.first().copied().unwrap_or([255; 4]); for k in 0..3 { base[k] *= m[k] as f32 / 255.0; } None }
            p => p,
        };
        let color = [0, 1, 2, 3].map(|k| f.color[k] * base[k]);
        // Unity's own hand, mirrored back
        let w = |v: [f32; 3], one: f32| -> [f32; 3] { let q = [-v[0] as f64, v[1] as f64, v[2] as f64]; let o: [f64; 3] = std::array::from_fn(|r| m[r][0] * q[0] + m[r][1] * q[1] + m[r][2] * q[2] + m[r][3] * one as f64); [-o[0] as f32, o[1] as f32, o[2] as f32] };
        let grow = ((0..3).map(|r| (m[0][r] * m[0][r] + m[1][r] * m[1][r] + m[2][r] * m[2][r]).sqrt()).sum::<f64>() / 3.0) as f32;
        let travel = (f.speed.abs() * f.life * 0.5).min(f.size * 6.0);
        let many = f.rate * f.life >= 1.5 && (f.radius > f.size * 0.1 || travel > f.size * 0.3);
        let n = if many { 6 } else { 1 };
        for j in 0..n {
            let (a, r0) = (j as f32 * 2.399_963, if n == 1 { 0.0 } else { ((j as f32 + 0.5) / n as f32).sqrt() });
            let ring = [a.cos() * r0, a.sin() * r0];
            let tt = if n == 1 { 0.0 } else { j as f32 / (n - 1) as f32 * 0.8 };
            let off = match f.shape {
                5 | 15 | 16 => [ring[0] * f.boxed[0] / 2.0, ring[1] * f.boxed[1] / 2.0, tt * travel],
                0 | 1 => { let d = [ring[0], ring[1], (a * 0.7).sin() * r0]; d.map(|x| x * (f.radius + tt * travel)) }
                10 | 11 | 17 => [ring[0] * (f.radius + tt * travel), ring[1] * (f.radius + tt * travel), 0.0],
                -1 => [0.0, 0.0, tt * travel],
                _ => [ring[0] * f.radius, ring[1] * f.radius, tt * travel],
            };
            let at = w(off, 1.0);
            if !at.iter().all(|x| x.is_finite()) || !grow.is_finite() { continue; }
            boards.push(Board { sys: systems, at, half: (f.size * grow / 2.0).max(1e-4), color: [color[0], color[1], color[2], color[3] * (1.0 - 0.4 * tt)], pic: pic.clone(), tiles: f.tiles });
        }
    }
    // what lies far from the largest is left out, so one stray system does not shrink the rest to nothing
    let mut sys: HashMap<usize, ([f32; 2], f32, f32, usize)> = HashMap::new();
    for b in &boards { let e = sys.entry(b.sys).or_insert(([0.0; 2], 0.0, 0.0, 0)); e.0[0] += b.at[0]; e.0[1] += b.at[1]; e.3 += 1; e.2 += b.half * b.half * b.color[3]; }
    for e in sys.values_mut() { e.0 = e.0.map(|x| x / e.3 as f32); }
    for b in &boards { if let Some(e) = sys.get_mut(&b.sys) { e.1 = e.1.max(((b.at[0] - e.0[0]).powi(2) + (b.at[1] - e.0[1]).powi(2)).sqrt() + b.half); } }
    let (mid, reach) = sys.values().max_by(|a, b| a.2.total_cmp(&b.2)).map(|e| (e.0, e.1 * 6.0))?;
    let far: Vec<usize> = sys.iter().filter(|(_, e)| ((e.0[0] - mid[0]).powi(2) + (e.0[1] - mid[1]).powi(2)).sqrt() > reach).map(|x| *x.0).collect();
    boards.retain(|b| !far.contains(&b.sys));
    // each is seen: at least a fourteenth of how far they spread
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for b in &boards { for k in 0..2 { lo[k] = lo[k].min(b.at[k]); hi[k] = hi[k].max(b.at[k]); } }
    let least = (hi[0] - lo[0]).max(hi[1] - lo[1]) / 14.0;
    for b in boards.iter_mut() { if least.is_finite() { b.half = b.half.max(least); } }
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for b in &boards { for k in 0..2 { lo[k] = lo[k].min(b.at[k] - b.half); hi[k] = hi[k].max(b.at[k] + b.half); } }
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) { return None; }
    let n = side * 2;
    let k = n as f32 / w.max(h);
    let mut out = Pic::new(((w * k) as usize).clamp(1, n), ((h * k) as usize).clamp(1, n), [0; 4]);
    // the far ones first
    boards.sort_by(|a, b| b.at[2].total_cmp(&a.at[2]));
    for b in &boards {
        let (cx, cy, r) = ((b.at[0] - lo[0]) * k, (hi[1] - b.at[1]) * k, b.half * k);
        for y in span((cy - r) as f64, (cy + r) as f64, out.h) {
            for x in span((cx - r) as f64, (cx + r) as f64, out.w) {
                let (u, v) = ((x as f32 + 0.5 - (cx - r)) / (2.0 * r), (y as f32 + 0.5 - (cy - r)) / (2.0 * r));
                let s = match &b.pic {
                    Some((q, solid)) => {
                        let s = get(q, u / b.tiles[0] as f32 * q.w as f32, v / b.tiles[1] as f32 * q.h as f32);
                        // a picture with nothing see-through is added on: its black is nothing
                        if *solid { [s[0], s[1], s[2], s[0].max(s[1]).max(s[2])] } else { s }
                    }
                    None => { let d = ((u - 0.5) * (u - 0.5) + (v - 0.5) * (v - 0.5)) * 4.0; [1.0, 1.0, 1.0, (1.0 - d).max(0.0).powi(2)] }
                };
                blend(&mut out.px[y * out.w + x], [0, 1, 2, 3].map(|i| s[i] * b.color[i]));
            }
        }
    }
    Some((out.shrunk(side), systems))
}

/// What a flat prefab is drawn as.
pub enum Is { Interface([u32; 2], usize), Effect(usize) }
/// A prefab drawn flat, `side` across at most; none if nothing in it is drawn so.
pub fn picture(path: &Path, c: &Cache, side: usize) -> Result<(Pic, Is), String> {
    let p = c.project(path).ok_or("not in a project")?;
    let t = tree(&p, path, &mut vec![]).ok_or("not a text prefab")?;
    let side = side.clamp(8, 2048);
    if t.els.iter().any(|e| !e.fx.is_empty()) { if let Some((q, n)) = effect(&t, &p, c, side) { return Ok((q, Is::Effect(n))); } }
    if t.els.iter().any(|e| e.rect.is_some()) { if let Some((q, s, n)) = interface(&t, &p, c, side, false).or_else(|| interface(&t, &p, c, side, true)) { return Ok((q, Is::Interface(s, n))); } }
    Err("nothing in it is drawn flat".into())
}
/// What is said of a prefab that is a screen piece through and through (everything it holds at its top is laid out by
/// rectangles), drawn flat or not: one with only text in it, or only places to hold things, is one too.
pub fn screen(path: &Path, c: &Cache) -> Option<Facts> {
    let p = c.project(path)?;
    let t = tree(&p, path, &mut vec![])?;
    if t.roots.is_empty() || !t.roots.iter().all(|r| t.els[*r].rect.is_some()) { return None; }
    Some(facts(path, c).ok().filter(|f| f.tags.starts_with("interface")).unwrap_or_else(|| Facts { tags: "interface".into(), ..Default::default() }))
}
/// Colour words of a picture.
fn colours(q: &Pic) -> Vec<&'static str> {
    let l = look::look(q);
    let mut t: Vec<&'static str> = l.colours.iter().take(3).filter(|c| c.1 >= 0.2).map(|c| c.0).collect();
    for (on, w) in [(l.light < 0.33, "dark"), (l.light > 0.82, "light"), (l.chroma > 0.13, "vivid")] { if on { t.push(w); } }
    t
}
/// What a tile on a sheet says of it.
pub fn text(q: &Pic, is: &Is) -> String {
    let c = colours(q).join(" ");
    match is {
        Is::Interface(s, n) => format!("user interface {c}; {n} pictures laid out, {}x{} units", s[0], s[1]),
        Is::Effect(n) => format!("effect {c}; {n} particle systems, drawn as still billboards"),
    }
}
/// The facts of a prefab only drawn flat: a user interface's size in its units, an effect's tag, and the colours drawn.
pub fn facts(path: &Path, c: &Cache) -> Result<Facts, String> {
    let (q, is) = picture(path, c, 96)?;
    let mut t = colours(&q);
    let px = match is { Is::Interface(s, _) => { t.insert(0, "interface"); s }, Is::Effect(_) => { t.insert(0, "effect"); [0, 0] } };
    Ok(Facts { px, tags: t.join(" "), ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A project folder of its own: files written, each with a `.meta` that gives its guid.
    pub struct Proj { pub dir: PathBuf }
    impl Drop for Proj { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }
    impl Proj {
        pub fn new(name: &str) -> Proj {
            let dir = std::env::temp_dir().join(format!("afk-flat-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("Assets")).unwrap();
            std::fs::write(dir.join("Assets.meta"), "guid: ffffffffffffffffffffffffffffffff\n").unwrap();
            Proj { dir }
        }
        pub fn put(&self, rel: &str, b: &[u8], guid: &str, meta: &str) -> PathBuf {
            let p = self.dir.join("Assets").join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, b).unwrap();
            std::fs::write(format!("{}.meta", p.display()), format!("fileFormatVersion: 2\nguid: {guid}\n{meta}")).unwrap();
            p
        }
    }
    fn plain(w: usize, h: usize, c: Px) -> Vec<u8> { crate::art::encode(&Pic::new(w, h, c)) }
    fn g(c: char) -> String { c.to_string().repeat(32) }
    /// Two pictures: a red panel filling its parent, a blue box in its top right quarter.
    pub fn two_images() -> String {
        let go = |id: u32, name: &str| format!("--- !u!1 &{id}\nGameObject:\n  m_Name: {name}\n  m_IsActive: 1\n");
        let rect = |id: u32, go: u32, father: u32, kids: &str, amin: &str, amax: &str, size: &str| format!("--- !u!224 &{id}\nRectTransform:\n  m_GameObject: {{fileID: {go}}}\n  m_LocalScale: {{x: 1, y: 1, z: 1}}\n  m_Children:\n{kids}  m_Father: {{fileID: {father}}}\n  m_AnchorMin: {{{amin}}}\n  m_AnchorMax: {{{amax}}}\n  m_AnchoredPosition: {{x: 0, y: 0}}\n  m_SizeDelta: {{{size}}}\n  m_Pivot: {{x: 0.5, y: 0.5}}\n");
        let img = |id: u32, go: u32, sprite: &str, c: &str| format!("--- !u!114 &{id}\nMonoBehaviour:\n  m_GameObject: {{fileID: {go}}}\n  m_Enabled: 1\n  m_Color: {{{c}}}\n  m_Sprite: {{fileID: 21300000, guid: {sprite}, type: 3}}\n  m_Type: 0\n");
        format!("%YAML 1.1\n{}{}{}{}{}{}{}",
            go(1, "Panel"), rect(2, 1, 0, "  - {fileID: 12}\n", "x: 0.5, y: 0.5", "x: 0.5, y: 0.5", "x: 200, y: 100"), img(3, 1, &g('a'), "r: 1, g: 0, b: 0, a: 1"),
            go(11, "Badge"), rect(12, 11, 2, "", "x: 0.5, y: 0.5", "x: 1, y: 1", "x: 0, y: 0"), img(13, 11, &g('b'), "r: 1, g: 1, b: 1, a: 1"), "")
    }
    fn at(p: &Pic, fx: f32, fy: f32) -> Px { p.px[((fy * p.h as f32) as usize).min(p.h - 1) * p.w + ((fx * p.w as f32) as usize).min(p.w - 1)] }
    #[test]
    fn an_interface_is_its_pictures_laid_out() {
        let pr = Proj::new("ui");
        pr.put("Sprites/White.png", &plain(8, 8, [255, 255, 255, 255]), &g('a'), "spriteMode: 1\n");
        pr.put("Sprites/Blue.png", &plain(8, 8, [0, 0, 255, 255]), &g('b'), "spriteMode: 1\n");
        let f = pr.put("Prefabs/Panel.prefab", two_images().as_bytes(), &g('c'), "");
        let c = Cache::default();
        let (q, is) = picture(&f, &c, 64).unwrap();
        assert!(matches!(is, Is::Interface([200, 100], 2)), "{:?}", match is { Is::Interface(s, n) => (s, n), _ => ([0, 0], 0) });
        assert_eq!((q.w, q.h), (64, 32));
        // red where only the panel is, the blue box over it at the top right
        assert_eq!(at(&q, 0.2, 0.7), [255, 0, 0, 255]);
        assert_eq!(at(&q, 0.8, 0.2), [0, 0, 255, 255]);
        assert_eq!(at(&q, 0.3, 0.2), [255, 0, 0, 255]);
        let f = facts(&f, &c).unwrap();
        assert_eq!(f.px, [200, 100]);
        assert!(f.tags.contains("red") && f.tags.contains("blue"), "{}", f.tags);
    }
    #[test]
    fn a_sliced_sprite_keeps_its_border() {
        let pr = Proj::new("slice");
        // a white picture with a black frame two points wide
        let mut p = Pic::new(8, 8, [0, 0, 0, 255]);
        for y in 2..6 { for x in 2..6 { p.px[y * 8 + x] = [255, 255, 255, 255]; } }
        pr.put("Frame.png", &crate::art::encode(&p), &g('a'), "spriteMode: 1\n  spriteBorder: {x: 2, y: 2, z: 2, w: 2}\n  spritePixelsToUnits: 100\n");
        let t = two_images().replacen("m_Type: 0", "m_Type: 1", 1).replace(&g('b'), &g('9'));
        let f = pr.put("Frame.prefab", t.as_bytes(), &g('c'), "");
        let (q, _) = picture(&f, &Cache::default(), 100).unwrap();
        // the frame stays thin: 2 units of 200 across, red where the middle is white
        assert_eq!(at(&q, 0.004, 0.5)[..3], [0, 0, 0]);
        assert_eq!(at(&q, 0.05, 0.5), [255, 0, 0, 255]);
    }
    #[test]
    fn a_held_interface_is_changed_as_told() {
        let pr = Proj::new("held");
        pr.put("White.png", &plain(4, 4, [255, 255, 255, 255]), &g('a'), "");
        pr.put("Blue.png", &plain(4, 4, [0, 0, 255, 255]), &g('b'), "");
        pr.put("Panel.prefab", two_images().as_bytes(), &g('c'), "");
        // the panel held, made green, and the badge hidden
        let ch = |target: u32, k: &str, v: &str| format!("    - target: {{fileID: {target}, guid: {}, type: 3}}\n      propertyPath: {k}\n      value: {v}\n      objectReference: {{fileID: 0}}\n", g('c'));
        let outer = format!("%YAML 1.1\n--- !u!1001 &500\nPrefabInstance:\n  m_Modification:\n    m_TransformParent: {{fileID: 0}}\n    m_Modifications:\n{}{}{}  m_SourcePrefab: {{fileID: 100100000, guid: {}, type: 3}}\n", ch(3, "m_Color.r", "0"), ch(3, "m_Color.g", "1"), ch(11, "m_IsActive", "0"), g('c'));
        let f = pr.put("Outer.prefab", outer.as_bytes(), &g('d'), "");
        let (q, is) = picture(&f, &Cache::default(), 64).unwrap();
        assert!(matches!(is, Is::Interface(_, 1)));
        assert_eq!(at(&q, 0.8, 0.2), [0, 255, 0, 255]);
    }
    pub fn fire(tex: &str, mat: &str) -> (String, String) {
        let m = format!("%YAML 1.1\n--- !u!21 &2100000\nMaterial:\n  m_Name: Flame\n  m_Shader: {{fileID: 200, guid: 0000000000000000f000000000000000, type: 0}}\n  m_SavedProperties:\n    m_TexEnvs:\n    - _MainTex:\n        m_Texture: {{fileID: 2800000, guid: {tex}, type: 3}}\n        m_Scale: {{x: 1, y: 1}}\n        m_Offset: {{x: 0, y: 0}}\n    m_Colors:\n    - _Color: {{r: 1, g: 1, b: 1, a: 1}}\n");
        let p = format!("%YAML 1.1\n--- !u!1 &1\nGameObject:\n  m_Name: FX_Flame\n  m_IsActive: 1\n--- !u!4 &2\nTransform:\n  m_GameObject: {{fileID: 1}}\n  m_LocalPosition: {{x: 0, y: 0, z: 0}}\n  m_LocalScale: {{x: 1, y: 1, z: 1}}\n  m_Father: {{fileID: 0}}\n--- !u!198 &3\nParticleSystem:\n  m_GameObject: {{fileID: 1}}\n  InitialModule:\n    enabled: 1\n    startLifetime:\n      minMaxState: 0\n      scalar: 1\n    startSpeed:\n      minMaxState: 0\n      scalar: 0\n    startColor:\n      serializedVersion: 2\n      minMaxState: 0\n      minColor: {{r: 1, g: 1, b: 1, a: 1}}\n      maxColor: {{r: 1, g: 0.5, b: 0, a: 1}}\n    startSize:\n      minMaxState: 0\n      scalar: 0.5\n  ShapeModule:\n    enabled: 0\n    radius:\n      value: 1\n--- !u!199 &4\nParticleSystemRenderer:\n  m_GameObject: {{fileID: 1}}\n  m_Enabled: 1\n  m_Materials:\n  - {{fileID: 2100000, guid: {mat}, type: 2}}\n");
        (m, p)
    }
    #[test]
    fn an_effect_is_its_texture_tinted_by_its_start_colour() {
        let pr = Proj::new("fx");
        pr.put("Flame.png", &plain(8, 8, [255, 255, 255, 255]), &g('a'), "");
        let (m, p) = fire(&g('a'), &g('b'));
        pr.put("Flame.mat", m.as_bytes(), &g('b'), "");
        let f = pr.put("FX_Flame.prefab", p.as_bytes(), &g('c'), "");
        let c = Cache::default();
        let (q, is) = picture(&f, &c, 32).unwrap();
        assert!(matches!(is, Is::Effect(1)));
        let mid = at(&q, 0.5, 0.5);
        assert!(mid[0] > 240 && (110..145).contains(&mid[1]) && mid[2] < 10, "{mid:?}");
        let f = facts(&f, &c).unwrap();
        assert!(f.tags.starts_with("effect") && f.tags.contains("orange"), "{}", f.tags);
    }
    #[test]
    fn damage_is_never_a_panic() {
        let pr = Proj::new("bad");
        pr.put("White.png", &plain(4, 4, [255, 255, 255, 255]), &g('a'), "spriteMode: 2\n  sprites:\n  - serializedVersion: 2\n    x: 1e40\n    width: -5\n  border: {x: nan\n");
        let (m, p) = fire(&g('a'), &g('b'));
        pr.put("Flame.mat", m.as_bytes(), &g('b'), "");
        let ui = two_images();
        // counts and numbers out of range
        let odd = p.replace("  ShapeModule:", "  ColorModule:\n    enabled: 1\n    gradient:\n      minMaxState: 1\n      maxGradient:\n        key0: {r: 1, g: 1, b: 1, a: 1}\n        m_NumColorKeys: 99\n        m_NumAlphaKeys: -4\n  UVModule:\n    enabled: 1\n    tilesX: 0\n    tilesY: 1e30\n  ShapeModule:");
        let ui_odd = ui.replace("fileID: 21300000", "fileID: -9223372036854775808").replace("m_Type: 0", "m_Type: 1\n  m_PixelsPerUnitMultiplier: 0");
        let c = Cache::default();
        for (k, text) in [ui.clone(), p.clone(), odd, ui_odd].iter().enumerate() {
            for cut in (0..text.len()).step_by(37) {
                let mut t = text[..cut].to_string();
                t.push_str(&text[cut..].replace(": 1", ": -1e309").replace("0.5", "nan").replace("{fileID: 2}", "{fileID: 12}"));
                let f = pr.put(&format!("D{k}_{cut}.prefab"), t.as_bytes(), &format!("{:032x}", cut + k * 100_000), "");
                let _ = picture(&f, &c, 16);
                let _ = facts(&f, &c);
            }
        }
        // a prefab that holds itself
        let me = format!("%YAML 1.1\n--- !u!1001 &5\nPrefabInstance:\n  m_Modification:\n    m_TransformParent: {{fileID: 0}}\n  m_SourcePrefab: {{fileID: 1, guid: {}, type: 3}}\n", g('e'));
        let f = pr.put("Me.prefab", me.as_bytes(), &g('e'), "");
        assert!(picture(&f, &Cache::default(), 16).is_err());
    }
}
