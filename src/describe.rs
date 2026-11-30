//! Words for what a thing is, written by a describer: any model looks at afk's sheets and says what each thing is,
//! its use, style, mood and look; afk keeps the words and searches them beside the names.
//! `words/NAME.tsv` in the afk folder holds one describer's words, a line an asset: `id TAB words`. Beside it
//! `.NAME.cache` is made from it and the index, so a search reads only the lists its words need.
use crate::search::{Index, Terms};
use crate::facts;
use crate::index::family;
use crate::util::{home, is_num, singular, write_atomic, Map};
use crate::words;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

pub const HELP: &str = "Describing assets for afk: you look at numbered pictures and write a few words for what each thing is.

The loop:
  1. afk describe todo [-p PACK] [-k KIND] [-n 36] --by NAME
     prints the sheet's path (sheet: PATH; several sheets each say which numbers they hold), then a line a number:
     number TAB id TAB name TAB kind TAB pack TAB what is measured. Look at the sheet; a line marked (no picture)
     is written from its name and what is measured. It prints done when nothing is left.
  2. Write one line an asset, id TAB words, into a file (or stdin), in this format:
     what: <plain noun phrase, the thing as a player would name it>; also: <2-4 other words people search for>; use: <its role: wall piece, floor tile, door, prop, hero weapon, enemy, decoration, effect...>; style: <genre/era: medieval fantasy, pirate, gothic horror, sci-fi...>; mood: <1-2 words, or ->; look: <material and condition: mossy stone, rusty iron, clean wood>
  3. afk describe add FILE.tsv --by NAME   (or - for stdin): stores them; a bad line is said and skipped.
  4. Run todo again, until it says done.
  On a machine signed in to an afk server (afk login), the same commands describe the server's library.

Rules:
  - Describe what is drawn, not the file name.
  - If the picture is unclear, say what: unclear rather than guess.
  - Never more than ~25 words per asset.
  - One line for each number; the words of a group's main asset also stand for its variants.
  - A model drawn grey has no picture of its own: describe its shape and say look: untextured.
  - Look at every sheet; never write words from the names alone.

Which model, and how (measured on 36 assets, judged blind):
  - A mid-size vision model on one sheet of 36 (the default) describes as well as one picture at a time,
    at about a tenth of the calls. A larger model is no better; the smallest invents details.
  - Call the describer by the model's name (--by NAME), so describers can be compared later.

Example:
  0a1b2c3d\twhat: wooden barrel; also: cask, keg, container; use: prop; style: medieval fantasy; mood: -; look: clean wood, iron bands

NAME is the describer (default: default); several can be kept side by side, and every one's words are searched
together. To stop searching a describer's words, move words/NAME.tsv out of afk's home.
";

