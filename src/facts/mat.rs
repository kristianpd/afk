//! Materials read from Godot, Unity, glTF and FBX into one plain record, and written out again for another engine.
//! The record says what it could not hold, so a conversion can say what was left behind.
use super::godot;
use crate::util::{json_str, Json};

/// One channel of a picture: 0 to 3 for red to alpha, 4 for all of it as grey.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot { pub tex: String, pub ch: u8, pub inv: bool }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alpha { Solid, Cut(f32), Blend, Add }
/// Colours as an artist picks them (sRGB). A texture is named as its file names it: a path, a file name, or `guid:` and a guid.
#[derive(Clone, Debug)]
pub struct Mat {
    pub name: String,
    pub base: [f32; 4], pub base_tex: Option<String>,
    pub normal: Option<String>, pub bump: f32,
    pub metal: f32, pub metal_tex: Option<Slot>,
    pub rough: f32, pub rough_tex: Option<Slot>,
    pub occ_tex: Option<Slot>,
    pub emit: [f32; 3], pub power: f32, pub emit_tex: Option<String>,
    pub alpha: Alpha, pub two: bool, pub unlit: bool,
    /// Scale across and down, then offset, with the picture's top left as its start.
    pub uv: [f32; 4],
    /// A custom shader: the rest is then a guess from the names of its inputs.
    pub shader: Option<String>,
    /// Other pictures of a custom shader that could be its colour: the first may be one the project no longer has.
    pub others: Vec<(String, [f32; 4])>,
    /// Parts of its picture a custom shader colours over: a mask picture (red, 0 to 1), the colour it is multiplied by, and how much.
    pub masks: Vec<(String, [f32; 4])>,
    /// Its colour was chosen, even if it is plain white.
    pub sure: bool,
    /// What the file says that this record has no place for.
    pub left: Vec<String>,
}
impl Default for Mat {
    fn default() -> Mat {
        Mat { name: String::new(), base: [1.0; 4], base_tex: None, normal: None, bump: 1.0, metal: 0.0, metal_tex: None, rough: 1.0, rough_tex: None, occ_tex: None,
            emit: [0.0; 3], power: 1.0, emit_tex: None, alpha: Alpha::Solid, two: false, unlit: false, uv: [1.0, 1.0, 0.0, 0.0], shader: None, others: vec![], masks: vec![], sure: false, left: vec![] }
    }
}
fn nums(s: &str) -> Vec<f32> { s.split(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | 'e' | '+'))).filter_map(|x| x.parse::<f32>().ok()).filter(|x| x.is_finite()).collect() }

// ---- Godot

