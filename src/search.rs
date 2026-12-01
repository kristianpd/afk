//! Searching: read only the word lists a question needs, score, keep one result per design.
use crate::index::{Rec, BITS, FOLDER, HEAD, KINDS, MAGIC, NAME, PACK, PART, PARTS, ROW, SKIN, SORT, TAG};
use crate::facts;
use crate::util::*;
use crate::words;
use std::collections::{HashMap, HashSet};

/// `said`: the words a describer wrote for what things are, when there are any to search.
pub struct Index { tsv: Map, bin: Map, pub n: usize, parts: [(usize, usize); PARTS], pub said: Option<crate::describe::Said> }
#[derive(Clone, Copy)]
pub struct Row { pub size: [f32; 3], pub tris: u32, pub bits: u32, pub design: u32 }

#[derive(Default)]
/// `near`: packs whose look comes first, 0 for those named, 1 for the packs that go with them, `SAME` for the other
/// packs of their style.
pub struct Filter { pub kind: Option<String>, pub kinds: u32, pub size: Option<(f32, f32)>, pub tris: Option<u32>, pub collider: bool, pub in_game: bool, pub pack: Option<HashSet<u32>>, pub plain: bool, pub no_words: bool, pub hide: HashSet<u32>, pub with: Option<HashSet<u32>>, pub near: Option<HashMap<String, u8>>,
    /// What people called things or tagged them with (serve/), a row and its words: found as a name is.
    pub mine: Vec<(u32, Vec<String>)> }
/// Of the style of the packs asked to come first, but not among those that go with them: after them, unmarked.
pub const SAME: u8 = 2;
/// Of another style than the packs asked to come first (or of none measured): last, and marked.
pub const OTHER: u8 = 3;
/// How many things named for the whole role, from packs of another look, are moved up to just after the packs' own.
const LIFT: usize = 2;
/// The kinds that have a look of their pack's: what is not of it is ordered after and marked.
pub const STYLED: [&str; 5] = ["model", "scene", "vfx", "texture", "material"];
/// The sorts of thing (`Rec::sort`) a pack's stand-ins are of, best first.
const SORTS: [&str; 4] = ["character", "building", "vehicle", "weapon"];
/// `lacks`: the question's words it has nothing for. `near`: those it has only a word like, and that word.
#[derive(Default)]
/// `said`: the field of its description a word of the question was found in only there.
/// `from`: where a word of the question was found when that was only in its folder, its materials or its pack: `("folder", "kitchen")`.
/// `lent`: those words were borrowed from a family member or a look-alike.
/// `other`: asked for near some packs, it is of a look neither theirs nor of the packs that go with them.
/// `part`: words of the question it has only inside a word of its own (dog in Hotdog), and that word.
/// `sting`: asked for music, the length in milliseconds of a sound too short to be a track; 0 for the rest.
pub struct Hit { pub rec: u32, pub sting: u32, pub score: f32, pub lacks: Vec<String>, pub near: Vec<(String, String)>, pub part: Vec<(String, String)>, pub said: Option<String>, pub from: Option<(&'static str, String)>, pub lent: bool, pub other: bool, pub kin: bool }
/// `kinds`: how many designs of each kind have every word, most first. `without`: how many designs of each kind lack only that word.
/// `looks`: asked for near some packs, how many designs with every word are in them and how many in the packs that go with them.
/// `head`: the question's head noun, the word the thing asked for is.
#[derive(Default)]
pub struct Answer { pub hits: Vec<Hit>, pub verdict: &'static str, pub unknown: Vec<(String, Option<String>)>, pub slips: Vec<(String, String)>, pub designs: usize, pub kinds: Vec<(&'static str, usize)>, pub without: Vec<(&'static str, String, usize)>, pub looks: Option<[usize; 2]>, pub head: Option<String> }
/// See `Index::held_by`.
#[derive(Default)]
pub struct Held { pub words: Vec<String>, pub rows: HashMap<u32, bool> }
/// Set with the words a record has itself when one of them is the thing's own and not only its pack's.
const HERE: u32 = 1 << 31;
/// What a search knows of a row it has met. `held`, `own`: a bit for each word of the question, those it has and those
/// it has itself rather than something like (and `HERE`); `mine`: those found in the thing itself, not only in its
/// pack; `named_in`: those in its name, tags, parts or description; `name_like`: those with a word like each, close,
/// in its own name (a lantern for a lamp). `from_file`: the first word it has only in its files or pack: the word's
/// place in the question, its bit and its term, packed (0 for none: a packed word always has a bit set). `marks`:
/// `HEADED`, `CALLED`. `now`, `total`: the score of the word being read and of the words read; `bm`: its BM25 score;
/// `tf`: one more than its slot in the word's fields, 0 for none.
#[derive(Clone, Copy, Default)]
struct Met { held: u32, own: u32, mine: u32, named_in: u32, name_like: u32, tf: u32, now: f32, total: f32, bm: f32, from_file: u64, marks: u8 }
const NOT_MET: Met = Met { held: 0, own: 0, mine: 0, named_in: 0, name_like: 0, tf: 0, now: 0.0, total: 0.0, bm: 0.0, from_file: 0, marks: 0 };
/// What is known of a row, met now if it was not.
fn meet<'a>(at: &mut [u32], met: &'a mut Vec<Met>, r: u32) -> &'a mut Met {
    let a = &mut at[r as usize];
    if *a == 0 { met.push(NOT_MET); *a = met.len() as u32; }
    &mut met[*a as usize - 1]
}
/// Marks of a row in a search: it has the question's head word in a name as its head, or is called by it.
const HEADED: u8 = 1;
const CALLED: u8 = 2;
const ITSELF: f32 = 8.0;
/// Where a describer's word counts: a little below a name.
const SAID: f32 = 0.9;
/// Where the words of its files and pack count: a folder, then a material or picture it wears, then its pack's name and labels.
const IN_FOLDER: f32 = 0.55;
const IN_SKIN: f32 = 0.5;
const IN_PACK: f32 = 0.4;
/// Where the sort its name starts with counts (`Veh_` for vehicle): its own, a little below a word of its name and
/// above a describer's (lower, a knight character named `Chr_Knight` falls behind things only described as characters).
const IN_SORT: f32 = 0.95;
/// What a word found only in the files or the pack is said to be found in, by its bit.
fn where_from(bits: u32) -> &'static str { if bits & FOLDER != 0 { "folder" } else if bits & SKIN != 0 { "material" } else { "pack" } }
/// Borrowed words count less: a family's a little below one's own, a look-alike's below that.
const KIN: f32 = 0.8;
const LOOKS: f32 = 0.7;
/// The words a describer wrote for a row, and whose they were when they are borrowed.
pub struct Is<'a> { pub text: &'a str, pub like: Option<String> }
impl Is<'_> {
    /// `is` for its own words, `is (like NAME)` for borrowed ones.
    pub fn head(&self) -> String { match &self.like { Some(n) => format!("is (like {n})"), None => "is".into() } }
    /// The words as a result line says them: without the other words people search for, or a mood that is not set.
    pub fn short(&self) -> String {
        let (mut keep, mut drop) = (Vec::new(), false);
        for p in self.text.split("; ") {
            // a part that starts with its field's name starts a field; one that does not belongs to the field before
            if let Some((k, v)) = p.split_once(": ").filter(|(k, _)| !k.is_empty() && k.chars().all(|c| c.is_ascii_lowercase())) { drop = k == "also" || (k == "mood" && v.trim() == "-"); }
            if !drop { keep.push(p); }
        }
        keep.join("; ")
    }
}
/// The ranker: BM25 over the fields a word is found in, each weighted, with a name's words as the length. It replaces only
/// the text score: what has every word still comes first, and kinds, pack tiers and looks group as before.
const K1: f32 = 1.2;
const B: f32 = 0.2;
/// The weight of the query's head noun against each word before it.
const HEAD_W: f32 = 1.5;
/// The weight of two words of the question side by side in a name, against one word.
const PHRASE_W: f32 = 0.3;
/// What a clip not known to move a person loses: more than a name a word or two shorter gains by BM25's length.
const NOT_A_PERSON: f32 = 0.15;
/// What a word like the one asked for counts, against the word itself.
const LIKE_W: f32 = 0.6;
/// How far a sting goes below a track of the same step, when music is asked for.
const STING_W: f32 = 0.2;
/// Field weights, in the order name, sort, tag or part, folder, material, pack, describer's words.
const FIELD: [f32; 7] = [3.0, 2.0, 1.2, 1.5, 1.0, 0.8, 0.6];
fn fields(bits: u32) -> impl Iterator<Item = usize> {
    [(NAME | HEAD, 0), (SORT, 1), (TAG | PART, 2), (FOLDER, 3), (SKIN, 4), (PACK, 5)].into_iter().filter(move |(b, _)| bits & b != 0).map(|x| x.1)
}
/// What an index word is to a word of a question: the word itself or a form of it, or only something like it.
#[derive(Clone, Copy)]
struct Mean { term: usize, close: f32, like: bool }