pub fn dir() -> PathBuf { home().join("words") }
pub fn file(name: &str) -> PathBuf { dir().join(format!("{name}.tsv")) }
/// One describer's words are changed by one `add` at a time: several describers working at once lose nothing.
pub struct Lock(PathBuf);
impl Drop for Lock { fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); } }
pub fn lock(name: &str) -> Result<Lock, String> {
    let p = dir().join(format!(".{name}.lock"));
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    for _ in 0..1200 {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(_) => return Ok(Lock(p)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // a lock left by an add that died is taken over after two minutes
                let old = std::fs::metadata(&p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 120);
                if old { let _ = std::fs::remove_file(&p); continue; }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => return Err(format!("{}: {e}", p.display())),
        }
    }
    Err(format!("{} is held by another add; if none is running, delete it", p.display()))
}
fn cache_file(name: &str) -> PathBuf { dir().join(format!(".{name}.cache")) }
/// A describer's name: letters, digits, - and _, and not `none`.
pub fn check(name: &str) -> Result<(), String> {
    if name.is_empty() || name == "none" || !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) { return Err(format!("describer {name:?}: letters, digits, - and _ (and not none)")); }
    Ok(())
}
/// The describers there are, by name.
pub fn all() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir()).into_iter().flatten().flatten().filter_map(|e| {
        let n = e.file_name().to_string_lossy().into_owned();
        n.strip_suffix(".tsv").filter(|s| check(s).is_ok() && e.path().is_file()).map(String::from)
    }).collect();
    v.sort();
    v
}
/// An id as afk prints it: eight hex digits.
pub fn hex(s: &str) -> Option<u32> { if s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit()) { u32::from_str_radix(s, 16).ok() } else { None } }
/// Words on one short line: no tabs or line breaks, single spaces, trimmed.
pub fn tidy(s: &str) -> String { s.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ") }
/// The lines of a words file, the last for an id kept; lines that are not `id TAB words` are passed over.
pub fn read(t: &str) -> BTreeMap<u32, String> {
    t.lines().filter_map(|l| { let (id, w) = l.split_once('\t')?; let w = tidy(w); Some((hex(id.trim())?, w)).filter(|x| !x.1.is_empty()) }).collect()
}
/// The search words of a description, each with the field (counted from 0, split at `;`) it came from first.
/// A field's label (`what:`) is not one of them.
pub fn terms(text: &str) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    let mut seen = HashSet::new();
    for (f, part) in text.split(';').enumerate() {
        let part = match part.split_once(':') { Some((l, rest)) if !l.trim().is_empty() && l.trim().chars().all(|c| c.is_alphabetic()) => rest, _ => part };
        let ws: Vec<String> = crate::util::words(part).into_iter().filter(|w| !words::STOP.contains(&w.as_str())).collect();
        let mut put = |t: String| { if !t.is_empty() && seen.insert(t.clone()) { out.push((t, f as u32)); } };
        for (i, w) in ws.iter().enumerate() {
            if is_num(w) && w.starts_with('0') { continue; }
            put(singular(w));
            for (_, long) in words::SHORT.iter().filter(|(s, _)| s == w) { for l in long.split(' ') { put(l.to_string()); } }
            if let Some(n) = ws.get(i + 1) { put(singular(&format!("{w}{n}"))); }
        }
    }
    out
}

fn stamp(p: &std::path::Path) -> [u64; 2] {
    let Ok(m) = std::fs::metadata(p) else { return [0; 2] };
    [m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos() as u64).unwrap_or(0)]
}
const MAGIC: &[u8; 8] = b"AFKWRD02";
const HEAD: usize = 8 + 4 * 8 + 7 * 8;

enum Bytes { Map(Map), Own(Vec<u8>) }
/// One describer's words, ready to search: which rows each word is in, and the words of each row.
/// Read only through `get`, so a damaged cache gives wrong answers at worst, never a crash.
pub struct Said { b: Bytes, n: [usize; 7], at: [usize; 7] }
// the parts: ids (id, text at, text len, fan at, fan n, lent by), fan (row and how), back (row, which and how), terms (name at, name len, post at, post n), post (which, field), text, names
const SIZE: [usize; 7] = [24, 4, 8, 16, 8, 1, 1];
/// How a row has its words: its own, its design's, its family's, or a look-alike's. The top two bits of a fan or back entry.
pub const OWN: u32 = 0;
pub const DESIGN: u32 = 1;
pub const FAMILY: u32 = 2;
pub const LOOKS: u32 = 3;
const LOW: u32 = (1 << 30) - 1;
/// How unlike in shape or colour a look-alike may be (`facts::apart`; `afk like` shows it as 92%).
const NEAR: f32 = 0.02;
/// The fields a look-alike lends: what it is and what it is for, never its style, mood or look.
const LENT: [&str; 3] = ["what", "also", "use"];
fn label(part: &str) -> &str { part.split_once(':').map_or("", |x| x.0.trim()) }

