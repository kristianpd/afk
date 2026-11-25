//! What belongs with what: one thing in its states (whole, burnt, open, pressed, its loop and its end), a thing and
//! its parts. Names say most of it; sizes, shapes and what files hold say the rest, and every link says which.
use crate::facts::{self, unhex};
use crate::index::Rec;
use crate::util::{is_num, words};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// A word in a name, the state it tells of, and the kinds it does so for.
const STATES: &[(&str, &[&str], &[&str])] = &[
    ("damaged", &["model", "texture", "material"], &["damaged", "damage", "dmg", "broken", "cracked", "smashed", "bent", "torn", "brokendown", "shattered"]),
    ("destroyed", &["model", "texture", "material"], &["destroyed", "ruined", "ruin", "ruins", "collapsed", "demolished", "destruction"]),
    ("wrecked", &["model", "texture", "material"], &["wreck", "wrecked", "wreckage", "crash", "crashed"]),
    ("burnt", &["model", "texture", "material"], &["burnt", "burned", "charred", "scorched", "burntdown"]),
    ("rubble", &["model"], &["rubble", "debris", "remains", "gibs"]),
    ("dead", &["model", "texture"], &["dead"]),
    ("rusted", &["model", "texture", "material"], &["rusted", "rusty"]),
    ("dirty", &["model", "texture", "material"], &["dirty", "grimy"]),
    ("snowy", &["model", "texture", "material"], &["snow", "snowy"]),
    ("overgrown", &["model", "texture", "material"], &["overgrown", "mossy"]),
    ("open", &["model", "ui", "anim", "texture"], &["open", "opened"]),
    ("closed", &["model", "ui", "anim", "texture"], &["closed", "shut"]),
    ("empty", &["model", "ui", "texture"], &["empty"]),
    ("full", &["model", "ui", "texture"], &["full"]),
    ("folded", &["model"], &["folded", "packed", "collapsible"]),
    ("lit", &["model", "texture", "material"], &["lit"]),
    ("hover", &["ui"], &["hover", "hovered", "highlight", "highlighted", "focus", "focused"]),
    ("pressed", &["ui"], &["pressed", "press", "depressed"]),
    ("selected", &["ui"], &["selected", "select", "active"]),
    ("disabled", &["ui"], &["disabled", "inactive", "deselected"]),
    ("locked", &["ui"], &["locked"]),
    ("normal", &["ui"], &["normal", "default", "idle"]),
    ("perspective", &["ui"], &["persp", "perspective"]),
    ("flat-on", &["ui"], &["ortho", "orthographic"]),
    ("start", &["sound", "anim"], &["start", "begin", "intro", "enter"]),
    ("loop", &["sound", "anim"], &["loop", "looped", "looping"]),
    ("end", &["sound", "anim"], &["end", "stop", "outro", "exit"]),
    ("tail", &["sound"], &["tail", "release"]),
    ("near", &["sound"], &["close", "near"]),
    ("far", &["sound"], &["far", "distant", "distance", "dist"]),
    ("indoors", &["sound"], &["indoor", "indoors", "interior", "inside"]),
    ("outdoors", &["sound"], &["outdoor", "outdoors", "exterior", "outside"]),
    ("mono", &["sound"], &["mono"]),
    ("stereo", &["sound"], &["stereo"]),
    ("single", &["sound"], &["single"]),
    ("burst", &["sound"], &["burst"]),
    ("auto", &["sound"], &["auto", "automatic"]),
    ("masculine", &["anim"], &["masc", "masculine"]),
    ("feminine", &["anim"], &["femn", "feminine"]),
    ("neutral", &["anim"], &["neut", "neutral"]),
];
/// What `--with broken` means.
const BROKEN: &[&str] = &["damaged", "destroyed", "wrecked", "burnt", "rubble", "dead"];
/// Words that say what sort of file it is, or how it is painted.
const SORTS: &[&str] = &["sm", "sk", "prop", "veh", "vehicle", "bld", "building", "env", "wep", "weapon", "chr", "character", "item", "gen", "preset", "static", "mesh", "fbx", "prefab",
    "red", "green", "blue", "yellow", "black", "white", "brown", "grey", "gray", "orange", "purple", "pink", "tan"];