impl Index {
    pub fn open() -> Result<Index, String> {
        let e = |_| "no index yet: afk add <folder>, then afk index".to_string();
        let tsv = Map::open(&home().join("index.tsv")).map_err(e)?;
        let bin = Map::open(&home().join("index.bin")).map_err(e)?;
        let b = bin.bytes();
        let stale = || "the index is from another version or was cut short: run afk index".to_string();
        if b.len() < 8 * (3 + 2 * PARTS) || &b[..8] != MAGIC { return Err(stale()); }
        let w = |i: usize| u64::from_le_bytes(b[i * 8..i * 8 + 8].try_into().unwrap()) as usize;
        let mut parts = [(0, 0); PARTS];
        for (i, p) in parts.iter_mut().enumerate() {
            *p = (w(3 + i * 2), w(4 + i * 2));
            if p.0.checked_add(p.1).is_none_or(|e| e > b.len()) { return Err(stale()); }
        }
        if w(2) != tsv.bytes().len() { return Err(stale()); }
        let mut ix = Index { n: w(1), tsv, bin, parts, said: None };
        ix.said = crate::describe::open_all(&ix)?;
        Ok(ix)
    }
    /// The words its describer wrote for a row, its own or borrowed, and whose.
    pub fn is(&self, r: u32) -> Option<Is<'_>> {
        let s = self.said.as_ref()?;
        let (text, k, how) = s.is(r)?;
        let like = (how != crate::describe::OWN).then(|| self.by_id(&format!("{:08x}", s.by(k))).first().map(|o| self.rec(*o).name).unwrap_or_else(|| format!("{:08x}", s.by(k))));
        Some(Is { text, like })
    }
    /// The same for a record.
    pub fn is_of(&self, r: &Rec) -> Option<Is<'_>> { self.by_id(&format!("{:08x}", r.id)).first().and_then(|n| self.is(*n)) }
    /// A row's print of shape, colour or sound (`facts::apart`); all zeros when nothing was measured.
    pub fn print(&self, r: u32) -> &[u8] { self.part(5).get(r as usize * 32..r as usize * 32 + 32).unwrap_or(&[]) }
    fn part(&self, i: usize) -> &[u8] { let (o, n) = self.parts[i]; &self.bin.bytes()[o..o + n] }
    pub fn row(&self, r: u32) -> Row {
        let b = &self.part(0)[r as usize * ROW..][..ROW];
        let u = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let f = |o: usize| f32::from_bits(u(o));
        Row { size: [f(8), f(12), f(16)], tris: u(20), bits: u(24), design: u(28) }
    }
    /// A row's id, kind, name and pack, read without the rest of its line.
    pub fn head(&self, r: u32) -> (u32, String, String, String) {
        let b = &self.part(0)[r as usize * ROW..][..ROW];
        let at = u64::from_le_bytes(b[..8].try_into().unwrap()) as usize;
        let len = u32::from_le_bytes(b[32..36].try_into().unwrap()) as usize;
        let line = self.tsv.bytes().get(at..at.saturating_add(len)).unwrap_or(&[]);
        let mut c = line.splitn(5, |x| *x == b'\t').map(|x| String::from_utf8_lossy(x).into_owned());
        let id = c.next().and_then(|x| u32::from_str_radix(&x, 16).ok()).unwrap_or(0);
        (id, c.next().unwrap_or_default(), c.next().unwrap_or_default(), c.next().unwrap_or_default())
    }
    pub fn rec(&self, r: u32) -> Rec {
        let b = &self.part(0)[r as usize * ROW..][..ROW];
        let at = u64::from_le_bytes(b[..8].try_into().unwrap()) as usize;
        let len = u32::from_le_bytes(b[32..36].try_into().unwrap()) as usize;
        Rec::parse(&String::from_utf8_lossy(&self.tsv.bytes()[at..at + len])).unwrap_or_default()
    }
    fn terms(&self) -> usize { self.parts[1].1 / 16 }
    fn term(&self, i: usize) -> (&[u8], usize, usize) {
        let d = &self.part(1)[i * 16..][..16];
        let at = u64::from_le_bytes(d[..8].try_into().unwrap()) as usize;
        let n = u32::from_le_bytes(d[8..12].try_into().unwrap()) as usize;
        let s = &self.part(2)[u32::from_le_bytes(d[12..16].try_into().unwrap()) as usize..];
        (&s[..s.iter().position(|c| *c == b'\n').unwrap_or(s.len())], at, n)
    }
    fn list(&self, at: usize, n: usize) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.part(3)[at * 4..(at + n) * 4].chunks_exact(4).map(|c| { let x = u32::from_le_bytes(c.try_into().unwrap()); (x >> BITS, x & ((1 << BITS) - 1)) })
    }
    fn lower(&self, w: &[u8]) -> usize {
        let (mut a, mut b) = (0, self.terms());
        while a < b { let m = (a + b) / 2; if self.term(m).0 < w { a = m + 1 } else { b = m } }
        a
    }
    fn exact(&self, w: &str) -> Option<usize> {
        let i = self.lower(w.as_bytes());
        (i < self.terms() && self.term(i).0 == w.as_bytes()).then_some(i)
    }
    /// Records whose id starts with the given hex digits; where no record's does, those that answer to such an id
    /// beside their own (`Rec::also_ids`).
    pub fn by_id(&self, hex: &str) -> Vec<u32> {
        if hex.is_empty() || hex.len() > 8 { return vec![]; }
        let Ok(v) = u32::from_str_radix(hex, 16) else { return vec![] };
        let shift = 4 * (8 - hex.len() as u32);
        let (lo, hi) = ((v as u64) << shift, ((v as u64 + 1) << shift) - 1);
        // a part of pairs, an id and a row, in id order
        let found = |part: usize| -> Vec<u32> {
            let b = self.part(part);
            let id = |i: usize| u32::from_le_bytes(b[i * 8..i * 8 + 4].try_into().unwrap()) as u64;
            let (mut a, mut z) = (0, b.len() / 8);
            while a < z { let m = (a + z) / 2; if id(m) < lo { a = m + 1 } else { z = m } }
            (a..b.len() / 8).take_while(|i| id(*i) <= hi).map(|i| u32::from_le_bytes(b[i * 8 + 4..i * 8 + 8].try_into().unwrap())).collect()
        };
        let own = found(4);
        if !own.is_empty() { return own; }
        let mut v = found(6);
        let mut seen = HashSet::new();
        v.retain(|r| seen.insert(*r));
        v
    }
    /// Every record with exactly this name.
    pub fn called(&self, name: &str) -> Vec<u32> {
        let mut out: Option<HashSet<u32>> = None;
        let all = crate::util::words(name);
        for (k, w) in all.iter().enumerate() {
            if w.len() <= 2 && w.starts_with('0') { continue; }
            // names are kept without a leading prefix, so it narrows nothing
            if k == 0 && crate::words::PREFIXES.contains(&w.as_str()) { continue; }
            // a half of a word written as one (Hot of HotDog) is kept only in that word
            let terms: Vec<usize> = [Some(singular(w)), k.checked_sub(1).map(|p| singular(&format!("{}{w}", all[p]))), all.get(k + 1).map(|x| singular(&format!("{w}{x}")))]
                .into_iter().flatten().filter_map(|t| self.exact(&t)).collect();
            if terms.is_empty() { continue; }
            let s: HashSet<u32> = terms.iter().flat_map(|i| { let (_, at, n) = self.term(*i); self.list(at, n).filter(|(_, b)| b & (NAME | SORT) != 0).map(|(r, _)| r).collect::<Vec<_>>() }).collect();
            let all = match out { None => s, Some(o) => o.intersection(&s).copied().collect() };
            out = Some(all);
        }
        let mut v: Vec<u32> = out.unwrap_or_default().into_iter().filter(|r| self.rec(*r).name.eq_ignore_ascii_case(name)).collect();
        v.sort();
        v
    }
    /// Every record linked to something in one of these states.
    pub fn with(&self, states: &[&str]) -> HashSet<u32> {
        states.iter().filter_map(|s| self.exact(&crate::kin::term(s)?)).flat_map(|i| { let (_, at, n) = self.term(i); self.list(at, n).map(|x| x.0).collect::<Vec<_>>() }).collect()
    }
    /// Every record in the packs whose names or labels hold all the words.
    pub fn in_pack(&self, words: &str) -> HashSet<u32> {
        let mut lists = Vec::new();
        for w in crate::util::words(words) {
            let Some(i) = self.exact(&singular(&w)) else { return HashSet::new() };
            let (_, at, n) = self.term(i);
            lists.push((n, at));
        }
        // the shortest list is walked and the others looked in: a pack's name shares words with many packs
        lists.sort();
        let Some(&(n, at)) = lists.first() else { return HashSet::new() };
        self.list(at, n).filter(|(r, b)| b & PACK != 0 && lists[1..].iter().all(|&(m, a)| self.bits_in(a, m, *r).is_some_and(|b| b & PACK != 0))).map(|(r, _)| r).collect()
    }
    /// What a word's list, which is in order, says of a record, if it holds it.
    fn bits_in(&self, at: usize, n: usize, rec: u32) -> Option<u32> {
        let b = &self.part(3)[at * 4..(at + n) * 4];
        let x = |i: usize| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
        let (mut a, mut z) = (0, n);
        while a < z { let m = (a + z) / 2; if x(m) >> BITS < rec { a = m + 1 } else { z = m } }
        (a < n && x(a) >> BITS == rec).then(|| x(a) & ((1 << BITS) - 1))
    }
    /// The records of one pack, named in full.
    pub fn of_pack(&self, pack: &str) -> HashSet<u32> {
        self.in_pack(pack).into_iter().filter(|n| { let r = self.rec(*n); r.pack == pack || r.also.split(',').any(|o| o == pack) }).collect()
    }
    /// A word that far more things have, and that this one, which `n` have, may be a slip of the finger from.
    pub fn spelt(&self, w: &str, n: usize) -> Option<String> {
        let least = (n * 20).max(if n > 0 { 40 } else { 3 });
        if w.len() < 4 || !w.is_ascii() { return None; }
        let far = if w.len() < 7 { 1 } else { 2 };
        let mut best: Option<(usize, usize, usize)> = None; // how far, how rare, which
        for i in 0..self.terms() {
            let (t, _, n) = self.term(i);
            if t.len().abs_diff(w.len()) > far || t.first() != w.as_bytes().first() || t.iter().any(|c| c.is_ascii_digit()) { continue; }
            let d = slip(w.as_bytes(), t);
            if d == 0 || d > far || n < least { continue; }
            let k = (d, usize::MAX - n, i);
            if best.is_none_or(|b| k < b) { best = Some(k); }
        }
        best.map(|b| String::from_utf8_lossy(self.term(b.2).0).into_owned())
    }
    /// The index words a question word can mean, each with how close it is.
    /// The same, and those of them that only end with it or have it in the middle (a clamp for a lamp).
    fn meanings_in(&self, w: &str, groups: &HashMap<String, Vec<String>>, plain: bool) -> (Vec<Mean>, HashSet<usize>) {
        let mut m = alike(self, w, groups, plain);
        let known: HashSet<usize> = m.keys().copied().collect();
        let mut inner: HashSet<usize> = HashSet::new();
        let mut put = |i: usize, v: f32, like: bool| { let e = m.entry(i).or_insert((0.0, true)); if v > e.0 { e.0 = v; } e.1 &= like; };
        if w.len() >= 3 {
            // one pass over the word list: endings, and then the middle of words (only for words of four letters or more)
            let (names, dict) = (self.part(2), self.part(1));
            let start = |i: usize| u32::from_le_bytes(dict[i * 16 + 12..i * 16 + 16].try_into().unwrap()) as usize;
            let mut at = 0;
            while let Some(k) = find(&names[at..], w.as_bytes()) {
                let pos = at + k;
                at = pos + w.len();
                let (mut a, mut b) = (0, self.terms());
                while a < b { let m = (a + b) / 2; if start(m) <= pos { a = m + 1 } else { b = m } }
                if start(a - 1) == pos { continue; }
                if crate::index::two_word_tag(self.term(a - 1).0) { continue; }
                // a guardtower is a tower; what only starts with it or has it in the middle may not be
                let end = names.get(at) == Some(&b'\n');
                if !end && w.len() < 4 { continue; }
                if !known.contains(&(a - 1)) { inner.insert(a - 1); }
                put(a - 1, if end { 0.65 } else { 0.35 }, !end);
            }
        }
        (m.into_iter().map(|(term, (close, like))| Mean { term, close, like }).collect(), inner)
    }

    pub fn find(&self, question: &str, f: &Filter, want: usize) -> Answer {
        let mut groups = groups();
        let kinds = kinds();
        let raw = crate::util::words(question);
        let letter = raw.iter().any(|w| matches!(w.as_str(), "button" | "key" | "trigger" | "letter"));
        let mut q: Vec<String> = raw.iter().filter(|w| !words::STOP.contains(&w.as_str()) || (letter && w.len() == 1)).map(|w| singular(w)).collect();
        if f.kind.is_some() && q.len() > 1 {
            let keep: Vec<String> = q.iter().filter(|w| !matches!(w.as_str(), "icon" | "sound" | "model" | "animation" | "texture" | "sprite")).cloned().collect();
            if !keep.is_empty() { q = keep; }
        }
        // a kind named in the question ("glossy metal material") puts that kind first
        // ("soundtrack for a dungeon" is after a soundtrack, not a dungeon)
        let spot = |w: &String| if words::sound_named(w) { Some("sound") } else { words::kind_named(w) };
        let cut = raw.iter().position(|w| words::THEN.contains(&w.as_str())).unwrap_or(raw.len());
        let lead = raw[..cut].iter().rev().find(|w| !words::STOP.contains(&w.as_str())).map(|w| singular(w));
        let mut head = lead.as_ref().and_then(|w| q.iter().position(|x| x == w)).unwrap_or(q.len().saturating_sub(1));
        if q.last().is_some_and(|w| spot(w).is_some()) && !lead.as_ref().is_some_and(|w| spot(w).is_some()) { head = q.len() - 1; }
        let said = if f.kind.is_some() || q.len() < 2 { None } else { q.get(head).and_then(spot) };
        let named = said.and_then(|k| KINDS.iter().position(|x| *x == k));
        if named.is_some() && !words::sound_named(&q[head]) { q.remove(head); head = q.len() - 1; }
        let icon = f.kind.as_deref() == Some("ui") && raw.iter().any(|w| w == "icon" || w == "icons");
        // music asked for in a mood finds the moods like it; and a sting is not the track asked for
        let has = |l: &[&str]| q.iter().any(|w| l.contains(&w.as_str()));
        let moods: HashSet<String> = words::MOODS.iter().flat_map(|g| g.split_whitespace()).map(singular).collect();
        let mood = q.iter().any(|w| moods.contains(w));
        let music = has(words::MUSIC) || mood && has(words::MUSIC_BY_MOOD);
        if !f.plain && (music || mood && q.iter().any(|w| words::sound_named(w))) { for g in words::MOODS { join(&mut groups, g); } }
        let stings = music && !has(words::STING_WORDS);
        // what the search knows of each row it meets, in the order met; a row's place there, one more, is in `met_at`
        // (0 for a row not met): the rows met lie together, not spread over arrays as long as the index
        // (the lists a search fills are made as long as the index at once: what is not used is never touched, and none
        // is copied as it grows, which is most of the cost of a common word at two million assets)
        let mut met: Vec<Met> = Vec::with_capacity(self.n);
        let mut met_at = vec![0u32; self.n];
        // the mean length of a name, from a sample of rows
        let avgdl = { let k = (self.n / 4096).max(1); let v: Vec<f32> = (0..self.n).step_by(k).map(|r| ((self.row(r as u32).bits >> 8 & 255) as f32).max(1.0)).collect(); v.iter().sum::<f32>() / v.len().max(1) as f32 };
        // per word of the question, the fields each row has it in: a slot per row (`Met::tf`), so no row is hashed
        let mut tf: Vec<(u32, [f32; 7])> = Vec::with_capacity(self.n);
        let tf_of = |tf: &mut Vec<(u32, [f32; 7])>, m: &mut Met, r: u32| -> usize {
            if m.tf == 0 { tf.push((r, [0.0; 7])); m.tf = tf.len() as u32; }
            m.tf as usize - 1
        };
        let mut seen: Vec<u32> = Vec::with_capacity(self.n);
        // the rows the word being read was found in
        let mut touched: Vec<u32> = Vec::with_capacity(self.n);
        let (mut sum_w, mut unknown, mut slips) = (0f32, Vec::new(), Vec::new());
        let mut means: Vec<Vec<Mean>> = Vec::new();
        // per word of the question, the index words that only have it inside them
        let mut inners: Vec<HashSet<usize>> = Vec::new();
        let mut need = 0u32;
        // --no-words: what describers wrote is not searched, for comparing
        let said = self.said.as_ref().filter(|_| !f.no_words);
        let mut from_said: HashMap<u32, (usize, u32, bool)> = HashMap::new();
        // a pair that names one thing ("guard tower" for guardtower) answers both of its words
        // what has the question's last word (its head noun) in its own name or described words, not only inside a
        // longer word, in a tag, folder, material or pack: only these move up by their look
        for (i, w) in q.iter().enumerate() {
            let (mut list, mut inner) = self.meanings_in(w, &groups, f.plain);
            let inside = Inside::new(w);
            // the same in what the describer wrote
            let mut told: Vec<Mean> = said.map(|s| alike(s, w, &groups, f.plain).into_iter().map(|(term, (close, like))| Mean { term, close, like }).collect()).unwrap_or_default();
            let direct: usize = list.iter().filter(|m| m.close == 1.0).map(|m| self.term(m.term).2).sum::<usize>() + said.map_or(0, |s| told.iter().filter(|m| m.close == 1.0).map(|m| s.count(m.term)).sum());
            for pair in [i.checked_sub(1).map(|p| format!("{}{w}", q[p])), q.get(i + 1).map(|n| format!("{w}{n}"))].into_iter().flatten() {
                if let Some(t) = self.exact(&pair) { list.push(Mean { term: t, close: 1.0, like: false }); inner.remove(&t); }
                if !f.plain { for s in groups.get(&pair).into_iter().flatten() { if let Some(t) = self.exact(s) { list.push(Mean { term: t, close: 0.8, like: true }); } } }
                if let Some(t) = said.and_then(|s| s.find(&pair)) { told.push(Mean { term: t, close: 1.0, like: false }); }
            }
            // kinds of it answer for it in what is of their sort (a car: a vehicle called Pickup), like it elsewhere
            let mut of_sort: HashMap<usize, HashSet<u32>> = HashMap::new();
            if !f.plain {
                for (sort, answers) in kinds.get(w).into_iter().flatten() {
                    let Some(s) = self.exact(sort) else { continue };
                    let (_, at, n) = self.term(s);
                    let rows: HashSet<u32> = self.list(at, n).filter(|(_, b)| b & (NAME | SORT | TAG | FOLDER) != 0).map(|(r, _)| r).collect();
                    for a in answers {
                        let Some(t) = self.exact(a) else { continue };
                        list.push(Mean { term: t, close: 0.8, like: true });
                        of_sort.entry(t).or_default().extend(rows.iter().copied());
                    }
                }
            }
            // rarer words say more, within limits; a word nothing carries counts as a rare one
            let rare = ((self.n as f32 + 1.0) / (direct as f32 + 1.0)).ln().clamp(1.0, 9.0);
            let mut weight = 0.7 + 0.06 * rare;
            let last = i == head;
            if last && q.len() > 1 { weight *= 1.15; }
            if words::kind_word(w) && q.len() > 1 { weight *= 0.35; }
            if list.is_empty() && told.is_empty() { unknown.push((w.clone(), self.spelt(w, 0))); }
            else if direct < 4 && w.len() > 5 { if let Some(s) = self.spelt(w, direct) { slips.push((w.clone(), s)); } }
            let bit = if i < 31 { 1u32 << i } else { 0 };
            // a word for a kind of asset is seldom in a name
            if !words::kind_word(w) || q.len() == 1 { need |= bit; }
            sum_w += weight;
            touched.clear();
            tf.clear();
            for &Mean { term, close, like } in &list {
                let (_, at, n) = self.term(term);
                let sort = of_sort.get(&term);
                // a word found only inside a longer one (dog in hotdog) answers after the word itself
                let part = inner.contains(&term);
                for (r, bits) in self.list(at, n) {
                    // a word inside two name words joined is not in the name
                    let bits = if part && bits & NAME != 0 && !inside.has(self.name_bytes(r)) { bits & !(NAME | HEAD) } else { bits };
                    if bits == 0 { continue; }
                    let m = meet(&mut met_at, &mut met, r);
                    let place = if bits & NAME != 0 { 1.0 } else if bits & SORT != 0 { IN_SORT } else if bits & (TAG | PART) != 0 { 0.65 } else if bits & FOLDER != 0 { IN_FOLDER } else if bits & SKIN != 0 { IN_SKIN } else { IN_PACK };
                    let like = (like && !sort.is_some_and(|s| s.contains(&r))) || bits == PART || part;
                    // a word like it says less than the word itself
                    let e = tf_of(&mut tf, m, r);
                    let c = close * if like { LIKE_W } else { 1.0 };
                    for k in fields(bits) { tf[e].1[k] = tf[e].1[k].max(c); }
                    // the word itself counts before any word like it, wherever either is
                    let v = close * place + if like { 0.0 } else { ITSELF };
                    if close >= 0.6 {
                        m.held |= bit;
                        if !like { m.own |= bit | if bits & (NAME | FOLDER | TAG | SKIN | SORT) != 0 { HERE } else { 0 }; }
                        if bits & (NAME | FOLDER | TAG | SKIN | PART | SORT) != 0 { m.mine |= bit; }
                        if bits & (NAME | TAG | PART | SORT) != 0 { m.named_in |= bit; } else if m.from_file == 0 { m.from_file = (i as u64) << 40 | (bits as u64) << 32 | term as u64; }
                        if last && !like && bits & (NAME | SORT) != 0 && !part { m.marks |= CALLED; }
                        if like && close >= 0.8 && bits & NAME != 0 { m.name_like |= bit; }
                    }
                    let c = &mut m.now;
                    if *c == 0.0 { touched.push(r); }
                    if v > *c { *c = v; }
                    if last && bits & HEAD != 0 && close >= 0.75 { m.marks |= HEADED; }
                }
            }
            if let Some(s) = said {
                for &Mean { term, close, like } in &told {
                    for (k, field) in s.posts(term) {
                        for (r, how) in s.fan(k).filter(|r| (r.0 as usize) < self.n) {
                            let m = meet(&mut met_at, &mut met, r);
                            let e = tf_of(&mut tf, m, r);
                            tf[e].1[6] = tf[e].1[6].max(close * if like { LIKE_W } else { 1.0 });
                            let v = close * [SAID, KIN, KIN, LOOKS][how as usize & 3] + if like { 0.0 } else { ITSELF };
                            if close >= 0.6 {
                                // a word found only in what was written of it is said with the field it is in
                                if m.held & bit == 0 { from_said.entry(r).or_insert((k, field, how != crate::describe::OWN)); }
                                m.named_in |= bit;
                                m.held |= bit;
                                m.mine |= bit;
                                if !like { m.own |= bit | HERE; }
                                if last && !like { m.marks |= CALLED; }
                            }
                            let c = &mut m.now;
                            if *c == 0.0 { touched.push(r); }
                            if v > *c { *c = v; }
                        }
                    }
                }
            }
            let df = tf.len() as f32;
            // the query's head noun says what the thing is, the words before it only which one; a word for a kind of asset is seldom in a name
            let qw = if last && q.len() > 1 { HEAD_W } else { 1.0 } * if words::kind_word(w) && q.len() > 1 { 0.35 } else { 1.0 };
            let idf = qw * (1.0 + (self.n as f32 - df + 0.5) / (df + 0.5)).ln();
            for (r, v) in &tf {
                let m = &mut met[met_at[*r as usize] as usize - 1];
                m.tf = 0;
                // what the describer wrote stands in for the name where the name lacks the word, and adds nothing where it has it
                let t: f32 = v[1..6].iter().zip(&FIELD[1..6]).map(|(x, w)| x * w).sum::<f32>() + (v[0] * FIELD[0]).max(v[6] * FIELD[6]);
                let dl = ((self.row(*r).bits >> 8 & 255) as f32).max(1.0);
                m.bm += idf * t * (K1 + 1.0) / (t + K1 * (1.0 - B + B * dl / avgdl));
            }
            for &r in &touched {
                let m = &mut met[met_at[r as usize] as usize - 1];
                if m.total == 0.0 { seen.push(r); }
                let v = m.now;
                m.total += if v >= ITSELF { v - ITSELF } else { v } * weight;
                m.now = 0.0;
            }
            // two words of the question side by side in a name ("sandbag wall") say more than each alone
            if let Some(t) = i.checked_sub(1).and_then(|p| self.exact(&format!("{}{w}", q[p]))) {
                let (_, at, n) = self.term(t);
                let rows: Vec<u32> = self.list(at, n).filter(|(_, b)| b & NAME != 0).map(|x| x.0).collect();
                let df = rows.len() as f32;
                let idf = PHRASE_W * (1.0 + (self.n as f32 - df + 0.5) / (df + 0.5)).ln();
                for r in rows {
                    let dl = ((self.row(r).bits >> 8 & 255) as f32).max(1.0);
                    meet(&mut met_at, &mut met, r).bm += idf * FIELD[0] * (K1 + 1.0) / (FIELD[0] + K1 * (1.0 - B + B * dl / avgdl));
                }
            }
            means.push(list);
            inners.push(inner);
        }
        if need == 0 { need = (1 << q.len().min(31)) - 1; }
        // what is known of a row; nothing for one not met
        let got = |r: u32| met_at.get(r as usize).and_then(|a| a.checked_sub(1)).map_or(&NOT_MET, |a| &met[a as usize]);
        // a pack's name alone does not make a thing the answer
        let whole = |r: u32| got(r).own & (need | HERE) == need | HERE;
        // nor does its pack alone make it the thing asked for, the last word of the question
        let hb = if head < 31 { need & 1 << head } else { 0 };
        let whole = |r: u32| whole(r) && got(r).mine & hb == hb;
        let pack = f.pack.as_ref();
        let kind = f.kind.as_ref().and_then(|k| KINDS.iter().position(|x| x == k)).map(|k| k as u32);
        // a hat is what is meant only when a piece worn is asked for
        let worn = q.iter().any(|w| crate::words::WORN.contains(&w.as_str()));
        // the best row of each design, found by a slot per design (one more than its place in `v`, 0 for none)
        let mut v: Vec<(u32, f32, f32, u32)> = Vec::with_capacity(seen.len());
        let mut at_design = vec![0u32; self.n];
        let bm_top = seen.iter().map(|r| got(*r).bm).fold(0.0, f32::max).max(1e-6);
        for r in seen {
            let s = got(r).total / sum_w;
            if got(r).bm <= 0.0 { continue; }
            let row = self.row(r);
            if !keep(&row, f, kind) || pack.is_some_and(|p| !p.contains(&r)) || !f.hide.is_empty() && f.hide.contains(&r) || f.with.as_ref().is_some_and(|w| !w.contains(&r)) { continue; }
            let k = row.bits & 15;
            let minor = kind.is_none() && named != Some(k as usize) && matches!(KINDS[k as usize], "texture" | "material" | "scene" | "font");
            // a flat card is seldom what is meant by the name of a thing
            let long = row.size.iter().copied().fold(0.0, f32::max);
            let card = row.tris > 0 && row.tris <= 16 && long > 0.0 && row.size.iter().any(|x| *x < long * 0.002);
            // BM25 has the length of a name in its own score
            let text = got(r).bm / bm_top;
            let order = text - if card { 0.15 } else { 0.0 } + if got(r).marks & HEADED != 0 { 0.06 } else { 0.0 } - if minor { 0.2 } else { 0.0 } - if row.bits >> 16 & 7 != 0 { 0.03 } else { 0.0 } - if row.bits >> 19 & 1 != 0 { 0.3 } else { 0.0 } - if row.bits >> 20 & 1 != 0 && !worn { 0.1 } else { 0.0 } - if row.bits >> 21 & 1 != 0 { NOT_A_PERSON } else { 0.0 } + if named == Some(k as usize) { 0.4 } else { 0.0 };
            // what has every word comes first, then what has something like each, then what lacks one
            let step = if whole(r) { 0 } else if got(r).held & need == need && got(r).mine & hb == hb { 1 } else if got(r).mine & hb == hb || got(r).held & hb == 0 { 2 } else { 3 } + minor as u32 + if named.is_some_and(|n| n != k as usize) { 4 } else { 0 };
            let d = &mut at_design[row.design as usize];
            if *d == 0 { v.push((u32::MAX, f32::MIN, 0.0, 0)); *d = v.len() as u32; }
            let e = &mut v[*d as usize - 1];
            if step < e.0 || step == e.0 && (order > e.1 + 1e-6 || ((order - e.1).abs() <= 1e-6 && r < e.3)) { *e = (step, order, s, r); }
        }
        // rows are unique, so the order is total and an unstable sort gives it
        let by = |a: &(u32, f32, f32, u32), b: &(u32, f32, f32, u32)| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)).then(a.3.cmp(&b.3));
        let sort = |v: &mut Vec<(u32, f32, f32, u32)>| v.sort_unstable_by(by);
        // what is counted below does not hang on the order unless the order changes what is marked: sorted once, at the end
        let late = !icon && !stings;
        // the last sort: near no pack, only the first `want` are read in order (the rest are counted, or not read)
        let last_sort = |v: &mut Vec<(u32, f32, f32, u32)>| {
            let k = want.max(1);
            if f.near.is_some() || v.len() <= k { return sort(v); }
            v.select_nth_unstable_by(k - 1, by);
            v[..k].sort_unstable_by(by);
        };
        // a picture as big as a screen is not an icon
        if !late { sort(&mut v); }
        if icon {
            for x in v.iter_mut().take(200) { if self.rec(x.3).facts.px.iter().any(|p| *p >= 1024) { x.1 -= 0.4; x.2 -= 0.4; } }
            sort(&mut v);
        }
        // asked for music, a short sound is a sting: below the tracks that answer as well, and not counted as one
        let mut short: HashMap<u32, u32> = HashMap::new();
        if stings {
            for x in v.iter_mut().take(400) {
                if KINDS[(self.row(x.3).bits & 15) as usize] != "sound" { continue; }
                let ms = self.rec(x.3).facts.ms;
                if ms > 0 && (ms as f32) < words::STING_SECS * 1000.0 { x.0 += 1; x.1 -= STING_W; short.insert(x.3, ms); }
            }
            sort(&mut v);
        }
        let whole = |r: u32| whole(r) && !short.contains_key(&r);
        let sort_of = |r: u32| KINDS[(self.row(r).bits & 15) as usize];
        let (mut count, mut without): ([usize; 16], HashMap<(&'static str, u32), usize>) = Default::default();
        for x in &v {
            if whole(x.3) { count[(self.row(x.3).bits & 15) as usize] += 1; continue; }
            let lack = need & !got(x.3).held;
            if lack.count_ones() == 1 { *without.entry((sort_of(x.3), lack.trailing_zeros())).or_default() += 1; }
        }
        let mut kinds: Vec<(&'static str, usize)> = (0..16).filter(|k| count[*k] > 0).map(|k| (KINDS[k], count[k])).collect();
        kinds.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        // a word alone names a thing more often than what is done with it
        if q.len() == 1 { if let Some(m) = kinds.iter().position(|k| k.0 == "model").filter(|m| kinds[*m].1 * 2 >= kinds[0].1) { kinds[..=m].rotate_right(1); } }
        // where several kinds have every word, what there is most of leads
        if let (None, None, Some((lead, _)), true) = (kind, named, kinds.first(), kinds.len() > 1) {
            for x in v.iter_mut().filter(|x| x.0 == 0 && sort_of(x.3) == *lead) { x.1 += 0.1; }
            last_sort(&mut v);
        } else if late { last_sort(&mut v); }
        // near some packs: within each step, theirs first, then the packs that go with them, then the rest
        let tiers: HashMap<u32, u8> = match f.near.as_ref() { Some(n) => v.iter().map(|x| (x.3, self.tier(x.3, n))).collect(), None => HashMap::new() };
        let looks = f.near.as_ref().map(|_| {
            let mut c = [0usize; 2];
            for x in v.iter().filter(|x| x.0 <= 1) { if let Some(t) = tiers.get(&x.3).filter(|t| **t < SAME) { c[*t as usize] += 1; } }
            c
        });
        // when neither the packs nor those that go with them have it, a look further off says too little to reorder by
        // a word like it in the packs' own names (a console for a terminal) comes before the word itself elsewhere
        if looks.is_some_and(|c| c[0] + c[1] > 0) { self.by_look(&mut v, |x| x.0.max(1), |x| x.3, &tiers, |x| got(x.3).marks & CALLED == 0 && !(x.0 == 1 && tiers.get(&x.3) == Some(&0) && (got(x.3).own | got(x.3).name_like) & need == need)); }
        // a thing named for the whole role (every word, in order) from any pack is shown, after the packs' own, when
        // theirs has none so named: weaker names in a nearer look do not bury it
        let role: Vec<&str> = q.iter().enumerate().filter(|(i, _)| *i < 31 && need >> i & 1 == 1).map(|(_, w)| w.as_str()).collect();
        if looks.is_some() && role.len() >= 2 {
            let named: Vec<usize> = (0..v.len().min(400)).filter(|i| whole(v[*i].3) && named_for(&self.name_of(v[*i].3), &role)).collect();
            if !named.iter().any(|i| tiers.get(&v[*i].3) == Some(&0)) {
                let lift: Vec<usize> = named.into_iter().take(LIFT).collect();
                let rows: Vec<(u32, f32, f32, u32)> = lift.iter().map(|i| v[*i]).collect();
                for i in lift.iter().rev() { v.remove(*i); }
                let at = v.iter().position(|x| tiers.get(&x.3) != Some(&0)).unwrap_or(v.len());
                for (k, x) in rows.into_iter().enumerate() { v.insert(at + k, x); }
            }
        }
        let designs: usize = kinds.iter().map(|k| k.1).sum();
        let top = v.iter().map(|x| x.2).fold(0.0, f32::max);
        let verdict = if designs > 0 { "strong" } else if v.first().is_some_and(|x| got(x.3).held & need == need) && top >= 0.5 { "near" } else if top >= 0.5 { "fair" } else { "none" };
        if verdict == "none" { v.truncate(if q.len() >= 4 { 6 } else { 3 }); }
        v.truncate(want);
        // what has every word is shown before what does not
        // (or, near some packs, has something like each in their own names)
        let mine_like = |x: &(u32, f32, f32, u32)| looks.is_some_and(|c| c[0] > 0) && x.0 == 1 && tiers.get(&x.3) == Some(&0) && (got(x.3).own | got(x.3).name_like) & need == need;
        v.sort_by_key(|x| !whole(x.3) && !mine_like(x));
        let kin: HashSet<u32> = v.iter().filter(|x| mine_like(x)).map(|x| x.3).collect();
        let mut hits: Vec<Hit> = v.into_iter().map(|(_, _, score, rec)| {
            let (mut lacks, mut near, mut part) = (vec![], vec![], vec![]);
            for (i, w) in q.iter().enumerate().take(31).filter(|(i, _)| need >> i & 1 == 1 && got(rec).own >> i & 1 == 0) {
                if got(rec).held >> i & 1 == 0 { lacks.push(w.clone()); continue; }
                let mut by: Vec<&Mean> = means[i].iter().filter(|m| m.close >= 0.6 && { let (_, at, n) = self.term(m.term); self.lists(at, n, rec) }).collect();
                by.sort_by(|a, b| b.close.total_cmp(&a.close).then(a.term.cmp(&b.term)));
                if let Some(m) = by.first() {
                    let t = (w.clone(), String::from_utf8_lossy(self.term(m.term).0).into_owned());
                    if inners[i].contains(&m.term) { part.push(t) } else { near.push(t) }
                }
            }
            let said = from_said.get(&rec).and_then(|(k, f, _)| Some(said?.field(*k, *f))).filter(|s| !s.is_empty());
            // a word it has only in its folder, materials or pack is said with where it was found
            let from = Some(&got(rec).from_file).filter(|x| **x != 0).filter(|x| (**x >> 40) < 31 && got(rec).named_in >> (**x >> 40) & 1 == 0)
                .map(|x| (where_from((*x >> 32 & 0xff) as u32), String::from_utf8_lossy(self.term((*x & 0xffff_ffff) as usize).0).into_owned()));
            let lent = from_said.get(&rec).is_some_and(|x| x.2);
            let other = tiers.get(&rec) == Some(&OTHER) && STYLED.contains(&sort_of(rec));
            Hit { rec, score, lacks, near, part, said, from, lent, other, kin: kin.contains(&rec), sting: short.get(&rec).copied().unwrap_or(0) }
        }).collect();
        // kinds to say were left out, when the question may have asked for too much
        let mut without: Vec<(&'static str, String, usize)> = without.into_iter().filter(|((k, _), _)| kind.is_none() && !matches!(*k, "texture" | "material" | "scene" | "font")).map(|((k, b), n)| (k, q[b as usize].clone(), n)).collect();
        without.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(b.0)));
        // a thing a person named or tagged with every word comes first, whatever its files are called
        let mut verdict = verdict;
        let mut lifted: Vec<u32> = Vec::new();
        for (r, ws) in &f.mine {
            if q.is_empty() || lifted.contains(r) { continue; }
            let named: Vec<String> = crate::util::words(&self.name_of(*r)).iter().map(|w| singular(w)).collect();
            if !q.iter().all(|w| ws.contains(w) || named.contains(w)) { continue; }
            let row = self.row(*r);
            if !keep(&row, f, kind) || f.hide.contains(r) || f.pack.as_ref().is_some_and(|p| !p.contains(r)) || f.with.as_ref().is_some_and(|w| !w.contains(r)) { continue; }
            lifted.push(*r);
        }
        if !lifted.is_empty() {
            let top = hits.first().map_or(1.0, |h| h.score) + 1.0;
            hits.retain(|h| !lifted.contains(&h.rec));
            let mine: Vec<Hit> = lifted.iter().map(|r| Hit { rec: *r, score: top, lacks: vec![], near: vec![], part: vec![], said: None, from: None, lent: false, other: false, kin: false, sting: 0 }).collect();
            hits.splice(0..0, mine);
            hits.truncate(want.max(lifted.len()));
            if matches!(verdict, "none" | "near" | "fair") { verdict = "all"; }
        }
        Answer { hits, verdict, unknown, slips, designs, kinds, without, looks, head: q.get(head).cloned() }
    }
    /// How near a row's packs are to those asked for: 0 theirs, 1 of the packs that go with them, `OTHER` else.
    /// A row's name, as written.
    pub fn name_of(&self, r: u32) -> String { String::from_utf8_lossy(self.raw(r).split(|b| *b == b'\t').nth(2).unwrap_or(&[])).into_owned() }
    /// A row's name as it is in index.tsv, its bytes.
    fn name_bytes(&self, r: u32) -> &[u8] { self.raw(r).split(|b| *b == b'\t').nth(2).unwrap_or(&[]) }
    pub fn tier(&self, r: u32, near: &HashMap<String, u8>) -> u8 {
        let line = self.raw(r);
        let col = |i: usize| line.split(|b| *b == b'\t').nth(i).unwrap_or(&[]);
        std::iter::once(col(3)).chain(col(16).split(|b| *b == b',')).filter_map(|p| near.get(std::str::from_utf8(p).ok()?).copied()).min().unwrap_or(OTHER)
    }
    /// Orders a ranked list by look within each of its steps: the rows of kinds with a look move up by their tier, the
    /// others (sounds, animations) keep their places. Rows that are `loose` matches go below the rest of their step, in
    /// their own order: a clamp near a pack does not come before a lamp of another.
    pub fn by_look<T: Copy>(&self, v: &mut [T], step: impl Fn(&T) -> u32, rec: impl Fn(&T) -> u32, tiers: &HashMap<u32, u8>, loose: impl Fn(&T) -> bool) {
        let styled = |r: u32| STYLED.contains(&KINDS[(self.row(r).bits & 15) as usize]);
        let mut i = 0;
        while i < v.len() {
            let mut j = i;
            while j < v.len() && step(&v[j]) == step(&v[i]) { j += 1; }
            let slots: Vec<usize> = (i..j).filter(|k| styled(rec(&v[*k]))).collect();
            let mut moved: Vec<T> = slots.iter().map(|k| v[*k]).collect();
            moved.sort_by_key(|x| if loose(x) { u8::MAX } else { tiers.get(&rec(x)).copied().unwrap_or(OTHER) });
            for (k, x) in slots.into_iter().zip(moved) { v[k] = x; }
            i = j;
        }
    }
    /// What has one word of a theme, through the same forms and groups as `find`: the index words it can mean (for
    /// matching pack names and labels), and the rows that have it themselves, in a name, part, folder or material or
    /// in what a describer wrote of them or their design, each with whether it is in its name.
    pub fn held_by(&self, w: &str, groups: &HashMap<String, Vec<String>>, plain: bool) -> Held { self.held_with(w, groups, plain, false) }
    /// The same, and with `tags` the rows whose own keywords have it too (`hockey` on a skate's scrape), not a measured word.
    pub fn held_with(&self, w: &str, groups: &HashMap<String, Vec<String>>, plain: bool, tags: bool) -> Held {
        let mut h = Held::default();
        let (means, inner) = self.meanings_in(w, groups, plain);
        let inside = Inside::new(w);
        for m in means.into_iter().filter(|m| m.close >= 0.6) {
            let (t, at, n) = self.term(m.term);
            let part = inner.contains(&m.term);
            // a word of three letters starts too many others to stand for them (lab, label)
            if w.len() < 4 && t.len() > w.len() && t.starts_with(w.as_bytes()) { continue; }
            h.words.push(String::from_utf8_lossy(t).into_owned());
            // a tag counts only as a file's own keyword: how a sound measured (loop, deep) is not what it is
            let tag = if tags && !crate::facts::sound::MEASURED.iter().any(|x| x.as_bytes() == t) { TAG } else { 0 };
            for (r, bits) in self.list(at, n) {
                let bits = if part && bits & NAME != 0 && !inside.has(self.name_bytes(r)) { bits & !(NAME | HEAD) } else { bits };
                if bits & (NAME | PART | FOLDER | SKIN | SORT | tag) == 0 { continue; }
                let e = h.rows.entry(r).or_insert(false);
                *e |= bits & NAME != 0;
            }
        }
        if let Some(s) = self.said.as_ref() {
            for (term, _) in alike(s, w, groups, plain).into_iter().filter(|x| x.1 .0 >= 0.6 && !(w.len() < 4 && s.name(x.0).len() > w.len() && s.name(x.0).starts_with(w.as_bytes()))) {
                for (k, _) in s.posts(term) {
                    for (r, _) in s.fan(k).filter(|r| (r.0 as usize) < self.n && r.1 <= crate::describe::DESIGN) { h.rows.entry(r).or_insert(false); }
                }
            }
        }
        h.words.sort();
        h
    }
    /// What a pack holds in place of a thing it has nothing called: of the sort its namesakes elsewhere are (`like`,
    /// best first: characters, buildings, vehicles, weapons), and its kind, nearest their look first; nothing when most of
    /// them are of no such sort. The sort, said as a word, and the rows, one a design.
    pub fn stand_ins(&self, like: &[u32], within: &HashSet<u32>, want: usize) -> (Option<&'static str>, Vec<u32>) {
        let Some(&first) = like.first() else { return (None, vec![]) };
        let kind = self.row(first).bits & 15;
        let like: Vec<u32> = like.iter().copied().filter(|r| self.row(*r).bits & 15 == kind).take(6).collect();
        let sort_of = |r: u32| { let s = self.rec(r).sort()?; SORTS.iter().position(|x| *x == s) };
        let mut count = [0usize; SORTS.len()];
        for r in &like { if let Some(s) = sort_of(*r) { count[s] += 1; } }
        let Some(sort) = (0..count.len()).max_by_key(|s| (count[*s], std::cmp::Reverse(*s))).filter(|s| count[*s] * 2 > like.len()) else { return (None, vec![]) };
        let b = self.part(5);
        let print = |r: u32| &b[r as usize * 32..][..32];
        let mut best: HashMap<u32, (f32, u32)> = HashMap::new();
        for &r in within {
            let row = self.row(r);
            if row.bits & 15 != kind || sort_of(r) != Some(sort) { continue; }
            let d = like.iter().filter_map(|l| facts::apart(print(*l), print(r))).fold(1.0f32, f32::min);
            let e = best.entry(row.design).or_insert((d, r));
            if d < e.0 || d == e.0 && r < e.1 { *e = (d, r); }
        }
        let mut v: Vec<(f32, u32)> = best.into_values().collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        (Some(SORTS[sort]), v.into_iter().take(want).map(|x| x.1).collect())
    }
    /// The rows whose own pack is this one (not those it only shares a file with).
    pub fn rows_of(&self, pack: &str) -> Vec<u32> {
        let mut best: Option<(usize, usize)> = None;
        for w in crate::util::words(pack) {
            let Some(i) = self.exact(&singular(&w)) else { return vec![] };
            let (_, at, n) = self.term(i);
            if best.is_none_or(|b| n < b.1) { best = Some((at, n)); }
        }
        let Some((at, n)) = best else { return vec![] };
        self.list(at, n).filter(|(r, b)| b & PACK != 0 && self.head(*r).3 == pack).map(|x| x.0).collect()
    }
    /// The rows with a word in the name of a folder they sit in.
    pub fn in_folder(&self, w: &str) -> Vec<u32> {
        let Some(i) = self.exact(w) else { return vec![] };
        let (_, at, n) = self.term(i);
        self.list(at, n).filter(|(_, b)| b & FOLDER != 0).map(|x| x.0).collect()
    }
    /// A row's line of index.tsv, as it is.
    pub fn raw(&self, r: u32) -> &[u8] {
        let b = &self.part(0)[r as usize * ROW..][..ROW];
        let at = u64::from_le_bytes(b[..8].try_into().unwrap()) as usize;
        let len = u32::from_le_bytes(b[32..36].try_into().unwrap()) as usize;
        self.tsv.bytes().get(at..at.saturating_add(len)).unwrap_or(&[])
    }
    /// Whether a word's list, which is in order, holds a record.
    fn lists(&self, at: usize, n: usize, rec: u32) -> bool {
        let b = &self.part(3)[at * 4..(at + n) * 4];
        let is = |i: usize| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap()) >> BITS;
        let (mut a, mut z) = (0, n);
        while a < z { let m = (a + z) / 2; if is(m) < rec { a = m + 1 } else { z = m } }
        a < n && is(a) == rec
    }
    /// The things most like one, one a design, nearest first, and how unlike each is.
    pub fn like(&self, r: u32, f: &Filter, want: usize) -> Option<Vec<(u32, f32)>> {
        let b = self.part(5);
        let of = |r: u32| &b[r as usize * 32..][..32];
        let (me, mine) = (of(r), self.row(r));
        if me[0] == 0 { return None; }
        let pack = f.pack.as_ref();
        let kind = f.kind.as_ref().and_then(|k| KINDS.iter().position(|x| x == k)).map(|k| k as u32).unwrap_or(mine.bits & 15);
        let mut best: HashMap<u32, (f32, u32)> = HashMap::new();
        for o in 0..self.n as u32 {
            let Some(d) = facts::apart(me, of(o)) else { continue };
            if d > 0.25 { continue; }
            let row = self.row(o);
            if row.design == mine.design || !keep(&row, f, Some(kind)) || f.hide.contains(&o) || f.with.as_ref().is_some_and(|w| !w.contains(&o)) || pack.is_some_and(|p| !p.contains(&o)) { continue; }
            let e = best.entry(row.design).or_insert((d, o));
            if d < e.0 { *e = (d, o); }
        }
        let mut v: Vec<(u32, f32)> = best.into_values().map(|(d, o)| (o, d)).collect();
        v.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        if let Some(n) = f.near.as_ref() {
            let tiers: HashMap<u32, u8> = v.iter().map(|x| (x.0, self.tier(x.0, n))).collect();
            self.by_look(&mut v, |_| 0, |x| x.0, &tiers, |_| false);
        }
        v.truncate(want);
        Some(v)
    }
    /// Everything the filter lets through, one a design, in the order of the index.
    pub fn every(&self, f: &Filter, want: usize) -> Answer {
        let pack = f.pack.as_ref();
        let kind = f.kind.as_ref().and_then(|k| KINDS.iter().position(|x| x == k)).map(|k| k as u32);
        let mut seen = HashSet::new();
        let mut v: Vec<u32> = (0..self.n as u32).filter(|r| { let row = self.row(*r); keep(&row, f, kind) && pack.is_none_or(|p| p.contains(r)) && !f.hide.contains(r) && f.with.as_ref().is_none_or(|w| w.contains(r)) && seen.insert(row.design) }).collect();
        let designs = v.len();
        v.truncate(want);
        Answer { hits: v.into_iter().map(|rec| Hit { rec, score: 1.0, ..Default::default() }).collect(), verdict: if designs > 0 { "all" } else { "none" }, designs, ..Default::default() }
    }
}