impl Said {
    fn bytes(&self) -> &[u8] { match &self.b { Bytes::Map(m) => m.bytes(), Bytes::Own(v) => v } }
    fn u(&self, part: usize, i: usize, k: usize) -> u32 {
        let o = self.at[part] + i * SIZE[part] + k * 4;
        self.bytes().get(o..o + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn blob(&self, part: usize, at: u32, len: u32) -> &[u8] {
        let (a, n) = (at as usize, len as usize);
        if a.saturating_add(n) > self.n[part] { return &[]; }
        self.bytes().get(self.at[part] + a..self.at[part] + a + n).unwrap_or(&[])
    }
    /// The words of the `k`th described asset.
    pub fn text(&self, k: usize) -> &str { std::str::from_utf8(self.blob(5, self.u(0, k, 1), self.u(0, k, 2))).unwrap_or("") }
    /// One field of them, trimmed.
    pub fn field(&self, k: usize, f: u32) -> String { self.text(k).split(';').nth(f as usize).unwrap_or("").trim().to_string() }
    /// The rows the `k`th description stands for: its own, and its variants that have none of their own.
    /// The rows it stands for, and how each has it (OWN, DESIGN, FAMILY, LOOKS).
    pub fn fan(&self, k: usize) -> impl Iterator<Item = (u32, u32)> + '_ {
        let (at, n) = (self.u(0, k, 3) as usize, self.u(0, k, 4) as usize);
        let n = if at.saturating_add(n) > self.n[1] { 0 } else { n };
        (at..at + n).map(move |i| { let x = self.u(1, i, 0); (x & LOW, x >> 30) })
    }
    /// Which description a row has, and how: its own first, then its design's, its family's, a look-alike's.
    pub fn lent(&self, row: u32) -> Option<(usize, u32)> {
        let (mut a, mut z) = (0, self.n[2]);
        while a < z { let m = (a + z) / 2; if self.u(2, m, 0) < row { a = m + 1 } else { z = m } }
        if a >= self.n[2] || self.u(2, a, 0) != row { return None; }
        let x = self.u(2, a, 1);
        Some(((x & LOW) as usize, x >> 30)).filter(|k| k.0 < self.n[0])
    }
    /// The description a row has, its own or its design's: what need not be described again.
    pub fn of_row(&self, row: u32) -> Option<usize> { self.lent(row).filter(|x| x.1 <= DESIGN).map(|x| x.0) }
    /// The id of the asset whose words a description is: its own, or the look-alike's it was lent from.
    pub fn by(&self, k: usize) -> u32 {
        let from = self.u(0, k, 5) as usize;
        self.u(0, if from < self.n[0] { from } else { k }, 0)
    }
    /// A row's words, and how it has them.
    pub fn is(&self, row: u32) -> Option<(&str, usize, u32)> { self.lent(row).map(|(k, how)| (self.text(k), k, how)).filter(|t| !t.0.is_empty()) }
    /// The descriptions a word is in, and the field it is in.
    pub fn posts(&self, term: usize) -> impl Iterator<Item = (usize, u32)> + '_ {
        let (at, n) = (self.u(3, term, 2) as usize, self.u(3, term, 3) as usize);
        let n = if at.saturating_add(n) > self.n[4] { 0 } else { n };
        (at..at + n).map(move |i| (self.u(4, i, 0) as usize, self.u(4, i, 1))).filter(|x| x.0 < self.n[0])
    }
    pub fn count(&self, term: usize) -> usize { self.posts(term).count() }
    fn from(b: Bytes, want: &[u64; 4]) -> Option<Said> {
        let mut s = Said { b, n: [0; 7], at: [0; 7] };
        let h = s.bytes();
        if h.len() < HEAD || &h[..8] != MAGIC { return None; }
        let w = |i: usize| u64::from_le_bytes(h[8 + i * 8..16 + i * 8].try_into().unwrap_or([0; 8]));
        if (0..4).any(|i| w(i) != want[i]) { return None; }
        let mut at = HEAD;
        let mut n = [0usize; 7];
        let mut ats = [0usize; 7];
        for p in 0..7 {
            n[p] = usize::try_from(w(4 + p)).ok()?;
            ats[p] = at;
            at = at.checked_add(n[p].checked_mul(SIZE[p])?)?;
        }
        if at != h.len() { return None; }
        s.n = n;
        s.at = ats;
        Some(s)
    }
}
impl Terms for Said {
    fn count(&self) -> usize { self.n[3] }
    fn name(&self, i: usize) -> &[u8] { self.blob(6, self.u(3, i, 0), self.u(3, i, 1)) }
}

