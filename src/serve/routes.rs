//! The routes of docs/API.md. A route takes ids and names, never a path; every name is checked before it touches
//! the disk, and what is said of a file starts at the library's top folder.
use super::http::{Request, Response};
use super::keys::{self, Who};
use super::Server;
use crate::ctx::Ctx;
use crate::index::Rec;
use crate::notes::{self, Notes};
use crate::search::Index;
use crate::tar::Part;
use crate::util::{json_str, Json};
use crate::Args;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A sheet handed out by address is kept this long.
pub const SHEET_SECS: u64 = 600;
/// What `get` sends at most in one tar.
pub const MOST_TAR: u64 = 256 << 20;
/// The sides a picture is drawn at: a few, so the cache of them stays small.
pub const SIDES: [usize; 5] = [64, 128, 256, 320, 512];
/// Past this many pictures the cache is emptied.
const MOST_PICTURES: usize = 20_000;
/// What `run` may run, and the options it may be given: none names a file on the server.
pub const RUNS: [&str; 11] = ["find", "show", "like", "theme", "packs", "sheet", "pick", "collider", "describe", "version", "help"];
/// The options `get` takes here besides `for`: what shapes the files. Where they go, what is overwritten and where
/// the credits are kept is the caller's (DEST, --force, --credits).
pub const GET_OPTS: [&str; 15] = ["as", "collider", "real-size", "mono", "rate", "trim", "level", "side", "flip-green", "related", "fit", "within", "max", "still", "limbs"];
/// What the server's own get is told: its manifest goes in DEST, the folder the tar is made of. No command line
/// can say it.
pub const IN_DEST: &str = " in dest";
/// In a get's tar, when it failed part way: what failed. What it holds besides is what was written.
pub const FAILED: &str = ".afk/failed.txt";
/// The tar entry that holds what `get` said: what was made, approximated and left behind. Not a file for DEST.
pub const REPORT: &str = ".afk/get.txt";
const RUN_OPTS: [&str; 29] = ["kind", "size", "tris", "pack", "n", "collider", "in-game", "all", "plain", "json", "sheet", "near", "with", "from", "cell", "variants", "brief",
    "to-scale", "no-sheet", "for", "paths", "on", "fit", "max", "within", "limbs", "still", "save", "no-words"];

/// A JSON body, declared as one: a page of another site can send a form, never a typed JSON request.
pub fn body(r: &Request) -> Result<Json, Response> {
    let t = r.header("content-type").unwrap_or("");
    if !t.split(';').next().unwrap_or("").trim().eq_ignore_ascii_case("application/json") { return Err(Response::error(400, "send JSON, with Content-Type: application/json")); }
    Json::whole(&r.body).ok_or_else(|| Response::error(400, "the body is not JSON"))
}
fn ok(j: String) -> Response { Response::json(200, j) }
fn needs(who: &Who, a: &str) -> Option<Response> {
    (!who.may(a)).then(|| Response::json(403, format!("{{\"error\":{},\"needs\":{}}}\n", json_str(&format!("this key may not do this; it needs {a}")), json_str(a))))
}
fn num(r: &Request, k: &str, d: usize, lo: usize, hi: usize) -> Result<usize, Response> {
    match r.q(k) { None => Ok(d), Some(v) => v.parse().ok().filter(|n| (lo..=hi).contains(n)).ok_or_else(|| Response::error(400, &format!("{k}: a number, {lo} to {hi}"))) }
}
fn yes(r: &Request, k: &str) -> bool { matches!(r.q(k), Some("1" | "true" | "yes")) }

/// What a command run for this caller reads: its own seen file, the ids its game rejected, sheets by address.
pub fn ctx(sv: &Server, who: &Who, ix: Arc<Index>, rejected: Vec<String>) -> Ctx {
    let mut cx = Ctx::server(&sv.home);
    cx.seen = sv.dir.join("seen").join(format!("{}.tsv", who.name));
    cx.rejected = rejected.into_iter().filter(|i| notes::id_ok(i)).collect();
    cx.sheets = sv.dir.join("sheets");
    cx.keep_secs = SHEET_SECS;
    cx.sheet_url = Some("/api/v1/sheets/".into());
    cx.top = crate::ctx::top(&crate::index::sources());
    cx.ix = Some(ix);
    cx.by = who.name.clone();
    cx
}
/// Arguments made from a query, as the command line would have them.
fn args(words: Vec<String>, opts: &[(&str, Option<&str>)]) -> Args {
    Args { words, opts: opts.iter().filter_map(|(k, v)| v.map(|v| (k.to_string(), v.to_string()))).collect() }
}
fn row(ix: &Index, id: &str) -> Result<u32, Response> {
    if !notes::id_ok(id) { return Err(Response::error(400, "an id is 8 hex digits")); }
    ix.by_id(id).first().copied().ok_or_else(|| Response::error(404, &format!("no asset {id}")))
}
fn list(v: impl IntoIterator<Item = impl AsRef<str>>) -> String { v.into_iter().filter(|s| !s.as_ref().is_empty()).map(|s| json_str(s.as_ref())).collect::<Vec<_>>().join(",") }
fn hex(id: u32) -> String { format!("{id:08x}") }

/// A thing's short form.
pub fn thing(n: &Notes, r: &Rec) -> String { thing_says(n, r, &says(r)) }
fn says(r: &Rec) -> String { crate::real::fit(&r.name, r.facts.size).filter(|_| r.kind == "model").map(|x| x.line()).unwrap_or_default() }
fn thing_says(n: &Notes, r: &Rec, says: &str) -> String {
    let f = &r.facts;
    let id = hex(r.id);
    format!("{{\"id\":\"{id}\",\"kind\":{},\"name\":{},\"pack\":{},\"size\":[{:.3},{:.3},{:.3}],\"tris\":{},\"ms\":{},\"px\":[{},{}],\"variants\":{},\"flags\":[{}],\"mine\":[{}],\"says\":{}}}",
        json_str(&r.kind), json_str(&r.name), json_str(&r.pack), f.size[0], f.size[1], f.size[2], f.tris, f.ms, f.px[0], f.px[1], r.variants,
        list(r.flags.split(' ').filter(|x| *x != "twin")), list(n.tags.get(&id).into_iter().flatten()), json_str(says))
}
/// The long form: the short form and all that is known.
fn long(sv: &Server, ix: &Index, n: &Notes, r: &Rec, cx: &Ctx) -> String {
    let mut j = thing(n, r);
    j.pop();
    let f = &r.facts;
    let id = hex(r.id);
    let c = crate::textures(ix, std::slice::from_ref(r), false);
    let print = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::tile(r, &c, 64, None))).ok().and_then(|x| x.ok()).map(|x| x.1).unwrap_or_default();
    let me = ix.by_id(&id).first().map(|x| ix.row(*x).design);
    let mut fam: Vec<u32> = ix.in_pack(&r.pack).into_iter().filter(|x| Some(ix.row(*x).design) == me).collect();
    fam.sort();
    let family: Vec<String> = fam.into_iter().map(|x| ix.rec(x)).filter(|o| o.id != r.id && o.kind == r.kind && o.pack == r.pack).map(|o| hex(o.id)).collect();
    let related: Vec<String> = crate::kin::each(&r.kin).iter().map(|(k, v)| format!("{}:[{}]", json_str(k), list(v.iter().map(|x| x.0)))).collect();
    let sets: Vec<String> = notes::sets(&sv.home).into_iter().filter(|s| s.roles.iter().any(|x| x.id.as_deref() == Some(id.as_str()))).map(|s| s.name).collect();
    let paths: Vec<String> = crate::full(r).iter().map(|p| cx.shown(p)).collect();
    let _ = write!(j, ",\"colliders\":{},\"lods\":{},\"builds\":[{}],\"in_game\":[{}],\"also_in\":[{}],\"textures\":[{}],\"tags\":[{}],\"parts\":[{}],\"print\":{},\"is\":{},\"called\":{},\"hidden\":{},\"family\":[{}],\"related\":{{{}}},\"sets\":[{}],\"paths\":[{}]}}",
        json_str(&f.colliders), f.lods, list(r.builds.split(' ')), list(r.games.split(',')), list(r.also.split(',')), list(f.textures.split(';')), list(f.tags.split(' ')),
        list(f.parts.split(';')), json_str(&print), json_str(ix.is_of(r).map(|t| t.text).unwrap_or("")), json_str(n.called.get(&id).map(|s| s.as_str()).unwrap_or("")),
        n.hidden.contains(&id), list(&family), related.join(","), list(&sets), list(&paths));
    j
}

