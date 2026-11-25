//! Lists packs ship beside their models that say which picture each mesh wears:
//!   Mesh Name: Barrel_01
//!       Slot: Pack_01_A (Pack_Texture_01_A)
//!           Albedo: Pack_Texture_01_A.png (_MainTex)
use super::mat::Alpha;
use super::solid::Solid;
use super::godot::Cache;
use std::collections::HashMap;
use std::io::BufRead;
use std::path::Path;

/// The names a slot's picture may go by, the surest first. None: it has no picture.
type Slot = Vec<String>;
/// The slots of each mesh by its name in lower case; a prefab's are those of its first mesh, where no mesh has its name.
pub type List = HashMap<String, Vec<Slot>>;

const MOST: usize = 4 << 20;
pub fn read(b: impl BufRead) -> List {
    let (mut out, mut prefab, mut mesh, mut slot): (List, String, Option<String>, bool) = (HashMap::new(), String::new(), None, false);
    let mut firsts: HashMap<String, String> = HashMap::new();
    for l in b.split(b'\n').take(MOST) {
        let Ok(l) = l else { break };
        if l.len() > 1000 { continue; }
        let l = String::from_utf8_lossy(&l);
        let l = l.trim();
        if let Some(n) = l.strip_prefix("Prefab Name:") { prefab = n.trim().to_lowercase(); mesh = None; slot = false; }
        else if let Some(n) = l.strip_prefix("Mesh Name:") {
            let n = n.trim().to_lowercase();
            slot = false;
            // the same mesh is in several prefabs, some painted otherwise: the first is the plain one
            mesh = (!n.is_empty() && out.len() < 200_000 && !out.contains_key(&n)).then(|| { out.insert(n.clone(), vec![]); n.clone() });
            if !prefab.is_empty() && !n.is_empty() { firsts.entry(prefab.clone()).or_insert(n); }
        }
        else if let Some(n) = l.strip_prefix("Slot:") {
            let (name, said) = n.trim().split_once('(').map_or((n.trim(), ""), |(a, b)| (a.trim(), b.trim_end_matches(')').trim()));
            let Some(v) = mesh.as_ref().and_then(|m| out.get_mut(m)).filter(|v| v.len() < 64) else { continue };
            slot = true;
            let low = said.to_lowercase();
            let mut s: Slot = vec![];
            if low.starts_with("no ") && low.contains("texture") { v.push(s); continue; }
            // what is in brackets is a picture unless it is a remark
            if !said.is_empty() && !said.contains(' ') { s.push(said.into()); }
            // a material is often named as its picture is; a single word is not enough to go by
            if crate::util::words(name).len() >= 3 { s.push(name.into()); }
            v.push(s);
        }
        else if slot {
            let Some((what, rest)) = l.split_once(": ") else { continue };
            let file = rest.split(" (").next().unwrap_or("").trim();
            if !matches!(what.to_ascii_lowercase().as_str(), "albedo" | "base" | "base map" | "basemap" | "_maintex" | "_basemap" | "_albedo_map" | "_texture_map" | "diffuse") || !file.contains('.') { continue; }
            if let Some(s) = mesh.as_ref().and_then(|m| out.get_mut(m)).and_then(|v| v.last_mut()) { if !s.iter().any(|x| x == file) { s.insert(0, file.into()); } }
        }
    }
    for (p, m) in firsts { if !out.contains_key(&p) { if let Some(v) = out.get(&m).cloned() { out.insert(p, v); } } }
    out
}

/// The list of the pack a model is in, from its folder or one above.
fn list(path: &Path, pack: &str, c: &Cache) -> Option<std::sync::Arc<List>> {
    for d in path.ancestors().skip(1).take(8) {
        if let Some(l) = c.worn(d, || {
            let f = crate::dir::list(d).into_iter().find(|f| { let n = f.name.to_string().to_lowercase(); n.ends_with(".txt") && n.contains("material") && n.contains("list") })?;
            Some(read(std::io::BufReader::new(std::io::Read::take(std::fs::File::open(d.join(&f.name)).ok()?, 1 << 27))))
        }) { return Some(l); }
        if d.file_name().is_some_and(|n| n.to_string_lossy() == *pack) { break; }
    }
    None
}

