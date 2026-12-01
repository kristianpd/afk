//! afk, the asset fitting kit: the game assets you own, seen, fitted and handed out to the engine a game is built in.
mod art;
mod collider;
mod convert;
mod ctx;
mod describe;
mod migrate;
mod photo;
mod dir;
mod exts;
#[cfg(test)]
#[path = "../tests/fixture/mod.rs"]
mod fixture;
mod facts;
mod fit;
mod dest;
mod get;
mod manifest;
mod index;
mod kin;
mod project;
mod real;
mod same;
mod style;
mod theme;
mod search;
mod serve;
mod notes;
mod remote;
mod tar;
mod util;
mod words;
use index::{Rec, Source, KINDS};
use facts::godot::Cache;
use search::{Filter, Index};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use util::{home, json_str, singular};
use ctx::Ctx;

const HELP: &str = "afk, the asset fitting kit: the assets you own, seen and handed out as files your engine loads

  afk theme \"pirate tavern\"  start here: which packs hold a theme, what each holds, their look, what goes with them
  afk packs [WORDS]        the packs: what they are about, what is in them; one named in full: what it holds
  afk find \"guard tower, sandbag wall\"    each part between commas (or quotes) is its own question; two or three words do best
      -k KIND  model anim sound ui texture material font scene vfx      -p PACK  one pack by its full name, or all with these words
      -s 8..14  longest side in metres     -t 5000  at most that many triangles     -n 10  results per question
      --near PACK  its own first (or its own of that sort: characters for a cowboy), then packs that go with it
      \"N match\": they have every word. After \"-- these do not\", brackets say what is missing: (no skull), (cave for dungeon)
      --sheet (-S)  and a sheet of the results; sheet: PATH is the first line
      \"is:\" lines: what a describer wrote it is (searched too)
  afk sheet ID|\"QUESTION\"...   numbered pictures with name and size, a question to a row: look before you choose
  afk show ID...           everything known, with full paths
  afk like ID              what looks, sounds or is shaped most like it
  afk pick ROLE=ID...      the answer: real paths, and what no sheet showed you
  afk get ID... DEST --for godot   files it loads, noted in .afk/assets.tsv