pub fn api(sv: &Server, r: &Request, who: &Who, p: &[&str]) -> Response {
    let m = r.method.as_str();
    let ix = || sv.index().map_err(|e| Response::error(503, &e));
    let go = || -> Result<Response, Response> {
        Ok(match (m, p) {
            ("GET", ["me"]) => {
                let n = ix().map(|i| i.n).unwrap_or(0);
                ok(format!("{{\"who\":{},\"can\":[{}],\"things\":{n},\"indexed\":{},\"version\":{}}}", json_str(&who.name), list(&who.can), sv.indexed(), json_str(env!("CARGO_PKG_VERSION"))))
            }
            ("GET", ["things", id]) => { if let Some(e) = needs(who, "look") { return Err(e); } let ix = ix()?; let n = row(&ix, id)?; let cx = ctx(sv, who, ix.clone(), vec![]); ok(long(sv, &ix, &Notes::read(&sv.home), &ix.rec(n), &cx)) }
            ("GET", ["things", id, "like"]) => { if let Some(e) = needs(who, "look") { return Err(e); } like(sv, r, who, id)? }
            ("GET", ["things", id, "picture"]) => { if let Some(e) = needs(who, "look") { return Err(e); } picture(sv, r, id)? }
            ("GET", ["things", id, "sound"]) => { if let Some(e) = needs(who, "look") { return Err(e); } sound(sv, id)? }
            ("PUT", ["things", id, what @ ("tags" | "called" | "hidden")]) => { if let Some(e) = needs(who, "note") { return Err(e); } note(sv, r, who, id, what)? }
            ("GET", ["find"]) => { if let Some(e) = needs(who, "look") { return Err(e); } find(sv, r, who)? }
            ("GET", ["sheet"]) => { if let Some(e) = needs(who, "look") { return Err(e); } sheet(sv, r, who)? }
            ("GET", ["sheets", name]) => { if let Some(e) = needs(who, "look") { return Err(e); } kept_sheet(sv, name)? }
            ("GET", ["scene"]) => { if let Some(e) = needs(who, "look") { return Err(e); } scene(sv, r, who)? }
            ("PUT", ["sets", name]) => { if let Some(e) = needs(who, "note") { return Err(e); } put_set(sv, r, who, name)? }
            ("GET", ["theme"]) => { if let Some(e) = needs(who, "look") { return Err(e); } theme(sv, r, who)? }
            ("GET", ["packs"]) => { if let Some(e) = needs(who, "look") { return Err(e); } packs(r)? }
            ("GET", ["packs", name]) => { if let Some(e) = needs(who, "look") { return Err(e); } pack(sv, r, name)? }
            ("GET", ["sets"]) => { if let Some(e) = needs(who, "look") { return Err(e); } sets_list(sv) }
            ("GET", ["sets", name]) => { if let Some(e) = needs(who, "look") { return Err(e); } set_said(sv, name)? }
            ("GET", ["sets", name, "sheet"]) => { if let Some(e) = needs(who, "look") { return Err(e); } set_sheet(sv, r, who, name)? }
            ("PUT", ["sets", name, "roles", role]) => { if let Some(e) = needs(who, "note") { return Err(e); } put_role(sv, r, who, name, role)? }
            ("DELETE", ["sets", name, "roles", role]) => {
                if let Some(e) = needs(who, "note") { return Err(e); }
                let _g = sv.lock();
                match notes::drop_role(&sv.home, name, role).map_err(|e| Response::error(500, &e))? { Some(_) => set_said(sv, name)?, None => return Err(Response::error(404, &format!("no set {name}"))) }
            }
            ("DELETE", ["sets", name]) => {
                if let Some(e) = needs(who, "note") { return Err(e); }
                let _g = sv.lock();
                if notes::drop_set(&sv.home, name).map_err(|e| Response::error(500, &e))? { Response::empty(204) } else { return Err(Response::error(404, &format!("no set {name}"))) }
            }
            ("POST", ["get"]) => { if let Some(e) = needs(who, "get") { return Err(e); } get(sv, r, who)? }
            ("POST", ["words", name]) => { if let Some(e) = needs(who, "note") { return Err(e); } words(sv, r, who, name)? }
            ("POST", ["run"]) => { if let Some(e) = needs(who, "look") { return Err(e); } run(sv, r, who)? }
            ("GET", ["tokens"]) => {
                if let Some(e) = needs(who, "run") { return Err(e); }
                let v: Vec<String> = sv.keys.list().iter().map(|t| format!("{{\"name\":{},\"can\":[{}],\"made\":{},\"used\":{}}}", json_str(&t.name), list(&t.can), t.made, t.used)).collect();
                ok(format!("{{\"tokens\":[{}]}}", v.join(",")))
            }
            ("DELETE", ["tokens", name]) => {
                if let Some(e) = needs(who, "run") { return Err(e); }
                if !keys::name_ok(name) { return Err(Response::error(400, "a token's name")); }
                if sv.keys.drop(name).map_err(|e| Response::error(500, &e))? { Response::empty(204) } else { return Err(Response::error(404, &format!("no token {name}"))) }
            }
            ("GET", ["status"]) => { if let Some(e) = needs(who, "run") { return Err(e); } status(sv)? }
            (_, ["words", _]) | (_, ["me" | "find" | "scene" | "sheet" | "theme" | "packs" | "sets" | "get" | "run" | "tokens" | "status"]) => return Err(Response::error(405, "not with that method")),
            _ => return Err(Response::error(404, "no such route; see docs/API.md")),
        })
    };
    go().unwrap_or_else(|e| e)
}

fn like(sv: &Server, r: &Request, who: &Who, id: &str) -> Result<Response, Response> {
    let ix = sv.index().map_err(|e| Response::error(503, &e))?;
    let row = row(&ix, id)?;
    let n = num(r, "n", 12, 1, 60)?;
    let cx = ctx(sv, who, ix.clone(), vec![]);
    let a = args(vec![], &[("near", r.q("near"))]);
    let f = crate::filter(&a, &cx, &ix).map_err(|e| Response::error(400, &e))?;
    let v = ix.like(row, &f, n).ok_or_else(|| Response::error(404, "nothing is known of what it is like"))?;
    let notes = Notes::read(&sv.home);
    let l: Vec<String> = v.into_iter().map(|(o, d)| format!("{{\"score\":{:.2},\"thing\":{}}}", (1.0 - d * 4.0).max(0.0), thing(&notes, &ix.rec(o)))).collect();
    Ok(ok(format!("{{\"of\":{},\"like\":[{}]}}", thing(&notes, &ix.rec(row)), l.join(","))))
}

fn picture(sv: &Server, r: &Request, id: &str) -> Result<Response, Response> {
    let ix = sv.index().map_err(|e| Response::error(503, &e))?;
    let n = row(&ix, id)?;
    let side = num(r, "side", 320, 1, 4096)?;
    let side = *SIDES.iter().find(|s| **s >= side).unwrap_or(&512);
    let on = r.q("on").unwrap_or("dark");
    if !matches!(on, "dark" | "light" | "check") { return Err(Response::error(400, "on: dark, light or check")); }
    let person = yes(r, "person");
    // the picture changes only when what is known of the thing does
    let mut s = crate::util::Sum::new();
    s.add(ix.raw(n));
    s.add(format!("\0{side}\0{on}\0{person}\0{}", env!("CARGO_PKG_VERSION")).as_bytes());
    let tag = s.end();
    let etag = format!("\"{tag}\"");
    let cached = |b: Vec<u8>| Response::bytes("image/png", b).with("ETag", &etag).with("Cache-Control", "private, max-age=86400");
    if r.header("if-none-match") == Some(etag.as_str()) { return Ok(Response::empty(304).with("ETag", &etag).with("Cache-Control", "private, max-age=86400")); }
    let dir = sv.dir.join("pictures");
    let file = dir.join(format!("{id}-{tag}.png"));
    if let Ok(b) = std::fs::read(&file) { return Ok(cached(b)); }
    let rec = ix.rec(n);
    let c = crate::textures(&ix, std::slice::from_ref(&rec), false);
    let ppm = (person && rec.kind == "model").then(|| crate::facts::solid::scale_for(&[rec.facts.size, crate::PERSON], side)).flatten();
    let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::tile(&rec, &c, side, ppm))).unwrap_or(Err("reader failed".into()));
    let (mut p, _) = drawn.map_err(|e| Response::error(404, &format!("{}: {e}", rec.name)))?;
    if let Some(k) = ppm { crate::facts::solid::person(&mut p, k); }
    let back = crate::art::back(on).map_err(|e| Response::error(400, &e))?;
    let b = crate::art::encode(&crate::art::alone(&p, side, &back));
    if std::fs::create_dir_all(&dir).is_ok() {
        if std::fs::read_dir(&dir).map(|d| d.count()).unwrap_or(0) >= MOST_PICTURES { let _ = std::fs::remove_dir_all(&dir); let _ = std::fs::create_dir_all(&dir); }
        let _ = crate::util::write_atomic(&file, &b);
    }
    Ok(cached(b))
}

