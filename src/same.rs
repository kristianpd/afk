//! Whether two things are one: by the sums of their files, or by what is in them however it was saved.
use crate::facts::Facts;
use crate::index::Rec;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, PartialEq, Debug)]
enum Core { Form(Vec<f64>), Sum(String) }
fn core(s: &str) -> Option<Core> {
    if s.is_empty() { return None; }
    let v: Vec<&str> = s.split(':').collect();
    if v.len() < 12 { return Some(Core::Sum(s.into())); }
    v.iter().map(|x| x.parse().ok()).collect::<Option<Vec<f64>>>().map(Core::Form)
}
fn close(a: f64, b: f64) -> bool { (a - b).abs() <= 2e-4 * a.abs().max(b.abs()) + 2e-6 }
/// Of the same form: turned, mirrored, larger and otherwise painted ones are.
fn form(a: &[f64], b: &[f64]) -> bool { a[0] == b[0] && (2..8).all(|k| close(a[k], b[k])) }
/// The same size, hand and places on the picture too.
fn whole(a: &[f64], b: &[f64]) -> bool { form(a, b) && close(a[1], b[1]) && (8..11).all(|k| close(a[k], b[k])) && !mirrored(a, b) }
/// One is the other's mirror image: what tells left from right is there, and is turned about.
fn mirrored(a: &[f64], b: &[f64]) -> bool { let (x, y) = (a[11], b[11]); x.abs() > 0.004 && y.abs() > 0.004 && x * y < 0.0 }

/// The same form drawn out again: faces split the other way, corners rounded off. Only for things of one name.
fn redrawn(a: &[f64], b: &[f64]) -> bool {
    let near = |k: usize, by: f64| (a[k] - b[k]).abs() <= by * a[k].abs().max(b[k].abs()) + 1e-5;
    a[0] == b[0] && near(2, 0.03) && (3..6).all(|k| near(k, 2e-3)) && near(6, 5e-3)
}

/// How sure it is that two things are one.
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub enum Is { Not, Unknown, Form, Same }
/// What is known of the files of one thing.
#[derive(Default, Clone)]
pub struct Told { files: Vec<(String, u64, String)>, cores: Vec<Core> }
/// A text file names others: the same words in another folder may be another thing.
fn solid(f: &(String, u64, String)) -> bool { f.1 > 0 && !matches!(f.0.as_str(), "tscn" | "tres" | "mat" | "prefab" | "obj" | "gltf") }
impl Told {
    pub fn file(&mut self, ext: &str, size: u64, sum: &str, f: Option<&Facts>) {
        self.files.push((ext.to_ascii_lowercase(), size, sum.into()));
        if let Some(c) = f.and_then(|f| core(&f.core)) { self.cores.push(c); }
    }
    /// The sums of those of its files that stand by themselves.
    pub fn sums(&self) -> impl Iterator<Item = &str> { self.files.iter().filter(|f| solid(f) && !f.2.is_empty()).map(|f| f.2.as_str()) }
    pub fn is(&self, o: &Told) -> Is {
        let (mut best, mut told) = (Is::Not, false);
        for a in self.files.iter().filter(|f| solid(f)) {
            for b in o.files.iter().filter(|b| solid(b)).filter(|b| b.0 == a.0) {
                // only files as large as another are summed, so one without a sum has no copy
                if a.1 == b.1 && (a.2.is_empty() || b.2.is_empty()) { continue; }
                told = true;
                if a.1 == b.1 && a.2 == b.2 { return Is::Same; }
            }
        }
        let mut compared = false;
        for (a, b) in self.cores.iter().flat_map(|a| o.cores.iter().map(move |b| (a, b))) {
            match (a, b) {
                (Core::Form(a), Core::Form(b)) if whole(a, b) => return Is::Same,
                (Core::Form(a), Core::Form(b)) => { compared = true; if form(a, b) && a[0] > 24.0 { best = Is::Form; } }
                (Core::Sum(a), Core::Sum(b)) => { compared = true; if a == b { return Is::Same; } }
                _ => {}
            }
        }
        // two files that differ may hold the same, so what is in them decides where it was read
        if best == Is::Form { Is::Form } else if compared || told && self.cores.is_empty() && o.cores.is_empty() { Is::Not } else { Is::Unknown }
    }
}

/// What links say of things that are alike all through; never a reason to bring one along with the other.
pub const ALIKE: &[&str] = &["copy", "recolour", "mirrored", "turned", "resized", "rigged", "unrigged"];
const MOST: usize = 8;