afk help all: the rest
";
const REST: &str = "  afk find \"guard tower, sandbag wall\"   search; each part between commas (or each quoted part) is its own question
      -k KIND      model anim sound ui texture material font scene vfx (with no words: what there is of it)
      -s 8..14     longest side in metres (8.. and ..14 work too)
      -t 5000      at most this many triangles
      -p WORDS     one pack by its full name, or every pack whose name or label has these words
      --near PACK  (full names, several between commas) only orders: within what has every word, what is near, what lacks
                   one, first those packs, then the 8 that go with each, then the packs of the same style (near in flat
                   colour, detail, triangles and triangles a metre: under 0.5 apart), then the rest, which end (other style).
                   Only what has the thing asked for in its own name or described words moves up; what matched loosely keeps
                   its place below. Sounds and animations have no style and keep their places; the head line says how many
                   are in each. Also on sheet and like
      -c  has a collider    -g  already in a game
      --with W     only what also comes burnt, destroyed, open, pressed, looped...: one state, broken (any of them), states (any at all) or parts
      -n 5         results per question     --all  also show what this game rejected
      --plain      no synonyms              --json  everything known, all of what lines leave out
      a line says what choosing needs: id, name, pack, width x height x depth, its state, variants, describer words;
      -t, -c and --with add the triangles, colliders or has: they filter by; afk show adds those, file formats and related
      a word that names a sort (veh, chr, bld, env, prop, fx... or vehicle, character) at the front of a name counts a little;
      car finds the sedans, pickups and convertibles among vehicles, person the men, women and kids among characters
      (synonyms.txt: SORT: WORDS / KINDS adds more); not shown: what another kind has, unless what was asked is found
      every command that draws a sheet says sheet: PATH on its first line (pick: on stderr, after what it warns)
      folder, material and picture names and pack labels are searched too, below names: (folder: kitchen),
      (material: rust), (pack: pirate) say a word was only there; models' style tags: flat-coloured detailed vivid muted dark light
      --sheet, -S  also draw the results, numbered, a question to a row (-o FILE.png, else a new file in afk-sheets in the temp folder,
                   deleted a day later); the list under the results says which number is which id
      is: lines    what describers wrote it is, every describer's together (afk show says all of it); \"is (like NAME):\"
                   words lent by a described family member or look-alike in its pack, weaker than its own: check the sheet
      --no-words   search without what describers wrote, to compare (also on score)
      --to-scale   with --sheet: models at one size of metre on one ground line, a 1.8 m person in the first
  afk theme \"pirate tavern, damp cellar\"   the packs that hold a theme, best first: each word a pack answers counts, fully
                          when its name or labels have it, less by its things (more of them, and more of the pack, count more),
                          and a word few packs answer more than one many do (sci-fi is one word, also scifi)
      a line a pack: rank, name, [labels], how many models, scenes, effects, sounds, UI and animations; has: each word, how
      many designs have it, two names, (label) for a word of its name or labels; no: words it lacks; holds: its biggest
      folders (or what its names start with) and how many designs; goes with: the 4 nearest packs in look not shown above
      also: sounds, UI and animations outside these packs with the words, and the find that lists them
      one sheet, a row a pack: four things with the theme's words, then its look, biggest first across its folders;
      a pack with under 3 things to draw says (nothing to draw)
      a theme that names a kind is of that kind, said in its first line: \"rock music\" and \"space sfx\" sounds, \"stone
      texture\" textures, \"fantasy icons\" UI (animation is not: its clips are mostly in models)
      -n 5  packs a theme     -k KIND  count only that kind     --no-sheet  text only     -o FILE.png  --cell
      then: find the things the scene needs inside a look: afk find \"...\" --near PACK --sheet (-p PACK only to stay in it)
  afk like ID|NAME        what looks, sounds or is shaped most like it   (-n, -p and the rest work here)
  afk show ID|NAME...     everything known about an asset, with full paths   (--paths: number TAB id TAB the main file; -p PACK: that pack's copy of a file in several)
      --for ENGINE   and the file that engine reads as it is (with --paths: instead of the main file)
  afk packs [WORDS]       the packs, what is in them, their labels
  afk packs PACK [WORDS]  one pack named in full: what it holds, one line a folder, variants together (-k works here; a long one ends with the --from that goes on);
                          goes with: the 8 packs nearest its look (measured at index time: the share of its models with each style tag,
                          their median triangles and triangles a metre; nearer for label words of one world and for files shared;
                          a pack with under 12 of its own style leans more on its label words)
  afk score GOLD.tsv      a search benchmark: lines QUERY TAB FLAGS TAB ID ID... (the right answers); prints hit@5, recall@10 and MRR a query and in all,
                          and against GOLD.base.tsv what got better or worse (exit 1 if it fell); --accept keeps this run as the base; -n 20 depth; --no-words
  afk sheet ID|\"QUESTION\"...   numbered pictures of sprites, textures, materials, models and sounds, and what each is like
      -o FILE.png  where (else new files in afk-sheets in the temp folder, deleted a day later); too many to see at once go on more sheets, each saying its numbers
      -p PACK     everything in a pack (--from N, as its last line says, for the next page)     --variants  every variant of what is found
      --on auto|dark|mid|light|check|FILE.png   what to draw them over     --cell 160     --brief
      -n 12       pictures per question     --to-scale  models at one size of metre, a 1.8 m person beside the first
  afk get ID... DEST      copy it and what it needs   (--as fbx, --force to overwrite, --credits FILE)
      --for godot --real-size: a model several times off its real size (its name's thing, or x100? and x0.01?) is scaled to it,
                  in its import settings, or on its scene's root for a prefab; one nothing says is off is said to be left out
      --mono --rate 22050 --trim --level -18   a WAV made so: one channel, at that rate, silence cut off, at that loudness (LUFS)
      --as png    a TGA as a PNG     --side 1024  a texture no larger than that     --flip-green  a normal map for the other handedness
      --for godot   made ready for it: its own files as they are, else converted, and what was lost said; Godot has
          loaded every scene a package becomes (tools/rebuild), not yet what get writes
      --for godot --collider: a model with no collision shapes of its own gets NAME_body.tscn beside it, holding it and
          a still body of shapes fitted to it: place that one (--fit, --within, --max and --still as below)
      --side 128  sprites cut to what is drawn, at most this long, with sprites.json (borders, what to tint)
      these shape the files with --for too; one none of the assets can take is said to be left out, and the manifest
          notes on each line only what shaped it
      --related   with its other states and its parts (the wreck, the open lid, the wheels)
  afk collider ID|FILE    fit simple collision shapes to a model, in metres, y up
      --fit loose|normal|tight   how close: 8%, 4% or 2% of its longest side
      --within 0.1  or how close in metres
      --max 12    at most this many shapes     --limbs  one shape a bone
      --still     for what never moves: one shape if one is close, else its own triangles
      --json      or  --godot FILE.tscn  to write a Godot scene (--force to overwrite)
  afk reject ID --why R   hide it in this game: thing look size broken need   [--note TEXT]
  afk unreject ID         show it again
  afk pick ROLE=ID ROLE=NAME ...   the last step: a line each (role, id, kind, pack, file a game imports) and one sheet of the set on stderr;
      says which have a picture and were not on a sheet in the last 2 hours (AFK_SEEN_HOURS): look at them on the set's sheet;
      -p PACK that pack's copy   -o FILE.png   --json   AFK_SEEN=FILE where the seen log is (else seen.tsv in AFK_HOME)
      --for godot   the file that engine reads as it is, wherever the library keeps it: its own scene or prefab,
          else a model file it reads; when there is none, the best file and that afk get ID DEST --for ENGINE makes one
      --save NAME   keep the picks as a set: a role each, the same role again replaced
  afk set [NAME [ROLE=ID|ROLE=none|ROLE=...]]   the sets kept, one set role by role, or one changed (ROLE= takes it out)
  afk get --set NAME DEST   copy a set's things
      every get adds a line an asset, engine and folder to .afk/assets.tsv at the game's root (above DEST, the folder with
      project.godot or a Unity project, else one with a .afk, else the git root, else DEST; the game's log is kept
      there too): id, kind, name, pack, engine, DEST, the files, the options, the day. Lines it cannot read are kept
  afk get --again [DIR] --for ENGINE [--into DEST]   what that manifest holds, got again for another engine, each
      into the folder it went to (or that folder under DEST), with the options it was got with that the engine takes;
      a place outside the game or an id the library no longer has is said and passed over, and the rest are got
  afk want \"TEXT\"         note something no pack has
  afk log                 what this game rejected and wanted

  afk describe todo [-p PACK] [-k KIND] [-n 36] [--by NAME] [--from N]   a sheet of what has no words yet, one a design,
                          and a line each: number TAB id TAB name TAB kind TAB pack TAB what is measured; done when none is left
  afk describe add FILE.tsv|- [--by NAME]   keep a describer's words, a line an asset: id TAB words (the same id again: replaced)
  afk describe help       the format and the loop, to hand to the model that describes
      signed in to a server (afk login), todo and add work on the server's library: the sheets come here, and add reads
      its file here and needs a token that may note

  afk add FOLDER [--name N] [--game]   search this folder too (--game: a project that uses assets)
      a pack it holds that a folder added before holds too is one pack: its files are further builds of the things there
  afk add FILE.unitypackage...     unpack and search it: what it holds is shown as Unity would build it, and made another engine's
      when you get it   (--into DIR: where; its own folder otherwise  --force: again)
  afk remove NAME         stop searching a folder; its files are not touched
  afk sources             the folders
  afk index [--names]     read what changed (--names: skip measuring)
  afk label PACK WORDS    theme or style words for a pack, searched at once (below names and folders) and by -p
  afk where               the index file: one asset a line, tab separated, made for grep
  afk serve [--port 2350] [--bind 127.0.0.1] [--host NAMES] [--web DIR]   answer docs/API.md over HTTP for the command line, agents
      and pages on other machines; plain HTTP, so a wider network reaches it only through a proxy in front;
      --host: the names it is asked by besides addresses and localhost (nas.local,afk.example)
  afk token new NAME --can look,get,note,run | list | drop NAME   the server's keys, made on its machine: a token is said once
  afk mcp   the MCP tools over standard input and output, for an agent on this machine (this library, or the server it is signed in to)
  afk login http://HOST:2350   ask that server's library from here (the token on standard input); afk logout, afk where

experimental:
  afk get ID... DEST --for unity|gltf   made ready for that engine, converted where it must be; Unity has loaded a GLB model
      with its maps, a see-through material, a sprite with borders and a sound (tools/verify-unity-import), not yet FBX,
      skeletons or clips; glTF has not been opened in an engine. A Unity file as it is comes without its scripts, and a
      material whose shader the receiving project cannot draw (a Shader Graph on the built-in pipeline) as a Standard one
  afk pick|show ... --for unity   the file Unity reads as it is, as with godot
  afk migrate PROJECT|FILE.unitypackage DEST --to godot|unity|gltf   a whole project for another engine; Unity prefabs and scenes become Godot scenes
";

struct Args { words: Vec<String>, opts: HashMap<String, String> }
impl Args {
    fn parse(v: Vec<String>) -> Result<Args, String> {
        let long = |s: &str| match s { "k" => "kind", "s" => "size", "t" => "tris", "p" => "pack", "n" => "n", "o" => "out", "c" => "collider", "g" => "in-game", "h" => "help", "S" => "sheet", o => o }.to_string();
        let takes = ["kind", "size", "tris", "pack", "n", "as", "why", "note", "name", "fit", "max", "within", "godot", "out", "on", "cell", "from", "side", "credits", "rate", "level", "for", "to", "with", "into", "by", "near", "port", "bind", "web", "can", "save", "set", "host"];
        let flags = ["collider", "in-game", "all", "plain", "json", "force", "game", "names", "help", "limbs", "still", "variants", "brief", "mono", "trim", "flip-green", "related", "sheet", "paths", "to-scale", "accept", "no-sheet", "real-size", "again", "no-words"];
        let (mut words, mut opts, mut it, mut rest) = (Vec::new(), HashMap::new(), v.into_iter(), false);
        while let Some(a) = it.next() {
            if rest || !a.starts_with('-') || a == "-" { words.push(a); continue; }
            if a == "--" { rest = true; continue; }
            let t = a.trim_start_matches('-');
            let (k, inline) = match t.split_once('=') { Some((k, v)) => (long(k), Some(v.to_string())), None => (long(t), None) };
            if takes.contains(&k.as_str()) {
                let v = inline.or_else(|| it.next()).ok_or(format!("{a} needs a value"))?;
                opts.insert(k, v);
            } else if flags.contains(&k.as_str()) { opts.insert(k, String::new()); }
            else { return Err(format!("no option {a}; see afk help")); }
        }
        Ok(Args { words, opts })
    }
    fn on(&self, k: &str) -> bool { self.opts.contains_key(k) }
    fn get(&self, k: &str) -> Option<&str> { self.opts.get(k).map(|s| s.as_str()) }
}

/// What a panic says on standard error: where it happened, in one line; nothing for a reader that stopped early
/// (`afk ... | head` closes the pipe, and printing to it fails).
fn fault(msg: &str, at: Option<(&str, u32)>) -> Option<String> {
    if msg.contains("Broken pipe") || msg.starts_with("failed printing to std") { return None; }
    Some(match at { Some((f, l)) => format!("afk: a fault at {f}:{l}: {msg}\n"), None => format!("afk: a fault: {msg}\n") })
}

fn main() {
    std::panic::set_hook(Box::new(|p| {
        let msg = p.payload().downcast_ref::<&str>().copied().or_else(|| p.payload().downcast_ref::<String>().map(|s| s.as_str())).unwrap_or("");
        if let Some(t) = fault(msg, p.location().map(|l| (l.file(), l.line()))) { use std::io::Write; let _ = std::io::stderr().write_all(t.as_bytes()); }
    }));
    let mut v: Vec<String> = std::env::args().skip(1).collect();
    let cmd = if v.is_empty() { "help".into() } else { v.remove(0) };
    let mut out = String::new();
    let cx = Ctx::local();
    let far = remote::load(&cx.home);
    let r = Args::parse(v.clone()).and_then(|a| if a.on("help") { out.push_str(HELP); Ok(0) } else {
        match &far { Some(rm) if far_cmd(&cmd) => run_far(rm, &cmd, &v, &a, &cx, &mut out), _ => run(&cmd, &a, &cx, &mut out) }
    });
    use std::io::Write;
    // a closed pipe (afk ... | head) is not an error
    let _ = std::io::stderr().write_all(cx.err.take().as_bytes());
    let _ = std::io::stdout().write_all(out.as_bytes());
    match r {
        Ok(c) => std::process::exit(c),
        Err(e) => { let _ = std::io::stderr().write_all(format!("afk: {e}\n").as_bytes()); std::process::exit(2); }
    }
}

/// What a signed-in machine asks its server: the reading commands, get and the sets. The game's own notes
/// (reject, want, log) and everything that makes or looks after an index stay here.
fn far_cmd(cmd: &str) -> bool { matches!(cmd, "get" | "set" | "where" | "reject" | "unreject") || (serve::routes::RUNS.contains(&cmd) && !matches!(cmd, "help" | "version")) }
fn run_far(rm: &remote::Remote, cmd: &str, raw: &[String], a: &Args, cx: &Ctx, out: &mut String) -> Result<i32, String> {
    let away = |k: &str| format!("--{k}: not while signed in to {}; afk logout uses this machine's library", rm.url);
    match cmd {
        "get" if a.on("again") => again(a, out, &mut |g, o| run_far(rm, "get", &[], g, cx, o)),
        "get" => {
            // what shapes the files is the server's to do; where they go and their credits are this machine's
            if let Some(k) = a.opts.keys().find(|k| !matches!(k.as_str(), "for" | "set" | "force" | "credits") && !serve::routes::GET_OPTS.contains(&k.as_str())) { return Err(away(k)); }
            let (dest, ids) = a.words.split_last().ok_or("usage: afk get ID... DEST | afk get --set NAME DEST")?;
            if a.on("set") != ids.is_empty() { return Err("usage: afk get ID... DEST | afk get --set NAME DEST".into()); }
            if let Some(i) = ids.iter().find(|i| !notes::id_ok(i)) { return Err(format!("{i}: an id here; afk find gives them")); }
            let mut opts = Vec::new();
            for k in serve::routes::GET_OPTS { if let Some(v) = a.get(k) { opts.push(if v.is_empty() { format!("--{k}") } else { format!("--{k}={v}") }); } }
            let dest = Path::new(dest);
            dest::not_a_source(dest, &[])?;
            if let Some(c) = a.get("credits") { dest::not_a_source(Path::new(c), &[])?; }
            remote::get(rm, ids, a.get("set"), a.get("for"), &opts, dest, a.on("force"), (&credits(a, dest), a.get("credits").is_none()), out)
        }
        "set" => { if let Some(k) = a.opts.keys().next() { return Err(away(k)); } remote::set(rm, &a.words, out) }
        "where" => { remote::where_(&cx.home, out)?; Ok(0) }
        // the game's own note, of a thing the server names
        "reject" | "unreject" => {
            let id = a.words.first().filter(|w| notes::id_ok(w)).ok_or("usage: afk reject ID --why thing|look|size|broken|need [--note TEXT]; an id here")?;
            let why = a.get("why").unwrap_or("");
            if cmd == "reject" && !project::REASONS.contains(&why) { return Err(format!("say why: --why {}", project::REASONS.join("|"))); }
            let name = remote::name_of(rm, id)?;
            let p = project::note(cx, cmd, id, &name, why, a.get("note").unwrap_or(""), &[])?;
            let _ = writeln!(out, "{cmd}ed {name} in {}", p.display());
            Ok(0)
        }
        // words are read here and kept by the server; todo is a run like the others
        "describe" if a.words.first().is_some_and(|w| w == "add") => {
            if let Some(k) = a.opts.keys().find(|k| k.as_str() != "by") { return Err(away(k)); }
            let by = a.get("by").unwrap_or("default");
            describe::check(by)?;
            remote::words(rm, by, &add_text(a)?, out)
        }
        _ => {
            let mut argv = vec![cmd.to_string()];
            argv.extend_from_slice(raw);
            let rejected: Vec<String> = cx.rejected.iter().cloned().collect();
            let mut err = String::new();
            let r = remote::run(rm, &argv, &rejected, &cx.sheets, &mut err, out);
            cx.say(&err);
            r
        }
    }
}

/// `afk mcp`: the MCP tools over standard input and output, a message a line; this machine's library, or the
/// server it is signed in to. Nothing but answers goes to standard output.
fn mcp_stdio(cx: &Ctx) -> Result<(), String> {
    use std::io::{BufRead, Write};
    struct Here<'a> { cx: &'a Ctx, far: Option<remote::Remote> }
    impl serve::mcp::Runner for Here<'_> {
        fn run(&self, argv: Vec<String>, rejected: Vec<String>) -> Result<(i32, String, String, Vec<Vec<u8>>), String> {
            let (cmd, a) = serve::routes::runnable(&argv)?;
            let mut rej: Vec<String> = self.cx.rejected.iter().cloned().collect();
            rej.extend(rejected);
            let (code, out, err) = match &self.far {
                Some(rm) => { let (mut out, mut err) = (String::new(), String::new()); let c = remote::run(rm, &argv, &rej, &self.cx.sheets, &mut err, &mut out)?; (c, out, err) }
                None => {
                    let mut cx = Ctx::local();
                    cx.rejected.extend(rej);
                    let mut out = String::new();
                    let c = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&cmd, &a, &cx, &mut out))) { Ok(Ok(c)) => c, Ok(Err(e)) => { cx.say(&format!("afk: {e}\n")); 2 } Err(_) => { cx.say("afk: the command failed\n"); 2 } };
                    (c, out, cx.err.take())
                }
            };
            // only afk's own sheets, from its sheet folder
            let pics = serve::mcp::named_sheets(&format!("{out}\n{err}")).into_iter().map(PathBuf::from)
                .filter(|p| p.parent() == Some(self.cx.sheets.as_path()) && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("afk-sheet-")))
                .take(20).filter_map(|p| std::fs::read(p).ok()).collect();
            Ok((code, out, err, pics))
        }
    }
    let here = Here { cx, far: remote::load(&cx.home) };
    let sets = |name: Option<&str>| -> Result<String, String> {
        let mut out = String::new();
        let words: Vec<String> = name.map(|n| vec![n.to_string()]).unwrap_or_default();
        match &here.far { Some(rm) => { remote::set(rm, &words, &mut out)?; } None => { set_cmd(&Args { words, opts: HashMap::new() }, cx, &mut out)?; out.push_str(&cx.err.take()); } }
        Ok(out)
    };
    let mut o = std::io::stdout().lock();
    for line in std::io::BufReader::new(std::io::stdin().lock()).split(b'\n') {
        let line = line.map_err(|e| e.to_string())?;
        if line.iter().all(|b| b.is_ascii_whitespace()) { continue; }
        if line.len() > 4 << 20 { continue; }
        if let Some((_, a)) = serve::mcp::handle(&line, None, &here, &sets) {
            o.write_all(a.as_bytes()).and_then(|_| o.write_all(b"\n")).and_then(|_| o.flush()).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// `afk set`: the sets; `afk set NAME`: one, role by role; `afk set NAME ROLE=ID ROLE=none ROLE=`: changed.
fn set_cmd(a: &Args, cx: &Ctx, out: &mut String) -> Result<i32, String> {
    let Some(name) = a.words.first() else {
        let all = notes::sets(&cx.home);
        if all.is_empty() { out.push_str("no sets; afk pick ROLE=ID... --save NAME makes one\n"); }
        for s in all { let _ = writeln!(out, "{}\t{} roles, {} filled\tby {}", s.name, s.roles.len(), s.roles.iter().filter(|r| r.id.is_some()).count(), s.by()); }
        return Ok(0);
    };
    if !notes::set_ok(name) { return Err(format!("{name}: a set's name is letters, digits, - and _, at most 60")); }
    let ix = cx.index()?;
    let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    for w in &a.words[1..] {
        let (r, v) = w.split_once('=').ok_or(format!("{w}: ROLE=ID, ROLE=none, or ROLE= to take it out"))?;
        let role = notes::role_ok(r).ok_or(format!("{r}: not a role a set can hold"))?;
        if v.is_empty() { notes::drop_role(&cx.home, name, &role)?.ok_or(format!("no set {name}"))?; continue; }
        let (id, none) = if v.eq_ignore_ascii_case("none") { (None, true) } else { (Some(format!("{:08x}", ix.rec(named(a, &ix, v)?).id)), false) };
        notes::put_role(&cx.home, name, notes::Role { role, id, none, by: cx.by.clone(), when, note: String::new() })?;
    }
    let s = notes::set(&cx.home, name).ok_or(format!("no set {name}; afk set lists them"))?;
    let mut picked = Vec::new();
    for r in &s.roles {
        match &r.id {
            None => { let _ = writeln!(out, "{}\t{}", r.role, if r.none { "none" } else { "-" }); }
            Some(id) => match ix.by_id(id).first() {
                Some(n) => { let rec = ix.rec(*n); let _ = writeln!(out, "{}\t{id}\t{}\t{}\t{}", r.role, rec.kind, rec.pack, rec.name); picked.push((r.role.clone(), rec)); }
                None => { let _ = writeln!(out, "{}\t{id}\tgone from the library", r.role); }
            },
        }
    }
    let nones: Vec<String> = s.roles.iter().filter(|r| r.none).map(|r| r.role.clone()).collect();
    for l in odd_ones(&ix, &picked) { cx.say(&format!("{l}\n")); }
    if let Some(l) = lacking(&ix, &picked, &nones) { cx.say(&format!("{l}\n")); }
    Ok(0)
}

/// `afk token new NAME --can look,get`, `afk token list`, `afk token drop NAME`: keys for the server on this machine.
fn token(a: &Args, cx: &Ctx, out: &mut String) -> Result<(), String> {
    let dir = serve::keys::folder(&cx.home)?;
    let name = a.words.get(1).map(|s| s.as_str());
    match (a.words.first().map(|s| s.as_str()), name) {
        (Some("new"), Some(n)) => {
            let t = serve::keys::make(&dir, n, a.get("can").unwrap_or("look"))?;
            let _ = writeln!(out, "{t}\nkept only as a hash: it is not said again. afk login URL on the other machine asks for it");
        }
        (Some("list"), None) => {
            let all = serve::keys::tokens(&dir);
            if all.is_empty() { out.push_str("no tokens; afk token new NAME --can look,get,note\n"); }
            for t in all { let _ = writeln!(out, "{}\t{}\tmade {}\tused {}", t.name, t.can.join(","), t.made, if t.used == 0 { "never".into() } else { t.used.to_string() }); }
        }
        (Some("drop"), Some(n)) => { if !serve::keys::drop_token(&dir, n)? { return Err(format!("no token {n}")); } let _ = writeln!(out, "dropped {n}; its sessions end with it"); }
        _ => return Err("usage: afk token new NAME --can look,get,note,run | afk token list | afk token drop NAME".into()),
    }
    Ok(())
}

fn run(cmd: &str, a: &Args, cx: &Ctx, out: &mut String) -> Result<i32, String> {
    let need = |n: usize, what: &str| if a.words.len() < n { Err(format!("usage: afk {what}")) } else { Ok(()) };
    // paths are handed out by pick, which says what was on no recent sheet
    if a.on("paths") && cmd != "show" { return Err("--paths is for afk show; afk pick ROLE=ID gives the paths of what you chose".into()); }
    match cmd {
        "describe" => return describe_cmd(a, cx, out),
        "help" | "--help" | "-h" => out.push_str(if a.words.first().is_some_and(|w| w == "all") { REST } else { HELP }),
        "serve" => {
            let port = a.get("port").map(|p| p.parse::<u16>().map_err(|_| format!("--port {p}: a port"))).transpose()?.unwrap_or(2350);
            let hosts = a.get("host").unwrap_or("").split(',').map(|h| h.trim().to_string()).filter(|h| !h.is_empty()).collect();
            serve::run(cx.home.clone(), a.get("bind").unwrap_or("127.0.0.1"), port, a.get("web").map(PathBuf::from), hosts, out)?;
        }
        "token" => token(a, cx, out)?,
        "login" => { need(1, "login http://HOST:PORT (the token is read from standard input)")?; remote::login(&cx.home, &a.words[0], out)?; }
        "logout" => remote::logout(&cx.home, out)?,
        "mcp" => mcp_stdio(cx)?,
        "set" => return set_cmd(a, cx, out),
        "version" | "--version" | "-V" => { let _ = writeln!(out, "afk {}", env!("CARGO_PKG_VERSION")); }
        "add" => { need(1, "add FOLDER|FILE.unitypackage... [--name N] [--game]")?; add(a, out)?; }
        "remove" => {
            need(1, "remove NAME")?;
            let mut s = index::sources();
            let n = s.len();
            s.retain(|s| s.name != a.words[0]);
            if s.len() == n { return Err(format!("no source called {}; see afk sources", a.words[0])); }
            index::save_sources(&s).map_err(|e| e.to_string())?;
            let _ = writeln!(out, "removed {}; run afk index to drop it from the results", a.words[0]);
        }
        "sources" => for s in index::sources() { let _ = writeln!(out, "{}\t{}\t{}", s.name, if s.game { "game" } else { "library" }, s.path.display()); },
        "index" => index::run(!a.on("names"))?,
        "like" => {
            need(1, "like ID|NAME")?;
            let ix = cx.index()?;
            let f = filter(a, cx, &ix)?;
            let n: usize = a.get("n").map(|s| s.parse().map_err(|_| format!("-n {s}: a number"))).transpose()?.unwrap_or(8);
            let r = named(a, &ix, &a.words[0])?;
            let _ = writeln!(out, "# like {}", line(&ix.rec(r), brief(a)));
            let v = ix.like(r, &f, n).ok_or("nothing is known of what it is like; afk index measures files it can read")?;
            if v.is_empty() { out.push_str("nothing is like it\n"); return Ok(1); }
            for (o, d) in v {
                let other = f.near.as_ref().is_some_and(|n| ix.tier(o, n) == search::OTHER && search::STYLED.contains(&KINDS[(ix.row(o).bits & 15) as usize]));
                let _ = writeln!(out, "{:>3.0}%  {}{}", 100.0 - d * 400.0, line(&ix.rec(o), brief(a)), if other { "  (other style)" } else { "" });
                if let Some(t) = ix.is(o) { let _ = writeln!(out, "  {}: {}", t.head(), t.text); }
            }
        }
        "score" => { need(1, "score GOLD.tsv [--accept]")?; return score(a, cx, out); }
        "find" => { if !a.on("kind") { need(1, "find \"what you need\"")?; } return find(a, cx, out); }
        "show" => {
            need(1, "show ID...")?;
            let ix = cx.index()?;
            let to = a.get("for").map(engine).transpose()?;
            for (i, w) in a.words.iter().enumerate() { let r = asked(a, ix.rec(named(a, &ix, w)?)); if a.on("paths") { out.push_str(&path_line(i, &r, to, cx)); } else { show(&ix, &r, a.on("json"), to, cx, out); } }
        }
        "migrate" => { need(2, "migrate PROJECT|FILE.unitypackage DEST --to ENGINE")?; carry(a, out)?; }
        "collider" => { need(1, "collider ID|FILE")?; fit_collider(a, cx, out)?; }
        "sheet" => { if !a.on("pack") { need(1, "sheet ID|\"QUESTION\"... [-o FILE.png]")?; } sheet(a, cx, out)?; }
        "pick" => return pick_words(a, cx, out),
        "packs" => packs(a, cx, out)?,
        "theme" => { need(1, "theme \"WORDS\"... [-n 5] [-k KIND] [--no-sheet]")?; return theme::run(a, cx, out); }
        "get" if a.on("again") => return again(a, out, &mut |g, o| run("get", g, cx, o)),
        "get" => get_files(a, cx, out, &mut Vec::new())?,
        "reject" | "unreject" => {
            need(1, "reject ID --why thing|look|size|broken|need [--note TEXT]")?;
            let ix = cx.index()?;
            let r = ix.rec(one(&ix, &a.words[0])?);
            let why = a.get("why").unwrap_or("");
            if cmd == "reject" && !project::REASONS.contains(&why) { return Err(format!("say why: --why {}", project::REASONS.join("|"))); }
            let p = project::note(cx, cmd, &format!("{:08x}", r.id), &r.name, why, a.get("note").unwrap_or(""), &[])?;
            let _ = writeln!(out, "{cmd}ed {} in {}", r.name, p.display());
        }
        "want" => {
            need(1, "want \"TEXT\"")?;
            let p = project::note(cx, "want", "", "", "", &a.words.join(" "), &[])?;
            let _ = writeln!(out, "noted in {}", p.display());
        }
        "log" => if let Some(p) = &cx.project { out.push_str(&std::fs::read_to_string(p.join("log.tsv")).unwrap_or_default()); },
        "label" => {
            need(2, "label PACK WORDS")?;
            let mut l = index::labels();
            l.insert(a.words[0].clone(), a.words[1..].join(" ").replace(['\t', '\n'], " "));
            let t: String = l.iter().map(|(a, b)| format!("{a}\t{b}\n")).collect();
            util::write_atomic(&cx.home.join("labels.tsv"), t.as_bytes()).map_err(|e| e.to_string())?;
            // the index takes the words at once, from what it already knows
            if cx.home.join("index.tsv").is_file() { rebuild()?; }
            let _ = writeln!(out, "{}: {}", a.words[0], a.words[1..].join(" "));
        }
        // rebuild index.bin from an index.tsv (used to test very large libraries without very large libraries)
        "rebuild" => { let _ = writeln!(out, "{} assets", rebuild()?); }
        "where" => { let _ = writeln!(out, "{}", cx.home.join("index.tsv").display()); }
        _ => return Err(format!("no command {cmd}; see afk help")),
    }
    Ok(0)
}

/// `afk get`: the files made and put under DEST, noted in the game's manifest. `sent` is told every file it
/// wrote under DEST, and nothing else: what a server sends back.
pub(crate) fn get_files(a: &Args, cx: &Ctx, out: &mut String, sent: &mut Vec<PathBuf>) -> Result<(), String> {
    let need = |n: usize, what: &str| if a.words.len() < n { Err(format!("usage: afk {what}")) } else { Ok(()) };
    need(if a.on("set") { 1 } else { 2 }, "get ID... DEST | afk get --set NAME DEST")?;
    let ix = cx.index()?;
    let (dest, ids) = a.words.split_last().ok_or("where to?")?;
    let from_set: Vec<String>;
    let ids = match a.get("set") {
        None => ids,
        Some(n) => {
            if !ids.is_empty() { return Err("--set NAME DEST: the set's things, and no ids besides".into()); }
            let s = notes::set(&cx.home, n).ok_or(format!("no set {n}; afk set lists them"))?;
            from_set = s.roles.into_iter().filter_map(|r| r.id).collect();
            if from_set.is_empty() { return Err(format!("set {n} holds nothing yet")); }
            &from_set[..]
        }
    };
    let dest = Path::new(dest);
    dest::not_a_source(dest, &[])?;
    if let Some(c) = a.get("credits") { dest::not_a_source(Path::new(c), &[])?; }
    let all = side(a)?;
    let mut todo: Vec<Todo> = Vec::new();
    for w in ids { let r = ix.rec(named(a, &ix, w)?); todo.push((r.clone(), project::plain(&r.name), all)); }
    if a.on("related") {
        for (r, ..) in todo.clone() {
            for (k, v) in kin::each(&r.kin) { if k == "part of" || same::ALIKE.contains(&k) { continue; } for (id, _) in v { if let Some(n) = ix.by_id(id).first() { let o = ix.rec(*n); if !todo.iter().any(|t| t.0.id == o.id) { todo.push((o.clone(), project::plain(&o.name), all)); } } } }
        }
    }
    options_fit(a, &todo.iter().map(|t| t.0.kind.as_str()).collect::<Vec<_>>(), out)?;
    let (mut got, mut failed) = (Got::default(), Vec::new());
    let n = todo.len();
    if let Some(e) = a.get("for") { get_for(a, &ix, &todo, convert::to(e)?, dest, &mut got, &mut failed, out)?; }
    else {
        if a.on("collider") { return Err("--collider goes with --for godot".into()); }
        let (ready, plain): (Vec<_>, Vec<_>) = todo.into_iter().partition(|(r, _, s)| s.is_some() && r.kind == "ui");
        for (r, ..) in plain {
            let name = |e: String| if e.starts_with(&format!("{}: ", r.name)) { e } else { format!("{}: {e}", r.name) };
            match get_one(a, &ix, &r, dest, out) {
                // what it wrote before a file failed is noted all the same
                Ok((wrote, kept, broke)) => {
                    if !broke.is_empty() { failed.push(name(broke.join("; "))); }
                    if !wrote.is_empty() || !kept.is_empty() { got.took.push(Took { r, wrote, kept, undone: vec![] }); }
                }
                Err(e) => failed.push(name(e)),
            }
        }
        if !ready.is_empty() { get_ready(a, &ready, dest, &mut got, &mut failed, out); }
    }
    // what was got is noted even when some of it failed: getting it again is safe
    noted(a, dest, &got, out)?;
    sent.extend(got.took.iter().flat_map(|t| t.wrote.iter().cloned()).chain(got.own.iter().cloned()));
    if !failed.is_empty() && got.took.is_empty() && got.errs.is_empty() { return Err(failed.join("\n")); }
    for f in &failed { let _ = writeln!(out, "not got {f}"); }
    for e in &got.errs { let _ = writeln!(out, "{e}"); }
    if !failed.is_empty() { return Err(format!("{} of {n} not got, said above; the rest are in place, and running it again is safe", failed.len())); }
    if !got.errs.is_empty() { return Err("what was got is in place and noted; the rest is said above, and running it again is safe".into()); }
    Ok(())
}
/// index.bin and the pack list made again from index.tsv, with the labels as they are now.
fn rebuild() -> Result<usize, String> {
    let t = std::fs::read_to_string(home().join("index.tsv")).map_err(|e| e.to_string())?;
    let recs: Vec<Rec> = t.lines().filter(|l| !l.starts_with('#')).filter_map(Rec::parse).collect();
    let folders: Vec<String> = recs.iter().map(|r| r.paths.first().and_then(|p| p.rsplit_once('/')).map(|x| x.0).unwrap_or("").replacen(r.pack.as_str(), "", 1)).collect();
    index::store(&recs, &folders, &index::labels())
}

fn pixels(s: &str) -> Result<usize, String> { s.parse().ok().filter(|s| (1..=8192).contains(s)).ok_or(format!("--side {s}: pixels, 1 to 8192")) }
fn side(a: &Args) -> Result<Option<usize>, String> { a.get("side").map(pixels).transpose() }
/// An asset, the name it goes by, and the longest side it is made ready at.
type Todo = (Rec, String, Option<usize>);
/// Sprites cut to what is drawn and made smaller, with sprites.json to say what each can be used as.
/// One that cannot be made is a failure; one already there is kept.
fn get_ready(a: &Args, todo: &[Todo], dest: &Path, got_all: &mut Got, failed: &mut Vec<String>, out: &mut String) {
    let mut keys = std::collections::HashSet::new();
    for (r, k, ..) in todo { if !keys.insert(k) { failed.push(format!("{}: two sprites would be called {k}: get them into different folders", r.name)); return; } }
    // what sprites.json says of each one made; None for one that was there
    let mut got: Vec<Result<Option<String>, String>> = todo.iter().map(|_| Err(String::new())).collect();
    util::par(todo, util::threads().min(8), |(r, k, s): &Todo| {
        let to = dest.join(format!("{k}.png"));
        if to.exists() && !a.on("force") { return Ok(None); }
        let go = || -> Result<Option<String>, String> {
            let (b, j) = sprite_ready(r, s.unwrap_or(8192))?;
            Ok(dest::write(dest, &to, &b, a.on("force"))?.then_some(j))
        };
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(go)).unwrap_or(Err("reader failed".into())).map_err(|e| format!("{}: {e}", r.name))
    }, |i, g| got[i] = g);
    let (mut n, mut have) = (0, Vec::new());
    for ((r, k, ..), g) in todo.iter().zip(got) {
        let to = dest.join(format!("{k}.png"));
        match g {
            Ok(Some(j)) => {
                have.push((k.clone(), j));
                n += 1;
                got_all.took.push(Took { r: r.clone(), wrote: vec![to], kept: vec![], undone: vec![] });
                if let Err(e) = credit(a, dest, &format!("- {} from {}", r.name, r.pack)) { got_all.errs.push(format!("credits: {e}")); }
            }
            Ok(None) => { let _ = writeln!(out, "already there {}", to.display()); got_all.took.push(Took { r: r.clone(), wrote: vec![], kept: vec![to], undone: vec![] }); }
            Err(e) => failed.push(e),
        }
    }
    if have.is_empty() { return; }
    match sprite_list(dest, have) {
        Ok(list) => { let _ = writeln!(out, "made {n} ready in {}; borders and what to tint: {}", dest.display(), list.display()); got_all.own.push(list); }
        Err(e) => got_all.errs.push(format!("sprites.json: {e}")),
    }
}
/// sprites.json in DEST, with these sprites (name, what afk says of it) added to what it held.
fn sprite_list(dest: &Path, add: Vec<(String, String)>) -> Result<PathBuf, String> {
    let list = dest.join("sprites.json");
    let mut have: BTreeMap<String, String> = BTreeMap::new();
    for l in std::fs::read_to_string(&list).unwrap_or_default().lines() {
        if let Some((k, v)) = l.trim().trim_end_matches(',').strip_prefix('"').and_then(|l| l.split_once("\": ")) { have.insert(k.into(), v.into()); }
    }
    have.extend(add);
    let t: Vec<String> = have.iter().map(|(k, v)| format!("\"{k}\": {v}")).collect();
    dest::own(dest, &list, format!("{{\n{}\n}}\n", t.join(",\n")).as_bytes())?;
    Ok(list)
}
/// A sprite cut to what is drawn and made at most `side` pixels: its picture and what sprites.json says of it.
fn sprite_ready(r: &Rec, side: usize) -> Result<(Vec<u8>, String), String> {
    let p = art::load(&picture(r).ok_or("no PNG of it")?)?;
    let (p, f) = art::ready(&p, side).ok_or("nothing is drawn in it")?;
    Ok((art::encode(&p), format!("{{\"id\":\"{:08x}\",\"of\":{},\"px\":[{},{}],{}}}", r.id, json_str(&r.name), p.w, p.h, f.json())))
}
/// What a get did for one asset: the files it wrote, those it found there and kept, and the options that would
/// shape it that its path did not do. What shaped it is noted only when it wrote something.
struct Took { r: Rec, wrote: Vec<PathBuf>, kept: Vec<PathBuf>, undone: Vec<&'static str> }
/// What a get did: each asset got, afk's own lists it wrote besides (sprites.json), and what failed that was no
/// one asset's (a credit, a list).
#[derive(Default)]
struct Got { took: Vec<Took>, own: Vec<PathBuf>, errs: Vec<String> }
/// The options of a get that shaped its files, as the command line takes them.
fn shaping(a: &Args) -> Vec<String> {
    serve::routes::GET_OPTS.iter().filter_map(|k| a.get(k).map(|v| if v.is_empty() { format!("--{k}") } else { format!("--{k}={v}") })).collect()
}
/// Whether the get option `k` shapes an asset of this kind.
fn applies(k: &str, kind: &str) -> bool {
    match k {
        "collider" | "fit" | "within" | "max" | "still" | "limbs" | "real-size" => kind == "model",
        "mono" | "rate" | "trim" | "level" => kind == "sound",
        "side" => matches!(kind, "texture" | "ui"),
        "flip-green" => kind == "texture",
        _ => true,
    }
}
/// The get options that go with no other, and those none of these assets can take: an error, or said to be left out.
fn options_fit(a: &Args, kinds: &[&str], out: &mut String) -> Result<(), String> {
    let godot = a.get("for").is_some_and(|e| e == "godot");
    for k in ["fit", "within", "max", "still"] { if a.get(k).is_some() && !a.on("collider") { return Err(format!("--{k} goes with --collider")); } }
    if a.on("limbs") && !a.on("collider") { return Err("--limbs is afk collider's: afk collider ID --limbs fits shapes bone by bone".into()); }
    if a.on("real-size") && !godot { return Err("--real-size goes with --for godot: it is Godot's import settings".into()); }
    for k in serve::routes::GET_OPTS.iter().filter(|k| a.get(k).is_some()) {
        if !kinds.iter().any(|kind| applies(k, kind)) { let _ = writeln!(out, "--{k}: left out, none of these is a {}", match *k { "mono" | "rate" | "trim" | "level" => "sound", "side" => "texture or sprite", "flip-green" => "texture", _ => "model" }); }
    }
    Ok(())
}
fn engine_name(a: &Args) -> String { a.get("for").map(|e| if e == "glb" { "gltf" } else { e }).unwrap_or("-").to_string() }
/// The game's manifest told what this get put where (crate::manifest). A server's get keeps it in DEST.
fn noted(a: &Args, dest: &Path, got: &Got, out: &mut String) -> Result<(), String> {
    if got.took.is_empty() { return Ok(()); }
    let root = if a.on(serve::routes::IN_DEST) { std::fs::canonicalize(dest).map_err(|e| e.to_string())? } else { manifest::root(dest) };
    let (opts, engine, date) = (shaping(a), engine_name(a), manifest::today());
    let at = manifest::from_root(&root, dest).unwrap_or_default();
    let lines = got.took.iter().map(|Took { r, wrote, kept, undone }| {
        let mut paths: Vec<String> = wrote.iter().chain(kept).filter_map(|p| manifest::from_root(&root, p)).collect();
        paths.dedup();
        let id = format!("{:08x}", r.id);
        let key = |o: &String| o.trim_start_matches('-').split('=').next().unwrap_or("").to_string();
        // what shaped the files it wrote; files all kept as they were keep what their line said (manifest::add)
        let options = if wrote.is_empty() { String::new() } else { opts.iter().filter(|o| applies(&key(o), &r.kind) && !undone.contains(&key(o).as_str())).cloned().collect::<Vec<_>>().join(" ") };
        manifest::Line { id, kind: r.kind.clone(), name: r.name.clone(), pack: r.pack.clone(), engine: engine.clone(), dest: at.clone(), paths, options, date: date.clone() }
    }).collect();
    let same: Vec<String> = got.took.iter().filter(|t| t.wrote.is_empty()).map(|t| format!("{:08x}", t.r.id)).collect();
    let p = manifest::add(&root, lines, &same)?;
    let n = got.took.len();
    let _ = writeln!(out, "manifest {}: {} {}", p.display(), n, if n == 1 { "line" } else { "lines" });
    Ok(())
}
/// `afk get --again [DIR] --for ENGINE [--into DEST]`: what the manifest of DIR's game holds, got again for that
/// engine, each into the folder it went to before (or DEST), with the options it was got with that the engine takes.
fn again(a: &Args, out: &mut String, go: &mut dyn FnMut(&Args, &mut String) -> Result<i32, String>) -> Result<i32, String> {
    let to = a.get("for").ok_or("afk get --again [DIR] --for ENGINE [--into DEST]: the manifest's things again, for that engine")?;
    convert::to(to)?;
    if a.words.len() > 1 || a.on("set") { return Err("afk get --again [DIR] --for ENGINE [--into DEST]: DIR is the game, the folder the manifest is found from".into()); }
    if let Some(k) = a.opts.keys().find(|k| !matches!(k.as_str(), "again" | "for" | "into" | "force" | "credits")) { return Err(format!("--{k}: --again takes the options each was got with")); }
    let root = manifest::root(Path::new(a.words.first().map_or(".", |w| w.as_str())));
    let lines = manifest::read(&root)?;
    if lines.is_empty() { return Err(format!("nothing in {}; afk get writes it", root.join(manifest::FILE).display())); }
    let engine = if to == "glb" { "gltf" } else { to };
    // each asset once a folder: its first line for another engine, else its line for this one
    let mut each: Vec<manifest::Line> = Vec::new();
    for l in lines {
        match each.iter_mut().find(|x| x.id == l.id && x.dest == l.dest) { Some(x) => if x.engine == engine && l.engine != engine { *x = l; }, None => each.push(l) }
    }
    let godot_only = ["collider", "fit", "within", "max", "still", "limbs", "real-size"];
    let mut groups: Vec<(PathBuf, Vec<String>, Vec<String>)> = Vec::new();
    let mut failed = 0;
    for l in &each {
        // the manifest is a file in the game, so where a line says is checked like any other path from outside
        let Some(at) = game_place(&root, &l.dest) else { let _ = writeln!(out, "{} {}: {:?} is not a folder of the game, so it is passed over", l.id, l.name, l.dest); failed += 1; continue };
        let opts: Vec<String> = l.options.split(' ').filter(|o| !o.is_empty()).filter(|o| {
            let k = o.trim_start_matches('-').split('=').next().unwrap_or("");
            let keep = serve::routes::GET_OPTS.contains(&k) && (engine == "godot" || !godot_only.contains(&k));
            if !keep { let _ = writeln!(out, "{}: {o} left out, not for {engine}", l.name); }
            keep
        }).map(String::from).collect();
        // --into keeps each one's folder from the game's root, under DEST, checked there as it is
        let into = match a.get("into") {
            Some(d) => match game_place(Path::new(d), &l.dest) { Some(p) => p, None => { let _ = writeln!(out, "{} {}: {:?} is not a folder of the game in {d}, so it is passed over", l.id, l.name, l.dest); failed += 1; continue } },
            None => at,
        };
        // a server takes 200 ids at once
        match groups.iter_mut().find(|g| g.0 == into && g.1 == opts && g.2.len() < 200) { Some(g) => g.2.push(l.id.clone()), None => groups.push((into, opts, vec![l.id.clone()])) }
    }
    for (into, opts, ids) in groups {
        let _ = writeln!(out, "again: {} for {engine} into {}", ids.len(), into.display());
        let mut get = |ids: &[String], out: &mut String| -> Result<i32, String> {
            let mut g = Args::parse(opts.clone())?;
            g.words = ids.to_vec();
            g.words.push(into.display().to_string());
            g.opts.insert("for".into(), engine.into());
            for k in ["force", "credits"] { if let Some(v) = a.get(k) { g.opts.insert(k.into(), v.into()); } }
            go(&g, out)
        };
        match get(&ids, out) {
            Ok(0) => {}
            Ok(_) => failed += 1,
            // one the library no longer has, or that cannot be made, does not keep the rest from being got
            Err(e) if ids.len() > 1 => {
                let _ = writeln!(out, "{}: {e}; each one alone", into.display());
                for id in &ids {
                    match get(std::slice::from_ref(id), out) { Ok(0) => {}, Ok(_) => failed += 1, Err(e) => { let _ = writeln!(out, "{id}: {e}"); failed += 1; } }
                }
            }
            Err(e) => { let _ = writeln!(out, "{}: {e}", into.display()); failed += 1; }
        }
    }
    if failed > 0 { let _ = writeln!(out, "again: {failed} not got, said above"); }
    Ok(i32::from(failed > 0))
}
/// A folder a manifest names, from the game's root: folder names only, and under the root as it really is.
fn game_place(root: &Path, d: &str) -> Option<PathBuf> {
    if d.is_empty() { return Some(root.to_path_buf()); }
    if d.starts_with('/') || d.contains('\\') || d.contains(':') || d.split('/').any(|c| c.is_empty() || c == "." || c == "..") { return None; }
    let p = root.join(d);
    dest::real(&p).starts_with(dest::real(root)).then_some(p)
}
fn credits(a: &Args, dest: &Path) -> PathBuf { a.get("credits").map(PathBuf::from).unwrap_or(dest.join("CREDITS.md")) }
/// A copy that is changed on the way: the bytes to write, its file name, and what was done.
fn remade(a: &Args, r: &Rec) -> Result<Option<(Vec<u8>, String, Vec<String>)>, String> {
    let sound = facts::sound::Want { mono: a.on("mono"), trim: a.on("trim"), rate: a.get("rate").map(|s| s.parse().ok().filter(|r| (4000..=192000).contains(r)).ok_or(format!("--rate {s}: hertz, 4000 to 192000"))).transpose()?,
        level: a.get("level").map(|s| s.parse().ok().filter(|l| (-70.0..=0.0).contains(l)).ok_or(format!("--level {s}: LUFS, such as -18"))).transpose()? };
    if r.kind == "sound" && (sound.mono || sound.trim || sound.rate.is_some() || sound.level.is_some()) {
        let p = heard(r).ok_or(format!("{}: no WAV of it that can be read", r.name))?;
        let (p, said) = facts::sound::made(p, &sound);
        return Ok(Some((facts::sound::encode(&p), format!("{}.wav", r.name), said)));
    }
    if r.kind == "texture" {
        let (side, flip, png) = (side(a)?, a.on("flip-green"), a.get("as") == Some("png") && built(r, "png").is_none());
        if side.is_none() && !flip && !png { return Ok(None); }
        let from = picture(r).ok_or(format!("{}: no PNG or TGA of it", r.name))?;
        let p = art::load(&from)?;
        let mut said = Vec::new();
        if from.extension().is_some_and(|e| e.eq_ignore_ascii_case("tga")) { said.push("TGA to PNG".into()); }
        let (p, done) = art::remade(p, side, flip, facts::look::role(&r.name) == Some("normal") || r.facts.tags.starts_with("normal"));
        said.extend(done);
        return Ok(Some((art::encode(&p), format!("{}.png", r.name), said)));
    }
    Ok(None)
}
/// An asset as it is, or changed on the way: the files written, those kept, and what failed after the first was
/// written.
fn get_one(a: &Args, ix: &Index, r: &Rec, dest: &Path, out: &mut String) -> Result<(Vec<PathBuf>, Vec<PathBuf>, Vec<String>), String> {
    if let Some((b, name, said)) = remade(a, r)? {
        let to = dest.join(project::file(&name));
        if !dest::write(dest, &to, &b, a.on("force"))? { let _ = writeln!(out, "already there {}", to.display()); return Ok((vec![], vec![to], vec![])); }
        let _ = writeln!(out, "made {}{}", to.display(), if said.is_empty() { String::new() } else { format!("  ({})", said.join(", ")) });
        let c = format!("- {} from {} (changed: {})", r.name, r.pack, said.join(", "));
        let broke = credit(a, dest, &c).err().map(|e| format!("credits: {e}")).into_iter().collect();
        return Ok((vec![to], vec![], broke));
    }
    let g = get::get(ix, r, dest, a.get("as"), a.on("force"))?;
    for p in &g.copied { let _ = writeln!(out, "copied {}", p.display()); }
    for p in &g.kept { let _ = writeln!(out, "already there {}", p.display()); }
    for m in &g.missing { let _ = writeln!(out, "not found in the pack: {m}"); }
    if !g.missing.is_empty() { let _ = writeln!(out, "  what it has: afk packs {} -k texture", r.pack); }
    if g.rooted && get::in_project(dest).is_none() { let _ = writeln!(out, "its paths start at res://, so they only resolve when DEST is in a Godot project"); }
    if let Some(l) = get::rebase(dest, &g.copied, &g.kept) { let _ = writeln!(out, "{l}"); }
    for (f, n) in [("x100?", "100"), ("x0.01?", "0.01")] { if r.has(f) { let _ = writeln!(out, "likely saved at the wrong scale: import it scaled by {n}"); } }
    let mut broke = g.broke;
    if g.copied.is_empty() && g.kept.is_empty() { return Err(broke.join("; ")); }
    match credit(a, dest, &g.credit) { Ok(()) => { let _ = writeln!(out, "credit {}: {}", credits(a, dest).display(), g.credit); } Err(e) => broke.push(format!("credits: {e}")) }
    Ok((g.copied, g.kept, broke))
}
/// Copies made ready for an engine.
fn get_for(a: &Args, ix: &Index, todo: &[Todo], to: convert::To, dest: &Path, got: &mut Got, failed: &mut Vec<String>, out: &mut String) -> Result<(), String> {
    use convert::To;
    let collide = a.on("collider");
    if collide && to != To::Godot { return Err("--collider goes with --for godot".into()); }
    if collide && a.on("limbs") { return Err("--collider fits one still body; afk collider ID --limbs fits shapes bone by bone".into()); }
    let want = wanted(a)?;
    let recs: Vec<Rec> = todo.iter().map(|t| t.0.clone()).collect();
    let cache = textures(ix, &recs, true);
    let mut job = convert::Job::new(to, dest, a.on("force"));
    let mut credits_of = Vec::new();
    // what the shaping options did to each, and the sprites made ready
    let (mut shaped, mut sprites): (Vec<(String, Vec<String>)>, Vec<(String, String)>) = (Vec::new(), Vec::new());
    // where each one's files start in what the job wrote and kept
    let mut marks = Vec::new();
    // one that cannot be got is said, and the rest are still got, credited and noted
    let mut failed_at = Vec::new();
    // the options each one's path did not do
    let mut undid: Vec<Vec<&'static str>> = Vec::new();
    for (i, (r, ..)) in todo.iter().enumerate() {
        marks.push((job.wrote.len(), job.kept.len()));
        let mut undone = Vec::new();
        let credited = credits_of.len();
        let res = (|| -> Result<(), String> {
        let has = |e: &str| r.paths.iter().find(|p| p.rsplit('.').next().is_some_and(|x| x.eq_ignore_ascii_case(e)));
        let e = |x: String| format!("{}: {x}", r.name);
        // --as png of a texture with no PNG build is a PNG made of it, below
        let pick = match (a.get("as").filter(|f| !(*f == "png" && r.kind == "texture" && has(f).is_none())), r.kind.as_str()) {
            (Some(f), _) => Some(has(f).ok_or(format!("{}: no {f} build; it has: {}", r.name, r.builds))?),
            (_, "model" | "scene" | "anim" | "vfx") => to.wants().iter().find_map(|x| has(x)),
            (_, "material") => has(to.surface()).or(has("tres")).or(has("mat")),
            // the build this engine reads as it is, else any
            (_, "texture" | "ui" | "sound" | "font") => {
                let class = match r.kind.as_str() { "sound" => "sound", "font" => "font", _ => "picture" };
                let of = |p: &&String| exts::of(&exts::ending(p)).filter(|x| x.class == class);
                r.paths.iter().find(|p| of(p).is_some_and(|x| x.engines.contains(to.letter()))).or_else(|| r.paths.iter().find(|p| of(p).is_some()))
            }
            _ => None,
        };
        // the build may be in another source of its pack
        let (held, main) = r.at(pick.or(r.paths.first()).ok_or_else(|| e("it has no files".into()))?);
        let root = index::sources().into_iter().find(|s| s.name == held).ok_or("its source folder is no longer listed")?.path;
        let from = root.join(main);
        if !from.is_file() { return Err(format!("{} is gone; run afk index", from.display())); }
        credits_of.push(get::credit(r, &root, main));
        let ext = main.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        let fits = collide && r.kind == "model";
        if collide && !fits { job.left.insert(format!("{}: --collider is for models, and it is a {}", r.name, r.kind)); }
        let name = project::file(&r.name);
        let place = project::file(main.rsplit('/').next().unwrap_or(main));
        // what is this engine's own is copied with what it needs, byte for byte
        let meta = { let mut m = from.as_os_str().to_owned(); m.push(".meta"); PathBuf::from(m).is_file() };
        // a picture or sound asked to be changed is made as asked, not copied as it is
        let reshaped = matches!(r.kind.as_str(), "texture" | "ui" | "sound") && ["side", "flip-green", "mono", "rate", "trim", "level"].iter().any(|k| a.get(k).is_some() && applies(k, &r.kind));
        let native = match to { To::Godot => matches!(ext.as_str(), "tscn" | "tres"), To::Unity => meta && !reshaped, _ => false };
        // how far off its real size it is, and what says so
        let off = if r.kind == "model" { real_off(r) } else { None };
        let real_size = a.on("real-size") && r.kind == "model" && to == To::Godot;
        if real_size && off.is_none() && !native {
            if real::thing(&r.name).is_some() { let _ = writeln!(out, "{}: --real-size: it is about as large as such a thing is already", r.name); }
            else { undone.push("real-size"); job.left.insert(format!("{}: --real-size, as neither its name nor its pack says what size it should be", r.name)); }
        }
        if native {
            if a.on("real-size") && r.kind == "model" { undone.push("real-size"); job.left.insert(format!("{}: --real-size, as its own scene is copied as it is", r.name)); }
            let g = if to == To::Unity { get::unity(&from, dest, &cache, a.on("force")).map_err(e)? } else { get::get(ix, r, dest, Some(&ext), a.on("force"))? };
            job.exact.insert(format!("{}: its own files, as they are", r.name));
            for m in g.missing { job.left.insert(format!("{}: {m} not found in the pack", r.name)); }
            if !g.code.is_empty() {
                let (n, shown) = (g.code.len(), g.code.iter().take(3).cloned().collect::<Vec<_>>().join(", "));
                job.left.insert(format!("{}: {n} script{} ({shown}{}): afk carries no game logic; its script components show as missing", r.name, if n == 1 { "" } else { "s" }, if n > 3 { ", ..." } else { "" }));
            }
            for (m, made) in &g.piped {
                let need = "its shader needs Shader Graph and a scriptable render pipeline";
                match (&g.lacks, made) {
                    (Some(l), true) => { job.near.insert(format!("{}: {m}: {need}, and this project has {l}; made a Standard material of its inputs, so it does not show the error shader", r.name)); }
                    (Some(l), false) => { job.left.insert(format!("{}: {m}: {need}, and this project has {l}; it could not be read to make a Standard one, so it shows the error shader here", r.name)); }
                    (None, _) => { job.left.insert(format!("{}: {m}: {need}; in a project without them it shows the error shader (DEST is in no Unity project to look in)", r.name)); }
                }
            }
            if !g.lost.is_empty() {
                let n: usize = g.lost.values().sum();
                let by: Vec<String> = g.lost.iter().map(|(k, c)| format!("{c} {}", if *c == 1 || *k == "other" { k.to_string() } else { format!("{k}s") })).collect();
                job.left.insert(format!("{}: {n} reference{} {}: {}", r.name, if n == 1 { "" } else { "s" }, if g.project { "found in neither the pack nor this project" } else { "not in the pack (DEST is in no Unity project to look in)" }, by.join(", ")));
            }
            if g.rooted && get::in_project(dest).is_none() { let _ = writeln!(out, "its paths start at res://, so they only resolve when DEST is in a Godot project"); }
            job.wrote.extend(g.copied);
            job.kept.extend(g.kept);
            if !g.broke.is_empty() { return Err(g.broke.join("; ")); }
            if fits { collided(a, want, &mut job, r, &from, &g.at.to_string_lossy().replace('\\', "/"), 1.0, &cache, out)?; }
            return Ok(());
        }
        match r.kind.as_str() {
            // a screen piece kept as a prefab brings the pictures and sounds it uses; its layout is said to be left behind
            "model" | "scene" | "vfx" | "ui" if to == To::Godot && matches!(ext.as_str(), "prefab" | "unity") => {
                // its scene's root is made larger, so where it places things and its shapes grow with its meshes
                let real = match &off {
                    Some((k, why)) if real_size => { let _ = writeln!(out, "{}: x{} on its scene's root ({why}); the files are as they were", r.name, real::said(*k)); *k }
                    Some((k, why)) => { let _ = writeln!(out, "{}: {why}; --real-size scales it by {}", r.name, real::said(*k)); 1.0 }
                    None => 1.0,
                };
                let at = migrate::one(&from, &mut job, real as f64).map_err(e)?;
                if fits { collided(a, want, &mut job, r, &from, &at, real, &cache, out)?; }
            }
            "model" | "scene" | "anim" | "vfx" if matches!(ext.as_str(), "fbx" | "glb" | "gltf" | "obj" | "tscn" | "prefab") => {
                // Godot reads an FBX at its own unit; what Unity's import settings add is put in Godot's
                let unity = if to == To::Godot && ext == "fbx" && meta { std::fs::read(&from).ok().and_then(|b| facts::fbx::unit(&b).ok()).map_or(1.0, |u| facts::import_scale(&from, u)) } else { 1.0 };
                let unity = if (unity - 1.0).abs() < 1e-4 { 1.0 } else { unity };
                if unity != 1.0 { let _ = writeln!(out, "{}: x{unity} in its import settings, as its Unity import settings size it; the file is as it was", r.name); }
                let mut real = 1.0;
                match &off {
                    Some((k, why)) if real_size => { real = *k; let _ = writeln!(out, "{}: x{} in its import settings ({why}); the file is as it was", r.name, real::said(*k)); }
                    Some((k, why)) => { let _ = writeln!(out, "{}: {why}: x{} to fit{}", r.name, real::said(*k), if to == To::Godot { "; --real-size puts that in its import settings" } else { "" }); }
                    None => {}
                }
                job.scale = Some(unity * real).filter(|s| *s != 1.0);
                let at = job.model(&from, &name, &r.pack, &cache).map_err(e)?;
                job.scale = None;
                // the triangles a model file is fitted by are already sized as Unity sizes them
                if fits { collided(a, want, &mut job, r, &from, &at, real, &cache, out)?; }
                if let Some(l) = pack_pictures(ix, r) { let _ = writeln!(out, "{l}"); }
                if !r.facts.colliders.is_empty() && (matches!(ext.as_str(), "tscn" | "prefab") || to == To::Gltf) { job.left.insert(format!("{}: its collision shapes; afk collider {:08x} fits new ones", r.name, r.id)); }
            }
            "material" => {
                let m = facts::material(&from).map_err(e)?;
                let find = |t: &str| convert::find_of(&from, &r.pack, t, &cache);
                if to == To::Gltf { job.square(&m, &format!("{name}.glb"), &find).map_err(e)?; } else { job.surface(&m, &name, &find).map_err(e)?; }
            }
            "texture" | "ui" => {
                let tags: Vec<&str> = r.facts.tags.split(' ').collect();
                let role = if r.kind == "ui" { "sprite" } else if facts::look::role(&r.name) == Some("normal") || tags.first() == Some(&"normal") { "normal" } else if tags.contains(&"map") { "data" } else { "colour" };
                job.textures = String::new();
                // a sprite made ready, or a texture made smaller, flipped or a PNG, as a get without --for makes it
                let src = match (r.kind.as_str(), side(a)?) {
                    ("ui", Some(px)) => {
                        let (b, j) = sprite_ready(r, px).map_err(e)?;
                        let k = project::plain(&r.name);
                        sprites.push((k.clone(), j));
                        shaped.push((r.name.clone(), vec![format!("cut to what is drawn, at most {px} px; its borders in sprites.json")]));
                        convert::Src::Held(b, format!("{k}.png"))
                    }
                    _ => match remade(a, r)? {
                        Some((b, n, said)) => { shaped.push((r.name.clone(), said)); convert::Src::Held(b, n) }
                        None => convert::Src::File(from.clone()),
                    },
                };
                job.texture(&src, role).map_err(e)?;
                job.textures = "Textures".into();
            }
            "sound" => match remade(a, r)? {
                Some((b, _, said)) => { job.sound_made(&b, &format!("{}.wav", place.rsplit_once('.').map_or(place.as_str(), |x| x.0))).map_err(e)?; shaped.push((r.name.clone(), said)); }
                None => job.sound(&from, &place).map_err(e)?,
            },
            "font" => job.asis(&from, &place).map_err(e)?,
            // an engine's own clip, read by no other
            "anim" => { job.left.insert(format!("{}: .{ext} clips are Unity's own animation and are not carried; export the take as FBX to carry it", r.name)); }
            _ => return Err(format!("{}: a {} file cannot be made ready for {}", r.name, ext, a.get("for").unwrap_or(""))),
        }
        Ok(())
        })();
        undid.push(undone);
        if let Err(x) = res {
            // one that wrote something before it failed is credited, and noted below
            if job.wrote.len() == marks[i].0 { credits_of.truncate(credited); }
            failed_at.push(i);
            failed.push(if x.starts_with(&format!("{}: ", r.name)) { x } else { format!("{}: {x}", r.name) });
        }
    }
    let at = |p: &Path| p.strip_prefix(&job.dest).map(|r| dest.join(r)).unwrap_or(p.to_path_buf());
    if !sprites.is_empty() {
        match sprite_list(&job.dest, sprites) { Ok(l) => { let _ = writeln!(out, "wrote {}", at(&l).display()); got.own.push(at(&l)); } Err(e) => got.errs.push(format!("sprites.json: {e}")) }
    }
    for p in &job.wrote { let _ = writeln!(out, "wrote {}", at(p).display()); }
    for p in &job.kept { let _ = writeln!(out, "already there {}", at(p).display()); }
    for (n, said) in &shaped {
        let _ = writeln!(out, "{n}: made {}", if said.is_empty() { "as asked".into() } else { said.join(", ") });
        if let Some(c) = credits_of.iter_mut().find(|c: &&mut String| c.starts_with(&format!("- {n} from "))) { *c = format!("{c} (changed: {})", said.join(", ")); }
    }
    out.push_str(&job.report());
    let (wrote, kept): (Vec<PathBuf>, Vec<PathBuf>) = (job.wrote.iter().map(|p| at(p)).collect(), job.kept.iter().map(|p| at(p)).collect());
    if let Some(l) = get::rebase(dest, &wrote, &kept) { let _ = writeln!(out, "{l}"); }
    marks.push((job.wrote.len(), job.kept.len()));
    // each one with files in place is noted, also one that failed after writing some
    for (i, (r, ..)) in todo.iter().enumerate() {
        let ((w0, k0), (w1, k1)) = (marks[i], marks[i + 1]);
        if failed_at.contains(&i) && w0 == w1 && k0 == k1 { continue; }
        let (wrote, kept): (Vec<PathBuf>, Vec<PathBuf>) = (job.wrote[w0..w1].iter().map(|p| at(p)).collect(), job.kept[k0..k1].iter().map(|p| at(p)).collect());
        let mut undone = undid[i].clone();
        // collision shapes are done where a body was made
        if collide && !wrote.iter().chain(&kept).any(|p| p.to_string_lossy().ends_with("_body.tscn")) { undone.extend(["collider", "fit", "within", "max", "still"]); }
        got.took.push(Took { r: r.clone(), wrote, kept, undone });
    }
    match credits_of.iter().try_for_each(|c| credit(a, dest, c)) {
        Ok(()) => { let _ = writeln!(out, "credit {}", credits(a, dest).display()); }
        Err(e) => got.errs.push(format!("credits: {e}")),
    }
    Ok(())
}
/// How many times larger a model should be to be its real size, and why: its name's thing (`0.4 m, small for a cow`),
/// else its pack's sizes against other packs (`x100?`). None when nothing says it is off.
fn real_off(r: &Rec) -> Option<(f32, String)> {
    if let Some(x) = real::fit(&r.name, r.facts.size) {
        let long = r.facts.size.iter().copied().fold(0.0, f32::max);
        let k: f32 = real::said(x.scale).parse().ok()?;
        return Some((k, format!("{long:.1} m, {}", x.line().split(':').next().unwrap_or(""))));
    }
    if r.has("x100?") { return Some((100.0, "far smaller than such things are in other packs".into())); }
    if r.has("x0.01?") { return Some((0.01, "far bigger than such things are in other packs".into())); }
    None
}
/// What `--collider` adds to a model made ready for Godot: nothing where it has collision shapes of its own, else a scene
/// beside it holding it and a still body of shapes fitted to what is drawn. `at` is what was written for `from`, and
/// `scale` what its import settings add to the size the library gives it.
fn collided(a: &Args, want: fit::Want, job: &mut convert::Job, r: &Rec, from: &Path, at: &str, scale: f32, cache: &Cache, out: &mut String) -> Result<(), String> {
    // what was not carried is said in the report
    if !job.dest.join(at).is_file() { return Ok(()); }
    let e = |x: String| format!("{}: {x}", r.name);
    let ext = from.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let own = match ext.as_str() {
        "prefab" | "unity" => facts::unity::whole(from, cache).map_err(e)?.0.colliders,
        "tscn" => facts::godot::read(from, cache).map_err(e)?.colliders,
        _ => String::new(),
    };
    if !own.is_empty() { let _ = writeln!(out, "{}: its own collision shapes ({own}), kept; place {}", r.name, job.res(at)); return Ok(()); }
    let parts = match ext.as_str() {
        "prefab" | "unity" | "tscn" => facts::solid(from, cache).map(|s| vec![(String::new(), s.tris.iter().map(|t| t.p.map(|p| p.map(f64::from))).collect())]),
        _ => collider::load(from),
    };
    let fitted = parts.ok().and_then(|mut v| { collider::scaled(&mut v, scale as f64); collider::of(v, want, false, a.on("still")) });
    let Some(f) = fitted else { job.left.insert(format!("{}: nothing drawn that shapes can be fitted to", r.name)); return Ok(()) };
    if !r.facts.colliders.is_empty() { job.near.insert(format!("{}: its collision shapes ({}) are not made by Godot from this file, so new ones are fitted", r.name, r.facts.colliders)); }
    let to = format!("{}_body.tscn", at.rsplit_once('.').map_or(at, |x| x.0));
    let stem = to.rsplit('/').next().unwrap_or(&to).trim_end_matches("_body.tscn");
    // a mesh file Godot brings in as a mesh and not a scene, unless its import settings say otherwise
    let mesh = ext == "obj" && !job.dest.join(format!("{at}.import")).is_file();
    let t = collider::around(stem, &job.res(at), mesh, &f);
    job.write(&to, t.as_bytes())?;
    let rigged = if r.facts.tags.split(' ').any(|t| t == "rigged") { "; they stand still and do not follow its bones" } else { "" };
    let _ = writeln!(out, "{}: fitted {}{rigged}; place {}", r.name, collider::close(&f), job.res(&to));
    Ok(())
}
/// When a model wears no picture that was found, the pictures of its pack named like it (`Cow_Texture` for
/// `Animal_Cow`), said and not tied to it: only names that share one of its own words, never a guess at any picture.
fn pack_pictures(ix: &Index, r: &Rec) -> Option<String> {
    if r.kind != "model" { return None; }
    let pics: Vec<(u32, String)> = ix.rows_of(&r.pack).into_iter().filter(|n| matches!(KINDS[(ix.row(*n).bits & 15) as usize], "texture" | "ui")).map(|n| (n, ix.head(n).2)).collect();
    let stem = |t: &str| t.rsplit('/').next().unwrap_or(t).rsplit_once('.').map_or(t, |x| x.0).to_ascii_lowercase();
    // a picture it names that its pack has is found
    if r.facts.textures.split(';').filter(|t| !t.is_empty()).any(|t| pics.iter().any(|p| p.1.to_ascii_lowercase() == stem(t))) { return None; }
    let pack: Vec<String> = util::words(&r.pack).into_iter().map(|w| singular(&w)).collect();
    let mine: Vec<String> = util::words(&r.name).into_iter().map(|w| singular(&w)).filter(|w| w.len() >= 3 && !pack.contains(w) && !words::PREFIXES.contains(&w.as_str()) && words::sort_of(w).is_none() && !w.bytes().all(|b| b.is_ascii_digit())).collect();
    if mine.is_empty() { return None; }
    let mut v: Vec<(String, String)> = pics.into_iter().filter_map(|(n, _)| {
        let (id, _, name, _) = ix.head(n);
        let ws: Vec<String> = util::words(&name).into_iter().map(|w| singular(&w)).collect();
        mine.iter().any(|w| ws.contains(w)).then(|| (name, format!("{id:08x}")))
    }).collect();
    v.sort();
    v.dedup_by(|a, b| a.0 == b.0);
    if v.is_empty() { return None; }
    let n = v.len();
    Some(format!("{}: no picture found on it; its pack has {} named like it: {}{} (afk get ID to take one)", r.name, if n == 1 { "one".into() } else { format!("{n}") },
        v.iter().take(3).map(|(nm, id)| format!("{nm} {id}")).collect::<Vec<_>>().join(", "), if n > 3 { ", ..." } else { "" }))
}
/// A whole project for another engine. The report is long, so it is kept as a file and only its shape is said.
fn carry(a: &Args, out: &mut String) -> Result<(), String> {
    let to = migrate::to(a.get("to").ok_or("migrate needs --to godot, unity or gltf")?)?;
    let (src, dest) = (Path::new(&a.words[0]), Path::new(&a.words[1]));
    dest::not_a_source(dest, &[(a.words[0].clone(), src.to_path_buf())])?;
    let (job, said) = migrate::migrate(src, dest, to, a.on("force"))?;
    dest::own(dest, &dest.join("migration.txt"), format!("{said}{}", job.told(usize::MAX, "\n  ")).as_bytes())?;
    out.push_str(&said);
    let _ = writeln!(out, "wrote {} files{}", job.wrote.len(), if job.kept.is_empty() { String::new() } else { format!(", {} already there (--force writes over them)", job.kept.len()) });
    out.push_str(&job.told(30, "\n  "));
    let _ = writeln!(out, "all of it in {}", dest.join("migration.txt").display());
    Ok(())
}
fn built(r: &Rec, ext: &str) -> Option<PathBuf> { full(r).into_iter().map(PathBuf::from).find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))) }
/// The file of it a picture can be drawn from.
fn picture(r: &Rec) -> Option<PathBuf> { built(r, "png").or_else(|| built(r, "tga")) }
fn heard(r: &Rec) -> Option<facts::sound::Pcm> { facts::sound::wav(&std::fs::read(built(r, "wav")?).ok()?, None) }
/// What a picture is like: a sprite by what it can be used as, a texture by its surface.
fn told(r: &Rec, p: &art::Pic) -> String {
    if r.kind == "texture" { facts::look::look(p).text(&r.name) } else { art::sprite(p).map(|s| s.text(p)).unwrap_or("nothing drawn in it".into()) }
}
/// Where the textures of these assets' packs are: those afk can draw, or every picture where the files are `carried`
/// to an engine, which reads kinds afk does not.
fn textures(ix: &Index, recs: &[Rec], carried: bool) -> Cache {
    let mut c = Cache::default();
    let root: HashMap<String, PathBuf> = index::sources().into_iter().map(|s| (s.name, s.path)).collect();
    let packs: std::collections::BTreeSet<&str> = recs.iter().filter(|r| matches!(r.kind.as_str(), "model" | "material" | "anim")).map(|r| r.pack.as_str()).collect();
    for p in packs {
        // in row order: of two pictures with one name and as long a path the first is kept, the same each time
        let mut all: Vec<u32> = ix.in_pack(p).into_iter().collect();
        all.sort_unstable();
        for n in all {
            if !matches!(KINDS[(ix.row(n).bits & 15) as usize], "texture" | "ui") { continue; }
            let t = ix.rec(n);
            // its own source's pictures, which its models were measured and are drawn with
            let wanted = |p: &str| { let e = exts::ending(p); matches!(e.as_str(), "png" | "tga") || carried && exts::of(&e).is_some_and(|x| x.class == "picture") };
            for f in t.paths.iter().filter(|p| !p.starts_with(':') && wanted(p)) { if let Some(b) = root.get(&t.src) { c.add(p, b.join(f)); } }
        }
    }
    c
}
/// The file of a model its triangles can be read from.
fn surfaced(r: &Rec) -> Option<PathBuf> { built(r, "tres").or_else(|| built(r, "mat")) }
fn solid(r: &Rec, c: &Cache) -> Result<(facts::solid::Solid, Vec<Option<std::sync::Arc<art::Pic>>>), String> {
    let mut first = Err("no file of it that can be drawn".to_string());
    for f in ["prefab", "fbx", "glb", "gltf", "tscn", "obj"].iter().filter_map(|e| built(r, e)) {
        let o = facts::solid(&f, c).map(|mut s| { facts::worn::dress(&mut s, &f, &r.pack, c); let p = facts::pics(&f, &s, &r.pack, c); (s, p) });
        // the first with a picture to wear, else the first that can be read
        if o.as_ref().is_ok_and(|o| o.1.iter().any(Option::is_some)) { return o; }
        if first.is_err() { first = o; }
    }
    first
}
fn material(r: &Rec, c: &Cache) -> Result<(facts::mat::Mat, Option<std::sync::Arc<art::Pic>>), String> {
    let p = surfaced(r).ok_or("no tres or mat of it to show")?;
    let m = facts::material(&p)?;
    let t = m.base_tex.as_deref().and_then(|t| c.pic(&facts::texture_of(&p, &r.pack, t, c)?));
    Ok((m, t))
}
/// What a material is like, its settings after what its maps say.
fn felt(r: &Rec, m: &facts::mat::Mat, c: &Cache) -> String {
    let at = surfaced(r).unwrap_or_default();
    let f = facts::feel::Feel::of(m, &|t| c.pic(&facts::texture_of(&at, &r.pack, t, c)?));
    [r.facts.tags.clone(), f.text(), m.text()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("; ")
}
/// A tile for a sheet, and what is said of it.
/// `ppm`: a model's pixels a metre, when all are drawn to one scale.
fn tile(r: &Rec, c: &Cache, side: usize, ppm: Option<f32>) -> Result<(art::Pic, String), String> {
    if r.kind == "anim" {
        if let Some(t) = built(r, "fbx").and_then(|p| std::fs::read(p).ok()).and_then(|b| facts::fbx::take(&b).ok()) {
            let m = facts::motion::measure(&t).map(|m| format!("{}; {}", m.tags().join(" "), m.text())).unwrap_or("nothing moves in it".into());
            return Ok((facts::motion::strip(&t, side), m));
        }
    }
    // a screen piece made as a prefab: drawn flat
    if r.kind == "ui" {
        if let Some(Ok((q, is))) = built(r, "prefab").map(|f| facts::flat::picture(&f, c, side)) { let t = facts::flat::text(&q, &is); return Ok((q, t)); }
    }
    if matches!(r.kind.as_str(), "model" | "anim" | "vfx") {
        let o = solid(r, c);
        if let Some((s, p)) = o.as_ref().ok().filter(|o| !o.0.tris.is_empty() || r.kind != "vfx" && built(r, "prefab").is_none()) {
            let t = facts::solid::shape(s, p).map(|s| format!("{}; {}", s.tags().join(" "), s.text())).unwrap_or("nothing drawn in it".into());
            return Ok((facts::solid::draw_at(s, p, side, ppm.filter(|_| r.kind == "model")), t));
        }
        // a user interface or a particle effect: drawn flat
        if let Some(Ok((q, is))) = built(r, "prefab").map(|f| facts::flat::picture(&f, c, side)) { let t = facts::flat::text(&q, &is); return Ok((q, t)); }
        if r.kind != "vfx" { return o.map(|(s, p)| (facts::solid::draw_at(&s, &p, side, ppm), "nothing drawn in it".to_string())); }
        // an effect not laid out: the picture its particles wear, marked so, else a card that says so
        if picture(r).is_none() {
            let worn = ["prefab", "tscn"].iter().filter_map(|e| built(r, e)).find_map(|f| facts::worn_by(&f, &r.pack, c));
            return Ok(match worn {
                Some(p) => (art::marked(&p, side, "effect"), "effect: the picture its particles wear, not where they go".into()),
                None => (art::card(side, &["effect", "nothing in it", "can be drawn"]), "effect: nothing in it can be drawn".into()),
            });
        }
    }
    if r.kind == "material" {
        let (m, p) = material(r, c)?;
        return Ok((facts::solid::ball(&m, p.as_deref(), side), felt(r, &m, c)));
    }
    if r.kind == "sound" {
        let p = heard(r).ok_or("no WAV of it that can be read")?;
        let s = facts::sound::measure(&p).map(|s| s.text()).unwrap_or("too short to say".into());
        return Ok((art::wave(&p, side), s));
    }
    let p = art::load(&picture(r).ok_or("no PNG or TGA of it to show")?)?;
    let t = told(r, &p);
    Ok((p.shrunk(side), t))
}
/// Past this many tiles kept, they are all let go.
const MOST_TILES: usize = 8000;
/// What a tile is drawn from: the asset as the index has it, the size and scale it is drawn at, the program, and the
/// size and time of its files and of the pictures of its pack. None when a file cannot be looked at: drawn each time.
fn tile_key(r: &Rec, c: &Cache, side: usize, ppm: Option<f32>) -> Option<String> {
    let mut s = util::Sum::new();
    s.add(facts::godot::program().as_bytes());
    s.add(format!("\0{}\0{side}\0{:?}\0", r.line(), ppm.map(f32::to_bits)).as_bytes());
    let mut files: Vec<PathBuf> = full(r).into_iter().map(PathBuf::from).collect();
    files.extend(c.pack_pictures(&r.pack).cloned());
    for f in files { s.add(facts::godot::file_key(&f)?.as_bytes()); }
    Some(s.end())
}
/// A tile as it is kept: what is said of it, then its picture.
fn kept_tile(p: &art::Pic, t: &str) -> Vec<u8> {
    let mut b = b"afk tile\n".to_vec();
    b.extend_from_slice(&(t.len() as u32).to_le_bytes());
    b.extend_from_slice(t.as_bytes());
    b.extend_from_slice(&art::encode(p));
    b
}
fn unkept_tile(b: &[u8]) -> Option<(art::Pic, String)> {
    let b = b.strip_prefix(b"afk tile\n")?;
    let n = u32::from_le_bytes(b.get(..4)?.try_into().ok()?) as usize;
    let t = std::str::from_utf8(b.get(4..4usize.checked_add(n)?)?).ok()?.to_string();
    Some((art::decode(b.get(4 + n..)?)?, t))
}
/// Where a sheet goes: `-o`, else a new file in afk's own folder in the temp folder that nothing else has.
/// `k` sheets: `-o FILE.png` gives FILE-1.png, FILE-2.png...
fn sheet_files(a: &Args, cx: &Ctx, k: usize) -> Result<Vec<PathBuf>, String> {
    if let Some(o) = a.get("out") {
        let p = std::path::absolute(o).map_err(|e| format!("{o}: {e}"))?;
        if k == 1 { return Ok(vec![p]); }
        let (stem, ext) = (p.file_stem().unwrap_or_default().to_string_lossy().into_owned(), p.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or("png".into()));
        return Ok((1..=k).map(|i| p.with_file_name(format!("{stem}-{i}.{ext}"))).collect());
    }
    let dir = &cx.sheets;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", cx.sheet_said(dir)))?;
    sweep(dir, std::time::SystemTime::now(), cx.keep_secs);
    (0..k).map(|_| if cx.sheet_url.is_some() { fresh_random(dir) } else { fresh(dir) }).collect()
}
/// Deletes afk's own sheets in `dir` older than `keep` seconds (a day on the command line). Never fails: a sheet left behind does no harm.
fn sweep(dir: &Path, now: std::time::SystemTime, keep: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !(name.starts_with("afk-sheet-") && name.ends_with(".png")) { continue; }
        let old = e.metadata().ok().filter(|m| m.is_file()).and_then(|m| m.modified().ok()).and_then(|t| now.duration_since(t).ok()).is_some_and(|d| d.as_secs() >= keep);
        if old { let _ = std::fs::remove_file(e.path()); }
    }
}
/// A file in `dir` made new for this sheet, never one that is there.
fn fresh(dir: &Path) -> Result<PathBuf, String> {
    for n in 0..10000 {
        let f = dir.join(format!("afk-sheet-{}-{n}.png", std::process::id()));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&f) {
            Ok(_) => return Ok(f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", f.display())),
        }
    }
    Err(format!("{}: no free name for a sheet; -o FILE.png", dir.display()))
}
/// A sheet's file named by random bytes, for sheets handed out by address.
fn fresh_random(dir: &Path) -> Result<PathBuf, String> {
    for _ in 0..8 {
        let f = dir.join(format!("afk-sheet-{}.png", util::random_hex(16)?));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&f) {
            Ok(_) => return Ok(f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("a sheet: {e}")),
        }
    }
    Err("no free name for a sheet".into())
}
/// What a tile says it is called: the name, without the prefix every model of some packs has.
fn short(r: &Rec) -> String {
    let n = &r.name;
    match n.get(..3) { Some(p) if p.eq_ignore_ascii_case("sm_") || p.eq_ignore_ascii_case("sk_") => n[3..].into(), _ => n.clone() }
}
/// How big a tile's asset is: a model's longest side, a picture's pixels, a sound's length.
fn tile_size(r: &Rec) -> String {
    let f = &r.facts;
    let x = f.size.iter().fold(0f32, |m, v| m.max(*v));
    if matches!(r.kind.as_str(), "model" | "scene" | "vfx") && x > 0.0 { return format!("{}m", if x >= 10.0 { format!("{x:.0}") } else if x >= 0.1 { format!("{x:.1}") } else { format!("{x:.2}") }); }
    if f.px[0] > 0 { return format!("{}x{}", f.px[0], f.px[1]); }
    if f.ms > 0 { return format!("{:.1}s", f.ms as f32 / 1000.0); }
    String::new()
}
/// What a sheet says of each picture: nothing, its number, id and name, or all that is known.
#[derive(Clone, Copy, PartialEq)]
enum Legend { No, Names, Full }
/// One result as an agent takes it: number, id, the file a game imports.
fn path_line(i: usize, r: &Rec, to: Option<convert::To>, cx: &Ctx) -> String {
    let (p, made) = for_engine(r, to);
    format!("{}\t{:08x}\t{}{}\n", i + 1, r.id, cx.shown(&p), made.map(|m| format!("\t{m}")).unwrap_or_default())
}
/// The engine `--for` names, for pick and show.
fn engine(s: &str) -> Result<convert::To, String> {
    match convert::to(s)? { convert::To::Gltf => Err("--for godot or unity".into()), t => Ok(t) }
}
/// The file of it an engine reads as it is: that engine's own scene or prefab, then a model file it reads; for other
/// kinds a file of the same sort it reads. Of those that rank the same, the library's own copy before one inside a
/// package afk unpacked (its working copy). None when the library holds no such file.
fn read_by(r: &Rec, to: convert::To) -> Option<String> {
    let all = full(r);
    let row = |p: &str| exts::of(&exts::ending(p));
    let model = matches!(r.kind.as_str(), "model" | "scene" | "anim" | "vfx");
    let class = all.first().and_then(|p| row(p)).map(|x| x.class);
    let roots: HashMap<String, PathBuf> = index::sources().into_iter().map(|s| (s.name, s.path)).collect();
    let mut best: Option<((u8, bool, usize), &String)> = None;
    for (rel, p) in r.paths.iter().zip(&all) {
        let Some(x) = row(p).filter(|x| x.engines.contains(to.letter())) else { continue };
        let e = exts::ending(p);
        let order = to.wants().iter().position(|w| *w == e).unwrap_or(usize::MAX);
        let tier = if !model { if Some(x.class) == class { 0 } else { continue } }
            else if matches!(e.as_str(), "tscn" | "prefab" | "unity" | "uasset") { 0 }
            else if matches!(x.class, "model" | "scene" | "anim") { 1 } else { continue };
        let key = (tier, roots.get(r.at(rel).0).is_some_and(|root| unpacked(root, &r.pack)), order);
        if best.as_ref().is_none_or(|b| key < b.0) { best = Some((key, p)); }
    }
    best.map(|b| b.1.clone())
}
/// Whether a pack of a source is a package afk unpacked itself (its folder carries afk's mark): asked once a run.
fn unpacked(root: &Path, pack: &str) -> bool {
    static SEEN: std::sync::Mutex<Option<HashMap<(PathBuf, String), bool>>> = std::sync::Mutex::new(None);
    let mut m = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    *m.get_or_insert_with(HashMap::new).entry((root.to_path_buf(), pack.to_string()))
        .or_insert_with(|| root.join(facts::godot::PACKAGE).is_file() || root.join(pack).join(facts::godot::PACKAGE).is_file())
}
/// The path handed out: without an engine its best file; with one the file that engine reads, else its best file and
/// what makes one.
fn for_engine(r: &Rec, to: Option<convert::To>) -> (String, Option<String>) {
    let best = || full(r).into_iter().next().unwrap_or_default();
    let Some(to) = to else { return (best(), None) };
    match read_by(r, to) {
        Some(p) => (p, None),
        None => { let e = format!("{to:?}").to_lowercase(); (best(), Some(format!("(nothing {e} reads as it is: afk get {:08x} DEST --for {e} makes one)", r.id))) }
    }
}
/// `groups`: the tile each question starts at, and the question.
/// `say` leads the line that names the file.
/// `lines`: what is said of each picture, besides where the sheets are.
/// `cols`: rows of exactly that many, on one sheet.
fn draw(a: &Args, cx: &Ctx, ix: &Index, recs: &[Rec], groups: &[(usize, String)], say: &str, lines: Legend, cols: Option<usize>, out: &mut String) -> Result<(), String> {
    let (cell, pages) = match cols { Some(k) => art::rows(recs.len(), groups, cell(a)?, k), None => art::plan(recs.len(), groups, cell(a)?) };
    // to scale: one size of metre for every model, big enough for the largest and for a person
    let ppm = if a.on("to-scale") {
        let sizes: Vec<[f32; 3]> = recs.iter().filter(|r| r.kind == "model").map(|r| r.facts.size).chain(std::iter::once(PERSON)).collect();
        facts::solid::scale_for(&sizes, cell * 2)
    } else { None };
    let back = art::back(a.get("on").unwrap_or("auto"))?;
    let files = sheet_files(a, cx, pages.len())?;
    let mut c = textures(ix, recs, false);
    c.keep_small(cx.cache.join("pictures"));
    let mut got: Vec<(Option<art::Pic>, String)> = recs.iter().map(|_| (None, String::new())).collect();
    // reading large pictures takes memory, so only a few at a time
    let tiles_at = cx.cache.join("tiles");
    util::par(recs, util::threads().min(8), |r: &Rec| {
        let file = tile_key(r, &c, cell * 2, ppm).map(|k| tiles_at.join(format!("{:08x}-{k}", r.id)));
        if let Some(g) = file.as_ref().and_then(|f| std::fs::read(f).ok()).and_then(|b| unkept_tile(&b)) { return (Some(g.0), g.1); }
        let o = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| tile(r, &c, cell * 2, ppm))).unwrap_or(Err("reader failed".into()));
        match o {
            Ok((p, t)) => {
                if let Some(f) = &file { facts::godot::keep(&tiles_at, f, &kept_tile(&p, &t), MOST_TILES); }
                (Some(p), t)
            }
            Err(e) => (None, e),
        }
    }, |i, g| got[i] = g);
    let mut tiles = Vec::new();
    for (i, (r, (p, t))) in recs.iter().zip(got).enumerate() {
        if lines == Legend::No {}
        // the results above already said the rest
        else if lines == Legend::Names { let _ = writeln!(out, "{:>3}  {:08x}  {}", i + 1, r.id, r.name); }
        else if a.on("brief") { let _ = writeln!(out, "{:>3}  {:08x}  {}  {}", i + 1, r.id, r.name, t.split(", ").filter(|s| !s.starts_with("drawn")).chain(scene_only(r).then_some("engine scene only")).collect::<Vec<_>>().join(", ")); }
        else { let _ = writeln!(out, "{:>3}  {}\n       {t}", i + 1, line(r, brief(a))); }
        if lines == Legend::Full { if let Some(w) = ix.is_of(r) { let _ = writeln!(out, "       {}: {}", w.head(), w.short()); } }
        tiles.push(art::Tile { name: short(r), size: tile_size(r), pic: p });
    }
    // a person beside the first model of each sheet, for its size
    if let Some(k) = ppm {
        for p in &pages { if let Some(t) = (p.start..p.end).find(|i| recs[*i].kind == "model" && tiles[*i].pic.is_some()) { if let Some(pic) = tiles[t].pic.as_mut() { facts::solid::person(pic, k); } } }
    }
    // every one is on a sheet, and each sheet says which numbers it holds
    seen_log(cx, recs);
    // where the sheets are leads the output, so a reader that keeps only the first lines still has it
    let mut head = String::new();
    for (p, file) in pages.iter().zip(&files) {
        std::fs::write(file, art::encode(&art::sheet(&tiles[p.start..p.end], &p.groups, cell, p.cols, p.start + 1, &back))).map_err(|e| format!("{}: {e}", cx.sheet_said(file)))?;
        cx.drew.borrow_mut().push(file.clone());
        if pages.len() > 1 { let _ = writeln!(head, "{say} {}  {}-{}", cx.sheet_said(file), p.start + 1, p.end); } else { let _ = writeln!(head, "{say} {}", cx.sheet_said(file)); }
    }
    if pages.len() > 1 { let _ = writeln!(head, "{} pictures on {} sheets", recs.len(), pages.len()); }
    out.insert_str(0, &head);
    Ok(())
}
fn now_secs() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }
/// What a sheet drew, one line each, so `pick` can tell what was on a recent sheet. Never fails a sheet.
fn seen_log(cx: &Ctx, recs: &[Rec]) {
    let t = now_secs();
    let buf: String = recs.iter().map(|r| format!("{t}\t{:08x}\t{}\n", r.id, r.pack.replace(['\t', '\n'], " "))).collect();
    let f = &cx.seen;
    if let Some(d) = f.parent().filter(|d| !d.as_os_str().is_empty()) { let _ = std::fs::create_dir_all(d); }
    let _ = (|| -> std::io::Result<()> {
        use std::io::Write;
        std::fs::OpenOptions::new().create(true).append(true).open(f)?.write_all(buf.as_bytes())?;
        // past 40k lines (about a megabyte) keep the last 20k
        if std::fs::metadata(f)?.len() > 1_000_000 {
            let text = std::fs::read_to_string(f)?;
            let n = text.lines().count();
            if n > 40_000 {
                let keep: String = text.lines().skip(n - 20_000).map(|l| format!("{l}\n")).collect();
                util::write_atomic(f, keep.as_bytes())?;
            }
        }
        Ok(())
    })();
}
/// The last time each id was drawn within the window, and the pack it showed then.
fn seen_recent(cx: &Ctx) -> HashMap<String, (u64, String)> {
    let hours = cx.seen_hours;
    let now = now_secs();
    let mut m: HashMap<String, (u64, String)> = HashMap::new();
    for l in std::fs::read_to_string(&cx.seen).unwrap_or_default().lines() {
        let mut c = l.splitn(3, '\t');
        let (Some(t), Some(id), Some(pack)) = (c.next().and_then(|t| t.parse::<u64>().ok()), c.next(), c.next()) else { continue };
        if (now.saturating_sub(t) as f64) >= hours * 3600.0 { continue; }
        if m.get(id).is_none_or(|o| o.0 <= t) { m.insert(id.into(), (t, pack.into())); }
    }
    m
}
/// `afk pick ROLE=ID...`: the answer, saying what was on no recent sheet.
/// The sets a look is judged in, where a piece from another pack stands out: the kinds in each, and how many pieces of
/// one pack make it the set's. What stands in the world is one set; what lies on the screen over it is another.
const SETS: [(&[&str], usize); 2] = [(&["model", "scene", "vfx"], 3), (&["ui"], 2)];
/// Words of a screen piece's role that say only that it is one.
const SCREEN: [&str; 4] = ["ui", "hud", "icon", "sprite"];
/// Each piece of a set from another pack than most, when the set's pack has its own of that name: which, to look at.
/// A set's pack is the one most of its pieces come from, when it holds at least half of them and enough.
fn odd_ones(ix: &Index, picked: &[(String, Rec)]) -> Vec<String> {
    let groups = search::groups();
    let mut out = Vec::new();
    for (kinds, least) in SETS {
        let set: Vec<&(String, Rec)> = picked.iter().filter(|(_, r)| kinds.contains(&r.kind.as_str())).collect();
        let mut count: HashMap<&str, usize> = HashMap::new();
        for (_, r) in &set { *count.entry(r.pack.as_str()).or_default() += 1; }
        let Some((main, n)) = count.into_iter().max_by_key(|x| (x.1, std::cmp::Reverse(x.0))) else { continue };
        if n < least || n * 2 < set.len() { continue; }
        for (role, r) in set.iter().filter(|(_, r)| r.pack != main) {
            let ws: Vec<String> = util::words(role).into_iter().map(|w| singular(&w)).filter(|w| !words::STOP.contains(&w.as_str()) && !(r.kind == "ui" && SCREEN.contains(&w.as_str()))).collect();
            // every word of the role, or failing that its last (a wall sconce is a sconce)
            let mut own: Vec<(bool, u32)> = Vec::new();
            for ask in [ws.clone(), ws.last().cloned().into_iter().collect()] {
                if ask.is_empty() || !own.is_empty() { continue; }
                let held: Vec<search::Held> = ask.iter().map(|w| ix.held_by(w, &groups, false)).collect();
                for (&row, &named) in &held[0].rows {
                    if ix.head(row).3 != main || KINDS[(ix.row(row).bits & 15) as usize] != r.kind || !held[1..].iter().all(|h| h.rows.contains_key(&row)) { continue; }
                    own.push((!named, row));
                }
            }
            own.sort();
            let mut designs = std::collections::HashSet::new();
            let ids: Vec<String> = own.iter().filter(|x| designs.insert(ix.row(x.1).design)).take(3).map(|x| format!("{} {}", ix.rec(x.1).name, format_args!("{:08x}", ix.rec(x.1).id))).collect();
            if !ids.is_empty() { out.push(format!("odd one out: {role} is from {}, the rest from {main}, which has its own: {} (afk sheet ID to look)", r.pack, ids.join(", "))); }
        }
    }
    out
}
/// A model that moves like a person: rigged, and humanoid, of a person's size, or named or filed as a character.
fn is_character(r: &Rec) -> bool {
    let tags: Vec<&str> = r.facts.tags.split(' ').collect();
    r.kind == "model" && tags.contains(&"rigged") && (tags.contains(&"humanoid") || tags.contains(&"person-sized") || r.sort() == Some("character"))
}
/// What a picked set lacks that a scene needs (`words::SET_NEEDS`): animation for a character, a sound for models,
/// music; a role answered none for it counts. One line, naming the library's best humanoid walk and idle set.
fn lacking(ix: &Index, picked: &[(String, Rec)], nones: &[String]) -> Option<String> {
    let covers = |need: &str, role: &str| words::SET_NEEDS.iter().find(|x| x.0 == need).is_some_and(|x| util::words(role).iter().any(|w| x.1.contains(&singular(w).as_str()) || x.1.contains(&w.as_str())));
    let said = |need: &str| nones.iter().any(|r| covers(need, r)) || picked.iter().any(|(role, _)| covers(need, role));
    let music = |r: &Rec| r.kind == "sound" && r.paths.iter().chain(std::iter::once(&r.name)).any(|p| util::words(p).iter().any(|w| words::MUSIC.contains(&w.as_str())));
    let mut lack: Vec<String> = Vec::new();
    if picked.iter().any(|(_, r)| is_character(r)) && !picked.iter().any(|(_, r)| r.kind == "anim") && !said("animation") {
        lack.push(match locomotion(ix) { Some(p) => format!("animation (humanoid walk and idle: afk find \"walk, idle\" -k anim -p {p})"), None => "animation".into() });
    }
    if picked.iter().any(|(_, r)| SETS[0].0.contains(&r.kind.as_str())) && !picked.iter().any(|(_, r)| r.kind == "sound") && !said("sound") { lack.push("sound".into()); }
    if !picked.iter().any(|(role, r)| music(r) || covers("music", role) && r.kind == "sound") && !nones.iter().any(|r| covers("music", r)) { lack.push("music".into()); }
    (!lack.is_empty()).then(|| format!("nothing picked for: {} (add them, or ROLE=none when the scene needs none)", lack.join(", ")))
}
/// The pack with the most humanoid animations of each of the first moves (`words::LOCOMOTION`), counting the fewer.
fn locomotion(ix: &Index) -> Option<String> {
    let groups = search::groups();
    let mut count: HashMap<String, [usize; 2]> = HashMap::new();
    for (k, w) in words::LOCOMOTION.iter().enumerate() {
        for (&r, &named) in &ix.held_by(w, &groups, true).rows {
            let bits = ix.row(r).bits;
            // flag 21 on a clip: not known to move a person
            if !named || KINDS[(bits & 15) as usize] != "anim" || bits >> 21 & 1 != 0 { continue; }
            count.entry(ix.head(r).3).or_default()[k] += 1;
        }
    }
    count.into_iter().filter(|x| x.1.iter().all(|n| *n > 0)).max_by_key(|x| (x.1[0].min(x.1[1]), std::cmp::Reverse(x.0.clone()))).map(|x| x.0)
}
fn pick_words(a: &Args, cx: &Ctx, out: &mut String) -> Result<i32, String> {
    let ix = cx.index()?;
    let seen = seen_recent(cx);
    let (mut bad, mut picks): (Vec<String>, Vec<(String, Rec)>) = (Vec::new(), Vec::new());
    let mut nones: Vec<String> = Vec::new();
    // a shell that does not split a variable hands every pair over as one word: split it here
    let words: Vec<String> = a.words.iter().flat_map(|w| if w.contains(char::is_whitespace) && w.split_whitespace().all(|t| t.contains('=')) { w.split_whitespace().map(String::from).collect() } else { vec![w.clone()] }).collect();
    for w in &words {
        let (role, name) = match w.split_once('=') { Some((r, n)) if !r.is_empty() && !n.is_empty() && !r.contains(char::is_whitespace) => (r.to_string(), n), _ => ("-".to_string(), w.as_str()) };
        // a role nothing fits is answered "none" and said so
        if name.eq_ignore_ascii_case("none") && role != "-" { nones.push(role); continue; }
        match named(a, &ix, name) { Ok(r) => picks.push((role, ix.rec(r))), Err(e) => bad.push(format!("{w}: {e}")) }
    }
    if !bad.is_empty() { for e in bad { cx.say(&format!("afk: {e}\n")); } return Ok(1); }
    let mut picked = Vec::new();
    let mut unseen: Vec<&Rec> = Vec::new();
    for (role, r) in &picks {
        let id = format!("{:08x}", r.id);
        let pictured = PICTURED.contains(&r.kind.as_str()) || (r.kind == "scene" && !scene_only(r));
        let at = seen.get(&id);
        if pictured && at.is_none() && !unseen.iter().any(|u| u.id == r.id) { unseen.push(r); }
        let mut r = r.clone();
        if let Some((_, pack)) = at { r.pack = pack.clone(); r = own_first(r); }
        let r = asked(a, r);
        picked.push((role.clone(), r));
    }
    // picked without being looked at: said, and the set's sheet shows them
    if !unseen.is_empty() { cx.say(&format!("not on a recent sheet: {}; look at them on the set's sheet\n", unseen.iter().map(|r| format!("{:08x} {}", r.id, r.name)).collect::<Vec<_>>().join(", "))); }
    let to = a.get("for").map(engine).transpose()?;
    if a.on("json") {
        let v: Vec<String> = picked.iter().map(|(role, r)| { let (p, made) = for_engine(r, to); format!("{{\"role\":{},\"id\":\"{:08x}\",\"kind\":{},\"pack\":{},\"path\":{}{}}}", json_str(role), r.id, json_str(&r.kind), json_str(&r.pack), json_str(&cx.shown(&p)), if to.is_some() { format!(",\"as_is\":{}", made.is_none()) } else { String::new() }) })
            .chain(nones.iter().map(|role| format!("{{\"role\":{},\"id\":null}}", json_str(role)))).collect();
        let _ = writeln!(out, "[{}]", v.join(","));
    } else {
        for (role, r) in &picked { let (p, made) = for_engine(r, to); let _ = writeln!(out, "{role}\t{:08x}\t{}\t{}\t{}{}", r.id, r.kind, r.pack, cx.shown(&p), made.map(|m| format!("\t{m}")).unwrap_or_default()); }
        for role in &nones { let _ = writeln!(out, "{role}\tnone"); }
    }
    if let Some(name) = a.get("save") {
        if !notes::set_ok(name) { return Err(format!("--save {name}: a set's name is letters, digits, - and _, at most 60")); }
        let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let role = |r: &str| notes::role_ok(r).ok_or(format!("--save: {r} is not a role a set can hold (pick ROLE=ID)"));
        let mut roles = Vec::new();
        for (r, rec) in &picked { if r == "-" { return Err("--save needs ROLE=ID for each pick".into()); } roles.push(notes::Role { role: role(r)?, id: Some(format!("{:08x}", rec.id)), none: false, by: cx.by.clone(), when, note: String::new() }); }
        for r in &nones { roles.push(notes::Role { role: role(r)?, id: None, none: true, by: cx.by.clone(), when, note: String::new() }); }
        for r in roles { notes::put_role(&cx.home, name, r)?; }
        cx.say(&format!("saved in set {name}: afk set {name}\n"));
    }
    if !a.on("json") {
        for l in odd_ones(&ix, &picked) { cx.say(&format!("{l}\n")); }
        if let Some(l) = lacking(&ix, &picked, &nones) { cx.say(&format!("{l}\n")); }
    }
    let mut uniq = std::collections::HashSet::new();
    let recs: Vec<Rec> = picked.iter().filter(|(_, r)| uniq.insert(r.id)).map(|(_, r)| r.clone()).collect();
    if recs.iter().any(|r| PICTURED.contains(&r.kind.as_str()) || r.kind == "scene") {
        let mut s = String::new();
        draw(a, cx, &ix, &recs, &[], "sheet:", Legend::No, None, &mut s)?;
        cx.say(&s);
    }
    Ok(0)
}
/// A sheet of these, a question to a row or more: the same asset only once, from `--from`, as many as fit.
const MOST_SHEETS: usize = 4;
fn sheet_of(a: &Args, cx: &Ctx, ix: &Index, asked_for: Vec<(Option<String>, Vec<u32>)>, say: &str, lines: Legend, out: &mut String) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    let labelled = asked_for.len() > 1;
    let mut flat: Vec<(usize, u32)> = Vec::new();
    for (g, (_, v)) in asked_for.iter().enumerate() { flat.extend(v.iter().filter(|r| seen.insert(**r)).map(|r| (g, *r))); }
    let flat: Vec<(usize, u32)> = flat.into_iter().skip(from(a)?).collect();
    let mut groups: Vec<(usize, String)> = Vec::new();
    for (i, (g, _)) in flat.iter().enumerate() {
        if labelled && (i == 0 || flat[i - 1].0 != *g) { groups.push((i, asked_for[*g].0.clone().unwrap_or("these".into()))); }
    }
    // a whole pack is shown a few sheets at a time
    let pages = art::plan(flat.len(), &groups, cell(a)?).1;
    let fit = pages.get(MOST_SHEETS - 1).map(|p| p.end).unwrap_or(flat.len());
    groups.retain(|g| g.0 < fit);
    let left = flat.len().saturating_sub(fit);
    let recs: Vec<Rec> = flat.iter().take(fit).map(|(_, r)| asked(a, ix.rec(*r))).collect();
    if recs.is_empty() { return Err("nothing to show".into()); }
    if left > 0 { let _ = writeln!(out, "{left} more than fit on {MOST_SHEETS} sheets: --from {} for the next", from(a)? + fit + 1); }
    draw(a, cx, ix, &recs, &groups, say, lines, None, out)
}
/// A person's width, height and depth, drawn beside models to scale.
const PERSON: [f32; 3] = [0.5, 1.8, 0.3];
/// The kinds a describer is shown a picture of.
const PICTURED: [&str; 5] = ["model", "ui", "vfx", "texture", "material"];
fn describe_cmd(a: &Args, cx: &Ctx, out: &mut String) -> Result<i32, String> {
    let by = a.get("by").unwrap_or("default");
    match a.words.first().map(|s| s.as_str()).unwrap_or("help") {
        "help" => out.push_str(describe::HELP),
        "todo" => { describe::check(by)?; todo(a, cx, by, out)?; }
        "add" => {
            describe::check(by)?;
            let t = add_text(a)?;
            let ix = cx.index()?;
            return describe_add(&ix, by, &t, out);
        }
        o => return Err(format!("no describe {o}: describe todo, add or help")),
    }
    Ok(0)
}
/// The text `describe add` was given: its file, or standard input for `-`.
fn add_text(a: &Args) -> Result<String, String> {
    let src = a.words.get(1).ok_or("usage: afk describe add FILE.tsv|- --by NAME")?;
    let t = if src == "-" { let mut b = Vec::new(); std::io::Read::read_to_end(&mut std::io::stdin(), &mut b).map_err(|e| e.to_string())?; b } else { std::fs::read(src).map_err(|e| format!("{src}: {e}"))? };
    Ok(String::from_utf8_lossy(&t).into_owned())
}
/// Keeps a describer's words, a line an asset: what `describe add` does here and `POST /words/NAME` on a server.
/// 0 when every line was kept, 1 when a bad line was skipped.
pub fn describe_add(ix: &Index, by: &str, t: &str, out: &mut String) -> Result<i32, String> {
    describe::check(by)?;
    let _held = describe::lock(by)?;
    let mut all = describe::read(&String::from_utf8_lossy(&std::fs::read(describe::file(by)).unwrap_or_default()));
    let (mut stored, mut bad) = (0, 0);
    for (n, l) in t.lines().enumerate() {
        if l.trim().is_empty() { continue; }
        let why = match l.split_once('\t') {
            None => Err("no tab between the id and the words".to_string()),
            Some((id, w)) => match describe::hex(id.trim()) {
                None => Err(format!("{}: not an id (eight hex digits)", art::cut(id.trim(), 20))),
                Some(x) if ix.by_id(&format!("{x:08x}")).is_empty() => Err(format!("no asset {}", id.trim())),
                Some(_) if describe::tidy(w).is_empty() => Err("no words".to_string()),
                Some(x) => Ok((now(ix, x), describe::tidy(w))),
            },
        };
        match why {
            Ok((x, w)) => { all.insert(x, w); stored += 1; }
            Err(e) => { bad += 1; if bad <= 10 { let _ = writeln!(out, "line {}: {e}; skipped", n + 1); } }
        }
    }
    if stored > 0 { describe::save(ix, by, &all)?; }
    let _ = writeln!(out, "stored {stored} by {by} ({} in all){}", all.len(), if bad > 0 { format!(", {bad} bad lines skipped{}", if bad > 10 { " (the first 10 shown)" } else { "" }) } else { String::new() });
    Ok(if bad > 0 { 1 } else { 0 })
}
/// The next assets with no words by `by`, one a design, by pack and name: a sheet of those with a picture, a line each.
fn todo(a: &Args, cx: &Ctx, by: &str, out: &mut String) -> Result<(), String> {
    let ix = cx.index()?;
    let said = describe::open(&ix, by)?;
    let k = kind(a)?.and_then(|k| KINDS.iter().position(|x| *x == k)).map(|k| k as u32);
    let pack = in_packs(a, &ix)?.map(|x| x.0);
    let n: usize = a.get("n").map(|s| s.parse().ok().filter(|n| *n > 0).ok_or(format!("-n {s}: a number from 1"))).transpose()?.unwrap_or(36);
    // the words of one of a design stand for all of it; a design left is shown by its first in pack and name order
    let mut left: HashMap<u32, Vec<u32>> = HashMap::new();
    for r in 0..ix.n as u32 {
        let row = ix.row(r);
        if k.is_some_and(|k| row.bits & 15 != k) || pack.as_ref().is_some_and(|p| !p.contains(&r)) || said.as_ref().is_some_and(|s| s.of_row(r).is_some()) { continue; }
        left.entry(row.design).or_default().push(r);
    }
    let mut main: Vec<(String, String, u32, Rec)> = left.into_values().filter_map(|v| {
        v.into_iter().map(|r| { let x = ix.rec(r); (x.pack.clone(), x.name.clone(), r, x) }).min_by(|a, b| (&a.0, &a.1, a.2).cmp(&(&b.0, &b.1, b.2)))
    }).collect();
    main.sort_by(|a, b| (&a.0, &a.1, a.2).cmp(&(&b.0, &b.1, b.2)));
    let picked: Vec<Rec> = main.into_iter().skip(from(a)?).take(n).map(|x| x.3).collect();
    if picked.is_empty() { out.push_str("done\n"); return Ok(()); }
    let (seen, blind): (Vec<Rec>, Vec<Rec>) = picked.into_iter().partition(|r| PICTURED.contains(&r.kind.as_str()));
    if !seen.is_empty() { draw(a, cx, &ix, &seen, &[], "sheet:", Legend::No, None, out)?; }
    for (i, r) in seen.iter().chain(&blind).enumerate() {
        let facts = measured(r, false, ALL);
        let _ = writeln!(out, "{}\t{:08x}\t{}\t{}\t{}\t{}{}", i + 1, r.id, r.name, r.kind, r.pack, facts.trim_start(), if i >= seen.len() { " (no picture)" } else { "" });
    }
    Ok(())
}
/// How many `--from` skips.
fn from(a: &Args) -> Result<usize, String> { Ok(a.get("from").map(|s| s.parse::<usize>().ok().filter(|n| *n > 0).ok_or("--from takes a number from 1")).transpose()?.unwrap_or(1) - 1) }
fn cell(a: &Args) -> Result<usize, String> { Ok(a.get("cell").map(|c| c.parse().ok().filter(|c| (48..=512).contains(c)).ok_or("--cell takes 48 to 512")).transpose()?.unwrap_or(160)) }
fn sheet(a: &Args, cx: &Ctx, out: &mut String) -> Result<(), String> {
    let ix = cx.index()?;
    let mut f = filter(a, cx, &ix)?;
    if f.kind.is_none() { f.kind = Some("ui".into()); }
    let n: usize = a.get("n").map(|s| s.parse().map_err(|_| format!("-n {s}: a number"))).transpose()?.unwrap_or(12);
    // a question to a group; ids one after another are one group
    let mut groups: Vec<(Option<String>, Vec<u32>)> = Vec::new();
    for w in &questions(&a.words) {
        let id = if w.len() == 8 && w.bytes().all(|b| b.is_ascii_hexdigit()) { ix.by_id(w) } else { vec![] };
        if !id.is_empty() {
            match groups.last_mut() { Some((None, v)) => v.extend(id), _ => groups.push((None, id)) }
            continue;
        }
        let mut r = ix.find(w, &f, n);
        // sprites are meant, unless none is it and something else is
        if !a.on("kind") && r.verdict != "strong" {
            let o = ix.find(w, &Filter { kind: None, ..filter(a, cx, &ix)? }, n);
            if r.hits.is_empty() || o.verdict == "strong" { r = o; }
        }
        if matches!(r.verdict, "none" | "near" | "fair") { let _ = writeln!(out, "nothing has every word of {w}; showing the closest"); }
        groups.push((Some(w.clone()), r.hits.iter().map(|h| h.rec).collect()));
    }
    if a.words.is_empty() {
        let k = KINDS.iter().position(|x| Some(*x) == f.kind.as_deref()).unwrap_or(0) as u32;
        let mut v: Vec<u32> = f.pack.iter().flatten().copied().filter(|r| search::keep(&ix.row(*r), &f, Some(k)) && !f.hide.contains(r) && f.with.as_ref().is_none_or(|w| w.contains(r))).collect();
        // folder by folder, so a page holds things that belong together
        v.sort_by_cached_key(|r| ix.rec(*r).paths.first().cloned());
        let mut seen = std::collections::HashSet::new();
        if !a.on("variants") { v.retain(|r| seen.insert(ix.row(*r).design)); }
        groups = vec![(None, v)];
    } else if a.on("variants") {
        for (_, rows) in groups.iter_mut() {
            let want: Vec<(u32, String)> = rows.iter().map(|r| (ix.row(*r).design, ix.rec(*r).pack)).collect();
            let mut all = Vec::new();
            for (d, pack) in want { let mut v: Vec<u32> = ix.in_pack(&pack).into_iter().filter(|r| ix.row(*r).design == d).collect(); v.sort(); all.extend(v); }
            *rows = all;
        }
    }
    sheet_of(a, cx, &ix, groups, "sheet:", Legend::Full, out)
}
fn add(a: &Args, out: &mut String) -> Result<(), String> {
    let p = std::fs::canonicalize(&a.words[0]).map_err(|e| format!("{}: {e}", a.words[0]))?;
    if p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("unitypackage")) { return add_packages(a, out); }
    if !p.is_dir() { return Err(format!("{} is not a folder", p.display())); }
    let name = a.get("name").map(|s| s.to_string()).unwrap_or_else(|| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "root".into()));
    if name.contains(['\t', '\n', '/']) { return Err("a name cannot hold a tab or a slash".into()); }
    let mut s = index::sources();
    if let Some(o) = s.iter().find(|o| o.name == name && o.path != p) { return Err(format!("{name} is already {}; pass --name", o.path.display())); }
    s.retain(|o| o.path != p);
    s.push(Source { name: name.clone(), game: a.on("game"), path: p.clone() });
    index::save_sources(&s).map_err(|e| e.to_string())?;
    let _ = writeln!(out, "added {name}: {}; now run afk index", p.display());
    Ok(())
}