fn sound(sv: &Server, id: &str) -> Result<Response, Response> {
    let ix = sv.index().map_err(|e| Response::error(503, &e))?;
    let rec = ix.rec(row(&ix, id)?);
    if rec.kind != "sound" { return Err(Response::error(404, &format!("{} is a {}, not a sound", rec.name, rec.kind))); }
    let p = crate::heard(&rec).ok_or_else(|| Response::error(404, "no WAV of it that can be read"))?;
    let (mut p, _) = crate::facts::sound::made(p, &crate::facts::sound::Want { mono: true, rate: Some(22050), trim: false, level: None });
    let most = p.rate as usize * 30;
    for c in p.ch.iter_mut() { c.truncate(most); }
    Ok(Response::bytes("audio/wav", crate::facts::sound::encode(&p)).with("Cache-Control", "private, max-age=86400"))
}

fn note(sv: &Server, r: &Request, who: &Who, id: &str, what: &str) -> Result<Response, Response> {
    let ix = sv.index().map_err(|e| Response::error(503, &e))?;
    let n = row(&ix, id)?;
    let j = body(r)?;
    let _g = sv.lock();
    let mut notes = Notes::read(&sv.home);
    match what {
        "tags" => {
            let v: Vec<String> = j.get("tags").map(|t| t.arr().iter().map(|x| x.str().map(String::from).ok_or(())).collect::<Result<_, _>>()).ok_or_else(|| Response::error(400, "body {\"tags\": [\"...\"]}"))?.map_err(|_| Response::error(400, "tags are words"))?;
            let v = Notes::check_tags(&v).map_err(|e| Response::error(400, &e))?;
            if v.is_empty() { notes.tags.remove(id); } else { notes.tags.insert(id.into(), v); }
        }
        "called" => {
            let s = j.get("name").and_then(|x| x.str()).ok_or_else(|| Response::error(400, "body {\"name\": \"...\"}"))?;
            if s.trim().is_empty() { notes.called.remove(id); } else { notes.called.insert(id.into(), notes::said(s, notes::CALLED_LEN).ok_or_else(|| Response::error(400, &format!("a name is at most {} letters", notes::CALLED_LEN)))?); }
        }
        _ => {
            let h = j.get("hidden").and_then(|x| x.bool()).ok_or_else(|| Response::error(400, "body {\"hidden\": true}"))?;
            if h { notes.hidden.insert(id.into()); } else { notes.hidden.remove(id); }
        }
    }
    notes.save(&sv.home).map_err(|e| Response::error(500, &e))?;
    let cx = ctx(sv, who, ix.clone(), vec![]);
    Ok(ok(long(sv, &ix, &notes, &ix.rec(n), &cx)))
}

fn find(sv: &Server, r: &Request, who: &Who) -> Result<Response, Response> {
    let ix = sv.index().map_err(|e| Response::error(503, &e))?;
    let n = num(r, "n", 12, 1, 60)?;
    let qs = crate::questions(&[r.q("q").unwrap_or("").to_string()]);
    if qs.is_empty() && r.q("kind").is_none() { return Err(Response::error(400, "q: what to find, questions between commas")); }
    if qs.len() > 12 { return Err(Response::error(400, "at most 12 questions at once")); }
    let a = args(vec![], &[("kind", r.q("kind")), ("size", r.q("size")), ("tris", r.q("tris")), ("pack", r.q("pack")), ("near", r.q("near")), ("with", r.q("with"))]);
    let cx = ctx(sv, who, ix.clone(), vec![]);
    let f = crate::filter(&a, &cx, &ix).map_err(|e| Response::error(400, &e))?;
    let notes = Notes::read(&sv.home);
    let qs = if qs.is_empty() { vec![String::new()] } else { qs };
    let mut groups = Vec::new();
    for q in &qs {
        let mut ans = if q.is_empty() { ix.every(&f, n * 2) } else { ix.find(q, &f, n * 2) };
        crate::once(&ix, &mut ans, n);
        let (mut m, mut o, mut say) = (Vec::new(), Vec::new(), Vec::new());
        for h in &ans.hits {
            let rec = ix.rec(h.rec);
            if h.lacks.is_empty() && (h.near.is_empty() || h.kin) && h.sting == 0 { m.push(thing(&notes, &rec)); continue; }
            let mut why: Vec<String> = h.near.iter().map(|(w, t)| if w == t { format!("only in it: {w}") } else { format!("{t} for {w}") }).collect();
            if !h.lacks.is_empty() { why.push(format!("no {}", h.lacks.join(", no "))); }
            if h.sting > 0 { why.push("a sting".into()); }
            let s = says(&rec);
            if !s.is_empty() { why.push(s); }
            o.push(thing_says(&notes, &rec, &why.join("; ")));
        }
        match ans.verdict {
            "none" if ans.hits.is_empty() => say.push("no good match".to_string()),
            "none" => say.push("no good match; the closest follow".into()),
            "near" => say.push("nothing has every word itself".into()),
            "fair" => say.push("nothing has every word".into()),
            _ => {}
        }
        if !ans.unknown.is_empty() { say.push(format!("no asset has: {}", ans.unknown.iter().map(|(w, s)| match s { Some(s) => format!("{w} (is it {s}?)"), None => w.clone() }).collect::<Vec<_>>().join(", "))); }
        let printed: Vec<u32> = ans.hits.iter().map(|h| h.rec).collect();
        say.extend(crate::folder_hints(&ix, &printed, q));
        if !q.is_empty() && !matches!(ans.verdict, "strong" | "all") && crate::theme::named_by_packs(&ix, q) { say.push(format!("a theme? afk theme \"{q}\"")); }
        groups.push(format!("{{\"question\":{},\"match\":[{}],\"other\":[{}],\"say\":[{}]}}", json_str(q), m.join(","), o.join(","), list(&say)));
    }
    Ok(ok(format!("{{\"groups\":[{}]}}", groups.join(","))))
}