/// Links what is the same but for its name, its paint, its side, how it lies or how large it is.
pub fn link(recs: &mut [Rec]) {
    let cores: Vec<Option<Core>> = recs.iter().map(|r| core(&r.facts.core)).collect();
    let mut pairs: Vec<(usize, usize, &'static str, &'static str)> = Vec::new();
    let mut sums: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    let mut forms: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, c) in cores.iter().enumerate() {
        match c {
            Some(Core::Sum(_)) => sums.entry((&recs[i].kind, &recs[i].facts.core)).or_default().push(i),
            Some(Core::Form(v)) if recs[i].kind == "model" && v[0] > 24.0 => forms.entry(v[0] as u32).or_default().push(i),
            _ => {}
        }
    }
    for v in sums.values() { for (k, a) in v.iter().enumerate().take(400) { for b in v[k + 1..].iter().take(400) { pairs.push((*a, *b, "copy", "copy")); } } }
    let of = |i: usize| match &cores[i] { Some(Core::Form(v)) => v.as_slice(), _ => &[] };
    for v in forms.values_mut() {
        v.sort_by(|a, b| of(*a)[2].total_cmp(&of(*b)[2]));
        for (k, a) in v.iter().enumerate() {
            for b in v[k + 1..].iter().take_while(|b| close(of(**b)[2], of(*a)[2])).take(400) {
                if form(of(*a), of(*b)) { let (x, y) = how(&recs[*a], &recs[*b], of(*a), of(*b)); pairs.push((*a, *b, x, y)); }
            }
        }
    }
    let mut named: HashMap<(String, u32), Vec<usize>> = HashMap::new();
    for (i, c) in cores.iter().enumerate() { if let Some(Core::Form(v)) = c { if recs[i].kind == "model" && v[0] > 24.0 { named.entry((recs[i].name.to_lowercase(), v[0] as u32)).or_default().push(i); } } }
    for v in named.values().filter(|v| v.len() > 1) {
        for (k, a) in v.iter().enumerate().take(100) { for b in v[k + 1..].iter().take(100) {
            if recs[*a].pack != recs[*b].pack && !form(of(*a), of(*b)) && redrawn(of(*a), of(*b)) { let (x, y) = how(&recs[*a], &recs[*b], of(*a), of(*b)); pairs.push((*a, *b, x, y)); }
        } }
    }
    let mut links: HashMap<usize, BTreeMap<&str, Vec<usize>>> = HashMap::new();
    for (a, b, x, y) in pairs {
        links.entry(a).or_default().entry(x).or_default().push(b);
        links.entry(b).or_default().entry(y).or_default().push(a);
    }
    let said: Vec<(usize, String)> = links.into_iter().map(|(i, l)| (i, l.into_iter().map(|(k, mut v)| {
        // its own pack's first
        v.sort_by_key(|o| (recs[*o].pack != recs[i].pack, recs[*o].id));
        format!("{k}:{}", v.iter().take(MOST).map(|o| format!("{:08x}", recs[*o].id)).collect::<Vec<_>>().join(","))
    }).collect::<Vec<_>>().join(";"))).collect();
    for (i, s) in said { let k = &mut recs[i].kin; if !k.is_empty() { k.push(';'); } k.push_str(&s); }
}
/// What the second is to the first, and the first to the second.
fn how(a: &Rec, b: &Rec, x: &[f64], y: &[f64]) -> (&'static str, &'static str) {
    let rig = |r: &Rec| r.facts.tags.split(' ').any(|t| t == "rigged");
    let both = |s| (s, s);
    if mirrored(x, y) { return both("mirrored"); }
    if (x[1] - y[1]).abs() > 0.01 * x[1].max(y[1]) { return both("resized"); }
    match (rig(a), rig(b)) { (false, true) => return ("rigged", "unrigged"), (true, false) => return ("unrigged", "rigged"), _ => {} }
    let (p, q) = (a.facts.size, b.facts.size);
    let most = p.iter().chain(&q).copied().fold(0.0, f32::max);
    if most > 0.0 && (0..3).any(|k| (p[k] - q[k]).abs() > 0.03 * most) { return both("turned"); }
    if (8..11).all(|k| close(x[k], y[k])) && a.facts.textures == b.facts.textures { both("copy") } else { both("recolour") }
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: &str = "100:2:0.5:0.3:0.2:0.1:0.4:0.2:0.5:0.5:0.6:0.2";
    fn facts(core: &str) -> Facts { Facts { core: core.into(), ..Default::default() } }
    fn told(ext: &str, size: u64, sum: &str, core: &str) -> Told { let mut t = Told::default(); t.file(ext, size, sum, Some(&facts(core))); t }
    #[test]
    fn files_and_what_is_in_them_say_it() {
        let a = told("fbx", 9, "aa", A);
        assert_eq!(a.is(&told("fbx", 9, "aa", "")), Is::Same);
        // saved again: other bytes, the same model
        assert_eq!(a.is(&told("glb", 7, "bb", &A.replace("0.6", "0.60001"))), Is::Same);
        // as large, and another model
        assert_eq!(a.is(&told("fbx", 9, "bb", "100:2:0.7:0.3:0.2:0.1:0.4:0.2:0.5:0.5:0.6:0.2")), Is::Not);
        // the same form painted otherwise, and its mirror image
        assert_eq!(a.is(&told("fbx", 9, "bb", "100:2:0.5:0.3:0.2:0.1:0.4:0.2:0.1:0.5:0.6:0.2")), Is::Form);
        assert_eq!(a.is(&told("fbx", 9, "bb", "100:2:0.5:0.3:0.2:0.1:0.4:0.2:0.5:0.5:0.6:-0.2")), Is::Form);
        // not yet read, or not yet summed
        assert_eq!(a.is(&told("fbx", 9, "", "")), Is::Unknown);
        assert_eq!(a.is(&told("prefab", 9, "aa", "")), Is::Unknown);
        // the same words in two scenes may speak of two things
        assert_eq!(told("tscn", 9, "aa", "").is(&told("tscn", 9, "aa", "")), Is::Unknown);
        assert_eq!(told("png", 9, "aa", "px").is(&told("png", 8, "", "px")), Is::Same);
        assert_eq!(told("png", 9, "aa", "px").is(&told("png", 9, "bb", "qx")), Is::Not);
        assert_eq!(told("ogg", 9, "aa", "").is(&told("ogg", 9, "bb", "")), Is::Not);
        // a form of a few triangles is many things' form
        assert_eq!(told("fbx", 9, "aa", &A.replace("100:", "12:")).is(&told("fbx", 8, "", &A.replace("100:", "12:").replace("0.6", "0.9"))), Is::Not);
    }
    fn rec(id: u32, pack: &str, core: &str, size: [f32; 3], textures: &str) -> Rec { Rec { id, kind: "model".into(), pack: pack.into(), facts: Facts { core: core.into(), size, textures: textures.into(), ..Default::default() }, ..Default::default() } }
    #[test]
    fn what_is_alike_says_how() {
        let s = [1.0, 2.0, 3.0];
        let mut v = vec![rec(1, "p", A, s, "a.png"), rec(2, "q", A, s, "a.png"), rec(3, "p", A, s, "b.png"), rec(4, "p", A, [3.0, 2.0, 1.0], "a.png"),
            rec(5, "p", &A.replace(":0.2:0.5:0.5", ":0.2:0.1:0.5").replace(":2:", ":4:"), [2.0, 4.0, 6.0], "a.png"), rec(6, "p", &A.replace("0.6:0.2", "0.6:-0.2"), s, "a.png"), rec(7, "p", &A.replace("0.4", "0.5"), s, "a.png")];
        v[0].kin = "burnt:00000009".into();
        v.push(Rec { id: 8, kind: "ui".into(), facts: facts("px"), ..Default::default() });
        v.push(Rec { id: 9, kind: "ui".into(), facts: facts("px"), ..Default::default() });
        v.push(Rec { id: 10, kind: "texture".into(), facts: facts("px"), ..Default::default() });
        v.push(rec(11, "p", A, s, "a.png"));
        v[10].facts.tags = "boxy rigged".into();
        link(&mut v);
        assert_eq!(v[0].kin, "burnt:00000009;copy:00000002;mirrored:00000006;recolour:00000003;resized:00000005;rigged:0000000b;turned:00000004");
        assert_eq!(v[10].kin, "mirrored:00000006;resized:00000005;unrigged:00000001,00000003,00000004,00000002");
        // drawn out again for another pack: the faces are split otherwise
        let again = |id: u32, name: &str, pack: &str, core: &str| Rec { name: name.into(), ..rec(id, pack, core, s, "c.png") };
        let off = A.replace("2:0.5:0.3:", "2:0.508:0.3002:");
        let mut w = vec![again(20, "Tub", "p", A), again(21, "tub", "q", &off), again(22, "Pail", "q", &off.replace("0.508", "0.493")), again(23, "Tub", "r", &off.replace("0.3002", "0.302")), again(24, "Tub", "p", &off.replace("0.508", "0.495"))];
        link(&mut w);
        assert_eq!((w[0].kin.as_str(), w[2].kin.as_str(), w[3].kin.as_str()), ("copy:00000015", "", ""), "only of its name, in another pack, and of the form");
        assert_eq!((v[6].kin.as_str(), v[7].kin.as_str(), v[9].kin.as_str()), ("", "copy:00000009", ""));
    }
}