/// Packages unpacked into a folder of afk's own, one pack a folder. What other packs have too is kept once on disk.
fn add_packages(a: &Args, out: &mut String) -> Result<(), String> {
    if a.words.len() > 1 && a.on("name") { return Err("--name names one package".into()); }
    let into = a.get("into").map(PathBuf::from).unwrap_or(home().join("packs"));
    std::fs::create_dir_all(&into).map_err(|e| format!("{}: {e}", into.display()))?;
    let into = std::fs::canonicalize(&into).map_err(|e| e.to_string())?;
    let mut s = index::sources();
    let known = s.iter().any(|o| into.starts_with(&o.path));
    let name = into.file_name().map_or("packs".into(), |n| n.to_string_lossy().into_owned());
    if !known && s.iter().any(|o| o.name == name) { return Err(format!("a source is called {name} already; pass another --into")); }
    let mut bad = 0;
    for w in &a.words {
        let pack = project::file(a.get("name").map(String::from).unwrap_or_else(|| Path::new(w).file_stem().unwrap_or_default().to_string_lossy().into_owned()).trim_start_matches('.'));
        match migrate::keep(Path::new(w), &into, &pack, a.on("force")) {
            Ok((n, shared)) => { let _ = writeln!(out, "{pack}: {n} files{}", if shared > 0 { format!(", {shared} of them shared with other packs") } else { String::new() }); }
            Err(e) => { bad += 1; let _ = writeln!(out, "{pack}: {e}"); }
        }
    }
    if bad == a.words.len() { return Err(std::mem::take(out).trim_end().into()); }
    if !known {
        s.push(Source { name: name.clone(), game: false, path: into.clone() });
        index::save_sources(&s).map_err(|e| e.to_string())?;
    }
    let _ = writeln!(out, "kept in {}; now run afk index", into.display());
    Ok(())
}