/// Runs a drawing command for a caller and hands back its first sheet, deleted after.
fn drawn(sv: &Server, who: &Who, cmd: &str, a: &Args) -> Result<Response, Response> {
    let ix = sv.index().map_err(|e| Response::error(503, &e))?;
    let cx = ctx(sv, who, ix, vec![]);
    let mut out = String::new();
    crate::run(cmd, a, &cx, &mut out).map_err(|e| Response::error(400, &e))?;
    let files = cx.drew.take();
    let first = files.first().ok_or_else(|| Response::error(404, "nothing to draw"))?;
    let b = std::fs::read(first).map_err(|e| Response::error(500, &e.to_string()))?;
    for f in &files { let _ = std::fs::remove_file(f); }
    Ok(Response::bytes("image/png", b))
}
fn sheet(sv: &Server, r: &Request, who: &Who) -> Result<Response, Response> {
    let ids: Vec<String> = r.q("ids").unwrap_or("").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    if ids.is_empty() || ids.len() > 36 { return Err(Response::error(400, "ids: 1 to 36 ids between commas")); }
    if let Some(b) = ids.iter().find(|i| !notes::id_ok(i)) { return Err(Response::error(400, &format!("{b}: an id is 8 hex digits"))); }
    if yes(r, "variants") && ids.len() != 1 { return Err(Response::error(400, "variants=1 draws one id's family")); }
    let on = r.q("on").unwrap_or("auto");
    if !matches!(on, "auto" | "dark" | "mid" | "light" | "check") { return Err(Response::error(400, "on: dark, light or check")); }
    let cell = num(r, "cell", 160, 48, 512)?.to_string();
    let a = args(ids, &[("on", Some(on)), ("cell", Some(&cell)), ("to-scale", yes(r, "to_scale").then_some("")), ("variants", yes(r, "variants").then_some("")), ("brief", Some(""))]);
    drawn(sv, who, "sheet", &a)
}
/// A sheet a command drew for `run`, by its address, while it is kept.
fn kept_sheet(sv: &Server, name: &str) -> Result<Response, Response> {
    let ok_name = name.strip_prefix("afk-sheet-").and_then(|n| n.strip_suffix(".png")).is_some_and(|h| h.len() == 32 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
    if !ok_name { return Err(Response::error(404, "no such sheet")); }
    let f = sv.dir.join("sheets").join(name);
    let young = std::fs::metadata(&f).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() < SHEET_SECS);
    if !young { return Err(Response::error(404, "no such sheet; they are kept ten minutes")); }
    Ok(Response::bytes("image/png", std::fs::read(&f).map_err(|_| Response::error(404, "no such sheet"))?).with("Cache-Control", "private, max-age=600"))
}