/// Gives the materials of a model whose pictures are not to be found the ones its pack's list says.
pub fn dress(s: &mut Solid, path: &Path, pack: &str, c: &Cache) {
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("fbx")) || s.mats.is_empty() { return; }
    let bare = |m: &super::mat::Mat| match m.base_tex.as_deref() {
        Some(t) => !t.starts_with("image:") && !t.starts_with("res://") && c.texture(pack, t).is_none(),
        None => true,
    };
    let which: Vec<usize> = (0..s.mats.len()).filter(|i| bare(&s.mats[*i])).collect();
    if which.is_empty() { return; }
    let Some(l) = list(path, pack, c) else { return };
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let Some(slots) = l.get(&stem) else { return };
    let found: Vec<Option<String>> = slots.iter().map(|s| s.iter().find(|n| c.texture(pack, n).is_some()).cloned()).collect();
    for i in which {
        // slot by slot where there are as many, else only where all of them wear one picture
        let t = if slots.len() == s.mats.len() { found[i].clone() } else if found.windows(2).all(|w| w[0] == w[1]) { found.first().cloned().flatten() } else { None };
        if let Some(t) = t { let m = &mut s.mats[i]; m.base_tex = Some(t); m.base = [1.0, 1.0, 1.0, m.base[3]]; if m.alpha == Alpha::Solid { m.base[3] = 1.0; } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const L: &str = "----\nFolder Name: Props\nPrefab Name: Barrel_A\n    Mesh Name: Barrel_01\n        Slot: Pack_01_A (Uses custom shader)\n            Albedo: Wood_01.png (_MainTex)\n            Normal: Wood_N.png (_N)\n        Slot: Glass (No Albedo Texture)\n\nPrefab Name: Barrel_B\n    Mesh Name: Barrel_01\n        Slot: Other\n            Albedo: Gold.png (_MainTex)\nPrefab Name: Crane\n  Mesh Name: Crane_Arm\n    Slot: Pack_Mat_02 (Pack_Texture_02)\n";
    #[test]
    fn lists_are_read() {
        let l = read(L.as_bytes());
        assert_eq!(l["barrel_01"], vec![vec!["Wood_01.png".to_string(), "Pack_01_A".into()], vec![]], "the first prefab's, and no picture where it says so");
        assert_eq!(l["crane"], vec![vec!["Pack_Texture_02".to_string(), "Pack_Mat_02".into()]], "a prefab wears what its mesh does");
        assert_eq!(l["barrel_b"], l["barrel_01"]);
        for k in 0..L.len() { read(&L.as_bytes()[..k]); }
        read(&[255u8, 10, 58, 32, 10][..]);
    }
    #[test]
    fn models_wear_what_the_list_says() {
        use crate::facts::mat::Mat;
        let d = std::env::temp_dir().join(format!("afk-worn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("pack/FBX")).unwrap();
        std::fs::write(d.join("pack/Material_List.txt"), L).unwrap();
        std::fs::write(d.join("MaterialList.txt"), L.replace("Barrel", "Above")).unwrap();
        let mut c = Cache::default();
        for n in ["Wood_01.png", "Pack_Texture_02.png", "Own.png"] { c.add("pack", d.join("pack/Textures").join(n)); }
        let on = |name: &str, t: &[Option<&str>]| {
            let mut s = Solid { mats: t.iter().map(|t| Mat { base_tex: t.map(String::from), base: [0.5, 0.5, 0.5, 1.0], ..Default::default() }).collect(), ..Default::default() };
            dress(&mut s, &d.join("pack/FBX").join(name), "pack", &c);
            s.mats.into_iter().map(|m| (m.base_tex.unwrap_or_default(), m.base[0])).collect::<Vec<_>>()
        };
        let is = |t: &str, b: f32| (t.to_string(), b);
        assert_eq!(on("Barrel_01.fbx", &[None, None]), [is("Wood_01.png", 1.0), is("", 0.5)], "slot by slot; one without a picture stays");
        assert_eq!(on("barrel_01.FBX", &[Some("gone.psd"), None]), [is("Wood_01.png", 1.0), is("", 0.5)]);
        assert_eq!(on("Barrel_01.fbx", &[Some("Own.png"), None])[0], is("Own.png", 0.5), "one that has its picture keeps it");
        assert_eq!(on("Barrel_01.fbx", &[None])[0], is("", 0.5), "which of two it wears is not known");
        assert_eq!(on("Crane.fbx", &[None, None, None])[2], is("Pack_Texture_02", 1.0), "all slots wear one");
        assert_eq!(on("Other.fbx", &[None])[0], is("", 0.5));
        std::fs::remove_file(d.join("pack/Material_List.txt")).unwrap();
        let c2 = { let mut c = Cache::default(); c.add("pack", d.join("pack/Textures/Wood_01.png")); c };
        let mut s = Solid { mats: vec![Mat::default(); 2], ..Default::default() };
        dress(&mut s, &d.join("pack/FBX/Above_01.fbx"), "pack", &c2);
        assert_eq!(s.mats[0].base_tex, None, "a list above its pack is not its own");
        assert_eq!(on("Crane.glb", &[None])[0], is("", 0.5));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