fn range(s: &str) -> Result<(f32, f32), String> {
    let bad = || format!("size {s}: write 8..14, 8.. or ..14");
    let n = |t: &str, d: f32| if t.is_empty() { Ok(d) } else { t.trim_end_matches('m').parse().map_err(|_| bad()) };
    let (x, y) = s.split_once("..").ok_or_else(bad)?;
    Ok((n(x, 0.0)?, n(y, f32::MAX)?))
}
fn one_kind(k: &str) -> Result<String, String> {
    let k = match k.trim().trim_end_matches('s') { "audio" => "sound", "animation" => "anim", "sprite" | "icon" | "ui" => "ui", k => k }.to_string();
    if KINDS.contains(&k.as_str()) { Ok(k) } else { Err(format!("no kind {k}; kinds are {}", KINDS.join(" "))) }
}
fn kind(a: &Args) -> Result<Option<String>, String> {
    match a.get("kind") { Some(k) if !k.contains(',') => one_kind(k).map(Some), _ => Ok(None) }
}
/// `-k sound,anim`: any of these kinds, as a set of kind bits (0 for any kind)
fn kinds(a: &Args) -> Result<u32, String> {
    let Some(k) = a.get("kind").filter(|k| k.contains(',')) else { return Ok(0) };
    k.split(',').filter(|x| !x.trim().is_empty()).try_fold(0u32, |m, x| { let k = one_kind(x)?; Ok(m | 1 << KINDS.iter().position(|y| *y == k).unwrap_or(0)) })
}
fn filter(a: &Args, cx: &Ctx, ix: &Index) -> Result<Filter, String> {
    let mut f = Filter { kind: kind(a)?, kinds: kinds(a)?, collider: a.on("collider"), in_game: a.on("in-game"), plain: a.on("plain"), no_words: a.on("no-words"), pack: in_packs(a, ix)?.map(|x| x.0), near: near(a)?, ..Default::default() };
    if let Some(w) = a.get("with") {
        let l = kin::labels(w);
        if l.is_empty() { return Err(format!("--with {w}: broken, parts, states, or one of {}", kin::known())); }
        f.with = Some(ix.with(&l));
    }
    if let Some(s) = a.get("size") { f.size = Some(range(s)?); }
    if let Some(t) = a.get("tris") { f.tris = Some(t.parse().map_err(|_| format!("tris {t}: a number"))?); }
    if !a.on("all") { for id in &cx.rejected { f.hide.extend(ix.by_id(id)); } }
    // what a person hid is out of every search; what they called a thing or tagged it with is a name of it
    let n = notes::Notes::read(&cx.home);
    for id in &n.hidden { f.hide.extend(ix.by_id(id)); }
    let mut mine: BTreeMap<&String, Vec<String>> = BTreeMap::new();
    for (id, v) in n.tags.iter().map(|(k, v)| (k, v.join(" "))).chain(n.called.iter().map(|(k, v)| (k, v.clone()))) { mine.entry(id).or_default().extend(util::words(&v).iter().map(|w| singular(w))); }
    for (id, ws) in mine { for r in ix.by_id(id) { f.mine.push((r, ws.clone())); } }
    Ok(f)
}