fn counts(s: &str) -> String {
    let v: Vec<String> = s.split(", ").filter_map(|c| { let (n, k) = c.trim().split_once(' ')?; Some(format!("{}:{}", json_str(k), n.parse::<u64>().ok()?)) }).collect();
    format!("{{{}}}", v.join(","))
}
fn theme(sv: &Server, r: &Request, who: &Who) -> Result<Response, Response> {
    let q = r.q("q").unwrap_or("").trim().to_string();
    if q.is_empty() { return Err(Response::error(400, "q: the theme's words")); }
    let n = num(r, "n", 5, 1, 20)?.to_string();
    let ix = sv.index().map_err(|e| Response::error(503, &e))?;
    let cx = ctx(sv, who, ix.clone(), vec![]);
    let a = args(vec![q], &[("n", Some(&n)), ("no-sheet", Some(""))]);
    let mut got = Some((Vec::new(), Vec::new()));
    let mut out = String::new();
    crate::theme::run_into(&a, &cx, &mut out, &mut got).map_err(|e| Response::error(400, &e))?;
    let (packs, also) = got.unwrap_or_default();
    let notes = Notes::read(&sv.home);
    let p: Vec<String> = packs.iter().map(|p| format!("{{\"pack\":{},\"has\":[{}],\"lacks\":[{}],\"label\":[{}],\"holds\":{},\"count\":{},\"goes_with\":[{}],\"look\":[{}]}}",
        json_str(&p.pack), list(&p.has), list(&p.lacks), list(&p.label), json_str(&p.holds.iter().map(|(n, c)| format!("{n} {c}")).collect::<Vec<_>>().join(", ")), counts(&p.counts), list(&p.goes_with),
        p.look.iter().map(|x| thing(&notes, &ix.rec(*x))).collect::<Vec<_>>().join(","))).collect();
    let al: Vec<String> = also.iter().map(|x| format!("{{\"kind\":{},\"count\":{},\"words\":[{}]}}", json_str(x.kind), x.count, list(&x.words))).collect();
    Ok(ok(format!("{{\"packs\":[{}],\"also\":[{}]}}", p.join(","), al.join(","))))
}
/// A thing's role in a scene, from its name: the word it is, past what says only its sort and the scene's own word
/// (SM_Prop_Camp_Tent_01: tent); a character keeps the scene's word (SM_Chr_Female_Pirate_01: female pirate).
fn role_of(name: &str, asked: &str) -> String {
    let all: Vec<String> = crate::util::words(name).into_iter().filter(|w| !crate::util::is_num(w) && w.len() > 2).map(|w| crate::util::singular(&w)).collect();
    let person = crate::util::words(name).iter().any(|w| crate::words::sort_of(w) == Some("character"));
    // words that say which copy a thing is, not what it is
    let copy = |w: &str| matches!(w, "atlased" | "mini" | "insert" | "extra" | "alt" | "variant" | "lod" | "mat" | "combined" | "merged");
    let v: Vec<&String> = all.iter().filter(|w| !crate::words::PREFIXES.contains(&w.as_str()) && crate::words::sort_of(w).is_none() && !copy(w)).collect();
    let own: Vec<&String> = v.iter().copied().filter(|w| w.as_str() != asked).collect();
    // a name that ends in the asked word is a thing for that place (Sign_ScienceLab, Flag_Pirate): its first word says what
    let ends = v.last().is_some_and(|w| w.as_str() == asked) && !person;
    match (if ends { own.first() } else { own.last() }, person && v.iter().any(|w| w.as_str() == asked)) {
        (Some(a), true) => format!("{a} {asked}"),
        (Some(a), false) => a.to_string(),
        (None, _) => v.last().map_or(asked.to_string(), |w| w.to_string()),
    }
}
/// Names that are no one thing a scene is made of: a whole set of characters, a building put together, a demo.
fn no_role(name: &str) -> bool {
    crate::util::words(name).iter().any(|w| matches!(w.as_str(), "characters" | "preset" | "presets" | "demo" | "overview" | "layout" | "example" | "showcase"))
}
/// What a scene needs past the things its words name, the question each is asked, and its kind.
const NEEDS: [(&str, &str, &str); 3] = [("ground", "ground", "material"), ("ambience", "ambience", "sound"), ("music", "music", "sound")];
/// The packs a scene is made of: the first whose look leads, then each that brings a word the others lack, at most this many.
const SCENE_PACKS: usize = 3;
/// `GET /scene?q=WORDS&n=8`: a draft set across the packs that make the scene up together.
fn scene(sv: &Server, r: &Request, who: &Who) -> Result<Response, Response> {
    let q = r.q("q").unwrap_or("").trim().to_string();
    if q.is_empty() || q.len() > 300 { return Err(Response::error(400, "q: the scene in words, at most 300 letters")); }
    let n = num(r, "n", 8, 1, 24)?;
    let ix = sv.index().map_err(|e| Response::error(503, &e))?;
    let cx = ctx(sv, who, ix.clone(), vec![]);
    let mut got = Some((Vec::new(), Vec::new()));
    let mut out = String::new();
    crate::theme::run_into(&args(vec![q.clone()], &[("n", Some("10")), ("no-sheet", Some(""))]), &cx, &mut out, &mut got).map_err(|e| Response::error(400, &e))?;
    let (packs, also) = got.unwrap_or_default();
    // the scene's words, in the order it gave them
    let known: std::collections::HashSet<&String> = packs.iter().flat_map(|p| p.has.iter().chain(&p.lacks)).collect();
    let mut words: Vec<String> = Vec::new();
    for w in crate::util::words(&q).iter().map(|w| crate::util::singular(w)) { if known.contains(&w) && !words.contains(&w) { words.push(w); } }
    for w in known { if !words.contains(w) { words.push(w.clone()); } }
    let mut cover: Vec<(String, Vec<String>)> = Vec::new();
    for p in &packs {
        if cover.len() >= SCENE_PACKS { break; }
        let new: Vec<String> = p.has.iter().filter(|w| !cover.iter().any(|c| c.1.contains(w))).cloned().collect();
        if cover.is_empty() || !new.is_empty() { cover.push((p.pack.clone(), new)); }
    }
    let missing: Vec<String> = words.iter().filter(|w| !cover.iter().any(|c| c.1.contains(w))).cloned().collect();
    let near = cover.iter().map(|c| c.0.as_str()).collect::<Vec<_>>().join(",");
    let near = (!near.is_empty()).then_some(near.as_str());
    let opts = |kind: Option<&str>| args(vec![], &[("kind", kind), ("size", r.q("size")), ("tris", r.q("tris")), ("with", r.q("with")), ("near", near)]);
    // the things a scene's words name are models unless another kind is asked; its sounds and ground come below
    let f = crate::filter(&opts(Some(r.q("kind").unwrap_or("model"))), &cx, &ix).map_err(|e| Response::error(400, &e))?;
    let notes = Notes::read(&sv.home);
    let mut used: std::collections::HashSet<u32> = std::collections::HashSet::new();
    let mut names: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut take = |v: &[u32], used: &mut std::collections::HashSet<u32>| -> Vec<u32> {
        v.iter().copied().filter(|x| used.insert(ix.row(*x).design) && names.insert(ix.name_of(*x).to_ascii_lowercase())).take(4).collect()
    };
    // each word's things, by the role their names give them, a word at a time in turn
    // first what has the word in its own name, then what has it only by its pack, folder or materials
    let mut by_word: Vec<Vec<(String, Vec<u32>)>> = Vec::new();
    let mut lent: Vec<Vec<(String, Vec<u32>)>> = Vec::new();
    for w in &words {
        let mut ans = ix.find(w, &f, 60);
        crate::once(&ix, &mut ans, 60);
        let mut roles: Vec<(String, Vec<u32>)> = Vec::new();
        let mut other: Vec<(String, Vec<u32>)> = Vec::new();
        // a word found only inside another (night in Knight) is not had
        for h in ans.hits.iter().filter(|h| h.lacks.is_empty() && h.near.is_empty() && h.part.is_empty() && !no_role(&ix.name_of(h.rec))) {
            let roles = if h.from.is_none() && h.said.is_none() { &mut roles } else { &mut other };
            let role = role_of(&ix.name_of(h.rec), w);
            match roles.iter_mut().find(|x| x.0 == role) { Some(x) => x.1.push(h.rec), None => roles.push((role, vec![h.rec])) }
        }
        by_word.push(roles);
        lent.push(other);
    }
    let room = n.saturating_sub(NEEDS.len()).max(1);
    let mut roles: Vec<(String, Vec<u32>, &str)> = Vec::new();
    for pass in [&by_word, &lent] {
        let mut k = 0;
        while roles.len() < room && pass.iter().any(|v| k < v.len()) {
            for v in pass.iter() {
                if roles.len() >= room { break; }
                let Some((role, recs)) = v.get(k) else { continue };
                if roles.iter().any(|x| x.0 == *role) { continue; }
                let got = take(recs, &mut used);
                if !got.is_empty() { roles.push((role.clone(), got, "")); }
            }
            k += 1;
        }
    }
    for (role, ask, kind) in NEEDS {
        if roles.len() >= n { break; }
        let f = crate::filter(&opts(Some(kind)), &cx, &ix).map_err(|e| Response::error(400, &e))?;
        // of the scene's own words where one has it (night ambience), else of none
        let mut hits: Vec<u32> = Vec::new();
        // music of no scene word is any music, and that is no answer (a graveyard's music is not a happy bounce)
        let alone = (role != "music").then(|| ask.to_string());
        for q in words.iter().map(|w| format!("{w} {ask}")).chain(alone) {
            let mut ans = ix.find(&q, &f, 20);
            crate::once(&ix, &mut ans, 20);
            // a sting is no music; a map of how a surface bends is no ground
            let flat = |n: u32| crate::util::words(&ix.name_of(n)).iter().any(|w| matches!(w.as_str(), "normal" | "normals" | "nrm" | "mask" | "roughness" | "height" | "ao"));
            for h in ans.hits.iter().filter(|h| h.lacks.is_empty() && h.near.is_empty() && h.part.is_empty() && h.sting == 0 && !flat(h.rec) && !no_role(&ix.name_of(h.rec)) && !(role == "music" && crate::util::words(&ix.name_of(h.rec)).iter().any(|w| w == "box"))) { if !hits.contains(&h.rec) { hits.push(h.rec); } }
            if hits.len() >= 4 { break; }
        }
        roles.push((role.to_string(), take(&hits, &mut used), "no good match"));
    }
    let rs: Vec<String> = roles.iter().map(|(role, v, say)| {
        let t = |x: &u32| thing(&notes, &ix.rec(*x));
        match v.split_first() {
            Some((a, rest)) => format!("{{\"role\":{},\"thing\":{},\"other\":[{}]}}", json_str(role), t(a), rest.iter().map(t).collect::<Vec<_>>().join(",")),
            None => format!("{{\"role\":{},\"thing\":null,\"other\":[],\"say\":{}}}", json_str(role), json_str(say)),
        }
    }).collect();
    let ps: Vec<String> = cover.iter().map(|(p, w)| format!("{{\"pack\":{},\"words\":[{}]}}", json_str(p), list(w))).collect();
    let al: Vec<String> = also.iter().map(|x| format!("{{\"kind\":{},\"count\":{},\"words\":[{}]}}", json_str(x.kind), x.count, list(&x.words))).collect();
    Ok(ok(format!("{{\"scene\":{},\"packs\":[{}],\"missing\":[{}],\"roles\":[{}],\"also\":[{}]}}", json_str(&q), ps.join(","), list(&missing), rs.join(","), al.join(","))))
}
/// `PUT /sets/NAME` with `{"roles": [{"role", "id" | "none", "note"}]}`: the whole set at once, replacing what it held.
fn put_set(sv: &Server, r: &Request, who: &Who, name: &str) -> Result<Response, Response> {
    if !notes::set_ok(name) { return Err(Response::error(400, "a set's name is letters, digits, - and _, at most 60")); }
    let j = body(r)?;
    let ix = sv.index().map_err(|e| Response::error(503, &e))?;
    let given = j.get("roles").map(|v| v.arr()).ok_or_else(|| Response::error(400, "body {\"roles\": [{\"role\": ..., \"id\": ...}]}"))?;
    if given.len() > 100 { return Err(Response::error(400, "at most 100 roles")); }
    let mut roles: Vec<notes::Role> = Vec::new();
    for g in given {
        let role = g.get("role").and_then(|x| x.str()).and_then(notes::role_ok).ok_or_else(|| Response::error(400, &format!("a role is 1 to {} letters, without / or =", notes::ROLE_LEN)))?;
        if roles.iter().any(|x| x.role == role) { return Err(Response::error(400, &format!("{role}: a role once"))); }
        let id = match g.get("id") { None | Some(Json::Null) => None, Some(x) => { let id = x.str().ok_or_else(|| Response::error(400, "id: 8 hex digits"))?; row(&ix, id)?; Some(id.to_string()) } };
        let none = g.get("none").and_then(|x| x.bool()).unwrap_or(false);
        if none && id.is_some() { return Err(Response::error(400, "a role holds a thing or none, not both")); }
        let note = match g.get("note").and_then(|x| x.str()) { Some(t) if !t.trim().is_empty() => notes::said(t, notes::NOTE_LEN).ok_or_else(|| Response::error(400, &format!("a note is at most {} letters", notes::NOTE_LEN)))?, _ => String::new() };
        roles.push(notes::Role { role, id, none, by: who.name.clone(), when: keys::now(), note });
    }
    let _g = sv.lock();
    let s = notes::put_set(&sv.home, name, roles).map_err(|e| Response::error(500, &e))?;
    Ok(ok(set_json(sv, &ix, &s)))
}
fn about(p: &[String; 4]) -> String { p[3].split("; ").find_map(|l| l.strip_prefix("about: ")).unwrap_or("").to_string() }
fn packs(r: &Request) -> Result<Response, Response> {
    let words: Vec<String> = r.q("q").unwrap_or("").split_whitespace().map(String::from).collect();
    let m = if words.is_empty() { crate::pack_table() } else { crate::matching(&words) };
    let v: Vec<String> = m.iter().map(|p| format!("{{\"pack\":{},\"count\":{},\"labels\":{},\"about\":{}}}", json_str(&p[0]), counts(&p[1]), json_str(&p[2]), json_str(&about(p)))).collect();
    Ok(ok(format!("{{\"packs\":[{}]}}", v.join(","))))
}
fn pack(sv: &Server, r: &Request, name: &str) -> Result<Response, Response> {
    let t = crate::pack_table();
    let p = t.iter().find(|p| p[0] == name).ok_or_else(|| Response::error(404, &format!("no pack {name}")))?;
    let from = num(r, "from", 0, 0, usize::MAX)?;
    let n = num(r, "n", 200, 1, 500)?;
    let ix = sv.index().map_err(|e| Response::error(503, &e))?;
    let mut rows = ix.rows_of(name);
    rows.sort();
    let mut seen = std::collections::HashSet::new();
    let mut recs: Vec<Rec> = rows.into_iter().filter(|x| seen.insert(ix.row(*x).design)).map(|x| ix.rec(x)).filter(|x| x.pack == name).collect();
    recs.sort_by(|a, b| a.paths.first().cmp(&b.paths.first()));
    let total = recs.len();
    let notes = Notes::read(&sv.home);
    let mut folders: Vec<(String, Vec<String>)> = Vec::new();
    for rec in recs.into_iter().skip(from).take(n) {
        let f = rec.folders().join("/");
        let j = thing(&notes, &rec);
        match folders.last_mut() { Some((k, v)) if *k == f => v.push(j), _ => folders.push((f, vec![j])) }
    }
    let goes = crate::style::Styles::open().map(|s| s.near(name, 8, &[])).unwrap_or_default();
    let fs: Vec<String> = folders.iter().map(|(k, v)| format!("{{\"folder\":{},\"things\":[{}]}}", json_str(k), v.join(","))).collect();
    Ok(ok(format!("{{\"pack\":{},\"count\":{},\"goes_with\":[{}],\"things\":{total},\"folders\":[{}]}}", json_str(name), counts(&p[1]), list(&goes), fs.join(","))))
}