/// A material from a text resource, or what the resource is instead.
pub fn from_godot(text: &str) -> Result<Mat, String> {
    let tags = godot::tags(text);
    let head = tags.first().filter(|t| t.tag == "gd_resource").ok_or("not a Godot resource")?;
    let kind = godot::attr(head.head, "type").unwrap_or("");
    if !matches!(kind, "StandardMaterial3D" | "ORMMaterial3D" | "ShaderMaterial") { return Err(kind.to_string()); }
    let ext: Vec<(&str, &str)> = tags.iter().filter(|t| t.tag == "ext_resource").filter_map(|t| Some((godot::attr(t.head, "id")?, godot::attr(t.head, "path")?))).collect();
    let body = &tags.iter().find(|t| t.tag == "resource").ok_or("no resource in it")?.body;
    let res = |v: &str| { let id = v.split('"').nth(1)?; v.starts_with("ExtResource").then(|| ext.iter().find(|e| e.0 == id).map(|e| e.1.to_string()))? };
    let mut m = godot_said(kind, body, &res);
    // in a file of its own it is as someone made it; within a mesh it may be what an importer put there
    m.sure = m.shader.is_none();
    Ok(m)
}
/// A material from what a Godot resource says of it; `res` gives the file a value points at.
pub fn godot_said(kind: &str, body: &[(&str, &str)], res: &dyn Fn(&str) -> Option<String>) -> Mat {
    let mut m = Mat::default();
    if kind == "ORMMaterial3D" { m.metal = 1.0; }
    let (mut em, mut em_set, mut energy) = (false, [0.0; 3], 1.0);
    let (mut mch, mut rch, mut och) = (0u8, 0u8, 0u8);
    let (mut mt, mut rt, mut ot, mut nt, mut alpha, mut cut, mut mix, mut normal_on) = (None, None, None, None, 0, 0.5, 0, true);
    for (k, v) in body {
        let f = || nums(v).first().copied().unwrap_or(0.0);
        let on = *v == "true";
        if let Some(p) = k.strip_prefix("shader_parameter/") { guess(&mut m, p, v, res(v)); continue; }
        match *k {
            "resource_name" => m.name = v.trim_matches('"').into(),
            "shader" => m.shader = Some(res(v).unwrap_or_else(|| "its own".into())),
            "albedo_color" => { for (i, x) in nums(v).into_iter().take(4).enumerate() { m.base[i] = x; } }
            "albedo_texture" => m.base_tex = res(v),
            "metallic" => m.metal = f(),
            "metallic_texture" => mt = res(v),
            "metallic_texture_channel" => mch = f() as u8,
            "roughness" => m.rough = f(),
            "roughness_texture" => rt = res(v),
            "roughness_texture_channel" => rch = f() as u8,
            "ao_texture" => ot = res(v),
            "ao_texture_channel" => och = f() as u8,
            "orm_texture" => { let t = res(v); (mt, rt, ot) = (t.clone(), t.clone(), t); (och, rch, mch) = (0, 1, 2); }
            "normal_enabled" => normal_on = on,
            "normal_texture" => nt = res(v),
            "normal_scale" => m.bump = f(),
            "emission_enabled" => em = on,
            "emission" => { for (i, x) in nums(v).into_iter().take(3).enumerate() { em_set[i] = x; } }
            "emission_texture" => m.emit_tex = res(v),
            "emission_energy_multiplier" => energy = f(),
            "transparency" => alpha = f() as u32,
            "alpha_scissor_threshold" => cut = f(),
            "blend_mode" => mix = f() as u32,
            "cull_mode" => m.two = f() as u32 == 2,
            "shading_mode" => m.unlit = f() as u32 == 0,
            "uv1_scale" => { let n = nums(v); if n.len() > 2 { m.uv[..2].copy_from_slice(&n[1..3]); } }
            "uv1_offset" => { let n = nums(v); if n.len() > 2 { m.uv[2..].copy_from_slice(&n[1..3]); } }
            "depth_draw_mode" | "render_priority" | "ao_enabled" | "emission_operator" | "alpha_antialiasing_mode" | "metallic_specular" | "texture_filter" | "script" => {}
            k if k.starts_with("metadata/") => {}
            k => if m.left.len() < 40 { m.left.push(k.into()) },
        }
    }
    let slot = |t: Option<String>, ch: u8| t.map(|tex| Slot { tex, ch: ch.min(4), inv: false });
    m.normal = m.normal.take().or(nt.filter(|_| normal_on));
    (m.metal_tex, m.rough_tex, m.occ_tex) = (slot(mt, mch), slot(rt, rch), slot(ot, och));
    if m.shader.is_none() {
        if em { (m.emit, m.power) = (em_set, energy); if m.emit_tex.is_some() && m.emit == [0.0; 3] { m.emit = [1.0; 3]; } } else { m.emit_tex = None; }
        m.alpha = match (mix, alpha) { (1, _) => Alpha::Add, (_, 0) => Alpha::Solid, (_, 2) => Alpha::Cut(cut), _ => Alpha::Blend };
    }
    m
}
/// The one picture a shader made of nodes has in it, when it has no more than one that could be its colour.
pub fn shader_picture(text: &str) -> Option<String> {
    let tags = godot::tags(text);
    if godot::attr(tags.first().filter(|t| t.tag == "gd_resource")?.head, "type")? != "VisualShader" { return None; }
    let mut v: Vec<&str> = tags.iter().filter(|t| t.tag == "ext_resource" && godot::attr(t.head, "type").is_some_and(|k| k.contains("Texture2D"))).filter_map(|t| godot::attr(t.head, "path")).collect();
    v.retain(|p| super::look::role(p.rsplit('/').next().unwrap_or(p).rsplit_once('.').map_or(p, |x| x.0)).is_none_or(|r| r == "colour"));
    v.sort_unstable();
    v.dedup();
    let [one] = v[..] else { return None };
    Some(one.into())
}
/// An input of a custom shader, by its name.
fn guess(m: &mut Mat, key: &str, v: &str, tex: Option<String>) {
    let k = key.to_ascii_lowercase();
    let has = |l: &[&str]| l.iter().any(|w| k.contains(w));
    let n = nums(v.split_once('(').map_or(v, |x| x.1));
    if let Some(t) = tex {
        if has(&["normal", "bump"]) && !has(&["triplanar", "detail", "mask"]) { m.normal.get_or_insert(t); }
        else if has(&["emis"]) { m.emit_tex.get_or_insert(t); }
        else if has(&["albedo", "main_tex", "maintex", "base", "diffuse"]) && !has(&["mask", "noise"]) { m.base_tex.get_or_insert(t); }
        else { m.left.push(key.into()); }
    } else if n.len() >= 4 && has(&["color", "colour", "tint"]) && m.base == [1.0; 4] && !has(&["emis", "fresnel", "rim", "outline"]) { m.base.copy_from_slice(&n[..4]); m.left.push(key.into()); }
    else if n.len() == 1 && has(&["smoothness"]) { m.rough = 1.0 - n[0].clamp(0.0, 1.0); }
    else if n.len() == 1 && k == "roughness" { m.rough = n[0]; }
    else if n.len() == 1 && k == "metallic" { m.metal = n[0]; }
    else if m.left.len() < 40 { m.left.push(key.into()); }
}
/// `at` gives the project path of a texture, such as `res://Textures/a.png`.
pub fn to_godot(m: &Mat, at: &dyn Fn(&str) -> Option<String>) -> String {
    let mut ext: Vec<String> = Vec::new();
    let mut body = String::new();
    let mut id = |t: &str| -> Option<String> {
        let p = at(t)?.replace('"', "");
        let i = ext.iter().position(|e| *e == p).unwrap_or_else(|| { ext.push(p); ext.len() - 1 });
        Some(format!("ExtResource(\"{}\")", i + 1))
    };
    let mut put = |k: &str, v: String| { body.push_str(k); body.push_str(" = "); body.push_str(&v); body.push('\n'); };
    put("resource_name", format!("\"{}\"", m.name.replace(['"', '\\', '\n'], "")));
    match m.alpha {
        Alpha::Solid => {}
        Alpha::Cut(c) => { put("transparency", "2".into()); put("alpha_scissor_threshold", fl(c)); }
        Alpha::Blend => put("transparency", "1".into()),
        Alpha::Add => { put("transparency", "1".into()); put("blend_mode", "1".into()); }
    }
    if m.two { put("cull_mode", "2".into()); }
    if m.unlit { put("shading_mode", "0".into()); }
    if m.base != [1.0; 4] { put("albedo_color", format!("Color({})", m.base.map(fl).join(", "))); }
    if let Some(t) = m.base_tex.as_deref().and_then(&mut id) { put("albedo_texture", t); }
    put("metallic", fl(m.metal));
    if let Some((s, t)) = m.metal_tex.as_ref().and_then(|s| Some((s, id(&s.tex)?))) { put("metallic_texture", t); put("metallic_texture_channel", s.ch.to_string()); }
    put("roughness", fl(m.rough));
    if let Some((s, t)) = m.rough_tex.as_ref().and_then(|s| Some((s, id(&s.tex)?))) { put("roughness_texture", t); put("roughness_texture_channel", s.ch.to_string()); }
    if m.emit != [0.0; 3] {
        put("emission_enabled", "true".into());
        put("emission", format!("Color({}, 1)", m.emit.map(fl).join(", ")));
        if m.power != 1.0 { put("emission_energy_multiplier", fl(m.power)); }
        if let Some(t) = m.emit_tex.as_deref().and_then(&mut id) { put("emission_operator", "1".into()); put("emission_texture", t); }
    }
    if let Some(t) = m.normal.as_deref().and_then(&mut id) { put("normal_enabled", "true".into()); if m.bump != 1.0 { put("normal_scale", fl(m.bump)); } put("normal_texture", t); }
    if let Some((s, t)) = m.occ_tex.as_ref().and_then(|s| Some((s, id(&s.tex)?))) { put("ao_enabled", "true".into()); put("ao_texture", t); put("ao_texture_channel", s.ch.to_string()); }
    if m.uv[..2] != [1.0, 1.0] { put("uv1_scale", format!("Vector3({}, {}, 1)", fl(m.uv[0]), fl(m.uv[1]))); }
    if m.uv[2..] != [0.0, 0.0] { put("uv1_offset", format!("Vector3({}, {}, 0)", fl(m.uv[2]), fl(m.uv[3]))); }
    let e: String = ext.iter().enumerate().map(|(i, p)| format!("[ext_resource type=\"Texture2D\" path=\"{p}\" id=\"{}\"]\n", i + 1)).collect();
    format!("[gd_resource type=\"StandardMaterial3D\" load_steps={} format=3]\n\n{e}{}[resource]\n{body}", ext.len() + 1, if e.is_empty() { "" } else { "\n" })
}
pub fn fl(x: f32) -> String { let s = format!("{x:.5}"); let s = s.trim_end_matches('0').trim_end_matches('.'); if s.is_empty() || s == "-0" { "0".into() } else { s.into() } }