/// The packs `--near` names (0), the packs that go with each (1) and the other packs of their style (`search::SAME`).
fn near(a: &Args) -> Result<Option<HashMap<String, u8>>, String> {
    let Some(v) = a.get("near") else { return Ok(None) };
    let t = pack_table();
    let names: Vec<&str> = v.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    if names.is_empty() { return Err("--near PACK: a pack's full name, several between commas".into()); }
    for n in &names {
        if t.iter().any(|p| p[0] == *n) { continue; }
        // the closest names: most words shared, then the longest start shared
        let want: Vec<String> = util::words(n);
        let mut c: Vec<(usize, usize, &str)> = t.iter().map(|p| {
            let have = util::words(&p[0]);
            (want.iter().filter(|w| have.contains(w)).count(), p[0].bytes().zip(n.bytes()).take_while(|(x, y)| x.eq_ignore_ascii_case(y)).count(), p[0].as_str())
        }).filter(|x| x.0 + x.1 > 0).collect();
        c.sort_by(|x, y| y.0.cmp(&x.0).then(y.1.cmp(&x.1)).then(x.2.cmp(y.2)));
        return Err(format!("--near {n}: no pack is called that{}", if c.is_empty() { "; afk packs lists them".into() } else { format!("; closest: {}", c.iter().take(3).map(|x| x.2).collect::<Vec<_>>().join(", ")) }));
    }
    let mut m: HashMap<String, u8> = names.iter().map(|n| (n.to_string(), 0)).collect();
    if let Some(s) = style::Styles::open() {
        for n in &names { for o in s.near(n, 8, &names) { m.entry(o).or_insert(1); } }
        for n in &names { for o in s.same(n) { m.entry(o).or_insert(search::SAME); } }
    }
    Ok(Some(m))
}
/// What `-p` lets through, and the packs that is: one named in full is that one alone.
fn in_packs(a: &Args, ix: &Index) -> Result<Option<(std::collections::HashSet<u32>, Vec<String>)>, String> {
    let Some(p) = a.get("pack") else { return Ok(None) };
    let t = pack_table();
    if t.iter().any(|x| x[0] == p) { return Ok(Some((ix.of_pack(p), vec![p.to_string()]))); }
    let want: Vec<String> = util::words(p).iter().map(|w| singular(w)).collect();
    let v: Vec<String> = t.into_iter().filter(|x| { let have: Vec<String> = util::words(&x[0]).into_iter().chain(util::words(&x[2])).map(|w| singular(&w)).collect(); want.iter().all(|w| have.contains(w)) }).map(|x| x[0].clone()).collect();
    if v.is_empty() { return Err(no_pack(&[p.to_string()])); }
    Ok(Some((ix.in_pack(p), v)))
}
/// What to say when no pack has the words, and which have some of them.
fn no_pack(words: &[String]) -> String {
    let mut near: Vec<String> = words.iter().flat_map(|w| util::words(w)).flat_map(|w| matching(&[w])).map(|p| p[0].clone()).collect();
    near.sort();
    near.dedup();
    let more = near.len().saturating_sub(8);
    near.truncate(8);
    format!("no pack's name or label has: {}{}", words.join(" "), if near.is_empty() { "; afk packs lists them all".into() } else { format!("; some of it: {}{}", near.join(", "), if more > 0 { format!(" and {more} more") } else { String::new() }) })
}
/// Questions split at commas: `"tent, campfire"` is two.
fn questions(v: &[String]) -> Vec<String> { v.iter().flat_map(|w| w.split(',')).map(|q| q.trim().to_string()).filter(|q| !q.is_empty()).collect() }
fn none_of(ix: &Index, kind: &str) -> bool { (0..ix.n as u32).all(|r| KINDS[(ix.row(r).bits & 15) as usize] != kind) }
fn find(a: &Args, cx: &Ctx, out: &mut String) -> Result<i32, String> {
    let ix = cx.index()?;
    let f = filter(a, cx, &ix)?;
    let n: usize = a.get("n").map(|s| s.parse().map_err(|_| format!("-n {s}: a number"))).transpose()?.unwrap_or(5);
    // quoted parts are separate questions; a bare `find guard tower` is one
    let split = a.words.iter().any(|w| w.contains(' ')) || a.words.len() == 1;
    let qs: Vec<String> = if a.words.is_empty() { vec![String::new()] } else { questions(&if split { a.words.clone() } else { vec![a.words.join(" ")] }) };
    let mut any = false;
    // a question whose words only packs have may be a theme
    let mut theme: Option<String> = None;
    if a.on("json") && a.on("sheet") { return Err("--json or --sheet, not both".into()); }
    // what each question found, for a sheet
    let mut picked: Vec<(Option<String>, Vec<u32>)> = Vec::new();
    if a.on("json") { out.push('['); }
    // which packs the words meant, unless it is the one named
    else if let Some((_, v)) = in_packs(a, &ix)?.filter(|x| x.1.len() != 1 || a.get("pack") != Some(x.1[0].as_str())) { let _ = writeln!(out, "in {}: {}{}", if v.len() == 1 { "pack".into() } else { format!("{} packs", v.len()) }, v[..v.len().min(6)].join(", "), if v.len() > 6 { "..." } else { "" }); }
    // the pack the answer should come from: the one -p names, or those --near names
    let home: Option<(std::collections::HashSet<u32>, String)> = if a.words.is_empty() || a.on("json") { None }
        else if let (Some(p), Some(name)) = (&f.pack, a.get("pack")) { Some((p.clone(), name.to_string())) }
        else { f.near.as_ref().map(|m| (m.iter().filter(|x| *x.1 == 0).flat_map(|x| ix.rows_of(x.0)).collect(), a.get("near").unwrap_or_default().to_string())) };
    for (i, q) in qs.iter().enumerate() {
        let mut r = if a.words.is_empty() { ix.every(&f, n * 2) } else { ix.find(q, &f, n * 2) };
        once(&ix, &mut r, n);
        // nothing there by that name: what the pack has of the sort its namesakes elsewhere are, nearest their look
        let mut stand: Option<(Option<&'static str>, String, Vec<u32>)> = None;
        if let Some((rows, name)) = home.as_ref().filter(|h| !h.0.is_empty() && !r.hits.iter().any(|x| x.lacks.is_empty() && h.0.contains(&x.rec))) {
            let wide = search::Filter { pack: None, near: None, hide: f.hide.clone(), kind: f.kind.clone(), ..Default::default() };
            let g = ix.find(q, &wide, 12);
            let like: Vec<u32> = g.hits.iter().filter(|x| x.lacks.is_empty() && x.near.is_empty() && !rows.contains(&x.rec) && search::STYLED.contains(&KINDS[(ix.row(x.rec).bits & 15) as usize])).map(|x| x.rec).collect();
            let (sort, v) = ix.stand_ins(&like, rows, n.min(4));
            if !v.is_empty() { stand = Some((sort, format!("{name} has nothing called that; its {}most like {} ({}):", sort.map(|x| format!("{x}s ")).unwrap_or_default(), ix.head(like[0]).2, ix.head(like[0]).3), v)); }
        }
        if let Some((_, _, v)) = &stand { r.hits.retain(|h| !v.contains(&h.rec)); }
        r.without.retain(|w| !r.hits.iter().any(|h| KINDS[(ix.row(h.rec).bits & 15) as usize] == w.0));
        r.without.truncate(3);
        any |= r.verdict != "none" || stand.is_some();
        let mut rows: Vec<u32> = stand.iter().flat_map(|s| s.2.iter().copied()).chain(r.hits.iter().map(|h| h.rec)).collect();
        rows.truncate(n.max(stand.as_ref().map_or(0, |s| s.2.len())));
        picked.push((Some(if q.is_empty() { f.kind.clone().unwrap_or_default() } else { q.clone() }), rows));
        if a.on("json") {
            let l = |v: &[String]| v.iter().map(|w| json_str(w)).collect::<Vec<_>>().join(",");
            let _ = write!(out, "{}{{\"question\":{},\"match\":{},\"designs\":{},\"unknown\":[{}],\"results\":[", if i > 0 { "," } else { "" }, json_str(q), json_str(r.verdict), r.designs, l(&r.unknown.iter().map(|u| u.0.clone()).collect::<Vec<_>>()));
            for (k, h) in r.hits.iter().enumerate() {
                let mut j = json(&ix.rec(h.rec), Some(h.score), cx);
                j.pop();
                if let Some(t) = ix.is(h.rec).filter(|_| !f.no_words) { let _ = write!(j, ",\"is\":{}", json_str(t.text)); if let Some(l) = &t.like { let _ = write!(j, ",\"is_like\":{}", json_str(l)); } }
                let _ = write!(out, "{}{j},\"lacks\":[{}],\"near\":{{{}}}}}", if k > 0 { "," } else { "" }, l(&h.lacks), h.near.iter().map(|(w, t)| format!("{}:{}", json_str(w), json_str(t))).collect::<Vec<_>>().join(","));
            }
            out.push_str("]}");
            continue;
        }
        let shown = r.hits.iter().filter(|h| h.lacks.is_empty() && (h.near.is_empty() || h.kin) && h.sting == 0).count();
        let head = match r.verdict {
            "none" if r.hits.is_empty() => match &f.kind { Some(k) if none_of(&ix, k) => format!("there is no {k} in the library"), _ => "nothing matches".into() },
            "all" => format!("{} designs{}", r.designs, if r.designs > r.hits.len() { format!(", the first {}; -n for more", r.hits.len()) } else { String::new() }),
            // an agent that asks for everything at once does better with a few short questions
            "none" if q.split_whitespace().count() >= 5 => "no one thing is all of that; closest (ask 2-3 short questions in one go):".into(),
            "none" => "no good match; closest:".into(),
            "strong" => {
                let mut said: Vec<String> = if r.kinds.len() > 1 { vec![r.kinds.iter().map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", ")] } else { vec![] };
                if let (Some([mine, theirs]), Some(n)) = (r.looks, a.get("near")) { said.push(format!("{mine} in {}, {theirs} in packs that go with {}", if n.contains(',') { "the packs named" } else { n }, if n.contains(',') { "them" } else { "it" })); }
                format!("{} match{}", r.designs, if said.is_empty() { String::new() } else { format!(" ({})", said.join("; ")) })
            }
            "near" => "nothing has every word itself; near:".into(),
            _ => "nothing has every word; closest:".into(),
        };
        let q = f.kind.as_ref().filter(|_| a.words.is_empty()).unwrap_or(q);
        let spelt = r.unknown.iter().map(|(w, s)| match s { Some(s) => format!("{w} (is it {s}?)"), None => w.clone() }).collect::<Vec<_>>().join(", ");
        let slips: String = r.slips.iter().map(|(w, s)| format!("  (is {w} {s}?)")).collect();
        let _ = writeln!(out, "{}# {q}: {head}{}{slips}", if i > 0 { "\n" } else { "" }, if spelt.is_empty() { String::new() } else { format!("  (no asset has: {spelt})") });
        if let Some((_, said, v)) = &stand {
            let _ = writeln!(out, "-- {said}");
            for x in v {
                let _ = writeln!(out, "{}", line(&asked(a, ix.rec(*x)), brief(a)).trim_end());
                if let Some(t) = ix.is(*x).filter(|_| !f.no_words) { let _ = writeln!(out, "  {}: {}", t.head(), t.short()); }
            }
            if !r.hits.is_empty() { out.push_str("-- elsewhere, by name:\n"); }
        }
        for (k, h) in r.hits.iter().enumerate() {
            // several questions at once: what lacks a word is only noise beside two that have every one
            if k == shown && qs.len() > 1 && shown >= 2 && r.verdict != "all" { break; }
            if k == shown && k > 0 && r.verdict != "all" { out.push_str("-- these do not:\n"); }
            let _ = write!(out, "{}", line(&asked(a, ix.rec(h.rec)), brief(a)));
            for (w, t) in &h.near { let _ = if w == t { write!(out, "  (only in it: {w})") } else { write!(out, "  ({t} for {w})") }; }
            for (w, t) in &h.part { let _ = write!(out, "  ({w}: part of {t})"); }
            if !h.lacks.is_empty() { let _ = write!(out, "  (no {})", h.lacks.join(", no ")); }
            if h.sting > 0 { let _ = write!(out, "  (sting, {} s)", ((h.sting + 500) / 1000).max(1)); }
            let is = ix.is(h.rec).filter(|_| !f.no_words);
            // the is: line under it says what the words were
            if let (Some(f), None) = (&h.said, &is) { let _ = write!(out, "  ({}: {f})", if h.lent { "borrowed" } else { "described" }); }
            if let (Some((at, w)), None) = (&h.from, &h.said) { let _ = write!(out, "  ({at}: {w})"); }
            if h.other { out.push_str("  (other style)"); }
            out.push('\n');
            if let Some(t) = is.filter(|_| !h.other) { let _ = writeln!(out, "  {}: {}", t.head(), t.short()); }
        }
        let printed: Vec<u32> = r.hits.iter().take(if qs.len() > 1 && shown >= 2 && r.verdict != "all" { shown } else { r.hits.len() }).map(|h| h.rec).collect();
        for l in folder_hints(&ix, &printed, q) { let _ = writeln!(out, "{l}"); }
        if theme.is_none() && !matches!(r.verdict, "strong" | "all") && !q.is_empty() && theme::named_by_packs(&ix, q) { theme = Some(q.clone()); }
        // what else lacks a word is said only when what is shown may be the wrong kind: not when it is the thing asked for
        let named = !a.on("kind") && r.head.as_ref().is_some_and(|w| r.hits.iter().any(|h| !h.lacks.contains(w) && !h.near.iter().any(|n| &n.0 == w)));
        if r.verdict != "strong" && !r.without.is_empty() && !named { let _ = writeln!(out, "not shown: {}", r.without.iter().map(|(k, w, n)| format!("{n} {k} without \"{w}\"")).collect::<Vec<_>>().join(", ")); }
    }
    if a.on("json") { out.push_str("]\n"); }
    if a.on("sheet") && picked.iter().any(|p| !p.1.is_empty()) {
        // the list under the results says which number is which
        out.push('\n');
        sheet_of(a, cx, &ix, picked, "sheet:", Legend::Names, out)?;
    }
    if let Some(t) = theme { let _ = writeln!(out, "a theme? afk theme \"{t}\""); }
    Ok(if any { 0 } else { 1 })
}