/// A sorted list of words: the index's, or a describer's.
pub trait Terms {
    fn count(&self) -> usize;
    fn name(&self, i: usize) -> &[u8];
    fn first_at(&self, w: &[u8]) -> usize {
        let (mut a, mut b) = (0, self.count());
        while a < b { let m = (a + b) / 2; if self.name(m) < w { a = m + 1 } else { b = m } }
        a
    }
    fn find(&self, w: &str) -> Option<usize> { let i = self.first_at(w.as_bytes()); (i < self.count() && self.name(i) == w.as_bytes()).then_some(i) }
}
impl Terms for Index {
    fn count(&self) -> usize { self.terms() }
    fn name(&self, i: usize) -> &[u8] { self.term(i).0 }
}
/// The words of a list a question word can mean, and how close each is: itself, its group, its long form, its other
/// forms, and longer words it starts. `like`: only something like it.
fn alike<T: Terms>(t: &T, w: &str, groups: &HashMap<String, Vec<String>>, plain: bool) -> HashMap<usize, (f32, bool)> {
    let mut m: HashMap<usize, (f32, bool)> = HashMap::new();
    let mut put = |i: usize, v: f32, like: bool| { let e = m.entry(i).or_insert((0.0, true)); if v > e.0 { e.0 = v; } e.1 &= like; };
    if let Some(i) = t.find(w) { put(i, 1.0, false); }
    if !plain {
        for s in groups.get(w).into_iter().flatten() { if let Some(i) = t.find(s) { put(i, 0.8, true); } }
        for (s, long) in words::SHORT { if *s == w { for l in long.split(' ') { if let Some(i) = t.find(l) { put(i, 0.8, long.contains(' ')); } } } }
    }
    // other forms of the word: only terms that start the same can be one, and they stand together
    if w.len() >= 4 && w.is_ascii() {
        let mine = words::forms(w);
        let mut i = t.first_at(&w.as_bytes()[..3]);
        while i < t.count() && t.name(i).starts_with(&w.as_bytes()[..3]) {
            if let Ok(x) = std::str::from_utf8(t.name(i)) {
                if x != w { if let Some(bends) = words::meet(&mine, &words::forms(x)) { put(i, if bends { 0.85 } else { 0.7 }, false); } }
            }
            i += 1;
        }
        if !plain { for f in mine.0.iter().skip(1) { for s in groups.get(f).into_iter().flatten() { if let Some(i) = t.find(s) { put(i, 0.65, true); } } } }
    }
    if w.len() >= 3 {
        let mut i = t.first_at(w.as_bytes());
        while i < t.count() && t.name(i).starts_with(w.as_bytes()) {
            let rest = &t.name(i)[w.len()..];
            // three letters start too many words (war, warning) for one to stand for them unless it goes on as one
            let close = if w.len() < 4 && !goes_on(t, w.as_bytes(), rest) { STARTS } else if rest.len() <= 3 { 0.75 } else { 0.6 };
            if !rest.is_empty() && !crate::index::two_word_tag(t.name(i)) { put(i, close, true); }
            i += 1;
        }
    }
    m
}
/// How close a word is to a short one it merely starts with: it counts a little and is not taken to have the word.
const STARTS: f32 = 0.5;
/// Whether what follows a word in a longer one makes an ending of it (running, bedding, guns) or is a word of the
/// list (gunshot).
fn goes_on<T: Terms>(t: &T, w: &[u8], rest: &[u8]) -> bool {
    matches!(rest, b"s" | b"es" | b"er" | b"ed" | b"ing")
        || rest.first() == w.last() && matches!(rest.get(1..), Some(b"ed" | b"ing"))
        || rest.len() >= 3 && std::str::from_utf8(rest).is_ok_and(|r| t.find(r).is_some())
}

