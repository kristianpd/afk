//! Searching: read only the word lists a question needs, score, keep one result per design.
use crate::index::{Rec, BITS, FOLDER, HEAD, KINDS, MAGIC, NAME, PACK, PARTS, ROW, TAG};
use crate::facts;
use crate::util::*;
use crate::words;
use std::collections::{HashMap, HashSet};

pub struct Index { tsv: Map, bin: Map, pub n: usize, parts: [(usize, usize); PARTS] }
#[derive(Clone, Copy)]
pub struct Row { pub size: [f32; 3], pub tris: u32, pub bits: u32, pub design: u32 }

#[derive(Default)]
pub struct Filter { pub kind: Option<String>, pub size: Option<(f32, f32)>, pub tris: Option<u32>, pub collider: bool, pub twin: bool, pub in_game: bool, pub pack: Option<String>, pub plain: bool, pub hide: HashSet<u32>, pub like: HashSet<u32>, pub with: Option<HashSet<u32>> }
pub struct Hit { pub rec: u32, pub score: f32 }
pub struct Answer { pub hits: Vec<Hit>, pub verdict: &'static str, pub unknown: Vec<String>, pub designs: usize }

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
        Ok(Index { n: w(1), tsv, bin, parts })
    }
    fn part(&self, i: usize) -> &[u8] { let (o, n) = self.parts[i]; &self.bin.bytes()[o..o + n] }
    pub fn row(&self, r: u32) -> Row {
        let b = &self.part(0)[r as usize * ROW..][..ROW];
        let u = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let f = |o: usize| f32::from_bits(u(o));
        Row { size: [f(8), f(12), f(16)], tris: u(20), bits: u(24), design: u(28) }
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
    /// Records whose id starts with the given hex digits.
    pub fn by_id(&self, hex: &str) -> Vec<u32> {
        if hex.is_empty() || hex.len() > 8 { return vec![]; }
        let Ok(v) = u32::from_str_radix(hex, 16) else { return vec![] };
        let shift = 4 * (8 - hex.len() as u32);
        let (lo, hi) = ((v as u64) << shift, ((v as u64 + 1) << shift) - 1);
        let b = self.part(4);
        let id = |i: usize| u32::from_le_bytes(b[i * 8..i * 8 + 4].try_into().unwrap()) as u64;
        let (mut a, mut z) = (0, b.len() / 8);
        while a < z { let m = (a + z) / 2; if id(m) < lo { a = m + 1 } else { z = m } }
        (a..b.len() / 8).take_while(|i| id(*i) <= hi).map(|i| u32::from_le_bytes(b[i * 8 + 4..i * 8 + 8].try_into().unwrap())).collect()
    }
    /// Every record with exactly this name.
    pub fn called(&self, name: &str) -> Vec<u32> {
        let mut out: Option<HashSet<u32>> = None;
        for w in crate::util::words(name) {
            if w.len() <= 2 && w.starts_with('0') { continue; }
            let Some(i) = self.exact(&singular(&w)) else { continue };
            let (_, at, n) = self.term(i);
            let s: HashSet<u32> = self.list(at, n).filter(|(_, b)| b & crate::index::NAME != 0).map(|(r, _)| r).collect();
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
        let mut out: Option<HashSet<u32>> = None;
        for w in crate::util::words(words) {
            let Some(i) = self.exact(&singular(&w)) else { return HashSet::new() };
            let (_, at, n) = self.term(i);
            let s: HashSet<u32> = self.list(at, n).filter(|(_, b)| b & PACK != 0).map(|(r, _)| r).collect();
            out = Some(match out { None => s, Some(o) => o.intersection(&s).copied().collect() });
        }
        out.unwrap_or_default()
    }
    /// The index words a question word can mean, each with how close it is.
    fn meanings(&self, w: &str, groups: &HashMap<String, Vec<String>>, plain: bool) -> Vec<(usize, f32)> {
        let mut m: HashMap<usize, f32> = HashMap::new();
        let mut put = |i: usize, v: f32| { let e = m.entry(i).or_insert(0.0); if v > *e { *e = v; } };
        if let Some(i) = self.exact(w) { put(i, 1.0); }
        if !plain {
            for s in groups.get(w).into_iter().flatten() { if let Some(i) = self.exact(s) { put(i, 0.8); } }
            for (s, long) in words::SHORT { if *s == w { for l in long.split(' ') { if let Some(i) = self.exact(l) { put(i, 0.8); } } } }
        }
        // other forms of the word: only terms that start the same can be one, and they stand together
        if w.len() >= 4 && w.is_ascii() {
            let mine = words::forms(w);
            let mut i = self.lower(&w.as_bytes()[..3]);
            while i < self.terms() && self.term(i).0.starts_with(&w.as_bytes()[..3]) {
                if let Ok(t) = std::str::from_utf8(self.term(i).0) {
                    if t != w { if let Some(bends) = words::meet(&mine, &words::forms(t)) { put(i, if bends { 0.85 } else { 0.7 }); } }
                }
                i += 1;
            }
            if !plain { for f in mine.0.iter().skip(1) { for s in groups.get(f).into_iter().flatten() { if let Some(i) = self.exact(s) { put(i, 0.65); } } } }
        }
        if w.len() >= 3 {
            let mut i = self.lower(w.as_bytes());
            while i < self.terms() && self.term(i).0.starts_with(w.as_bytes()) {
                let extra = self.term(i).0.len() - w.len();
                if extra > 0 { put(i, if extra <= 3 { 0.75 } else { 0.6 }); }
                i += 1;
            }
        }
        if w.len() >= 4 {
            // one pass over the word list: endings, and then the middle of words
            let (names, dict) = (self.part(2), self.part(1));
            let start = |i: usize| u32::from_le_bytes(dict[i * 16 + 12..i * 16 + 16].try_into().unwrap()) as usize;
            let mut at = 0;
            while let Some(k) = find(&names[at..], w.as_bytes()) {
                let pos = at + k;
                at = pos + w.len();
                let (mut a, mut b) = (0, self.terms());
                while a < b { let m = (a + b) / 2; if start(m) <= pos { a = m + 1 } else { b = m } }
                if start(a - 1) == pos { continue; }
                put(a - 1, if names.get(at) == Some(&b'\n') { 0.65 } else { 0.35 });
            }
        }
        m.into_iter().collect()
    }

    pub fn find(&self, question: &str, f: &Filter, want: usize) -> Answer {
        let groups = groups();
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
        let mut total = vec![0f32; self.n];
        let mut now = vec![0f32; self.n];
        let mut seen: Vec<u32> = Vec::new();
        let mut headed: HashSet<u32> = HashSet::new();
        let (mut sum_w, mut unknown) = (0f32, Vec::new());
        // a pair that names one thing ("guard tower" for guardtower) answers both of its words
        for (i, w) in q.iter().enumerate() {
            let mut list = self.meanings(w, &groups, f.plain);
            let direct: usize = list.iter().filter(|(_, v)| *v == 1.0).map(|(t, _)| self.term(*t).2).sum();
            for pair in [i.checked_sub(1).map(|p| format!("{}{w}", q[p])), q.get(i + 1).map(|n| format!("{w}{n}"))].into_iter().flatten() {
                if let Some(t) = self.exact(&pair) { list.push((t, 1.0)); }
                if !f.plain { for s in groups.get(&pair).into_iter().flatten() { if let Some(t) = self.exact(s) { list.push((t, 0.8)); } } }
            }
            // rarer words say more, within limits; a word nothing carries counts as a rare one
            let rare = ((self.n as f32 + 1.0) / (direct as f32 + 1.0)).ln().clamp(1.0, 9.0);
            let mut weight = 0.7 + 0.06 * rare;
            let last = i == head;
            if last && q.len() > 1 { weight *= 1.15; }
            if words::kind_word(w) && q.len() > 1 { weight *= 0.35; }
            if list.is_empty() { unknown.push(w.clone()); }
            sum_w += weight;
            let mut touched: Vec<u32> = Vec::new();
            for (t, close) in list {
                let (_, at, n) = self.term(t);
                for (r, bits) in self.list(at, n) {
                    let place = if bits & NAME != 0 { 1.0 } else if bits & FOLDER != 0 { 0.55 } else if bits & TAG != 0 { 0.65 } else { 0.4 };
                    let v = close * place;
                    let c = &mut now[r as usize];
                    if *c == 0.0 { touched.push(r); }
                    if v > *c { *c = v; }
                    if last && bits & HEAD != 0 && close >= 0.75 { headed.insert(r); }
                }
            }
            for r in touched {
                let c = &mut total[r as usize];
                if *c == 0.0 { seen.push(r); }
                *c += now[r as usize] * weight;
                now[r as usize] = 0.0;
            }
        }
        let pack = f.pack.as_ref().map(|p| self.in_pack(p));
        let kind = f.kind.as_ref().and_then(|k| KINDS.iter().position(|x| x == k)).map(|k| k as u32);
        let mut best: HashMap<u32, (f32, f32, u32)> = HashMap::new();
        for r in seen {
            let s = total[r as usize] / sum_w;
            if s < 0.15 { continue; }
            let row = self.row(r);
            if !keep(&row, f, kind) || pack.as_ref().is_some_and(|p| !p.contains(&r)) || f.hide.contains(&r) || f.with.as_ref().is_some_and(|w| !w.contains(&r)) { continue; }
            let k = row.bits & 15;
            let minor = kind.is_none() && named != Some(k as usize) && matches!(KINDS[k as usize], "texture" | "material" | "scene" | "font");
            // a flat card is seldom what is meant by the name of a thing
            let long = row.size.iter().copied().fold(0.0, f32::max);
            let card = row.tris > 0 && row.tris <= 16 && long > 0.0 && row.size.iter().any(|x| *x < long * 0.002);
            let order = s - if card { 0.15 } else { 0.0 } + if headed.contains(&r) { 0.06 } else { 0.0 } - 0.006 * (row.bits >> 8 & 255) as f32 - if minor { 0.2 } else { 0.0 } - if row.bits >> 16 & 7 != 0 { 0.03 } else { 0.0 } + if f.like.contains(&r) { 0.08 } else { 0.0 } + if named == Some(k as usize) { 0.4 } else { 0.0 };
            let e = best.entry(row.design).or_insert((f32::MIN, 0.0, 0));
            if order > e.0 + 1e-6 || ((order - e.0).abs() <= 1e-6 && r < e.2) { *e = (order, s, r); }
        }
        let mut v: Vec<(u32, (f32, f32, u32))> = best.into_iter().collect();
        v.sort_by(|a, b| b.1 .0.total_cmp(&a.1 .0).then(a.1 .2.cmp(&b.1 .2)));
        // a picture as big as a screen is not an icon
        if icon {
            for x in v.iter_mut().take(200) { if self.rec(x.1 .2).facts.px.iter().any(|p| *p >= 1024) { x.1 .0 -= 0.4; x.1 .1 -= 0.4; } }
            v.sort_by(|a, b| b.1 .0.total_cmp(&a.1 .0).then(a.1 .2.cmp(&b.1 .2)));
        }
        let top = v.iter().map(|x| x.1 .1).fold(0.0, f32::max);
        let designs = v.iter().filter(|x| x.1 .1 >= if top >= 0.75 { 0.75 } else { 0.5 }).count();
        let verdict = if top >= 0.75 { "strong" } else if top >= 0.5 { "fair" } else { "none" };
        if verdict == "none" { v.truncate(if q.len() >= 4 { 6 } else { 3 }); }
        v.truncate(want);
        Answer { hits: v.into_iter().map(|(_, (_, score, rec))| Hit { rec, score }).collect(), verdict, unknown, designs }
    }
    /// The things most like one, one a design, nearest first, and how unlike each is.
    pub fn like(&self, r: u32, f: &Filter, want: usize) -> Option<Vec<(u32, f32)>> {
        let b = self.part(5);
        let of = |r: u32| &b[r as usize * 32..][..32];
        let (me, mine) = (of(r), self.row(r));
        if me[0] == 0 { return None; }
        let pack = f.pack.as_ref().map(|p| self.in_pack(p));
        let kind = f.kind.as_ref().and_then(|k| KINDS.iter().position(|x| x == k)).map(|k| k as u32).unwrap_or(mine.bits & 15);
        let mut best: HashMap<u32, (f32, u32)> = HashMap::new();
        for o in 0..self.n as u32 {
            let Some(d) = facts::apart(me, of(o)) else { continue };
            if d > 0.25 { continue; }
            let row = self.row(o);
            if row.design == mine.design || !keep(&row, f, Some(kind)) || f.hide.contains(&o) || f.with.as_ref().is_some_and(|w| !w.contains(&o)) || pack.as_ref().is_some_and(|p| !p.contains(&o)) { continue; }
            let e = best.entry(row.design).or_insert((d, o));
            if d < e.0 { *e = (d, o); }
        }
        let mut v: Vec<(u32, f32)> = best.into_values().map(|(d, o)| (o, d)).collect();
        v.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        v.truncate(want);
        Some(v)
    }
    /// Everything the filter lets through, one a design, in the order of the index.
    pub fn every(&self, f: &Filter, want: usize) -> Answer {
        let pack = f.pack.as_ref().map(|p| self.in_pack(p));
        let kind = f.kind.as_ref().and_then(|k| KINDS.iter().position(|x| x == k)).map(|k| k as u32);
        let mut seen = HashSet::new();
        let mut v: Vec<u32> = (0..self.n as u32).filter(|r| { let row = self.row(*r); keep(&row, f, kind) && pack.as_ref().is_none_or(|p| p.contains(r)) && !f.hide.contains(r) && f.with.as_ref().is_none_or(|w| w.contains(r)) && seen.insert(row.design) }).collect();
        v.sort_by_key(|r| !f.like.contains(r));
        let designs = v.len();
        v.truncate(want);
        Answer { hits: v.into_iter().map(|rec| Hit { rec, score: 1.0 }).collect(), verdict: if designs > 0 { "all" } else { "none" }, unknown: vec![], designs }
    }
}

pub fn keep(row: &Row, f: &Filter, kind: Option<u32>) -> bool {
    let long = row.size.iter().copied().fold(0.0, f32::max);
    kind.is_none_or(|k| row.bits & 15 == k)
        && f.size.is_none_or(|(a, b)| {
            let fits = |m: f32| m > 0.0 && m >= a && m <= b;
            match row.bits >> 16 & 7 { 1 => fits(long * 100.0), 2 => fits(long * 0.01), 4 => fits(long) || fits(long * 100.0), _ => fits(long) }
        })
        && f.tris.is_none_or(|t| row.tris > 0 && row.tris <= t)
        && (!f.collider || row.bits & 16 != 0)
        && (!f.twin || row.bits & 32 != 0)
        && (!f.in_game || row.bits & 64 != 0)
}

fn groups() -> HashMap<String, Vec<String>> {
    let own = std::fs::read_to_string(home().join("synonyms.txt")).unwrap_or_default();
    let mut m: HashMap<String, Vec<String>> = HashMap::new();
    for g in words::GROUPS.iter().copied().chain(own.lines().filter(|l| !l.starts_with('#'))) {
        let ws: Vec<String> = g.split_whitespace().map(|w| singular(&w.to_lowercase())).collect();
        for w in &ws { m.entry(w.clone()).or_default().extend(ws.iter().filter(|x| *x != w).cloned()); }
    }
    m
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