/// A row's kind and the folder of its first file, from its line as it is.
fn kind_and_dir(ix: &Index, r: u32) -> (String, String) {
    let line = ix.raw(r);
    let col = |i: usize| String::from_utf8_lossy(line.split(|b| *b == b'\t').nth(i).unwrap_or(&[])).into_owned();
    let paths = col(19);
    let first = paths.split('|').next().unwrap_or("");
    (col(1), first.rsplit_once('/').map_or(String::new(), |x| x.0.to_string()))
}
/// How many rows pass a test, on several threads when there are many (a common folder name at two million assets).
fn count_rows(rows: &[u32], f: impl Fn(u32) -> bool + Sync) -> usize {
    let k = util::threads().clamp(1, 8);
    if rows.len() < 20_000 || k == 1 { return rows.iter().filter(|r| f(**r)).count(); }
    let f = &f;
    std::thread::scope(|s| {
        let each: Vec<_> = rows.chunks(rows.len().div_ceil(k)).map(|c| s.spawn(move || c.iter().filter(|r| f(**r)).count())).collect();
        each.into_iter().map(|h| h.join().unwrap_or(0)).sum()
    })
}
/// Whether a row is of this kind and pack and its first file in this folder: `kind_and_dir` and `Index::head`, read in
/// place, for the many rows of a folder.
fn in_place(ix: &Index, r: u32, kind: &str, dir: &str, pack: &str) -> bool {
    // a row's kind is in index.bin too: what is of another needs no line read
    if KINDS.iter().position(|k| *k == kind).is_some_and(|k| ix.row(r).bits & 15 != k as u32) { return false; }
    // a column says the words when it is them, or is not UTF-8 and reads as them
    let is = |b: &[u8], s: &str| b == s.as_bytes() || std::str::from_utf8(b).is_err() && String::from_utf8_lossy(b) == s;
    let mut c = ix.raw(r).split(|b| *b == b'\t');
    let (k, p) = (c.nth(1).unwrap_or(&[]), c.nth(1).unwrap_or(&[]));
    if !is(k, kind) || !is(p, pack) { return false; }
    let first = c.nth(15).unwrap_or(&[]).split(|b| *b == b'|').next().unwrap_or(&[]);
    is(first.iter().rposition(|b| *b == b'/').map_or(&[][..], |i| &first[..i]), dir)
}
/// One line when most of what a question found sits in one folder that holds many more of that kind (a folder of 67
/// tracks, six shown), saying how to list them all; and, for a question of the ground, sky or other surroundings, one
/// line naming the folders beside the first hit's in a pack of one look. Never a change to the order.
fn folder_hints(ix: &Index, hits: &[u32], q: &str) -> Vec<String> {
    let mut out = Vec::new();
    if hits.is_empty() { return out; }
    let ask: Vec<String> = util::words(q).into_iter().map(|w| singular(&w)).collect();
    let at: Vec<(String, String, String)> = hits.iter().map(|h| { let (k, d) = kind_and_dir(ix, *h); (ix.head(*h).3, k, d) }).collect();
    let mut count: BTreeMap<&(String, String, String), usize> = BTreeMap::new();
    for a in &at { *count.entry(a).or_default() += 1; }
    let seg = |d: &str| d.rsplit('/').next().unwrap_or(d).to_string();
    if let Some((top, c)) = count.iter().max_by_key(|x| (*x.1, std::cmp::Reverse(*x.0))).filter(|x| *x.1 >= 3 && *x.1 * 2 > hits.len()) {
        let (pack, kind, dir) = *top;
        let name = seg(dir);
        let fw = index::file_words(&name, &[]);
        // what sits in that folder has its words; the rarest of them is the shortest list to read
        let rows = fw.iter().map(|w| ix.in_folder(w)).filter(|v| !v.is_empty()).min_by_key(|v| v.len()).unwrap_or_else(|| ix.rows_of(pack));
        let n = count_rows(&rows, |r| in_place(ix, r, kind, dir, pack));
        if n >= c * 2 && n > hits.len() {
            let word = ask.iter().find(|w| fw.contains(w)).or(fw.iter().find(|w| !words::kind_word(w))).or(ask.first()).cloned().unwrap_or_default();
            out.push(format!("folder {name} holds {n} {kind}s like these: afk packs {pack} {word} -k {kind}"));
        }
    }
    // the ground or sky asked for: what lies beside the first hit's folder, when its pack keeps one look
    let (pack, kind, dir) = &at[0];
    // only of surfaces: a sky tower is a building, and what is beside it is not more sky
    let scene = ask.iter().any(|w| words::SCENE.contains(&w.as_str())) && matches!(kind.as_str(), "texture" | "material");
    if scene && style::Styles::open().as_ref().and_then(|s| s.coherent(pack)) == Some(true) {
        if let Some((parent, _)) = dir.rsplit_once('/') {
            let mut beside: BTreeMap<String, usize> = BTreeMap::new();
            for r in ix.rows_of(pack) {
                let (k, d) = kind_and_dir(ix, r);
                if k != *kind || d == *dir { continue; }
                if d.rsplit_once('/').is_some_and(|x| x.0 == parent) { *beside.entry(seg(&d)).or_default() += 1; }
            }
            // only folders of surroundings too (Grass beside Dirt), not the pack's other sorts of thing
            let mut v: Vec<(String, usize)> = beside.into_iter().filter(|x| index::file_words(&x.0, &[]).iter().any(|w| words::SCENE.contains(&w.as_str()))).collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            if !v.is_empty() {
                let more = v.len().saturating_sub(4);
                out.push(format!("beside {} in {pack}, of its look: {}{}", seg(dir), v.iter().take(4).map(|(d, n)| format!("{d} ({n})")).collect::<Vec<_>>().join(", "), if more > 0 { format!(" and {more} more") } else { String::new() }));
            }
        }
    }
    out
}
/// Splits a flags string at spaces, keeping what is in double quotes together.
fn split_flags(s: &str) -> Vec<String> {
    let (mut v, mut cur, mut q, mut any) = (Vec::new(), String::new(), false, false);
    for c in s.chars() {
        match c {
            '"' => { q = !q; any = true; }
            c if c.is_whitespace() && !q => { if any || !cur.is_empty() { v.push(std::mem::take(&mut cur)); any = false; } }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() { v.push(cur); }
    v
}

/// The ids of what a query finds, in rank order, as `find` would show them (at most `depth`).
fn ranked(a: &Args, cx: &Ctx, ix: &Index, q: &str, depth: usize) -> Result<Vec<u32>, String> {
    let f = filter(a, cx, ix)?;
    // "like ID" asks what is like it, as afk like does
    if let Some(w) = q.strip_prefix("like ") {
        let r = named(a, ix, w.trim())?;
        return Ok(ix.like(r, &f, depth).unwrap_or_default().into_iter().map(|(o, _)| ix.rec(o).id).collect());
    }
    let mut r = if q.is_empty() { ix.every(&f, depth * 2) } else { ix.find(q, &f, depth * 2) };
    once(ix, &mut r, depth);
    Ok(r.hits.iter().map(|h| ix.rec(h.rec).id).collect())
}

/// One query's measures: hit@5, recall@10, reciprocal rank, and where the first right answer is.
fn measure(found: &[u32], right: &[u32]) -> (f64, f64, f64, Option<usize>) {
    let first = found.iter().position(|i| right.contains(i)).map(|p| p + 1);
    let hit = if found.iter().take(5).any(|i| right.contains(i)) { 1.0 } else { 0.0 };
    let got = right.iter().filter(|i| found.iter().take(10).any(|f| f == *i)).count();
    let recall = if right.is_empty() { 0.0 } else { got as f64 / right.len().min(10) as f64 };
    (hit, recall, first.map(|p| 1.0 / p as f64).unwrap_or(0.0), first)
}

fn score(a: &Args, cx: &Ctx, out: &mut String) -> Result<i32, String> {
    let t0 = std::time::Instant::now();
    let path = PathBuf::from(&a.words[0]);
    let text = String::from_utf8_lossy(&std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?).into_owned();
    let depth: usize = a.get("n").map(|s| s.parse().ok().filter(|n| *n >= 10).ok_or(format!("-n {s}: a number, 10 or more"))).transpose()?.unwrap_or(20);
    let base_path = {
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        path.with_file_name(format!("{name}.base.tsv"))
    };
    let mut base: HashMap<(String, String), (f64, f64, f64)> = HashMap::new();
    if !a.on("accept") {
        if let Ok(t) = std::fs::read_to_string(&base_path) {
            for l in t.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
                let c: Vec<&str> = l.split('\t').collect();
                if c.len() < 5 { continue; }
                if let (Ok(x), Ok(y), Ok(z)) = (c[2].parse(), c[3].parse(), c[4].parse()) { base.insert((c[0].to_string(), c[1].to_string()), (x, y, z)); }
            }
        }
    }
    let have_base = !base.is_empty();
    let ix = cx.index()?;
    let (mut gone, mut rows, mut lost): (Vec<String>, Vec<(String, String, f64, f64, f64)>, bool) = (Vec::new(), Vec::new(), false);
    let mut worse = false;
    let mut unscored = 0;
    let mut unjudged = 0;
    for (n, l) in text.lines().enumerate().map(|(i, l)| (i + 1, l)) {
        if l.trim().is_empty() || l.starts_with('#') { continue; }
        let c: Vec<&str> = l.split('\t').collect();
        let bad = |why: &str, out: &mut String| { let _ = writeln!(out, "line {n}: {why}; skipped"); };
        if c.len() < 3 || c[0].trim().is_empty() { bad("want QUERY TAB FLAGS TAB ID ID...", out); continue; }
        let (q, flags) = (c[0].trim(), c[1].trim());
        let mut right: Vec<u32> = Vec::new();
        let mut ok = true;
        for w in c[2].split_whitespace() {
            match u32::from_str_radix(w, 16) {
                Ok(v) if w.len() == 8 => {
                    if ix.by_id(w).is_empty() { let m = format!("{w}"); if !gone.contains(&m) { gone.push(m); } } else { right.push(now(&ix, v)); }
                }
                _ => { bad(&format!("{w} is not an 8-hex id"), out); ok = false; break; }
            }
        }
        if !ok { continue; }
        // a question with no right answer gives no hit to count: it is said, not scored
        if right.is_empty() { let _ = writeln!(out, "{q}{}  not scored: no right answer", if flags.is_empty() { String::new() } else { format!(" [{flags}]") }); unscored += 1; continue; }
        let mut qa = match Args::parse(split_flags(flags)) { Ok(x) => x, Err(e) => { bad(&e, out); continue; } };
        if a.on("no-words") { qa.opts.insert("no-words".into(), String::new()); }
        let found = match ranked(&qa, cx, &ix, q, depth) { Ok(f) => f, Err(e) => { bad(&e, out); continue; } };
        let (h, r, rr, first) = measure(&found, &right);
        let label = if flags.is_empty() { q.to_string() } else { format!("{q} [{flags}]") };
        let at = first.map(|p| format!("first right at {p}")).unwrap_or_else(|| format!("none in the first {depth}"));
        let mut line = format!("{label}  {h:.0} {r:.2} {rr:.2}  ({at})");
        // a fourth column holds the answers judged wrong; what is in neither has not been judged, and says so
        if let Some(w) = c.get(3) {
            let wrong: Vec<u32> = w.split_whitespace().filter_map(|x| u32::from_str_radix(x, 16).ok()).map(|x| now(&ix, x)).collect();
            let new: Vec<String> = found.iter().take(10).filter(|i| !right.contains(i) && !wrong.contains(i)).map(|i| format!("{i:08x}")).collect();
            if !new.is_empty() { let _ = write!(line, "  (not judged in the first 10: {})", new.join(" ")); unjudged += new.len(); }
        }
        if let Some(&(oh, or, orr)) = base.get(&(q.to_string(), flags.to_string())) {
            let moved = |a: f64, b: f64| (a - b).abs() > 1e-4;
            if moved(h, oh) || moved(r, or) || moved(rr, orr) {
                let better = h + r + rr > oh + or + orr;
                let _ = write!(line, "  {}: hit@5 {oh:.0} -> {h:.0}, recall@10 {or:.2} -> {r:.2}, rr {orr:.2} -> {rr:.2}", if better { "better" } else { "worse" });
            }
            if oh >= 1.0 && h < 1.0 { lost = true; }
        }
        out.push_str(&line);
        out.push('\n');
        rows.push((q.to_string(), flags.to_string(), h, r, rr));
    }
    for g in &gone { let _ = writeln!(out, "gone: {g} is no longer in the index"); }
    let k = rows.len().max(1) as f64;
    let mean = |f: fn(&(String, String, f64, f64, f64)) -> f64| rows.iter().map(f).sum::<f64>() / k;
    let (h, r, m) = (mean(|x| x.2) * 100.0, mean(|x| x.3) * 100.0, mean(|x| x.4));
    let mut sum = format!("{} queries: hit@5 {h:.1}%  recall@10 {r:.1}%  MRR {m:.3}", rows.len());
    if unscored > 0 { let _ = write!(sum, " ({unscored} with no right answer not scored)"); }
    if unjudged > 0 { let _ = write!(sum, " ({unjudged} found not judged: judge them and add them to the gold file)"); }
    if have_base {
        let old: Vec<&(f64, f64, f64)> = rows.iter().filter_map(|x| base.get(&(x.0.clone(), x.1.clone()))).collect();
        if !old.is_empty() {
            let ok = old.len() as f64;
            let (oh, or, om) = (old.iter().map(|x| x.0).sum::<f64>() / ok * 100.0, old.iter().map(|x| x.1).sum::<f64>() / ok * 100.0, old.iter().map(|x| x.2).sum::<f64>() / ok);
            // the same queries, then and now
            let new: Vec<&(String, String, f64, f64, f64)> = rows.iter().filter(|x| base.contains_key(&(x.0.clone(), x.1.clone()))).collect();
            let (nh, nr, nm) = (new.iter().map(|x| x.2).sum::<f64>() / ok * 100.0, new.iter().map(|x| x.3).sum::<f64>() / ok * 100.0, new.iter().map(|x| x.4).sum::<f64>() / ok);
            let _ = write!(sum, "   against the base: hit@5 {:+.1}  recall@10 {:+.1}  MRR {:+.3}", nh - oh, nr - or, nm - om);
            worse = nh - oh < -0.5 || nr - or < -0.5 || (nm - om) * 100.0 < -0.5;
        }
    }
    out.push_str(&sum);
    out.push('\n');
    if a.on("accept") {
        let t: String = rows.iter().map(|x| format!("{}\t{}\t{}\t{}\t{}\n", x.0, x.1, x.2, x.3, x.4)).collect();
        util::write_atomic(&base_path, t.as_bytes()).map_err(|e| format!("{}: {e}", base_path.display()))?;
        let _ = writeln!(out, "base kept in {}", base_path.display());
    }
    let _ = writeln!(out, "took {:.2} s", t0.elapsed().as_secs_f64());
    if worse || lost { let _ = writeln!(out, "worse than the base{}", if lost { ": a query lost its hit@5" } else { "" }); }
    Ok(if worse || lost { 1 } else { 0 })
}

/// One thing under two names, in two packs, is one answer: the better one is kept.
fn once(ix: &Index, r: &mut search::Answer, n: usize) {
    let mut shown: HashMap<u32, String> = HashMap::new();
    let all = r.hits.len();
    r.hits.retain(|h| {
        let x = ix.rec(h.rec);
        let twice = kin::each(&x.kin).iter().filter(|k| k.0 == "copy").flat_map(|k| &k.1).any(|c| u32::from_str_radix(c.0, 16).ok().and_then(|c| shown.get(&c)).is_some_and(|p| *p != x.pack));
        shown.insert(x.id, x.pack);
        !twice
    });
    r.designs -= (all - r.hits.len()).min(r.designs);
    r.hits.truncate(n);
}
/// A file shipped in several packs is listed under one; when a pack was asked for, under that one.
fn asked(a: &Args, mut r: Rec) -> Rec {
    let Some(p) = a.get("pack") else { return r };
    if r.pack != p && r.also.split(',').any(|o| o == p) { r.pack = p.into(); return own_first(r); }
    let want: Vec<String> = util::words(p).iter().map(|w| singular(w)).collect();
    let is = |p: &str| { let have: Vec<String> = util::words(p).iter().map(|w| singular(w)).collect(); want.iter().all(|w| have.contains(w)) };
    if !is(&r.pack) { if let Some(o) = r.also.split(',').find(|o| is(o)).map(String::from) { r.pack = o; return own_first(r); } }
    r
}
/// The files under the pack it is shown in come first, so the path handed out is that pack's copy.
fn own_first(mut r: Rec) -> Rec {
    let p = r.pack.clone();
    r.paths.sort_by_key(|f| !f.split('/').any(|d| d == p));
    r
}
fn metres(f: &facts::Facts) -> Option<String> {
    if f.size == [0.0; 3] { return None; }
    let n = |x: f32| if x >= 10.0 { format!("{x:.0}") } else if x >= 0.1 { format!("{x:.1}") } else { format!("{x:.2}") };
    Some(format!("{}x{}x{}m", n(f.size[0]), n(f.size[1]), n(f.size[2])))
}
fn scene_only(r: &Rec) -> bool { matches!(r.kind.as_str(), "model" | "scene" | "vfx") && r.builds.split(' ').all(|b| matches!(b.to_ascii_lowercase().as_str(), "tscn" | "prefab" | "unity" | "uasset")) }
/// Which facts a line says: everything (`afk show`), or what choosing needs and the triangles or colliders when a
/// filter asked for them.
#[derive(Clone, Copy)]
struct Say { all: bool, tris: bool, col: bool, has: bool }
const ALL: Say = Say { all: true, tris: true, col: true, has: true };
const BRIEF: Say = Say { all: false, tris: false, col: false, has: false };
/// What a result line says for these options: `-t`, `-c` and `--with` add the fact they filter by.
fn brief(a: &Args) -> Say { Say { all: false, tris: a.on("tris"), col: a.on("collider"), has: a.get("with").is_some() } }
/// What an agent needs to choose, and no more. Width x height x depth.
fn line(r: &Rec, say: Say) -> String { format!("{:08x}  {}  {}{}", r.id, r.name, r.pack, measured(r, true, say)) }
/// What is measured of it, each fact after two spaces; `kind`: with its kind if it is not a model. Triangles, colliders,
/// levels of detail, file formats and parts only when `say` asks.
fn measured(r: &Rec, kind: bool, say: Say) -> String {
    let f = &r.facts;
    let mut s = String::new();
    let mut put = |t: String| { s.push_str("  "); s.push_str(&t); };
    if kind && r.kind != "model" { put(r.kind.clone()); }
    if let Some(m) = metres(f) {
        // a size several times off the real thing's is said, not left to be trusted
        match real::fit(&r.name, f.size).filter(|_| r.kind == "model") { Some(x) => put(format!("{m} ({})", x.line())), None => put(m) }
    }
    if let Some(b) = body(r) { put(format!("body: {b}")); }
    if f.tris > 0 && say.tris { put(if f.tris >= 1000 { format!("{:.1}k tri", f.tris as f32 / 1000.0) } else { format!("{} tri", f.tris) }); }
    if !f.colliders.is_empty() && say.col { put(format!("col: {}", f.colliders)); }
    if f.lods > 1 && say.all { put(format!("{} lods", f.lods)); }
    if f.ms > 0 && r.kind != "model" { put(format!("{:.1}s", f.ms as f32 / 1000.0)); }
    if f.px[0] > 0 { put(format!("{}x{}px", f.px[0], f.px[1])); }
    if r.kind == "ui" && !f.parts.is_empty() && f.tags.split(' ').any(|t| t == "sprite") { put(format!("(sheet of {} sprites)", f.parts.split(';').count())); }
    // has: says what it comes broken as
    let flags: Vec<&str> = r.flags.split(' ').filter(|f| !f.is_empty() && *f != "twin").collect();
    if !flags.is_empty() { put(flags.join(" ")); }
    if matches!(r.kind.as_str(), "sound" | "texture" | "material" | "anim") {
        // what the name and the pack already say is not said again
        let said: Vec<String> = util::words(&r.name).into_iter().chain(util::words(&r.pack)).map(|w| singular(&w)).collect();
        let t: Vec<&str> = f.tags.split(' ').filter(|t| !t.is_empty() && !said.contains(&singular(t))).take(8).collect();
        if !t.is_empty() { put(t.join(" ")); }
    }
    if r.kind == "model" {
        let t: Vec<&str> = f.tags.split(' ').filter(|t| index::STYLE.contains(t)).collect();
        if !t.is_empty() { put(t.join(" ")); }
    }
    if r.variants > 1 { put(format!("{} variants", r.variants)); }
    if let Some(d) = folder_said(r) { put(format!("folder: {d}")); }
    if say.all {
        if scene_only(r) { put(format!("[{} only]", r.builds)); } else if r.kind == "model" { put(format!("[{}]", r.builds)); }
    }
    if say.has {
        let has: Vec<String> = kin::each(&r.kin).iter().filter(|x| !same::ALIKE.contains(&x.0)).map(|(k, v)| if *k == "part" { format!("{} parts", v.len()) } else { k.to_string() }).collect();
        if !has.is_empty() { put(format!("has: {}", has.join(", "))); }
    }
    if !r.games.is_empty() { put(format!("in game: {}", r.games)); }
    s
}
/// The body a character's file is for, when its name or folders say (`_Masc`, `Feminine/`): male or female.
fn body(r: &Rec) -> Option<&'static str> {
    if !matches!(r.kind.as_str(), "anim" | "model") { return None; }
    let mut said = None;
    for w in util::words(&r.name).into_iter().chain(r.folders().iter().flat_map(|f| util::words(f))) {
        if let Some((_, b)) = words::BODY.iter().find(|x| x.0 == w) {
            if said.is_some_and(|s| s != *b) { return None; }
            said = Some(*b);
        }
    }
    said
}
/// The folder a sound sits in, when it says what the name does not (a track called only by its title, in `Music`).
fn folder_said(r: &Rec) -> Option<String> {
    if r.kind != "sound" { return None; }
    let name: Vec<String> = util::words(&r.name).into_iter().chain(util::words(&r.pack)).map(|w| singular(&w)).collect();
    let f = r.folders();
    let last = f.iter().rev().find(|d| !index::file_words(d, &[]).is_empty())?;
    // the kind it is, which every sound's folder says, says nothing
    let ws: Vec<String> = index::file_words(last, &[]).into_iter().filter(|w| !words::kind_word(w) && w != "sfx").collect();
    if ws.is_empty() { return None; }
    // a folder whose words the name has already says nothing new
    if ws.iter().any(|w| name.contains(w)) { return None; }
    Some(ws.into_iter().take(3).collect::<Vec<_>>().join(" "))
}
fn full(r: &Rec) -> Vec<String> {
    let root: HashMap<String, PathBuf> = index::sources().into_iter().map(|s| (s.name, s.path)).collect();
    r.paths.iter().map(|p| { let (s, rel) = r.at(p); root.get(s).map(|b| b.join(rel).display().to_string()).unwrap_or(p.clone()) }).collect()
}
fn json(r: &Rec, score: Option<f32>, cx: &Ctx) -> String {
    let f = &r.facts;
    let l = |v: Vec<&str>| v.iter().filter(|s| !s.is_empty()).map(|s| json_str(s)).collect::<Vec<_>>().join(",");
    let paths: Vec<String> = full(r).iter().map(|p| cx.shown(p)).collect();
    format!("{{\"id\":\"{:08x}\",\"kind\":{},\"name\":{},\"pack\":{},{}\"size\":[{:.3},{:.3},{:.3}],\"tris\":{},\"colliders\":{},\"lods\":{},\"ms\":{},\"px\":[{},{}],\"variants\":{},\"flags\":[{}],\"builds\":[{}],\"in_game\":[{}],\"also_in\":[{}],\"textures\":[{}],\"tags\":[{}],\"parts\":[{}],\"beside\":[{}],\"related\":{{{}}},\"paths\":[{}]}}",
        r.id, json_str(&r.kind), json_str(&r.name), json_str(&r.pack), score.map(|s| format!("\"score\":{s:.2},")).unwrap_or_default(), f.size[0], f.size[1], f.size[2], f.tris,
        json_str(&f.colliders), f.lods, f.ms, f.px[0], f.px[1], r.variants, l(r.flags.split(' ').collect()), l(r.builds.split(' ').collect()), l(r.games.split(',').collect()),
        l(r.also.split(',').collect()), l(f.textures.split(';').collect()), l(f.tags.split(' ').collect()), l(f.parts.split(';').collect()), l(r.beside.split(',').collect()), kin::each(&r.kin).iter().map(|(k, v)| format!("{}:[{}]", json_str(k), v.iter().map(|x| json_str(x.0)).collect::<Vec<_>>().join(","))).collect::<Vec<_>>().join(","), l(paths.iter().map(|s| s.as_str()).collect()))
}
/// An id, or an asset's whole name.
fn named(a: &Args, ix: &Index, w: &str) -> Result<u32, String> {
    if !ix.by_id(w).is_empty() { return one(ix, w); }
    let k = kind(a)?;
    let mut v: Vec<u32> = ix.called(w).into_iter().filter(|n| k.as_deref().is_none_or(|k| KINDS[(ix.row(*n).bits & 15) as usize] == k)).collect();
    if let Some((p, _)) = in_packs(a, ix)? { v.retain(|n| p.contains(n)); }
    match v[..] {
        [] => one(ix, w),
        [r] => Ok(r),
        _ => Err(format!("{w} could be:\n{}", v.iter().take(20).map(|r| line(&ix.rec(*r), BRIEF)).collect::<Vec<_>>().join("\n"))),
    }
}
/// The id an asset has now, for one it answers to; an id that names none or several stays as it is.
fn now(ix: &Index, id: u32) -> u32 { match ix.by_id(&format!("{id:08x}"))[..] { [r] => ix.head(r).0, _ => id } }
fn one(ix: &Index, id: &str) -> Result<u32, String> {
    match ix.by_id(id)[..] {
        [] => Err(format!("no asset {id}")),
        [r] => Ok(r),
        ref many => Err(format!("{id} could be:\n{}", many.iter().take(20).map(|r| line(&ix.rec(*r), BRIEF)).collect::<Vec<_>>().join("\n"))),
    }
}
/// How close the shapes asked for are to be.
fn wanted(a: &Args) -> Result<fit::Want, String> {
    let mut want = match a.get("fit").unwrap_or("normal") { "loose" => fit::Want::LOOSE, "normal" => fit::Want::NORMAL, "tight" => fit::Want::TIGHT, o => return Err(format!("--fit {o}: loose, normal or tight")) };
    if let Some(m) = a.get("max") { want.max = m.parse().ok().filter(|m| (1..=256).contains(m)).ok_or("--max takes a number from 1 to 256")?; }
    if let Some(m) = a.get("within") { want.within = Some(m.parse().ok().filter(|m| *m > 0.0).ok_or("--within takes metres, such as 0.1")?); }
    Ok(want)
}
fn fit_collider(a: &Args, cx: &Ctx, out: &mut String) -> Result<(), String> {
    let want = wanted(a)?;
    let mut p = PathBuf::from(&a.words[0]);
    let mut scale = 1.0;
    if !p.is_file() {
        let ix = cx.index()?;
        let r = ix.rec(one(&ix, &a.words[0])?);
        if r.has("x100?") { scale = 100.0; out.push_str("saved 100 times too small: fitted at the right size\n"); }
        if r.has("x0.01?") { scale = 0.01; out.push_str("saved 100 times too big: fitted at the right size\n"); }
        p = full(&r).into_iter().map(PathBuf::from).find(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["fbx", "glb", "gltf", "obj"].contains(&e.to_ascii_lowercase().as_str())))
            .ok_or_else(|| format!("{}: no fbx, glb, gltf or obj of it to fit to", r.name))?;
    }
    let f = collider::run(&p, want, a.on("limbs"), a.on("still"), scale)?;
    if let Some(g) = a.get("godot") {
        let g = Path::new(g);
        if g.exists() && !a.on("force") { return Err(format!("{} is already there (--force to overwrite)", g.display())); }
        std::fs::write(g, collider::godot(&p.file_stem().unwrap_or_default().to_string_lossy(), &f)).map_err(|e| format!("{}: {e}", g.display()))?;
        let _ = writeln!(out, "wrote {}", g.display());
    }
    if a.on("json") { out.clear(); let _ = writeln!(out, "{}", collider::json(&f)); } else { collider::text(&f, out); }
    Ok(())
}
fn show(ix: &Index, r: &Rec, as_json: bool, to: Option<convert::To>, cx: &Ctx, out: &mut String) {
    let engine = to.map(|t| (format!("{t:?}").to_lowercase(), read_by(r, t).map(|p| cx.shown(&p))));
    if as_json { 
        let mut j = json(r, None, cx);
        if let Some((e, p)) = &engine { j.pop(); j += &format!(",\"for\":{{\"engine\":{},\"path\":{}}}}}", json_str(e), p.as_deref().map(json_str).unwrap_or("null".into())); }
        if let Some(t) = ix.is_of(r) { j.pop(); j += &format!(",\"is\":{}{}}}", json_str(t.text), t.like.as_ref().map(|l| format!(",\"is_like\":{}", json_str(l))).unwrap_or_default()); }
        if matches!(r.kind.as_str(), "ui" | "texture") { if let Some(s) = picture(r).and_then(|p| art::load(&p).ok()).and_then(|p| art::sprite(&p)) { j.pop(); j += &format!(",\"sprite\":{{{}}}}}", s.json()); } }
        if r.kind == "material" { if let Ok((m, _)) = material(r, &textures(ix, std::slice::from_ref(r), false)) { j.pop(); j += &format!(",\"material\":{}}}", m.json()); } }
        if r.kind == "model" { if let Ok((s, _)) = solid(r, &textures(ix, std::slice::from_ref(r), false)) { j.pop(); j += &format!(",\"materials\":[{}]}}", s.mats.iter().map(|m| m.json()).collect::<Vec<_>>().join(",")); } }
        let _ = writeln!(out, "{j}");
        return;
    }
    let _ = writeln!(out, "{}", line(r, ALL));
    if let Some(t) = ix.is_of(r) { let _ = writeln!(out, "  {}: {}", t.head(), t.text); }
    if r.has("x100?") { out.push_str("  x100?  far smaller than such things are in other packs: scale it by 100
"); }
    if r.has("x0.01?") { out.push_str("  x0.01?  far bigger than such things are in other packs: scale it by 0.01
"); }
    if r.has("scale?") { out.push_str("  scale?  its pack has models saved at the wrong scale; check this one's size
"); }
    if r.has("unmeasured") { out.push_str("  unmeasured  its file could not be read for a size\n"); }
    if !r.also.is_empty() { let _ = writeln!(out, "  the same file is in: {}", r.also.replace(',', ", ")); }
    if !r.facts.textures.is_empty() { let _ = writeln!(out, "  textures: {}", r.facts.textures.replace(';', ", ")); }
    for p in full(r) { let _ = writeln!(out, "  {}", cx.shown(&p)); }
    if let Some((e, p)) = &engine { let _ = writeln!(out, "  for {e}: {}", p.clone().unwrap_or_else(|| format!("nothing it reads as it is; afk get {:08x} DEST --for {e} makes one", r.id))); }
    if !r.facts.tags.is_empty() { let _ = writeln!(out, "  tags: {}", r.facts.tags); }
    if !r.facts.parts.is_empty() { let _ = writeln!(out, "  parts: {}", r.facts.parts.replace(';', ", ")); }
    if !r.beside.is_empty() {
        let near: Vec<String> = r.beside.split(',').map(|b| {
            let id = ix.called(b).into_iter().map(|n| ix.rec(n)).find(|o| o.kind == "model" && o.pack == r.pack).map(|o| format!(" {:08x}", o.id));
            format!("{b}{}", id.unwrap_or_default())
        }).collect();
        let _ = writeln!(out, "  demo scenes place it beside: {}", near.join(", "));
    }
    if matches!(r.kind.as_str(), "ui" | "texture") {
        if let Some(Ok(p)) = picture(r).map(|p| art::load(&p)) { let _ = writeln!(out, "  {}", told(r, &p)); }
    }
    if matches!(r.kind.as_str(), "model" | "material") {
        let c = textures(ix, std::slice::from_ref(r), false);
        if r.kind == "material" { if let Ok((m, _)) = material(r, &c) { let _ = writeln!(out, "  {}", felt(r, &m, &c)); if !m.left.is_empty() { let _ = writeln!(out, "  also says: {}", m.left.join(", ")); } } }
        else if let Ok((s, p)) = solid(r, &c) {
            if let Some(h) = facts::solid::shape(&s, &p) { let _ = writeln!(out, "  {}", h.text()); }
            for m in s.mats.iter().take(8) { let _ = writeln!(out, "  material {}: {}", m.name, m.text()); }
        }
    }
    if r.kind == "sound" { if let Some(s) = heard(r).and_then(|p| facts::sound::measure(&p)) { let _ = writeln!(out, "  {}", s.text()); } }
    for (k, v) in kin::each(&r.kin) {
        for (id, how) in v {
            let Some(o) = ix.by_id(id).first().map(|n| ix.rec(*n)) else { continue };
            let than = if o.facts.tris > 0 && r.facts.tris > 0 && k != "part" && k != "part of" && o.facts.tris != r.facts.tris { format!("  {}% of the triangles", o.facts.tris * 100 / r.facts.tris) } else { String::new() };
            let from = if same::ALIKE.contains(&k) && o.pack != r.pack { format!("  {}", o.pack) } else { String::new() };
            let _ = writeln!(out, "  {k}  {:08x}  {}{from}{}{than}{}", o.id, o.name, metres(&o.facts).map(|m| format!("  {m}")).unwrap_or_default(), if how.is_empty() { String::new() } else { format!("  (by {how})") });
        }
    }
    let mine = ix.by_id(&format!("{:08x}", r.id)).first().map(|n| ix.row(*n).design);
    let mut rel: Vec<u32> = ix.in_pack(&r.pack).into_iter().filter(|n| Some(ix.row(*n).design) == mine).collect();
    rel.sort();
    let rel: Vec<Rec> = rel.into_iter().map(|n| ix.rec(n)).filter(|o| o.id != r.id && o.kind == r.kind && o.pack == r.pack).collect();
    for o in rel.iter().take(12) { let _ = writeln!(out, "  variant {}", line(o, ALL)); }
    if rel.len() > 12 { let _ = writeln!(out, "  and {} more", rel.len() - 12); }
}

fn pack_table() -> Vec<[String; 4]> {
    let t = std::fs::read_to_string(home().join("packs.tsv")).unwrap_or_default();
    t.lines().map(|l| { let mut c = l.split('\t').map(|s| s.to_string()); [c.next().unwrap_or_default(), c.next().unwrap_or_default(), c.next().unwrap_or_default(), c.next().unwrap_or_default()] }).collect()
}
fn matching(words: &[String]) -> Vec<[String; 4]> {
    let want: Vec<String> = words.iter().flat_map(|w| util::words(w)).map(|w| singular(&w)).collect();
    pack_table().into_iter().filter(|p| {
        let have: Vec<String> = util::words(&p[0]).into_iter().chain(util::words(&p[2])).map(|w| singular(&w)).collect();
        want.iter().all(|w| have.iter().any(|h| h.starts_with(w.as_str())))
    }).collect()
}
fn packs(a: &Args, cx: &Ctx, out: &mut String) -> Result<(), String> {
    // one pack named in full: what it holds
    if let Some(w) = a.words.first().filter(|w| pack_table().iter().any(|p| p[0] == **w)) { return list(a, cx, w, out); }
    cx.index()?;
    let mut m = matching(&a.words);
    // a kind of asset is asked for as often as a theme: the packs with most of it
    if let (true, [w]) = (m.is_empty(), &a.words[..]) {
        if let Some(k) = KINDS.iter().find(|k| **k == singular(&w.to_lowercase())) {
            let of = |p: &[String; 4]| p[1].split(", ").find_map(|c| c.strip_suffix(k)?.trim().parse::<u32>().ok()).unwrap_or(0);
            m = pack_table().into_iter().filter(|p| of(p) > 0).collect();
            m.sort_by_key(|p| std::cmp::Reverse(of(p)));
            let _ = writeln!(out, "no pack is called {w}; the packs with {k}, most first:");
        }
    }
    if m.is_empty() { return Err(if a.words.is_empty() { "no packs yet: afk add FOLDER, then afk index".into() } else { no_pack(&a.words) }); }
    for p in &m {
        let _ = writeln!(out, "{}  {}{}", p[0], p[1], if p[2].is_empty() { String::new() } else { format!("  ({})", p[2]) });
        // a whole list stays one line a pack
        if m.len() <= 12 { for l in p[3].split("; ").filter(|l| l.starts_with("about: ")) { let _ = writeln!(out, "  {l}"); } }
    }
    Ok(())
}
/// No list is longer than this, or than as many lines of 80 letters.
const LINES: usize = 150;
/// A pack as a short catalogue: one line a folder, numbered variants folded into one entry.
fn list(a: &Args, cx: &Ctx, pack: &str, out: &mut String) -> Result<(), String> {
    let ix = cx.index()?;
    let k = kind(a)?;
    let want: Vec<String> = a.words[1..].iter().flat_map(|w| util::words(w)).map(|w| singular(&w)).collect();
    let mut rows: Vec<u32> = ix.in_pack(pack).into_iter().collect();
    rows.sort();
    let mut by: BTreeMap<String, Vec<(u32, Rec, u32)>> = BTreeMap::new(); // folder -> design, first, count
    // what has every word; when nothing has, what has any of them (a list of things to look for)
    let mut any = false;
    for pass in [false, true] {
    if pass { if !by.is_empty() || want.len() < 2 { break; } any = true; }
    for &n in &rows {
        let r = ix.rec(n);
        if r.pack != pack && !r.also.split(',').any(|p| p == pack) { continue; }
        match &k { Some(k) => if *k != r.kind { continue; }, None => if matches!(r.kind.as_str(), "texture" | "material") { continue; } }
        let have: Vec<String> = util::words(&format!("{} {}", r.name, r.paths[0].split_once(&format!("{}/", r.pack)).map_or(r.paths[0].as_str(), |x| x.1))).into_iter().map(|w| singular(&w)).collect();
        if !(if any { want.iter().any(|w| have.contains(w)) } else { want.iter().all(|w| have.contains(w)) }) { continue; }
        let dirs: Vec<&str> = r.paths[0].split('/').rev().skip(1).filter(|d| !words::FOLDERS.contains(&d.to_ascii_lowercase().as_str()) && *d != pack).take(1).collect();
        let place = format!("{}{}", if r.kind == "model" { String::new() } else { format!("{}: ", r.kind) }, dirs.first().unwrap_or(&"top"));
        let d = ix.row(n).design;
        let v = by.entry(place).or_default();
        match v.iter_mut().find(|x| x.0 == d) { Some(x) => x.2 += 1, None => v.push((d, r, 1)) }
    }
    }
    let total: usize = by.values().map(|v| v.len()).sum();
    let _ = writeln!(out, "# {pack}: {total} designs{}", if any { format!(" with any of: {} (none has them all; to look for each: afk find \"{}\" -p {pack})", want.join(" "), want.join(", ")) } else { String::new() });
    if let Some(g) = style::Styles::open().map(|s| s.near(pack, 8, &[])).filter(|v| !v.is_empty()) { let _ = writeln!(out, "goes with: {}", g.join(", ")); }
    // every design, its folder's shared start said once; one too long for a page is cut to its folders
    let mut all: Vec<(String, String)> = Vec::new(); // folder, what is said of one thing in it
    let mut sums: Vec<(String, String)> = Vec::new(); // the same by families: the first word of each name
    let mut bare: Vec<(String, String)> = Vec::new(); // and by name alone
    for (place, v) in by {
        let names: Vec<&str> = v.iter().map(|x| x.1.name.trim_start_matches("SM_")).collect();
        let lead = if names.len() > 2 { shared_start(&names) } else { String::new() };
        let place = if lead.is_empty() { place } else { format!("{place} ({lead}..)") };
        let mut fam: BTreeMap<String, usize> = BTreeMap::new();
        for nm in &names {
            let rest = nm.strip_prefix(lead.as_str()).unwrap_or(nm);
            let w = rest.split('_').find(|w| !w.is_empty() && !w.chars().all(|c| c.is_ascii_digit())).unwrap_or(rest);
            *fam.entry(w.to_string()).or_default() += 1;
        }
        for (w, c) in fam { sums.push((place.clone(), if c > 1 { format!("{w} {c}") } else { w })); }
        for ((_, _, n), nm) in v.iter().zip(&names) {
            let t = nm.strip_prefix(lead.as_str()).unwrap_or(nm).trim_end_matches(|c: char| c.is_ascii_digit() || c == '_');
            bare.push((place.clone(), if *n > 1 { format!("{t} x{n}") } else { t.to_string() }));
        }
        for ((_, r, n), nm) in v.iter().zip(&names) {
            let nm = nm.strip_prefix(lead.as_str()).unwrap_or(nm).trim_end_matches(|c: char| c.is_ascii_digit() || c == '_');
            let mut s = if nm.is_empty() { r.name.clone() } else { nm.to_string() };
            if *n > 1 { let _ = write!(s, " x{n}"); }
            if let Some(m) = metres(&r.facts) { let _ = write!(s, " {}", m.trim_end_matches('m')); }
            if r.facts.ms > 0 && matches!(r.kind.as_str(), "sound" | "anim") { let _ = write!(s, " {:.1}s", r.facts.ms as f32 / 1000.0); }
            if !r.games.is_empty() { s.push_str(" in-game"); }
            all.push((place.clone(), s));
        }
    }
    let long = |v: &[(String, String)]| a.words.len() == 1 && v.iter().map(|x| x.1.len() + 2).sum::<usize>() + v.len() / 4 > LINES * 80;
    if long(&all) && !long(&bare) { let _ = writeln!(out, "names only (afk packs {pack} WORD for sizes)"); all = bare; }
    let short = long(&all);
    if short { let _ = writeln!(out, "too many to name one by one: the first word of each, how many have it; afk packs {pack} WORD for those"); all = sums; }
    let (from, start) = (from(a)?, out.len());
    let (mut lines, mut last) = (0, "");
    for (i, (place, t)) in all.iter().enumerate().skip(from) {
        let new = i == from || place != last;
        if (new && lines == LINES) || out.len() - start > LINES * 80 {
            let _ = write!(out, "\n{} more: --from {} for the next, or words to narrow it", all.len() - i, i + 1);
            break;
        }
        if new { let _ = write!(out, "{}{place}: {t}", if i == from { "" } else { "\n" }); lines += 1; } else { let _ = write!(out, ", {t}"); }
        last = place;
    }
    if out.len() > start { out.push('\n'); }
    Ok(())
}
/// The first word and `_` most names of a folder start with (`Prop_` of Prop_Chair and Prop_Lamp), said once for them.
fn shared_start(names: &[&str]) -> String {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for n in names { if let Some(i) = n.find('_') { *count.entry(&n[..=i]).or_default() += 1; } }
    count.into_iter().filter(|(_, c)| *c * 4 >= names.len() * 3).max_by_key(|(_, c)| *c).map(|(w, _)| w.to_string()).unwrap_or_default()
}
fn credit(a: &Args, dest: &Path, l: &str) -> Result<(), String> { dest::add_line(a.get("credits").is_none().then_some(dest), &credits(a, dest), l) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_closed_pipe_is_quiet_and_a_fault_says_where() {
        assert_eq!(fault("failed printing to stdout: Broken pipe (os error 32)", Some(("src/main.rs", 9))), None);
        assert_eq!(fault("failed printing to stderr: Broken pipe (os error 32)", None), None);
        assert_eq!(fault("index out of bounds", Some(("src/facts/fbx.rs", 12))).as_deref(), Some("afk: a fault at src/facts/fbx.rs:12: index out of bounds\n"));
    }
    #[test]
    fn a_new_sheet_never_takes_a_file_that_is_there() {
        let d = std::env::temp_dir().join(format!("afk-fresh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(format!("afk-sheet-{}-0.png", std::process::id())), b"mine").unwrap();
        let (a, b) = (fresh(&d).unwrap(), fresh(&d).unwrap());
        assert!(a != b && a.ends_with(format!("afk-sheet-{}-1.png", std::process::id())), "{}", a.display());
        assert_eq!(std::fs::read(d.join(format!("afk-sheet-{}-0.png", std::process::id()))).unwrap(), b"mine");
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn a_tile_says_how_big_it_is() {
        let mut r = Rec { name: "SM_Prop_Tent_01".into(), kind: "model".into(), ..Rec::default() };
        r.facts.size = [1.0, 3.21, 2.0];
        assert_eq!((short(&r), tile_size(&r)), ("Prop_Tent_01".to_string(), "3.2m".to_string()));
        r.facts.size = [12.4, 3.0, 2.0];
        assert_eq!(tile_size(&r), "12m");
        r.kind = "ui".into();
        r.name = "SPR_Frame".into();
        r.facts.px = [64, 32];
        assert_eq!((short(&r), tile_size(&r)), ("SPR_Frame".to_string(), "64x32".to_string()));
    }
}