// ---- Unity

pub const UNITY_STANDARD: &str = "{fileID: 46, guid: 0000000000000000f000000000000000, type: 0}";
const URP_LIT: &str = "933532a4fcc9baf4fa0491de14d08ed7";
pub fn from_unity(text: &str) -> Result<Mat, String> {
    if !text.contains("\nMaterial:") && !text.starts_with("Material:") { return Err("not a Unity material".into()); }
    let mut m = Mat { rough: 0.5, ..Default::default() };
    let (mut tex, mut fl, mut co): (Vec<(String, String, [f32; 4])>, Vec<(String, f32)>, Vec<(String, Vec<f32>)>) = Default::default();
    let (mut part, mut shader) = ("", String::new());
    let mut lines = text.lines().peekable();
    // a newer pipeline keeps a second document beside the material; only the material counts
    let mut inside = false;
    // Unity 5 before 5.6 names each entry under `first` and gives it under `second`
    let (mut first, mut named) = (false, "");
    while let Some(l) = lines.next() {
        if l.starts_with("--- ") { inside = false; }
        if l.trim_end() == "Material:" { inside = true; }
        if !inside { continue; }
        let t = l.trim();
        let (k, v) = t.split_once(':').unwrap_or((t, ""));
        let v = v.trim();
        match k {
            "m_Name" => m.name = v.trim_matches(['"', '\'']).into(),
            "m_Shader" => shader = v.into(),
            "m_TexEnvs" | "m_Ints" | "m_Floats" | "m_Colors" => part = k,
            "m_Texture" => if let (Some(x), Some(g)) = (tex.last_mut(), guid(v)) { x.1 = g; },
            "m_Scale" | "m_Offset" => if let (Some(x), [a, b, ..]) = (tex.last_mut(), &nums(&unkey(v))[..]) { let o = if k == "m_Scale" { 0 } else { 2 }; x.2[o] = *a; x.2[o + 1] = *b; },
            "first" | "- first" => first = true,
            "name" if first => { (first, named) = (false, v); if part == "m_TexEnvs" { tex.push((v.into(), String::new(), [1.0, 1.0, 0.0, 0.0])); } }
            "second" if !v.is_empty() => match (part, std::mem::take(&mut named)) {
                (_, "") => {}
                ("m_Floats" | "m_Ints", p) => if let Some(x) = nums(v).first() { fl.push((p.into(), *x)); },
                ("m_Colors", p) => co.push((p.into(), nums(&unkey(v)))),
                _ => {}
            },
            _ => if let Some(p) = k.strip_prefix("- ") { match part {
                "m_TexEnvs" => tex.push((p.into(), String::new(), [1.0, 1.0, 0.0, 0.0])),
                "m_Floats" | "m_Ints" => if let Some(x) = nums(v).first() { fl.push((p.into(), *x)); },
                "m_Colors" => co.push((p.into(), nums(&unkey(v)))),
                _ => {}
            } },
        }
    }
    let g = |k: &[&str]| k.iter().find_map(|k| fl.iter().find(|f| f.0 == *k).map(|f| f.1));
    let t = |k: &[&str]| k.iter().find_map(|k| tex.iter().find(|f| f.0 == *k && !f.1.is_empty()));
    let c = |k: &[&str]| k.iter().find_map(|k| co.iter().find(|f| f.0 == *k && f.1.len() >= 4).map(|f| &f.1));
    let name = |x: &(String, String, [f32; 4])| format!("guid:{}", x.1);
    let urp = guid(&shader).is_some_and(|g| g == URP_LIT);
    let known = urp || shader.contains("0000000000000000f000000000000000");
    if !known { m.shader = Some(guid(&shader).map(|g| format!("guid:{g}")).unwrap_or_else(|| "its own".into())); }
    let colour = |x: &(String, String, [f32; 4])| { let k = x.0.to_ascii_lowercase(); !x.1.is_empty() && ["albedo", "base", "main", "diffuse", "colormap", "texture_map", "leaf_texture", "trunk_texture", "texture_side"].iter().any(|w| k.contains(w)) && !["mask", "normal", "bump"].iter().any(|w| k.contains(w)) };
    let turned = |x: &(String, String, [f32; 4])| [x.2[0], x.2[1], x.2[2], 1.0 - x.2[1] - x.2[3]];
    let base = if urp { t(&["_BaseMap", "_MainTex"]) } else { t(&["_MainTex", "_BaseMap", "_BaseColorMap", "_Albedo", "_Albedo_Map", "_Texture", "_Base_Texture"]) }
        .or_else(|| if known { None } else { tex.iter().find(|x| colour(x)) });
    if let Some(x) = base {
        m.base_tex = Some(name(x));
        m.uv = turned(x);
        if !known { m.others = tex.iter().filter(|y| y.1 != x.1 && colour(y)).map(|y| (name(y), turned(y))).collect(); }
    }
    if let Some(v) = if urp { c(&["_BaseColor", "_Color"]) } else { c(&["_Color", "_BaseColor", "_Color_Tint"]) } { m.base.copy_from_slice(&v[..4]); }
    m.normal = t(&["_BumpMap", "_NormalMap", "_Normal_Map"]).map(name);
    m.bump = g(&["_BumpScale", "_NormalScale"]).unwrap_or(1.0);
    m.metal = g(&["_Metallic"]).unwrap_or(0.0);
    m.rough = 1.0 - g(if urp { &["_Smoothness", "_Glossiness"] } else { &["_Glossiness", "_Smoothness"] }).unwrap_or(0.5).clamp(0.0, 1.0);
    if let Some(x) = t(&["_MetallicGlossMap"]) {
        let scale = if urp { 1.0 - m.rough } else { g(&["_GlossMapScale"]).unwrap_or(1.0) };
        m.metal = 1.0;
        m.metal_tex = Some(Slot { tex: name(x), ch: 0, inv: false });
        if g(&["_SmoothnessTextureChannel"]).unwrap_or(0.0) < 0.5 { m.rough_tex = Some(Slot { tex: name(x), ch: 3, inv: true }); }
        m.rough = if scale > 0.99 { 1.0 } else { 1.0 - scale };
        // a smoothness map scaled down is not a roughness map scaled down
        if scale <= 0.99 && m.rough_tex.is_some() { m.rough = 1.0; m.left.push(format!("smoothness map scaled by {scale}")); }
    }
    if let (Some(b), true) = (&m.base_tex, g(&["_SmoothnessTextureChannel"]).unwrap_or(0.0) > 0.5) { m.rough = 1.0; m.rough_tex = Some(Slot { tex: b.clone(), ch: 3, inv: true }); }
    m.occ_tex = t(&["_OcclusionMap"]).map(|x| Slot { tex: name(x), ch: 1, inv: false });
    let off = g(&["_Enable_Emission"]) == Some(0.0);
    let on = !off && g(&["_EmissionEnabled"]).is_some_and(|x| x > 0.5) || text.contains("_EMISSION") || (!known && !off);
    if let Some(e) = c(&["_EmissionColor", "_Emission_Color"]).filter(|_| on) {
        let top = e[..3].iter().copied().fold(0.0, f32::max);
        m.power = top.max(1.0);
        for i in 0..3 { m.emit[i] = e[i] / m.power; }
        m.emit_tex = t(&["_EmissionMap", "_Emission_Map"]).filter(|_| top > 0.0).map(name);
    }
    m.two = g(&["_Cull", "_CullMode"]) == Some(0.0) || g(&["_DoubleSidedEnable"]) == Some(1.0);
    let cut = g(&["_Cutoff", "_AlphaCutoff"]).unwrap_or(0.5);
    m.alpha = match (g(&["_Surface", "_SurfaceType"]), g(&["_Mode"])) {
        (Some(s), _) if s > 0.5 => if g(&["_Blend"]) == Some(2.0) { Alpha::Add } else { Alpha::Blend },
        _ if g(&["_AlphaClip", "_AlphaCutoffEnable"]).is_some_and(|x| x > 0.5) => Alpha::Cut(cut),
        (None, Some(x)) if x == 1.0 => Alpha::Cut(cut),
        (None, Some(x)) if x >= 2.0 => Alpha::Blend,
        _ => Alpha::Solid,
    };
    // a tint no one could see is a setting left over, unless a known shader blends with it
    if m.base[3] <= 0.0 && (!known || !matches!(m.alpha, Alpha::Blend | Alpha::Add)) { m.base[3] = 1.0; }
    // a shader that colours skin or hair from a mask leaves those parts of the picture white
    if !known {
        let bare = |k: &str| k.to_ascii_lowercase().replace('_', "");
        for x in tex.iter().filter(|x| !x.1.is_empty()) {
            let k = bare(&x.0);
            let Some(w) = k.strip_suffix("masktexture").or_else(|| k.strip_suffix("mask")).filter(|w| !w.is_empty() && !["emis", "emit", "glow", "light", "alpha", "detail", "clip", "coat", "stencil"].iter().any(|n| w.contains(n))) else { continue };
            let Some(c) = co.iter().find(|c| c.1.len() >= 3 && ["color", "colour", "tint"].iter().any(|e| bare(&c.0) == format!("{w}{e}"))) else { continue };
            let much = fl.iter().find(|f| bare(&f.0) == format!("{w}amount")).map_or(1.0, |f| f.1.clamp(0.0, 1.0));
            if much > 0.0 { m.masks.push((name(x), [c.1[0], c.1[1], c.1[2], much])); }
        }
    }
    for x in &tex { if !x.1.is_empty() && !matches!(x.0.as_str(), "_MainTex" | "_BaseMap" | "_BumpMap" | "_MetallicGlossMap" | "_OcclusionMap" | "_EmissionMap") && ![&m.base_tex, &m.normal, &m.emit_tex].iter().any(|u| u.as_deref() == Some(&name(x))) { m.left.push(x.0.clone()); } }
    Ok(m)
}
/// `{r: 1, g: 0.5}` without its letters, so an `e` in a key is not read as part of a number.
fn unkey(v: &str) -> String { v.split(',').map(|p| p.split_once(':').map_or(p, |x| x.1)).collect::<Vec<_>>().join(",") }
pub fn guid(v: &str) -> Option<String> {
    let g = v.split_once("guid:")?.1.trim_start();
    let g: String = g.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
    (g.len() == 32).then(|| g.to_ascii_lowercase())
}
/// For the built-in pipeline. `at` gives the guid of a texture. Metal and roughness must already be one picture: metal in red, smoothness in alpha.
pub fn to_unity(m: &Mat, at: &dyn Fn(&str) -> Option<String>) -> String {
    let uv = format!("        m_Scale: {{x: {}, y: {}}}\n        m_Offset: {{x: {}, y: {}}}\n", fl(m.uv[0]), fl(m.uv[1]), fl(m.uv[2]), fl(1.0 - m.uv[1] - m.uv[3]));
    let mut keys = Vec::new();
    let mut tex = String::new();
    let mut put = |k: &str, t: Option<&str>| {
        let g = t.and_then(at);
        tex += &format!("    - {k}:\n        m_Texture: {}\n{uv}", g.as_ref().map_or("{fileID: 0}".into(), |g| format!("{{fileID: 2800000, guid: {g}, type: 3}}")));
        g.is_some()
    };
    let gloss = m.metal_tex.as_ref().or(m.rough_tex.as_ref()).map(|s| s.tex.as_str());
    if put("_BumpMap", m.normal.as_deref()) { keys.push("_NORMALMAP"); }
    let glow = m.emit != [0.0; 3];
    put("_EmissionMap", m.emit_tex.as_deref().filter(|_| glow));
    put("_MainTex", m.base_tex.as_deref());
    if put("_MetallicGlossMap", gloss) { keys.push("_METALLICGLOSSMAP"); }
    put("_OcclusionMap", m.occ_tex.as_ref().map(|s| s.tex.as_str()));
    if glow { keys.push("_EMISSION"); }
    let (mode, cut, queue, src, dst, z, kind) = match m.alpha {
        Alpha::Solid => (0, 0.5, -1, 1, 0, 1, ""),
        Alpha::Cut(c) => { keys.push("_ALPHATEST_ON"); (1, c, 2450, 1, 0, 1, "TransparentCutout") }
        Alpha::Add => { keys.push("_ALPHABLEND_ON"); (2, 0.5, 3000, 5, 1, 0, "Transparent") }
        Alpha::Blend => { keys.push("_ALPHAPREMULTIPLY_ON"); (3, 0.5, 3000, 1, 10, 0, "Transparent") }
    };
    keys.sort();
    let name = m.name.replace(['\n', ':', '"', '\''], "_");
    let map = if kind.is_empty() { "  stringTagMap: {}\n".into() } else { format!("  stringTagMap:\n    RenderType: {kind}\n") };
    let f = [("_BumpScale", m.bump), ("_Cutoff", cut), ("_DstBlend", dst as f32), ("_GlossMapScale", 1.0), ("_Glossiness", 1.0 - m.rough), ("_Metallic", m.metal), ("_Mode", mode as f32), ("_OcclusionStrength", 1.0), ("_SrcBlend", src as f32), ("_ZWrite", z as f32)];
    let f: String = f.iter().map(|(k, v)| format!("    - {k}: {}\n", fl(*v))).collect();
    let e = m.emit.map(|x| fl(x * m.power));
    format!("%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!21 &2100000\nMaterial:\n  serializedVersion: 6\n  m_ObjectHideFlags: 0\n  m_Name: {name}\n  m_Shader: {UNITY_STANDARD}\n  m_ShaderKeywords: {}\n  m_LightmapFlags: {}\n  m_EnableInstancingVariants: 0\n  m_DoubleSidedGI: 0\n  m_CustomRenderQueue: {queue}\n{map}  disabledShaderPasses: []\n  m_SavedProperties:\n    serializedVersion: 3\n    m_TexEnvs:\n{tex}    m_Floats:\n{f}    m_Colors:\n    - _Color: {{r: {}, g: {}, b: {}, a: {}}}\n    - _EmissionColor: {{r: {}, g: {}, b: {}, a: 1}}\n",
        keys.join(" "), if glow { 1 } else { 4 }, fl(m.base[0]), fl(m.base[1]), fl(m.base[2]), fl(m.base[3]), e[0], e[1], e[2])
}