pub fn keep(row: &Row, f: &Filter, kind: Option<u32>) -> bool {
    let long = row.size.iter().copied().fold(0.0, f32::max);
    kind.is_none_or(|k| row.bits & 15 == k)
        && (f.kinds == 0 || f.kinds >> (row.bits & 15) & 1 != 0)
        && f.size.is_none_or(|(a, b)| {
            let fits = |m: f32| m > 0.0 && m >= a && m <= b;
            match row.bits >> 16 & 7 { 1 => fits(long * 100.0), 2 => fits(long * 0.01), 4 => fits(long) || fits(long * 100.0), _ => fits(long) }
        })
        && f.tris.is_none_or(|t| row.tris > 0 && row.tris <= t)
        && (!f.collider || row.bits & 16 != 0)
        && (!f.in_game || row.bits & 64 != 0)
}

pub fn groups() -> HashMap<String, Vec<String>> {
    let own = std::fs::read_to_string(home().join("synonyms.txt")).unwrap_or_default();
    let mut m: HashMap<String, Vec<String>> = HashMap::new();
    for g in words::GROUPS.iter().copied().chain(own.lines().filter(|l| !l.starts_with('#') && !l.contains(':'))) { join(&mut m, g); }
    m
}
/// Adds a group of words that stand for each other.
fn join(m: &mut HashMap<String, Vec<String>>, g: &str) {
    let ws: Vec<String> = g.split_whitespace().map(|w| singular(&w.to_lowercase())).collect();
    for w in &ws {
        let e = m.entry(w.clone()).or_default();
        for x in ws.iter().filter(|x| *x != w) { if !e.contains(x) { e.push(x.clone()); } }
    }
}
/// For a word, the sorts in which other words answer for it, and those words: `words::KINDS_OF` and the lines of
/// `synonyms.txt` in its form (`SORT: WORD... / KIND...`).
pub fn kinds() -> HashMap<String, Vec<(String, Vec<String>)>> {
    let own = std::fs::read_to_string(home().join("synonyms.txt")).unwrap_or_default();
    let mut m: HashMap<String, Vec<(String, Vec<String>)>> = HashMap::new();
    let low = |s: &str| s.split_whitespace().map(|w| singular(&w.to_lowercase())).collect::<Vec<String>>();
    for l in words::KINDS_OF.iter().copied().chain(own.lines().filter(|l| !l.starts_with('#'))) {
        let Some((sort, rest)) = l.split_once(':') else { continue };
        let (sort, (words, kinds)) = (low(sort), rest.split_once('/').unwrap_or((rest, "")));
        let (words, kinds) = (low(words), low(kinds));
        let [sort] = sort.as_slice() else { continue };
        for w in &words { m.entry(w.clone()).or_default().push((sort.clone(), words.iter().chain(&kinds).filter(|x| *x != w).cloned().collect())); }
    }
    m
}
/// Whether a name says every word of a role, in order: each a word of its own, or two of them written as one.
fn named_for(name: &str, role: &[&str]) -> bool {
    let n: Vec<String> = crate::util::words(name).iter().map(|w| singular(w)).collect();
    let (mut at, mut k) = (0, 0);
    while k < role.len() {
        let two = role.get(k + 1).map(|b| singular(&format!("{}{b}", role[k])));
        let Some(p) = n[at..].iter().position(|w| w == role[k] || two.as_ref() == Some(w)) else { return false };
        k += if two.as_ref() == Some(&n[at + p]) { 2 } else { 1 };
        at += p + 1;
    }
    true
}
/// Whether one word of a name, or the long form of a short one, has a word inside it.
fn word_inside(name: &str, w: &str) -> bool {
    crate::util::words(name).iter().any(|x| x.contains(w) || words::SHORT.iter().any(|(s, l)| s == x && l.contains(w)))
}
/// Whether one word of a name (or the long form of a short one) has a word inside it: a word found inside two name
/// words joined (stall in Stairs_Tall) is in neither. The same as `word_inside`, for one word asked of many names: an ASCII name (nearly all are) is split where it lies, as
/// `util::words` splits it, with nothing made; any other is given to `word_inside`.
struct Inside<'a> { w: &'a str, shorts: Vec<&'static str>, fast: bool }
impl<'a> Inside<'a> {
    fn new(w: &'a str) -> Self {
        let shorts = words::SHORT.iter().filter(|(_, l)| l.contains(w)).map(|(s, _)| *s).collect();
        Inside { w, shorts, fast: !w.is_empty() && w.bytes().all(|b| b.is_ascii() && !b.is_ascii_uppercase()) }
    }
    fn has(&self, name: &[u8]) -> bool {
        if !self.fast || !name.is_ascii() { return word_inside(&String::from_utf8_lossy(name), self.w); }
        let w = self.w.as_bytes();
        let hit = |x: &[u8]| x.windows(w.len()).any(|y| y.eq_ignore_ascii_case(w)) || self.shorts.iter().any(|s| x.eq_ignore_ascii_case(s.as_bytes()));
        let c = name;
        let mut start: Option<usize> = None;
        for i in 0..c.len() {
            let ch = c[i];
            if !ch.is_ascii_alphanumeric() {
                if let Some(s) = start.take() { if hit(&c[s..i]) { return true; } }
                continue;
            }
            match start {
                None => start = Some(i),
                Some(s) => {
                    let p = c[i - 1];
                    let next_lower = c.get(i + 1).is_some_and(|n| n.is_ascii_lowercase());
                    let cut = (p.is_ascii_lowercase() && ch.is_ascii_uppercase()) || (p.is_ascii_uppercase() && ch.is_ascii_uppercase() && next_lower) || (p.is_ascii_alphabetic() != ch.is_ascii_alphabetic());
                    if cut { if hit(&c[s..i]) { return true; } start = Some(i); }
                }
            }
        }
        start.is_some_and(|s| hit(&c[s..]))
    }
}
/// How many letters must be put in, left out, changed or swapped with the next to make one word the other.
fn slip(a: &[u8], b: &[u8]) -> usize {
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() { for j in 0..=b.len() {
        d[i][j] = if i == 0 { j } else if j == 0 { i } else {
            let mut m = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + (a[i - 1] != b[j - 1]) as usize);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] { m = m.min(d[i - 2][j - 2] + 1); }
            m
        };
    } }
    d[a.len()][b.len()]
}
fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    let (first, last) = (n[0], n.len() - 1);
    let mut at = 0;
    while at + last < h.len() {
        let k = h[at..h.len() - last].iter().position(|c| *c == first)?;
        at += k;
        if &h[at..at + n.len()] == n { return Some(at); }
        at += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{named_for, slip, word_inside, Inside};
    #[test]
    fn a_name_is_for_the_whole_role_when_it_says_every_word_in_order() {
        assert!(named_for("SM_Prop_Market_Stall_01", &["market", "stall"]));
        assert!(named_for("SM_Prop_MarketStalls_02", &["market", "stall"]), "written as one, and plural");
        assert!(named_for("SM_Prop_Market_Fruit_Stall_01", &["market", "stall"]), "a word between");
        assert!(!named_for("SM_Prop_Stall_Market_01", &["market", "stall"]), "out of order");
        assert!(!named_for("SM_Veh_Cart_01", &["market", "stall"]));
    }
    #[test]
    fn inside_says_what_word_inside_says() {
        let names = ["SM_Bld_House_Stairs_Tall_01", "SM_Prop_Cart_HotDog", "SM_Prop_Bookstall_01", "Veh_Pickup", "HTMLParser2Go", "ABCdef",
            "wall", "StoneWall", "Stone_Wall-02b", "WALLs", "x", "", "__", "9Lives", "A1B2c3", "fx_FireWall", "Chr_Knight", "Café_Wall", "naïve-stall",
            "UIButton", "btnPlay", "sfx Hit", "ico_wep", "Bldg_A", "chrome", "Wpn_Axe", "aA", "Aa", "AAa", "aAA", "a-a"];
        let ws = ["wall", "stall", "dog", "vehicle", "build", "character", "go", "parser", "a", "aa", "2", "b2c", "effect", "e", "hit", "sound", "icon", "on", "weapon", "café", "Wall", ""];
        for n in names { for w in ws { assert_eq!(Inside::new(w).has(n.as_bytes()), word_inside(n, w), "{n} {w}"); } }
    }
    #[test]
    fn a_word_inside_a_name_stays_inside_one_of_its_words() {
        assert!(!word_inside("SM_Bld_House_Stairs_Tall_01", "stall"), "stairs and tall joined hold no stall");
        assert!(word_inside("SM_Prop_Cart_HotDog", "dog"));
        assert!(word_inside("SM_Prop_Bookstall_01", "stall"));
    }
    #[test]
    fn slips() {
        for (a, b, n) in [("tresure", "treasure", 1), ("barell", "barrel", 2), ("craet", "crate", 1), ("crate", "crate", 0), ("", "abc", 3), ("sword", "words", 2)] { assert_eq!(slip(a.as_bytes(), b.as_bytes()), n, "{a} {b}"); }
    }
    #[test]
    fn a_result_line_says_what_it_is_without_search_words_or_an_unset_mood() {
        let s = |t: &str| super::Is { text: t, like: None }.short();
        assert_eq!(s("what: oak barrel; also: cask, keg; use: prop; style: pirate; mood: -; look: wet wood"), "what: oak barrel; use: prop; style: pirate; look: wet wood");
        assert_eq!(s("what: hut; also: a; b; mood: gloomy; look: thatch"), "what: hut; mood: gloomy; look: thatch", "a mood that is set stays; what spills out of also goes with it");
        assert_eq!(s("a hut with no fields"), "a hut with no fields");
    }
}