/// Words for pieces that come off.
const PIECES: &[&str] = &["wheel", "door", "lid", "turret", "barrel", "glass", "window", "hatch", "tire", "tyre", "handle", "lever", "hinge", "drawer", "cap", "cover", "rotor", "blade", "propeller", "track", "gun", "arm", "leg", "seat",
    "base", "top", "bottom", "roof", "hood", "bonnet", "trunk", "boot", "bumper", "magazine", "mag", "trigger", "slide", "bolt", "scope", "stock", "key", "button", "dial", "chain", "rope", "flag", "ladder", "drum", "gear", "steering", "engine", "exhaust", "shutter", "shelf", "panel", "gate", "bullet", "shell", "strap", "stand"];
/// How many of each sort of link are kept.
const MOST: usize = 12;

/// The name of a state by one of its words.
pub fn labels(w: &str) -> Vec<&'static str> {
    if w == "broken" { return BROKEN.to_vec(); }
    if w == "parts" || w == "part" { return vec!["part"]; }
    if w == "state" || w == "states" { return STATES.iter().map(|s| s.0).collect(); }
    STATES.iter().filter(|s| s.0 == w || s.2.contains(&w)).map(|s| s.0).collect()
}
/// The word the index keeps for those that have such a thing: nothing anyone could type.
pub fn term(l: &str) -> Option<String> { if l == "part" { return Some("\u{1}99".into()); } STATES.iter().position(|s| s.0 == l).map(|i| format!("\u{1}{i:02}")) }
pub fn known() -> String { STATES.iter().map(|s| s.0).collect::<Vec<_>>().join(" ") }