/// One describer's words for this index: from the cache when it was made from the same words and index, else made again.
pub fn open(ix: &Index, name: &str) -> Result<Option<Said>, String> {
    let f = file(name);
    if !f.is_file() { return Ok(None); }
    let (t, i) = (stamp(&f), stamp(&home().join("index.bin")));
    made(ix, &cache_file(name), [t[0], t[1], i[0], i[1]], || {
        Ok(read(&String::from_utf8_lossy(&std::fs::read(&f).map_err(|e| format!("{}: {e}", f.display()))?)))
    })
}
/// Every describer's words, searched together: an asset's are all of them, in the describers' name order.
/// One describer's are its own cache; several share one, made again when any of their files changes.
pub fn open_all(ix: &Index) -> Result<Option<Said>, String> {
    let names = all();
    if names.len() <= 1 { return names.first().map_or(Ok(None), |n| open(ix, n)); }
    // what the words files are, in one number: their names, sizes and times
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for n in &names { for x in n.bytes().map(u64::from).chain(stamp(&file(n))) { h = (h ^ x).wrapping_mul(0x100_0000_01b3); } }
    let i = stamp(&home().join("index.bin"));
    // a name no describer can have
    made(ix, &dir().join(".+all.cache"), [names.len() as u64, h, i[0], i[1]], || {
        let mut joined: BTreeMap<u32, String> = BTreeMap::new();
        for n in &names {
            let f = file(n);
            for (id, w) in read(&String::from_utf8_lossy(&std::fs::read(&f).map_err(|e| format!("{}: {e}", f.display()))?)) {
                joined.entry(id).and_modify(|t| { t.push_str("; "); t.push_str(&w); }).or_insert(w);
            }
        }
        Ok(joined)
    })
}
fn made(ix: &Index, cache: &std::path::Path, want: [u64; 4], words: impl FnOnce() -> Result<BTreeMap<u32, String>, String>) -> Result<Option<Said>, String> {
    if let Some(s) = Map::open(cache).ok().and_then(|m| Said::from(Bytes::Map(m), &want)) { return Ok(Some(s)); }
    let b = build(ix, &words()?, &want);
    // a folder that cannot be written to still gets its answer, made again each time
    let _ = write_atomic(cache, &b);
    Ok(Said::from(Bytes::Own(b), &want))
}
/// Keep one describer's words, a line an id in id order, and make its cache.
pub fn save(ix: &Index, name: &str, all: &BTreeMap<u32, String>) -> Result<(), String> {
    std::fs::create_dir_all(dir()).map_err(|e| format!("{}: {e}", dir().display()))?;
    let t: String = all.iter().map(|(id, w)| format!("{id:08x}\t{w}\n")).collect();
    let f = file(name);
    write_atomic(&f, t.as_bytes()).map_err(|e| format!("{}: {e}", f.display()))?;
    open(ix, name).map(|_| ())
}

/// One description and the rows it stands for. `from`: the description a look-alike's words were lent from.
struct Entry { id: u32, text: String, rows: Vec<(u32, u32)>, from: u32 }

