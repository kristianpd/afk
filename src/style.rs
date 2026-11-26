//! Which packs go together: each pack's measured style, made at index time and kept beside the index, and the distance
//! between two packs, smaller when their labels share words and when they ship the same files.
use crate::index::{Rec, STYLE};
use crate::util::{self, home, singular};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

/// A pack with fewer models than this has no style: too few to say a look.
pub const MODELS: usize = 30;
/// How much shared label words and shared files pull two packs together: labels of one world take off this much of the
/// distance, and files shared as many as the smaller pack holds that much again (settled on a real library: at 0.6 a
/// modern town's nearest are all modern, at 0.4 a sci-fi city is among them).
const LABELS: f32 = 0.6;
const FILES: f32 = 0.5;
/// Shared label words this rare in all (the sum of ln(packs / packs with the word)) say two packs are of one world.
const SAME_WORLD: f32 = 3.0;
/// Two packs this near in style alone (the share of flat-coloured and of detailed models, log10 of median triangles and
/// of triangles a metre; not colour, nor labels, nor files) are of one style. Settled on a real library: at 0.5 a
/// maker's big flat-coloured family holds together (a town, a city and a dungeon of one look are within it) and none of
/// its textured packs is; half the flat family's pairs are nearer, and only one in twenty of the flat-textured pairs is
/// under 0.9.
pub const SAME_STYLE: f32 = 0.5;
/// A pack with fewer look-alikes than this (packs of the same style) takes the packs that go with it more from its
/// label words: of a textured pirate pack's few look-alikes, most are of other worlds.
const LONE: usize = 12;
const LABELS_LONE: f32 = 0.9;
/// The file beside the index.
pub const FILE: &str = "styles.tsv";

/// One pack's style: the share of its models with each style tag, log10 of their median triangles and of their median
/// triangles a metre; how many files it has; and how many it shares with each other pack.
struct Pack { name: String, v: [f32; 8], files: u32, shared: HashMap<String, u32> }
pub struct Styles { packs: Vec<Pack>, at: HashMap<String, usize>, words: Vec<HashSet<String>>, rare: HashMap<String, f32> }

/// styles.tsv for these records: a line a pack with a style, `pack, models, files, the eight numbers, shared`.
pub fn table(recs: &[Rec]) -> String {
    let mut models: HashMap<&str, Vec<&Rec>> = HashMap::new();
    let mut files: HashMap<&str, u32> = HashMap::new();
    let mut shared: HashMap<&str, HashMap<&str, u32>> = HashMap::new();
    for r in recs {
        if r.kind == "model" { models.entry(&r.pack).or_default().push(r); }
        let all: Vec<&str> = std::iter::once(r.pack.as_str()).chain(r.also.split(',').filter(|p| !p.is_empty())).collect();
        for p in &all { *files.entry(p).or_default() += 1; }
        for a in &all { for b in &all { if a != b { *shared.entry(a).or_default().entry(b).or_default() += 1; } } }
    }
    let mut names: Vec<&&str> = models.keys().filter(|p| models[**p].len() >= MODELS).collect();
    names.sort();
    let mut out = String::new();
    for p in names {
        let v = &models[*p];
        let mut n = [0f32; 6];
        for r in v.iter() { for (i, t) in STYLE.iter().enumerate() { if r.facts.tags.split(' ').any(|x| x == *t) { n[i] += 1.0; } } }
        let mid = |mut x: Vec<f32>| -> f32 { if x.is_empty() { return 0.0; } x.sort_by(|a, b| a.total_cmp(b)); x[x.len() / 2] };
        let tris = mid(v.iter().filter(|r| r.facts.tris > 0).map(|r| r.facts.tris as f32).collect());
        let per = mid(v.iter().filter_map(|r| { let m = r.facts.size.iter().copied().fold(0.0, f32::max); (r.facts.tris > 0 && m > 0.0).then(|| r.facts.tris as f32 / m) }).collect());
        let mut s: Vec<(&&str, &u32)> = shared.get(*p).map(|m| m.iter().collect()).unwrap_or_default();
        s.sort();
        let _ = writeln!(out, "{p}\t{}\t{}\t{}\t{}", v.len(), files.get(*p).copied().unwrap_or(0),
            n.iter().map(|c| format!("{:.3}", c / v.len() as f32)).chain([tris, per].iter().map(|x| format!("{:.3}", x.max(1.0).log10()))).collect::<Vec<_>>().join(" "),
            s.iter().map(|(b, c)| format!("{b}={c}")).collect::<Vec<_>>().join(","));
    }
    out
}

