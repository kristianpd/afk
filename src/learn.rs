//! What a Unity package knows that the models taken out of it do not: which picture each one wears. Nothing is unpacked; what is learnt is kept as a list like those packs ship (see facts::worn).
use crate::facts::mat;
use crate::migrate::Gz;
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};

const TEXT: u64 = 8 << 20;
const FILES: usize = 1 << 20;

struct Paint { name: String, pic: Option<String>, base: Option<[f32; 4]> }
/// What one prefab draws: the model, the mesh in it, and its materials in order.
struct Draw { model: String, mesh: String, mats: Vec<String> }

/// Reads a package and gives its list.
pub fn list(p: &Path) -> Result<String, String> {
    let io = |e: std::io::Error| format!("{}: {e}", p.display());
    let damaged = || format!("{}: the package is damaged", p.display());
    let mut z = Gz::open(p)?;
    let (mut names, mut paints, mut draws): (HashMap<String, String>, HashMap<String, Paint>, HashMap<String, Vec<Draw>>) = Default::default();
    let (mut h, mut buf, mut total, mut count) = ([0u8; 512], vec![0u8; 1 << 16], 0u64, 0usize);
    loop {
        match z.read_exact(&mut h) { Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break, r => r.map_err(io)? }
        if h.iter().all(|b| *b == 0) { break; }
        let name = String::from_utf8_lossy(h[..100].split(|b| *b == 0).next().unwrap_or(b"")).into_owned();
        let size = h[124..136].iter().filter(|b| b.is_ascii_digit()).try_fold(0u64, |n, b| n.checked_mul(8)?.checked_add((*b - b'0') as u64)).ok_or_else(damaged)?;
        total = total.saturating_add(size);
        count += 1;
        if total > 64 << 30 || count > FILES * 4 { return Err(format!("{}: too large", p.display())); }
        let parts: Vec<&str> = name.split('/').filter(|x| !x.is_empty() && *x != ".").collect();
        let of = match parts[..] { [g, k] if matches!(h[156], 0 | b'0') && g.len() == 32 && g.bytes().all(|b| b.is_ascii_hexdigit()) => Some((g.to_ascii_lowercase(), k)), _ => None };
        let keep = match &of { Some((_, "pathname")) => size.min(4096), Some((_, "asset")) if size <= TEXT => size, _ => 0 };
        let (mut held, mut left) = (Vec::new(), size);
        while left > 0 {
            let n = left.min(buf.len() as u64) as usize;
            z.read_exact(&mut buf[..n]).map_err(io)?;
            // models and pictures are passed over
            if (held.len() as u64) < keep && (!held.is_empty() || of.as_ref().is_some_and(|o| o.1 == "pathname") || buf.starts_with(b"%YAML")) { held.extend(&buf[..n]); }
            left -= n as u64;
        }
        z.read_exact(&mut buf[..((512 - size % 512) % 512) as usize]).map_err(io)?;
        let Some((g, k)) = of.filter(|_| !held.is_empty() && names.len() < FILES) else { continue };
        let t = String::from_utf8_lossy(&held);
        if k == "pathname" { names.insert(g, t.lines().next().unwrap_or("").to_string()); continue; }
        if let Ok(m) = mat::from_unity(&t) {
            paints.insert(g, Paint { name: m.name, pic: m.base_tex.and_then(|t| t.strip_prefix("guid:").map(String::from)), base: (m.shader.is_none() || m.base[..3] != [1.0; 3]).then_some(m.base) });
            continue;
        }
        let d = drawn(&t);
        if !d.is_empty() && draws.len() < FILES { draws.insert(g, d); }
    }
    let file = |g: &str| names.get(g).map(|n| n.rsplit('/').next().unwrap_or(n).to_string());
    let stem = |n: &str| n.rsplit_once('.').map_or(n, |x| x.0).to_string();
    // the models of each prefab, a prefab of the model's own name first, then in order of path
    let mut by: BTreeMap<String, Vec<(bool, String, Vec<String>)>> = BTreeMap::new();
    for (g, d) in draws {
        let Some(path) = names.get(&g).filter(|n| n.ends_with(".prefab")) else { continue };
        let mut of: BTreeMap<String, Vec<(String, Vec<String>)>> = BTreeMap::new();
        for x in d { let v = of.entry(x.model).or_default(); if !v.iter().any(|y| y.0 == x.mesh) { v.push((x.mesh, x.mats)); } }
        for (model, v) in of {
            let Some(f) = file(&model) else { continue };
            if !f.to_ascii_lowercase().ends_with(".fbx") { continue; }
            let m = stem(&f);
            // meshes of one model share its materials
            let mut all: Vec<String> = vec![];
            let one = v.len() == 1;
            for g in v.into_iter().flat_map(|x| x.1) { if one || !all.contains(&g) { all.push(g); } }
            by.entry(m.clone()).or_default().push((!stem(&file(&g).unwrap_or_default()).eq_ignore_ascii_case(&m), path.clone(), all));
        }
    }
    let mut out = String::new();
    let clean = |s: &str| s.chars().filter(|c| !c.is_control()).take(200).collect::<String>();
    for (m, mut v) in by {
        v.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        let Some(slots) = v.into_iter().map(|x| x.2).find(|s| s.iter().any(|g| paints.contains_key(g))) else { continue };
        out += &format!("Mesh Name: {}\n", clean(&m));
        for g in slots.iter().take(64) {
            let Some(p) = paints.get(g) else { out += "    Slot: - (No Texture)\n"; continue };
            match p.pic.as_deref().and_then(file) {
                Some(f) => out += &format!("    Slot: {}\n        Albedo: {} (-)\n", clean(&p.name).replace('(', " "), clean(&f).replace(" (", " ")),
                None => {
                    out += &format!("    Slot: {} (No Texture)\n", clean(&p.name).replace('(', " "));
                    if let Some([r, g, b, _]) = p.base { out += &format!("        Paint: {r:.3} {g:.3} {b:.3}\n"); }
                }
            }
        }
    }
    Ok(out)
}