fn build(ix: &Index, all: &BTreeMap<u32, String>, want: &[u64; 4]) -> Vec<u8> {
    // a line under an id an asset also answers to counts only where there is none under the id it has
    let own: Vec<Vec<u32>> = all.keys().map(|id| { let mut v = ix.by_id(&format!("{id:08x}")); v.retain(|r| { let now = ix.head(*r).0; now == *id || !all.contains_key(&now) }); v }).collect();
    let mut entries: Vec<Entry> = all.iter().zip(&own).map(|((id, w), rows)| Entry { id: *id, text: w.clone(), rows: rows.iter().map(|r| (*r, OWN)).collect(), from: u32::MAX }).collect();
    if !entries.is_empty() { lend(ix, &own, &mut entries); }
    let (mut ids, mut fan, mut back, mut text) = (Vec::new(), Vec::new(), Vec::<(u32, u32, u32)>::new(), Vec::<u8>::new());
    let mut post: BTreeMap<String, Vec<(u32, u32)>> = BTreeMap::new();
    for (k, e) in entries.iter().enumerate() {
        let at = fan.len() as u32;
        let rows: Vec<&(u32, u32)> = e.rows.iter().filter(|x| x.0 <= LOW).collect();
        for (r, how) in &rows { back.push((*r, *how, k as u32)); fan.push(*r | *how << 30); }
        for x in [e.id, text.len() as u32, e.text.len() as u32, at, rows.len() as u32, e.from] { ids.extend(x.to_le_bytes()); }
        text.extend(e.text.as_bytes());
        for (t, f) in terms(&e.text) { post.entry(t).or_default().push((k as u32, f)); }
    }
    // a row's own words come before its design's, its family's and a look-alike's
    back.sort();
    back.dedup_by_key(|x| x.0);
    let (mut dict, mut names, mut lists) = (Vec::<u8>::new(), Vec::<u8>::new(), Vec::<u8>::new());
    let mut n_post = 0u32;
    for (t, v) in &post {
        for x in [names.len() as u32, t.len() as u32, n_post, v.len() as u32] { dict.extend(x.to_le_bytes()); }
        names.extend(t.as_bytes());
        for (k, f) in v { lists.extend(k.to_le_bytes()); lists.extend(f.to_le_bytes()); }
        n_post += v.len() as u32;
    }
    let mut b = MAGIC.to_vec();
    for x in want { b.extend(x.to_le_bytes()); }
    for n in [entries.len(), fan.len(), back.len(), post.len(), n_post as usize, text.len(), names.len()] { b.extend((n as u64).to_le_bytes()); }
    b.extend(ids);
    for r in fan { b.extend(r.to_le_bytes()); }
    for (r, how, k) in back { b.extend(r.to_le_bytes()); b.extend((k | how << 30).to_le_bytes()); }
    b.extend(dict);
    b.extend(lists);
    b.extend(text);
    b.extend(names);
    b
}

/// A name's words that say something: no numbers, letters or finishes.
fn name_words(name: &str) -> Vec<String> {
    let mut v: Vec<String> = crate::util::words(name).into_iter().filter(|w| w.len() > 1 && !is_num(w) && !words::FINISH.contains(&w.as_str())).map(|w| singular(&w)).collect();
    v.sort();
    v.dedup();
    v
}
/// What a look-alike lends: what it is and its use, without the words its name has and the borrower's has not
/// (a `Floor_Lava`'s lava is not a `Floor_Stone`'s).
fn lend_text(text: &str, drop: &HashSet<String>) -> String {
    let mut out: Vec<String> = Vec::new();
    for part in text.split(';') {
        let l = label(part);
        if !LENT.contains(&l) { continue; }
        let rest = part.split_once(':').map_or("", |x| x.1);
        let items: Vec<String> = rest.split(',').map(|item| item.split_whitespace().filter(|w| crate::util::words(w).iter().all(|x| !drop.contains(&singular(x)))).collect::<Vec<_>>().join(" ")).filter(|i| !i.is_empty()).collect();
        if !items.is_empty() { out.push(format!("{l}: {}", items.join(", "))); }
    }
    out.join("; ")
}