fn sets_list(sv: &Server) -> Response {
    let v: Vec<String> = notes::sets(&sv.home).iter().map(|s| format!("{{\"name\":{},\"roles\":{},\"filled\":{},\"changed\":{},\"by\":{}}}", json_str(&s.name), s.roles.len(), s.roles.iter().filter(|r| r.id.is_some()).count(), s.changed(), json_str(&s.by()))).collect();
    ok(format!("{{\"sets\":[{}]}}", v.join(",")))
}
/// A set as the doc says it: each role's thing, or `gone` for one that left the library, and what pick says of it.
pub fn set_json(sv: &Server, ix: &Index, s: &notes::Set) -> String {
    let notes = Notes::read(&sv.home);
    let mut picked = Vec::new();
    let roles: Vec<String> = s.roles.iter().map(|r| {
        let t = match &r.id {
            None => "null".to_string(),
            Some(id) => match ix.by_id(id).first() {
                Some(n) => { let rec = ix.rec(*n); let j = thing(&notes, &rec); picked.push((r.role.clone(), rec)); j }
                None => format!("{{\"id\":\"{id}\",\"gone\":true}}"),
            },
        };
        format!("{{\"role\":{},\"thing\":{t},\"none\":{},\"by\":{},\"when\":{},\"note\":{}}}", json_str(&r.role), r.none, json_str(&r.by), r.when, json_str(&r.note))
    }).collect();
    let nones: Vec<String> = s.roles.iter().filter(|r| r.none).map(|r| r.role.clone()).collect();
    let odd: Vec<String> = crate::odd_ones(ix, &picked).into_iter().map(|l| {
        let role = l.strip_prefix("odd one out: ").and_then(|x| x.split_once(" is from ")).map(|x| x.0.to_string()).unwrap_or_default();
        format!("{{\"role\":{},\"say\":{}}}", json_str(&role), json_str(&l))
    }).collect();
    let mut lacking: Vec<String> = s.roles.iter().filter(|r| r.id.is_none() && !r.none).map(|r| r.role.clone()).collect();
    if let Some(l) = crate::lacking(ix, &picked, &nones) {
        if let Some(x) = l.strip_prefix("nothing picked for: ").and_then(|x| x.split(" (add them").next()) { lacking.extend(x.split(", ").map(|w| w.split(" (").next().unwrap_or(w).to_string())); }
    }
    format!("{{\"name\":{},\"changed\":{},\"by\":{},\"roles\":[{}],\"odd\":[{}],\"lacking\":[{}]}}", json_str(&s.name), s.changed(), json_str(&s.by()), roles.join(","), odd.join(","), list(&lacking))
}
fn set_said(sv: &Server, name: &str) -> Result<Response, Response> {
    if !notes::set_ok(name) { return Err(Response::error(400, "a set's name is letters, digits, - and _, at most 60")); }
    let s = notes::set(&sv.home, name).ok_or_else(|| Response::error(404, &format!("no set {name}")))?;
    let ix = sv.index().map_err(|e| Response::error(503, &e))?;
    Ok(ok(set_json(sv, &ix, &s)))
}
fn put_role(sv: &Server, r: &Request, who: &Who, name: &str, role: &str) -> Result<Response, Response> {
    if !notes::set_ok(name) { return Err(Response::error(400, "a set's name is letters, digits, - and _, at most 60")); }
    let role = notes::role_ok(role).ok_or_else(|| Response::error(400, &format!("a role is 1 to {} letters, without / or =", notes::ROLE_LEN)))?;
    let j = body(r)?;
    let ix = sv.index().map_err(|e| Response::error(503, &e))?;
    let id = match j.get("id") { None | Some(Json::Null) => None, Some(x) => { let id = x.str().ok_or_else(|| Response::error(400, "id: 8 hex digits"))?; row(&ix, id)?; Some(id.to_string()) } };
    let none = j.get("none").and_then(|x| x.bool()).unwrap_or(false);
    if none && id.is_some() { return Err(Response::error(400, "a role holds a thing or none, not both")); }
    let note = match j.get("note").and_then(|x| x.str()) { None => String::new(), Some(t) if t.trim().is_empty() => String::new(), Some(t) => notes::said(t, notes::NOTE_LEN).ok_or_else(|| Response::error(400, &format!("a note is at most {} letters", notes::NOTE_LEN)))? };
    let _g = sv.lock();
    let s = notes::put_role(&sv.home, name, notes::Role { role, id, none, by: who.name.clone(), when: keys::now(), note }).map_err(|e| Response::error(400, &e))?;
    Ok(ok(set_json(sv, &ix, &s)))
}
fn set_sheet(sv: &Server, r: &Request, who: &Who, name: &str) -> Result<Response, Response> {
    if !notes::set_ok(name) { return Err(Response::error(400, "a set's name")); }
    let s = notes::set(&sv.home, name).ok_or_else(|| Response::error(404, &format!("no set {name}")))?;
    let ids: Vec<String> = s.roles.iter().filter_map(|r| r.id.clone()).take(36).collect();
    if ids.is_empty() { return Err(Response::error(404, "nothing in the set to draw")); }
    let on = r.q("on").unwrap_or("auto");
    if !matches!(on, "auto" | "dark" | "mid" | "light" | "check") { return Err(Response::error(400, "on: dark, light or check")); }
    let a = args(ids, &[("on", Some(on)), ("to-scale", yes(r, "to_scale").then_some("")), ("brief", Some(""))]);
    drawn(sv, who, "sheet", &a)
}