impl Styles {
    /// The styles kept beside the index, with the labels as they are now; none when the index is older than styles.
    pub fn open() -> Option<Styles> {
        let t = std::fs::read_to_string(home().join(FILE)).ok()?;
        let mut packs = Vec::new();
        for l in t.lines() {
            let c: Vec<&str> = l.split('\t').collect();
            if c.len() < 4 { continue; }
            let nums: Vec<f32> = c[3].split(' ').filter_map(|x| x.parse().ok()).filter(|x: &f32| x.is_finite()).collect();
            let Ok(v) = <[f32; 8]>::try_from(nums) else { continue };
            let shared = c.get(4).unwrap_or(&"").split(',').filter_map(|x| { let (p, n) = x.rsplit_once('=')?; Some((p.to_string(), n.parse().ok()?)) }).collect();
            packs.push(Pack { name: c[0].to_string(), v, files: c[2].parse().unwrap_or(0), shared });
        }
        let at = packs.iter().enumerate().map(|(i, p)| (p.name.clone(), i)).collect();
        let labels: HashMap<String, String> = crate::pack_table().into_iter().map(|p| (p[0].clone(), p[2].clone())).collect();
        let words: Vec<HashSet<String>> = packs.iter().map(|p| util::words(labels.get(&p.name).map_or("", |s| s.as_str())).into_iter().map(|w| singular(&w)).collect()).collect();
        // a word on every label says less than one on a few
        let mut df: HashMap<&str, f32> = HashMap::new();
        for ws in &words { for w in ws { *df.entry(w).or_default() += 1.0; } }
        let rare = df.iter().map(|(w, n)| (w.to_string(), (words.len() as f32 / n).ln())).collect();
        Some(Styles { packs, at, words, rare })
    }
    /// How far apart two packs are in style alone.
    fn style_apart(&self, a: usize, b: usize) -> f32 {
        let (x, y) = (&self.packs[a].v, &self.packs[b].v);
        [0, 1, 6, 7].iter().map(|i| (x[*i] - y[*i]) * (x[*i] - y[*i])).sum::<f32>().sqrt()
    }
    /// The packs of the same style as a pack, nearest first; none when it has no style.
    pub fn same(&self, pack: &str) -> Vec<String> {
        let Some(&a) = self.at.get(pack) else { return vec![] };
        let mut v: Vec<(f32, usize)> = (0..self.packs.len()).filter(|b| *b != a).map(|b| (self.style_apart(a, b), b)).filter(|x| x.0 < SAME_STYLE).collect();
        v.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        v.into_iter().map(|(_, b)| self.packs[b].name.clone()).collect()
    }
    /// How far apart two packs' looks are, as `a` sees it: a pack with few look-alikes leans more on its labels.
    fn apart(&self, a: usize, b: usize, lone: bool) -> f32 {
        let (x, y) = (&self.packs[a], &self.packs[b]);
        let d = x.v.iter().zip(&y.v).map(|(p, q)| (p - q) * (p - q)).sum::<f32>().sqrt();
        let (wa, wb) = (&self.words[a], &self.words[b]);
        let w = |s: &str| self.rare.get(s).copied().unwrap_or(0.0);
        // the words they share, each as rare as it is among labels: a world word (modern, gothic) says much, a word on
        // most labels little
        let labels = (wa.intersection(wb).map(|s| w(s)).sum::<f32>() / SAME_WORLD).min(1.0);
        let files = x.shared.get(&y.name).copied().unwrap_or(0) as f32 / x.files.min(y.files).max(1) as f32;
        let pull: f32 = if lone { LABELS_LONE } else { LABELS };
        d * (1.0 - pull * labels) * (1.0 - FILES * files.min(1.0))
    }
    /// The `n` packs nearest a pack's look, nearest first, leaving out those named; none when it has no style.
    pub fn near(&self, pack: &str, n: usize, but: &[&str]) -> Vec<String> {
        let Some(&a) = self.at.get(pack) else { return vec![] };
        let lone = (0..self.packs.len()).filter(|b| *b != a && self.style_apart(a, *b) < SAME_STYLE).count() < LONE;
        let mut v: Vec<(f32, usize)> = (0..self.packs.len()).filter(|b| *b != a && !but.contains(&self.packs[*b].name.as_str())).map(|b| (self.apart(a, b, lone), b)).collect();
        v.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        v.into_iter().take(n).map(|(_, b)| self.packs[b].name.clone()).collect()
    }
}