/// Words for rows nobody described, from those that are clearly the same sort of thing in the same pack:
/// the rest of a described asset's family (all its words), and a look-alike, close in shape or colour and
/// sharing a word of its name that its description says too (what it is and its use only).
fn lend(ix: &Index, own: &[Vec<u32>], entries: &mut Vec<Entry>) {
    let n = ix.n.min(LOW as usize) as u32;
    // each row's id, pack, kind, design, family and name
    let mut packs: HashMap<String, u32> = HashMap::new();
    let mut info: Vec<(u32, u32, u32, u32, String, String)> = Vec::with_capacity(n as usize);
    for r in 0..n {
        let ((id, kind, name, pack), row) = (ix.head(r), ix.row(r));
        let p = packs.len() as u32;
        let p = *packs.entry(pack).or_insert(p);
        info.push((id, p, row.bits & 15, row.design, family(&name, &kind), name));
    }
    let at = |r: u32| &info[r as usize];
    let key = |r: u32| { let i = at(r); (i.1, i.2, i.4.as_str()) };
    let described: HashSet<u32> = own.iter().flatten().copied().filter(|r| *r < n).collect();
    let wanted: HashSet<(u32, u32, &str)> = described.iter().map(|r| key(*r)).collect();
    let mut fam: HashMap<(u32, u32, &str), Vec<u32>> = HashMap::new();
    for r in 0..n { if !described.contains(&r) && wanted.contains(&key(r)) { fam.entry(key(r)).or_default().push(r); } }
    let mut covered = described.clone();
    for (k, rows) in own.iter().enumerate() {
        let mut mine: Vec<(u32, u32)> = Vec::new();
        for r in rows.iter().filter(|r| **r < n) { for o in fam.get(&key(*r)).into_iter().flatten() { mine.push((*o, if at(*o).3 == at(*r).3 { DESIGN } else { FAMILY })); } }
        mine.sort();
        mine.dedup_by_key(|x| x.0);
        covered.extend(mine.iter().map(|x| x.0));
        entries[k].rows.extend(mine);
    }
    // look-alikes: the described rows with a print, by pack and kind
    let mut lenders: HashMap<(u32, u32), Vec<(usize, u32)>> = HashMap::new();
    for (k, rows) in own.iter().enumerate() { for r in rows.iter().filter(|r| **r < n && ix.print(**r).len() == 32 && ix.print(**r)[0] != 0) { lenders.entry((at(*r).1, at(*r).2)).or_default().push((k, *r)); } }
    if lenders.is_empty() { return; }
    let mut members: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    for r in 0..n { let g = (at(r).1, at(r).2); if lenders.contains_key(&g) { members.entry(g).or_default().push(r); } }
    let mut best: BTreeMap<u32, (f32, usize, u32)> = BTreeMap::new();
    for (g, rows) in &members {
        let names: HashMap<u32, Vec<String>> = rows.iter().map(|r| (*r, name_words(&at(*r).5))).collect();
        // the rows with each word in their names, not yet with words of their own or their family's
        let mut with: HashMap<&str, Vec<u32>> = HashMap::new();
        for r in rows { for w in &names[r] { with.entry(w.as_str()).or_default().push(*r); } }
        // a word in half a pack's names (its prefix) says nothing of what a thing is
        let rare = |w: &str| with.get(w).map_or(0, |v| v.len()) * 2 <= rows.len();
        for &(k, j) in lenders.get(g).into_iter().flatten() {
            let fields: Vec<&str> = entries[k].text.split(';').map(label).collect();
            let said: HashSet<String> = terms(&entries[k].text).into_iter().filter(|(_, f)| matches!(fields.get(*f as usize), Some(&"what") | Some(&"also"))).map(|x| x.0).collect();
            let shared: Vec<&String> = names[&j].iter().filter(|w| rare(w) && said.contains(*w)).collect();
            if shared.is_empty() { continue; }
            let mut near: Vec<u32> = shared.iter().flat_map(|w| with.get(w.as_str()).into_iter().flatten().copied()).collect();
            near.sort();
            near.dedup();
            for o in near {
                if covered.contains(&o) { continue; }
                let (pj, po) = (ix.print(j), ix.print(o));
                if po.len() < 32 { continue; }
                let Some(d) = facts::apart(pj, po) else { continue };
                if d > NEAR { continue; }
                let e = best.entry(o).or_insert((f32::MAX, usize::MAX, 0));
                if d < e.0 || d == e.0 && k < e.1 { *e = (d, k, j); }
            }
        }
    }
    for (o, (_, k, j)) in best {
        let mine = name_words(&at(o).5);
        let drop: HashSet<String> = name_words(&at(j).5).into_iter().filter(|w| !mine.contains(w)).collect();
        let text = lend_text(&entries[k].text, &drop);
        if !text.is_empty() { entries.push(Entry { id: at(o).0, text, rows: vec![(o, LOOKS)], from: k as u32 }); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fields_give_words_without_their_labels() {
        let t = terms("what: oak barrel; also: cask, keg; use: prop; style: medieval fantasy; mood: -; look: mossy stone");
        let f = |w: &str| t.iter().find(|x| x.0 == w).map(|x| x.1);
        assert_eq!((f("oak"), f("barrel"), f("cask"), f("prop"), f("medieval"), f("stone")), (Some(0), Some(0), Some(1), Some(2), Some(3), Some(5)));
        assert_eq!(f("oakbarrel"), Some(0));
        assert!(f("what").is_none() && f("look").is_none() && f("mood").is_none(), "{t:?}");
        assert_eq!(tidy("  a\tb\n c  "), "a b c");
        assert_eq!(read("0000000a\tx y\nbad line\n0000000g\tz\n0000000a\t  w  \n0000000b\t \n").into_iter().collect::<Vec<_>>(), vec![(10, "w".to_string())]);
    }
    #[test]
    fn a_look_alike_lends_what_it_is_without_what_only_its_name_says() {
        let drop: HashSet<String> = ["lava".to_string()].into_iter().collect();
        assert_eq!(lend_text("what: lava floor tile; also: Lava, magma, ground; use: floor; style: dungeon; mood: hot; look: glowing", &drop), "what: floor tile; also: magma, ground; use: floor");
        assert_eq!(lend_text("style: dungeon; look: lava", &drop), "");
    }
    #[test]
    fn a_damaged_cache_is_refused_or_read_safely() {
        let want = [1, 2, 3, 4];
        assert!(Said::from(Bytes::Own(b"AFKWRD01".to_vec()), &want).is_none());
        let mut b = MAGIC.to_vec();
        for x in want { b.extend(x.to_le_bytes()); }
        // counts far larger than the file
        for _ in 0..7 { b.extend(u64::MAX.to_le_bytes()); }
        assert!(Said::from(Bytes::Own(b.clone()), &want).is_none());
        // one id whose places point outside the file
        let mut c = b[..HEAD - 56].to_vec();
        for n in [1u64, 0, 1, 1, 1, 0, 0] { c.extend(n.to_le_bytes()); }
        for x in [5u32, 900, 900, 77, 99, 3] { c.extend(x.to_le_bytes()); }
        c.extend(9u32.to_le_bytes()); c.extend(5u32.to_le_bytes());
        for x in [400u32, 9, 3, 50] { c.extend(x.to_le_bytes()); }
        c.extend(7u32.to_le_bytes()); c.extend(1u32.to_le_bytes());
        let s = Said::from(Bytes::Own(c), &want).unwrap();
        assert_eq!((s.text(0), s.fan(0).count(), s.of_row(9), s.lent(9), s.by(0), s.posts(0).count(), s.name(0)), ("", 0, None, None, 5, 0, &b""[..]));
        assert!(Said::from(Bytes::Own(b), &[0; 4]).is_none(), "made from other words or another index");
    }
}