// ---- glTF

/// Every material of a glTF file. An embedded picture is named `image:` and its number.
pub fn from_gltf(j: &Json) -> Vec<Mat> {
    let srgb = |x: f64| { let x = x as f32; if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 } };
    let image = |t: Option<&Json>| -> Option<String> {
        let i = j.list("textures").get(t?.index("index")?)?.index("source")?;
        match j.list("images").get(i)?.get("uri").and_then(|u| u.str()) { Some(u) if !u.starts_with("data:") => Some(u.into()), _ => Some(format!("image:{i}")) }
    };
    j.list("materials").iter().enumerate().map(|(i, x)| {
        let mut m = Mat { name: x.get("name").and_then(|n| n.str()).map(String::from).unwrap_or(format!("Material_{i}")), metal: 1.0, ..Default::default() };
        let n = |o: Option<&Json>, d: f32| o.and_then(|v| v.num()).map_or(d, |v| v as f32);
        if let Some(p) = x.get("pbrMetallicRoughness") {
            for (k, c) in p.list("baseColorFactor").iter().take(4).enumerate() { if let Some(c) = c.num() { m.base[k] = if k < 3 { srgb(c) } else { c as f32 }; } }
            m.base_tex = image(p.get("baseColorTexture"));
            (m.metal, m.rough) = (n(p.get("metallicFactor"), 1.0), n(p.get("roughnessFactor"), 1.0));
            if let Some(t) = image(p.get("metallicRoughnessTexture")) { m.metal_tex = Some(Slot { tex: t.clone(), ch: 2, inv: false }); m.rough_tex = Some(Slot { tex: t, ch: 1, inv: false }); }
            if let Some(t) = p.get("baseColorTexture").and_then(|t| t.get("extensions")?.get("KHR_texture_transform")) {
                for (k, v) in t.list("scale").iter().take(2).enumerate() { m.uv[k] = n(Some(v), 1.0); }
                for (k, v) in t.list("offset").iter().take(2).enumerate() { m.uv[2 + k] = n(Some(v), 0.0); }
            }
        }
        m.normal = image(x.get("normalTexture"));
        m.bump = n(x.get("normalTexture").and_then(|t| t.get("scale")), 1.0);
        m.occ_tex = image(x.get("occlusionTexture")).map(|tex| Slot { tex, ch: 0, inv: false });
        for (k, c) in x.list("emissiveFactor").iter().take(3).enumerate() { m.emit[k] = srgb(c.num().unwrap_or(0.0)); }
        m.emit_tex = image(x.get("emissiveTexture"));
        let ext = |k: &str| x.get("extensions").and_then(|e| e.get(k));
        m.power = n(ext("KHR_materials_emissive_strength").and_then(|e| e.get("emissiveStrength")), 1.0);
        m.unlit = ext("KHR_materials_unlit").is_some();
        m.two = matches!(x.get("doubleSided"), Some(Json::Bool(true)));
        m.alpha = match x.get("alphaMode").and_then(|a| a.str()) { Some("MASK") => Alpha::Cut(n(x.get("alphaCutoff"), 0.5)), Some("BLEND") => Alpha::Blend, _ => Alpha::Solid };
        m
    }).collect()
}