struct One { states: BTreeSet<&'static str>, core: Vec<String>, nums: Vec<String>, all: Vec<String> }
fn read(name: &str, kind: &str) -> One {
    let mut o = One { states: BTreeSet::new(), core: vec![], nums: vec![], all: words(name) };
    for w in &o.all {
        if is_num(w) { o.nums.push(w.trim_start_matches('0').into()); continue; }
        match STATES.iter().find(|s| s.1.contains(&kind) && s.2.contains(&w.as_str())) { Some(s) => { o.states.insert(s.0); } None => o.core.push(w.clone()) }
    }
    o
}
fn sides(r: &Rec) -> Option<[f32; 3]> {
    if r.facts.size.iter().any(|x| *x <= 0.0) { return None; }
    let mut s = r.facts.size;
    if r.has("x100?") { s = s.map(|x| x * 100.0); }
    if r.has("x0.01?") { s = s.map(|x| x * 0.01); }
    let (a, b) = (s[0].max(s[2]), s[0].min(s[2]));
    Some([a, b, s[1]])
}
/// How much two footprints differ: 1 is not at all.
fn ratio(a: &Rec, b: &Rec) -> Option<[f32; 3]> { let (x, y) = (sides(a)?, sides(b)?); Some([0, 1, 2].map(|i| x[i].max(y[i]) / x[i].min(y[i]))) }
fn skin(r: &Rec) -> HashSet<&str> { r.facts.textures.split(';').filter(|s| !s.is_empty()).collect() }

/// Links everything. Each record keeps `state:id,id;part:id;part of:id`; an id found otherwise than by name says how.
pub fn kin(recs: &mut [Rec]) {
    let mut links: Vec<BTreeMap<&'static str, Vec<(u32, &'static str)>>> = vec![BTreeMap::new(); recs.len()];
    let mut packs: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    for (i, r) in recs.iter().enumerate() { if matches!(r.kind.as_str(), "model" | "ui" | "sound" | "anim" | "texture" | "material") { packs.entry((&r.pack, &r.kind)).or_default().push(i); } }
    for ((_, kind), v) in &packs {
        let one: Vec<One> = v.iter().map(|i| read(&recs[*i].name, kind)).collect();
        // what nearly every name in a pack starts with says nothing of one
        let mut first: HashMap<&str, usize> = HashMap::new();
        for o in &one { if let Some(w) = o.all.first() { *first.entry(w).or_default() += 1; } }
        let lead: HashSet<&str> = first.into_iter().filter(|x| x.1 * 5 > one.len() && one.len() > 10).map(|x| x.0).collect();
        let loose = |o: &One| o.core.iter().enumerate().filter(|(i, w)| !(SORTS.contains(&w.as_str()) || *i == 0 && lead.contains(w.as_str()))).map(|(_, w)| crate::util::singular(w)).collect::<Vec<_>>().join(" ");
        let strict = |o: &One| o.core.iter().filter(|w| !matches!(w.as_str(), "sm" | "sk")).cloned().collect::<Vec<_>>().join(" ");
        let mut found: HashSet<(usize, usize)> = HashSet::new();
        // a door's close is not a near sound, unless there is a far one
        let shut = |a: usize, b: usize| one[a].states.contains("near") && one[a].all.iter().any(|w| w == "close") && !one[a].all.iter().any(|w| w == "near") && !one[b].states.contains("far") && !one[b].states.contains("near");
        // what differs in two things at once (its stage and its style) has nearer relations
        let far = |a: usize, b: usize| { let (x, y) = (one[a].states.difference(&one[b].states).count(), one[b].states.difference(&one[a].states).count()); x > 0 && y > 0 && x + y > 2 };
        let mut link = |a: usize, b: usize, how: &'static str, found: &mut HashSet<(usize, usize)>| {
            if a == b || shut(a, b) || shut(b, a) || one[a].states == one[b].states || far(a, b) || !found.insert((a.min(b), a.max(b))) { return; }
            for (x, y) in [(a, b), (b, a)] {
                let l: &'static str = one[y].states.iter().find(|s| !one[x].states.contains(*s)).copied().unwrap_or("plain");
                links[v[x]].entry(l).or_default().push((recs[v[y]].id, how));
            }
        };
        // names that are the same but for the state
        for pass in 0..2 {
            let mut by: HashMap<String, Vec<usize>> = HashMap::new();
            for (k, o) in one.iter().enumerate() { let l = loose(o); let s = if pass == 0 { strict(o) } else { l.clone() }; if !l.is_empty() { by.entry(s).or_default().push(k); } }
            let had: HashSet<usize> = found.iter().flat_map(|x| [x.0, x.1]).collect();
            for g in by.values().filter(|g| g.len() > 1 && g.len() < 400) {
                for a in g.iter().copied() {
                    if pass == 1 && had.contains(&a) { continue; }
                    let others: Vec<usize> = g.iter().copied().filter(|b| one[*b].states != one[a].states).collect();
                    let mut sets: BTreeMap<&BTreeSet<&str>, Vec<usize>> = BTreeMap::new();
                    for b in others { sets.entry(&one[b].states).or_default().push(b); }
                    for (_, s) in sets {
                        // the same number if there is one, else any
                        let same: Vec<usize> = s.iter().copied().filter(|b| one[*b].nums == one[a].nums).collect();
                        // another number is the same thing only when one of the two has none, carries on from the other, or is the only one it could be of
                        let lone = |x: usize| !g.iter().any(|c| *c != x && one[*c].states == one[x].states);
                        let of = |x: usize, y: usize| { let (p, q) = (&one[x], &one[y]); p.nums.is_empty() || q.nums.starts_with(&p.nums) || (p.states.len() < q.states.len() && lone(x)) };
                        let pick = if same.is_empty() { s.into_iter().filter(|b| !g.iter().any(|c| *c != a && one[*c].states == one[a].states && one[*c].nums == one[*b].nums)).collect() } else { same };
                        for b in pick.into_iter().filter(|b| one[*b].nums == one[a].nums || of(a, *b) || of(*b, a)) {
                            let (x, y) = (&recs[v[a]], &recs[v[b]]);
                            if *kind == "model" && pass == 1 && !ratio(x, y).is_some_and(|r| r[0] < 1.6 && r[1] < 1.8 && r[2] < 3.0) { continue; }
                            link(a, b, if pass == 1 && *kind == "model" { "name and size" } else { "" }, &mut found);
                        }
                    }
                }
            }
        }
        if *kind != "model" { continue; }
        // a broken thing no name leads to: its whole self stands on the same ground and shares a word or a skin
        let had: HashSet<usize> = found.iter().flat_map(|x| [x.0, x.1]).collect();
        for (a, o) in one.iter().enumerate() {
            if had.contains(&a) || !o.states.iter().any(|s| BROKEN.contains(s) && *s != "rubble") { continue; }
            let mine: HashSet<String> = loose(o).split(' ').filter(|w| w.len() > 2).map(String::from).collect();
            let me = unhex(&recs[v[a]].facts.print);
            let best = (0..one.len()).filter(|b| one[*b].states.is_empty() && loose(&one[*b]).split(' ').any(|w| mine.contains(w))).filter_map(|b| {
                let (x, y) = (&recs[v[a]], &recs[v[b]]);
                let r = ratio(x, y)?;
                if r[0] > 1.08 || r[1] > 1.08 || r[2] > 1.35 || sides(x)?[0] < 0.4 { return None; }
                let far = match (&me, unhex(&y.facts.print)) { (Some(m), Some(p)) => facts::apart(m, &p).unwrap_or(0.5), _ => 0.5 };
                let (s, t) = (skin(x), skin(y));
                let worn = !s.is_empty() && s.intersection(&t).next().is_some();
                (far < if worn { 0.1 } else { 0.06 }).then_some((far, b))
            }).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            if let Some((_, b)) = best { link(a, b, "shape", &mut found); }
        }
        // pieces: named after the whole, and no bigger; or held in its file by name
        let at: HashMap<String, usize> = v.iter().enumerate().map(|(k, i)| (recs[*i].name.to_lowercase(), k)).collect();
        let mut part = |whole: usize, piece: usize, how: &'static str| {
            let (w, p) = (v[whole], v[piece]);
            if w == p || links[w].get("part").is_some_and(|l| l.iter().any(|x| x.0 == recs[p].id)) { return; }
            links[w].entry("part").or_default().push((recs[p].id, how));
            links[p].entry("part of").or_default().push((recs[w].id, how));
        };
        for (k, i) in v.iter().enumerate() {
            let name = recs[*i].name.to_lowercase();
            let mut cut = name.len();
            while let Some(c) = name[..cut].rfind(['_', '-', ' ']) {
                cut = c;
                let Some(w) = at.get(&name[..c]).copied() else { continue };
                let extra = words(&recs[*i].name[recs[*i].name.len() - (name.len() - c)..]);
                if name.len() != recs[*i].name.len() || extra.iter().all(|x| is_num(x) || SORTS.contains(&x.as_str())) || one[k].states != one[w].states { break; }
                let fits = match (sides(&recs[*i]), sides(&recs[v[w]])) { (Some(a), Some(b)) => a[0] <= b[0].max(b[2]) * 1.02 && a.iter().product::<f32>() < b.iter().product::<f32>() * 0.9, _ => false };
                let numbered = words(&name[..c]).last().is_some_and(|x| is_num(x));
                if fits && (numbered || extra.iter().any(|x| PIECES.contains(&crate::util::singular(x).as_str()))) { part(w, k, ""); }
                break;
            }
            for n in recs[*i].facts.parts.split(';').filter(|n| !n.is_empty()) {
                let n = n.to_lowercase();
                if n == name { continue; }
                if let Some(p) = at.get(&n).copied() { if one[p].states == one[k].states { part(k, p, "file"); } }
            }
        }
    }
    for (r, l) in recs.iter_mut().zip(links) {
        r.kin = l.into_iter().map(|(k, mut v)| {
            v.sort();
            v.dedup();
            v.truncate(MOST);
            format!("{k}:{}", v.iter().map(|(id, how)| format!("{id:08x}{}{how}", if how.is_empty() { "" } else { "~" })).collect::<Vec<_>>().join(","))
        }).collect::<Vec<_>>().join(";");
    }
}
/// The links of a record, as they are kept.
pub fn each(s: &str) -> Vec<(&str, Vec<(&str, &str)>)> { s.split(';').filter_map(|l| { let (k, v) = l.split_once(':')?; Some((k, v.split(',').map(|x| x.split_once('~').unwrap_or((x, ""))).collect())) }).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    fn rec(id: u32, kind: &str, name: &str, size: [f32; 3]) -> Rec { Rec { id, kind: kind.into(), name: name.into(), pack: "p".into(), facts: facts::Facts { size, ..Default::default() }, ..Default::default() } }
    fn of(v: &[Rec], id: u32) -> &str { &v.iter().find(|r| r.id == id).unwrap().kin }
    #[test]
    fn states_go_by_name_and_number() {
        let t = [2.0, 2.0, 4.0];
        let mut v = vec![rec(1, "model", "SM_Veh_Tank_01", t), rec(2, "model", "SM_Veh_Tank_02", t), rec(3, "model", "SM_Veh_Tank_Wrecked_01", t), rec(4, "model", "SM_Veh_Tank_01_Burnt", t), rec(5, "model", "SM_Prop_Tank_01", [0.5, 0.5, 0.5]), rec(6, "model", "SM_Bld_Tank_Open", [9.0, 9.0, 9.0])];
        kin(&mut v);
        assert_eq!(of(&v, 1), "burnt:00000004;wrecked:00000003");
        assert_eq!(of(&v, 4), "plain:00000001;wrecked:00000003");
        // another number is another thing when its own number is there
        assert_eq!(of(&v, 2), "");
        assert_eq!(of(&v, 5), "");
    }
    #[test]
    fn names_that_differ_a_little_need_the_size() {
        let mut v = vec![rec(1, "model", "SA_Veh_FamilyCar_01", [2.0, 1.5, 4.0]), rec(2, "model", "SA_Prop_BurntBlack_FamilyCar_01", [2.1, 1.3, 4.1]), rec(3, "model", "SA_Prop_Burnt_Sofa_01", [2.0, 1.0, 1.0]), rec(4, "model", "SA_Veh_Sofa_01", [20.0, 9.0, 9.0])];
        kin(&mut v);
        assert_eq!(of(&v, 1), "burnt:00000002~name and size");
        assert_eq!((of(&v, 3), of(&v, 4)), ("", ""));
    }
    #[test]
    fn a_shape_alone_finds_the_whole() {
        let p = |a: u8| { let mut x = [a; 32]; x[0] = 3; facts::hex(&x) };
        let mut v = vec![rec(1, "model", "Old_Barn_Big", [8.0, 5.0, 10.0]), rec(2, "model", "Barn_Ruined_East", [8.1, 4.4, 10.0]), rec(3, "model", "Barn_Small", [8.0, 5.0, 10.0])];
        for (r, a) in v.iter_mut().zip([100, 102, 200]) { r.facts.print = p(a); }
        kin(&mut v);
        assert_eq!(of(&v, 2), "plain:00000001~shape");
        assert_eq!(of(&v, 3), "");
    }
    #[test]
    fn parts_are_smaller_and_named_after_the_whole() {
        let mut v = vec![rec(1, "model", "Car_01", [2.0, 1.5, 4.0]), rec(2, "model", "Car_01_Wheel_fl", [0.2, 0.6, 0.6]), rec(3, "model", "Car_01_Trailer", [2.5, 3.0, 9.0]), rec(4, "model", "Car_01_Red", [2.0, 1.5, 4.0]), rec(5, "model", "Wall", [4.0, 3.0, 0.2]), rec(6, "model", "Wall_Corner", [1.0, 3.0, 0.2]), rec(7, "model", "Wall_Window", [1.0, 1.0, 0.2]), rec(8, "model", "Boat", [2.0, 2.0, 6.0]), rec(9, "model", "Oar", [0.1, 0.1, 2.0])];
        v[7].facts.parts = "Oar;Boat".into();
        kin(&mut v);
        assert_eq!((of(&v, 1), of(&v, 2)), ("part:00000002", "part of:00000001"));
        assert_eq!((of(&v, 3), of(&v, 4), of(&v, 6)), ("", "", ""));
        assert_eq!((of(&v, 5), of(&v, 8)), ("part:00000007", "part:00000009~file"));
    }
    #[test]
    fn sounds_and_buttons_have_states() {
        let z = [0.0; 3];
        let mut v = vec![rec(1, "sound", "engine_start", z), rec(2, "sound", "engine_loop", z), rec(3, "sound", "engine_stop", z), rec(4, "ui", "Button_01", z), rec(5, "ui", "Button_01_Hover", z), rec(6, "ui", "Button_01_Pressed", z), rec(7, "model", "engine_loop_thing", z)];
        kin(&mut v);
        assert_eq!(of(&v, 2), "end:00000003;start:00000001");
        assert_eq!(of(&v, 4), "hover:00000005;pressed:00000006");
        // a door that closes is no nearer than one that opens; a close shot is nearer than a far one
        let mut v = vec![rec(1, "sound", "door_wood", z), rec(2, "sound", "door_wood_close", z), rec(3, "sound", "shot_close", z), rec(4, "sound", "shot_far", z), rec(5, "ui", "Shield_01", z), rec(6, "ui", "Shield_02", z), rec(7, "ui", "Shield_03_Disabled", z), rec(8, "ui", "Shield_01_Hover_02", z)];
        kin(&mut v);
        assert_eq!((of(&v, 1), of(&v, 2), of(&v, 3)), ("", "", "far:00000004"));
        assert_eq!((of(&v, 7), of(&v, 8)), ("", "plain:00000005"));
    }
    #[test]
    fn two_states_apart_is_not_a_pair() {
        let z = [0.0; 3];
        let mut v = vec![rec(1, "anim", "Walk_Loop_Femn", z), rec(2, "anim", "Walk_Exit_Masc", z), rec(3, "anim", "Walk_Exit_Femn", z)];
        kin(&mut v);
        assert_eq!((of(&v, 1), of(&v, 2)), ("end:00000003", "feminine:00000003"));
        let t = [2.0, 2.0, 4.0];
        let mut v = vec![rec(1, "model", "Car_01", t), rec(2, "model", "Car_Burnt_Destroyed_01", t), rec(3, "model", "Car_Open_01", t)];
        kin(&mut v);
        assert_eq!((of(&v, 1), of(&v, 3)), ("burnt:00000002;open:00000003", "plain:00000001"));
    }
}