/// The files of these things, as `afk get` writes them, in a tar.
fn get(sv: &Server, r: &Request, who: &Who) -> Result<Response, Response> {
    let j = body(r)?;
    let ix = sv.index().map_err(|e| Response::error(503, &e))?;
    let ids: Vec<String> = match (j.get("ids"), j.get("set").and_then(|s| s.str())) {
        (Some(v), None) => v.arr().iter().map(|x| x.str().map(String::from)).collect::<Option<Vec<_>>>().ok_or_else(|| Response::error(400, "ids: a list of ids"))?,
        (None, Some(s)) => { if !notes::set_ok(s) { return Err(Response::error(400, "a set's name")); } notes::set(&sv.home, s).ok_or_else(|| Response::error(404, &format!("no set {s}")))?.roles.into_iter().filter_map(|r| r.id).collect() }
        _ => return Err(Response::error(400, "body {\"ids\": [...]} or {\"set\": NAME}, and \"for\"")),
    };
    if ids.is_empty() || ids.len() > 200 { return Err(Response::error(400, "1 to 200 ids")); }
    for i in &ids { row(&ix, i)?; }
    let to = j.get("for").and_then(|x| x.str());
    if to.is_some_and(|t| !matches!(t, "godot" | "unity" | "gltf")) { return Err(Response::error(400, "for: godot, unity or gltf, or left out")); }
    let given: Vec<String> = match j.get("options") {
        None => vec![],
        Some(v) => v.arr().iter().map(|x| x.str().map(String::from)).collect::<Option<Vec<_>>>().filter(|v| v.len() <= 40 && v.iter().all(|o| o.len() <= 100)).ok_or_else(|| Response::error(400, "options: at most 40 words, as the command line has them"))?,
    };
    let given = Args::parse(given).map_err(|e| Response::error(400, &e))?;
    if let Some(w) = given.words.first() { return Err(Response::error(400, &format!("options: {w} is no option"))); }
    if let Some(k) = given.opts.keys().find(|k| !GET_OPTS.contains(&k.as_str())) { return Err(Response::error(400, &format!("--{k} does not go with get here; these do: --{}", GET_OPTS.join(", --")))); }
    // where the caller's DEST sits in its engine's project, so the paths written from the project's root are the caller's
    let project = j.get("project").and_then(|x| x.str());
    if project.is_some_and(|p| !matches!(p, "godot" | "unity")) { return Err(Response::error(400, "project: godot or unity, or left out")); }
    let at = j.get("at").and_then(|x| x.str()).unwrap_or("");
    if project.is_none() && !at.is_empty() { return Err(Response::error(400, "at goes with project")); }
    if at.len() > 1024 || (!at.is_empty() && at.split('/').any(|c| c.is_empty() || c == "." || c == ".." || c.len() > 255 || c.chars().any(|x| x.is_control() || matches!(x, '\\' | ':')))) || at.split('/').count() > 32 {
        return Err(Response::error(400, "at: DEST's folders from its project's root, split by /"));
    }
    let slot = super::Slot::take(&sv.gets, super::MOST_GETS).ok_or_else(|| Response::error(429, &format!("too many gets at once (at most {}); try again", super::MOST_GETS)))?;
    let base = sv.dir.join("get").join(crate::util::random_hex(16).map_err(|e| Response::error(500, &e))?);
    struct Gone(PathBuf);
    impl Drop for Gone { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
    let gone = Gone(base.clone());
    let dest = if at.is_empty() { base.join("dest") } else { base.join("dest").join(at) };
    std::fs::create_dir_all(&dest).map_err(|e| Response::error(500, &e.to_string()))?;
    let made = match project {
        Some("godot") => std::fs::write(base.join("dest/project.godot"), b""),
        Some(_) => std::fs::create_dir_all(base.join("dest/Assets")).and_then(|_| std::fs::create_dir_all(base.join("dest/ProjectSettings"))),
        None => Ok(()),
    };
    made.map_err(|e| Response::error(500, &e.to_string()))?;
    stage(&j, &dest)?;
    let mut words = ids;
    words.push(dest.display().to_string());
    // what is there is kept unless the caller says --force, as here
    let force = j.get("force").and_then(|f| f.bool()) == Some(true);
    let mut a = args(words, &[("for", to), (IN_DEST, Some("")), ("force", force.then_some(""))]);
    a.opts.extend(given.opts);
    let cx = ctx(sv, who, ix, vec![]);
    let mut out = String::new();
    let here = dest.display().to_string();
    let mut sent = Vec::new();
    let ran = crate::get_files(&a, &cx, &mut out, &mut sent);
    // what the get wrote, and nothing the server put there to stand for the caller's project
    sent.extend([dest.join("CREDITS.md"), dest.join(crate::manifest::FILE)]);
    let mut files = Vec::new();
    let mut total = 0u64;
    packed(&dest, &sent, &mut files, &mut total).map_err(|e| Response::error(413, &e))?;
    // a get that failed part way sends what it wrote, and says what failed
    let failed = match ran { Ok(_) => None, Err(e) if files.is_empty() => return Err(Response::error(400, &unsaid(&cx, &e.replace(&here, "DEST")))), Err(e) => Some(unsaid(&cx, &e.replace(&here, "DEST"))) };
    if let Some(e) = failed { files.push((FAILED.to_string(), Part::Bytes(e.into_bytes()))); }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    // what it said, but for what the caller says itself: the files it unpacks and where the credits and the manifest went
    let said: String = unsaid(&cx, &out.replace(&here, "DEST")).lines()
        .filter(|l| !["copied ", "wrote ", "credit ", "manifest "].iter().any(|p| l.starts_with(p)))
        .map(|l| format!("{l}\n")).collect();
    if !said.is_empty() { files.insert(0, (REPORT.to_string(), Part::Bytes(said.into_bytes()))); }
    // the tar is written as it is sent, each file read from the staged folder, which is removed and the place among the
    // gets given back once it has gone out (or the caller has)
    let len = crate::tar::length(&files).map_err(|e| Response::error(500, &e))?;
    Ok(Response::streamed("application/x-tar", len, Box::new(move |w| { let (_gone, _slot) = (gone, slot); crate::tar::send(&files, w) })))
}
/// What the caller's DEST holds, put in this DEST as stand-ins: an empty file for each path in `have`, a note with
/// its guid for each of `guids`, and the bytes of each of `texts`. A get here is then shaped by them as one there
/// is; none of them is sent back unless the get wrote it.
fn stage(j: &Json, dest: &Path) -> Result<(), Response> {
    let bad = |m: &str| Response::error(400, m);
    let plain = |p: &str| p.len() <= 4096 && p.split('/').count() <= 64 && p.split('/').all(|c| !c.is_empty() && !c.starts_with('.') && c.len() <= 255 && !c.chars().any(|x| x.is_control() || matches!(x, '\\' | ':')));
    let mut put: BTreeMap<String, String> = BTreeMap::new();
    let have = j.list("have");
    if have.len() > 200_000 { return Err(bad("have: at most 200000 files")); }
    for h in have { put.insert(h.str().filter(|p| plain(p)).ok_or_else(|| bad("have: DEST's files, each its folders and name from DEST split by /"))?.into(), String::new()); }
    for (k, f) in [("guids", true), ("texts", false)] {
        let Some(v) = j.get(k) else { continue };
        let Json::Obj(v) = v else { return Err(bad(&format!("{k}: an object of paths"))) };
        for (p, x) in v {
            let x = x.str().ok_or_else(|| bad(&format!("{k}: text for each path")))?;
            if !plain(p) || (f && !(x.len() == 32 && x.bytes().all(|b| b.is_ascii_hexdigit()))) { return Err(bad(&format!("{k}: {p:?}"))); }
            put.insert(p.clone(), if f { format!("fileFormatVersion: 2\nguid: {x}\n") } else { x.to_string() });
        }
    }
    for (p, b) in &put {
        let at = dest.join(p);
        // the server's own stand-in for the caller's project file
        if at.is_file() { continue; }
        let made = at.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::OpenOptions::new().write(true).create_new(true).open(&at)).and_then(|mut f| std::io::Write::write_all(&mut f, b.as_bytes()));
        made.map_err(|_| bad(&format!("have: {p:?} cannot be a file there")))?;
    }
    Ok(())
}
/// The files of `wrote` under `base`, once each, from `base`, and how long each is: read when sent.
fn packed(base: &Path, wrote: &[PathBuf], out: &mut Vec<(String, Part)>, total: &mut u64) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for p in wrote {
        let Ok(rel) = p.strip_prefix(base) else { continue };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let m = match std::fs::symlink_metadata(p) { Ok(m) => m, Err(_) => continue };
        if !m.is_file() || !seen.insert(rel.clone()) { continue; }
        *total += m.len();
        if *total > MOST_TAR { return Err(format!("more than {} MB at once; get fewer", MOST_TAR >> 20)); }
        out.push((rel, Part::File(p.clone(), m.len())));
    }
    Ok(())
}