impl Mat {
    /// A shader changed for another keeps the pictures of the one before: its colour picture is the first that is there.
    pub fn settle(&mut self, there: impl Fn(&str) -> bool) {
        let others = std::mem::take(&mut self.others);
        if self.base_tex.as_deref().is_some_and(|t| !there(t)) { if let Some((t, uv)) = others.into_iter().find(|o| there(&o.0)) { self.base_tex = Some(t); self.uv = uv; } }
    }
    /// Every texture it uses, and what for.
    pub fn textures(&self) -> Vec<(&'static str, &str)> {
        [("colour", self.base_tex.as_deref()), ("normal", self.normal.as_deref()), ("metal", self.metal_tex.as_ref().map(|s| s.tex.as_str())), ("roughness", self.rough_tex.as_ref().map(|s| s.tex.as_str())),
            ("occlusion", self.occ_tex.as_ref().map(|s| s.tex.as_str())), ("emission", self.emit_tex.as_deref())].into_iter().filter_map(|(k, v)| Some((k, v?))).collect()
    }
    pub fn tags(&self) -> Vec<&'static str> {
        let mut t = Vec::new();
        let mut put = |on: bool, w: &'static str| if on { t.push(w) };
        let blend = matches!(self.alpha, Alpha::Blend | Alpha::Add);
        put(blend && self.rough < 0.4 && !self.unlit, "glass");
        put(blend, "see-through");
        put(matches!(self.alpha, Alpha::Cut(_)), "cutout");
        put(self.emit != [0.0; 3] && self.power > 0.0, "glowing");
        put(self.unlit, "unlit");
        put(self.two, "double-sided");
        put(self.base_tex.is_none(), "untextured");
        put(self.uv[0] > 1.5 || self.uv[1] > 1.5, "repeated");
        put(self.shader.is_some(), "custom-shader");
        t
    }
    pub fn text(&self) -> String {
        let mut v = vec![self.textures().iter().map(|(k, t)| format!("{k} {}", t.rsplit('/').next().unwrap_or(t))).collect::<Vec<_>>().join(", ")];
        if self.base != [1.0; 4] { v.push(format!("tint #{:02x}{:02x}{:02x}, alpha {}", (self.base[0] * 255.0) as u8, (self.base[1] * 255.0) as u8, (self.base[2] * 255.0) as u8, fl(self.base[3]))); }
        v.push(format!("metal {}, roughness {}", fl(self.metal), fl(self.rough)));
        if self.uv != [1.0, 1.0, 0.0, 0.0] { v.push(format!("repeats {}x{}", fl(self.uv[0]), fl(self.uv[1]))); }
        if let Some(s) = &self.shader { v.push(format!("custom shader {}", s.rsplit('/').next().unwrap_or(s))); }
        v.retain(|s| !s.is_empty());
        v.join("; ")
    }
    pub fn json(&self) -> String {
        let s = |o: &Option<String>| o.as_ref().map_or("null".into(), |t| json_str(t));
        let c = |o: &Option<Slot>| o.as_ref().map_or("null".into(), |t| format!("{{\"texture\":{},\"channel\":{},\"inverted\":{}}}", json_str(&t.tex), json_str(["r", "g", "b", "a", "grey"][t.ch.min(4) as usize]), t.inv));
        let (a, cut) = match self.alpha { Alpha::Solid => ("solid", 0.0), Alpha::Cut(c) => ("cutout", c), Alpha::Blend => ("blend", 0.0), Alpha::Add => ("add", 0.0) };
        format!("{{\"name\":{},\"color\":[{}],\"color_texture\":{},\"normal_texture\":{},\"normal_scale\":{},\"metal\":{},\"metal_texture\":{},\"roughness\":{},\"roughness_texture\":{},\"occlusion_texture\":{},\"emission\":[{}],\"emission_power\":{},\"emission_texture\":{},\"alpha\":\"{a}\",\"cutoff\":{},\"two_sided\":{},\"unlit\":{},\"uv\":[{}],\"shader\":{},\"not_carried\":[{}]}}",
            json_str(&self.name), self.base.map(fl).join(","), s(&self.base_tex), s(&self.normal), fl(self.bump), fl(self.metal), c(&self.metal_tex), fl(self.rough), c(&self.rough_tex), c(&self.occ_tex), self.emit.map(fl).join(","), fl(self.power), s(&self.emit_tex),
            fl(cut), self.two, self.unlit, self.uv.map(fl).join(","), self.shader.as_ref().map_or("null".into(), |x| json_str(x)), self.left.iter().map(|x| json_str(x)).collect::<Vec<_>>().join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub const GD: &str = "[gd_resource type=\"StandardMaterial3D\" load_steps=3 format=3]\n\n[ext_resource type=\"Texture2D\" path=\"res://T/a.png\" id=\"1_x\"]\n[ext_resource type=\"Texture2D\" path=\"res://T/n.png\" id=\"2_x\"]\n\n[resource]\nresource_name = \"Wall\"\ntransparency = 2\nalpha_scissor_threshold = 0.4\ncull_mode = 2\nalbedo_color = Color(0.5, 0.25, 1, 1)\nalbedo_texture = ExtResource(\"1_x\")\nmetallic = 0.25\nroughness = 0.8\nroughness_texture = ExtResource(\"1_x\")\nroughness_texture_channel = 1\nemission_enabled = true\nemission = Color(1, 0.5, 0, 1)\nemission_energy_multiplier = 2.5\nnormal_enabled = true\nnormal_scale = 0.5\nnormal_texture = ExtResource(\"2_x\")\nuv1_scale = Vector3(4, 2, 1)\nrim = 0.3\n";
    #[test]
    fn godot_is_read_and_written() {
        let m = from_godot(GD).unwrap();
        assert_eq!((m.name.as_str(), m.alpha, m.two, m.base, m.metal, m.rough, m.bump, m.power), ("Wall", Alpha::Cut(0.4), true, [0.5, 0.25, 1.0, 1.0], 0.25, 0.8, 0.5, 2.5));
        assert_eq!((m.emit, m.uv, &m.left[..]), ([1.0, 0.5, 0.0], [4.0, 2.0, 0.0, 0.0], &["rim".to_string()][..]));
        assert_eq!(m.textures(), [("colour", "res://T/a.png"), ("normal", "res://T/n.png"), ("roughness", "res://T/a.png")]);
        assert_eq!(m.rough_tex.as_ref().unwrap().ch, 1);
        assert_eq!(m.tags(), ["cutout", "glowing", "double-sided", "repeated"]);
        let o = to_godot(&m, &|t| Some(t.replace("T/", "X/")));
        for l in ["path=\"res://X/a.png\"", "transparency = 2", "alpha_scissor_threshold = 0.4", "albedo_color = Color(0.5, 0.25, 1, 1)", "roughness_texture_channel = 1", "normal_scale = 0.5", "uv1_scale = Vector3(4, 2, 1)", "emission_energy_multiplier = 2.5", "cull_mode = 2"] { assert!(o.contains(l), "{l}\n{o}"); }
        assert_eq!(from_godot("[gd_resource type=\"Skin\" format=3]\n[resource]\n").unwrap_err(), "Skin");
        let s = from_godot("[gd_resource type=\"ShaderMaterial\" format=3]\n[ext_resource type=\"Shader\" path=\"res://s.gdshader\" id=\"1\"]\n[ext_resource type=\"Texture2D\" path=\"res://b.png\" id=\"2\"]\n[resource]\nshader = ExtResource(\"1\")\nshader_parameter/Main_Texture = ExtResource(\"2\")\nshader_parameter/Smoothness = 0.25\nshader_parameter/Wind = 3.0\n").unwrap();
        assert_eq!((s.base_tex.as_deref(), s.rough, s.shader.as_deref(), &s.left[..]), (Some("res://b.png"), 0.75, Some("res://s.gdshader"), &["Wind".to_string()][..]));
    }
    #[test]
    fn a_shader_of_one_picture_is_that_colour() {
        let s = |l: &[&str]| shader_picture(&format!("[gd_resource type=\"VisualShader\" format=3]\n{}", l.iter().enumerate().map(|(k, p)| format!("[ext_resource type=\"Texture2D\" path=\"res://{p}\" id=\"{k}\"]\n")).collect::<String>()));
        assert_eq!(s(&["bark.png", "bark.png"]).as_deref(), Some("res://bark.png"));
        assert_eq!(s(&["bark.png", "bark_normal.png"]).as_deref(), Some("res://bark.png"));
        assert_eq!(s(&["bark.png", "leaf.png"]), None);
        // one named as a colour is picked as well as one named as nothing
        assert_eq!(s(&["bark_albedo.png", "bark_normal.png", "bark_mask.png"]).as_deref(), Some("res://bark_albedo.png"));
        assert_eq!(s(&["bark_albedo.png", "bark_roughness.png"]).as_deref(), Some("res://bark_albedo.png"));
        assert_eq!(s(&[]), None);
    }
    pub const U: &str = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!21 &2100000\nMaterial:\n  serializedVersion: 6\n  m_Name: Crate\n  m_Shader: {fileID: 46, guid: 0000000000000000f000000000000000, type: 0}\n  m_ShaderKeywords: _EMISSION _NORMALMAP\n  m_SavedProperties:\n    serializedVersion: 3\n    m_TexEnvs:\n    - _BumpMap:\n        m_Texture: {fileID: 2800000, guid: 11111111111111111111111111111111, type: 3}\n        m_Scale: {x: 1, y: 1}\n        m_Offset: {x: 0, y: 0}\n    - _MainTex:\n        m_Texture: {fileID: 2800000, guid: 22222222222222222222222222222222, type: 3}\n        m_Scale: {x: 2, y: 4}\n        m_Offset: {x: 0.5, y: 0.25}\n    - _MetallicGlossMap:\n        m_Texture: {fileID: 2800000, guid: 33333333333333333333333333333333, type: 3}\n        m_Scale: {x: 1, y: 1}\n        m_Offset: {x: 0, y: 0}\n    - _DetailMask:\n        m_Texture: {fileID: 0}\n    m_Floats:\n    - _BumpScale: 0.7\n    - _Cutoff: 0.3\n    - _Glossiness: 0.4\n    - _Mode: 1\n    m_Colors:\n    - _Color: {r: 1, g: 0.5, b: 0.25, a: 1}\n    - _EmissionColor: {r: 4, g: 2, b: 0, a: 1}\n";
    #[test]
    fn a_normal_map_is_never_taken_for_the_colour() {
        let own = U.replace("{fileID: 46, guid: 0000000000000000f000000000000000, type: 0}", "{fileID: 4800000, guid: abcdefabcdefabcdefabcdefabcdefab, type: 3}").replace("- _BumpMap:", "- _Triplanar_Normal_Texture_Side:").replace("- _MainTex:", "- _Triplanar_Texture_Side:");
        let g = |c: char| format!("guid:{}", c.to_string().repeat(32));
        assert_eq!(from_unity(&own).unwrap().base_tex, Some(g('2')));
    }
    #[test]
    fn a_tint_no_one_could_see_is_ignored() {
        let own = U.replace("{fileID: 46, guid: 0000000000000000f000000000000000, type: 0}", "{fileID: 4800000, guid: abcdefabcdefabcdefabcdefabcdefab, type: 3}").replace("_Color: {r: 1, g: 0.5, b: 0.25, a: 1}", "_Color: {r: 1, g: 1, b: 1, a: 0}");
        assert_eq!(from_unity(&own).unwrap().base, [1.0; 4]);
        // a known shader that blends keeps it
        let blend = U.replace("- _Mode: 1", "- _Mode: 3").replace("a: 1}\n    - _EmissionColor", "a: 0}\n    - _EmissionColor");
        assert_eq!(from_unity(&blend).unwrap().base[3], 0.0);
    }
    #[test]
    fn unity_is_read_and_written() {
        let m = from_unity(U).unwrap();
        let g = |c: char| format!("guid:{}", c.to_string().repeat(32));
        assert_eq!((m.base_tex.clone(), m.normal.clone(), m.bump, m.alpha), (Some(g('2')), Some(g('1')), 0.7, Alpha::Cut(0.3)));
        assert_eq!((m.emit, m.power, m.base), ([1.0, 0.5, 0.0], 4.0, [1.0, 0.5, 0.25, 1.0]));
        // Unity's offset starts at the bottom of the picture
        assert_eq!(m.uv, [2.0, 4.0, 0.5, 1.0 - 4.0 - 0.25]);
        assert_eq!(m.rough_tex, Some(Slot { tex: g('3'), ch: 3, inv: true }));
        // written and read again it says the same, whichever way round
        let again = from_unity(&to_unity(&m, &|t| t.strip_prefix("guid:").map(String::from))).unwrap();
        assert_eq!((again.base, again.base_tex, again.normal, again.uv, again.alpha, again.emit, again.power, again.bump, again.rough_tex), (m.base, m.base_tex, m.normal, m.uv, m.alpha, m.emit, m.power, m.bump, m.rough_tex));
        assert!(from_unity(&U.replace("{fileID: 46, guid: 0000000000000000f000000000000000, type: 0}", "{fileID: 4800000, guid: abcdefabcdefabcdefabcdefabcdefab, type: 3}")).unwrap().shader.is_some());
        assert!(from_unity("--- !u!1 &1\nGameObject:\n  m_Name: x\n").is_err());
    }
    #[test]
    fn unity_s_older_layout_says_the_same() {
        // as 5.0 to 5.3 wrote it, `data:` for each, and as 5.4 and 5.5 did, a list of pairs
        for (item, first, second) in [("      data:\n", "        first:\n          name: ", "        second:"), ("", "    - first:\n        name: ", "      second:")] {
            let (mut old, mut name) = (String::new(), None::<String>);
            // the same material, each entry laid out the old way
            for l in U.lines() {
                if let Some(e) = l.strip_prefix("    - ") {
                    let (k, v) = e.split_once(':').unwrap();
                    name = Some(k.into());
                    old += &format!("{item}{first}{k}\n{second}{v}\n");
                } else if l.starts_with("        m_") && name.is_some() { old += &format!("  {l}\n"); } else { old += &format!("{l}\n"); }
            }
            assert!(old.contains("name: _MainTex") && !old.contains("- _MainTex"), "{old}");
            let (new, was) = (from_unity(U).unwrap(), from_unity(&old).unwrap());
            assert_eq!(was.json(), new.json(), "{old}");
            assert_eq!((was.name.as_str(), was.base, was.uv, was.bump, was.alpha), ("Crate", [1.0, 0.5, 0.25, 1.0], new.uv, 0.7, Alpha::Cut(0.3)));
        }
        // a short number, as those wrote it
        let short = "Material:\n  m_Name: Grey\n  m_SavedProperties:\n    m_Colors:\n      data:\n        first:\n          name: _Color\n        second: {r: .498039216, g: .498039216, b: .498039216, a: .286274523}\n";
        assert!((from_unity(short).unwrap().base[0] - 0.498).abs() < 0.001);
    }
    #[test]
    fn gltf_colours_are_made_srgb() {
        let j = Json::parse(br#"{"images":[{"uri":"a.png"},{"bufferView":0}],"textures":[{"source":0},{"source":1}],"materials":[{"name":"M","doubleSided":true,"alphaMode":"MASK","alphaCutoff":0.2,"emissiveFactor":[1,0,0],"normalTexture":{"index":1},"pbrMetallicRoughness":{"baseColorFactor":[0.2158605,1,0,1],"metallicFactor":0.5,"roughnessFactor":0.25,"baseColorTexture":{"index":0},"metallicRoughnessTexture":{"index":0}}}]}"#).unwrap();
        let m = &from_gltf(&j)[0];
        assert!((m.base[0] - 0.502).abs() < 0.002 && m.base[2] == 0.0, "{:?}", m.base);
        assert_eq!((m.base_tex.as_deref(), m.normal.as_deref(), m.alpha, m.two, m.metal, m.rough), (Some("a.png"), Some("image:1"), Alpha::Cut(0.2), true, 0.5, 0.25));
        assert_eq!((m.metal_tex.as_ref().unwrap().ch, m.rough_tex.as_ref().unwrap().ch), (2, 1));
    }
    #[test]
    fn damage_is_not_a_panic() {
        for t in [GD, U] { for i in 0..t.len() { if t.is_char_boundary(i) { let _ = (from_godot(&t[..i]), from_unity(&t[..i])); } } }
    }
}
