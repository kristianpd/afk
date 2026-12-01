//! A theme ("a damp cellar"): which packs hold it, what each holds, and one sheet of their look, so the things a
//! scene needs are then found inside a look instead of across the whole library.
use crate::index::KINDS;
use crate::search::{Held, Index};
use crate::util::{self, singular};
use crate::{words, Args};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

/// The kinds a scene's look is made of: what a theme is answered with unless `-k` says otherwise.
const LOOK: [&str; 5] = ["model", "scene", "vfx", "texture", "material"];
/// How strongly a pack answers a word: its name or labels have it (for the share of the pack that is counted: a pack of
/// mostly icons or sounds is not a scene's look, whatever its label), or by its designs with it, never as much.
const LABEL: f32 = 1.0;
const CONTENT_MAX: f32 = 0.9;
const LABEL_AND: f32 = 0.15;
/// A pack that answers every word of a theme of several.
const EVERY: f32 = 1.1;
/// The kinds a pack's head line counts: those that say something for a theme.
const SAID: [&str; 6] = ["model", "scene", "vfx", "sound", "ui", "anim"];
/// The kinds an `also:` line is for: they never rank packs.
const ALSO: [&str; 3] = ["sound", "ui", "anim"];
/// Packs a `goes with:` line names.
const GOES: usize = 4;
/// Fewer things than this to draw and a pack gets no row.
const ROW_MIN: usize = 3;
/// Pictures a pack's row of the sheet, and of them at most this many that have a word of the theme.
const ROW: usize = 10;
const THEMED: usize = 4;
/// Folders said a pack, and names said a word (the sheet shows the rest).
const FOLDERS: usize = 6;
const NAMES: usize = 2;