/// What a prefab draws.
fn drawn(t: &str) -> Vec<Draw> {
    let id = |v: &str| v.split_once("fileID:").map(|x| x.1.trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect::<String>()).unwrap_or_default();
    let (mut mesh, mut mats, mut out): (HashMap<String, (String, String)>, Vec<(String, Vec<String>)>, Vec<Draw>) = Default::default();
    for doc in t.split("\n--- ").take(200_000) {
        let kind = doc.trim_start_matches("--- ").strip_prefix("!u!").map(|x| x.split(' ').next().unwrap_or("")).unwrap_or("");
        if !matches!(kind, "23" | "33" | "137" | "1001") { continue; }
        let (mut go, mut list, mut on, mut source, mut slot, mut who) = (String::new(), vec![], false, None, None, String::new());
        let mut changed: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut lines = doc.lines().map(str::trim);
        while let Some(l) = lines.next() {
            // what is long is broken over two lines
            let whole = if l.contains('{') && !l.contains('}') { format!("{l} {}", lines.next().unwrap_or("")) } else { l.to_string() };
            let (k, v) = whole.split_once(':').unwrap_or((&whole, ""));
            match k {
                "m_GameObject" => go = id(v),
                "m_Mesh" => if let Some(g) = mat::guid(v) { mesh.insert(go.clone(), (g, id(v))); },
                "m_SourcePrefab" | "m_ParentPrefab" => source = mat::guid(v),
                "m_Materials" => on = true,
                "- target" => { who = id(v); slot = None; }
                "propertyPath" => slot = v.trim().strip_prefix("m_Materials.Array.data[").and_then(|x| x.strip_suffix(']')).and_then(|x| x.parse::<usize>().ok()).filter(|i| *i < 64),
                "objectReference" => if let (Some(i), Some(g)) = (slot, mat::guid(v)) { let m = changed.entry(who.clone()).or_default(); if m.len() <= i { m.resize(i + 1, String::new()); } m[i] = g; },
                _ if on && k.starts_with("- {") => if list.len() < 64 { list.push(mat::guid(&whole).unwrap_or_default()); },
                _ => on = false,
            }
        }
        match kind {
            "23" => mats.push((go, list)),
            "137" => { if let Some((g, m)) = mesh.get(&go) { out.push(Draw { model: g.clone(), mesh: m.clone(), mats: list }); } }
            "1001" => if let Some(s) = source { for (who, mats) in changed { out.push(Draw { model: s.clone(), mesh: who, mats }); } },
            _ => {}
        }
    }
    for (go, m) in mats { if let Some((g, id)) = mesh.get(&go) { out.push(Draw { model: g.clone(), mesh: id.clone(), mats: m }); } }
    out
}

/// Where what was learnt of a pack is kept.
pub fn kept(pack: &str) -> PathBuf { crate::util::home().join("worn").join(pack) }

/// Learns a package as a pack's and forgets what was measured of its models without it. How many models it tells of.
pub fn learn(p: &Path, pack: &str) -> Result<usize, String> {
    if pack.is_empty() || pack.starts_with('.') || pack.contains(['/', '\\']) { return Err(format!("{pack}: not a pack's name")); }
    let t = list(p)?;
    let n = t.matches("Mesh Name: ").count();
    if n == 0 { return Ok(0); }
    let at = kept(pack).join("list.txt");
    let io = |e: std::io::Error| format!("{}: {e}", at.display());
    if std::fs::read_to_string(&at).is_ok_and(|o| o == t) { return Ok(n); }
    std::fs::create_dir_all(kept(pack)).map_err(io)?;
    crate::util::write_atomic(&at, t.as_bytes()).map_err(io)?;
    let f = crate::util::home().join("facts.tsv");
    if let Ok(old) = std::fs::read_to_string(&f) {
        let new: String = old.split_inclusive('\n').filter(|l| { let k = l.split('\t').next().unwrap_or(""); !(k.to_ascii_lowercase().ends_with(".fbx") && k.split('/').any(|x| x == pack)) }).collect();
        if new.len() != old.len() { crate::util::write_atomic(&f, new.as_bytes()).map_err(io)?; }
    }
    Ok(n)
}