/// What the server says of `run`'s arguments before it runs them: a reading command, options that name no file.
pub fn runnable(argv: &[String]) -> Result<(String, Args), String> {
    let (cmd, rest) = argv.split_first().ok_or("argv: the command and its words")?;
    if !RUNS.contains(&cmd.as_str()) { return Err(format!("{cmd} does not run here; these do: {}", RUNS.join(", "))); }
    let a = Args::parse(rest.to_vec())?;
    // describe runs only what reads: its words come by POST /words/NAME
    if cmd == "describe" {
        match a.words.first().map(|s| s.as_str()) {
            None | Some("todo" | "help") => {}
            Some("add") => return Err("describe add does not run here: words are sent with POST /api/v1/words/NAME (afk describe add does it)".into()),
            Some(o) => return Err(format!("no describe {o}: describe todo or help run here")),
        }
        if let Some(by) = a.get("by") { crate::describe::check(by)?; }
    }
    if let Some(k) = a.opts.keys().find(|k| !RUN_OPTS.contains(&k.as_str()) && !(cmd == "describe" && k.as_str() == "by")) { return Err(format!("--{k} does not run here: it names a file, or changes something")); }
    if let Some(on) = a.get("on") { if !matches!(on, "auto" | "dark" | "mid" | "light" | "check") { return Err("--on: auto, dark, mid, light or check".into()); } }
    if cmd == "collider" && !a.words.iter().all(|w| notes::id_ok(w)) { return Err("collider takes an id here".into()); }
    if a.words.iter().map(|w| w.len()).sum::<usize>() > 4000 || a.words.len() > 100 { return Err("too many words".into()); }
    if a.get("n").is_some_and(|n| n.parse::<usize>().map_or(true, |n| n > 200)) { return Err("-n: at most 200 here".into()); }
    Ok((cmd.clone(), a))
}
/// What a command said, with the library's top folder and afk's home taken out of it: no caller learns where
/// they are on the server's disk.
fn unsaid(cx: &Ctx, s: &str) -> String {
    let mut s = s.to_string();
    for (p, say) in [(cx.top.as_ref(), ""), (Some(&cx.home), "AFK_HOME/")] {
        let Some(p) = p else { continue };
        let p = p.display().to_string().trim_end_matches('/').to_string();
        if p.len() > 1 { s = s.replace(&format!("{p}/"), say).replace(&p, say.trim_end_matches('/')); }
    }
    s
}
/// Runs a command for a caller: what it printed, and the sheets it drew by address.
pub fn run_for(sv: &Server, who: &Who, argv: &[String], rejected: Vec<String>) -> Result<(i32, String, String, Vec<String>), Response> {
    let (cmd, a) = runnable(argv).map_err(|e| Response::error(400, &e))?;
    if a.on("save") && !who.may("note") { return Err(Response::json(403, format!("{{\"error\":\"pick --save changes a set; this key needs note\",\"needs\":\"note\"}}\n"))); }
    let ix = sv.index().map_err(|e| Response::error(503, &e))?;
    let cx = ctx(sv, who, ix, rejected);
    let mut out = String::new();
    let code = if a.on("help") { out.push_str(crate::HELP); 0 } else {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::run(&cmd, &a, &cx, &mut out))) {
            Ok(Ok(c)) => c,
            Ok(Err(e)) => { cx.say(&format!("afk: {e}\n")); 2 }
            Err(_) => { cx.say("afk: the command failed\n"); 2 }
        }
    };
    let sheets = cx.drew.take().iter().map(|f| cx.sheet_said(f)).collect();
    Ok((code, unsaid(&cx, &out), unsaid(&cx, &cx.err.take()), sheets))
}
fn run(sv: &Server, r: &Request, who: &Who) -> Result<Response, Response> {
    let j = body(r)?;
    let argv: Vec<String> = j.list("argv").iter().map(|x| x.str().map(String::from)).collect::<Option<_>>().ok_or_else(|| Response::error(400, "argv: a list of words"))?;
    let rejected: Vec<String> = j.list("rejected").iter().filter_map(|x| x.str().map(String::from)).take(100_000).collect();
    let (code, out, err, sheets) = run_for(sv, who, &argv, rejected)?;
    Ok(ok(format!("{{\"code\":{code},\"out\":{},\"err\":{},\"sheets\":[{}]}}", json_str(&out), json_str(&err), list(&sheets))))
}

/// `POST /words/NAME`: a describer's words kept as `afk describe add` keeps them, and searched from the next request.
fn words(sv: &Server, r: &Request, who: &Who, name: &str) -> Result<Response, Response> {
    crate::describe::check(name).map_err(|e| Response::error(400, &e))?;
    let j = body(r)?;
    let t = j.get("words").and_then(|w| w.str()).ok_or_else(|| Response::error(400, "body {\"words\": \"ID\\tWORDS\\n...\"}"))?.to_string();
    let ix = sv.index().map_err(|e| Response::error(503, &e))?;
    let cx = ctx(sv, who, ix.clone(), vec![]);
    let mut out = String::new();
    let code = crate::describe_add(&ix, name, &t, &mut out).map_err(|e| Response::error(500, &unsaid(&cx, &e)))?;
    Ok(ok(format!("{{\"code\":{code},\"out\":{}}}", json_str(&unsaid(&cx, &out)))))
}

fn status(sv: &Server) -> Result<Response, Response> {
    let ix = sv.index().map_err(|e| Response::error(503, &e))?;
    let mut by: HashMap<String, usize> = HashMap::new();
    for n in 0..ix.n as u32 {
        let src = ix.raw(n).split(|b| *b == b'\t').nth(17).unwrap_or(&[]);
        *by.entry(String::from_utf8_lossy(src).into_owned()).or_default() += 1;
    }
    let src: Vec<String> = crate::index::sources().iter().map(|s| format!("{{\"name\":{},\"things\":{}}}", json_str(&s.name), by.get(&s.name).copied().unwrap_or(0))).collect();
    let log = std::fs::read_to_string(sv.home.join("import.log")).unwrap_or_default();
    let tail: Vec<&str> = log.lines().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect();
    Ok(ok(format!("{{\"things\":{},\"indexed\":{},\"sources\":[{}],\"import\":[{}]}}", ix.n, sv.indexed(), src.join(","), list(&tail))))
}

/// `POST /mcp`: the Model Context Protocol, answered in mcp.rs once it is there.
/// `POST /mcp`: the tools over this server, for an agent with a bearer token (docs/API.md).
pub fn mcp(sv: &Server, r: &Request) -> Response {
    if r.method != "POST" { return Response::error(405, "POST one JSON-RPC message; no stream is offered").with("Allow", "POST"); }
    // a page of another site may not speak to it through the browser of someone on the home network
    if !super::same_origin(r) { return Response::error(403, "an Origin of another address"); }
    if r.header("authorization").is_none() { return Response::error(401, "Authorization: Bearer afk_...").with("WWW-Authenticate", "Bearer"); }
    let who = match sv.who(r) { Ok(w) => w, Err(e) => return e };
    if let Some(e) = needs(&who, "look") { return e; }
    if !r.header("content-type").is_some_and(|c| c.split(';').next().is_some_and(|c| c.trim().eq_ignore_ascii_case("application/json"))) { return Response::error(415, "Content-Type: application/json"); }
    struct Here<'a> { sv: &'a Server, who: &'a Who }
    impl super::mcp::Runner for Here<'_> {
        fn run(&self, argv: Vec<String>, rejected: Vec<String>) -> Result<(i32, String, String, Vec<Vec<u8>>), String> {
            let (code, out, err, sheets) = run_for(self.sv, self.who, &argv, rejected).map_err(|e| Json::whole(&e.body).and_then(|j| j.get("error").and_then(|x| x.str()).map(String::from)).unwrap_or_else(|| "refused".into()))?;
            let pics = sheets.iter().filter_map(|s| s.strip_prefix("/api/v1/sheets/")).filter(|n| n.starts_with("afk-sheet-") && !n.contains(['/', '\\'])).take(20)
                .filter_map(|n| std::fs::read(self.sv.dir.join("sheets").join(n)).ok()).collect();
            Ok((code, out, err, pics))
        }
    }
    let sets = |name: Option<&str>| -> Result<String, String> {
        let ix = sv.index()?;
        let cx = ctx(sv, &who, ix, vec![]);
        let mut out = String::new();
        crate::set_cmd(&Args { words: name.map(|n| vec![n.to_string()]).unwrap_or_default(), opts: Default::default() }, &cx, &mut out)?;
        Ok(format!("{out}{}", cx.err.take()))
    };
    let header = |k: &str| r.header(k).map(String::from);
    match super::mcp::handle(&r.body, Some(&super::mcp::Came { header: &header }), &Here { sv, who: &who }, &sets) {
        None => Response::empty(202),
        Some((status, body)) => { let mut a = Response::json(status, body); a.status = status; a }
    }
}