/// One word of a theme: the index words it can mean, and the rows that have it themselves.
struct Word { w: String, held: Held }
/// A pack and how it answers each word: by its name or labels, and the designs that have it, one row each
/// (with whether the word is in its name).
struct Fit { pack: usize, label: Vec<bool>, has: Vec<HashMap<u32, (u32, bool)>>, answered: usize, score: f32, strength: Vec<f32> }
/// One design of a pack as a sheet and a catalogue see it.
#[derive(Clone)]
struct Item { rec: u32, design: u32, kind: &'static str, name: String, folder: String, big: u32, size: f32, pic: bool, drawn: bool }

/// The words of a theme, as `find` reads a question; a word with a hyphen is one word, its halves joined (`sci-fi` is scifi).
fn theme_words(t: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for tok in t.split(|c: char| c.is_whitespace() || c == ',') {
        let parts = util::words(tok);
        let one = tok.trim_matches('-').contains('-') && parts.len() > 1;
        let ws: Vec<String> = if one { vec![parts.concat()] } else { parts };
        for w in ws.into_iter().filter(|w| !words::STOP.contains(&w.as_str())).map(|w| singular(&w)) { if !v.contains(&w) { v.push(w); } }
    }
    v
}
/// A pack's name and labels as words, and each two that stand together joined (`sci-fi` is also scifi).
fn pack_words(p: &[String; 4]) -> HashSet<String> {
    let mut out = HashSet::new();
    for s in [&p[0], &p[2]] {
        let ws = util::words(s);
        for (i, w) in ws.iter().enumerate() {
            out.insert(singular(w));
            if let Some(n) = ws.get(i + 1) { out.insert(singular(&format!("{w}{n}"))); }
        }
    }
    out
}
/// How many files of these kinds a pack's counts (`12 model, 3 sound`) say it has.
fn size_of(counts: &str, kinds: &[&str]) -> usize {
    counts.split(", ").filter_map(|c| { let (n, k) = c.trim().split_once(' ')?; kinds.contains(&k).then(|| n.parse::<usize>().ok()).flatten() }).sum()
}
/// How much the designs that have a word say a pack is about it: more says more, less with each, and more as they are
/// more of the pack; one design about 0.15, a dozen about 0.7, never as much as a label.
fn content(c: usize, size: usize) -> f32 {
    if c == 0 { return 0.0; }
    (0.25 * (1.0 + c as f32).ln() + 0.25 * (c as f32 / size.max(c) as f32).sqrt()).min(CONTENT_MAX)
}
/// A pack's counts (`12 model, 3 sound`) with only the kinds that say something for a theme.
fn said_counts(counts: &str) -> String {
    counts.split(", ").filter(|c| c.trim().split_once(' ').is_some_and(|(_, k)| SAID.contains(&k))).collect::<Vec<_>>().join(", ")
}

/// The kind a theme is answered with: `-k`, else one a word of the theme names, as `find` reads it ("rock music" is
/// sounds, "stone texture" textures). A word that names only the kind (sfx, texture) is dropped from the theme; one that
/// is also what the sound is (music, ambience) stays. None: the kinds of a scene's look. Animation is not such a word:
/// "zombie animation" is a body's, and the clips of most packs are in their models.
fn kind_of(asked: Option<String>, ws: Vec<String>) -> (Option<String>, Vec<String>) {
    if asked.is_some() { return (asked, ws); }
    let named = |w: &String| if words::sound_named(w) { Some("sound") } else { words::kind_named(w).filter(|k| *k != "anim") };
    let Some(k) = ws.iter().find_map(named) else { return (None, ws) };
    let left: Vec<String> = ws.iter().filter(|w| words::sound_named(w) || named(w).is_none()).cloned().collect();
    (Some(k.to_string()), if left.is_empty() { ws } else { left })
}

/// Whether every word of a question is in some pack's name or labels (`find` then says it may be a theme).
pub fn named_by_packs(ix: &Index, q: &str) -> bool {
    let ws = theme_words(q);
    if ws.is_empty() { return false; }
    let table: Vec<HashSet<String>> = crate::pack_table().iter().map(pack_words).collect();
    let groups = crate::search::groups();
    ws.iter().all(|w| { let h = ix.held_by(w, &groups, false); table.iter().any(|p| p.contains(w) || h.words.iter().any(|m| p.contains(m))) })
}

/// A pack a theme found, as the server says it.
pub struct Pack { pub pack: String, pub has: Vec<String>, pub lacks: Vec<String>, pub label: Vec<String>, pub holds: Vec<(String, usize)>, pub counts: String, pub goes_with: Vec<String>, pub look: Vec<u32> }
/// What has a word of the theme outside the packs found: a kind, how many, the words.
pub struct Also { pub kind: &'static str, pub count: usize, pub words: Vec<String> }
pub fn run(a: &Args, cx: &crate::ctx::Ctx, out: &mut String) -> Result<i32, String> { run_into(a, cx, out, &mut None) }
/// The same, and what it found gathered into `got` when it is given.
pub fn run_into(a: &Args, cx: &crate::ctx::Ctx, out: &mut String, got: &mut Option<(Vec<Pack>, Vec<Also>)>) -> Result<i32, String> {
    let ix = cx.index()?;
    let want: usize = a.get("n").map(|s| s.parse().ok().filter(|n| *n > 0).ok_or(format!("-n {s}: a number from 1"))).transpose()?.unwrap_or(5);
    let asked = crate::kind(a)?;
    let table = crate::pack_table();
    let by_name: HashMap<&str, usize> = table.iter().enumerate().map(|(i, p)| (p[0].as_str(), i)).collect();
    let names: Vec<HashSet<String>> = table.iter().map(pack_words).collect();
    let groups = crate::search::groups();
    let plain = a.on("plain");
    let styles = crate::style::Styles::open();
    // as find reads them: quoted parts and commas split themes, a bare `theme pirate tavern` is one
    let themes = crate::questions(&if a.words.len() > 1 && !a.words.iter().any(|w| w.contains(' ')) { vec![a.words.join(" ")] } else { a.words.clone() });
    let mut rows: Vec<(String, Vec<u32>)> = Vec::new();
    let mut any = false;
    for (ti, t) in themes.iter().enumerate() {
        if ti > 0 { out.push('\n'); }
        let (kind, ws) = kind_of(asked.clone(), theme_words(t));
        let counted: Vec<&str> = match &kind { Some(k) => KINDS.iter().copied().filter(|x| x == k).collect(), None => LOOK.to_vec() };
        // a sound's tags are its own keywords and how it sounds; a model's are mostly its look, which is not a theme
        let tags = kind.as_deref() == Some("sound");
        let ws: Vec<Word> = ws.into_iter().map(|w| { let held = ix.held_with(&w, &groups, plain, tags); Word { w, held } }).collect();
        // each pack's designs with each word, of every kind (the kinds not counted go on the also line)
        let mut by_pack: HashMap<usize, Vec<HashMap<u32, (u32, bool, u32)>>> = HashMap::new();
        for (i, w) in ws.iter().enumerate() {
            let mut rs: Vec<(&u32, &bool)> = w.held.rows.iter().collect();
            rs.sort();
            for (r, named) in rs {
                let row = ix.row(*r);
                let k = row.bits & 15;
                if kind.as_ref().is_some_and(|x| KINDS[k as usize] != x) { continue; }
                let Some(p) = by_name.get(ix.head(*r).3.as_str()) else { continue };
                let e = by_pack.entry(*p).or_insert_with(|| vec![HashMap::new(); ws.len()]);
                let d = e[i].entry(row.design).or_insert((*r, *named, k));
                // the one named for the word stands for its design
                if *named && !d.1 { *d = (*r, true, k); }
            }
        }
        let mut fits: Vec<Fit> = Vec::new();
        for p in 0..table.len() {
            let label: Vec<bool> = ws.iter().map(|w| names[p].contains(&w.w) || w.held.words.iter().any(|m| names[p].contains(m))).collect();
            let has: Vec<HashMap<u32, (u32, bool)>> = match by_pack.get(&p) {
                Some(v) => v.iter().map(|m| m.iter().filter(|x| counted.contains(&KINDS[x.1 .2 as usize])).map(|(d, x)| (*d, (x.0, x.1))).collect()).collect(),
                None => vec![HashMap::new(); ws.len()],
            };
            let size = size_of(&table[p][1], &counted);
            if size == 0 && kind.is_some() { continue; }
            let share = size as f32 / size_of(&table[p][1], &KINDS).max(1) as f32;
            // among packs whose labels have a word, those with more things with it first
            let strength: Vec<f32> = (0..ws.len()).map(|i| { let c = content(has[i].len(), size); if label[i] { (LABEL * share).max(c) + LABEL_AND * c } else { c } }).collect();
            let answered = strength.iter().filter(|s| **s > 0.0).count();
            if answered > 0 { fits.push(Fit { pack: p, label, has, answered, score: 0.0, strength }); }
        }
        // a word many packs answer says less of each than one only a few answer
        let weight: Vec<f32> = (0..ws.len()).map(|i| { let n = fits.iter().filter(|f| f.strength[i] > 0.0).count().max(1); (1.0 + table.len() as f32 / n as f32).ln() }).collect();
        for f in fits.iter_mut() {
            f.score = f.strength.iter().zip(&weight).map(|(s, w)| s * w).sum::<f32>() * if ws.len() > 1 && f.answered == ws.len() { EVERY } else { 1.0 };
        }
        fits.sort_by(|a, b| b.score.total_cmp(&a.score).then(table[a.pack][0].cmp(&table[b.pack][0])));
        if fits.is_empty() {
            match &kind {
                Some(k) => { let said = ws.iter().map(|w| w.w.as_str()).collect::<Vec<_>>().join(" "); let _ = writeln!(out, "# theme: {t}: no pack of {k} holds it; afk find \"{said}\" -k {k}"); }
                None => { let _ = writeln!(out, "# theme: {t}: no pack holds it; afk find the things a {t} needs"); }
            }
            continue;
        }
        any = true;
        let more = fits.len().saturating_sub(want);
        fits.truncate(want);
        let _ = writeln!(out, "# theme: {t}: {} pack{}{}{}", fits.len(), if fits.len() == 1 { "" } else { "s" }, match (&asked, &kind) { (None, Some(k)) => format!(" of {k} (-k {k})"), _ => String::new() }, if more > 0 { format!(", {more} more fit (-n {})", want + more.min(5)) } else { String::new() });
        for (rank, f) in fits.iter().enumerate() {
            let p = &table[f.pack];
            let _ = writeln!(out, "{}  {}{}  {}", rank + 1, p[0], if p[2].is_empty() { String::new() } else { format!("  [{}]", p[2]) }, said_counts(&p[1]));
            let (mut has, mut no) = (Vec::new(), Vec::new());
            for (i, w) in ws.iter().enumerate() {
                // a word of its name or labels is said as that: everything in it has it
                if f.label[i] { has.push(format!("{} (label)", w.w)); continue; }
                if f.has[i].is_empty() { no.push(w.w.clone()); continue; }
                let mut v: Vec<&(u32, bool)> = f.has[i].values().collect();
                v.sort_by_key(|x| (!x.1, x.0));
                let eg: Vec<String> = v.iter().take(NAMES).map(|x| ix.head(x.0).2).collect();
                has.push(format!("{} {} ({}{})", w.w, f.has[i].len(), eg.join(", "), if v.len() > NAMES { ", ..." } else { "" }));
            }
            let mut line = String::new();
            if !has.is_empty() { let _ = write!(line, "has: {}", has.join(", ")); }
            if !no.is_empty() { let _ = write!(line, "{}no: {}", if line.is_empty() { "" } else { "; " }, no.join(", ")); }
            let _ = writeln!(out, "   {line}");
            let items = items_of(&ix, &p[0], kind.as_deref());
            let folders = folders(&items, kind.as_deref());
            let held = if folders.is_empty() { leading(&items, kind.as_deref()) } else { folders.iter().map(|(n, v)| (n.clone(), v.len())).collect() };
            if !held.is_empty() { let _ = writeln!(out, "   holds: {}", held.iter().take(FOLDERS).map(|(n, c)| format!("{n} {c}")).collect::<Vec<_>>().join(", ")); }
            // the packs of its look not already shown
            let above: Vec<&str> = fits[..=rank].iter().map(|f| table[f.pack][0].as_str()).collect();
            let goes = styles.as_ref().map(|s| s.near(&p[0], GOES, &above)).unwrap_or_default();
            if !goes.is_empty() { let _ = writeln!(out, "   goes with: {}", goes.join(", ")); }
            let themed: Vec<Vec<u32>> = f.has.iter().map(|m| { let mut v: Vec<(u32, bool)> = m.values().copied().collect(); v.sort_by_key(|x| (!x.1, x.0)); v.into_iter().map(|x| x.0).collect() }).collect();
            if let Some((v, _)) = got.as_mut() {
                let row = choose(&items, &folders, &themed, kind.as_deref());
                v.push(Pack { pack: p[0].clone(), has: ws.iter().enumerate().filter(|(i, _)| f.label[*i] || !f.has[*i].is_empty()).map(|(_, w)| w.w.clone()).collect(), lacks: no.clone(),
                    label: ws.iter().enumerate().filter(|(i, _)| f.label[*i]).map(|(_, w)| w.w.clone()).collect(), holds: held.iter().take(FOLDERS).cloned().collect(), counts: p[1].clone(), goes_with: goes.clone(), look: row.into_iter().take(6).collect() });
            }
            if !a.on("no-sheet") {
                let row = choose(&items, &folders, &themed, kind.as_deref());
                if row.len() < ROW_MIN { let _ = writeln!(out, "   (nothing to draw)"); continue; }
                rows.push((format!("{}{} {}", if themes.len() > 1 { format!("{t}: ") } else { String::new() }, rank + 1, p[0]), row));
            }
        }
        // what has a word of the theme in packs not shown, by kind
        let shown: HashSet<usize> = fits.iter().map(|f| f.pack).collect();
        let mut also: HashMap<u32, Vec<usize>> = HashMap::new();
        for (_, v) in by_pack.iter().filter(|(p, _)| !shown.contains(p)) {
            for (i, m) in v.iter().enumerate() {
                for x in m.values().filter(|x| ALSO.contains(&KINDS[x.2 as usize]) && !counted.contains(&KINDS[x.2 as usize])) { also.entry(x.2).or_insert_with(|| vec![0; ws.len()])[i] += 1; }
            }
        }
        let mut also: Vec<(u32, Vec<usize>)> = also.into_iter().collect();
        also.sort_by_key(|(k, v)| (std::cmp::Reverse(v.iter().sum::<usize>()), *k));
        for (k, v) in also.iter().take(3) {
            let mut said: Vec<(usize, &str)> = v.iter().zip(&ws).filter(|x| *x.0 > 0).map(|(n, w)| (*n, w.w.as_str())).collect();
            said.sort_by_key(|x| std::cmp::Reverse(x.0));
            if let Some((_, al)) = got.as_mut() { al.push(Also { kind: KINDS[*k as usize], count: v.iter().sum(), words: said.iter().map(|x| x.1.to_string()).collect() }); }
            let _ = writeln!(out, "also: {} {}  (afk find \"{}\" -k {})", KINDS[*k as usize], said.iter().map(|(n, w)| format!("{n} with {w}")).collect::<Vec<_>>().join(", "), said[0].1, KINDS[*k as usize]);
        }
        if kind.is_none() { let _ = writeln!(out, "{}", words::SCENE_NEEDS); }
    }
    if !rows.iter().any(|r| !r.1.is_empty()) { return Ok(if any { 0 } else { 1 }); }
    // the drawing puts where it is above the text
    let (mut recs, mut groups_at) = (Vec::new(), Vec::new());
    for (label, v) in rows.into_iter().filter(|r| !r.1.is_empty()) {
        groups_at.push((recs.len(), label));
        recs.extend(v.into_iter().map(|r| ix.rec(r)));
    }
    crate::draw(a, cx, &ix, &recs, &groups_at, "sheet:", crate::Legend::No, Some(ROW), out)?;
    Ok(0)
}

/// Every design of a pack, one row each (its first), with its leaf folder and how much there is to see of it.
fn items_of(ix: &Index, pack: &str, kind: Option<&str>) -> Vec<Item> {
    let mut rows = ix.rows_of(pack);
    rows.sort();
    let own: HashSet<String> = util::words(pack).into_iter().map(|w| singular(&w)).collect();
    let mut seen = HashSet::new();
    let mut v = Vec::new();
    for r in rows {
        let row = ix.row(r);
        let k = KINDS[(row.bits & 15) as usize];
        if kind.is_some_and(|x| x != k) || !seen.insert(row.design) { continue; }
        let line = String::from_utf8_lossy(ix.raw(r)).into_owned();
        let c: Vec<&str> = line.split('\t').collect();
        let col = |i: usize| c.get(i).copied().unwrap_or("");
        let path = col(19).split('|').next().unwrap_or("");
        // the nearest folder inside the pack's own that says more than a file format or the pack's own name
        let folder = path.split('/').rev().skip(1).take_while(|d| *d != pack).find(|d| {
            let l = d.to_ascii_lowercase();
            let ws: Vec<String> = util::words(d).into_iter().map(|w| singular(&w)).collect();
            !d.is_empty() && *d != pack && !words::FOLDERS.contains(&l.as_str()) && !words::KIND_DIRS.contains(&l.as_str()) && !ws.iter().all(|w| own.contains(w) || words::version(w))
        }).unwrap_or("").to_string();
        let px: u32 = col(11).split_once('x').and_then(|(w, h)| Some(w.parse::<u32>().ok()?.saturating_mul(h.parse().ok()?))).unwrap_or(0);
        let builds = col(14);
        let scene_only = matches!(k, "model" | "scene" | "vfx") && builds.split(' ').all(|b| matches!(b.to_ascii_lowercase().as_str(), "tscn" | "prefab" | "unity" | "uasset"));
        let drawn = matches!(k, "model" | "vfx" | "ui" | "texture" | "material") || (k == "scene" && !scene_only);
        let pic = match k { "model" | "scene" | "vfx" => !col(18).is_empty(), "ui" | "texture" => px > 0, "material" => true, _ => false };
        let size = if matches!(k, "model" | "scene" | "vfx") { row.size.iter().copied().fold(0.0, f32::max) } else { 0.0 };
        v.push(Item { rec: r, design: row.design, kind: k, name: col(2).to_string(), folder, big: if px > 0 { px } else { row.tris }, size, pic: pic && drawn, drawn });
    }
    v
}
/// A pack's folders by how many designs each holds, most first; pictures and materials only when they are asked for.
fn folders(items: &[Item], kind: Option<&str>) -> Vec<(String, Vec<usize>)> {
    let mut m: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, it) in items.iter().enumerate() {
        if kind.is_none() && matches!(it.kind, "texture" | "material") { continue; }
        m.entry(it.folder.as_str()).or_default().push(i);
    }
    let mut v: Vec<(String, Vec<usize>)> = m.into_iter().filter(|(f, _)| !f.is_empty()).map(|(f, v)| (f.to_string(), v)).collect();
    v.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
    v
}
/// When the folders say nothing: the commonest first words of a pack's designs' names (past a storage prefix and a short
/// sort word: `SM_Bld_House_01` is house), as many designs as each starts.
fn leading(items: &[Item], kind: Option<&str>) -> Vec<(String, usize)> {
    let mut m: HashMap<String, usize> = HashMap::new();
    for it in items.iter().filter(|it| kind.is_some() || !matches!(it.kind, "texture" | "material")) {
        let w = util::words(&it.name).into_iter().find(|w| w.len() > 3 && !words::kind_word(w) && !util::is_num(w)).map(|w| singular(&w));
        if let Some(w) = w { *m.entry(w).or_default() += 1; }
    }
    let mut v: Vec<(String, usize)> = m.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}
/// What a name says a thing is, so two of one thing are not shown side by side: its first three words up to the first
/// with a number, without a prefix that says how it is stored (`SM_Prop_Barrel_Shelf_Large_01`: prop barrel shelf).
fn stem(n: &str) -> String {
    let parts: Vec<String> = n.split(['_', '-', ' ', '.']).filter(|p| !p.is_empty()).map(|p| p.to_ascii_lowercase()).collect();
    let skip = usize::from(parts.len() > 1 && words::PREFIXES.contains(&parts[0].as_str()));
    let mut v: Vec<&str> = parts[skip..].iter().take_while(|p| !p.bytes().any(|b| b.is_ascii_digit())).take(3).map(|p| p.as_str()).collect();
    if v.is_empty() { v = parts.iter().take(1).map(|p| p.as_str()).collect(); }
    v.join("_")
}
/// Folders of effects: drawn as a model they are a blank or a black ball, so they do not show a look.
fn effects(folder: &str) -> bool { util::words(folder).iter().any(|w| matches!(w.as_str(), "fx" | "vfx" | "effect" | "effects" | "particle" | "particles")) }
/// A model of more triangles than this takes seconds to draw (a whole building of parts): a sheet passes it over.
const HEAVY: u32 = 30_000;
/// A pack's row of the sheet: first up to four that have a word of the theme, a word at a time, then what is typical of
/// it, biggest first, a folder at a time. Never two of one design or name.
fn choose(items: &[Item], folders: &[(String, Vec<usize>)], themed: &[Vec<u32>], kind: Option<&str>) -> Vec<u32> {
    // pictures and materials only when they are asked for
    let shown = |it: &Item| kind.is_some() || !matches!(it.kind, "texture" | "material");
    let any_pic = items.iter().any(|i| i.pic && shown(i));
    let ok = |it: &Item| shown(it) && (it.kind != "model" || it.big <= HEAVY) && if any_pic { it.pic } else { it.drawn };
    let at: HashMap<u32, usize> = items.iter().enumerate().map(|(i, it)| (it.rec, i)).collect();
    let (mut out, mut designs, mut stems): (Vec<u32>, HashSet<u32>, HashSet<String>) = Default::default();
    let mut take = |it: &Item, out: &mut Vec<u32>| -> bool {
        if !ok(it) || designs.contains(&it.design) || stems.contains(&stem(&it.name)) { return false; }
        designs.insert(it.design);
        stems.insert(stem(&it.name));
        out.push(it.rec);
        true
    };
    // the theme's own things, a word at a time
    let mut lists: Vec<std::collections::VecDeque<usize>> = themed.iter().map(|v| v.iter().filter_map(|r| at.get(r).copied()).collect()).collect();
    let mut n = 0;
    while n < THEMED && lists.iter().any(|l| !l.is_empty()) {
        for l in lists.iter_mut() {
            if n >= THEMED { break; }
            while let Some(i) = l.pop_front() { if take(&items[i], &mut out) { n += 1; break; } }
        }
    }
    // then the pack's look, biggest first (buildings and ground before small props), spread over its folders: no folder
    // takes more than its share of the row until every folder has had its chance
    let typical = |i: &usize| items[*i].kind != "vfx" && !effects(&items[*i].folder);
    let mut all: Vec<usize> = folders.iter().filter(|f| !effects(&f.0)).flat_map(|(_, v)| v.iter().copied()).chain((0..items.len()).filter(|i| items[*i].folder.is_empty())).filter(typical).collect();
    all.sort_by(|a, b| items[*b].size.total_cmp(&items[*a].size).then(items[*b].big.cmp(&items[*a].big)).then(items[*a].name.cmp(&items[*b].name)));
    let groups = all.iter().map(|i| items[*i].folder.as_str()).collect::<HashSet<_>>().len().max(1);
    let share = ROW.saturating_sub(out.len()).div_ceil(groups).max(1);
    let start = out.len();
    let mut per: HashMap<&str, usize> = HashMap::new();
    let mut left = Vec::new();
    for i in all {
        if out.len() >= ROW { break; }
        let n = per.entry(items[i].folder.as_str()).or_default();
        if *n >= share { left.push(i); continue; }
        if take(&items[i], &mut out) { *n += 1; }
    }
    for i in left { if out.len() >= ROW { break; } take(&items[i], &mut out); }
    // the look in order of size, whichever pass took it
    let size: HashMap<u32, (f32, u32)> = items.iter().map(|it| (it.rec, (it.size, it.big))).collect();
    let of = |r: &u32| size.get(r).copied().unwrap_or_default();
    out[start..].sort_by(|a, b| { let (x, y) = (of(a), of(b)); y.0.total_cmp(&x.0).then(y.1.cmp(&x.1)) });
    out
}
