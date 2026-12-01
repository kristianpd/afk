//! The whole program, on a small library written by the test.
mod fixture;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Box_ { dir: PathBuf }
impl Drop for Box_ { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); let _ = std::fs::remove_dir_all(self.tmp()); } }
impl Box_ {
    fn new(name: &str) -> Box_ {
        // two tests may share a name; they never share a folder
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let dir = std::env::temp_dir().canonicalize().unwrap().join(format!("afk-cli-{name}-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("game/.git")).unwrap();
        let b = Box_ { dir };
        let _ = std::fs::remove_dir_all(b.tmp());
        std::fs::create_dir_all(b.tmp()).unwrap();
        b
    }
    /// The temp folder afk is given: beside the box, so what is in the box is only what the test made.
    fn tmp(&self) -> PathBuf { self.dir.with_extension("tmp") }
    fn put(&self, rel: &str, b: &[u8]) {
        let p = self.dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b).unwrap();
    }
    fn afk(&self, args: &[&str]) -> (i32, String) {
        let o = Command::new(env!("CARGO_BIN_EXE_afk")).args(args).env("AFK_HOME", self.dir.join("home")).env("TMPDIR", self.tmp()).current_dir(self.dir.join("game")).output().unwrap();
        (o.status.code().unwrap(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
    }
    fn with_env(&self, args: &[&str], env: &[(&str, &str)]) -> (i32, String) {
        let mut c = Command::new(env!("CARGO_BIN_EXE_afk"));
        c.args(args).env("AFK_HOME", self.dir.join("home")).env("TMPDIR", self.tmp()).current_dir(self.dir.join("game"));
        for (k, v) in env { c.env(k, v); }
        let o = c.output().unwrap();
        (o.status.code().unwrap(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
    }
    fn fed(&self, args: &[&str], input: &str) -> (i32, String) {
        use std::{io::Write, process::Stdio};
        let mut c = Command::new(env!("CARGO_BIN_EXE_afk")).args(args).env("AFK_HOME", self.dir.join("home")).env("TMPDIR", self.tmp()).current_dir(self.dir.join("game"))
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let _ = c.stdin.take().unwrap().write_all(input.as_bytes());
        let o = c.wait_with_output().unwrap();
        (o.status.code().unwrap(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
    }
    fn ok(&self, args: &[&str]) -> String {
        let (c, o) = self.afk(args);
        assert_eq!(c, 0, "{args:?}: {o}");
        o
    }
    fn library(&self) {
        let cube = |h| fixture::cube(50.0, h, 100.0, 1.0, true, true);
        for (p, h) in [("SM_Bld_GuardTower_01", 900.0), ("SM_Bld_GuardTower_02", 800.0), ("SM_Bld_GuardTower_Destroyed_01", 300.0), ("SM_Prop_Crate_01", 100.0)] {
            self.put(&format!("lib/models/fort-pack/FBX/{p}.fbx"), &cube(h));
        }
        self.put("lib/models/fort-pack/Prefabs/SM_Prop_Crate_01.prefab", b"x");
        self.put("lib/models/fort-pack/Textures/atlas.png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x02\0\0\0\x01\0");
        self.put("lib/models/fort-pack/License.txt", b"CC0");
        self.put("lib/audio/noise-pack/rifle_shot_far.wav", &fixture::wav_bytes(1500));
        self.put("lib/ui/hud-pack/Icons/ICON_Skull.png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x40\0\0\0\x40");
        // a second copy of the same file in another pack
        self.put("lib/models/other-pack/FBX/SM_Prop_Crate_01.fbx", &cube(100.0));
        self.ok(&["add", self.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
        self.ok(&["index"]);
    }
    fn id(&self, q: &str) -> String { self.ok(&["find", q]).lines().nth(1).unwrap()[..8].to_string() }
}

#[test]
fn find_measures_and_folds() {
    let b = Box_::new("find");
    b.library();
    let o = b.ok(&["find", "guard tower", "crate"]);
    // node scale doubles the 0.5 m width, and the turned parent swaps it with the depth
    assert!(o.contains("SM_Bld_GuardTower_01  fort-pack  1.0x9.0x1.0m  2 variants\n"), "what choosing needs: {o}");
    let id = &o[o.find("  SM_Bld_GuardTower_01").unwrap() - 8..][..8];
    assert!(b.ok(&["show", id]).contains("SM_Bld_GuardTower_01  fort-pack  1.0x9.0x1.0m  12 tri  col: 1 mesh  2 variants  [fbx]  has: destroyed"), "show says the rest");
    // a filter by triangles or colliders says what it filtered by
    assert!(b.ok(&["find", "guard tower", "-t", "100"]).contains("1.0x9.0x1.0m  12 tri  2 variants"));
    assert!(b.ok(&["find", "guard tower", "-c"]).contains("1.0x9.0x1.0m  col: 1 mesh  2 variants"));
    assert!(!o.contains("GuardTower_02"), "variants are one result: {o}");
    assert!(o.contains("GuardTower_Destroyed_01  fort-pack") && o.contains("  broken\n") && !o.contains("twin"), "{o}");
    assert_eq!(o.matches("SM_Prop_Crate_01").count(), 1, "the same file in two packs is one result: {o}");
    // synonym, joined word, sound, size filter
    assert!(b.ok(&["find", "watchtower"]).contains("GuardTower"));
    assert!(b.ok(&["find", "guardtower"]).contains("GuardTower"));
    assert!(b.ok(&["find", "distant gun", "-k", "sound"]).contains("rifle_shot_far  noise-pack  sound  1.5s"));
    assert!(b.ok(&["find", "skull icon", "-k", "ui"]).contains("64x64px"));
    let o = b.ok(&["find", "crate", "tower", "--with", "broken"]);
    assert!(o.contains("GuardTower") && !o.contains("Crate"), "only things that also come broken: {o}");
    assert_eq!(b.afk(&["find", "tower", "-b"]).0, 2, "--with broken says it");
    // a texture named like a model does not outrank it
    b.put("lib/models/fort-pack/Textures/Crate.png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x02\0\0\0\x01\0");
    b.ok(&["index"]);
    let o = b.ok(&["find", "crate"]);
    assert!(o.lines().nth(1).unwrap().contains("SM_Prop_Crate_01"), "{o}");
    assert!(o.contains("texture"), "{o}");
    let o = b.ok(&["find", "guard tower", "-s", "2..4"]);
    assert!(o.contains("Destroyed") && !o.contains("Tower_01  fort-pack  1.0x9.0"), "{o}");
}

#[test]
fn nothing_good_says_so() {
    let b = Box_::new("none");
    b.library();
    let (c, o) = b.afk(&["find", "purple submarine periscope"]);
    assert_eq!(c, 1);
    assert!(o.contains("nothing matches") && o.contains("no asset has: purple, submarine, periscope"), "{o}");
    let (c, o) = b.afk(&["find", "crate of exploding pineapples"]);
    assert_eq!(c, 1, "{o}");
    assert!(o.contains("no good match; closest:") && o.contains("SM_Prop_Crate_01"), "{o}");
}

#[test]
fn what_is_missing_is_said() {
    let b = Box_::new("said");
    b.library();
    b.put("lib/models/fort-pack/FBX/SM_Prop_Cave_Wall_01.fbx", &fixture::cube(50.0, 70.0, 100.0, 1.0, true, true));
    b.put("lib/models/fort-pack/FBX/SM_Prop_Cornerstone_01.fbx", &fixture::cube(50.0, 71.0, 100.0, 1.0, true, true));
    for i in 0..4 { b.put(&format!("lib/models/fort-pack/FBX/SM_Prop_Treasure_{i}.fbx"), &fixture::cube(50.0, 80.0 + i as f64, 100.0, 1.0, true, true)); }
    b.put("lib/audio/noise-pack/crate_drop.wav", &fixture::wav_bytes(900));
    b.put("lib/audio/noise-pack/skeleton_enemy_die.wav", &fixture::wav_bytes(901));
    b.put("lib/models/dungeon-pack/FBX/SM_Env_Wall_01.fbx", &fixture::cube(50.0, 72.0, 100.0, 1.0, true, true));
    b.ok(&["index"]);
    // how many have every word, of which kind; what does not is below a line and says what it lacks
    let o = b.ok(&["find", "crate drop"]);
    assert!(o.starts_with("# crate drop: 1 match\n") && o.lines().nth(1).unwrap().contains("crate_drop"), "{o}");
    let (_, after) = o.split_once("-- these do not:\n").unwrap();
    assert!(after.contains("SM_Prop_Crate_01") && after.contains("(no drop)"), "{o}");
    assert!(!o.lines().nth(1).unwrap().contains('('), "{o}");
    assert!(!b.ok(&["find", "cavern enemy", "-n", "9"]).contains("not shown"), "what is shown is not said to be left out");
    let o = b.ok(&["find", "crate"]);
    assert!(o.starts_with("# crate: 2 match (model 1, sound 1)\n") && o.lines().nth(1).unwrap().contains("SM_Prop_Crate_01") && !o.contains("--"), "{o}");
    // a word like it is not the word
    let o = b.ok(&["find", "cavern wall"]);
    assert!(o.starts_with("# cavern wall: nothing has every word itself; near:") && o.contains("SM_Prop_Cave_Wall_01") && o.contains("(cave for cavern)"), "{o}");
    let o = b.ok(&["find", "corner"]);
    assert!(o.contains("near:") && o.contains("(cornerstone for corner)"), "what only starts with a word is not it: {o}");
    assert!(b.ok(&["find", "tower"]).contains("match") && !b.ok(&["find", "tower"]).contains("for tower"), "a guardtower is a tower");
    // a thing's own word and its pack's beat a word like it in the name
    let o = b.ok(&["find", "dungeon wall", "-k", "model"]);
    assert!(o.starts_with("# dungeon wall: 1 match\n") && o.lines().nth(1).unwrap().contains("dungeon-pack"), "{o}");
    assert!(b.afk(&["find", "fort", "-k", "model"]).1.starts_with("# fort: no good match; closest:"), "a pack's name alone is no match");
    // another kind that all but one word finds
    let o = b.afk(&["find", "enemy dungeon", "-n", "1"]).1;
    assert!(o.contains("(no dungeon)") && o.contains("not shown: 2 model without \"enemy\""), "{o}");
    // but not when -k was not given and the thing asked for is found in the kind shown
    let o = b.ok(&["find", "treasure enemy", "-n", "1"]);
    assert!(o.contains("skeleton_enemy_die") && !o.contains("not shown"), "{o}");
    // a slip of the finger
    assert!(b.afk(&["find", "tresure"]).1.contains("no asset has: tresure (is it treasure?)"));
    assert!(!b.afk(&["find", "periscope"]).1.contains("is it"));
    let o = b.ok(&["find", "cavern wall", "--json"]);
    assert!(o.contains("\"match\":\"near\"") && o.contains("\"near\":{\"cavern\":\"cave\"}") && o.contains("\"lacks\":[]"), "{o}");
    assert_eq!(o.matches('{').count(), o.matches('}').count());
}

#[test]
fn three_letters_that_only_start_a_word_are_not_that_word() {
    let b = Box_::new("short-word");
    b.library();
    for (i, n) in ["warning_horn", "battle_horn", "gunshot_close", "running_loop", "oiled_hinge"].iter().enumerate() {
        b.put(&format!("lib/audio/noise-pack/{n}.wav"), &fixture::wav_bytes(1000 + i as u32));
    }
    b.ok(&["index"]);
    let o = b.afk(&["find", "war horn"]).1;
    assert!(o.starts_with("# war horn: nothing has every word itself; near:") && o.contains("warning_horn") && o.contains("(no war)") && !o.contains("warning for war"), "a warning is no war: {o}");
    assert!(o.lines().any(|l| l.contains("battle_horn") && l.contains("(battle for war)")) && o.find("battle_horn") < o.find("warning_horn"), "a battle horn is the war horn asked for: {o}");
    // the rest is a word of its own, or an ending of this one
    for (q, name) in [("gun", "gunshot_close"), ("run", "running_loop"), ("oil", "oiled_hinge")] {
        let o = b.ok(&["find", q]);
        assert!(o.lines().any(|l| l.contains(name) && l.contains(&format!("for {q})"))), "{q}: {o}");
    }
}

#[test]
fn packs_are_named_or_said_to_be_missing() {
    let b = Box_::new("packs");
    b.library();
    b.put("lib/models/fort-pack-two/FBX/SM_Prop_Crate_02.fbx", &fixture::cube(50.0, 90.0, 100.0, 1.0, true, true));
    for n in ["Torch", "Torch_Wall"] { b.put(&format!("lib/models/fort-pack-two/FBX/SM_Prop_{n}_01.fbx"), &fixture::cube(50.0, 91.0 + n.len() as f64, 100.0, 1.0, true, true)); }
    b.ok(&["index"]);
    // a whole name is that pack alone; words are every pack with them, which are named
    let o = b.ok(&["find", "crate", "-k", "model", "-p", "fort-pack"]);
    assert!(o.starts_with("# crate") && !o.contains("fort-pack-two"), "{o}");
    let o = b.ok(&["find", "crate", "-k", "model", "-p", "fort"]);
    assert!(o.starts_with("in 2 packs: fort-pack, fort-pack-two\n") && o.contains("SM_Prop_Crate_02"), "{o}");
    assert!(b.ok(&["find", "crate", "-p", "two"]).starts_with("in pack: fort-pack-two\n"));
    let (c, o) = b.afk(&["find", "crate", "-p", "fort castle"]);
    assert!(c == 2 && o.contains("no pack's name or label has: fort castle; some of it: fort-pack, fort-pack-two"), "{o}");
    let (c, o) = b.afk(&["packs", "zzz"]);
    assert!(c == 2 && o.contains("no pack's name or label has: zzz; afk packs lists them all"), "{o}");
    let o = b.ok(&["packs", "sounds"]);
    assert!(o.starts_with("no pack is called sounds; the packs with sound, most first:\nnoise-pack  1 sound"), "{o}");
    // what a pack is about, and what it ships though another pack is listed for it
    assert!(b.ok(&["packs", "two"]).contains("  about: torch"), "{}", b.ok(&["packs", "two"]));
    // what most of its things measure does not help choose a pack: only its head line and what it is about are said
    let p = b.dir.join("home/packs.tsv");
    let t: String = std::fs::read_to_string(&p).unwrap().lines().map(|l| if l.starts_with("fort-pack-two\t") { format!("{l}; model: mostly near 12 triangles; texture: grey 75%\n") } else { format!("{l}\n") }).collect();
    std::fs::write(&p, t).unwrap();
    let o = b.ok(&["packs", "two"]);
    assert!(o.contains("  about: torch") && o.lines().skip(1).all(|l| l.starts_with("  about: ")), "{o}");
    assert!(b.ok(&["packs", "other"]).contains("other-pack  1 model"));
    assert!(b.ok(&["sheet", "-p", "fort-pack", "-k", "model", "--brief", "-o", "s.png"]).matches("SM_Prop_Crate").count() == 1);
    assert!(b.ok(&["help"]).len() < 1500 && b.ok(&["help", "all"]).contains("afk reject"));
    // the short help is for picking; engines not yet checked come last, under their own heading
    let h = b.ok(&["help"]);
    for c in ["theme", "packs", "find", "sheet", "show", "like", "pick", "get"] { assert!(h.contains(&format!("\n  afk {c} ")), "{c}: {h}"); }
    assert!(!h.contains("afk score") && !h.contains("afk describe"), "{h}");
    let all = b.ok(&["help", "all"]);
    let (on, off) = all.split_once("\nexperimental:\n").unwrap_or_else(|| panic!("{all}"));
    assert!(!on.contains("migrate") && !all.contains("unreal") && on.contains("--for godot"), "{on}");
    assert!(off.contains("afk migrate") && off.contains("--for unity|gltf"), "{off}");
}

#[test]
fn json_is_json() {
    let b = Box_::new("json");
    b.library();
    let o = b.ok(&["find", "guard tower", "crate", "--json"]);
    assert!(o.starts_with("[{\"question\":\"guard tower\",\"match\":\"strong\"") && o.trim_end().ends_with("]}]"), "{o}");
    assert_eq!(o.matches('{').count(), o.matches('}').count());
    assert!(o.contains("\"size\":[1.000,9.000,1.000]") && o.contains("\"also_in\":[\"other-pack\"]"), "{o}");
}

#[test]
fn get_copies_model_texture_and_credit() {
    let b = Box_::new("get");
    b.library();
    let id = b.id("guard tower");
    let o = b.ok(&["get", &id[..6], "art"]);
    let d = b.dir.join("game/art");
    assert!(d.join("SM_Bld_GuardTower_01.fbx").is_file() && d.join("atlas.png").is_file(), "{o}");
    let credit = std::fs::read_to_string(d.join("CREDITS.md")).unwrap();
    assert!(credit.contains("- SM_Bld_GuardTower_01 from fort-pack (see License.txt in the pack)"), "{credit}");
    // a second time changes nothing, and never overwrites what the game edited
    std::fs::write(d.join("atlas.png"), b"mine").unwrap();
    assert!(b.ok(&["get", &id, "art"]).contains("already there"));
    assert_eq!(std::fs::read(d.join("atlas.png")).unwrap(), b"mine");
    assert_eq!(std::fs::read_to_string(d.join("CREDITS.md")).unwrap(), credit);
}

#[cfg(unix)]
#[test]
fn a_get_never_writes_into_a_source() {
    let b = Box_::new("into-source");
    b.library();
    let (tower, crate_id) = (b.id("guard tower"), b.id("crate"));
    let fbx = b.dir.join("lib/models/fort-pack/FBX/SM_Bld_GuardTower_01.fbx");
    let was = std::fs::read(&fbx).unwrap();
    std::os::unix::fs::symlink(b.dir.join("lib/models"), b.dir.join("game/linked")).unwrap();
    let lib = b.dir.join("lib");
    let into = [lib.join("models/fort-pack/FBX"), lib.clone(), b.dir.clone(), b.dir.join("game/linked/fort-pack"), lib.join("models/new/../fort-pack/FBX")];
    for d in &into {
        for extra in [&[][..], &["--force"][..], &["--for", "godot", "--force"][..]] {
            let mut args = vec!["get", tower.as_str(), d.to_str().unwrap()];
            args.extend_from_slice(extra);
            let (c, o) = b.afk(&args);
            assert!(c == 2 && o.contains("never writes to a source"), "{d:?} {extra:?}: {o}");
        }
    }
    let (c, o) = b.afk(&["get", &crate_id, "ok", "--credits", lib.join("CREDITS.md").to_str().unwrap()]);
    assert!(c == 2 && o.contains("never writes to a source"), "{o}");
    let (c, o) = b.afk(&["migrate", lib.join("models/fort-pack").to_str().unwrap(), lib.join("models/fort-pack/godot").to_str().unwrap(), "--to", "godot"]);
    assert!(c == 2 && o.contains("never writes to a source"), "{o}");
    assert_eq!(std::fs::read(&fbx).unwrap(), was, "the library's file is as it was");
    assert!(!lib.join("models/fort-pack/FBX/CREDITS.md").exists() && !lib.join("models/fort-pack/FBX/.afk").exists() && !lib.join("CREDITS.md").exists() && !lib.join("models/fort-pack/godot").exists());
    assert!(!b.dir.join("game/ok").exists(), "nothing written when one place is refused");
}

#[test]
fn a_get_that_fails_part_way_says_and_notes_what_it_wrote() {
    let b = Box_::new("part-way");
    b.library();
    let (tower, shot, crate_id) = (b.id("guard tower"), b.id("rifle shot"), b.ok(&["find", "skull", "-k", "ui"]).lines().nth(1).unwrap()[..8].to_string());
    std::fs::remove_file(b.dir.join("lib/audio/noise-pack/rifle_shot_far.wav")).unwrap();
    for (dest, extra) in [("a", &["--for", "godot"][..]), ("b", &[][..])] {
        let (c, o) = b.afk(&[&["get", &tower, &shot, &crate_id, dest][..], extra].concat());
        let d = b.dir.join("game").join(dest);
        assert!(c == 2 && o.contains("not got rifle_shot_far: ") && o.contains("1 of 3 not got") && o.contains("SM_Bld_GuardTower_01.fbx") && o.contains("ICON_Skull"), "{dest}: {o}");
        let m = std::fs::read_to_string(b.dir.join("game/.afk/assets.tsv")).unwrap_or_default();
        assert!(m.contains(&format!("\t{dest}\t{dest}/")) && !m.contains(&shot), "{dest}: {m}{o}");
        let credits = std::fs::read_to_string(d.join("CREDITS.md")).unwrap_or_default();
        assert!(credits.contains("SM_Bld_GuardTower_01") && credits.contains("ICON_Skull") && !credits.contains("rifle"), "{dest}: {credits}");
        // again is safe: what is there is kept, the rest is said again
        let (c, o) = b.afk(&[&["get", &tower, &shot, &crate_id, dest][..], extra].concat());
        assert!(c == 2 && o.contains("already there") && !o.contains("wrote ") && !o.contains("copied "), "{dest}: {o}");
    }
}

#[cfg(unix)]
#[test]
fn get_writes_under_dest_alone_and_a_retry_keeps_what_is_there() {
    use std::os::unix::fs::symlink;
    let b = Box_::new("dest");
    b.library();
    let tower = b.id("guard tower");
    let away = b.dir.join("away");
    b.put("away/theirs.png", b"theirs");
    // a link in DEST that leads out of it is never written through, with --force or without, by a copy or an engine's writer
    for (dest, link, extra) in [("out", "atlas.png", &[][..]), ("out2", "CREDITS.md", &[][..]), ("out3", "SM_Bld_GuardTower_01.fbx.import", &["--for", "godot"][..])] {
        std::fs::create_dir_all(b.dir.join("game").join(dest)).unwrap();
        symlink(away.join("theirs.png"), b.dir.join("game").join(dest).join(link)).unwrap();
        for force in [false, true] {
            let mut args = vec!["get", tower.as_str(), dest];
            args.extend_from_slice(extra);
            if force { args.push("--force"); }
            let (c, o) = b.afk(&args);
            assert!(c != 0 && o.contains("leads out of"), "{dest} {force}: {o}");
        }
    }
    assert_eq!(std::fs::read_dir(&away).unwrap().count(), 1, "nothing written outside DEST");
    assert_eq!(std::fs::read(away.join("theirs.png")).unwrap(), b"theirs");
    // a retry keeps what the game changed, and adds to the credits it keeps
    b.put("game/g/CREDITS.md", b"- our own music\n");
    b.ok(&["get", &tower, "g", "--for", "godot"]);
    let import = b.dir.join("game/g/SM_Bld_GuardTower_01.fbx.import");
    std::fs::write(&import, b"edited").unwrap();
    let o = b.ok(&["get", &tower, "g", "--for", "godot"]);
    assert!(o.contains("already there") && std::fs::read(&import).unwrap() == b"edited", "{o}");
    let credits = std::fs::read_to_string(b.dir.join("game/g/CREDITS.md")).unwrap();
    assert!(credits.starts_with("- our own music\n") && credits.matches("SM_Bld_GuardTower_01 from fort-pack").count() == 1, "{credits}");
}

#[test]
fn get_keeps_a_manifest_in_the_game_and_gets_it_again_for_another_engine() {
    let b = Box_::new("manifest");
    b.library();
    let (tower, crate_id) = (b.id("guard tower"), b.id("crate"));
    b.put("game/project.godot", b"[application]\n");
    let o = b.ok(&["get", &tower, "assets/kit", "--for", "godot", "--collider"]);
    let m = b.dir.join("game/.afk/assets.tsv");
    assert!(o.contains(&format!("manifest {}: 1 line", m.display())), "{o}");
    b.ok(&["get", &crate_id, "assets/props", "--as", "fbx"]);
    // the same id and engine again replaces its line; kept as they were, the files keep the options they were made with
    b.ok(&["get", &tower, "assets/kit", "--for", "godot", "--collider", "--fit", "tight"]);
    assert!(std::fs::read_to_string(&m).unwrap().contains("\t--collider\t"));
    b.ok(&["get", &tower, "assets/kit", "--for", "godot", "--collider", "--fit", "tight", "--force"]);
    let t = std::fs::read_to_string(&m).unwrap();
    let rows: Vec<Vec<&str>> = t.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').collect()).collect();
    assert_eq!(rows.len(), 2, "{t}");
    let r = &rows[0];
    assert!(r[0] == tower && r[1] == "model" && r[2] == "SM_Bld_GuardTower_01" && r[3] == "fort-pack" && r[4] == "godot" && r[5] == "assets/kit" && r[7] == "--collider --fit=tight" && r[8].len() == 10, "{t}");
    assert!(r[6].split(';').any(|p| p == "assets/kit/SM_Bld_GuardTower_01.fbx") && r[6].contains("assets/kit/SM_Bld_GuardTower_01_body.tscn"), "{t}");
    assert!(rows[1][0] == crate_id && rows[1][4] == "-" && rows[1][5] == "assets/props" && rows[1][6].contains("assets/props/SM_Prop_Crate_01.fbx") && rows[1][7] == "--as=fbx", "{t}");
    // again for another engine: each into the folder it went to, without what only Godot takes
    let o = b.ok(&["get", "--again", "--for", "unity"]);
    assert!(o.contains("SM_Bld_GuardTower_01: --collider left out, not for unity") && o.contains("again: 1 for unity into"), "{o}");
    assert!(b.dir.join("game/assets/kit/SM_Bld_GuardTower_01.fbx.meta").is_file() && b.dir.join("game/assets/props/SM_Prop_Crate_01.fbx.meta").is_file(), "{o}");
    let t = std::fs::read_to_string(&m).unwrap();
    assert_eq!(t.lines().filter(|l| l.contains("\tunity\t")).count(), 2, "{t}");
    assert_eq!(t.lines().filter(|l| l.contains("\tgodot\t")).count(), 1, "the line it was got again from stays: {t}");
    // or all into one folder
    let o = b.ok(&["get", "--again", ".", "--for", "gltf", "--into", "gl"]);
    assert!(b.dir.join("game/gl/assets/kit/SM_Bld_GuardTower_01.glb").is_file() && b.dir.join("game/gl/assets/props/SM_Prop_Crate_01.glb").is_file(), "each keeps its folder: {o}");
    // a line that leads out of the game, and one the library no longer has, are said and passed over; the rest are got
    let t = std::fs::read_to_string(&m).unwrap();
    let props = t.lines().find(|l| l.starts_with(&crate_id) && l.contains("\tunity\t")).unwrap().to_string();
    let mut bad = t.clone();
    let abs = b.dir.join("abs").display().to_string();
    for (id, dest) in [("deadbeef", "assets/props"), ("0badf00d", "../outside"), ("0badf00e", abs.as_str())] { bad.push_str(&props.replacen(&crate_id, id, 1).replacen("\tassets/props\t", &format!("\t{dest}\t"), 1)); bad.push('\n'); }
    std::fs::write(&m, &bad).unwrap();
    std::fs::remove_dir_all(b.dir.join("game/assets/props")).unwrap();
    let (c, o) = b.afk(&["get", "--again", "--for", "godot"]);
    assert!(c == 1 && o.contains("deadbeef") && o.contains("\"../outside\" is not a folder of the game") && o.contains(&format!("{abs:?} is not a folder")) && o.contains("again: 3 not got"), "{o}");
    assert!(b.dir.join("game/assets/props/SM_Prop_Crate_01.prefab").is_file() || b.dir.join("game/assets/props/SM_Prop_Crate_01.fbx").is_file(), "the good one in the same folder is got: {o}");
    assert!(!b.dir.join("outside").exists() && !b.dir.join("abs").exists());
    assert_ne!(b.afk(&["get", "--again", "--for", "unity", "--collider"]).0, 0);
    // with no project above DEST, the game is where its .afk is, else its git root, as for the game's log
    std::fs::remove_file(b.dir.join("game/project.godot")).unwrap();
    b.ok(&["get", &crate_id, "loose"]);
    assert!(std::fs::read_to_string(&m).unwrap().contains(&format!("{crate_id}\tmodel\tSM_Prop_Crate_01\tfort-pack\t-\tloose\tloose/SM_Prop_Crate_01.prefab")));
    std::fs::remove_dir_all(b.dir.join("game/.afk")).unwrap();
    b.ok(&["get", &crate_id, "loose/deeper", "--as", "fbx"]);
    assert!(m.is_file() && !b.dir.join("game/loose/deeper/.afk").exists(), "the git root, not DEST");
    b.ok(&["reject", &crate_id, "--why", "look"]);
    assert!(b.dir.join("game/.afk/log.tsv").is_file(), "the game's log is in the same folder");
    let (c, o) = b.afk(&["get", "--again", "loose", "--for", "gltf"]);
    assert!(c == 0 && o.contains("again: 1 for gltf"), "found from any folder of the game: {o}");
    assert_ne!(b.afk(&["get", "--again", b.dir.join("empty").to_str().unwrap(), "--for", "godot"]).0, 0, "nothing to get again");
}

#[cfg(unix)]
#[test]
fn a_get_into_a_game_writes_nothing_outside_it_through_a_link_or_a_hard_link() {
    let b = Box_::new("receiving");
    b.library();
    let crate_id = b.id("crate");
    b.put("game/project.godot", b"[application]\n");
    b.ok(&["get", &crate_id, "assets/props", "--as", "fbx"]);
    // another game, whose assets folder is a link to a folder outside it
    std::fs::create_dir_all(b.dir.join("new/.git")).unwrap();
    std::fs::create_dir_all(b.dir.join("away")).unwrap();
    std::os::unix::fs::symlink(b.dir.join("away"), b.dir.join("new/assets")).unwrap();
    let (c, o) = b.afk(&["get", "--again", "--for", "godot", "--into", b.dir.join("new").to_str().unwrap()]);
    assert!(c != 0 && o.contains("is not a folder of the game"), "{o}");
    assert_eq!(std::fs::read_dir(b.dir.join("away")).unwrap().count(), 0, "{o}");
    // a file forced over is a new file: one hard linked to it elsewhere stays as it was
    let theirs = b.dir.join("theirs.fbx");
    std::fs::write(&theirs, b"theirs").unwrap();
    let ours = b.dir.join("game/assets/props/SM_Prop_Crate_01.fbx");
    std::fs::remove_file(&ours).unwrap();
    std::fs::hard_link(&theirs, &ours).unwrap();
    b.ok(&["get", &crate_id, "assets/props", "--as", "fbx", "--force"]);
    assert_eq!(std::fs::read(&theirs).unwrap(), b"theirs");
    assert_ne!(std::fs::read(&ours).unwrap(), b"theirs");
    let tower = b.id("guard tower");
    b.ok(&["get", &tower, "conv", "--for", "unity"]);
    let made = b.dir.join("game/conv/SM_Bld_GuardTower_01.fbx");
    std::fs::remove_file(&made).unwrap();
    std::fs::hard_link(&theirs, &made).unwrap();
    b.ok(&["get", &tower, "conv", "--for", "unity", "--force"]);
    assert_ne!(std::fs::read(&made).unwrap(), b"theirs");
    assert_eq!(std::fs::read(&theirs).unwrap(), b"theirs");
}

#[test]
fn get_for_an_engine_shapes_what_it_is_asked_to_or_says_it_did_not() {
    let b = Box_::new("shaped");
    b.put("lib/ui/hud-pack/Icons/ICON_Heart.png", &fixture::png(64, 64, |x, y| if (8..56).contains(&x) && (8..56).contains(&y) { [200, 40, 40, 255] } else { [0; 4] }));
    let st: Vec<i16> = (0..44100).map(|i| ((i as f32 * 0.05).sin() * 8000.0) as i16).collect();
    b.put("lib/audio/noise-pack/door_slam.wav", &fixture::wav(44100, 2, &st));
    b.put("lib/models/brick-pack/Textures/Brick_Albedo.tga", &fixture::tga(16, 16, |x, _| [x as u8 * 16, 90, 60, 255]));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
    b.ok(&["index"]);
    let heart = b.ok(&["find", "heart", "-k", "ui"]).lines().nth(1).unwrap()[..8].to_string();
    let door = b.ok(&["find", "door slam", "-k", "sound"]).lines().nth(1).unwrap()[..8].to_string();
    for engine in ["godot", "unity"] {
        let o = b.ok(&["get", &heart, &door, engine, "--for", engine, "--side", "32", "--mono", "--rate", "22050"]);
        let d = b.dir.join("game").join(engine);
        let png = std::fs::read(d.join("ICON_Heart.png")).unwrap_or_default();
        let (w, h) = (u32::from_be_bytes(png[16..20].try_into().unwrap()), u32::from_be_bytes(png[20..24].try_into().unwrap()));
        assert!(w <= 32 && h <= 32 && std::fs::read_to_string(d.join("sprites.json")).unwrap_or_default().contains(&heart), "{engine}: {w}x{h} {o}");
        let wav = std::fs::read(d.join("door_slam.wav")).unwrap();
        assert!(u16::from_le_bytes([wav[22], wav[23]]) == 1 && u32::from_le_bytes(wav[24..28].try_into().unwrap()) == 22050, "{engine}: {o}");
        assert!(o.contains("door_slam: made ") && o.contains("ICON_Heart: made cut to what is drawn"), "{o}");
        let m = std::fs::read_to_string(b.dir.join("game/.afk/assets.tsv")).unwrap();
        let line = |id: &str| m.lines().find(|l| l.starts_with(id) && l.contains(&format!("\t{engine}\t{engine}\t"))).unwrap().split('\t').nth(7).unwrap().to_string();
        assert!(line(&heart) == "--side=32" && line(&door) == "--mono --rate=22050", "each line notes what shaped it: {m}");
        assert!(std::fs::read_to_string(d.join("CREDITS.md")).unwrap().lines().any(|l| l.starts_with("- door_slam from noise-pack") && l.contains("(changed: ")), "{engine}");
    }
    let brick = b.ok(&["find", "brick", "-k", "texture"]).lines().nth(1).unwrap()[..8].to_string();
    let o = b.ok(&["get", &brick, "t", "--for", "godot", "--as", "png"]);
    assert!(std::fs::read(b.dir.join("game/t/Brick_Albedo.png")).unwrap_or_default().starts_with(b"\x89PNG") && o.contains("TGA to PNG"), "{o}");
    // what none of them can take is said to be left out and not noted; what cannot be done is an error
    let o = b.ok(&["get", &door, "s2", "--for", "godot", "--side", "32"]);
    assert!(o.contains("--side: left out") && std::fs::read_to_string(b.dir.join("game/.afk/assets.tsv")).unwrap().lines().any(|l| l.starts_with(&door) && l.contains("\ts2\t") && !l.contains("--side")), "{o}");
    for bad in [&["--for", "unity", "--real-size"][..], &["--fit", "tight"], &["--limbs"]] {
        let (c, o) = b.afk(&[&["get", &door, "s3"][..], bad].concat());
        assert!(c == 2 && (o.contains("goes with") || o.contains("collider's")), "{bad:?}: {o}");
    }
}

#[test]
fn the_manifest_notes_the_shaping_that_was_done_and_no_other() {
    let b = Box_::new("done");
    // a sprite and a sound of Unity's own, each with its note
    b.put("lib/ui/u-pack/Assets/Icons/ICON_Star.png", &fixture::png(64, 64, |x, y| if (8..56).contains(&x) && (8..56).contains(&y) { [200, 200, 40, 255] } else { [0; 4] }));
    b.put("lib/ui/u-pack/Assets/Icons/ICON_Star.png.meta", b"fileFormatVersion: 2\nguid: 0123456789abcdef0123456789abcdef\n");
    let st: Vec<i16> = (0..44100).map(|i| ((i as f32 * 0.05).sin() * 8000.0) as i16).collect();
    b.put("lib/ui/u-pack/Assets/Sounds/door_slam.wav", &fixture::wav(44100, 2, &st));
    b.put("lib/ui/u-pack/Assets/Sounds/door_slam.wav.meta", b"fileFormatVersion: 2\nguid: 1123456789abcdef0123456789abcdef\n");
    b.ok(&["add", b.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
    b.ok(&["index"]);
    let star = b.ok(&["find", "star", "-k", "ui"]).lines().nth(1).unwrap()[..8].to_string();
    let door = b.ok(&["find", "door slam", "-k", "sound"]).lines().nth(1).unwrap()[..8].to_string();
    let o = b.ok(&["get", &star, &door, "u", "--for", "unity", "--side", "32", "--mono"]);
    let png = std::fs::read(b.dir.join("game/u/ICON_Star.png")).unwrap_or_else(|_| panic!("{o}"));
    let w = u32::from_be_bytes(png[16..20].try_into().unwrap());
    let wav = std::fs::read(b.dir.join("game/u/door_slam.wav")).unwrap();
    assert!(w <= 32 && u16::from_le_bytes([wav[22], wav[23]]) == 1, "what was asked is done, or not noted: {w} px {o}");
    let m = b.dir.join("game/.afk/assets.tsv");
    let opts = |id: &str, dest: &str| std::fs::read_to_string(&m).unwrap().lines().find(|l| l.starts_with(id) && l.contains(&format!("\t{dest}\t"))).unwrap().split('\t').nth(7).unwrap().to_string();
    assert!(opts(&star, "u") == "--side=32" && opts(&door, "u") == "--mono", "{}", std::fs::read_to_string(&m).unwrap());
    // a file kept as it was is not noted as shaped again
    let o = b.ok(&["get", &door, "u", "--for", "unity", "--rate", "22050"]);
    assert!(o.contains("already there") && opts(&door, "u") == "--mono", "{o}{}", std::fs::read_to_string(&m).unwrap());
    b.ok(&["get", &door, "plain", "--mono"]);
    b.ok(&["get", &door, "plain", "--rate", "22050"]);
    assert_eq!(opts(&door, "plain"), "--mono");
}

#[test]
fn a_get_that_fails_part_way_notes_and_says_what_it_wrote() {
    let b = Box_::new("partway");
    b.library();
    b.put("lib/ui/hud-pack/Icons/ICON_Blank.png", &fixture::png(16, 16, |_, _| [0; 4]));
    b.ok(&["index"]);
    let (crate_id, tower) = (b.id("crate"), b.id("guard tower"));
    let m = b.dir.join("game/.afk/assets.tsv");
    let noted = |id: &str, dest: &str| std::fs::read_to_string(&m).unwrap_or_default().lines().any(|l| l.starts_with(id) && l.contains(&format!("\t{dest}\t")));
    // a picture it needs cannot be put where it goes: the model it did copy is said, noted and credited
    std::fs::create_dir_all(b.dir.join("game/a/atlas.png")).unwrap();
    let (c, o) = b.afk(&["get", &crate_id, "a", "--as", "fbx"]);
    assert!(c == 2 && o.contains("copied a/SM_Prop_Crate_01.fbx") && noted(&crate_id, "a") && b.dir.join("game/a/CREDITS.md").is_file(), "{c} {o}");
    // the credits cannot be written: what was got is still noted, and the get fails
    b.put("game/afile", b"x");
    let (c, o) = b.afk(&["get", &tower, "t", "--for", "godot", "--credits", b.dir.join("game/afile/CREDITS.md").to_str().unwrap()]);
    assert!(c == 2 && noted(&tower, "t"), "{c} {o}");
    // a file an engine's copy needs cannot be written: what was written is noted
    std::fs::create_dir_all(b.dir.join("game/u/SM_Bld_GuardTower_01_body.tscn")).unwrap();
    let (c, o) = b.afk(&["get", &tower, "u", "--for", "godot", "--collider"]);
    assert!(c == 2 && o.contains("wrote u/SM_Bld_GuardTower_01.fbx") && noted(&tower, "u"), "{c} {o}");
    // a sprite that cannot be made ready is a failure, not a get that made none
    let blank = b.ok(&["find", "blank", "-k", "ui"]).lines().nth(1).unwrap()[..8].to_string();
    let (c, o) = b.afk(&["get", &blank, "s", "--side", "32"]);
    assert!(c == 2 && o.contains("nothing is drawn"), "{c} {o}");
}

#[test]
fn a_model_given_as_it_is_brings_what_it_needs() {
    let b = Box_::new("companions");
    let pic = fixture::png(8, 8, |x, _| [x as u8 * 30, 90, 60, 255]);
    // an OBJ with its materials file and a picture that file names, in a folder beside it
    b.put("lib/models/obj-pack/Hut.obj", b"mtllib Hut.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl Wood\nf 1 2 3\n");
    b.put("lib/models/obj-pack/Hut.mtl", b"newmtl Wood\nKd 1 1 1\nmap_Kd -s 1 1 1 maps/wood.png\nmap_Bump ../../escape.png\n");
    b.put("lib/models/obj-pack/maps/wood.png", &pic);
    // a rigged glTF whose mesh and picture are files of their own
    let mut bin = Vec::new();
    for v in [0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] { bin.extend(v.to_le_bytes()); }
    b.put("lib/models/rig-pack/Imp.bin", &bin);
    b.put("lib/models/rig-pack/imp.png", &pic);
    b.put("lib/models/rig-pack/Imp.gltf", br#"{"asset":{"version":"2.0"},"buffers":[{"uri":"Imp.bin","byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
        "images":[{"uri":"imp.png"}],"nodes":[{"mesh":0,"name":"Imp","skin":0,"children":[1]},{"name":"Bone"}],"skins":[{"joints":[1]}],"scenes":[{"nodes":[0]}]}"#);
    b.ok(&["add", b.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
    b.ok(&["index"]);
    let hut = b.ok(&["find", "hut", "-k", "model"]).lines().nth(1).unwrap()[..8].to_string();
    let imp = b.ok(&["find", "imp", "-k", "model"]).lines().nth(1).unwrap()[..8].to_string();
    for engine in ["godot", "unity"] {
        let o = b.ok(&["get", &hut, engine, "--for", engine]);
        let d = b.dir.join("game").join(engine);
        assert!(d.join("Hut.obj").is_file() && d.join("Hut.mtl").is_file() && d.join("maps/wood.png").is_file(), "{engine}: {o}");
        assert!(o.contains("../../escape.png") && !b.dir.join("game/escape.png").exists(), "{engine}: a picture outside its folder is said and left: {o}");
    }
    let o = b.ok(&["get", &imp, "u", "--for", "unity"]);
    let d = b.dir.join("game/u");
    assert!(d.join("Imp.gltf").is_file() && d.join("Imp.bin").is_file() && d.join("imp.png").is_file(), "{o}");
}

#[test]
fn get_follows_godot_paths() { godot_get("tscn", true); }
#[test]
fn get_follows_godot_paths_without_a_project_file() { godot_get("tscn-bare", false); }
fn godot_get(name: &str, project: bool) {
    let b = Box_::new(name);
    if project { b.put("lib/models/p/project.godot", b""); }
    b.put("lib/models/p/Meshes/hut.res", b"RSRC");
    b.put("lib/models/p/Mat/wood.tres", b"[ext_resource path=\"res://Tex/wood.png\"]");
    b.put("lib/models/p/Tex/wood.png", b"x");
    b.put("lib/models/p/Prefabs/Hut.tscn", b"[gd_scene]\n[ext_resource type=\"Mesh\" path=\"res://Meshes/hut.res\" id=\"1\"]\n[ext_resource type=\"Material\" path=\"res://Mat/wood.tres\" id=\"2\"]\n[ext_resource type=\"Script\" path=\"res://../../secret.gd\" id=\"3\"]\n");
    b.put("lib/secret.gd", b"no");
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let o = b.ok(&["get", &b.id("hut"), "art"]);
    assert!(o.contains("only resolve when DEST is in a Godot project"), "{o}");
    for f in ["Prefabs/Hut.tscn", "Meshes/hut.res", "Mat/wood.tres", "Tex/wood.png"] { assert!(b.dir.join("game/art").join(f).is_file(), "{f}: {o}"); }
    b.put("game/proj/project.godot", b"");
    let o2 = b.ok(&["get", &b.id("hut"), "proj"]);
    assert!(!o2.contains("Godot project") && !o2.contains("now start at"), "{o2}");
    assert!(std::fs::read_to_string(b.dir.join("game/proj/Prefabs/Hut.tscn")).unwrap().contains("path=\"res://Meshes/hut.res\""));
    assert!(!b.dir.join("secret.gd").exists() && !b.dir.join("game/secret.gd").exists() && !o.contains("copied art/../"), "{o}");
}

#[test]
fn get_finds_godot_paths_in_another_letter_case() {
    for project in [true, false] {
        let b = Box_::new(if project { "tscn-case" } else { "tscn-case-bare" });
        if project { b.put("lib/models/p/project.godot", b""); }
        b.put("lib/models/p/models/hut.res", b"RSRC");
        b.put("lib/models/p/Prefabs/Hut.tscn", b"[gd_scene]\n[ext_resource type=\"Mesh\" path=\"res://Models/Hut.res\" id=\"1\"]\n");
        b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
        b.ok(&["index"]);
        let o = b.ok(&["get", &b.id("hut"), "art"]);
        // it goes where the scene says, so Godot finds it where case matters too
        let names: Vec<String> = std::fs::read_dir(b.dir.join("game/art")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(names.contains(&"Models".to_string()) && !names.contains(&"models".to_string()), "{names:?}: {o}");
        let inside: Vec<String> = std::fs::read_dir(b.dir.join("game/art/Models")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(inside, ["Hut.res"], "{o}");
        assert!(!o.contains("not found in the pack: "), "{o}");
    }
}

#[test]
fn get_deep_in_a_godot_project_says_where_its_paths_now_start() {
    let b = Box_::new("tscn-deep");
    b.put("lib/models/p/project.godot", b"");
    b.put("lib/models/p/Meshes/hut.res", b"RSRC res://Mat/wood.tres");
    b.put("lib/models/p/Mat/wood.tres", b"[ext_resource path=\"res://Tex/wood.png\"]");
    b.put("lib/models/p/Tex/wood.png", b"x");
    b.put("lib/models/p/Prefabs/Hut.tscn", b"[gd_scene]\n[ext_resource type=\"Mesh\" path=\"res://Meshes/hut.res\" id=\"1\"]\n[ext_resource type=\"Material\" path=\"res://Mat/wood.tres\" id=\"2\"]\n[ext_resource type=\"Script\" path=\"res://scripts/hut.gd\" id=\"3\"]\n");
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    b.put("game/project.godot", b"");
    b.put("game/assets/kit/Tex/old.tres", b"[ext_resource path=\"res://Tex/old.png\"]");
    let o = b.ok(&["get", &b.id("hut"), "assets/kit"]);
    let hut = std::fs::read_to_string(b.dir.join("game/assets/kit/Prefabs/Hut.tscn")).unwrap();
    assert!(hut.contains("path=\"res://assets/kit/Meshes/hut.res\"") && hut.contains("path=\"res://assets/kit/Mat/wood.tres\""), "{hut}\n{o}");
    assert!(hut.contains("path=\"res://scripts/hut.gd\""), "a path to the game's own folder stays: {hut}");
    assert!(std::fs::read_to_string(b.dir.join("game/assets/kit/Mat/wood.tres")).unwrap().contains("res://assets/kit/Tex/wood.png"));
    assert_eq!(std::fs::read_to_string(b.dir.join("game/assets/kit/Tex/old.tres")).unwrap(), "[ext_resource path=\"res://Tex/old.png\"]", "what was there is not touched");
    assert!(o.contains("now start at res://assets/kit/") && o.contains("binary") && o.contains("Meshes/hut.res"), "{o}");
    assert!(!o.contains("only resolve"), "{o}");
    // again: what is already there is left as it is, rewritten once
    let o = b.ok(&["get", &b.id("hut"), "assets/kit"]);
    assert!(!o.contains("now start at"), "{o}");
    assert!(!std::fs::read_to_string(b.dir.join("game/assets/kit/Prefabs/Hut.tscn")).unwrap().contains("assets/kit/assets/kit"));
}

#[test]
fn rejecting_hides_in_this_game_only() {
    let b = Box_::new("reject");
    b.library();
    let id = b.id("crate");
    assert_eq!(b.afk(&["reject", &id]).0, 2, "a reason is asked for");
    b.ok(&["reject", &id, "--why", "look", "--note", "too\tclean"]);
    assert!(Path::new(&b.dir.join("game/.afk/log.tsv")).is_file(), "kept at the root of the game");
    assert!(!b.afk(&["find", "crate"]).1.contains("SM_Prop_Crate_01"));
    assert!(b.ok(&["find", "crate", "--all"]).contains("SM_Prop_Crate_01"));
    b.ok(&["unreject", &id]);
    assert!(b.ok(&["find", "crate"]).contains("SM_Prop_Crate_01"));
    b.ok(&["reject", &id, "--why", "need"]);
    assert!(b.ok(&["find", "crate"]).contains("SM_Prop_Crate_01"), "wrong for one need only");
    b.ok(&["want", "a", "periscope"]);
    assert!(b.ok(&["log"]).contains("a periscope"));
}

#[test]
fn games_mark_what_they_use() {
    let b = Box_::new("game");
    b.library();
    b.put("game/art/SM_Prop_Crate_01.glb", b"x");
    b.put("game/art/Own_Thing.glb", b"x");
    b.put("game/.gitignore", b"build/\n");
    b.put("game/build/Built_Thing.glb", b"x");
    b.ok(&["add", b.dir.join("game").to_str().unwrap(), "--name", "mygame", "--game"]);
    b.ok(&["index"]);
    assert!(b.ok(&["find", "crate"]).contains("in game: mygame"));
    assert!(b.ok(&["find", "own thing"]).contains("Own_Thing"));
    assert!(!b.afk(&["find", "built thing"]).1.contains("Built_Thing"));
    let o = b.afk(&["find", "guard tower", "-g"]).1;
    assert!(!o.contains("GuardTower"), "{o}");
}

#[test]
fn reindex_sees_changes_and_keeps_ids() {
    let b = Box_::new("again");
    b.library();
    let id = b.id("guard tower");
    let o = b.ok(&["index"]);
    assert!(!o.contains("to measure"), "nothing changed, nothing opened: {o}");
    b.put("lib/models/fort-pack/FBX/SM_Bld_GuardTower_01.fbx", &fixture::cube(50.0, 1234.0, 100.0, 1.0, false, false));
    std::fs::remove_file(b.dir.join("lib/audio/noise-pack/rifle_shot_far.wav")).unwrap();
    let o = b.ok(&["index"]);
    assert!(o.contains("1 files to measure"), "{o}");
    assert!(b.ok(&["show", &id]).contains("1.0x12x1.0m"));
    assert!(!b.afk(&["find", "rifle shot"]).1.contains("rifle_shot_far"));
    assert!(!std::fs::read_to_string(b.dir.join("home/facts.tsv")).unwrap().contains("rifle"));
    // a library that is not connected must not empty the index
    std::fs::rename(b.dir.join("lib"), b.dir.join("away")).unwrap();
    assert_eq!(b.afk(&["index"]).0, 2);
    assert!(b.ok(&["find", "guard tower"]).contains(&id));
}

#[test]
fn catalogue_and_labels() {
    let b = Box_::new("list");
    b.library();
    // a pack named in full: what it holds
    let o = b.ok(&["packs", "fort-pack"]);
    assert!(o.starts_with("# fort-pack: ") && o.contains("Bld_GuardTower x2 1.0x9.0x1.0,") && o.contains("Prop_Crate 1.0x1.0x1.0"), "{o}");
    assert!(b.ok(&["packs", "fort"]).starts_with("fort-pack  "), "words: the packs that have them");
    // words after a pack's name: what has them all, or, when nothing does, what has any
    let o = b.ok(&["packs", "fort-pack", "guard", "tower"]);
    assert!(o.starts_with("# fort-pack: 2 designs\n") && o.contains("GuardTower") && !o.contains("Crate"), "{o}");
    let o = b.ok(&["packs", "fort-pack", "crate", "tower"]);
    assert!(o.contains("with any of: crate tower") && o.contains("GuardTower") && o.contains("Crate"), "{o}");
    for gone in ["ls", "list"] { assert_eq!(b.afk(&[gone, "fort-pack"]).0, 2, "one name a command"); }
    b.ok(&["label", "fort-pack", "medieval", "low", "poly"]);
    b.ok(&["index", "--names"]);
    assert!(b.ok(&["packs", "medieval"]).contains("fort-pack"));
    assert!(b.ok(&["find", "crate", "-p", "medieval"]).contains("Crate"));
    assert!(!b.ok(&["packs"]).is_empty());
}

#[test]
fn mistakes_are_explained() {
    let b = Box_::new("oops");
    assert!(b.afk(&["find", "x"]).1.contains("no index yet"));
    assert!(b.afk(&["index"]).1.contains("no folders yet"));
    b.library();
    for (a, want) in [(vec!["find", "x", "--nope"], "no option --nope"), (vec!["find", "x", "-k", "hat"], "kinds are"), (vec!["find", "x", "-s", "big"], "write 8..14"),
        (vec!["show", "zzzz"], "no asset"), (vec!["fly"], "no command fly"), (vec!["get", "1"], "usage")] {
        let (c, o) = b.afk(&a);
        assert!(c == 2 && o.contains(want), "{a:?}: {o}");
    }
    std::fs::write(b.dir.join("home/index.bin"), b"AFKIDX02 cut short").unwrap();
    assert!(b.afk(&["find", "crate"]).1.contains("run afk index"));
}

#[test]
fn models_saved_at_the_wrong_scale_are_marked() {
    let b = Box_::new("scale");
    let things = [("Barrel", 100.0), ("Crate", 120.0), ("Tower", 900.0), ("Fence", 200.0), ("Truck", 600.0)];
    // sizes differ a little, so no two packs hold the same file
    for i in 0..6 {
        for (n, h) in things { b.put(&format!("lib/models/pack{i}/S{i}/{n}.fbx"), &fixture::cube(50.0 + i as f64, h, 60.0, 1.0, true, true)); }
    }
    for (n, h) in things { b.put(&format!("lib/models/tiny/T/{n}.fbx"), &fixture::cube(0.5, h / 100.0, 0.6, 1.0, true, true)); }
    // nothing in this one measures right, so what cannot be told is wrong too
    for (n, h) in things { b.put(&format!("lib/models/wee/W/{n}.fbx"), &fixture::cube(0.51, h / 100.0, 0.6, 1.0, true, true)); }
    b.put("lib/models/wee/W/Gizmo.fbx", &fixture::cube(1.0, 1.1, 1.0, 1.0, true, true));
    b.put("lib/models/tiny/Crate_Right.fbx", &fixture::cube(90.0, 130.0, 60.0, 1.0, true, true));
    b.put("lib/models/tiny/Oddity.fbx", &fixture::cube(1.0, 1.0, 1.0, 1.0, true, true));
    b.put("lib/models/pack1/Tower_Toy.fbx", &fixture::cube(1.0, 2.0, 1.0, 1.0, true, true));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let all = b.ok(&["find", "tower", "-n", "20"]);
    let of = |p: &str, n: &str| b.ok(&["find", n, "-n", "20", "-p", p]).lines().find(|l| l.split("  ").nth(1) == Some(n)).unwrap().to_string();
    assert!(of("tiny", "Tower").contains("x100?"), "{all}");
    assert!(!of("pack1", "Tower_Toy").contains('?') && !of("pack1", "Tower").contains('?'), "one small model in a good pack is not a wrong scale");
    assert!(!of("tiny", "Crate_Right").contains('?'), "a right one in a mixed pack is left alone");
    assert!(of("wee", "Gizmo").contains("x100?"));
    assert!(of("tiny", "Oddity").contains("scale?"));
    // the size asked for is the size it should be, and a model at the right size comes first
    assert!(b.ok(&["find", "tower", "-p", "tiny", "-s", "8..10"]).contains("Tower"));
    assert_eq!(b.afk(&["find", "tower", "-p", "tiny", "-s", "0.05..0.2"]).0, 1);
    assert!(!all.lines().nth(1).unwrap().contains("x100?"), "{all}");
}

#[test]
fn colliders_are_fitted_and_written() {
    let b = Box_::new("collider");
    let mut o = String::from("o top\n");
    let mut k = 0;
    for (c, h) in [([0.0, 1.0, 0.0], [1.0, 0.05, 0.6]), ([-0.9, 0.48, 0.0], [0.05, 0.48, 0.5])] {
        for i in 0..8 { let s = |b: i32| if i >> b & 1 == 1 { 1.0 } else { -1.0 }; o += &format!("v {} {} {}\n", c[0] + s(0) * h[0], c[1] + s(1) * h[1], c[2] + s(2) * h[2]); }
        for q in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] { o += &format!("f {} {} {} {}\n", q[0] + 1 + k, q[1] + 1 + k, q[2] + 1 + k, q[3] + 1 + k); }
        k += 8;
    }
    b.put("game/table.obj", o.as_bytes());
    let t = b.ok(&["collider", "table.obj", "--fit", "tight", "--godot", "table.tscn"]);
    assert_eq!(t.matches("box  at").count(), 2, "{t}");
    assert!(t.contains("size 2,0.1,1.2") && t.contains("centre of mass"), "{t}");
    let s = std::fs::read_to_string(b.dir.join("game/table.tscn")).unwrap();
    assert!(s.matches("BoxShape3D").count() == 2 && s.contains("size = Vector3(2, 0.1, 1.2)"), "{s}");
    assert_eq!(b.afk(&["collider", "table.obj", "--godot", "table.tscn"]).0, 2);
    assert!(b.ok(&["collider", "table.obj", "--json", "--max", "1"]).starts_with("{\"shapes\":[{\"shape\":"));
    // a measured model from the library, by its id
    b.library();
    let f = b.ok(&["find", "crate", "-k", "model", "--json"]);
    let id = f.split("\"id\":\"").nth(1).unwrap().split('"').next().unwrap();
    assert!(b.ok(&["collider", id]).contains("box  at"));
}

/// Every file under a folder.
fn walk(d: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(d).into_iter().flatten().flatten().flat_map(|e| if e.path().is_dir() { walk(&e.path()) } else { vec![e.path()] }).collect()
}
/// The size and place of every box in a scene `--collider` wrote.
fn boxes(s: &str) -> Vec<([f32; 3], [f32; 3])> {
    let three = |l: &str| { let v: Vec<f32> = l.split_once('(').unwrap().1.trim_end_matches(')').split(", ").map(|x| x.parse().unwrap()).collect(); [v[v.len() - 3], v[v.len() - 2], v[v.len() - 1]].map(|x| (x * 100.0).round() / 100.0) };
    let sizes = s.lines().filter(|l| l.starts_with("size = Vector3(")).map(three);
    sizes.zip(s.split("parent=\"Body\"]\n").skip(1).map(|n| three(n.lines().next().unwrap()))).collect()
}

#[test]
fn get_for_godot_can_add_a_body_of_fitted_shapes() {
    let b = Box_::new("body");
    let mut o = String::from("o top\n");
    for (k, (c, h)) in [([0.0, 1.0, 0.0], [1.0, 0.05, 0.6]), ([-0.9, 0.48, 0.0], [0.05, 0.48, 0.5])].into_iter().enumerate() {
        for i in 0..8 { let s = |b: i32| if i >> b & 1 == 1 { 1.0 } else { -1.0 }; o += &format!("v {} {} {}\n", c[0] + s(0) * h[0], c[1] + s(1) * h[1], c[2] + s(2) * h[2]); }
        for q in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] { o += &format!("f {} {} {} {}\n", q[0] + 1 + k * 8, q[1] + 1 + k * 8, q[2] + 1 + k * 8, q[3] + 1 + k * 8); }
    }
    b.put("lib/models/shed-pack/Models/Bench_01.obj", o.as_bytes());
    // saved at a hundredth of its size, which its Unity import settings put right; it brings a collision mesh Godot does not make
    b.put("lib/models/shed-pack/Models/Block_01.fbx", &fixture::cube(50.0, 100.0, 100.0, 1.0, true, true));
    b.put("lib/models/shed-pack/Models/Block_01.fbx.meta", b"guid: 12121212121212121212121212121212\nModelImporter:\n  globalScale: 100\n  useFileScale: 1\n");
    for (g, p, c, n) in unity_project() { b.put(&format!("lib/models/kit/{p}"), &c); b.put(&format!("lib/models/kit/{p}.meta"), format!("fileFormatVersion: 2\nguid: {g}\n{n}").as_bytes()); }
    b.put("lib/audio/noise-pack/rifle_shot_far.wav", &fixture::wav_bytes(300));
    b.put("game/project.godot", b"config_version=5\n");
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let read = |p: &str| std::fs::read_to_string(b.dir.join("game").join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));

    let bench = b.id("bench");
    let o = b.ok(&["get", &bench, "a", "--for", "godot", "--collider", "--fit", "tight"]);
    assert!(o.contains("Bench_01: fitted 2 shapes, 95% within ") && o.contains("place res://a/Bench_01_body.tscn"), "{o}");
    let s = read("a/Bench_01_body.tscn");
    // Godot brings an OBJ in as a mesh, so the scene shows it with a node of its own
    assert!(s.contains("[ext_resource type=\"ArrayMesh\" path=\"res://a/Bench_01.obj\" id=\"model\"]") && s.contains("[node name=\"Model\" type=\"MeshInstance3D\" parent=\".\"]\nmesh = ExtResource(\"model\")") && s.contains("[node name=\"Body\" type=\"StaticBody3D\" parent=\".\"]"), "{s}");
    assert!(boxes(&s).iter().any(|x| x.0 == [2.0, 0.1, 1.2] && x.1 == [0.0, 1.0, 0.0]), "{s}");
    std::fs::write(b.dir.join("game/a/Bench_01_body.tscn"), "mine").unwrap();
    b.ok(&["get", &bench, "a", "--for", "godot", "--collider"]);
    assert_eq!(read("a/Bench_01_body.tscn"), "mine", "what is there is kept");
    b.ok(&["get", &bench, "still", "--for", "godot", "--collider", "--still", "--max", "1"]);
    assert!(read("still/Bench_01_body.tscn").contains("ConcavePolygonShape3D"), "one shape is not close, so its own triangles");

    let block = b.id("block");
    let o = b.ok(&["get", &block, "b", "--for", "godot", "--collider"]);
    assert!(o.contains("Block_01: x100 in its import settings") && o.contains("Block_01: its collision shapes (1 mesh) are not made by Godot from this file, so new ones are fitted"), "{o}");
    assert!(read("b/Block_01.fbx.import").contains("nodes/root_scale=100"), "the model comes in as large as the library says");
    let s = read("b/Block_01_body.tscn");
    assert!(s.contains("[node name=\"Model\" parent=\".\" instance=ExtResource(\"model\")]"), "{s}");
    // one box as large as the model is once Godot scales it: the cube is 1 x 1 x 1 m before
    assert_eq!(boxes(&s).iter().map(|x| x.0).collect::<Vec<_>>(), [[100.0, 100.0, 100.0]], "{s}");
    assert!(b.ok(&["collider", &block]).contains("size 100,100,100"), "the size the index says, not the file's own");

    // what has shapes of its own keeps them
    let hut = b.id("hut");
    let o = b.ok(&["get", &hut, "c", "--for", "godot", "--collider"]);
    assert!(o.contains("its own collision shapes (1 box), kept; place res://c/"), "{o}");
    assert!(!walk(&b.dir.join("game/c")).iter().any(|p| p.to_string_lossy().ends_with("_body.tscn")), "{o}");

    let o = b.ok(&["get", &b.id("rifle"), "d", "--for", "godot", "--collider"]);
    assert!(o.contains("--collider is for models, and it is a sound"), "{o}");
    for bad in [&["--collider"][..], &["--for", "unity", "--collider"], &["--for", "godot", "--collider", "--limbs"]] {
        let (c, o) = b.afk(&[&["get", &bench, "e"][..], bad].concat());
        assert!(c == 2 && o.contains("--collider"), "{bad:?}: {o}");
    }
}

/// A mesh that turns about a point away from where it was made lies about that point once a prefab stands it, whether
/// Godot moved it there already (it does when the mesh grows about the same point) or the scene has to.
#[test]
fn a_prefab_stands_a_pivoted_mesh_once() {
    for grows in [true, false] {
        let b = Box_::new("pivot");
        let fbx = "a1".repeat(16);
        let put = |rel: &str, c: &[u8], g: &str, note: &str| { b.put(&format!("lib/models/kit/Assets/{rel}"), c); b.put(&format!("lib/models/kit/Assets/{rel}.meta"), format!("fileFormatVersion: 2\nguid: {g}\n{note}").as_bytes()); };
        put("Models/Lid.fbx", &fixture::stood(grows), &fbx, "ModelImporter:\n  fileIDToRecycleName:\n    4300000: Lid\n");
        let own = format!("%YAML 1.1\n--- !u!1 &1\nGameObject:\n  m_Name: Shut\n  m_IsActive: 1\n--- !u!4 &2\nTransform:\n  m_GameObject: {{fileID: 1}}\n  m_Father: {{fileID: 0}}\n--- !u!33 &3\nMeshFilter:\n  m_GameObject: {{fileID: 1}}\n  m_Mesh: {{fileID: 4300000, guid: {fbx}, type: 3}}\n--- !u!23 &4\nMeshRenderer:\n  m_GameObject: {{fileID: 1}}\n  m_Enabled: 1\n  m_Materials: []\n");
        put("Prefabs/Shut.prefab", own.as_bytes(), &"b2".repeat(16), "");
        let hard = own.replace("m_Name: Shut", "m_Name: Hard") + &format!("--- !u!64 &5\nMeshCollider:\n  m_GameObject: {{fileID: 1}}\n  m_IsTrigger: 0\n  m_Convex: 1\n  m_Mesh: {{fileID: 4300000, guid: {fbx}, type: 3}}\n");
        put("Prefabs/Hard.prefab", hard.as_bytes(), &"c3".repeat(16), "");
        let held = format!("%YAML 1.1\n--- !u!1001 &100100000\nPrefabInstance:\n  m_Modification:\n    m_TransformParent: {{fileID: 0}}\n    m_Modifications:\n    - target: {{fileID: -8679921383154817045, guid: {fbx}, type: 3}}\n      propertyPath: m_Name\n      value: Ajar\n      objectReference: {{fileID: 0}}\n  m_SourcePrefab: {{fileID: 100100000, guid: {fbx}, type: 3}}\n");
        put("Prefabs/Ajar.prefab", held.as_bytes(), &"d4".repeat(16), "");
        b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
        b.ok(&["index"]);
        let read = |p: &str| std::fs::read_to_string(b.dir.join("game").join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
        for name in ["Shut", "Ajar"] {
            b.ok(&["get", name, "got", "--for", "godot", "--collider"]);
            let scene = read(&format!("got/Prefabs/{name}.tscn"));
            // Godot's mesh is already about the point when it also grows about it
            assert_eq!(scene.contains("transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, -2.5, -0.5, -0.5)"), !grows, "{grows} {name}: {scene}");
            assert_eq!(scene.contains("transform = "), !grows, "{grows} {name}: {scene}");
            let body = read(&format!("got/Prefabs/{name}_body.tscn"));
            assert_eq!(boxes(&body), [([1.0, 1.0, 1.0], [0.0, 0.0, 0.0])], "{grows} {name}: {body}");
        }
        b.ok(&["get", "Hard", "got", "--for", "godot"]);
        let hull = std::fs::read_to_string(walk(&b.dir.join("game/got")).into_iter().find(|p| p.to_string_lossy().ends_with(".hull.tres")).unwrap()).unwrap();
        let points: Vec<f32> = hull.split_once("PackedVector3Array(").unwrap().1.split(')').next().unwrap().split(", ").map(|x| x.parse().unwrap()).collect();
        assert!(points.iter().all(|x| (x.abs() - 0.5).abs() < 1e-4), "{grows}: a mesh collider lies about the point too: {hull}");
    }
}

#[test]
fn sheets_show_sprites_and_get_makes_them_ready() {
    let b = Box_::new("sheet");
    b.library();
    for (p, s) in [("ui/hud-pack/Frames/SPR_Frame_Steel.png", fixture::frame_png(64, 32, 6)), ("ui/hud-pack/Frames/SPR_Frame_Rust.png", fixture::frame_png(48, 48, 4)), ("ui/zoo-pack/SPR_Frame_Zebra.png", fixture::frame_png(40, 40, 4))] { b.put(&format!("lib/{p}"), &s); }
    b.ok(&["index"]);
    let o = b.ok(&["sheet", "steel frame", "skull", "-n", "1", "-o", "s.png"]);
    assert!(o.contains("  1  ") && o.contains("SPR_Frame_Steel"), "{o}");
    assert!(o.contains("white: tint it, stretches, borders left 6 right 6 top 6 bottom 6"), "{o}");
    assert!(o.contains("not a picture that can be read"), "a damaged picture is said, not fatal: {o}");
    assert!(std::fs::read(b.dir.join("game/s.png")).unwrap().starts_with(b"\x89PNG"));
    let o = b.ok(&["sheet", "-p", "hud", "-o", "p.png", "--on", "check"]);
    assert!(o.contains("Steel") && o.contains("Rust") && !o.contains("Zebra"), "{o}");
    assert!(b.ok(&["sheet", "frame"]).contains("sheet: "), "with no -o it picks its own file");
    assert_eq!(b.afk(&["sheet", "frame", "-o", "x.png", "--on", "purple"]).0, 2);
    let (steel, rust, zebra) = (b.id("steel frame"), b.id("rust frame"), b.id("zebra frame"));
    assert!(b.ok(&["show", &steel]).contains("borders left 6"));
    // several at once
    b.ok(&["get", &steel, &rust, "art"]);
    assert!(b.dir.join("game/art/SPR_Frame_Steel.png").is_file() && b.dir.join("game/art/SPR_Frame_Rust.png").is_file());
    assert_eq!(b.afk(&["get", &steel]).0, 2);
    // by name, and only by the whole name
    assert!(b.ok(&["show", "spr_frame_steel"]).contains(&steel));
    assert_eq!(b.afk(&["show", "SPR_Frame"]).0, 2);
    assert!(b.ok(&["show", &steel, "--json"]).contains("\"sprite\":{\"drawn\":[0,0,64,32],\"tint\":true"), "facts are in the json too");
    // made ready: cut, made small, with its borders
    b.ok(&["get", &steel, &rust, "ready", "--side", "32"]);
    let j = std::fs::read_to_string(b.dir.join("game/ready/sprites.json")).unwrap();
    assert!(j.contains("\"SPR_Frame_Steel\": {") && j.contains("\"px\":[32,16]") && j.contains("\"across\":[3,3],\"down\":[3,3]"), "{j}");
    assert!(j.contains("\"SPR_Frame_Rust\": {") && j.contains("\"px\":[32,32]"), "{j}");
    let png = std::fs::read(b.dir.join("game/ready/SPR_Frame_Steel.png")).unwrap();
    assert_eq!(&png[16..26], &[0, 0, 0, 32, 0, 0, 0, 16, 8, 6], "32 by 16, still see-through");
    let o = b.ok(&["get", &steel, &rust, "ready", "--side", "32"]);
    assert!(o.contains("already there ready/SPR_Frame_Steel.png") && !o.contains("made "), "{o}");
    b.ok(&["get", &zebra, "ready", "--side", "16"]);
    let j = std::fs::read_to_string(b.dir.join("game/ready/sprites.json")).unwrap();
    assert!(j.matches("\"id\"").count() == 3, "what was there is kept: {j}");
    // credits go where they are wanted
    b.ok(&["get", &rust, "ready", "--side", "24", "--force", "--credits", "CREDITS.txt"]);
    assert!(std::fs::read_to_string(b.dir.join("game/CREDITS.txt")).unwrap().contains("SPR_Frame_Rust"));
}
#[test]
fn still_things_get_one_shape_or_their_own_triangles() {
    let b = Box_::new("still");
    let boxes = |v: &[([f64; 3], [f64; 3])]| {
        let mut o = String::from("o x\n");
        for (k, (c, h)) in v.iter().enumerate() {
            for i in 0..8 { let s = |b: i32| if i >> b & 1 == 1 { 1.0 } else { -1.0 }; o += &format!("v {} {} {}\n", c[0] + s(0) * h[0], c[1] + s(1) * h[1], c[2] + s(2) * h[2]); }
            for q in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] { o += &format!("f {} {} {} {}\n", q[0] + 1 + k * 8, q[1] + 1 + k * 8, q[2] + 1 + k * 8, q[3] + 1 + k * 8); }
        }
        o
    };
    b.put("game/crate.obj", boxes(&[([0.0; 3], [1.0, 1.0, 1.0])]).as_bytes());
    b.put("game/steps.obj", boxes(&[([0.0, 0.0, 0.0], [2.0, 0.1, 1.0]), ([-1.8, 1.0, 0.0], [0.2, 1.0, 1.0]), ([1.8, 1.0, 0.0], [0.2, 1.0, 1.0])]).as_bytes());
    assert!(b.ok(&["collider", "crate.obj", "--still"]).starts_with("box  at"));
    let t = b.ok(&["collider", "steps.obj", "--still", "--godot", "steps.tscn"]);
    assert!(t.contains("mesh  36 triangles, 24 points") && !t.contains("box  at"), "{t}");
    let s = std::fs::read_to_string(b.dir.join("game/steps.tscn")).unwrap();
    assert!(s.contains("ConcavePolygonShape3D") && s.contains("load_steps=2"), "{s}");
    assert_eq!(s.split("PackedVector3Array(").nth(1).unwrap().split(')').next().unwrap().split(',').count(), 36 * 9);
    assert!(b.ok(&["collider", "steps.obj", "--still", "--json"]).contains("\"mesh\":{\"points\":[["));
}

#[test]
fn finishes_fold_cards_sink_and_long_packs_are_summed_up() {
    let b = Box_::new("fold");
    for f in ["Clean", "Underlay", "Outline"] { b.put(&format!("lib/ui/hud-pack/Icons/ICON_Flag_{f}.png"), &fixture::frame_png(20 + f.len() as u32, 20, 3)); }
    b.put("lib/models/air-pack/FBX/Plane_Card.fbx", &fixture::cube(900.0, 0.1, 900.0, 1.0, true, true));
    b.put("lib/models/air-pack/FBX/Small_Plane_01.fbx", &fixture::cube(800.0, 300.0, 900.0, 1.0, true, true));
    let pad = fixture::frame_png(32, 32, 5);
    for p in ["aa-pack", "zz-pack"] { b.put(&format!("lib/ui/{p}/Input/ICON_Pad_LB.png"), &pad); }
    for i in 0..400 { b.put(&format!("lib/ui/big-pack/Set{}/ICON_Thing_{}_Name.png", i % 3, (b'a' + (i % 26) as u8) as char).replace("_Name", &format!("_{}x", "q".repeat(1 + i / 26))), &fixture::frame_png(16, 16, 1 + (i % 5) as u32)); }
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let o = b.ok(&["find", "flag", "-k", "ui"]);
    assert!(o.matches("ICON_Flag").count() == 1 && o.contains("3 variants"), "{o}");
    assert_eq!(b.ok(&["sheet", "flag", "--variants", "--brief", "-o", "f.png"]).matches("ICON_Flag").count(), 3);
    let o = b.ok(&["find", "plane", "-k", "model"]);
    assert!(o.lines().nth(1).unwrap().contains("Small_Plane_01"), "{o}");
    let o = b.ok(&["find", "left bumper", "-p", "zz pack"]);
    assert!(o.contains("ICON_Pad_LB  zz-pack"), "the pack that was asked for is the one named: {o}");
    // a pack that fits on a page is named in full, the start its folder's names share said once
    let o = b.ok(&["packs", "big-pack"]);
    assert!(o.contains("Set0 (ICON_..): Thing_a_") && o.matches("Thing_").count() == 400 && !o.contains("ICON_Thing") && o.len() < 14_000, "{o}");
    assert!(b.ok(&["packs", "big-pack", "set1"]).contains("Thing"));
    let o = b.ok(&["sheet", "-p", "big", "--variants", "-o", "g.png"]);
    let more = o.lines().find(|l| !l.starts_with("sheet: ") && !l.ends_with(" sheets")).unwrap();
    // the first line is a sheet even when there are several; how many follows them
    let count = o.lines().nth(4).unwrap();
    assert!(o.starts_with("sheet: ") && o.lines().take(4).all(|l| l.starts_with("sheet: ")) && count.ends_with(" pictures on 4 sheets") && more.ends_with("for the next"), "{o}");
}

#[test]
fn a_long_list_is_cut_and_goes_on() {
    let b = Box_::new("long");
    let word = |mut i: usize| { let mut w = String::new(); for _ in 0..3 { w.push((b'a' + (i % 26) as u8) as char); i /= 26; } w };
    for i in 0..600 { b.put(&format!("lib/ui/wide-pack/Set/ICON_Thing_Called_Something_{}.png", word(i)), &fixture::frame_png(16, 16, 1 + i as u32 % 5)); }
    for i in 0..400 { b.put(&format!("lib/ui/deep-pack/Dir{}/ICON_Thing_Here_{}.png", word(i), word(i)), &fixture::frame_png(16, 16, 1 + i as u32 % 5)); }
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    // few lines that are long, and many that are short
    for (pack, n) in [("wide-pack", 600), ("deep-pack", 400)] {
        let (mut from, mut seen, mut pages) = (1, std::collections::HashSet::new(), 0);
        loop {
            let o = b.ok(&["packs", pack, "thing", "--from", &from.to_string()]);
            assert!(o.len() < 14_000 && o.lines().count() <= 152, "{} bytes, {} lines", o.len(), o.lines().count());
            for w in o.split([' ', ',', '\n']).filter(|w| w.starts_with("Thing_") || w.starts_with("ICON_Thing")) { assert!(seen.insert(w.to_string()), "{w} twice"); }
            pages += 1;
            let Some(l) = o.lines().last().filter(|l| l.contains(" more: --from ")) else { break };
            assert_eq!(l.split(' ').next().unwrap().parse::<usize>().unwrap() + seen.len(), n, "{l}");
            from = l.split("--from ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
        }
        assert!(seen.len() == n && pages > 1, "{pack}: {} in {pages} pages", seen.len());
    }
    // one too long to name one by one, even without sizes, is said by the first word of each name and how many have it
    for i in 0..1500 { b.put(&format!("lib/ui/huge-pack/Set/ICON_{}_Item_Called_Something_Long_{}.png", ["Sword", "Shield", "Potion"][i % 3], word(i)), &fixture::frame_png(16, 16, 1 + i as u32 % 5)); }
    b.ok(&["index"]);
    let o = b.ok(&["packs", "huge-pack"]);
    assert!(o.contains("first word of each") && o.contains("Set (ICON_..): Potion 500, Shield 500, Sword 500") && o.len() < 2000, "{o}");
    // a list of folders is cut the same way
    let o = b.ok(&["packs", "deep-pack"]);
    assert!(o.lines().count() <= 153 && o.contains("250 more: --from 151"), "{o}");
}

#[test]
fn a_kind_alone_is_listed() {
    let b = Box_::new("kind");
    b.library();
    for n in ["Alpha", "Beta", "Gamma", "Delta", "Eta", "Theta", "Iota"] { b.put(&format!("lib/ui/hud-pack/Icons/ICON_{n}.png"), &fixture::frame_png(20, 20, 3)); }
    b.ok(&["index"]);
    let o = b.ok(&["find", "-k", "model"]);
    assert!(o.starts_with("# model: 3 designs\n") && o.contains("SM_Prop_Crate_01") && !o.contains("ICON"), "{o}");
    assert_eq!(o.matches("GuardTower_0").count(), 1, "variants are one result: {o}");
    let o = b.ok(&["find", "-k", "ui"]);
    assert!(o.starts_with("# ui: 8 designs, the first 5; -n for more\n") && o.lines().count() == 6, "{o}");
    assert_eq!(b.ok(&["find", "-k", "ui", "-n", "20"]).lines().count(), 9);
    assert!(b.ok(&["find", "-k", "ui", "--json"]).starts_with("[{\"question\":\"\",\"match\":\"all\""));
    assert!(b.ok(&["find", "-k", "model", "-s", "2..4"]).starts_with("# model: 1 designs\n"));
    // a kind there is none of is said, with words or without
    for a in [vec!["find", "-k", "font"], vec!["find", "stencil", "-k", "font"]] {
        let (c, o) = b.afk(&a);
        assert!(c == 1 && o.contains("there is no font in the library"), "{a:?}: {o}");
    }
    let (c, o) = b.afk(&["find", "-k", "model", "-s", "900.."]);
    assert!(c == 1 && o.contains("nothing matches") && !o.contains("in the library"), "{o}");
    assert_eq!(b.afk(&["find"]).0, 2, "with no kind either, it asks for words");
}

#[test]
fn what_is_only_an_engine_scene_says_so() {
    let b = Box_::new("scene");
    b.library();
    b.put("lib/models/fort-pack/Prefabs/SM_Hut_01.tscn", b"[gd_scene]\n");
    b.put("lib/models/fort-pack/Prefabs/SM_Shed_01.prefab", b"x");
    b.put("lib/models/fort-pack/Prefabs/SM_Shed_01.uasset", b"x");
    b.put("lib/models/fort-pack/Prefabs/FX_Smoke_01.tscn", b"[gd_scene]\n");
    b.put("lib/models/fort-pack/Prefabs/SM_Barn_01.tscn", b"[gd_scene]\n");
    b.put("lib/models/fort-pack/Meshes/SM_Barn_01.obj", b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
    b.ok(&["index"]);
    for (q, only) in [("hut", true), ("shed", true), ("smoke", true), ("barn", false), ("crate", false), ("skull", false), ("rifle", false)] {
        // a find line leaves file formats to show
        let o = b.ok(&["find", q]);
        assert!(!o.contains(" only]"), "{q}: {o}");
        let shown = b.ok(&["show", &first(&o)[..8]]);
        assert_eq!(shown.lines().next().unwrap().contains(" only]"), only, "{q}: {shown}");
        let k = if q == "smoke" { "vfx" } else { "model" };
        if q != "skull" && q != "rifle" {
            let v = vec!["sheet", q, "-k", k, "-n", "1", "-o", "s.png", "--brief"];
            let o = b.ok(&v);
            assert_eq!(o.matches("engine scene only").count(), only as usize, "{v:?}: {o}");
        }
    }
}

const MODEL: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const PAINT: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const HUT: &str = "cccccccccccccccccccccccccccccccc";
/// With a dot for its mesh's name, which Godot takes for a name with an underscore.
fn dotted(mut b: Vec<u8>) -> Vec<u8> {
    let at = b.windows(6).position(|w| w == b"S\x01\0\0\0g").unwrap();
    b[at + 5] = b'.';
    b
}
/// A small Unity project: guid, place, content, what its note adds.
fn unity_project() -> Vec<(&'static str, &'static str, Vec<u8>, &'static str)> {
    let hut = format!("%YAML 1.1\n--- !u!1 &1\nGameObject:\n  m_Component:\n  - component: {{fileID: 2}}\n  m_Name: Hut\n  m_IsActive: 1\n--- !u!4 &2\nTransform:\n  m_GameObject: {{fileID: 1}}\n  m_LocalRotation: {{x: 0, y: 0, z: 0, w: 1}}\n  m_LocalPosition: {{x: 0, y: 0, z: 0}}\n  m_LocalScale: {{x: 1, y: 1, z: 1}}\n  m_Father: {{fileID: 0}}\n--- !u!33 &3\nMeshFilter:\n  m_GameObject: {{fileID: 1}}\n  m_Mesh: {{fileID: 4300000, guid: {MODEL},\n    type: 3}}\n--- !u!23 &4\nMeshRenderer:\n  m_GameObject: {{fileID: 1}}\n  m_Enabled: 1\n  m_Materials:\n  - {{fileID: 2100000, guid: {PAINT}, type: 2}}\n--- !u!65 &5\nBoxCollider:\n  m_GameObject: {{fileID: 1}}\n  m_IsTrigger: 0\n  m_Size: {{x: 1, y: 2, z: 3}}\n  m_Center: {{x: 4, y: 5, z: 6}}\n--- !u!114 &6\nMonoBehaviour:\n  m_GameObject: {{fileID: 1}}\n");
    let yard = format!("%YAML 1.1\n--- !u!1001 &50\nPrefabInstance:\n  m_Modification:\n    m_TransformParent: {{fileID: 0}}\n    m_Modifications:\n    - target: {{fileID: 2, guid: {HUT}, type: 3}}\n      propertyPath: m_LocalPosition.x\n      value: 7\n      objectReference: {{fileID: 0}}\n    - target: {{fileID: 1, guid: {HUT}, type: 3}}\n      propertyPath: m_Name\n      value: Hut by the gate\n      objectReference: {{fileID: 0}}\n  m_SourcePrefab: {{fileID: 100100000, guid: {HUT}, type: 3}}\n--- !u!1001 &60\nPrefabInstance:\n  m_Modification:\n    m_TransformParent: {{fileID: 0}}\n    m_Modifications: []\n  m_SourcePrefab: {{fileID: 100100000, guid: {HUT}, type: 3}}\n");
    vec![
        (MODEL, "Assets/Models/Hut.fbx", dotted(fixture::cube(50.0, 100.0, 100.0, 1.0, true, true)), "ModelImporter:\n  globalScale: 1\n  useFileScale: 1\n"),
        (PAINT, "Assets/Paint/Red.mat", b"%YAML 1.1\n--- !u!21 &2100000\nMaterial:\n  m_Name: Red\n  m_SavedProperties:\n    m_Floats:\n    - _Metallic: 0\n    m_Colors:\n    - _Color: {r: 1, g: 0, b: 0, a: 1}\n".to_vec(), ""),
        ("99999999999999999999999999999999", "Assets/Paint/Coat.mat", b"%YAML 1.1\n--- !u!21 &2100000\nMaterial:\n  m_Name: Coat\n  m_Shader: {fileID: 1, guid: 88888888888888888888888888888888, type: 3}\n  m_SavedProperties:\n    m_TexEnvs:\n    - _ColorMap:\n        m_Texture: {fileID: 1, guid: ffffffffffffffffffffffffffffffff, type: 3}\n        m_Scale: {x: 3, y: 1}\n    - _MainTex:\n        m_Texture: {fileID: 1, guid: 77777777777777777777777777777777, type: 3}\n        m_Scale: {x: 5, y: 1}\n".to_vec(), ""),
        (HUT, "Assets/Prefabs/Hut.prefab", hut.into_bytes(), ""),
        ("dddddddddddddddddddddddddddddddd", "Assets/Scenes/Yard.unity", yard.into_bytes(), ""),
        ("eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee", "Assets/Code/Door.cs", b"class Door {}".to_vec(), ""),
        ("ffffffffffffffffffffffffffffffff", "Assets/Art/wall.png", fixture::frame_png(8, 8, 2), ""),
    ]
}
fn carried(b: &Box_, at: &str) {
    let read = |p: &str| std::fs::read_to_string(b.dir.join(at).join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
    let hut = read("Prefabs/Hut.tscn");
    for want in ["path=\"res://Models/Hut", ".mesh.res\"", "path=\"res://Paint/Red.tres\"", "surface_material_override/0 = ExtResource(", "[node name=\"Body\" type=\"StaticBody3D\"", "size = Vector3(1, 2, 3)", "transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, -4, 5, 6)"] { assert!(hut.contains(want), "{want}\n{hut}"); }
    // the picture its shader before had is gone; the one it has now is there
    let coat = read("Paint/Coat.tres");
    assert!(coat.contains("res://Art/wall.png") && coat.contains("uv1_scale = Vector3(3, 1, 1)"), "{coat}");
    let yard = read("Scenes/Yard.tscn");
    // moved along Unity's x, which is the other way here; the second keeps its place and gets a name of its own
    for want in ["[node name=\"Yard\" type=\"Node3D\"]", "[node name=\"Hut by the gate\" instance=ExtResource(\"1\") parent=\".\"]", "transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, -7, 0, 0)", "[node name=\"Hut\" instance="] { assert!(yard.contains(want), "{want}\n{yard}"); }
    assert_eq!(yard.matches("transform = ").count(), 1, "{yard}");
    let note = read("Models/Hut.fbx.import");
    assert!(note.contains("\"_\": {\n"), "{note}");
    assert!(note.contains("\"save_to_file/enabled\": true") && note.contains("res://Models/Hut"), "{note}");
    assert!(b.dir.join(at).join("Art/wall.png").is_file() && !b.dir.join(at).join("Code").exists());
    assert!(read("migration.txt").contains("1 .cs scripts") && read("migration.txt").contains("1 script components"));
}
#[test]
fn a_unity_project_is_carried_to_godot() {
    let b = Box_::new("migrate");
    for (g, p, c, n) in unity_project() { b.put(&format!("u/{p}"), &c); b.put(&format!("u/{p}.meta"), format!("fileFormatVersion: 2\nguid: {g}\n{n}").as_bytes()); }
    b.put("u/Assets/Models/Man.fbx", &fixture::man());
    b.put("u/Assets/Models/Man.fbx.meta", format!("fileFormatVersion: 2\nguid: {}\n", "ab".repeat(16)).as_bytes());
    b.put("u/Assets/Prefabs/Guard.prefab", format!("%YAML 1.1\n--- !u!1 &1\nGameObject:\n  m_Name: Guard\n--- !u!4 &2\nTransform:\n  m_GameObject: {{fileID: 1}}\n  m_Father: {{fileID: 0}}\n--- !u!137 &3\nSkinnedMeshRenderer:\n  m_GameObject: {{fileID: 1}}\n  m_Enabled: 1\n  m_Materials:\n  - {{fileID: 2100000, guid: {PAINT}, type: 2}}\n  m_Mesh: {{fileID: 4300000, guid: {}, type: 3}}\n", "ab".repeat(16)).as_bytes());
    b.put("u/Assets/Prefabs/Guard.prefab.meta", format!("fileFormatVersion: 2\nguid: {}\n", "bc".repeat(16)).as_bytes());
    let before = std::fs::read_dir(b.dir.join("u/Assets")).unwrap().count();
    let o = b.ok(&["migrate", "../u", "../out", "--to", "godot"]);
    assert!(o.contains("from Unity:") && o.contains("2 models") && o.contains("2 prefabs") && o.contains("1 scenes"), "{o}");
    carried(&b, "out");
    // the pieces of a character where Godot puts them: the skeleton under the node its bones hang from, what hangs on a bone in a holder
    let guard = std::fs::read_to_string(b.dir.join("out/Prefabs/Guard.tscn")).unwrap();
    for (n, up, said) in [("Body", "Man/Skeleton3D", "surface_material_override/0 = "), ("Hat_big", "Man/Skeleton3D/Hat_big", "visible = false"), ("Plume", "Man/Skeleton3D/Hat_big/Hat_big", "visible = false"), ("Post", "Man", "visible = false")] { assert!(guard.contains(&format!("[node name=\"{n}\" parent=\"Man_rig/{up}\"]\n{said}")), "{n}: {guard}"); }
    // its nodes keep their names, whatever they end in
    let note = std::fs::read_to_string(b.dir.join("out/Models/Man.fbx.import")).unwrap();
    assert!(note.contains("nodes/use_name_suffixes=false\nnodes/use_node_type_suffixes=false\n"), "{note}");
    assert_eq!(std::fs::read_dir(b.dir.join("u/Assets")).unwrap().count(), before);
    // an older editor's files: a prefab notes itself, and what is held goes by other names
    for (g, p, c, n) in unity_project() {
        let c = String::from_utf8(c).map_or_else(|e| e.into_bytes(), |t| { let t = t.replace("m_SourcePrefab", "m_ParentPrefab").replace("PrefabInstance:", "Prefab:"); (if p.ends_with(".prefab") { t.replacen("--- !u!1 &1", "--- !u!1001 &100100000\nPrefab:\n  m_Modification:\n    m_TransformParent: {fileID: 0}\n    m_Modifications: []\n  m_ParentPrefab: {fileID: 0}\n  m_RootGameObject: {fileID: 1}\n  m_IsPrefabParent: 1\n--- !u!1 &1", 1) } else { t }).into_bytes() });
        b.put(&format!("old/{p}"), &c);
        b.put(&format!("old/{p}.meta"), format!("fileFormatVersion: 2\nguid: {g}\n{n}").as_bytes());
    }
    let o = b.ok(&["migrate", "../old", "../old-out", "--to", "godot"]);
    assert!(!o.contains("not in the project"), "{o}");
    carried(&b, "old-out");
    // what is there is kept
    std::fs::write(b.dir.join("out/Scenes/Yard.tscn"), "mine").unwrap();
    b.ok(&["migrate", "../u", "../out", "--to", "godot"]);
    assert_eq!(std::fs::read(b.dir.join("out/Scenes/Yard.tscn")).unwrap(), b"mine");
    for (to, said) in [("../u/new/deep", "never writes to a source"), ("../out2", "already")] {
        let (c, o) = b.afk(&["migrate", "../u", to, "--to", if said == "already" { "unity" } else { "godot" }]);
        assert!(c != 0 && o.contains(said), "{o}");
    }
    assert!(!b.dir.join("u/new").exists());
}
#[test]
fn a_material_at_the_top_wearing_a_tiff_is_carried_to_godot_with_a_png() {
    let b = Box_::new("tiff");
    let mat = |skin: &str| format!("%YAML 1.1\n--- !u!21 &2100000\nMaterial:\n  m_Name: Top\n  m_SavedProperties:\n    m_TexEnvs:\n    - _MainTex:\n        m_Texture: {{fileID: 2800000, guid: {skin}, type: 3}}\n");
    let (skin, torn) = ("ab".repeat(16), "cd".repeat(16));
    for (g, p, c) in [(&skin, "Skin.tif", fixture::tiff(4, 2, |x, y| [x as u8 * 60, y as u8 * 200, 9, 255 - x as u8])), (&torn, "Torn.tif", b"II*\0torn".to_vec()), (&"12".repeat(16), "Top.mat", mat(&skin).into_bytes()), (&"34".repeat(16), "Under.mat", mat(&torn).into_bytes())] {
        b.put(&format!("u/Assets/{p}"), &c);
        b.put(&format!("u/Assets/{p}.meta"), format!("fileFormatVersion: 2\nguid: {g}\n").as_bytes());
    }
    let o = b.ok(&["migrate", "../u", "../out", "--to", "godot"]);
    let read = |p: &str| std::fs::read(b.dir.join("out").join(p)).unwrap_or_else(|e| panic!("{p}: {e}\n{o}"));
    let top = String::from_utf8(read("Top.tres")).unwrap();
    assert!(top.contains("path=\"res://Skin.png\""), "{top}");
    assert!(read("Skin.png").starts_with(b"\x89PNG") && !b.dir.join("out/Skin.tif").exists());
    assert!(o.contains("TIFF and PSD pictures: written as PNG"), "{o}");
    // one that cannot be read is said, and nothing is made of it
    assert!(o.contains("Torn.tif: a kind of picture Godot does not read, and no PNG could be made of this one"), "{o}");
    assert!(!b.dir.join("out/Torn.png").exists() && !b.dir.join("out/Torn.tif").exists());
}
#[test]
fn a_model_gets_the_picture_it_names_from_anywhere_in_its_pack_whatever_kind_it_is() {
    let b = Box_::new("skinned");
    let tif = fixture::tiff(4, 2, |x, y| [x as u8 * 60, y as u8 * 200, 9, 255]);
    for (pack, model, name, picture, held) in [("tif-pack", "Stump", "..\\work\\Bark.tif", "Textures/Summer/Bark.tif", tif.clone()), ("jpg-pack", "Boulder", "Moss.jpg", "Maps/Wet/Moss.jpg", vec![0xff, 0xd8, 0xff, 0xd9])] {
        b.put(&format!("lib/{pack}/Models/Plants/{model}.fbx"), &fixture::skinned(name));
        b.put(&format!("lib/{pack}/{picture}"), &held);
    }
    // of one name in two kinds, the one the engine reads as it is
    b.put("lib/tif-pack/Textures/Raw/Twin.psd", b"8BPS");
    b.put("lib/tif-pack/Textures/Summer/Done/Twin.png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x02\0\0\0\x01\0");
    b.put("lib/tif-pack/Models/Plants/Pot.fbx", &fixture::skinned("Twin.psd"));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
    b.ok(&["index"]);
    let got = |model: &str| {
        let dest = format!("got-{model}");
        let o = b.ok(&["get", &b.id(model), &dest, "--for", "godot"]);
        let d = b.dir.join("game").join(dest);
        (o, std::fs::read_to_string(d.join("Materials/Skin.tres")).unwrap_or_default(), d)
    };
    let (o, mat, d) = got("Stump");
    assert!(mat.contains("Textures/Bark.png"), "{mat}\n{o}");
    assert!(std::fs::read(d.join("Textures/Bark.png")).unwrap().starts_with(b"\x89PNG"), "{o}");
    let (o, mat, d) = got("Boulder");
    assert!(mat.contains("Textures/Moss.jpg") && d.join("Textures/Moss.jpg").is_file(), "{mat}\n{o}");
    let (o, mat, d) = got("Pot");
    assert!(mat.contains("Textures/Twin.png") && d.join("Textures/Twin.png").is_file(), "{mat}\n{o}");
}
/// The same project with its prefab, a material and its scene saved as binary, by one version of the format.
fn binary_project(version: u32) -> Vec<(&'static str, &'static str, Vec<u8>, &'static str)> {
    use fixture::Y;
    let at = |x: f32, y: f32, z: f32| Y::V(vec![("x", x), ("y", y), ("z", z)]);
    let of = |go: i64| ("m_GameObject", Y::P(0, go));
    let mut hut = vec![
        (1, 1, Y::s("GameObject", vec![("m_Name", Y::T("Hut".into())), ("m_IsActive", Y::B(true))])),
        (4, 2, Y::s("Transform", vec![of(1), ("m_LocalRotation", Y::V(vec![("x", 0.0), ("y", 0.0), ("z", 0.0), ("w", 1.0)])), ("m_LocalPosition", at(0.0, 0.0, 0.0)), ("m_LocalScale", at(1.0, 1.0, 1.0)), ("m_Father", Y::P(0, 0))])),
        (33, 3, Y::s("MeshFilter", vec![of(1), ("m_Mesh", Y::P(1, 4300000))])),
        (23, 4, Y::s("Renderer", vec![of(1), ("m_Enabled", Y::B(true)), ("m_Materials", Y::L(vec![Y::P(2, 2100000)]))])),
        (65, 5, Y::s("BoxCollider", vec![of(1), ("m_IsTrigger", Y::B(false)), ("m_Size", at(1.0, 2.0, 3.0)), ("m_Center", at(4.0, 5.0, 6.0))])),
        (114, 6, Y::s("MonoBehaviour", vec![of(1)])),
    ];
    // an older prefab notes itself
    if version == 9 { hut.push((1001, 100100000, Y::s("Prefab", vec![("m_ParentPrefab", Y::P(0, 0)), ("m_IsPrefabParent", Y::B(true))]))); }
    let red = Y::s("Material", vec![("m_Name", Y::T("Red".into())), ("m_SavedProperties", Y::s("UnityPropertySheet", vec![
        ("m_Floats", Y::L(vec![Y::Pair(Box::new(Y::T("_Metallic".into())), Box::new(Y::F(0.0)))])),
        ("m_Colors", Y::L(vec![Y::Pair(Box::new(Y::T("_Color".into())), Box::new(Y::V(vec![("r", 1.0), ("g", 0.0), ("b", 0.0), ("a", 1.0)])))])),
    ]))]);
    let set = |of: i64, key: &str, value: &str| Y::s("PropertyModification", vec![("target", Y::P(1, of)), ("propertyPath", Y::T(key.into())), ("value", Y::T(value.into())), ("objectReference", Y::P(0, 0))]);
    let held = |changes: Vec<Y>| Y::s("Prefab", vec![("m_Modification", Y::s("PrefabModification", vec![("m_TransformParent", Y::P(0, 0)), ("m_Modifications", Y::L(changes))])), ("m_ParentPrefab", Y::P(1, 100100000)), ("m_IsPrefabParent", Y::B(false))]);
    let yard = [(1001, 50, held(vec![set(2, "m_LocalPosition.x", "7"), set(1, "m_Name", "Hut by the gate")])), (1001, 60, held(vec![]))];
    unity_project().into_iter().map(|(g, p, c, n)| {
        let c = match p {
            "Assets/Prefabs/Hut.prefab" => fixture::saved(version, &hut, &[(MODEL, 3), (PAINT, 2)]),
            "Assets/Paint/Red.mat" => fixture::saved(version, &[(21, 2100000, red.clone())], &[]),
            "Assets/Scenes/Yard.unity" => fixture::saved(version, &yard, &[(HUT, 2)]),
            _ => c,
        };
        (g, p, c, n)
    }).collect()
}
#[test]
fn a_unity_project_saved_as_binary_is_read_as_one_in_text() {
    // what is measured of the prefab and its material saved as text
    let measured = |project: Vec<(&str, &str, Vec<u8>, &str)>| {
        let b = Box_::new("binary");
        for (g, p, c, n) in project { b.put(&format!("lib/models/kit/{p}"), &c); b.put(&format!("lib/models/kit/{p}.meta"), format!("fileFormatVersion: 2\nguid: {g}\n{n}").as_bytes()); }
        b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
        b.ok(&["index"]);
        let facts = std::fs::read_to_string(b.dir.join("home/facts.tsv")).unwrap();
        let of = |end: &str| { let c: Vec<&str> = facts.lines().find(|l| l.split('\t').next().unwrap().ends_with(end)).unwrap().split('\t').collect(); [&c[3..10], &c[12..16]].concat().join("|") };
        (b, [of("Hut.prefab"), of("Red.mat"), of("Yard.unity")])
    };
    let (_, text) = measured(unity_project());
    assert!(text[0].contains("1 box") && !text[0].starts_with("0.000"), "{text:?}");
    for version in [9, 15, 17] {
        let (b, binary) = measured(binary_project(version));
        assert_eq!(binary, text, "version {version}");
        // for Unity it is got with everything it names, byte for byte
        let id = b.ok(&["find", "hut", "-k", "model"]).lines().nth(1).unwrap()[..8].to_string();
        b.ok(&["get", &id, "u", "--for", "unity"]);
        for f in ["Prefabs/Hut.prefab", "Models/Hut.fbx", "Paint/Red.mat"] {
            let got = b.dir.join("game/u").join(f);
            assert_eq!(std::fs::read(&got).unwrap_or_else(|e| panic!("version {version}: {got:?}: {e}")), std::fs::read(b.dir.join("lib/models/kit/Assets").join(f)).unwrap());
        }
        // and for Godot it comes out as the text one does
        b.ok(&["get", &id, "g", "--for", "godot"]);
        let hut = std::fs::read_to_string(b.dir.join("game/g/Prefabs/Hut.tscn")).unwrap();
        assert!(hut.contains("res://Paint/Red.tres") && hut.contains("size = Vector3(1, 2, 3)"), "version {version}: {hut}");
        b.ok(&["migrate", "../lib/models/kit", "../out", "--to", "godot"]);
        carried(&b, "out");
    }
}
fn package(all: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut tar = Vec::new();
    for (n, c) in all {
        let mut h = [0u8; 512];
        h[..n.len()].copy_from_slice(n.as_bytes());
        h[124..135].copy_from_slice(format!("{:011o}", c.len()).as_bytes());
        h[156] = b'0';
        tar.extend(h);
        tar.extend(c);
        tar.resize(tar.len().next_multiple_of(512), 0);
    }
    let mut z = b"\x1f\x8b\x08\0\0\0\0\0\0\0".to_vec();
    z.extend(miniz_oxide::deflate::compress_to_vec(&tar, 6));
    z.extend([0; 8]);
    z
}
#[test]
fn a_list_kept_in_the_home_says_what_a_packs_models_wear() {
    // what an older afk learn kept: home/worn/PACK/list.txt, read like a list a pack ships
    let b = Box_::new("worn");
    let one = |r, g, bl| fixture::png(8, 8, move |_, _| [r, g, bl, 255]);
    for (i, n) in ["Cart_01", "Kerb_01"].iter().enumerate() { b.put(&format!("lib/yard-pack/FBX/{n}.fbx"), &fixture::cube(50.0, 100.0 + 37.0 * i as f64, 100.0, 1.0, true, true)); }
    b.put("lib/yard-pack/Textures/Rust.png", &one(200, 10, 10));
    b.put("lib/other-pack/FBX/Cart_01.fbx", &fixture::cube(51.0, 300.0, 100.0, 1.0, true, true));
    b.put("home/worn/yard-pack/list.txt", b"Prefab Name: Cart_01\n    Mesh Name: Cart_01\n        Slot: Rust\n            Albedo: Rust.png (_MainTex)\n");
    b.ok(&["add", "../lib", "--name", "lib"]);
    b.ok(&["index"]);
    let is = |n: &str, p: &str| { let o = b.afk(&["find", n, "-k", "model", "-p", p, "--json"]).1; assert!(o.contains(&format!("\"name\":\"{n}\"")), "{o}"); o.split("\"name\":").find(|l| l.contains(n) && l.contains("\"tags\"")).unwrap().to_string() };
    let coloured = |o: &str| ["red", "orange", "yellow", "green", "blue", "grey", "white"].iter().any(|c| o.contains(&format!("\"{c}\"")));
    let o = is("Cart_01", "yard-pack");
    assert!(o.contains("\"red\""), "{o}");
    assert!(!coloured(&is("Kerb_01", "yard-pack")));
    assert!(!coloured(&is("Cart_01", "other-pack")));
}
#[test]
fn a_package_is_carried_and_cannot_write_outside() {
    let b = Box_::new("package");
    let mut all = vec![];
    for (g, p, c, n) in unity_project().into_iter().chain([("11111111111111111111111111111111", "../../../evil.png", fixture::frame_png(8, 8, 2), "")]) {
        all.extend([(format!("{g}/asset"), c), (format!("{g}/asset.meta"), format!("guid: {g}\n{n}").into_bytes()), (format!("{g}/pathname"), format!("{p}\n00").into_bytes())]);
    }
    all.push(("../../../worse".into(), b"x".to_vec()));
    let z = package(&all);
    b.put("p.unitypackage", &z);
    b.ok(&["migrate", "../p.unitypackage", "../out", "--to", "godot"]);
    carried(&b, "out");
    let left: Vec<String> = std::fs::read_dir(&b.dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    assert!(left.iter().all(|n| matches!(n.as_str(), "game" | "out" | "p.unitypackage" | "home")), "{left:?}");
    assert!(std::fs::read_dir(b.dir.join("out")).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().starts_with('.')));
    assert!(!b.dir.parent().unwrap().join("evil.png").exists());
    for cut in [0, 5, 10, 200, z.len() / 2, z.len() - 400] {
        b.put("cut.unitypackage", &z[..cut]);
        let (c, o) = b.afk(&["migrate", "../cut.unitypackage", "../cut", "--to", "godot"]);
        assert!(c != 101 && !o.contains("panicked"), "{cut}: {o}");
    }
}

#[test]
fn a_sheet_shows_models_where_no_sprite_is_meant() {
    let b = Box_::new("sheetkind");
    b.library();
    b.ok(&["add", "../lib", "--name", "lib"]);
    b.ok(&["index"]);
    let o = b.ok(&["sheet", "guard tower", "-o", "../s.png"]);
    assert!(o.contains("SM_Bld_GuardTower_01") && !o.contains("showing the closest"), "{o}");
    let o = b.ok(&["sheet", "skull", "-o", "../s.png"]);
    assert!(o.contains("ICON_Skull"), "{o}");
    assert!(b.afk(&["sheet", "guard tower", "-k", "ui", "-o", "../s.png"]).1.contains("nothing"));
}
#[test]
fn a_model_has_the_colours_of_the_file_that_shows_them() {
    let b = Box_::new("colours");
    b.put("lib/yard-pack/FBX/Barrow_01.fbx", &fixture::cube(50.0, 100.0, 100.0, 1.0, true, true));
    b.put("lib/yard-pack/Prefabs/Barrow_01.tscn", b"[gd_scene format=3]\n[node name=\"Barrow_01\" type=\"Node3D\"]\n");
    b.ok(&["add", "../lib", "--name", "lib"]);
    b.ok(&["index"]);
    let f = b.dir.join("home/facts.tsv");
    let was: Vec<String> = std::fs::read_to_string(&f).unwrap().lines().filter(|l| l.contains("Barrow_01.")).map(String::from).collect();
    let fbx = was.iter().find(|l| l.contains(".fbx")).unwrap();
    let tags = |s: &str| fbx.replace("\tchunky", &format!("\t{s}chunky"));
    // the scene is the first of its files
    let shown = |scene: &str, fbx: &str| {
        std::fs::write(&f, format!("{}\n{}\n", tags(fbx), tags(scene).replace("FBX/Barrow_01.fbx", "Prefabs/Barrow_01.tscn"))).unwrap();
        b.ok(&["index", "--names"]);
        b.ok(&["show", "Barrow_01", "--json"])
    };
    let o = shown("", "brown green ");
    assert!(o.contains("\"brown\"") && o.contains("\"green\"") && o.matches("chunky").count() == 1, "{o}");
    let o = shown("red ", "brown green ");
    assert!(o.contains("\"red\"") && !o.contains("\"green\""), "{o}");
}
/// A library whose files say something of what they hold.
fn described(b: &Box_) {
    b.put("lib/audio/din/blip_a.wav", &fixture::tone(0.8, 0.5));
    b.put("lib/audio/din/blip_b.wav", &fixture::tone_at(0.9, 0.5, 466.0));
    b.put("lib/audio/din/hush.wav", &fixture::hiss(2.0, 0.4));
    b.put("lib/textures/walls/Plain_Red.png", &fixture::png(64, 64, |x, y| [200 + ((x * 7 + y * 13) % 5) as u8, 20, 20, 255]));
    b.put("lib/textures/walls/Plain_Crimson.png", &fixture::png(64, 64, |x, y| [196 + ((x * 5 + y * 11) % 5) as u8, 22, 24, 255]));
    b.put("lib/textures/walls/Lumps_Normal.tga", &fixture::tga(64, 64, |x, y| { let (u, v) = ((x as f32 / 5.0).sin() * 0.5, (y as f32 / 5.0).cos() * 0.5); let k = (1.0 - u * u - v * v).sqrt(); [128 + (u * 127.0) as u8, (128.0 + v * 127.0) as u8, (128.0 + k * 127.0) as u8, 255] }));
    let mat = |r: f32, metal: f32, smooth: f32| format!("%YAML 1.1\n--- !u!21 &2100000\nMaterial:\n  m_Name: M\n  m_Shader: {{fileID: 46, guid: 0000000000000000f000000000000000, type: 0}}\n  m_SavedProperties:\n    m_Floats:\n    - _Metallic: {metal}\n    - _Glossiness: {smooth}\n    m_Colors:\n    - _Color: {{r: {r}, g: 0.1, b: 0.1, a: 1}}\n");
    b.put("lib/materials/paints/Hull.mat", mat(0.1, 1.0, 0.95).as_bytes());
    b.put("lib/materials/paints/Brick.mat", mat(0.7, 0.0, 0.02).as_bytes());
    b.ok(&["add", b.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
    b.ok(&["index"]);
}
fn first(o: &str) -> &str { o.lines().nth(1).unwrap_or("") }
#[test]
fn what_is_measured_can_be_asked_for() {
    let b = Box_::new("told");
    described(&b);
    for (q, k, want) in [("noisy", "sound", "hush"), ("tonal", "sound", "blip_"), ("red plain", "texture", "Plain_Red"), ("bumpy", "texture", "Lumps_Normal"), ("shiny metallic", "material", "Hull"), ("glossy", "material", "Hull"), ("matte red", "material", "Brick")] {
        let o = b.ok(&["find", q, "-k", k]);
        assert!(first(&o).contains(want), "{q}: {o}");
    }
    // a kind named in the question comes first
    b.put("lib/audio/din/shiny_metallic_ping.wav", &fixture::tone(0.2, 0.2));
    b.ok(&["index"]);
    assert!(first(&b.ok(&["find", "shiny metallic"])).contains("ping"));
    assert!(first(&b.ok(&["find", "shiny metallic material"])).contains("Hull"));
    // like looks at the thing itself
    let o = b.ok(&["like", "Plain_Red"]);
    assert!(first(&o).contains("Plain_Crimson"), "{o}");
    let o = b.ok(&["like", "blip_a"]);
    assert!(first(&o).contains("blip_b") && !o.contains("hush"), "{o}");
    let o = b.ok(&["show", "Hull"]);
    assert!(o.contains("tags: ") && o.contains("metallic"), "{o}");
    assert!(b.ok(&["show", "Hull", "--json"]).contains("\"material\":{"));
    for (q, k) in [("hull", "material"), ("hush", "sound"), ("plain red", "texture")] {
        let o = b.ok(&["sheet", q, "-k", k, "-o", "s.png", "-n", "1"]);
        assert!(o.contains("  1  ") && !o.contains("cannot") && std::fs::read(b.dir.join("game/s.png")).unwrap().starts_with(b"\x89PNG"), "{q}: {o}");
    }
}
#[test]
fn files_are_measured_again_when_afk_learns_more() {
    let b = Box_::new("again");
    described(&b);
    let p = b.dir.join("home/facts.tsv");
    let t = std::fs::read_to_string(&p).unwrap();
    // as an older afk left it: no tags, no print, no version
    let old: String = t.lines().map(|l| { let mut c: Vec<&str> = l.split('\t').collect(); if c.len() > 6 { c.truncate(c.len() - 5); } c.join("\t") + "\n" }).collect();
    assert!(t.contains("noisy") && !old.contains("noisy"));
    std::fs::write(&p, old).unwrap();
    b.ok(&["index"]);
    assert!(first(&b.ok(&["find", "noisy", "-k", "sound"])).contains("hush"));
}
#[test]
fn a_damaged_index_is_said_and_made_again() {
    let b = Box_::new("damage");
    described(&b);
    let p = b.dir.join("home/index.bin");
    let whole = std::fs::read(&p).unwrap();
    for cut in [0, 5, 40, 200, whole.len() / 2, whole.len() - 9] {
        std::fs::write(&p, &whole[..cut]).unwrap();
        let (c, o) = b.afk(&["find", "hush"]);
        assert!(c == 2 && o.contains("afk index"), "{cut}: {c} {o}");
    }
    let mut bad = whole.clone();
    for i in (9..bad.len()).step_by(37) { bad[i] ^= 0xa5; }
    std::fs::write(&p, bad).unwrap();
    let (c, o) = b.afk(&["find", "hush"]);
    assert!((0..=2).contains(&c) && !o.contains("panicked"), "{c} {o}");
    b.ok(&["index"]);
    assert!(first(&b.ok(&["find", "hush"])).contains("hush"));
}
fn wav_head(p: &Path) -> (u16, u32, usize, i16) {
    let b = std::fs::read(p).unwrap();
    let s: Vec<i16> = b[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
    (u16::from_le_bytes([b[22], b[23]]), u32::from_le_bytes(b[24..28].try_into().unwrap()), s.len(), s.iter().map(|x| x.saturating_abs()).max().unwrap_or(0))
}
#[test]
fn sounds_are_made_to_order() {
    let b = Box_::new("order");
    let mut gap = vec![0i16; 44100];
    gap.extend((0..44100).flat_map(|i| { let v = ((i as f32 * 0.06).sin() * 3000.0) as i16; [v, v] }));
    gap.extend(vec![0i16; 44100]);
    b.put("lib/audio/din/gap.wav", &fixture::wav(44100, 2, &gap));
    b.put("lib/audio/din/plain.wav", &fixture::tone(1.0, 0.1));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    b.ok(&["get", &b.id("plain"), "as_is"]);
    assert_eq!(std::fs::read(b.dir.join("game/as_is/plain.wav")).unwrap(), std::fs::read(b.dir.join("lib/audio/din/plain.wav")).unwrap());
    b.ok(&["get", &b.id("gap"), "made", "--mono", "--rate", "22050", "--trim", "--level", "-14"]);
    let (ch, rate, n, peak) = wav_head(&b.dir.join("game/made/gap.wav"));
    assert_eq!((ch, rate), (1, 22050));
    assert!((21000..24500).contains(&n), "half a second of silence at each end is cut: {n}");
    assert!(peak > 6000 && peak < 32767, "it is made louder and does not clip: {peak}");
    for bad in [["--rate", "12"], ["--level", "4000"]] { assert_eq!(b.afk(&["get", &b.id("gap"), "made2", bad[0], bad[1]]).0, 2, "{bad:?}"); }
}
fn png_size(p: &Path) -> (u32, u32) { let b = std::fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())); assert!(b.starts_with(b"\x89PNG")); let u = |i: usize| u32::from_be_bytes(b[i..i + 4].try_into().unwrap()); (u(16), u(20)) }
#[test]
fn textures_are_made_to_order() {
    let b = Box_::new("paint");
    described(&b);
    let id = b.id("lumps normal");
    b.ok(&["get", &id, "a", "--as", "png"]);
    assert_eq!(png_size(&b.dir.join("game/a/Lumps_Normal.png")), (64, 64));
    b.ok(&["get", &id, "b", "--as", "png", "--side", "16"]);
    assert_eq!(png_size(&b.dir.join("game/b/Lumps_Normal.png")), (16, 16));
    b.ok(&["get", &id, "c", "--as", "png", "--flip-green"]);
    // flipped back, it is what it was
    b.put("two/textures/t/Back_Normal.png", &std::fs::read(b.dir.join("game/c/Lumps_Normal.png")).unwrap());
    b.ok(&["add", b.dir.join("two").to_str().unwrap()]);
    b.ok(&["index"]);
    b.ok(&["get", &b.id("back normal"), "d", "--flip-green"]);
    let px = |p: &str| std::fs::read(b.dir.join("game").join(p)).unwrap();
    assert_ne!(px("a/Lumps_Normal.png"), px("c/Lumps_Normal.png"));
    assert_eq!(px("a/Lumps_Normal.png"), px("d/Back_Normal.png"));
}
#[test]
fn what_belongs_together_is_linked() {
    let b = Box_::new("kin");
    b.library();
    b.put("lib/models/fort-pack/FBX/SM_Prop_Crate_01_Lid.fbx", &fixture::cube(40.0, 10.0, 40.0, 1.0, true, true));
    b.ok(&["index"]);
    let o = b.ok(&["find", "guard tower", "--with", "broken", "-k", "model"]);
    // --with says what it filtered by, as -t and -c do
    assert!(o.contains("SM_Bld_GuardTower_01") && o.contains("has: destroyed"), "{o}");
    assert!(!b.ok(&["find", "guard tower", "-k", "model"]).contains("has: "), "without it, has: is left to show");
    let (c, o) = b.afk(&["find", "wooden crate", "--with", "broken"]);
    assert!(c == 1 && !o.contains("SM_Prop_Crate_01"), "{o}");
    let o = b.ok(&["find", "crate", "--with", "parts"]);
    assert!(o.contains("SM_Prop_Crate_01  ") && o.contains("1 part"), "{o}");
    let tower = b.id("guard tower");
    let o = b.ok(&["show", &tower]);
    assert!(o.contains("  destroyed  ") && o.contains("SM_Bld_GuardTower_Destroyed_01"), "{o}");
    let o = b.ok(&["show", "SM_Prop_Crate_01_Lid"]);
    assert!(o.contains("  part of  "), "{o}");
    assert!(b.ok(&["show", &tower, "--json"]).contains("\"related\":{\"destroyed\":[\""));
    b.ok(&["get", &tower, "alone"]);
    assert!(!b.dir.join("game/alone/SM_Bld_GuardTower_Destroyed_01.fbx").exists());
    b.ok(&["get", &tower, "all", "--related"]);
    for f in ["SM_Bld_GuardTower_01.fbx", "SM_Bld_GuardTower_Destroyed_01.fbx"] { assert!(b.dir.join("game/all").join(f).is_file(), "{f}"); }
    let o = b.ok(&["sheet", "-p", "fort", "-k", "model", "--with", "broken", "-o", "s.png"]);
    assert!(o.contains("GuardTower_01") && !o.contains("Crate_01"), "{o}");
    let (c, o) = b.afk(&["find", "tower", "--with", "sparkly"]);
    assert!(c == 2 && o.contains("destroyed"), "what there is to ask for is said: {o}");
}
#[test]
fn things_are_made_ready_for_an_engine() {
    let b = Box_::new("ready");
    for (g, p, c, n) in unity_project() { b.put(&format!("lib/models/kit/{p}"), &c); b.put(&format!("lib/models/kit/{p}.meta"), format!("fileFormatVersion: 2\nguid: {g}\n{n}").as_bytes()); }
    b.put("lib/models/loose/FBX/SM_Post.fbx", &fixture::cube(50.0, 100.0, 100.0, 1.0, true, true));
    b.put("lib/audio/din/blip.wav", &fixture::tone(0.3, 0.3));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let id = |q: &str, k: &str| b.ok(&["find", q, "-k", k]).lines().nth(1).unwrap()[..8].to_string();
    // a Unity file for Unity is itself and what it names, byte for byte
    let o = b.ok(&["get", &id("hut", "model"), "u", "--for", "unity"]);
    let all = |d: &str| { let mut v = Vec::new(); let mut todo = vec![b.dir.join("game").join(d)]; while let Some(p) = todo.pop() { for e in std::fs::read_dir(p).unwrap().flatten() { if e.path().is_dir() { todo.push(e.path()) } else { v.push(e.path()) } } } v };
    let u = all("u");
    for f in ["Hut.prefab", "Hut.prefab.meta", "Hut.fbx", "Hut.fbx.meta", "Red.mat", "Red.mat.meta"] {
        let got = u.iter().find(|p| p.file_name().unwrap() == f).unwrap_or_else(|| panic!("{f}: {u:?} {o}"));
        let was = match f.split('.').next().unwrap() { "Red" => "Paint", _ if f.contains("prefab") => "Prefabs", _ => "Models" };
        assert_eq!(std::fs::read(got).unwrap(), std::fs::read(b.dir.join("lib/models/kit/Assets").join(was).join(f)).unwrap(), "{f}");
    }
    assert!(o.contains("as they are"), "{o}");
    for (to, ext) in [("godot", "fbx"), ("gltf", "glb"), ("unity", "fbx")] {
        let d = format!("post-{to}");
        let o = b.ok(&["get", &id("post", "model"), &d, "--for", to]);
        assert!(all(&d).iter().any(|p| p.extension().is_some_and(|e| e == ext)), "{to}: {:?} {o}", all(&d));
        let d = format!("red-{to}");
        b.ok(&["get", &id("red", "material"), &d, "--for", to]);
        assert!(all(&d).len() > 1, "{to}: {:?}", all(&d));
        b.ok(&["get", &id("blip", "sound"), &d, "--for", to]);
    }
    assert_eq!(b.afk(&["get", &id("post", "model"), "x", "--for", "quake"]).0, 2);
    assert_eq!(b.afk(&["get", &id("post", "model"), "x", "--for", "unreal"]).0, 2, "there is no Unreal writer");
}
#[test]
fn the_thing_asked_for_is_what_comes_before_for() {
    let b = Box_::new("head");
    for f in ["music_darkness_falls", "cave_ambience_loop", "ICE_dungeon"] { b.put(&format!("lib/audio/din/{f}.wav"), &fixture::tone(0.2, 0.2)); }
    b.put("lib/models/fort/FBX/SM_Bld_Dungeon_Dark_01.fbx", &fixture::cube(50.0, 100.0, 100.0, 1.0, true, true));
    b.put("lib/ui/hud/ICON_Dungeon_Dark.png", &fixture::png(64, 64, |x, _| [x as u8, 0, 0, 255]));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
    b.ok(&["index"]);
    assert!(first(&b.ok(&["find", "soundtrack for a dark dungeon"])).contains("music_darkness_falls"));
    assert!(first(&b.ok(&["find", "icon of a dark dungeon"])).contains("ICON_Dungeon"));
    assert!(first(&b.ok(&["find", "ambient dungeon", "-k", "sound"])).contains("cave_ambience"));
    let (_, o) = b.afk(&["find", "gloomy orchestral soundtrack with choir for a dungeon"]);
    assert!(o.contains("short questions"), "{o}");
}
#[test]
fn other_forms_of_a_word_are_found() {
    let b = Box_::new("forms");
    for f in ["Cave_Ambience_01", "Crate_Closed_01", "Beam_Wood_01", "Crater_01"] { b.put(&format!("lib/models/fort/FBX/{f}.fbx"), &fixture::cube(50.0, 100.0, 100.0, 1.0, true, true)); }
    b.ok(&["add", b.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
    b.ok(&["index"]);
    for (q, want) in [("ambient", "Ambience"), ("closing", "Closed"), ("wooden", "Wood")] { assert!(first(&b.ok(&["find", q])).contains(want), "{q}"); }
}
#[test]
fn copies_are_told_by_what_is_in_them() {
    let b = Box_::new("same");
    let art = |n: u32| fixture::png(16, 16, move |x, y| [(x * 16) as u8, (y * 16) as u8, (n * 40) as u8, 255]);
    // as large as one another, and not the same
    b.put("lib/ui/a-pack/ICON_Star.png", &art(1));
    b.put("lib/ui/b-pack/ICON_Star.png", &art(2));
    // the same file again, in a third pack; and under another name in a fourth
    b.put("lib/ui/c-pack/ICON_Star.png", &art(1));
    b.put("lib/ui/d-pack/ICON_Night_Star.png", &art(2));
    // models: one shape saved in two sizes of file, another that only shares the name
    b.put("lib/models/a-pack/FBX/Post.fbx", &fixture::cube(50.0, 300.0, 100.0, 1.0, true, true));
    b.put("lib/models/b-pack/FBX/Post.fbx", &fixture::cube(50.0, 300.0, 100.0, 1.0, false, false));
    b.put("lib/models/c-pack/FBX/Post.fbx", &fixture::cube(50.0, 900.0, 100.0, 1.0, true, true));
    b.put("game/art/ICON_Star.png", &art(2));
    b.put("game/art/Post.fbx", &fixture::cube(50.0, 900.0, 100.0, 1.0, false, false));
    b.put("game/art/renamed.png", &art(1));
    // called as the library's, and another picture
    b.put("lib/ui/a-pack/ICON_Sun.png", &art(3));
    b.put("game/art/ICON_Sun.png", &art(4));
    // nothing can be read in these, and the name alone could be either
    b.put("lib/models/a-pack/FBX/Blob.fbx", b"x");
    b.put("lib/models/b-pack/GLB/Blob.glb", b"yy");
    b.put("game/art/Blob.obj", b"zzz");
    b.put("lib/fonts/a-pack/Plain.ttf", &[b'a'; 5000]);
    b.put("lib/fonts/b-pack/Plain.ttf", &[b'b'; 5000]);
    b.ok(&["add", b.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
    b.ok(&["add", b.dir.join("game").to_str().unwrap(), "--name", "mygame", "--game"]);
    b.ok(&["index"]);
    let o = b.ok(&["find", "star", "-k", "ui", "-n", "9"]);
    let has = |s: &str| o.lines().find(|l| l.contains(s)).unwrap_or("").to_string();
    assert_eq!(o.matches("ICON_Star").count(), 2, "{o}");
    assert!(!o.contains("Night"), "one picture under two names is one answer: {o}");
    assert!(has("b-pack").contains("in game: mygame"), "{o}");
    assert!(has("a-pack").contains("in game: mygame"), "the same file, renamed: {o}");
    assert!(!o.contains("has:"), "{o}");
    let o = b.ok(&["find", "sun"]);
    assert!(o.lines().any(|l| l.contains("a-pack") && !l.contains("in game")) && o.lines().any(|l| l.contains("  mygame  ")), "{o}");
    let o = b.ok(&["find", "blob"]);
    assert!(o.matches("  Blob  ").count() == 3 && o.matches("in game").count() == 1, "{o}");
    b.ok(&["get", "ICON_Night_Star", b.dir.join("got").to_str().unwrap(), "--related"]);
    assert_eq!(std::fs::read_dir(b.dir.join("got")).unwrap().filter(|f| f.as_ref().unwrap().path().extension().is_some_and(|e| e == "png")).count(), 1);
    let o = b.ok(&["show", "ICON_Night_Star"]);
    assert!(o.contains("  copy  ") && o.contains("b-pack"), "{o}");
    let o = b.ok(&["find", "icon star", "-p", "c-pack"]);
    assert!(o.contains("ICON_Star") && o.contains("c-pack"), "{o}");
    let o = b.ok(&["find", "post", "-k", "model"]);
    assert_eq!(o.matches("  Post  ").count(), 2, "{o}");
    assert!(o.lines().any(|l| l.contains("c-pack") && l.contains("in game")) && o.matches("in game").count() == 1, "{o}");
    assert!(!b.ok(&["find", "post"]).contains("  mygame  "));
    // nothing changed, nothing read again
    let o = b.ok(&["index"]);
    assert!(!o.contains("to measure") && !o.contains("compared"), "{o}");
    // sums lost: made again, and used
    std::fs::remove_file(b.dir.join("home/sums.tsv")).unwrap();
    assert!(b.ok(&["index"]).contains("compared"));
    assert_eq!(b.ok(&["find", "plain", "-k", "font"]).matches("  Plain  ").count(), 2);
}
#[test]
fn a_package_is_added_found_and_got_with_only_what_it_needs() {
    let b = Box_::new("add");
    let mut all = vec![];
    for (g, p, c, n) in unity_project().into_iter().chain([("11111111111111111111111111111111", "../../../evil.png", fixture::frame_png(8, 8, 2), "")]) {
        all.extend([(format!("{g}/asset"), c), (format!("{g}/asset.meta"), format!("fileFormatVersion: 2\nguid: {g}\n{n}").into_bytes()), (format!("{g}/pathname"), format!("{p}\n00").into_bytes())]);
    }
    let z = package(&all);
    b.put("p.unitypackage", &z);
    let o = b.ok(&["add", "../p.unitypackage", "--name", "farm"]);
    assert!(o.contains("farm: ") && !o.contains("shared"), "{o}");
    // the same files in a second pack are the same files on disk
    let o = b.ok(&["add", "../p.unitypackage", "--name", "farm2"]);
    assert!(o.contains("shared with other packs"), "{o}");
    #[cfg(unix)] {
        use std::os::unix::fs::MetadataExt;
        let ino = |p: &str| std::fs::metadata(b.dir.join("home/packs").join(p).join("Assets/Models/Hut.fbx")).unwrap().ino();
        assert_eq!(ino("farm"), ino("farm2"));
    }
    let (c, o) = b.afk(&["add", "../p.unitypackage", "--name", "farm"]);
    assert!(c != 0 && o.contains("already there"), "{o}");
    b.ok(&["add", "../p.unitypackage", "--name", "farm", "--force"]);
    // a folder afk did not make is never replaced
    b.put("home/packs/mine/keep.txt", b"mine");
    let (c, o) = b.afk(&["add", "../p.unitypackage", "--name", "mine", "--force"]);
    assert!(c != 0 && o.contains("not made by afk"), "{o}");
    assert_eq!(std::fs::read(b.dir.join("home/packs/mine/keep.txt")).unwrap(), b"mine");
    assert!(b.ok(&["sources"]).contains("packs\tlibrary\t"));
    let left: Vec<String> = std::fs::read_dir(&b.dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    assert!(left.iter().all(|n| matches!(n.as_str(), "game" | "p.unitypackage" | "home")), "{left:?}");
    assert!(!b.dir.parent().unwrap().join("evil.png").exists());
    // a pack that holds what another pack has
    let camp = format!("%YAML 1.1\n--- !u!1001 &50\nPrefabInstance:\n  m_Modification:\n    m_TransformParent: {{fileID: 0}}\n    m_Modifications: []\n  m_SourcePrefab: {{fileID: 100100000, guid: {HUT}, type: 3}}\n");
    let g = "12".repeat(16);
    b.put("camp.unitypackage", &package(&[(format!("{g}/asset"), camp.into_bytes()), (format!("{g}/asset.meta"), format!("fileFormatVersion: 2\nguid: {g}\n").into_bytes()), (format!("{g}/pathname"), b"Assets/Vendor/Camp/Camp_01.prefab\n00".to_vec()),
        // a folder of its own is listed, the one above it is not: the project is found two folders down
        (format!("{}/asset.meta", "34".repeat(16)), format!("fileFormatVersion: 2\nguid: {}\nfolderAsset: yes\n", "34".repeat(16)).into_bytes()), (format!("{}/pathname", "34".repeat(16)), b"Assets/Vendor/Camp\n00".to_vec())]));
    b.ok(&["add", "../camp.unitypackage"]);
    b.ok(&["index"]);
    assert!(first(&b.ok(&["find", "camp", "-k", "model"])).contains("Camp_01  camp  0.5x1.0x1.0m"));
    // the prefab is measured as Unity would build it, and the scene is found as a scene
    let o = b.ok(&["find", "hut", "-k", "model", "-p", "farm"]);
    let id = first(&o)[..8].to_string();
    let shown = b.ok(&["show", &id]);
    assert!(first(&o).contains("Hut  farm  0.5x1.0x1.0m") && shown.contains("col: 1 box") && shown.contains("[fbx prefab]"), "{o}{shown}");
    assert!(b.ok(&["show", &first(&b.ok(&["find", "yard", "-k", "scene"]))[..8]]).contains("[unity only]"));
    b.ok(&["get", &id, "../got", "--for", "godot"]);
    let has = |p: &str| b.dir.join("got").join(p).is_file();
    for p in ["Prefabs/Hut.tscn", "Models/Hut.fbx", "Paint/Red.tres"] { assert!(has(p), "{p}"); }
    for p in ["Scenes/Yard.tscn", "Paint/Coat.tres", "Art/wall.png", "Code/Door.cs"] { assert!(!has(p), "{p} is not needed"); }
    let hut = std::fs::read_to_string(b.dir.join("got/Prefabs/Hut.tscn")).unwrap();
    assert!(hut.contains("path=\"res://Paint/Red.tres\"") && hut.contains("size = Vector3(1, 2, 3)"), "{hut}");
    // a prefab of one pack made of another's brings what it holds from there
    let id = first(&b.ok(&["find", "camp", "-k", "model"]))[..8].to_string();
    let o = b.ok(&["get", &id, "../camp", "--for", "godot"]);
    let mut all = vec![];
    let mut todo = vec![b.dir.join("camp")];
    while let Some(d) = todo.pop() { for e in std::fs::read_dir(&d).unwrap().flatten() { if e.path().is_dir() { todo.push(e.path()) } else { all.push(e.path().strip_prefix(b.dir.join("camp")).unwrap().to_string_lossy().replace('\\', "/")) } } }
    for end in ["Camp_01.tscn", "/Hut.tscn", "/Hut.fbx", "/Red.tres"] { assert!(all.iter().any(|f| f.ends_with(end)), "{end}: {all:?}\n{o}"); }
    assert!(!all.iter().any(|f| f.ends_with("Yard.tscn") || f.ends_with("Coat.tres")), "{all:?}");
    assert!(!o.contains("not in the project"), "{o}");
    let camp = std::fs::read_to_string(b.dir.join("camp").join(all.iter().find(|f| f.ends_with("Camp_01.tscn")).unwrap())).unwrap();
    assert!(camp.contains("Hut.tscn\""), "{camp}");
    for cut in [0, 5, 10, 200, z.len() / 2, z.len() - 400] {
        b.put("cut.unitypackage", &z[..cut]);
        let (c, o) = b.afk(&["add", "../cut.unitypackage", "--name", &format!("cut{cut}")]);
        assert!(c != 101 && !o.contains("panicked"), "{cut}: {o}");
    }
}

/// The file a line names after `say`, which must be absolute, in the temp folder unless -o said where, and a PNG.
fn named_png(o: &str, say: &str) -> PathBuf {
    let l = o.lines().find_map(|l| l.strip_prefix(say)).unwrap_or_else(|| panic!("no {say} line: {o}"));
    let p = PathBuf::from(l);
    assert!(p.is_absolute(), "{o}");
    assert!(std::fs::read(&p).unwrap().starts_with(b"\x89PNG"), "{o}");
    p
}

#[test]
fn a_sheet_with_no_file_named_gets_its_own() {
    let b = Box_::new("ownsheet");
    b.library();
    // afk's own sheets older than a day go when a new one is made; nothing else does
    let own = b.tmp().join("afk-sheets");
    std::fs::create_dir_all(&own).unwrap();
    let aged = |name: &str, hours: u64| {
        let p = own.join(name);
        let f = std::fs::File::create(&p).unwrap();
        f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(hours * 3600)).unwrap();
        p
    };
    let (old, young, other) = (aged("afk-sheet-1-0.png", 25), aged("afk-sheet-2-0.png", 23), aged("mine.png", 99));
    let (one, two) = (named_png(&b.ok(&["sheet", "guard tower", "-k", "model"]), "sheet: "), named_png(&b.ok(&["sheet", "crate", "-k", "model"]), "sheet: "));
    assert!(!old.exists() && young.exists() && other.exists());
    assert_ne!(one, two, "two sheets never share a file");
    for p in [&one, &two] { assert_eq!(p.parent().unwrap().canonicalize().unwrap(), own, "{}", p.display()); }
    let name = one.file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.starts_with("afk-sheet-") && name.ends_with(".png"), "{name}");
    // -o still says where, and is said in full
    let p = named_png(&b.ok(&["sheet", "crate", "-k", "model", "-o", "mine.png"]), "sheet: ");
    assert_eq!(p, b.dir.join("game/mine.png"));
}

#[test]
fn find_with_a_sheet_says_and_draws_the_same_results() {
    let b = Box_::new("findsheet");
    b.library();
    let plain = b.ok(&["find", "guard tower", "crate"]);
    let o = b.ok(&["find", "guard tower", "crate", "--sheet"]);
    let p = named_png(&o, "sheet: ");
    let first = format!("sheet: {}\n", p.display());
    assert!(o.starts_with(&first) && o[first.len()..].starts_with(&plain), "where the sheet is, then the text results as they are: {o}");
    assert!(p.starts_with(b.tmp()), "{o}");
    // numbered as a sheet of those ids would be, one question after the other
    let (tower, crate_) = (b.id("guard tower"), b.id("crate"));
    let list: Vec<&str> = o[first.len() + plain.len()..].lines().filter(|l| l.starts_with("  ")).collect();
    assert!(list[0].starts_with(&format!("  1  {tower}")) && list.iter().any(|l| l.contains(&crate_)), "{o}");
    // the legend says each result once: number, id, name, since the facts are in the results above
    for l in &list { assert_eq!(l.split("  ").filter(|p| !p.is_empty()).count(), 3, "{o}"); }
    assert!(!o[first.len() + plain.len()..].contains("tri") && !o[first.len() + plain.len()..].contains("is:"), "{o}");
    let ids: Vec<&str> = list.iter().map(|l| &l[5..13]).collect();
    let mut args = vec!["sheet", "-o", "ids.png"];
    args.extend(ids.iter().copied());
    let again = b.ok(&args);
    for (i, id) in ids.iter().enumerate() { assert!(again.contains(&format!("{:>3}  {id}", i + 1)), "{o}\n{again}"); }
    assert!(again.contains("1.0x9.0x1.0m"), "afk sheet alone keeps its legend: {again}");
    // -S is short for it, -o says where
    let p = named_png(&b.ok(&["find", "crate", "-S", "-o", "c.png"]), "sheet: ");
    assert_eq!(p, b.dir.join("game/c.png"));
    // a sheet of two questions is taller than of one with as many pictures: each starts its row under its label
    let tall = |o: &str| { let b = std::fs::read(named_png(o, "sheet: ")).unwrap(); u32::from_be_bytes([b[20], b[21], b[22], b[23]]) };
    let two = tall(&b.ok(&["find", "guard tower", "crate", "-k", "model", "-n", "1", "--sheet"]));
    let one = tall(&b.ok(&["sheet", &tower, &crate_, "-o", "x.png"]));
    assert!(two > one, "{two} {one}");
    assert_eq!(b.afk(&["find", "crate", "--sheet", "--json"]).0, 2);
}

#[test]
fn paths_are_one_line_a_result() {
    let b = Box_::new("paths");
    b.library();
    let (tower, crate_) = (b.id("guard tower"), b.id("crate"));
    let lib = b.dir.join("lib").canonicalize().unwrap();
    let check = |o: &str, want: &[&str]| {
        let l: Vec<Vec<&str>> = o.lines().filter(|l| !l.starts_with("sheet: ")).map(|l| l.split('\t').collect()).collect();
        assert_eq!(l.len(), want.len(), "{o}");
        for (i, (l, id)) in l.iter().zip(want).enumerate() {
            assert_eq!((l.len(), l[0], l[1]), (3, (i + 1).to_string().as_str(), *id), "{o}");
            assert!(Path::new(l[2]).is_absolute() && Path::new(l[2]).is_file() && Path::new(l[2]).starts_with(&lib), "{o}");
        }
    };
    let o = b.ok(&["show", &tower, &crate_, "--paths"]);
    check(&o, &[&tower, &crate_]);
    let shown = b.ok(&["show", &tower]);
    assert!(shown.lines().any(|l| l.trim() == o.lines().next().unwrap().split('\t').nth(2).unwrap()), "the main path, as show gives it: {shown}");
    assert!(shown.contains(".fbx"));
    // find and sheet hand out no paths: pick does, for what was looked at
    for args in [vec!["find", "guard tower", "--paths"], vec!["sheet", &tower, "--paths"]] {
        let (c, o) = b.afk(&args);
        assert!(c == 2 && o.contains("afk pick") && !o.contains(".fbx"), "{o}");
    }
}

#[test]
fn every_numbered_picture_is_on_a_sheet() {
    let b = Box_::new("pages");
    let word = |mut i: usize| { let mut w = String::new(); for _ in 0..3 { w.push((b'a' + (i % 26) as u8) as char); i /= 26; } w };
    for i in 0..90 { b.put(&format!("lib/ui/many-pack/Set/ICON_{}.png", word(i * 7)), &fixture::frame_png(16, 16, 1 + i as u32 % 5)); }
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let ids: Vec<String> = b.ok(&["sheet", "-p", "many", "--brief"]).lines().filter(|l| l.starts_with(' ')).filter_map(|l| l.split_whitespace().nth(1).map(String::from)).collect();
    assert!(ids.len() >= 60, "{ids:?}");
    // the numbers the text gives and the numbers the sheets hold are the same, and all of them
    let drawn = |args: &[&str]| -> (usize, Vec<PathBuf>) {
        let o = b.ok(args);
        let listed: Vec<usize> = o.lines().filter(|l| l.starts_with(' ')).filter_map(|l| l.split_whitespace().next()?.parse().ok()).collect();
        let (mut held, mut files) = (Vec::new(), Vec::new());
        for l in o.lines().filter_map(|l| l.strip_prefix("sheet: ")) {
            let (f, range) = match l.split_once("  ") { Some((f, r)) => (f, Some(r)), None => (l, None) };
            let png = std::fs::read(f).unwrap();
            let (w, h) = (u32::from_be_bytes(png[16..20].try_into().unwrap()) as usize, u32::from_be_bytes(png[20..24].try_into().unwrap()) as usize);
            assert!(w <= 1568 && h <= 1568 && w * h <= 1_150_000, "{f}: {w}x{h}");
            match range { Some(r) => { let (x, y) = r.split_once('-').unwrap(); held.extend(x.parse::<usize>().unwrap()..=y.parse().unwrap()); } None => held.extend(1..=listed.len()) }
            files.push(PathBuf::from(f));
        }
        assert_eq!(listed, (1..=listed.len()).collect::<Vec<_>>(), "{o}");
        assert_eq!(held, listed, "every numbered picture is on a sheet: {o}");
        assert!(!o.contains("more than fit"), "{o}");
        (listed.len(), files)
    };
    let of = |head: &[&'static str], n: usize| -> Vec<String> { head.iter().map(|s| s.to_string()).chain(ids[..n].iter().cloned()).collect() };
    let run = |v: Vec<String>| drawn(&v.iter().map(|s| s.as_str()).collect::<Vec<_>>());
    // large ones shrink onto one sheet
    let (n, files) = run(of(&["sheet", "--cell", "256", "--brief"], 36));
    assert_eq!((n, files.len()), (36, 1));
    let (n, files) = run(of(&["sheet", "--cell", "512", "--brief", "-o", "nine.png"], 9));
    assert_eq!((n, files.len()), (9, 1));
    // too many to shrink: more sheets, and -o numbers them
    let (n, files) = run(of(&["sheet", "--brief", "-o", "many.png"], 60));
    assert!(n == 60 && files.len() > 1 && files[0].ends_with("game/many-1.png"), "{files:?}");
}

/// The lines `describe todo` gives: number, id, name, kind, pack, facts.
fn todo_lines(o: &str) -> Vec<Vec<String>> { o.lines().filter(|l| l.contains('\t')).map(|l| l.split('\t').map(String::from).collect()).collect() }

#[test]
fn describe_todo_shows_one_of_each_design_until_done() {
    let b = Box_::new("todo");
    b.library();
    let o = b.ok(&["describe", "todo"]);
    // the sheet first, then a line a number
    assert!(o.starts_with("sheet: "), "{o}");
    let sheet = named_png(&o, "sheet: ");
    assert!(sheet.starts_with(b.tmp()), "{o}");
    let l = todo_lines(&o);
    assert!(l.iter().enumerate().all(|(i, l)| l.len() == 6 && l[0] == (i + 1).to_string() && l[1].len() == 8), "{o}");
    let names: Vec<&str> = l.iter().map(|l| l[2].as_str()).collect();
    assert!(names.contains(&"SM_Bld_GuardTower_01") && !names.contains(&"SM_Bld_GuardTower_02"), "one of a design, its first: {o}");
    let tower = l.iter().find(|l| l[2] == "SM_Bld_GuardTower_01").unwrap();
    assert_eq!((tower[3].as_str(), tower[4].as_str()), ("model", "fort-pack"));
    assert!(tower[5].starts_with("1.0x9.0x1.0m") && !tower[5].contains("fort-pack"), "{o}");
    // in pack and name order, what has a picture numbered first; a sound is a line only
    let shot = l.iter().position(|l| l[2] == "rifle_shot_far").unwrap();
    assert!(l[shot][5].ends_with("(no picture)") && l[..shot].iter().all(|l| !l[5].contains("(no picture)")), "{o}");
    let pictured: Vec<(&str, &str)> = l[..shot].iter().map(|l| (l[4].as_str(), l[2].as_str())).collect();
    let mut sorted = pictured.clone();
    sorted.sort();
    assert_eq!(pictured, sorted, "{o}");
    // the same asked again is the same
    assert_eq!(todo_lines(&b.ok(&["describe", "todo"])), l);
    // -k with no picture: lines only; -n and --from page
    let s = b.ok(&["describe", "todo", "-k", "sound"]);
    assert!(!s.contains("sheet:") && todo_lines(&s).len() == 1, "{s}");
    let two = todo_lines(&b.ok(&["describe", "todo", "-n", "2", "--from", "2"]));
    assert_eq!((two.len(), two[0][1].as_str()), (2, l[1][1].as_str()));
    // what is described, and its variants, are not asked for again
    let (c, a) = b.fed(&["describe", "add", "-"], &format!("{}\twhat: stone watchtower; use: building\n", tower[1]));
    assert_eq!(c, 0, "{a}");
    let after = todo_lines(&b.ok(&["describe", "todo"]));
    assert!(after.len() == l.len() - 1 && after.iter().all(|x| !x[2].contains("GuardTower_0")), "{after:?}");
    // a describer of another name has its own list
    assert_eq!(todo_lines(&b.ok(&["describe", "todo", "--by", "other"])).len(), l.len());
    let all: String = after.iter().map(|x| format!("{}\twhat: thing\n", x[1])).collect();
    assert_eq!(b.fed(&["describe", "add", "-"], &all).0, 0);
    assert_eq!(b.ok(&["describe", "todo"]), "done\n");
}

#[test]
fn describe_add_keeps_good_lines_and_says_the_bad() {
    let b = Box_::new("addwords");
    b.library();
    let (tower, crate_) = (b.id("guard tower"), b.id("crate"));
    let input = format!("{tower}\twhat: stone\twatchtower;  also: keep\nno tab here\nzzzzzzzz\tword\n00000000\tword\n{crate_}\t   \n\n{crate_}\twhat: crate\n");
    let (c, o) = b.fed(&["describe", "add", "-", "--by", "mine"], &input);
    assert_eq!(c, 1, "{o}");
    assert!(o.contains("stored 2 by mine (2 in all), 4 bad lines skipped"), "{o}");
    for n in ["line 2: no tab", "line 3: zzzzzzzz: not an id", "line 4: no asset 00000000", "line 5: no words"] { assert!(o.contains(n), "{n}: {o}"); }
    let f = b.dir.join("home/words/mine.tsv");
    let t = std::fs::read_to_string(&f).unwrap();
    assert!(t.contains(&format!("{tower}\twhat: stone watchtower; also: keep\n")), "one line, tidied: {t}");
    // the same id again is replaced, from a file
    b.put("new.tsv", format!("{tower}\twhat: wooden lookout\n").as_bytes());
    let o = b.ok(&["describe", "add", b.dir.join("new.tsv").to_str().unwrap(), "--by", "mine"]);
    assert!(o.contains("stored 1 by mine (2 in all)"), "{o}");
    let t = std::fs::read_to_string(&f).unwrap();
    assert!(t.contains("wooden lookout") && !t.contains("stone") && t.lines().count() == 2, "{t}");
    assert!(b.ok(&["show", &tower]).contains("  is: what: wooden lookout"));
    // many bad lines: the first ten are named, the rest only counted
    let many: String = (0..25).map(|i| format!("{:08x}\tword\n", i + 1)).collect();
    let (c, o) = b.fed(&["describe", "add", "-", "--by", "mine"], &many);
    assert_eq!(c, 1, "{o}");
    assert_eq!(o.matches("; skipped").count(), 10, "{o}");
    assert!(o.contains("25 bad lines skipped (the first 10 shown)"), "{o}");
    // a name that could leave the folder is refused
    assert_eq!(b.fed(&["describe", "add", "-", "--by", "../x"], "").0, 2);
    assert!(b.ok(&["describe", "help"]).contains("what: <plain noun phrase, the thing as a player would name it>; also: <2-4 other words people search for>; use: <its role: wall piece, floor tile, door, prop, hero weapon, enemy, decoration, effect...>; style: <genre/era: medieval fantasy, pirate, gothic horror, sci-fi...>; mood: <1-2 words, or ->; look: <material and condition: mossy stone, rusty iron, clean wood>"));
}

#[test]
fn described_words_are_found_below_names_and_said() {
    let b = Box_::new("saidfind");
    b.library();
    let (tower, crate_) = (b.id("guard tower"), b.id("crate"));
    assert_eq!(b.afk(&["find", "pirate"]).0, 1);
    b.fed(&["describe", "add", "-"], &format!("{crate_}\twhat: treasure chest; also: loot; use: prop; style: pirate; mood: -; look: old wood\n{tower}\twhat: tower of crates; use: building; style: pirate; look: mossy stone\n"));
    let o = b.ok(&["find", "pirate chest"]);
    // the is: line says what the words were, without the search words or a mood that is not set
    assert!(first(&o).starts_with(&crate_) && !first(&o).contains("(described:"), "{o}");
    assert!(o.lines().nth(2).unwrap() == "  is: what: treasure chest; use: prop; style: pirate; look: old wood", "{o}");
    assert!(b.ok(&["show", &crate_]).contains("  is: what: treasure chest; also: loot; use: prop; style: pirate; mood: -; look: old wood"), "show says it all");
    assert!(first(&b.ok(&["find", "treasure"])).starts_with(&crate_));
    // through the same word groups and other forms as names
    assert!(first(&b.ok(&["find", "mossy rock"])).starts_with(&tower), "rock and stone stand for each other");
    // a name match comes before a described one
    let o = b.ok(&["find", "crate"]);
    let (c, t) = (o.find(&format!("{crate_}  SM_Prop_Crate_01")).unwrap(), o.find(&format!("{tower}  ")).expect(&o));
    assert!(c < t, "{o}");
    assert!(!o[c..].lines().next().unwrap().contains("described"), "found by its name: {o}");
    // the variants have their group's words, in show and in find
    let v = b.ok(&["find", "guard tower", "-s", "7..8.5"]);
    let var = first(&v)[..8].to_string();
    assert!(first(&v).contains("GuardTower_02"), "{v}");
    assert!(b.ok(&["show", &var]).lines().nth(1) == Some("  is (like SM_Bld_GuardTower_01): what: tower of crates; use: building; style: pirate; look: mossy stone"), "a variant borrows its design's words");
    assert!(first(&b.ok(&["find", "mossy", "-s", "7..8.5"])).starts_with(&var));
    // sheets, like and json say it too
    assert!(b.ok(&["sheet", &crate_, "-o", "c.png"]).contains("\n       is: what: treasure chest; use: prop; style: pirate; look: old wood\n"));
    assert!(b.ok(&["show", &crate_, "--json"]).contains("\"is\":\"what: treasure chest"));
    assert!(b.ok(&["find", "pirate chest", "--json"]).contains("\"is\":\"what: treasure chest"));
}

#[test]
fn every_describer_is_searched() {
    let b = Box_::new("whose");
    b.library();
    let crate_ = b.id("crate");
    b.fed(&["describe", "add", "-", "--by", "one"], &format!("{crate_}\twhat: pirate chest\n"));
    // the only one there is
    assert!(b.ok(&["find", "pirate"]).contains(&crate_));
    b.fed(&["describe", "add", "-", "--by", "two"], &format!("{crate_}\twhat: alien pod\n"));
    // two: both, said together in name order
    let (c, o) = b.afk(&["find", "pirate"]);
    assert!(c == 0 && o.contains("is: what: pirate chest; what: alien pod"), "{o}");
    assert!(b.ok(&["find", "alien"]).contains(&crate_));
    assert!(b.ok(&["show", &crate_]).contains("is: what: pirate chest; what: alien pod"));
    assert_eq!(b.afk(&["find", "alien", "--words", "two"]).0, 2, "one way to say it");
    // --no-words: nobody's, to compare
    let (c, o) = b.afk(&["find", "pirate", "--no-words"]);
    assert!(c == 1 && !o.contains("is:"), "{o}");
    let o = b.ok(&["score", &gold(&b, &format!("alien pod\t\t{crate_}\n"))]);
    assert!(o.contains("hit@5 100.0%"), "{o}");
    let o = b.afk(&["score", &gold(&b, &format!("alien pod\t\t{crate_}\n")), "--no-words"]).1;
    assert!(o.contains("hit@5 0.0%"), "{o}");
    // a describer moved out of words/ is searched no more
    std::fs::rename(b.dir.join("home/words/one.tsv"), b.dir.join("one.tsv")).unwrap();
    assert_eq!(b.afk(&["find", "pirate"]).0, 1);
    assert!(b.ok(&["show", &crate_]).contains("is: what: alien pod\n"));
    std::fs::rename(b.dir.join("one.tsv"), b.dir.join("home/words/one.tsv")).unwrap();
    // a damaged cache is made again
    for f in ["one", "two", "+all"] { std::fs::write(b.dir.join(format!("home/words/.{f}.cache")), b"AFKWRD01 broken").unwrap(); }
    assert!(b.ok(&["find", "alien"]).contains("is: what: pirate chest; what: alien pod"));
}

#[test]
fn commas_split_questions() {
    let b = Box_::new("commas");
    b.library();
    let apart = b.ok(&["find", "guard tower", "crate", "skull"]);
    assert_eq!(b.ok(&["find", "guard tower, crate, skull"]), apart);
    assert_eq!(b.ok(&["find", "guard", "tower,", "crate,skull"]), apart);
    // a bare pair is still one question
    assert_eq!(b.ok(&["find", "guard", "tower"]), b.ok(&["find", "guard tower"]));
    let (s, t) = (b.ok(&["sheet", "guard tower, crate", "-k", "model", "-o", "a.png"]), b.ok(&["sheet", "guard tower", "crate", "-k", "model", "-o", "a.png"]));
    assert_eq!(s, t);
}

#[test]
fn sheets_to_scale() {
    let b = Box_::new("toscale");
    b.library();
    let (tower, crate_) = (b.id("guard tower"), b.id("crate"));
    let px = |o: &str| { let f = named_png(o, "sheet: "); std::fs::read(f).unwrap() };
    let plain = px(&b.ok(&["sheet", &tower, &crate_, "-o", "p.png"]));
    let scaled = px(&b.ok(&["sheet", &tower, &crate_, "--to-scale", "-o", "s.png"]));
    assert_ne!(plain, scaled);
    let o = b.ok(&["find", "guard tower, crate", "-k", "model", "--sheet", "--to-scale"]);
    let p = named_png(&o, "sheet: ");
    // a reader that keeps only the first line (head) still has where the sheet is
    assert!(o.starts_with(&format!("sheet: {}\n", p.display())), "{o}");
    let o = b.ok(&["sheet", &tower, &crate_, "-o", "q.png"]);
    assert!(o.starts_with(&format!("sheet: {}\n", b.dir.join("game/q.png").display())), "{o}");
}

#[test]
fn a_folder_that_is_one_pack_is_named_after_itself() {
    let b = Box_::new("onepack");
    let png = |c: u32| fixture::frame_png(16, 16, c);
    // says so
    b.put("marked/PACK.md", b"a pack");
    b.put("marked/FBX/Things/Rock.png", &png(1));
    b.put("marked/Textures/Ground.png", &png(2));
    // one folder inside
    b.put("lone/Big Sound Library/Ambience/Wind.png", &png(3));
    b.put("lone/Big Sound Library/Doors/Creak.png", &png(4));
    // folders named for what they hold
    b.put("plain/FBX/Crane.png", &png(1));
    b.put("plain/OBJ/Crane.png", &png(2));
    b.put("plain/Textures/Vehicles/Bike.png", &png(3));
    // its own models folder
    b.put("own/Models/Mask.png", &png(4));
    b.put("own/Textures/Mask_Tex.png", &png(5));
    // a folder of packs stays a folder of packs, also when sorted by kind
    b.put("many/forest/Tree.png", &png(1));
    b.put("many/desert/Cactus.png", &png(2));
    b.put("bykind/ui/hud-pack/Bar.png", &png(3));
    b.put("bykind/ui/menu-pack/Button.png", &png(4));
    for d in ["marked", "lone", "plain", "own", "many", "bykind"] { b.ok(&["add", b.dir.join(d).to_str().unwrap()]); }
    b.ok(&["index"]);
    let packs: Vec<String> = b.ok(&["packs"]).lines().filter_map(|l| l.split("  ").next()).map(|s| s.trim().to_string()).collect();
    for p in ["marked", "lone", "plain", "own", "forest", "desert", "hud-pack", "menu-pack"] { assert!(packs.iter().any(|x| x == p), "{p} missing from {packs:?}"); }
    for p in ["FBX", "OBJ", "Textures", "Models", "Big Sound Library", "many", "bykind", "ui"] { assert!(!packs.iter().any(|x| x == p), "{p} is not a pack: {packs:?}"); }
}

#[test]
fn interfaces_and_effects_are_drawn_flat() {
    let b = Box_::new("flat");
    let g = |c: char| c.to_string().repeat(32);
    let put = |rel: &str, body: &[u8], guid: &str| {
        b.put(&format!("lib/ui-pack/Assets/{rel}"), body);
        // only the sprites are brought in as sprites; the flame's picture is a texture
        let mode = if rel.starts_with("Sprites/") { 1 } else { 0 };
        b.put(&format!("lib/ui-pack/Assets/{rel}.meta"), format!("fileFormatVersion: 2\nguid: {guid}\nspriteMode: {mode}\n").as_bytes());
    };
    put("Sprites/White.png", &fixture::png(8, 8, |_, _| [255, 255, 255, 255]), &g('a'));
    put("Sprites/Blue.png", &fixture::png(8, 8, |_, _| [0, 0, 255, 255]), &g('b'));
    // a red panel, a blue badge in its top right quarter
    let go = |id: u32, name: &str| format!("--- !u!1 &{id}\nGameObject:\n  m_Name: {name}\n  m_IsActive: 1\n");
    let rect = |id: u32, go: u32, father: u32, amax: &str, size: &str| format!("--- !u!224 &{id}\nRectTransform:\n  m_GameObject: {{fileID: {go}}}\n  m_Father: {{fileID: {father}}}\n  m_AnchorMin: {{x: 0.5, y: 0.5}}\n  m_AnchorMax: {{{amax}}}\n  m_AnchoredPosition: {{x: 0, y: 0}}\n  m_SizeDelta: {{{size}}}\n  m_Pivot: {{x: 0.5, y: 0.5}}\n");
    let img = |id: u32, go: u32, s: &str, c: &str| format!("--- !u!114 &{id}\nMonoBehaviour:\n  m_GameObject: {{fileID: {go}}}\n  m_Enabled: 1\n  m_Color: {{{c}}}\n  m_Sprite: {{fileID: 21300000, guid: {s}, type: 3}}\n");
    let ui = format!("%YAML 1.1\n{}{}{}{}{}{}", go(1, "Panel"), rect(2, 1, 0, "x: 0.5, y: 0.5", "x: 200, y: 100"), img(3, 1, &g('a'), "r: 1, g: 0, b: 0, a: 1"), go(11, "Badge"), rect(12, 11, 2, "x: 1, y: 1", "x: 0, y: 0"), img(13, 11, &g('b'), "r: 1, g: 1, b: 1, a: 1"));
    put("Prefabs/Menu_Panel_01.prefab", ui.as_bytes(), &g('c'));
    // a flame: a white picture tinted orange by the colour its particles start with
    put("Textures/Flame.png", &fixture::png(8, 8, |_, _| [255, 255, 255, 255]), &g('d'));
    put("Materials/Flame.mat", format!("%YAML 1.1\n--- !u!21 &2100000\nMaterial:\n  m_Name: Flame\n  m_Shader: {{fileID: 200, guid: 0000000000000000f000000000000000, type: 0}}\n  m_SavedProperties:\n    m_TexEnvs:\n    - _MainTex:\n        m_Texture: {{fileID: 2800000, guid: {}, type: 3}}\n", g('d')).as_bytes(), &g('e'));
    let fx = format!("%YAML 1.1\n{}--- !u!4 &2\nTransform:\n  m_GameObject: {{fileID: 1}}\n  m_Father: {{fileID: 0}}\n--- !u!198 &3\nParticleSystem:\n  m_GameObject: {{fileID: 1}}\n  InitialModule:\n    startColor:\n      minMaxState: 0\n      maxColor: {{r: 1, g: 0.5, b: 0, a: 1}}\n    startSize:\n      scalar: 0.5\n--- !u!199 &4\nParticleSystemRenderer:\n  m_GameObject: {{fileID: 1}}\n  m_Enabled: 1\n  m_Materials:\n  - {{fileID: 2100000, guid: {}, type: 2}}\n", go(1, "FX_Flame_01"), g('e'));
    put("Prefabs/FX/FX_Flame_01.prefab", fx.as_bytes(), &g('f'));
    // damaged: cut short, numbers that are not numbers, a parent that is itself
    put("Prefabs/Menu_Broken_01.prefab", ui[..ui.len() * 2 / 3].replace("200", "1e999").replace("{fileID: 0}", "{fileID: 2}").as_bytes(), &g('9'));
    put("Prefabs/Torch_Glow_01.prefab", fx.replace("FX_Flame_01", "Torch_Glow_01").as_bytes(), &g('8'));
    // effects that cannot be laid out: one shows the picture it wears, the other says it has none
    let off = fx.replace("m_Enabled: 1", "m_Enabled: 0");
    put("Prefabs/FX/FX_Hidden_01.prefab", off.replace("FX_Flame_01", "FX_Hidden_01").as_bytes(), &g('7'));
    put("Prefabs/FX/FX_Bare_01.prefab", off.replace("FX_Flame_01", "FX_Bare_01").replace(&g('e'), &g('0')).as_bytes(), &g('6'));
    // screen pieces with nothing to draw, or that a demo folder holds; a demo level with a screen piece in it is a scene
    let bare = format!("%YAML 1.1\n{}{}", go(1, "Label"), rect(2, 1, 0, "x: 0.5, y: 0.5", "x: 100, y: 20"));
    put("Prefabs/Menu_Label_01.prefab", bare.as_bytes(), &g('5'));
    put("Demo/Prefabs/Menu_Popup_01.prefab", ui.as_bytes(), &g('4'));
    put("Demo/Prefabs/Menu_Title_01.prefab", bare.as_bytes(), &g('3'));
    let level = format!("%YAML 1.1\n{}--- !u!4 &20\nTransform:\n  m_GameObject: {{fileID: 1}}\n  m_Father: {{fileID: 0}}\n{}{}", go(1, "Level"), go(11, "Hud"), rect(12, 11, 20, "x: 1, y: 1", "x: 10, y: 10"));
    put("Demo/Harbour_Level_01.prefab", level.as_bytes(), &g('2'));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
    b.ok(&["index"]);
    for (n, k) in [("Menu_Label_01", "ui"), ("Menu_Popup_01", "ui"), ("Menu_Title_01", "ui"), ("Harbour_Level_01", "scene")] {
        let o = b.ok(&["show", n]);
        assert!(o.lines().next().unwrap_or("").split_whitespace().any(|w| w == k), "{n} {k}: {o}");
    }
    assert!(b.ok(&["show", "Menu_Popup_01"]).contains("200x100px"));
    // got for Godot, a screen piece brings its pictures
    let o = b.ok(&["get", "Menu_Popup_01", "got", "--for", "godot"]);
    assert!(o.contains("White.png") && o.contains("Blue.png") && o.contains("user interface"), "{o}");
    let o = b.ok(&["show", "Menu_Panel_01"]);
    assert!(o.contains("200x100px"), "{o}");
    let o = b.ok(&["show", "Menu_Panel_01", "--json"]);
    assert!(o.contains("\"red\"") && o.contains("\"blue\""), "{o}");
    let o = b.ok(&["show", "FX_Flame_01", "--json"]);
    assert!(o.contains("\"effect\"") && o.contains("\"orange\""), "{o}");
    let o = b.ok(&["sheet", "Menu_Panel_01", "FX_Flame_01", "Menu_Broken_01", "-o", "../s.png"]);
    assert!(o.contains("user interface red blue") && o.contains("2 pictures laid out, 200x100 units"), "{o}");
    assert!(o.contains("effect orange") && o.contains("1 particle systems"), "{o}");
    assert!(o.contains("Menu_Broken_01") && std::fs::read(b.dir.join("s.png")).unwrap().starts_with(b"\x89PNG"), "{o}");
    let o = b.ok(&["sheet", "FX_Hidden_01", "FX_Bare_01", "-o", "../e.png"]);
    let said = |n: &str| o.lines().skip_while(|l| !l.contains(&format!("  {n}  "))).nth(1).unwrap_or("").trim().to_string();
    assert_eq!((said("FX_Hidden_01").as_str(), said("FX_Bare_01").as_str()), ("effect: the picture its particles wear, not where they go", "effect: nothing in it can be drawn"), "{o}");
    // what draws flat is found as what it is, wherever it sits and whatever it is called
    assert!(b.ok(&["find", "menu panel", "-k", "ui"]).contains("Menu_Panel_01"));
    assert!(b.ok(&["find", "torch glow", "-k", "vfx"]).contains("Torch_Glow_01"));
    assert!(b.ok(&["show", "Menu_Panel_01"]).lines().next().unwrap_or("").contains("  ui  "), "shown as ui");
}

#[test]
fn describers_adding_at_once_lose_nothing() {
    let b = Box_::new("addrace");
    b.library();
    let ids: Vec<String> = ["guard tower", "crate"].iter().map(|n| b.id(n)).collect();
    let all: Vec<String> = b.ok(&["where"]).lines().next().map(|p| std::fs::read_to_string(p.trim()).unwrap()).unwrap().lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').next().unwrap().to_string()).collect();
    assert!(all.len() >= 5 && ids.iter().all(|i| all.contains(i)), "{}", all.len());
    let kids: Vec<_> = all.iter().map(|id| {
        let f = b.dir.join(format!("w-{id}.tsv"));
        std::fs::write(&f, format!("{id}\twhat: thing {id}\n")).unwrap();
        Command::new(env!("CARGO_BIN_EXE_afk")).args(["describe", "add", f.to_str().unwrap(), "--by", "many"]).env("AFK_HOME", b.dir.join("home")).spawn().unwrap()
    }).collect();
    for mut k in kids { assert!(k.wait().unwrap().success()); }
    let t = std::fs::read_to_string(b.dir.join("home/words/many.tsv")).unwrap();
    for id in all.iter() { assert!(t.contains(&format!("{id}\twhat: thing {id}")), "{id} lost: {t}"); }
    assert!(!b.dir.join("home/words/.many.lock").exists());
}

/// A Godot scene that wears one material, and the material, with one picture.
fn worn_scene(b: &Box_, pack: &str, name: &str, mat: &str, pic: &str) {
    b.put(&format!("lib/{pack}/Prefabs/{name}.tscn"), format!("[gd_scene format=3]\n[ext_resource type=\"Material\" path=\"res://Mat/{mat}.tres\" id=\"1\"]\n[node name=\"{name}\" type=\"Node3D\"]\n").as_bytes());
    b.put(&format!("lib/{pack}/Mat/{mat}.tres"), format!("[gd_resource type=\"StandardMaterial3D\" format=3]\n[ext_resource type=\"Texture2D\" path=\"res://Tex/{pic}.png\" id=\"1\"]\n[resource]\nalbedo_texture = ExtResource(\"1\")\n").as_bytes());
}
#[test]
fn folders_and_materials_are_searched_below_names() {
    let b = Box_::new("filewords");
    let cube = |h: f64| fixture::cube(50.0, h, 100.0, 1.0, true, true);
    b.put("lib/house-pack/Props/Furniture/Kitchen/Version2/Table_01.fbx", &cube(80.0));
    b.put("lib/house-pack/Props/Kitchen_Table_02.fbx", &cube(90.0));
    b.put("lib/house-pack/Bld/Wall_01.fbx", &cube(300.0));
    b.put("lib/house-pack/Props/SM_Crate_01.fbx", &cube(60.0));
    b.put("lib/house-pack/FBX/Barrel_01.fbx", &cube(110.0));
    worn_scene(&b, "house-pack", "Barrel_01", "Rust_Metal_01", "rust");
    b.put("lib/house-pack/Tex/rust.png", &fixture::png(8, 8, |_, _| [120, 60, 30, 255]));
    b.put("lib/house-pack/Props/Rusty_Barrel_02.fbx", &cube(120.0));
    b.ok(&["add", "../lib", "--name", "lib"]);
    b.ok(&["index"]);
    // a folder's words find it, below what has the words in its name, and it says where they were
    let o = b.ok(&["find", "kitchen table"]);
    let (name, folder) = (o.find("Kitchen_Table_02"), o.find("Table_01"));
    assert!(name.is_some() && folder.is_some() && name < folder, "{o}");
    assert!(o.lines().any(|l| l.contains("Table_01") && l.contains("(folder: kitchen)")) && !o.lines().any(|l| l.contains("Kitchen_Table_02") && l.contains("(folder")), "{o}");
    // a version folder is not a word
    assert!(!b.afk(&["find", "version"]).1.contains("Table_01"));
    // what a material is called finds what wears it
    let o = b.ok(&["find", "rust barrel"]);
    let (name, worn) = (o.find("Rusty_Barrel_02"), o.find("Barrel_01"));
    assert!(name.is_some() && worn.is_some() && name < worn, "{o}");
    assert!(o.lines().any(|l| l.contains("Barrel_01") && l.contains("(material: rust)")), "{o}");
    assert!(b.ok(&["find", "rusty barrel"]).lines().any(|l| l.contains("Barrel_01") && l.contains("(material: rust)")));
    // a shortened folder is said in full; a storage prefix is not a word
    let o = b.ok(&["find", "building wall"]);
    assert!(first(&o).contains("Wall_01") && first(&o).contains("(folder: building)"), "{o}");
    assert!(!b.afk(&["find", "sm"]).1.contains("SM_Crate_01"));
}
#[test]
fn pack_labels_are_searched_lowest_and_at_once() {
    let b = Box_::new("labelled");
    let cube = |h: f64| fixture::cube(50.0, h, 100.0, 1.0, true, true);
    b.put("lib/sea-pack/Props/Barrel_03.fbx", &cube(100.0));
    b.put("lib/farm-pack/Props/Barrel_Oak_04.fbx", &cube(101.0));
    b.ok(&["add", "../lib", "--name", "lib"]);
    b.ok(&["index"]);
    // labelled, with no index run: the labelled pack's barrel comes first, and says why
    b.ok(&["label", "sea-pack", "pirate", "cove"]);
    let o = b.ok(&["find", "pirate barrel"]);
    assert!(first(&o).contains("Barrel_03") && first(&o).contains("(pack: pirate)"), "{o}");
    assert!(b.ok(&["find", "barrel", "-p", "cove"]).contains("Barrel_03"));
    // a name, then a folder, then the label
    b.put("lib/farm-pack/Props/Pirate_Barrel_05.fbx", &cube(102.0));
    b.put("lib/farm-pack/Pirate/Barrel_Iron_06.fbx", &cube(103.0));
    b.ok(&["index"]);
    let o = b.ok(&["find", "pirate barrel", "-n", "5"]);
    let at = |n: &str| o.find(n).unwrap_or_else(|| panic!("{n}: {o}"));
    assert!(at("Pirate_Barrel_05") < at("Barrel_Iron_06") && at("Barrel_Iron_06") < at("Barrel_03"), "{o}");
}
#[test]
fn models_get_style_tags_from_what_they_wear() {
    let b = Box_::new("style");
    let cube = |h: f64| fixture::cube(50.0, h, 100.0, 1.0, true, true);
    for n in ["Crate_Flat", "Crate_Grain"] { b.put(&format!("lib/yard-pack/FBX/{n}.fbx"), &cube(100.0)); }
    worn_scene(&b, "yard-pack", "Crate_Flat", "Palette_Mat", "Atlas_01");
    b.put("lib/yard-pack/Tex/Atlas_01.png", &fixture::png(256, 256, |x, y| { let k = (x / 32 + y / 32 * 8) as u8; [k.wrapping_mul(67), k.wrapping_mul(131), k.wrapping_mul(29), 255] }));
    worn_scene(&b, "yard-pack", "Crate_Grain", "Grain_Mat", "Grain_01");
    b.put("lib/yard-pack/Tex/Grain_01.png", &fixture::png(64, 64, |x, y| { let g = ((x * 73 ^ y * 151).wrapping_mul(2654435761) >> 11 & 127) as u8; [90 + g, 60 + g / 2, 30, 255] }));
    // and a normal map that makes it bumpy
    b.put("lib/yard-pack/Mat/Grain_Mat.tres", b"[gd_resource type=\"StandardMaterial3D\" format=3]\n[ext_resource type=\"Texture2D\" path=\"res://Tex/Grain_01.png\" id=\"1\"]\n[ext_resource type=\"Texture2D\" path=\"res://Tex/Grain_Normal.png\" id=\"2\"]\n[resource]\nalbedo_texture = ExtResource(\"1\")\nnormal_enabled = true\nnormal_texture = ExtResource(\"2\")\n");
    b.put("lib/yard-pack/Tex/Grain_Normal.png", &fixture::png(64, 64, |x, y| { let (u, v) = ((x as f32 / 5.0).sin() * 0.5, (y as f32 / 5.0).cos() * 0.5); let k = (1.0 - u * u - v * v).sqrt(); [128 + (u * 127.0) as u8, (128.0 + v * 127.0) as u8, (128.0 + k * 127.0) as u8, 255] }));
    b.ok(&["add", "../lib", "--name", "lib"]);
    b.ok(&["index"]);
    let flat = b.ok(&["show", "Crate_Flat"]);
    assert!(flat.contains("flat-coloured") && !flat.contains("detailed"), "{flat}");
    let grain = b.ok(&["show", "Crate_Grain"]);
    assert!(grain.contains("detailed") && !grain.contains("flat-coloured"), "{grain}");
    // the tags are searched and shown in the facts line
    let o = b.ok(&["find", "detailed crate"]);
    assert!(first(&o).contains("Crate_Grain") && first(&o).contains("detailed"), "{o}");
}

/// A pack where one barrel is described: its family, a look-alike, a far one, a nameless one, and another pack's.
fn kin(b: &Box_) -> String {
    let cube = |w, h, d| fixture::cube(w, h, d, 1.0, true, true);
    for (p, s) in [("SM_Prop_Barrel_01", [100.0, 120.0, 100.0]), ("SM_Prop_Barrel_02", [100.0, 110.0, 100.0]), ("SM_Prop_Barrel_B", [100.0, 140.0, 100.0]),
        ("SM_Prop_Barrel_Tall_01", [100.0, 122.0, 100.0]), ("SM_Prop_Barrel_Huge_01", [400.0, 60.0, 30.0]), ("SM_Prop_Rock_01", [100.0, 121.0, 100.0]),
        ("SM_Prop_Keg_01", [300.0, 30.0, 80.0]), ("SM_Prop_Bench_01", [500.0, 50.0, 90.0]), ("SM_Prop_Lamp_01", [20.0, 400.0, 20.0]), ("SM_Prop_Fence_01", [600.0, 100.0, 10.0]), ("SM_Prop_Sign_01", [80.0, 200.0, 8.0])] {
        b.put(&format!("lib/models/keep-pack/FBX/{p}.fbx"), &cube(s[0], s[1], s[2]));
    }
    for (p, s) in [("SM_Prop_Barrel_03", [100.0, 121.0, 100.0]), ("SM_Prop_Barrel_Short_01", [100.0, 119.0, 100.0]), ("SM_Prop_Box_01", [300.0, 20.0, 300.0])] {
        b.put(&format!("lib/models/far-pack/FBX/{p}.fbx"), &cube(s[0], s[1], s[2]));
    }
    b.ok(&["add", b.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
    b.ok(&["index"]);
    let id = first(&b.ok(&["find", "barrel", "-p", "keep-pack"]))[..8].to_string();
    b.fed(&["describe", "add", "-"], &format!("{id}\twhat: oak barrel; also: cask, keg; use: prop; style: medieval; mood: calm; look: clean wood\n"));
    id
}
#[test]
fn undescribed_kin_borrow_words_below_their_own() {
    let b = Box_::new("borrow");
    let barrel = kin(&b);
    let at = |o: &str, name: &str| o.lines().position(|l| l.contains(&format!("  {name}  "))).unwrap_or(usize::MAX);
    // the name first, then the described one, its family, then its look-alike
    let o = b.ok(&["find", "keg", "-n", "20"]);
    let (keg, own, fam, looks) = (at(&o, "SM_Prop_Keg_01"), at(&o, "SM_Prop_Barrel_01"), at(&o, "SM_Prop_Barrel_B"), at(&o, "SM_Prop_Barrel_Tall_01"));
    assert!(keg < own && own < fam && fam < looks && looks < usize::MAX, "{o}");
    assert!(!o.lines().nth(own).unwrap().contains("(described:") && o.lines().nth(own + 1).unwrap().starts_with("  is: "), "{o}");
    // a family member borrows every field, and says whose
    assert!(!o.lines().nth(fam).unwrap().contains("(borrowed:"), "{o}");
    assert_eq!(o.lines().nth(fam + 1), Some("  is (like SM_Prop_Barrel_01): what: oak barrel; use: prop; style: medieval; mood: calm; look: clean wood"), "{o}");
    // a look-alike sharing a word of the name borrows what it is and its use, never its style, mood or look
    assert_eq!(o.lines().nth(looks + 1), Some("  is (like SM_Prop_Barrel_01): what: oak barrel; use: prop"), "{o}");
    let o = b.ok(&["find", "medieval", "-n", "20"]);
    assert!(at(&o, "SM_Prop_Barrel_B") < usize::MAX && at(&o, "SM_Prop_Barrel_Tall_01") == usize::MAX, "{o}");
    // one as close with no word of its name in common, one far, and those of another pack borrow nothing
    let o = b.ok(&["find", "cask", "-n", "20"]);
    for n in ["SM_Prop_Rock_01", "SM_Prop_Barrel_Huge_01", "SM_Prop_Barrel_03", "SM_Prop_Barrel_Short_01"] { assert_eq!(at(&o, n), usize::MAX, "{n}: {o}"); }
    let like = b.ok(&["like", &barrel, "-n", "20"]);
    assert!(at(&like, "SM_Prop_Rock_01") < at(&like, "SM_Prop_Barrel_Tall_01") && at(&like, "SM_Prop_Barrel_03") < usize::MAX, "they are as close: {like}");
    // borrowed words are still to be described; a design's variants are not
    let todo = b.ok(&["describe", "todo", "-p", "keep-pack", "-n", "36"]);
    assert!(todo.contains("SM_Prop_Barrel_Tall_01") && todo.contains("SM_Prop_Barrel_B") && !todo.contains("SM_Prop_Barrel_02"), "{todo}");
    // show and json say it
    let tall = o.lines().find(|l| l.contains("SM_Prop_Barrel_Tall_01")).unwrap()[..8].to_string();
    assert!(b.ok(&["show", &tall]).contains("\n  is (like SM_Prop_Barrel_01): what: oak barrel"));
    assert!(b.ok(&["find", "cask", "--json"]).contains("\"is_like\":\"SM_Prop_Barrel_01\""));
}

#[test]
fn a_file_in_two_packs_is_handed_out_from_the_pack_asked() {
    let b = Box_::new("ownpath");
    b.library();
    // what pick hands out after a find with a sheet
    let path = |args: &[&str]| { let o = b.ok(args); let id = &o.lines().nth(2).unwrap()[..8]; b.ok(&["pick", &format!("crate={id}")]).lines().next().unwrap().split('\t').nth(4).unwrap().to_string() };
    assert!(path(&["find", "crate", "-n", "1", "--sheet"]).contains("/fort-pack/"), "unasked, the first pack's copy");
    let o = path(&["find", "crate", "-p", "other-pack", "-n", "1", "--sheet"]);
    assert!(o.contains("/other-pack/") && o.ends_with("SM_Prop_Crate_01.fbx"), "{o}");
    let s = b.ok(&["find", "crate", "-p", "other-pack", "-n", "1"]);
    assert!(s.contains("other-pack"), "{s}");
}

#[test]
fn show_hands_out_the_copy_in_the_pack_asked() {
    let b = Box_::new("ownshow");
    b.library();
    let id = b.id("crate");
    let path = |args: &[&str]| b.ok(args).lines().next().unwrap().split('\t').nth(2).unwrap().to_string();
    assert!(path(&["show", &id, "--paths"]).contains("/fort-pack/"));
    assert!(path(&["show", &id, "-p", "other-pack", "--paths"]).contains("/other-pack/"));
}
/// A scene whose one material or picture is named by its file, as models name what they wear.
fn wearing(b: &Box_, pack: &str, name: &str, file: &str) {
    b.put(&format!("lib/{pack}/Prefabs/{name}.tscn"), format!("[gd_scene format=3]\n[ext_resource type=\"Material\" path=\"res://Tex/{file}\" id=\"1\"]\n[node name=\"{name}\" type=\"Node3D\"]\n").as_bytes());
}
fn chart() -> Vec<u8> { fixture::png(256, 256, |x, y| { let k = (x / 32 + y / 32 * 8) as u8; [k.wrapping_mul(67), k.wrapping_mul(131), k.wrapping_mul(29), 255] }) }
fn gradient() -> Vec<u8> { fixture::png(64, 64, |x, y| { let g = ((x * 73 ^ y * 151).wrapping_mul(2654435761) >> 11 & 127) as u8; [90 + g, 60 + g / 2, 30, 255] }) }
fn tags_of(b: &Box_, name: &str) -> String { b.ok(&["show", name]) }
#[test]
fn a_name_is_matched_by_its_bare_name_in_the_pack_then_in_any_pack() {
    let b = Box_::new("barename");
    let cube = |h: f64| fixture::cube(50.0, h, 100.0, 1.0, true, true);
    b.put("lib/own-pack/FBX/Crate_Psd.fbx", &cube(100.0));
    wearing(&b, "own-pack", "Crate_Psd", "Atlas_01.psd");
    b.put("lib/own-pack/Tex/Atlas_01.png", &chart());
    b.put("lib/far-pack/FBX/Crate_Far.fbx", &cube(101.0));
    wearing(&b, "far-pack", "Crate_Far", "Chart_02.PSD");
    b.put("lib/other-pack/Tex/chart_02.png", &chart());
    b.put("lib/own-pack/FBX/Crate_None.fbx", &cube(102.0));
    wearing(&b, "own-pack", "Crate_None", "Nothing_03.psd");
    b.ok(&["add", "../lib", "--name", "lib"]);
    b.ok(&["index"]);
    assert!(tags_of(&b, "Crate_Psd").contains("flat-coloured"), "{}", tags_of(&b, "Crate_Psd"));
    assert!(tags_of(&b, "Crate_Far").contains("flat-coloured"), "{}", tags_of(&b, "Crate_Far"));
    assert!(!tags_of(&b, "Crate_None").contains("flat-coloured"));
}
#[test]
fn a_picture_worn_by_many_of_a_pack_is_its_atlas_and_flat() {
    let b = Box_::new("atlas");
    let cube = |h: f64| fixture::cube(50.0, h, 100.0, 1.0, true, true);
    for i in 0..22 {
        b.put(&format!("lib/many-pack/FBX/Prop_{i:02}.fbx"), &cube(100.0 + i as f64));
        wearing(&b, "many-pack", &format!("Prop_{i:02}"), "Soft_01.png");
    }
    b.put("lib/many-pack/Tex/Soft_01.png", &gradient());
    for i in 0..2 {
        b.put(&format!("lib/few-pack/FBX/Item_{i:02}.fbx"), &cube(100.0 + i as f64));
        wearing(&b, "few-pack", &format!("Item_{i:02}"), "Soft_02.png");
    }
    b.put("lib/few-pack/Tex/Soft_02.png", &gradient());
    // a picture no file of the library has, worn by many of a pack, is its atlas too; a few wearing another are not
    for i in 0..21 {
        b.put(&format!("lib/gone-pack/FBX/Part_{i:02}.fbx"), &cube(100.0 + i as f64));
        wearing(&b, "gone-pack", &format!("Part_{i:02}"), "Lost_01.psd");
    }
    b.ok(&["add", "../lib", "--name", "lib"]);
    b.ok(&["index"]);
    let many = tags_of(&b, "Prop_05");
    assert!(many.contains("flat-coloured"), "{many}");
    let few = tags_of(&b, "Item_01");
    assert!(!few.contains("flat-coloured"), "{few}");
    let gone = tags_of(&b, "Part_03");
    assert!(gone.contains("flat-coloured"), "{gone}");
    assert!(!b.ok(&["show", "Soft_01"]).contains("palette"));
}

fn split(b: &Box_, args: &[&str], env: &[(&str, &str)]) -> (i32, String, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_afk"));
    c.args(args).env("AFK_HOME", b.dir.join("home")).env("TMPDIR", b.tmp()).current_dir(b.dir.join("game"));
    for (k, v) in env { c.env(k, v); }
    let o = c.output().unwrap();
    (o.status.code().unwrap(), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

#[test]
fn a_set_s_piece_from_another_pack_is_said_with_the_set_pack_s_own() {
    let b = Box_::new("odd");
    for n in ["Chair", "Table", "Bed", "Lamp_Wall"] { b.put(&format!("lib/models/manor-pack/FBX/SM_Prop_{n}_01.fbx"), &fixture::cube(100.0, 100.0, 100.0, 1.0, true, true)); }
    b.put("lib/models/street-pack/FBX/SM_Prop_Lamp_01.fbx", &fixture::cube(40.0, 300.0, 40.0, 1.0, true, true));
    b.put("lib/models/street-pack/FBX/SM_Prop_Mailbox_01.fbx", &fixture::cube(50.0, 120.0, 40.0, 1.0, true, true));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let id = |n: &str, p: &str| { let o = b.ok(&["find", n, "-p", p, "-k", "model", "-n", "1"]); o.lines().nth(1).unwrap().split_whitespace().next().unwrap().to_string() };
    let (chair, table, bed, lamp, mail, own) = (id("chair", "manor-pack"), id("table", "manor-pack"), id("bed", "manor-pack"), id("lamp", "street-pack"), id("mailbox", "street-pack"), id("lamp", "manor-pack"));
    b.ok(&["sheet", &chair, &table, &bed, &lamp, &mail]);
    let ps = [format!("chair={chair}"), format!("table={table}"), format!("bed={bed}"), format!("wall_lamp={lamp}"), format!("mailbox={mail}")];
    let args: Vec<&str> = std::iter::once("pick").chain(ps.iter().map(|s| s.as_str())).collect();
    let (c, _, e) = split(&b, &args, &[]);
    // the lamp has a namesake in the set's pack; the mailbox has none, so it is not called out
    assert!(c == 0 && e.contains("odd one out: wall_lamp is from street-pack, the rest from manor-pack") && e.contains(&own), "{e}");
    assert!(!e.contains("odd one out: mailbox"), "{e}");
    // a set of two packs half and half has no set pack
    let (_, _, e) = split(&b, &["pick", &ps[0], &ps[3], &ps[4]], &[]);
    assert!(!e.contains("odd one out"), "{e}");
}

#[test]
fn a_screen_piece_from_another_interface_is_said_apart_from_the_world_s_set() {
    let b = Box_::new("oddui");
    for n in ["Chair", "Table", "Bed"] { b.put(&format!("lib/models/manor-pack/FBX/SM_Prop_{n}_01.fbx"), &fixture::cube(100.0, 100.0, 100.0, 1.0, true, true)); }
    for (k, n) in ["manor-hud/UI/Button_01", "manor-hud/UI/HealthBar_01", "manor-hud/UI/Frame_01", "manor-hud/UI/Icon_Coin_01", "neon-hud/UI/Frame_02", "neon-hud/UI/Crown_01", "neon-hud/UI/Coin_02"].iter().enumerate() {
        b.put(&format!("lib/{n}.png"), &fixture::png(16 + k as u32, 16, |x, _| [x as u8 * 9, 40, 200, 255]));
    }
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let id = |n: &str, p: &str, k: &str| { let o = b.ok(&["find", n, "-p", p, "-k", k, "-n", "1"]); o.lines().nth(1).unwrap().split_whitespace().next().unwrap().to_string() };
    let roles = [("chair", id("chair", "manor-pack", "model")), ("table", id("table", "manor-pack", "model")), ("bed", id("bed", "manor-pack", "model")),
        ("button", id("button", "manor-hud", "ui")), ("health_bar", id("health bar", "manor-hud", "ui")), ("hud_frame", id("frame", "neon-hud", "ui")), ("crown_icon", id("crown", "neon-hud", "ui"))];
    let mut sheet = vec!["sheet"];
    sheet.extend(roles.iter().map(|r| r.1.as_str()));
    b.ok(&sheet);
    let pick = |take: &[usize]| { let ps: Vec<String> = take.iter().map(|k| format!("{}={}", roles[*k].0, roles[*k].1)).collect(); let args: Vec<&str> = std::iter::once("pick").chain(ps.iter().map(|s| s.as_str())).collect(); split(&b, &args, &[]).2 };
    // the world's set comes from one pack and the screen's from another: neither is odd beside the other
    assert!(!pick(&[0, 1, 2, 3, 4]).contains("odd one out"));
    // the frame has a namesake in the screen set's pack; the crown has none, and the word icon alone names nothing
    let e = pick(&[0, 1, 2, 3, 4, 5, 6]);
    assert!(e.contains("odd one out: hud_frame is from neon-hud, the rest from manor-hud") && e.contains("Frame_01"), "{e}");
    assert!(!e.contains("odd one out: crown_icon") && e.matches("odd one out").count() == 1, "{e}");
    // one screen piece from each of two packs is no set
    assert!(!pick(&[3, 5]).contains("odd one out"));
}

#[test]
fn pick_says_what_was_not_looked_at_and_draws_it() {
    let b = Box_::new("pick");
    b.library();
    let id = b.id("guard tower");
    let w = format!("wall={id}");
    // picked unseen: taken, said in one line, and drawn on the set's sheet
    let (c, o, e) = split(&b, &["pick", &w], &[]);
    assert!(c == 0 && o.starts_with(&format!("wall\t{id}\tmodel")), "{o}{e}");
    assert!(e.contains(&format!("not on a recent sheet: {id} SM_Bld_GuardTower_01")) && e.contains("sheet: "), "{e}");
    // the set's sheet showed it, so the next pick says nothing of it
    let (c, _, e) = split(&b, &["pick", &w], &[]);
    assert!(c == 0 && !e.contains("not on a recent sheet"), "{e}");
    b.ok(&["sheet", &id]);
    let (c, o, e) = split(&b, &["pick", &w], &[]);
    assert_eq!(c, 0, "{e}");
    let f: Vec<&str> = o.trim_end().split('\t').collect();
    assert_eq!((f[0], f[1], f[2], f[3]), ("wall", id.as_str(), "model", "fort-pack"), "{o}");
    assert!(Path::new(f[4]).is_file(), "{o}");
    assert!(e.contains("sheet: "), "{e}");
    // no role
    assert!(split(&b, &["pick", &id], &[]).1.starts_with("-\t"));
    // a role nothing fits
    let (c, o, e) = split(&b, &["pick", &w, "gate=none"], &[]);
    assert!(c == 0 && o.lines().nth(1) == Some("gate\tnone"), "{o}{e}");
    // the log's window
    let (c, _, e) = split(&b, &["pick", &w], &[("AFK_SEEN_HOURS", "0")]);
    assert!(c == 0 && e.contains("not on a recent sheet"), "{e}");
}

#[test]
fn pick_lets_sounds_pass_and_json_parses() {
    let b = Box_::new("pickjson");
    b.library();
    let (c, o, e) = split(&b, &["pick", "hit=rifle_shot_far", "--json"], &[]);
    assert_eq!(c, 0, "{e}");
    assert!(o.starts_with("[{\"role\":\"hit\"") && o.contains("\"kind\":\"sound\"") && o.contains("rifle_shot_far.wav\"}]"), "{o}");
    assert!(!e.contains("sheet:"), "no picture, no sheet: {e}");
}

#[test]
fn pick_takes_the_pack_it_was_seen_in() {
    let b = Box_::new("pickpack");
    b.library();
    let id = b.id("crate");
    b.ok(&["sheet", "crate", "-p", "other-pack"]);
    let (c, o, e) = split(&b, &["pick", &format!("box={id}")], &[]);
    assert_eq!(c, 0, "{e}");
    let f: Vec<&str> = o.trim_end().split('\t').collect();
    assert_eq!(f[3], "other-pack", "{o}");
    assert!(f[4].contains("other-pack"), "{o}");
}

#[test]
fn pick_fails_cleanly_on_an_unknown_word() {
    let b = Box_::new("pickbad");
    b.library();
    let (c, o, e) = split(&b, &["pick", "x=rifle_shot_far", "nosuchthing"], &[]);
    assert_eq!((c, o.as_str()), (1, ""));
    assert!(e.contains("nosuchthing"), "{e}");
}

#[test]
fn pick_reads_the_seen_log_it_is_given() {
    let b = Box_::new("pickseen");
    b.library();
    let id = b.id("guard tower");
    let (a, z) = (b.dir.join("a.tsv"), b.dir.join("b.tsv"));
    let (a, z) = (a.to_str().unwrap(), z.to_str().unwrap());
    assert_eq!(split(&b, &["sheet", &id], &[("AFK_SEEN", a)]).0, 0);
    assert!(!split(&b, &["pick", &id], &[("AFK_SEEN", a)]).2.contains("not on a recent sheet"));
    assert!(split(&b, &["pick", &id], &[("AFK_SEEN", z)]).2.contains("not on a recent sheet"));
}

#[test]
fn a_name_with_a_prefix_is_found_by_name() {
    let b = Box_::new("byname");
    // the prefix is a word of another name, so it is a known word that names nothing here
    b.put("lib/models/fort-pack/FBX/Rock_SM_Big_01.fbx", &fixture::cube(50.0, 50.0, 50.0, 1.0, true, true));
    b.library();
    let o = b.ok(&["show", "SM_Bld_GuardTower_02", "--paths"]);
    assert!(o.trim_end().ends_with("SM_Bld_GuardTower_02.fbx"), "{o}");
}

fn gold(b: &Box_, lines: &str) -> String {
    b.put("gold/g.tsv", lines.as_bytes());
    b.dir.join("gold/g.tsv").to_str().unwrap().to_string()
}

#[test]
fn score_counts_a_first_ranked_answer_and_an_absent_one() {
    let b = Box_::new("score");
    b.library();
    let (tower, skull) = (b.id("guard tower"), b.id("skull icon"));
    let g = gold(&b, &format!("# a comment\n\nguard tower\t\t{tower}\nguard tower\t\t{skull}\n"));
    let (c, o) = b.afk(&["score", &g]);
    assert_eq!(c, 0, "{o}");
    assert!(o.contains("guard tower  1 1.00 1.00  (first right at 1)"), "{o}");
    assert!(o.contains("guard tower  0 0.00 0.00  (none in the first 20)"), "{o}");
    assert!(o.contains("2 queries: hit@5 50.0%  recall@10 50.0%  MRR 0.500"), "{o}");
    assert!(o.contains("took "), "{o}");
}

#[test]
fn score_reports_a_bad_line_and_a_gone_id_and_goes_on() {
    let b = Box_::new("scorebad");
    b.library();
    let tower = b.id("guard tower");
    let g = gold(&b, &format!("guard tower\n\tfirst\t{tower}\nguard tower\t\tzzzz\nguard tower\t--nosuch\t{tower}\nguard tower\t\t{tower} deadbeef\nguard tower\t\t{tower} deadbeef\n"));
    let (c, o) = b.afk(&["score", &g]);
    assert_eq!(c, 0, "{o}");
    for n in [1, 2, 3, 4] { assert!(o.contains(&format!("line {n}: ")), "line {n}: {o}"); }
    assert_eq!(o.matches("gone: deadbeef").count(), 1, "{o}");
    assert!(o.contains("2 queries: hit@5 100.0%"), "the good line scored, the gone id left out: {o}");
}

#[test]
fn score_keeps_a_base_and_says_worse_when_it_fell() {
    let b = Box_::new("scorebase");
    b.library();
    let tower = b.id("guard tower");
    let g = gold(&b, &format!("guard tower\t\t{tower}\n"));
    let (c, o) = b.afk(&["score", &g, "--accept"]);
    assert_eq!(c, 0, "{o}");
    let base = b.dir.join("gold/g.base.tsv");
    assert!(std::fs::read_to_string(&base).unwrap().starts_with("guard tower\t\t1"), "base written");
    let (c, o) = b.afk(&["score", &g]);
    assert_eq!(c, 0, "{o}");
    assert!(!o.contains("worse") && !o.contains("better"), "{o}");
    // a base that expected more than there is
    std::fs::write(&base, "guard tower\t\t1\t1\t1\n").unwrap();
    let g2 = gold(&b, &format!("guard tower\t\t{tower}\nguard tower\t-k sound\t{tower}\n"));
    let (c, o) = b.afk(&["score", &g2]);
    assert_eq!(c, 0, "a query the base lacks is not compared: {o}");
    std::fs::write(&base, "guard tower\t\t1\t1\t1\nguard tower\t-k sound\t1\t1\t1\n").unwrap();
    let (c, o) = b.afk(&["score", &g2]);
    assert_eq!(c, 1, "{o}");
    assert!(o.contains("worse: hit@5 1 -> 0"), "{o}");
    assert!(o.contains("against the base: hit@5 -50.0"), "{o}");
}

#[test]
fn score_honours_the_flags_of_a_line() {
    let b = Box_::new("scoreflags");
    b.library();
    let rifle = b.id("distant gun -k sound");
    let g = gold(&b, &format!("distant gun\t-k sound\t{rifle}\ndistant gun\t-k model\t{rifle}\n"));
    let (c, o) = b.afk(&["score", &g]);
    assert_eq!(c, 0, "{o}");
    assert!(o.contains("distant gun [-k sound]  1 1.00 1.00"), "{o}");
    assert!(o.contains("distant gun [-k model]  0 0.00 0.00"), "{o}");
}

#[test]
fn score_says_better_when_a_measure_rose() {
    let b = Box_::new("scorebetter");
    b.library();
    let tower = b.id("guard tower");
    let g = gold(&b, &format!("guard tower\t\t{tower}\n"));
    b.ok(&["score", &g, "--accept"]);
    std::fs::write(b.dir.join("gold/g.base.tsv"), "guard tower\t\t0\t0\t0\n").unwrap();
    let (c, o) = b.afk(&["score", &g]);
    assert_eq!(c, 0, "{o}");
    assert!(o.contains("better: hit@5 0 -> 1"), "{o}");
}
#[test]
fn the_thing_asked_for_is_not_found_in_its_pack_alone() {
    let b = Box_::new("headword");
    let cube = |h: f64| fixture::cube(50.0, h, 100.0, 1.0, true, true);
    b.put("lib/blast-pack/Props/Fire_01.fbx", &cube(100.0));
    b.put("lib/war-pack/Props/Explosion_01.fbx", &cube(101.0));
    b.ok(&["add", "../lib", "--name", "lib"]);
    b.ok(&["index"]);
    b.ok(&["label", "blast-pack", "explosion"]);
    // a fire from a pack labelled explosion is not an explosion: the explosion with no fire comes first
    let o = b.ok(&["find", "fire explosion"]);
    let at = |n: &str| o.find(n).unwrap_or_else(|| panic!("{n}: {o}"));
    assert!(at("Explosion_01") < at("Fire_01"), "{o}");
    // a word that is not the last still counts from the pack
    b.ok(&["label", "war-pack", "pirate"]);
    assert!(first(&b.ok(&["find", "pirate explosion"])).contains("Explosion_01"));
}
#[test]
fn score_says_a_question_with_no_right_answer_and_leaves_it_out() {
    let b = Box_::new("scorenone");
    b.library();
    let tower = b.id("guard tower");
    let g = gold(&b, &format!("guard tower\t\t{tower}\nmossy unicorn\t-k model\t\n"));
    let (c, o) = b.afk(&["score", &g]);
    assert_eq!(c, 0, "{o}");
    assert!(o.contains("mossy unicorn [-k model]  not scored: no right answer"), "{o}");
    assert!(o.contains("1 queries: hit@5 100.0%  recall@10 100.0%  MRR 1.000 (1 with no right answer not scored)"), "{o}");
}
#[test]
fn score_runs_like_questions_and_says_what_was_found_not_judged() {
    let b = Box_::new("scorelike");
    b.library();
    let (tower, skull) = (b.id("guard tower"), b.id("skull icon"));
    let like = b.ok(&["like", &tower, "-n", "20"]);
    let lid = like.lines().nth(1).and_then(|l| l.split_whitespace().nth(1)).unwrap_or_else(|| panic!("{like}")).to_string();
    let g = gold(&b, &format!("like {tower}\t\t{lid}\nguard tower\t\t{skull}\t\nguard tower\t\t{tower}\n"));
    let (c, o) = b.afk(&["score", &g]);
    assert_eq!(c, 0, "{o}");
    assert!(!o.contains("line 1:") && o.contains(&format!("like {tower}  1 ")), "a like question is scored: {o}");
    // a fourth column, even empty, says what is judged: what else was found is said
    let l2 = o.lines().nth(1).unwrap_or_default();
    assert!(l2.contains("(not judged in the first 10: ") && l2.contains(&tower), "{o}");
    assert!(o.contains("found not judged"), "{o}");
}

/// Packs for themes: a small one of cellar things, a big one with as many, a labelled one, one that has both words,
/// and a sound pack.
fn themed(b: &Box_) {
    let cube = |h: f64| fixture::cube(50.0, h, 100.0, 1.0, true, true);
    let mut h = 100.0;
    let mut put = |rel: &str| { h += 1.0; b.put(&format!("lib/{rel}.fbx"), &cube(h)); };
    // folders that only say a file format or the pack's name are passed over for the one above
    for n in ["Cellar_Shelf_01", "Cellar_Barrel_01", "Cellar_Door_01", "Cellar_Door_02"] { put(&format!("keep-pack/Props/FBX/{n}")); }
    for n in ["Wall_Stone_01", "Wall_Arch_01"] { put(&format!("keep-pack/Walls/KeepPack/{n}")); }
    let word = |mut i: usize| { let mut w = String::new(); for _ in 0..3 { w.push((b'a' + (i % 26) as u8) as char); i /= 26; } w };
    for i in 0..40 { put(&format!("big-pack/Crates/Crate_{}", word(i * 7 + 3))); }
    for n in ["Cellar_Rack_01", "Cellar_Lamp_01", "Cellar_Step_01"] { put(&format!("big-pack/Cellar/{n}")); }
    for n in ["Ship_01", "Dock_01", "Mast_01"] { put(&format!("sea-pack/Boats/{n}")); }
    for n in ["Pirate_Flag_01", "Pirate_Chest_01", "Cellar_Rum_01"] { put(&format!("rum-pack/Props/{n}")); }
    b.put("lib/drip-pack/cellar_drip.wav", &fixture::wav_bytes(800));
    b.ok(&["add", "../lib", "--name", "lib"]);
    b.ok(&["index"]);
    b.ok(&["label", "sea-pack", "pirate", "harbour"]);
}
/// The packs a theme answer ranks, in order.
fn ranked(o: &str) -> Vec<String> { o.lines().filter(|l| l.starts_with(|c: char| c.is_ascii_digit())).filter_map(|l| l.split_whitespace().nth(1)).map(String::from).collect() }
/// The lines under a pack's head line.
fn under<'a>(o: &'a str, pack: &str) -> Vec<&'a str> { o.lines().skip_while(|l| l.split_whitespace().nth(1) != Some(pack)).skip(1).take_while(|l| l.starts_with("   ")).map(|l| l.trim()).collect() }
#[test]
fn a_theme_is_answered_with_packs() {
    let b = Box_::new("theme");
    themed(&b);
    // a word in a pack's labels ranks it above packs with things of that name
    let o = b.ok(&["theme", "pirate", "--no-sheet"]);
    assert_eq!(ranked(&o)[..2], ["sea-pack", "rum-pack"], "{o}");
    assert_eq!(under(&o, "sea-pack")[0], "has: pirate (label)", "{o}");
    // by contents: more things count, and a few in a small pack more than as many in a big one
    let o = b.ok(&["theme", "cellar", "--no-sheet"]);
    assert_eq!(ranked(&o), ["keep-pack", "big-pack", "rum-pack"], "{o}");
    assert!(o.starts_with("# theme: cellar: 3 packs\n1  keep-pack  ") && o.lines().nth(1).unwrap().ends_with("  6 model"), "head: rank, name, counts: {o}");
    let k = under(&o, "keep-pack");
    // a design is counted once, its variants with it
    // at most two names, then ...
    assert!(k[0].starts_with("has: cellar 3 (") && k[0].ends_with(", ...)") && ["Cellar_Shelf_01", "Cellar_Barrel_01", "Cellar_Door_01"].iter().filter(|n| k[0].contains(*n)).count() == 2 && !k[0].contains("Door_02"), "{o}");
    assert_eq!(k[1], "holds: Props 3, Walls 2", "{o}");
    assert!(under(&o, "big-pack")[1].starts_with("holds: Crates 40, Cellar 3"), "{o}");
    // what has the word outside the packs shown, and how to find it
    assert!(o.contains("\nalso: sound 1 with cellar  (afk find \"cellar\" -k sound)\n"), "{o}");
    // a label outweighs a few things with each word; the labelled one says the word it lacks
    let o = b.ok(&["theme", "pirate cellar", "--no-sheet"]);
    assert_eq!(ranked(&o)[..2], ["sea-pack", "rum-pack"], "{o}");
    assert_eq!(under(&o, "sea-pack")[0], "has: pirate (label); no: cellar", "{o}");
    assert!(under(&o, "rum-pack")[0].starts_with("has: pirate 2 (") && under(&o, "rum-pack")[0].contains(", cellar 1 (Cellar_Rum_01)"), "{o}");
    // -n, and how many more fit
    let o = b.ok(&["theme", "cellar", "-n", "1", "--no-sheet"]);
    assert!(o.starts_with("# theme: cellar: 1 pack, 2 more fit (-n 3)\n") && ranked(&o) == ["keep-pack"], "{o}");
    // -k: only that kind is counted
    let o = b.ok(&["theme", "cellar", "-k", "sound", "--no-sheet"]);
    assert_eq!(ranked(&o), ["drip-pack"], "{o}");
    assert!(!o.contains("also:"), "{o}");
    // two themes at once; one nothing holds
    let (c, o) = b.afk(&["theme", "cellar, zeppelin", "--no-sheet"]);
    assert!(c == 0 && o.contains("\n# theme: zeppelin: no pack holds it; afk find the things a zeppelin needs\n"), "{o}");
    let (c, o) = b.afk(&["theme", "zeppelin"]);
    assert_eq!((c, o.as_str()), (1, "# theme: zeppelin: no pack holds it; afk find the things a zeppelin needs\n"));
}
#[test]
fn a_theme_that_names_a_kind_is_answered_with_that_kind() {
    let b = Box_::new("themekind");
    themed(&b);
    b.put("lib/sea-pack/Boats/Music_Rock_Stage_01.fbx", &fixture::cube(50.0, 120.0, 100.0, 1.0, true, true));
    b.put("lib/riff-pack/rock_music_loop.wav", &fixture::wav_bytes(800));
    b.ok(&["index"]);
    // music is a sound, so the packs of sound answer it, and a scene's other needs are not said
    let o = b.ok(&["theme", "rock music", "--no-sheet"]);
    assert_eq!(ranked(&o), ["riff-pack"], "{o}");
    assert!(o.starts_with("# theme: rock music: 1 pack of sound (-k sound)\n") && !o.contains("a scene also needs"), "{o}");
    // a word that only names the kind is not looked for; a miss says the find that would answer it
    let (c, o) = b.afk(&["theme", "zeppelin sfx", "--no-sheet"]);
    assert_eq!((c, o.as_str()), (1, "# theme: zeppelin sfx: no pack of sound holds it; afk find \"zeppelin\" -k sound\n"));
    // a sound's own keywords count for a theme of sounds
    let mut scrape = fixture::tone(0.5, 0.3);
    let info = b"INFOIKEY\x0e\0\0\0sport;hockey\0\0";
    scrape.extend(b"LIST");
    scrape.extend((info.len() as u32).to_le_bytes());
    scrape.extend(info);
    let riff = (scrape.len() as u32 - 8).to_le_bytes();
    scrape[4..8].copy_from_slice(&riff);
    b.put("lib/skate-pack/ice_scrape.wav", &scrape);
    b.ok(&["index"]);
    let o = b.ok(&["theme", "hockey sfx", "--no-sheet"]);
    assert_eq!(ranked(&o), ["skate-pack"], "{o}");
    assert_eq!(under(&o, "skate-pack")[0], "has: hockey 1 (ice_scrape)", "{o}");
    // how it measured is not what it is: the tone is tonal, and that is no theme
    assert!(b.ok(&["show", "ice_scrape"]).contains("tonal"));
    assert_eq!(b.afk(&["theme", "tonal sfx", "--no-sheet"]).0, 1);
    // an animation is of a body: the look still answers it
    let o = b.ok(&["theme", "cellar animation", "--no-sheet"]);
    assert!(o.starts_with("# theme: cellar animation: 3 packs\n"), "{o}");
    // -k still decides
    let o = b.ok(&["theme", "rock music", "-k", "model", "--no-sheet"]);
    assert_eq!(ranked(&o)[0], "sea-pack", "{o}");
}
#[test]
fn a_theme_counts_described_words() {
    let b = Box_::new("themesaid");
    themed(&b);
    let crate_ = b.ok(&["find", "crate", "-p", "big-pack"]).lines().nth(1).unwrap()[..8].to_string();
    b.fed(&["describe", "add", "-"], &format!("{crate_}\twhat: cellar shelf; use: prop\n"));
    let has = || under(&b.ok(&["theme", "cellar", "--no-sheet"]), "big-pack")[0].to_string();
    assert!(has().starts_with("has: cellar 4 ("), "{}", has());
    std::fs::rename(b.dir.join("home/words/default.tsv"), b.dir.join("default.tsv")).unwrap();
    assert!(has().starts_with("has: cellar 3 ("), "{}", has());
}
#[test]
fn a_theme_draws_a_row_a_pack() {
    let b = Box_::new("themesheet");
    themed(&b);
    let seen = b.dir.join("seen.tsv");
    let env = [("AFK_SEEN", seen.to_str().unwrap())];
    let (c, o) = b.with_env(&["theme", "cellar", "-n", "2"], &env);
    assert_eq!(c, 0, "{o}");
    // spec: the sheet's path is the first line, then the text as it is without a sheet
    let p = named_png(&o, "sheet: ");
    let first = format!("sheet: {}\n", p.display());
    assert!(p.starts_with(b.tmp()) && o.starts_with(&first), "{o}");
    assert!(o[first.len()..].starts_with(&b.ok(&["theme", "cellar", "-n", "2", "--no-sheet"])), "{o}");
    // keep-pack's five designs, then big-pack's ten: its cellar things first
    let ids: Vec<String> = std::fs::read_to_string(&seen).unwrap().lines().map(|l| l.split('\t').nth(1).unwrap().to_string()).collect();
    assert_eq!(ids.len(), 15, "{ids:?}");
    let name = |id: &str| b.ok(&["show", id]).split_whitespace().nth(1).unwrap().to_string();
    let names: Vec<String> = ids.iter().map(|i| name(i)).collect();
    assert!(names[..3].iter().all(|n| n.starts_with("Cellar_")) && names[3..5].iter().all(|n| n.starts_with("Wall_")), "{names:?}");
    assert!(names[5..8].iter().all(|n| n.starts_with("Cellar_")) && names[8..].iter().all(|n| n.starts_with("Crate_")), "{names:?}");
    // never two variants of one design
    assert_eq!(names.iter().filter(|n| n.starts_with("Cellar_Door")).count(), 1, "{names:?}");
    // a row a pack: two packs make a taller sheet than one
    let tall = |n: &str| { let b = std::fs::read(named_png(&b.with_env(&["theme", "cellar", "-n", n], &env).1, "sheet: ")).unwrap(); u32::from_be_bytes([b[20], b[21], b[22], b[23]]) };
    assert!(tall("2") > tall("1"));
    // what it drew may be picked
    let (c, o) = b.with_env(&["pick", &format!("shelf={}", ids[6])], &env);
    assert_eq!(c, 0, "{o}");
    let (c, _) = b.with_env(&["theme", "cellar", "-o", "t.png"], &env);
    assert!(c == 0 && b.dir.join("game/t.png").is_file());
}
#[test]
fn find_says_a_question_of_pack_words_may_be_a_theme() {
    let b = Box_::new("themehint");
    themed(&b);
    let o = b.afk(&["find", "harbour"]).1;
    assert!(o.ends_with("a theme? afk theme \"harbour\"\n"), "{o}");
    assert!(!b.ok(&["find", "pirate"]).contains("a theme?"), "a label has it, but so do things themselves");
    assert!(!b.afk(&["find", "zeppelin"]).1.contains("a theme?"), "no pack has it");
}
#[test]
fn a_theme_ranks_by_label_and_by_rare_words() {
    let b = Box_::new("themerank");
    let cube = |h: f64| fixture::cube(50.0, h, 100.0, 1.0, true, true);
    let word = |mut i: usize| { let mut w = String::new(); for _ in 0..3 { w.push((b'a' + (i % 26) as u8) as char); i /= 26; } w };
    // a pack labelled with the first word that holds nothing of the second, and a big one with one thing for each
    for n in ["Rope_01", "Sail_01", "Anchor_01", "Cannon_01"] { b.put(&format!("lib/sea-pack/Props/{n}.fbx"), &cube(100.0)); }
    for i in 0..30 { b.put(&format!("lib/misc-pack/Things/Thing_{}.fbx", word(i * 5 + 1)), &cube(100.0 + i as f64)); }
    for n in ["Pirate_Hat_01", "Tavern_Sign_01"] { b.put(&format!("lib/misc-pack/Things/{n}.fbx"), &cube(90.0)); }
    // a word four packs' labels have, and one word only one has
    for p in ["stone-a", "stone-b", "stone-c", "stone-gothic"] { for n in ["Wall_01", "Arch_01", "Step_01"] { b.put(&format!("lib/{p}/Walls/{n}.fbx"), &cube(100.0)); } }
    b.ok(&["add", "../lib", "--name", "lib"]);
    b.ok(&["index"]);
    b.ok(&["label", "sea-pack", "pirate", "ships"]);
    for p in ["stone-a", "stone-b", "stone-c"] { b.ok(&["label", p, "stone", "castle"]); }
    b.ok(&["label", "stone-gothic", "stone", "gothic"]);
    let o = b.ok(&["theme", "pirate tavern", "--no-sheet"]);
    assert_eq!(ranked(&o)[..2], ["sea-pack", "misc-pack"], "{o}");
    // the rare word says more: the pack with both words of its label first, then by the common word alone
    let o = b.ok(&["theme", "gothic stone", "--no-sheet"]);
    assert_eq!(ranked(&o)[0], "stone-gothic", "{o}");
    let o = b.ok(&["theme", "gothic castle", "--no-sheet"]);
    assert_eq!(ranked(&o)[0], "stone-gothic", "one pack has gothic, three have castle: {o}");
}
#[test]
fn a_theme_says_only_what_says_something() {
    let b = Box_::new("themesays");
    themed(&b);
    // models outside the packs shown are in the count of packs that fit, not on an also line
    let o = b.ok(&["theme", "cellar", "-n", "1", "--no-sheet"]);
    assert!(o.contains("\nalso: sound 1 with cellar") && !o.contains("also: model"), "{o}");
    // the head line counts no pictures or materials
    b.put("lib/keep-pack/Textures/Cellar_Stone.png", &fixture::png(16, 16, |_, _| [90, 90, 90, 255]));
    b.ok(&["index"]);
    let o = b.ok(&["theme", "cellar", "--no-sheet"]);
    assert!(o.lines().nth(1).unwrap().ends_with("keep-pack  6 model"), "{o}");
}
#[test]
fn a_hyphened_word_is_one_word() {
    let b = Box_::new("themehyphen");
    let cube = |h: f64| fixture::cube(50.0, h, 100.0, 1.0, true, true);
    for p in ["lab-pack", "sci-pack", "fi-pack"] { for n in ["Desk_01", "Lamp_01", "Chair_01"] { b.put(&format!("lib/{p}/Props/{n}.fbx"), &cube(100.0)); } }
    for n in ["SciFi_Crate_01", "Box_01", "Shelf_01"] { b.put(&format!("lib/crate-pack/Props/{n}.fbx"), &cube(100.0)); }
    b.ok(&["add", "../lib", "--name", "lib"]);
    b.ok(&["index"]);
    b.ok(&["label", "lab-pack", "sci-fi", "lab"]);
    b.ok(&["label", "sci-pack", "sci", "museum"]);
    b.ok(&["label", "fi-pack", "fi", "museum"]);
    let o = b.ok(&["theme", "sci-fi", "--no-sheet"]);
    assert_eq!(ranked(&o), ["lab-pack", "crate-pack"], "never two loose halves: {o}");
    assert!(o.starts_with("# theme: sci-fi: 2 packs\n"), "{o}");
}
#[test]
fn a_theme_row_is_biggest_first_and_needs_three_things() {
    let b = Box_::new("themerow");
    let cube = |w: f64, h: f64| fixture::cube(w, h, w, 1.0, true, true);
    for (n, h) in [("Cup_01", 10.0), ("Plate_01", 8.0), ("Spoon_01", 6.0)] { b.put(&format!("lib/inn-pack/Props/{n}.fbx"), &cube(10.0, h)); }
    for (n, h) in [("House_01", 700.0), ("Barn_01", 800.0)] { b.put(&format!("lib/inn-pack/Buildings/{n}.fbx"), &cube(600.0, h)); }
    for n in ["Mug_01", "Bottle_01"] { b.put(&format!("lib/tiny-pack/{n}.fbx"), &cube(10.0, 10.0)); }
    // no folder says anything: what the names start with
    for n in ["Barrel_Oak", "Barrel_Pine", "Crate_Big"] { b.put(&format!("lib/loose-pack/{n}.fbx"), &cube(50.0, 50.0)); }
    b.ok(&["add", "../lib", "--name", "lib"]);
    b.ok(&["index"]);
    for p in ["inn-pack", "tiny-pack", "loose-pack"] { b.ok(&["label", p, "inn"]); }
    let seen = b.dir.join("seen.tsv");
    let env = [("AFK_SEEN", seen.to_str().unwrap())];
    let (c, o) = b.with_env(&["theme", "inn"], &env);
    assert_eq!(c, 0, "{o}");
    assert_eq!(under(&o, "tiny-pack").last(), Some(&"(nothing to draw)"), "{o}");
    assert!(!under(&o, "inn-pack").contains(&"(nothing to draw)"), "{o}");
    assert!(under(&o, "loose-pack").contains(&"holds: barrel 2, crate 1"), "{o}");
    let ids: Vec<String> = std::fs::read_to_string(&seen).unwrap().lines().map(|l| l.split('\t').nth(1).unwrap().to_string()).collect();
    let name = |id: &str| b.ok(&["show", id]).split_whitespace().nth(1).unwrap().to_string();
    let names: Vec<String> = ids.iter().map(|i| name(i)).collect();
    // inn-pack's row: the buildings, biggest first, then the props; loose-pack's three; nothing of tiny-pack
    let inn: Vec<&str> = names.iter().map(|s| s.as_str()).filter(|n| !n.starts_with("Barrel") && !n.starts_with("Crate")).collect();
    assert_eq!(inn[..2], ["Barn_01", "House_01"], "{names:?}");
    assert_eq!(names.len(), 8, "{names:?}");
    assert!(!names.iter().any(|n| n.starts_with("Mug") || n.starts_with("Bottle")), "{names:?}");
}
/// An index of made-up cubes, a pack at a time: (pack, models, triangles, tags, packs it shares its files with), rebuilt
/// into a library; then labels.
fn styled_library(b: &Box_, packs: &[(&str, usize, u32, &str, &str)], labels: &[(&str, &str)]) { styled_library_with(b, packs, labels, &[]); }
type Extra<'a> = (&'a str, &'a str, &'a str, u32, &'a str);
fn styled_library_with(b: &Box_, packs: &[(&str, usize, u32, &str, &str)], labels: &[(&str, &str)], extra: &[Extra]) {
    let head = "id\tkind\tname\tpack\tw\th\td\ttris\tcolliders\tlods\tms\tpx\tvariants\tflags\tbuilds\tin_game\talso_in\tsource\ttextures\tpaths\ttags\tprint\tparts\tbeside\tkin";
    let mut t = format!("#{head}\n");
    let mut id = 0x1000u32;
    for (pack, n, tris, tags, also) in packs {
        for i in 0..*n {
            id += 1;
            let kind = if tris == &0 { "sound" } else { "model" };
            // two of each pack are roads, one design
            let name = format!("{}_{i:02}", if i < 2 { "Road" } else if kind == "sound" { "Hit" } else { "Cube" });
            let size = if kind == "sound" { "\t\t".to_string() } else { "3.00\t3.00\t3.00".into() };
            t.push_str(&format!("{id:08x}\t{kind}\t{name}\t{pack}\t{size}\t{}\t\t\t\t\t\t{}\t\t\t{}\tlib\t\tlib/{pack}/{name}.fbx\t{}\t\t\t\t\n", if *tris > 0 { tris.to_string() } else { String::new() }, if kind == "sound" { "wav" } else { "fbx" }, if i < 10 { *also } else { "" }, if kind == "sound" { "" } else { *tags }));
        }
    }
    // rows of their own: kind, name, pack, triangles, tags
    for (kind, name, pack, tris, tags) in extra {
        id += 1;
        let size = if *kind == "model" { "3.00\t3.00\t3.00" } else { "\t\t" };
        t.push_str(&format!("{id:08x}\t{kind}\t{name}\t{pack}\t{size}\t{}\t\t\t\t\t\t\t\t\t\tlib\t\tlib/{pack}/{name}.fbx\t{tags}\t\t\t\t\n", if *tris > 0 { tris.to_string() } else { String::new() }));
    }
    std::fs::create_dir_all(b.dir.join("home")).unwrap();
    std::fs::write(b.dir.join("home/index.tsv"), t).unwrap();
    b.ok(&["rebuild"]);
    for (p, w) in labels { let mut a = vec!["label", p]; a.extend(w.split(' ')); b.ok(&a); }
}
fn goes(o: &str) -> Vec<String> { o.lines().find_map(|l| l.trim().strip_prefix("goes with: ")).map(|l| l.split(", ").map(String::from).collect()).unwrap_or_default() }
#[test]
fn packs_of_one_look_go_together() {
    let b = Box_::new("style");
    // a town and its look-alike; a grim, detailed keep; two pairs, the second of each a little further from the town
    styled_library(&b, &[
        ("town", 40, 300, "flat-coloured vivid", ""), ("shops", 40, 310, "flat-coloured vivid", ""), ("keep", 40, 6000, "detailed muted dark", ""),
        ("a-yard", 40, 550, "flat-coloured vivid", ""), ("b-yard", 40, 150, "flat-coloured vivid", ""),
        ("c-yard", 40, 2400, "flat-coloured vivid", ""), ("d-yard", 40, 33, "flat-coloured vivid", "town"),
        ("tiny", 10, 300, "flat-coloured vivid", ""), ("noise", 5, 0, "", ""),
    ], &[]);
    let o = b.ok(&["packs", "town"]);
    let g = goes(&o);
    assert_eq!(g.len(), 6, "eight at most, only packs with a style: {o}");
    assert_eq!(g[0], "shops", "{o}");
    assert_eq!(g.last().map(|s| s.as_str()), Some("keep"), "{o}");
    assert!(!g.iter().any(|p| p == "tiny" || p == "noise" || p == "town"), "{o}");
    // a little further in look, a pack that ships the town's files is nearer
    let at = |g: &[String], p: &str| g.iter().position(|x| x == p).unwrap();
    assert!(at(&g, "d-yard") < at(&g, "c-yard"), "{o}");
    assert!(at(&g, "a-yard") < at(&g, "b-yard"), "{o}");
    // a word of the town's world on its label pulls a pack in
    b.ok(&["label", "town", "modern", "suburb"]);
    b.ok(&["label", "b-yard", "modern", "roadworks"]);
    let g = goes(&b.ok(&["packs", "town"]));
    assert!(at(&g, "b-yard") < at(&g, "a-yard"), "{g:?}");
    // no style, no line, no error
    for p in ["tiny", "noise"] { assert!(goes(&b.ok(&["packs", p])).is_empty()); }
}
#[test]
fn a_theme_says_which_packs_go_with_each() {
    let b = Box_::new("themegoes");
    styled_library(&b, &[
        ("town", 40, 300, "flat-coloured vivid", ""), ("shops", 40, 310, "flat-coloured vivid", ""), ("keep", 40, 6000, "detailed muted dark", ""),
        ("a-yard", 40, 550, "flat-coloured vivid", ""), ("b-yard", 40, 150, "flat-coloured vivid", ""), ("c-yard", 40, 2400, "flat-coloured vivid", ""),
    ], &[("town", "brick suburb"), ("shops", "brick")]);
    let o = b.ok(&["theme", "brick suburb", "--no-sheet"]);
    assert_eq!(ranked(&o), ["town", "shops"], "{o}");
    let g = |p: &str| goes(&under(&o, p).join("\n"));
    assert_eq!(g("town"), ["shops", "a-yard", "b-yard", "c-yard"], "the four nearest: {o}");
    assert_eq!(g("shops"), ["a-yard", "b-yard", "c-yard", "keep"], "not the packs shown above it: {o}");
}
#[test]
fn find_near_a_pack_puts_its_look_first() {
    let b = Box_::new("near");
    // nine grim packs, further and further from the town; a sound pack; the town's look-alike; the town
    let grim: Vec<String> = (0..9).map(|i| format!("grim-{i}")).collect();
    let mut packs: Vec<(&str, usize, u32, &str, &str)> = grim.iter().enumerate().map(|(i, g)| (g.as_str(), 40, 6000 + 1000 * i as u32, "detailed muted dark", "")).collect();
    packs.extend([("noise", 5, 0, "", ""), ("shops", 40, 310, "flat-coloured vivid", ""), ("town", 40, 300, "flat-coloured vivid", "")]);
    styled_library(&b, &packs, &[]);
    let order = |o: &str| o.lines().filter(|l| l.contains("Road_")).map(|l| l.split_whitespace().nth(2).unwrap().to_string()).collect::<Vec<_>>();
    let plain = b.ok(&["find", "road", "-n", "20"]);
    assert_eq!(order(&plain)[..2], ["grim-0", "grim-1"], "{plain}");
    assert!(!plain.contains("other style"), "{plain}");
    let o = b.ok(&["find", "road", "--near", "town", "-n", "20"]);
    // the town, then the eight that go with it in their order, then the rest
    let v = order(&o);
    assert_eq!(v[0], "town", "{o}");
    let mut family = v[1..9].to_vec();
    family.sort();
    assert_eq!(family, ["grim-0", "grim-1", "grim-2", "grim-3", "grim-4", "grim-5", "grim-6", "shops"], "{o}");
    assert_eq!(v[9..11], ["grim-7", "grim-8"], "{o}");
    let marked: Vec<&str> = o.lines().filter(|l| l.ends_with("  (other style)")).map(|l| l.split_whitespace().nth(2).unwrap()).collect();
    assert_eq!(marked, ["grim-7", "grim-8"], "{o}");
    // a sound has no look: never marked, in its place
    assert_eq!(v.iter().position(|p| p == "noise"), order(&plain).iter().position(|p| p == "noise"), "{o}");
    assert!(o.starts_with("# road: 12 match (model 11, sound 1; 1 in town, 8 in packs that go with it)\n"), "{o}");
    // -p still keeps to a pack; --near only orders
    let o = b.ok(&["find", "road", "--near", "town", "-p", "grim-8"]);
    assert!(order(&o) == ["grim-8"] && o.contains("(other style)"), "{o}");
    let (c, o) = b.afk(&["find", "road", "--near", "twon"]);
    assert!(c == 2 && o.contains("--near twon: no pack is called that; closest: town"), "{o}");
}
#[test]
fn a_hyphened_tag_is_one_word() {
    let b = Box_::new("tagword");
    styled_library(&b, &[("yard", 3, 300, "car-sized flat-coloured", "")], &[]);
    let (c, o) = b.afk(&["find", "car"]);
    assert_eq!(c, 1, "a car-sized cube is no car: {o}");
    assert!(b.ok(&["find", "car-sized"]).starts_with("# car-sized: 2 match"), "{}", b.ok(&["find", "car-sized"]));
    // nor half a car: with another word of the question it is still only that word's
    let (c, o) = b.afk(&["find", "yard car"]);
    assert!(c == 1 && o.contains("(no asset has: car)") && o.lines().skip(1).all(|l| l.contains("(no car)")), "{o}");
}

#[test]
fn kinds_of_a_thing_answer_for_it_in_their_sort() {
    let b = Box_::new("kinds");
    let mut h = 100.0;
    let mut put = |rel: &str| { h += 1.0; b.put(&format!("lib/{rel}.fbx"), &fixture::cube(50.0, h, 100.0, 1.0, true, true)); };
    for n in ["SM_Veh_Pickup_01", "SM_Veh_Convertible_01", "Character_Father_01", "SM_Veh_Dinghy_01"] { put(&format!("town-pack/{n}")); }
    for n in ["SM_Prop_Pickup_Health_01", "SM_Prop_Vehicle_Lift_01", "XY_Wep_Bow_01"] { put(&format!("other-pack/{n}")); }
    b.ok(&["add", "../lib", "--name", "lib"]);
    b.ok(&["index"]);
    // what has every word, before "-- these do not:"
    let found = |q: &str| {
        let o = b.afk(&["find", q, "-k", "model", "-n", "9"]).1;
        let n: usize = o.lines().next().and_then(|l| l.split(": ").nth(1)?.strip_suffix(" match")?.parse().ok()).unwrap_or(0);
        o.lines().skip(1).take(n).filter_map(|l| l.split_whitespace().nth(1)).map(String::from).collect::<Vec<_>>()
    };
    // a car: things whose name starts by saying they are vehicles and that are called a kind of car
    let car = found("car");
    assert!(car.contains(&"SM_Veh_Pickup_01".into()) && car.contains(&"SM_Veh_Convertible_01".into()), "{car:?}");
    assert!(!car.contains(&"SM_Prop_Pickup_Health_01".into()), "a pickup that is no vehicle is no car: {car:?}");
    assert_eq!(found("person"), vec!["Character_Father_01".to_string()]);
    // the sort a name starts with is the thing's own word, but a weak one: Veh_ for vehicle, Wep_ for weapon
    let v = found("vehicle");
    assert!(v.len() == 4 && v[0] == "SM_Prop_Vehicle_Lift_01" && v.contains(&"SM_Veh_Pickup_01".into()), "the word in the name first: {v:?}");
    assert_eq!(found("weapon"), vec!["XY_Wep_Bow_01".to_string()], "after a pack's two-letter code too");
    assert!(b.ok(&["show", "SM_Veh_Pickup_01"]).contains("town-pack"), "a full name still finds it");
    // the user's own, in the same form
    assert!(!found("boat").contains(&"SM_Veh_Dinghy_01".into()));
    std::fs::write(b.dir.join("home/synonyms.txt"), "# mine\nvehicle: boat / dinghy\n").unwrap();
    assert_eq!(found("boat"), vec!["SM_Veh_Dinghy_01".to_string()]);
    assert!(found("dinghy").contains(&"SM_Veh_Dinghy_01".into()));
}
/// An index of models by name, pack, triangles and style tags, each pack filled up to 40 with cubes so it has a style.
fn named_library(b: &Box_, packs: &[(&str, u32, &str, &[&str])]) {
    let head = "id\tkind\tname\tpack\tw\th\td\ttris\tcolliders\tlods\tms\tpx\tvariants\tflags\tbuilds\tin_game\talso_in\tsource\ttextures\tpaths\ttags\tprint\tparts\tbeside\tkin";
    let mut t = format!("#{head}\n");
    let mut id = 0x2000u32;
    for (pack, tris, tags, names) in packs {
        let fill: Vec<String> = (names.len()..40).map(|i| format!("Cube_{i:02}")).collect();
        for name in names.iter().copied().chain(fill.iter().map(|s| s.as_str())) {
            id += 1;
            t.push_str(&format!("{id:08x}\tmodel\t{name}\t{pack}\t3.00\t3.00\t3.00\t{tris}\t\t\t\t\t\t\tfbx\t\t\tlib\t\tlib/{pack}/{name}.fbx\t{tags}\t\t\t\t\n"));
        }
    }
    std::fs::create_dir_all(b.dir.join("home")).unwrap();
    std::fs::write(b.dir.join("home/index.tsv"), t).unwrap();
    b.ok(&["rebuild"]);
}
#[test]
fn near_a_pack_only_what_is_named_for_the_thing_moves_up() {
    let b = Box_::new("loose");
    named_library(&b, &[
        ("town", 300, "flat-coloured vivid", &["Street_Clamp_01", "Street_Sign_01"]),
        ("shops", 310, "flat-coloured vivid", &["Streetlamp_01"]),
        ("keep", 6000, "detailed muted dark", &["Street_Lamp_01"]),
    ]);
    let order = |o: &str| o.lines().skip(1).filter_map(|l| l.split_whitespace().nth(1)).map(String::from).collect::<Vec<_>>();
    let plain = order(&b.ok(&["find", "street lamp", "-n", "3"]));
    assert!(plain.contains(&"Street_Clamp_01".into()), "a clamp ends with lamp: {plain:?}");
    // the town's clamp has lamp only inside a longer word: it stays below the lamps, of the look that go with it or not
    let o = b.ok(&["find", "street lamp", "--near", "town", "-n", "3"]);
    assert_eq!(order(&o), ["Streetlamp_01", "Street_Lamp_01", "Street_Clamp_01"], "{o}");
}
#[test]
fn the_other_style_mark_is_of_style_alone() {
    let b = Box_::new("samestyle");
    // the town, eight look-alikes, a city of the same style in other colours, a detailed keep
    let near: Vec<String> = (0..8).map(|i| format!("near-{i}")).collect();
    let mut packs: Vec<(&str, usize, u32, &str, &str)> = near.iter().enumerate().map(|(i, n)| (n.as_str(), 40, 305 + 5 * i as u32, "flat-coloured vivid", "")).collect();
    packs.extend([("town", 40, 300, "flat-coloured vivid", ""), ("city", 40, 300, "flat-coloured muted dark", ""), ("keep", 40, 6000, "detailed muted dark", "")]);
    styled_library(&b, &packs, &[]);
    assert!(!goes(&b.ok(&["packs", "town"])).contains(&"city".into()), "the city is not among the nearest few");
    let o = b.ok(&["find", "road", "--near", "town", "-n", "20"]);
    let order: Vec<&str> = o.lines().filter(|l| l.contains("Road_")).map(|l| l.split_whitespace().nth(2).unwrap()).collect();
    assert_eq!(order.len(), 11, "{o}");
    assert_eq!((order[0], order[9], order[10]), ("town", "city", "keep"), "named, those that go with it, the same style, the rest: {o}");
    let marked: Vec<&str> = o.lines().filter(|l| l.ends_with("  (other style)")).map(|l| l.split_whitespace().nth(2).unwrap()).collect();
    assert_eq!(marked, ["keep"], "{o}");
}
#[test]
fn a_pack_with_few_look_alikes_leans_on_its_labels() {
    let b = Box_::new("lone");
    // a detailed pirate pack, a few detailed packs of other worlds, and a flat-coloured pirate pack
    let grim: Vec<String> = (0..4).map(|i| format!("grim-{i}")).collect();
    let mut packs: Vec<(&str, usize, u32, &str, &str)> = grim.iter().map(|g| (g.as_str(), 40, 20000, "detailed muted dark", "")).collect();
    packs.extend([("realm", 40, 6000, "detailed muted dark", ""), ("isle", 40, 300, "flat-coloured vivid", "")]);
    styled_library(&b, &packs, &[("realm", "pirate harbour ships"), ("isle", "pirate harbour ships")]);
    assert_eq!(goes(&b.ok(&["packs", "realm"]))[0], "isle");
}
#[test]
fn pick_splits_pairs_handed_over_as_one_word() {
    let b = Box_::new("pickone");
    b.library();
    let (c, o, e) = split(&b, &["pick", "hit=rifle_shot_far far=rifle_shot_far", "--json"], &[]);
    assert_eq!(c, 0, "{e}");
    assert!(o.contains("\"role\":\"hit\"") && o.contains("\"role\":\"far\""), "{o}");
}

#[test]
fn a_pack_with_nothing_by_that_name_offers_its_own_of_that_sort() {
    let b = Box_::new("standins");
    let mut h = 100.0;
    let mut put = |rel: &str| { h += 1.0; b.put(&format!("lib/{rel}.fbx"), &fixture::cube(50.0, h, 100.0, 1.0, true, true)); };
    for n in ["SK_Chr_Hunter_01", "SK_Chr_Thug_01", "SM_Prop_Barrel_01", "SK_Chr_Rifleman_01", "SM_Prop_Console_01"] { put(&format!("west-pack/{n}")); }
    for n in ["SM_Chr_Cowboy_01", "SM_Chr_Cowboy_02", "Lamp_01", "Boss_Thug_Big", "Boss_Thug_Small", "Boss_Statue", "SM_Chr_Soldier_01", "SM_Prop_Terminal_01"] { put(&format!("other-pack/{n}")); }
    b.ok(&["add", "../lib", "--name", "lib"]);
    b.ok(&["index"]);
    let o = b.ok(&["find", "cowboy", "-p", "west-pack"]);
    let said = o.lines().position(|l| l.starts_with("-- west-pack has nothing called that; its characters most like SM_Chr_Cowboy_0")).unwrap_or_else(|| panic!("{o}"));
    let after: Vec<&str> = o.lines().skip(said + 1).collect();
    assert!(after.iter().any(|l| l.contains("SK_Chr_Hunter_01")) && after.iter().any(|l| l.contains("SK_Chr_Thug_01")) && !o.contains("Barrel"), "{o}");
    // --near names the pack the same way; what it holds by name needs no stand-in
    assert!(b.ok(&["find", "cowboy", "--near", "west-pack"]).contains("-- west-pack has nothing called that; its characters"));
    assert!(!b.ok(&["find", "barrel", "-p", "west-pack"]).contains("nothing called that"));
    // namesakes of no sort: nothing offered
    let (_, o) = b.afk(&["find", "lamp", "-p", "west-pack"]);
    assert!(!o.contains("nothing called that"), "{o}");
    // one question shows what lacks a word; among several, two with every word are enough
    let o = b.ok(&["find", "boss thug", "-n", "6"]);
    assert!(o.contains("-- these do not:\n") && o.contains("Boss_Statue"), "{o}");
    let o = b.ok(&["find", "boss thug, barrel", "-n", "6"]);
    assert!(!o.contains("these do not") && !o.contains("Boss_Statue") && o.contains("Boss_Thug_Small"), "{o}");
    // a word like it in the pack's own names is its answer: no stand-ins, and it comes before the word itself elsewhere
    let o = b.ok(&["find", "soldier", "-p", "west-pack"]);
    assert!(!o.contains("nothing called that") && o.lines().nth(1).is_some_and(|l| l.contains("SK_Chr_Rifleman_01")), "{o}");
    let o = b.ok(&["find", "terminal", "--near", "west-pack"]);
    assert!(o.lines().nth(1).is_some_and(|l| l.contains("SM_Prop_Console_01")) && !o.contains("these do not:\nSM") && o.contains("SM_Prop_Terminal_01"), "{o}");
    let console = o.lines().position(|l| l.contains("SM_Prop_Console_01")).unwrap();
    assert!(o.lines().position(|l| l.contains("SM_Prop_Terminal_01")).unwrap() > console && !o.lines().take(console).any(|l| l.contains("these do not")), "{o}");
    // several kinds at once
    let o = b.ok(&["find", "thug", "-k", "model,sound"]);
    assert!(o.contains("SK_Chr_Thug_01"), "{o}");
    let (c, o) = b.afk(&["find", "thug", "-k", "sound,ui"]);
    assert!(!o.contains("SK_Chr_Thug_01"), "{c} {o}");
    let (c, o) = b.afk(&["find", "door", "-k", "sound,bogus"]);
    assert!(c == 2 && o.contains("no kind bogu"), "{o}");
}

#[test]
fn a_file_holding_many_of_its_packs_models_comes_after_them() {
    let b = Box_::new("holds");
    // columns of index.tsv: id kind name pack w h d tris ... paths(20) tags(21) print(22) parts(23)
    let row = |id: u32, name: &str, size: &str, parts: &str| {
        let mut c = vec![String::new(); 25];
        c[0] = format!("{id:08x}"); c[1] = "model".into(); c[2] = name.into(); c[3] = "folk".into();
        for (i, x) in size.split(' ').enumerate() { c[4 + i] = x.into(); }
        c[7] = "900".into(); c[14] = "fbx".into(); c[17] = "lib".into(); c[19] = format!("folk/{name}.fbx"); c[22] = parts.into();
        c.join("\t") + "\n"
    };
    let mut t = String::new();
    // every character at once, each a person high; a house put together of walls, each smaller than it
    t += &row(1, "Characters", "2.0 1.9 0.6", "chr farmer;chr smith;chr guard;chr monk;chr baker");
    for (i, n) in ["Farmer", "Smith", "Guard", "Monk", "Baker"].iter().enumerate() { t += &row(10 + i as u32, &format!("SM_Chr_{n}_01"), "2.0 1.9 0.5", ""); }
    t += &row(2, "SM_Bld_House_Characters_01", "10 6 10", "bld wall a;bld wall b;bld wall c;bld wall d;bld roof");
    for (i, n) in ["Wall_A", "Wall_B", "Wall_C", "Wall_D", "Roof"].iter().enumerate() { t += &row(20 + i as u32, &format!("SM_Bld_{n}_01"), "5 3 0.3", ""); }
    std::fs::create_dir_all(b.dir.join("home")).unwrap();
    // a hat worn by the farmer, with fewer words in its name than the farmer
    t += &row(3, "Attach_Farmer", "0.4 0.3 0.4", "");
    std::fs::write(b.dir.join("home/index.tsv"), t).unwrap();
    b.ok(&["rebuild"]);
    let o = b.ok(&["find", "farmer", "-n", "3"]);
    assert!(o.lines().nth(1).is_some_and(|l| l.contains("SM_Chr_Farmer_01")), "the farmer, not what he wears: {o}");
    let o = b.ok(&["find", "farmer attach", "-n", "3"]);
    assert!(o.lines().nth(1).is_some_and(|l| l.contains("Attach_Farmer")), "{o}");
    let o = b.ok(&["find", "characters", "-n", "10"]);
    let at = |n: &str| o.lines().position(|l| l.contains(&format!("  {n}  "))).unwrap_or_else(|| panic!("{n}: {o}"));
    assert!(at("Characters") > at("SM_Chr_Farmer_01") && at("Characters") > at("SM_Bld_House_Characters_01"), "{o}");
}

#[test]
fn a_clip_that_moves_a_person_comes_before_one_that_does_not() {
    let b = Box_::new("humanclips");
    // columns of index.tsv: id kind name pack ... paths(19) tags(20)
    let row = |id: u32, name: &str, tags: &str| {
        let mut c = vec![String::new(); 25];
        c[0] = format!("{id:08x}"); c[1] = "anim".into(); c[2] = name.into(); c[3] = "moves".into();
        c[14] = "fbx".into(); c[17] = "lib".into(); c[19] = format!("moves/{name}.fbx"); c[20] = tags.into();
        c.join("\t") + "\n"
    };
    std::fs::create_dir_all(b.dir.join("home")).unwrap();
    // the four-legged clip has the shorter name, which alone would put it first
    let t = row(1, "Dog_Death", "") + &row(2, "A_Death_Forward_01", "humanoid falls");
    std::fs::write(b.dir.join("home/index.tsv"), t).unwrap();
    b.ok(&["rebuild"]);
    let o = b.ok(&["find", "death", "-k", "anim"]);
    assert!(o.lines().nth(1).is_some_and(|l| l.contains("A_Death_Forward_01")), "{o}");
    let o = b.ok(&["find", "dog death", "-k", "anim"]);
    assert!(o.lines().nth(1).is_some_and(|l| l.contains("Dog_Death")), "{o}");
}

#[test]
fn a_file_many_packs_carry_takes_no_words_from_their_names() {
    let b = Box_::new("shared");
    // columns of index.tsv: id kind name pack ... also_in(16) ... paths(19)
    let row = |id: u32, name: &str, pack: &str, also: &str| {
        let mut c = vec![String::new(); 25];
        c[0] = format!("{id:08x}"); c[1] = "model".into(); c[2] = name.into(); c[3] = pack.into();
        c[4] = "4".into(); c[5] = "0.1".into(); c[6] = "4".into(); c[7] = "100".into();
        c[14] = "fbx".into(); c[16] = also.into(); c[17] = "lib".into(); c[19] = format!("{pack}/{name}.fbx");
        c.join("\t") + "\n"
    };
    std::fs::create_dir_all(b.dir.join("home")).unwrap();
    let t = row(1, "Ground_Grass_01", "snow-pack", "desert-pack,town-pack,farm-pack") + &row(2, "Ground_Rock_01", "snow-pack", "farm-pack");
    std::fs::write(b.dir.join("home/index.tsv"), t).unwrap();
    b.ok(&["rebuild"]);
    let o = b.ok(&["find", "snow ground", "-n", "5"]);
    let rock = o.lines().position(|l| l.contains("Ground_Rock_01")).unwrap_or_else(|| panic!("{o}"));
    let grass = o.lines().position(|l| l.contains("Ground_Grass_01")).unwrap_or_else(|| panic!("{o}"));
    // the file of two packs has the word from its pack; the one of four lacks it
    assert!(o.starts_with("# snow ground: 1 match") && rock < grass && o.contains("these do not"), "{o}");
}

#[test]
fn a_model_far_off_its_real_size_says_so_and_get_can_scale_its_import() {
    let b = Box_::new("realsize");
    b.put("lib/models/farm-pack/FBX/SM_Animal_Cow.fbx", &fixture::cube(20.0, 30.0, 25.0, 1.0, true, true));
    b.put("lib/models/farm-pack/FBX/SM_Prop_Door_01.fbx", &fixture::cube(50.0, 210.0, 5.0, 1.0, true, true));
    b.put("lib/models/farm-pack/Textures/Cow_Texture.png", &fixture::png(4, 4, |_, _| [200, 100, 50, 255]));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let o = b.ok(&["find", "cow", "-k", "model"]);
    assert!(o.contains("(small for a cow: x"), "the size is not left bare to be trusted: {o}");
    assert!(!b.ok(&["find", "door", "-k", "model"]).contains(" for a door"), "a door of 2 m is right");
    let id = b.id("cow");
    let src = b.dir.join("lib/models/farm-pack/FBX/SM_Animal_Cow.fbx");
    let before = std::fs::read(&src).unwrap();
    let dest = b.dir.join("game/art");
    let said = b.ok(&["get", &id, dest.to_str().unwrap(), "--for", "godot"]);
    assert!(said.contains("small for a cow") && said.contains("--real-size"), "{said}");
    assert!(said.contains("its pack has one named like it: Cow_Texture"), "a picture of its name in its pack is said: {said}");
    assert!(!std::fs::read_to_string(dest.join("SM_Animal_Cow.fbx.import")).unwrap().contains("root_scale"), "no scale unless asked");
    let dest2 = b.dir.join("game/art2");
    let said = b.ok(&["get", &id, dest2.to_str().unwrap(), "--for", "godot", "--real-size"]);
    assert!(said.contains("in its import settings") && said.contains("the file is as it was"), "{said}");
    let imp = std::fs::read_to_string(dest2.join("SM_Animal_Cow.fbx.import")).unwrap();
    assert!(imp.lines().any(|l| l.starts_with("nodes/root_scale=") && l[17..].parse::<f32>().is_ok_and(|s| s > 2.0)), "{imp}");
    assert_eq!(std::fs::read(&src).unwrap(), before, "the library's file is never changed");
    assert_eq!(std::fs::read(dest2.join("SM_Animal_Cow.fbx")).unwrap(), before, "nor the copy: the scale is in the import settings");
}

#[test]
fn folder_words_are_searched_below_names_and_body_and_music_folders_are_said() {
    let b = Box_::new("folderwords");
    b.put("lib/models/body-pack/Characters/Masculine/SM_Chr_Hero_01.fbx", &fixture::cube(50.0, 180.0, 30.0, 1.0, true, true));
    b.put("lib/models/body-pack/Characters/Feminine/SM_Chr_Hero_Knight.fbx", &fixture::cube(50.0, 170.0, 30.0, 1.0, true, true));
    b.put("lib/models/body-pack/Characters/SM_Chr_Hero_Femn_03.fbx", &fixture::cube(50.0, 175.0, 30.0, 1.0, true, true));
    b.put("lib/models/body-pack/Characters/SM_Chr_Male_Hero_04.fbx", &fixture::cube(50.0, 185.0, 30.0, 1.0, true, true));
    b.put("lib/audio/tune-pack/Music/candyland.wav", &fixture::tone(1.0, 0.3));
    b.put("lib/audio/tune-pack/Hits/music_box_hit.wav", &fixture::hiss(0.3, 0.3));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let o = b.ok(&["find", "male hero", "-n", "6"]);
    let line = |n: &str| o.lines().find(|l| l.contains(n)).unwrap_or_else(|| panic!("{n}: {o}")).to_string();
    assert!(line("Hero_01").contains("body: male") && line("Hero_Knight").contains("body: female") && line("Hero_Femn_03").contains("body: female"), "{o}");
    // the name's word comes before the folder's, and the folder's before nothing
    let at = |n: &str| o.find(n).unwrap_or(usize::MAX);
    assert!(at("Male_Hero_04") < at("Hero_01") && at("Hero_01") < at("Hero_Knight"), "{o}");
    let m = b.ok(&["find", "music", "-k", "sound"]);
    assert!(m.contains("candyland") && m.lines().find(|l| l.contains("candyland")).unwrap().contains("folder: music"), "a track named by its title alone says its folder: {m}");
    assert!(!m.lines().find(|l| l.contains("music_box_hit")).is_some_and(|l| l.contains("folder:")), "a name that says it needs no folder: {m}");
    let at = |n: &str| m.find(n).unwrap_or(usize::MAX);
    assert!(at("music_box_hit") < at("candyland"), "a name's word ranks above a folder's: {m}");
}

#[test]
fn most_hits_in_one_big_folder_say_how_to_list_it_all() {
    let b = Box_::new("folderhint");
    for t in ["happy_bounce", "calm_lake", "epic_story", "fun_circus", "dark_cave", "kids_play", "misty_woods", "war_drums", "harp_loop", "sunrise"] {
        b.put(&format!("lib/audio/tune-pack/Bonus_Music/music_{t}.wav"), &fixture::tone(1.0 + t.len() as f32 / 10.0, 0.3));
    }
    b.put("lib/audio/tune-pack/Hits/punch.wav", &fixture::hiss(0.3, 0.3));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let o = b.ok(&["find", "music", "-k", "sound", "-n", "3"]);
    assert!(o.contains("folder Bonus_Music holds 10 sounds like these: afk packs tune-pack music -k sound"), "{o}");
    let all = b.ok(&["packs", "tune-pack", "music", "-k", "sound"]);
    assert!(all.contains("sunrise") && all.contains("happy_bounce"), "the hint's command lists them: {all}");
    assert!(!b.ok(&["find", "music", "-k", "sound", "-n", "20"]).contains("folder Bonus_Music holds"), "nothing to say when all are shown");
    assert!(!b.ok(&["find", "punch", "-k", "sound"]).contains("holds"), "one hit is no folder of them");
    let c = b.ok(&["find", "cheerful music", "-k", "sound", "-n", "2"]);
    assert!(c.lines().nth(1).is_some_and(|l| l.contains("music_happy_bounce") || l.contains("music_fun_circus")), "a mood finds its word's like (happy and fun are both cheerful): {c}");
}

#[test]
fn whole_words_rank_before_words_found_inside_another() {
    let b = Box_::new("wholewords");
    let cube = |h| fixture::cube(40.0, h, 80.0, 1.0, true, true);
    b.put("lib/models/street-pack/FBX/SM_Prop_Hotdog.fbx", &cube(20.0));
    b.put("lib/models/street-pack/FBX/SM_Prop_Cart_HotDog.fbx", &cube(300.0));
    b.put("lib/models/street-pack/FBX/SM_Prop_GuardTower.fbx", &cube(900.0));
    b.put("lib/models/street-pack/FBX/SM_Prop_Tower.fbx", &cube(800.0));
    b.put("lib/models/street-pack/FBX/SM_Chr_Dog.fbx", &cube(60.0));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let o = b.ok(&["find", "dog", "-n", "5"]);
    let lines: Vec<&str> = o.lines().skip(1).collect();
    assert!(lines[0].contains("SM_Chr_Dog") && !lines[0].contains("part of"), "{o}");
    for n in ["SM_Prop_Hotdog", "SM_Prop_Cart_HotDog"] {
        assert!(lines.iter().any(|l| l.contains(n) && l.contains("(dog: part of hotdog)")), "the partial is kept, after, and marked: {n}: {o}");
    }
    assert!(!o.contains("these do not"), "a word inside a name still answers: {o}");
    let t = b.ok(&["find", "tower", "-n", "5"]);
    assert!(t.find("SM_Prop_Tower").unwrap() < t.find("SM_Prop_GuardTower").unwrap(), "{t}");
    // a file's whole name is still found, and the word written as one still is
    assert!(b.ok(&["find", "guardtower"]).lines().nth(1).unwrap().contains("SM_Prop_GuardTower"));
    assert!(b.ok(&["find", "hot dog", "-n", "2"]).lines().skip(1).all(|l| l.to_ascii_lowercase().contains("hotdog")));
    assert!(b.ok(&["show", "SM_Prop_Cart_HotDog"]).contains("SM_Prop_Cart_HotDog"), "a name with a half kept inside a word is found by name");
}

#[test]
fn the_bm25_ranker_puts_a_name_before_a_folder_and_a_rare_word_before_a_common_one() {
    let b = Box_::new("bm25");
    let cube = |h| fixture::cube(40.0, h, 80.0, 1.0, true, true);
    b.put("lib/models/yard-pack/FBX/SM_Prop_Barrel_01.fbx", &cube(100.0));
    b.put("lib/models/yard-pack/Barrel/SM_Prop_Lid_01.fbx", &cube(10.0));
    for i in 0..6 { b.put(&format!("lib/models/yard-pack/FBX/SM_Prop_Box_Red_0{i}.fbx"), &cube(30.0 + i as f64)); }
    b.put("lib/models/yard-pack/FBX/SM_Prop_Crate_Red_01.fbx", &cube(60.0));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let o = b.ok(&["find", "barrel", "-n", "3"]);
    assert!(o.find("SM_Prop_Barrel_01").unwrap() < o.find("SM_Prop_Lid_01").unwrap(), "{o}");
    let o = b.ok(&["find", "red crate", "-n", "3"]);
    assert!(o.lines().nth(1).unwrap().contains("SM_Prop_Crate_Red_01"), "{o}");
}

fn music_library(b: &Box_) {
    for (n, ms) in [("music_darkness_falls", 40000), ("music_happy_day", 30000), ("music_battle_march", 60000), ("music_sting_negative_01", 3000), ("music_sting_positive_02", 2500),
        ("music_battle_sting_01", 4000), ("victory_jingle_01", 2000), ("tank_track_loop", 3000)] {
        b.put(&format!("lib/audio/tune-pack/{n}.wav"), &fixture::wav_bytes(ms));
    }
    b.put("lib/models/stone-pack/FBX/SM_Wall_Dark_01.fbx", &fixture::cube(50.0, 72.0, 100.0, 1.0, true, true));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
    b.ok(&["index"]);
}
fn top(o: &str) -> &str { o.lines().find(|l| !l.starts_with('#') && !l.starts_with("--")).unwrap_or("") }

#[test]
fn music_in_a_mood_finds_tracks_of_a_mood_like_it() {
    let b = Box_::new("moods");
    music_library(&b);
    for q in ["horror music", "creepy music", "dungeon music", "spooky soundtrack"] {
        let o = b.ok(&["find", q, "-k", "sound", "-n", "4"]);
        assert!(top(&o).contains("music_darkness_falls"), "{q}: {o}");
    }
    let o = b.ok(&["find", "cheerful music", "-k", "sound", "-n", "4"]);
    assert!(top(&o).contains("music_happy_day"), "{o}");
    // a mood's words stand for each other only in music: a dungeon wall is not a dark one
    let o = b.ok(&["find", "dungeon wall", "-n", "4"]);
    assert!(!o.contains("dark for dungeon") && !o.contains("darkness for dungeon"), "{o}");
}

#[test]
fn asked_for_music_a_sting_goes_below_the_tracks_and_is_marked() {
    let b = Box_::new("stings");
    music_library(&b);
    let o = b.ok(&["find", "battle music", "-k", "sound", "-n", "4"]);
    assert!(top(&o).contains("music_battle_march"), "{o}");
    assert!(o.lines().any(|l| l.contains("music_battle_sting_01") && l.contains("(sting, 4 s)")), "{o}");
    // a theme beside a mood is music too; a tank's track is not
    assert!(top(&b.afk(&["find", "battle theme", "-k", "sound", "-n", "4"]).1).contains("music_battle_march"));
    let o = b.ok(&["find", "tank track", "-k", "sound", "-n", "4"]);
    assert!(top(&o).contains("tank_track_loop") && !o.contains("(sting"), "{o}");
    // asked for a jingle, the short piece is what is meant
    let o = b.ok(&["find", "victory jingle", "-k", "sound", "-n", "4"]);
    assert!(top(&o).contains("victory_jingle_01") && !o.contains("(sting"), "{o}");
}

#[test]
fn a_thing_named_for_the_whole_role_is_shown_from_any_pack_after_the_chosen_packs_own() {
    let b = Box_::new("wholerole");
    let mut extra: Vec<Extra> = vec![("model", "SM_Prop_Stall_Market_Sign_01", "town", 300, "flat-coloured vivid"), ("model", "SM_Prop_Market_Stall_01", "keep", 6000, "detailed muted dark")];
    let names: Vec<String> = (0..6).map(|i| format!("SM_Prop_Stall_Market_Crate_{i:02}_Kind{}", (b'A' + i as u8) as char)).collect();
    for n in &names { extra.push(("model", n.as_str(), "shops", 310, "flat-coloured vivid")); }
    // the town, eight of its look, and a keep of another
    let yards: Vec<String> = (0..8).map(|i| format!("yard-{i}")).collect();
    let mut packs: Vec<(&str, usize, u32, &str, &str)> = vec![("town", 40, 300, "flat-coloured vivid", ""), ("shops", 40, 310, "flat-coloured vivid", ""), ("keep", 40, 6000, "detailed muted dark", "")];
    packs.extend(yards.iter().enumerate().map(|(i, y)| (y.as_str(), 40, 320 + 10 * i as u32, "flat-coloured vivid", "")));
    styled_library_with(&b, &packs, &[], &extra);
    let o = b.ok(&["find", "market stall", "--near", "town", "-k", "model", "-n", "3"]);
    let lines: Vec<&str> = o.lines().skip(1).filter(|l| !l.starts_with(' ')).collect();
    assert!(lines[0].contains("SM_Prop_Stall_Market_Sign_01"), "the chosen pack first: {o}");
    assert!(lines.iter().any(|l| l.contains("SM_Prop_Market_Stall_01") && l.ends_with("(other style)")), "named for both words in order, from another look, shown and marked: {o}");
}

#[test]
fn a_word_found_inside_a_name_stays_inside_one_of_its_words() {
    let b = Box_::new("oneword");
    styled_library_with(&b, &[("town", 5, 300, "flat-coloured", "")], &[], &[("model", "SM_Bld_House_Stairs_Tall_01", "town", 300, ""), ("model", "SM_Prop_Bookstall_01", "town", 300, "")]);
    let o = b.afk(&["find", "stall", "-n", "9"]).1;
    assert!(o.contains("SM_Prop_Bookstall_01") && o.contains("(stall: part of bookstall)"), "{o}");
    assert!(!o.contains("Stairs_Tall"), "stairs and tall joined hold no stall: {o}");
}

#[test]
fn a_theme_says_what_every_scene_also_needs() {
    let b = Box_::new("needs");
    styled_library_with(&b, &[("town", 5, 300, "flat-coloured", "")], &[], &[("model", "SM_Prop_Market_Stall_01", "town", 300, "")]);
    let o = b.ok(&["theme", "market", "--no-sheet"]);
    assert!(o.contains("\na scene also needs: ground, sky or light, ambience, music, footsteps, HUD (bars, buttons), and animations for every character\n"), "{o}");
}

#[test]
fn a_pick_says_what_the_set_lacks_and_the_best_walk_and_idle_set() {
    let b = Box_::new("lacks");
    let extra: Vec<Extra> = vec![("model", "SM_Chr_Hero_01", "town", 3000, "rigged humanoid person-sized"), ("model", "SM_Prop_Barrel_01", "town", 300, ""),
        ("anim", "A_Walk_01", "moves", 0, "humanoid"), ("anim", "A_Idle_01", "moves", 0, "humanoid"), ("anim", "A_Walk_02", "moves", 0, "humanoid"),
        ("anim", "A_Walk_03", "walks", 0, "humanoid"), ("anim", "A_Walk_04", "walks", 0, "humanoid"), ("anim", "A_Idle_Fly_01", "birds", 0, ""), ("anim", "A_Walk_Fly_01", "birds", 0, "")];
    styled_library_with(&b, &[("town", 5, 300, "flat-coloured", "")], &[], &extra);
    let seen = b.dir.join("seen.tsv");
    let id = |n: &str| b.ok(&["show", n]).split_whitespace().next().unwrap().to_string();
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let ids: Vec<String> = ["SM_Chr_Hero_01", "SM_Prop_Barrel_01", "A_Walk_01"].iter().map(|n| id(n)).collect();
    std::fs::write(&seen, ids.iter().map(|i| format!("{t}\t{i}\ttown\n")).collect::<String>()).unwrap();
    let env = [("AFK_SEEN", seen.to_str().unwrap())];
    let lack = |args: &[&str]| { let (c, o, e) = split(&b, args, &env); assert_eq!(c, 0, "{o}{e}"); e.lines().find(|l| l.starts_with("nothing picked for: ")).map(String::from) };
    let l = lack(&["pick", &format!("hero={}", ids[0])]).expect("a character alone lacks much");
    assert!(l.starts_with("nothing picked for: animation (humanoid walk and idle: afk find \"walk, idle\" -k anim -p moves), sound, music"), "the pack with both moves of a person: {l}");
    let l = lack(&["pick", &format!("barrel={}", ids[1])]).expect("a prop lacks sound and music");
    assert!(l.starts_with("nothing picked for: sound, music "), "no character, no animation asked: {l}");
    assert_eq!(lack(&["pick", &format!("hero={}", ids[0]), &format!("walk={}", ids[2]), "sound=none", "music=none"]), None, "each had or said none on purpose");
}

/// Kind and line of index.tsv by name.
fn kinds_by_name(b: &Box_) -> std::collections::HashMap<String, (String, String)> {
    std::fs::read_to_string(b.dir.join("home/index.tsv")).unwrap().lines().skip(1)
        .map(|l| { let c: Vec<&str> = l.split('\t').collect(); (c[2].to_string(), (c[1].to_string(), l.to_string())) }).collect()
}

#[test]
fn files_of_every_kind_and_naming_are_taken_in() {
    let b = Box_::new("intake");
    let p = |rel: &str, body: &[u8]| b.put(&format!("lib/Props Pack/{rel}"), body);
    p("Models/Wooden Chair 01.fbx", &fixture::cube(50.0, 90.0, 50.0, 1.0, true, true));
    p("Models/Barn Door.dae", b"<?xml version=\"1.0\"?><COLLADA></COLLADA>");
    p("Models/Idle Breathing.fbx", &fixture::take(false));
    p("Models/Waving Flag.fbx", &fixture::take(true));
    p("Character Animations/Wave Hello.fbx", &fixture::take(true));
    p("Textures/Wood Grain.tif", b"II*\0");
    p("Textures/Old Map.bmp", b"BM");
    p("RPG Icons/sword-icon.png", &fixture::png(8, 8, |_, _| [200, 200, 200, 255]));
    p("RPG Icons/click.wav", &fixture::wav_bytes(200));
    p("Clips/Run Cycle.anim", b"%YAML 1.1\n--- !u!74 &7400000\nAnimationClip:\n  m_Name: Run Cycle\n  m_FloatCurves:\n  - attribute: RootT.x\n  m_AnimationClipSettings:\n    m_StartTime: 0\n    m_StopTime: 0.8\n    m_LoopTime: 1\n");
    p("Clips/Binary Clip.anim", b"\0\0\0\x14UnityFS\0");
    p("Art/buttons.png", &fixture::png(16, 8, |x, _| if x < 8 { [0, 200, 0, 255] } else { [200, 0, 0, 255] }));
    p("Art/buttons.png.meta", b"fileFormatVersion: 2\nTextureImporter:\n  spriteMode: 2\n  spriteSheet:\n    sprites:\n    - name: button_ok\n      rect:\n        x: 0\n    - name: button_cancel\n      rect:\n        x: 8\n  textureType: 8\n");
    p("Art/plain.png", &fixture::png(8, 8, |_, _| [90, 90, 90, 255]));
    p("Art/plain.png.meta", b"fileFormatVersion: 2\nTextureImporter:\n  spriteMode: 0\n  textureType: 0\n");
    b.put("lib/Sound Pack/door creak.aiff", b"FORM\0\0\0\x04AIFF");
    b.put("lib/Sound Pack/wind.aif", b"FORM\0\0\0\x04AIFF");
    b.ok(&["add", b.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
    let o = b.ok(&["index"]);
    assert!(!o.contains("rror"), "a file no reader knows is listed, not failed: {o}");
    let k = kinds_by_name(&b);
    let kind = |n: &str| k.get(n).map(|x| x.0.as_str()).unwrap_or("none");
    for (n, want) in [("Wooden Chair 01", "model"), ("Barn Door", "model"), ("Wood Grain", "texture"), ("Old Map", "texture"), ("door creak", "sound"), ("wind", "sound"),
        // what a file holds, where a reader knows: takes with nothing drawn, a sprite's import settings
        ("Idle Breathing", "anim"), ("buttons", "ui"), ("plain", "texture"),
        // the folder by a word of its name; a folder of icons makes only pictures ui
        ("Wave Hello", "anim"), ("sword-icon", "ui"), ("click", "sound"), ("Waving Flag", "model"),
        ("Run Cycle", "anim"), ("Binary Clip", "anim")] {
        assert_eq!(kind(n), want, "{n}: {:?}", k.get(n));
    }
    // a clip is measured as a take is; a binary one and a file no reader knows have a record and no facts
    assert!(b.ok(&["show", "Run Cycle"]).contains("anim  0.8s  looping humanoid"), "{}", b.ok(&["show", "Run Cycle"]));
    let c: Vec<&str> = k["Binary Clip"].1.split('\t').collect();
    assert_eq!((c[10], c[20]), ("", ""), "no facts: {:?}", c);
    assert!(b.ok(&["show", "Barn Door"]).contains("Barn Door  Props Pack"), "a model no reader knows is shown by name and pack");
    // a sliced sheet says how many sprites it holds, and is found by their names
    let o = b.ok(&["find", "button cancel"]);
    assert!(o.lines().nth(1).unwrap_or("").contains("buttons  Props Pack  ui  16x8px  (sheet of 2 sprites)"), "{o}");
    // a clip Godot cannot read is said to be left behind, not failed on
    let id = b.ok(&["show", "Run Cycle"]).split_whitespace().next().unwrap().to_string();
    let o = b.ok(&["get", &id, "out", "--for", "godot"]);
    assert!(o.contains("Run Cycle: .anim clips are Unity's own animation and are not carried"), "{o}");
}

#[test]
fn an_unpacked_package_is_its_own_pack_and_its_folders_say_what_files_are() {
    let b = Box_::new("package");
    let n = std::cell::Cell::new(0u32);
    let put = |rel: &str, body: &[u8]| {
        b.put(&format!("packs/{rel}"), body);
        n.set(n.get() + 1);
        b.put(&format!("packs/{rel}.meta"), format!("fileFormatVersion: 2\nguid: {:032x}\n", n.get()).as_bytes());
    };
    let village = "Fantasy Village/Assets/Some Maker/Fantasy Village";
    put(&format!("{village}/Models/Barrel.fbx"), &fixture::cube(50.0, 90.0, 50.0, 1.0, true, true));
    put(&format!("{village}/Characters/Knight.fbx"), &fixture::man());
    // particles whose renderer is off: nothing to see and nothing drawn flat, still an effect
    let fx = "%YAML 1.1\n--- !u!1 &1\nGameObject:\n  m_Name: Smoke Puff\n  m_IsActive: 1\n--- !u!4 &2\nTransform:\n  m_GameObject: {fileID: 1}\n  m_Father: {fileID: 0}\n--- !u!198 &3\nParticleSystem:\n  m_GameObject: {fileID: 1}\n--- !u!199 &4\nParticleSystemRenderer:\n  m_GameObject: {fileID: 1}\n  m_Enabled: 0\n--- !u!95 &5\nAnimator:\n  m_GameObject: {fileID: 1}\n--- !u!111 &6\nAnimation:\n  m_GameObject: {fileID: 1}\n";
    put(&format!("{village}/Prefabs/Smoke Puff.prefab"), fx.as_bytes());
    // a product named for effects whose models are models
    let spells = "Spell Effects/Assets/Other Maker/Spell Effects";
    put(&format!("{spells}/Models/Wand.fbx"), &fixture::cube(5.0, 40.0, 5.0, 1.0, true, true));
    put(&format!("{spells}/Textures/Wand Wood.png"), &fixture::png(8, 8, |_, _| [120, 60, 20, 255]));
    b.ok(&["add", b.dir.join("packs").to_str().unwrap(), "--name", "packs"]);
    b.ok(&["index"]);
    let k = kinds_by_name(&b);
    let row = |n: &str| k.get(n).map(|x| x.1.split('\t').map(String::from).collect::<Vec<_>>()).unwrap_or_default();
    assert_eq!((row("Barrel")[3].as_str(), row("Wand")[3].as_str()), ("Fantasy Village", "Spell Effects"), "the package names the pack");
    assert_eq!((k["Wand"].0.as_str(), k["Smoke Puff"].0.as_str(), k["Barrel"].0.as_str()), ("model", "vfx", "model"));
    // the folders every file of a package sits in are no word of any one of them
    for w in ["maker", "other"] { let o = b.afk(&["find", w]).1; assert!(o.contains("nothing matches"), "{w}: {o}"); }
    // a rigged model filed under characters is a character: a pick of it lacks its animation
    let id = b.ok(&["show", "Knight"]).split_whitespace().next().unwrap().to_string();
    let seen = b.dir.join("seen.tsv");
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    std::fs::write(&seen, format!("{t}\t{id}\tFantasy Village\n")).unwrap();
    let (c, o, e) = split(&b, &["pick", &format!("knight={id}")], &[("AFK_SEEN", seen.to_str().unwrap())]);
    assert_eq!(c, 0, "{o}{e}");
    assert!(e.lines().any(|l| l.starts_with("nothing picked for: animation")), "{o}{e}");
}

#[test]
fn same_named_models_in_two_folders_of_a_pack_are_two_things() {
    let b = Box_::new("apart");
    let cube = |h: f64| fixture::cube(50.0, h, 50.0, 1.0, true, true);
    b.put("lib/Furniture/Indoor/Chair.fbx", &cube(90.0));
    b.put("lib/Furniture/Indoor/Chair.obj", b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
    b.put("lib/Furniture/Outdoor/Chair.fbx", &cube(120.0));
    b.put("lib/Furniture/Outdoor/LODs/Chair_LOD1.fbx", &cube(119.0));
    b.put("lib/Furniture/Outdoor/Chair_Collider.fbx", &cube(118.0));
    // one file twice is one thing; the builds of one model in their own folders are one thing
    b.put("lib/Furniture/Copies/A/Table.fbx", &cube(70.0));
    b.put("lib/Furniture/Copies/B/Table.fbx", &cube(70.0));
    b.put("lib/Furniture/FBX/Lamp.fbx", &cube(150.0));
    b.put("lib/Furniture/OBJ/Lamp.obj", b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
    // a folder inside another is another layer of one thing
    b.put("lib/Furniture/FBX/Sofa.fbx", &cube(80.0));
    b.put("lib/Furniture/FBX/Rigged/Sofa.fbx", &cube(81.0));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
    b.ok(&["index"]);
    let rows = |n: &str| std::fs::read_to_string(b.dir.join("home/index.tsv")).unwrap().lines().filter(|l| l.split('\t').nth(2) == Some(n)).map(|l| { let c: Vec<&str> = l.split('\t').collect(); (c[0].to_string(), c[19].to_string()) }).collect::<Vec<_>>();
    let mut chairs = rows("Chair");
    chairs.sort_by(|a, b| a.1.cmp(&b.1));
    assert_eq!(chairs.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["Furniture/Indoor/Chair.fbx|Furniture/Indoor/Chair.obj", "Furniture/Outdoor/Chair.fbx|Furniture/Outdoor/Chair_Collider.fbx|Furniture/Outdoor/LODs/Chair_LOD1.fbx"], "{chairs:?}");
    assert_ne!(chairs[0].0, chairs[1].0, "each its own id");
    assert_eq!((rows("Table").len(), rows("Sofa").len()), (1, 1));
    assert_eq!(rows("Lamp").iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["Furniture/FBX/Lamp.fbx|Furniture/OBJ/Lamp.obj"]);
    // ids survive a second index
    b.ok(&["index"]);
    let mut again = rows("Chair");
    again.sort_by(|a, b| a.1.cmp(&b.1));
    assert_eq!(again, chairs);
}

/// A pack two sources hold: an engine package's copy (prefabs) and another engine's build of it (scenes).
fn two_builds(b: &Box_) -> (String, String) {
    let cube = fixture::cube(50.0, 200.0, 100.0, 1.0, true, true);
    for (p, c) in [("Prefabs/Tower_01.prefab", &b"x"[..]), ("Models/Tower_01.fbx", &cube[..]), ("Prefabs/Wall_01.prefab", b"x")] { b.put(&format!("packs/fort/Assets/Vendor/Fort/{p}"), c); }
    b.put("packs/fort/License.txt", b"CC0");
    // the first is a package afk unpacked: its working copy
    b.put("packs/fort/.afk-package", b"");
    for p in ["Prefabs/Crate_01.prefab", "Models/Crate_01.fbx"] { b.put(&format!("packs/fort/Assets/Vendor/Fort/{p}"), if p.ends_with("fbx") { &cube[..] } else { b"x" }); }
    b.put("share/fort/Assets/Vendor/Fort/Models/Crate_01.fbx", &cube);
    // the package holds a pack it needs too, so its own folders are fewer than the other build's
    b.put("packs/fort/Assets/Vendor/Base/Models/Rock_01.fbx", &fixture::cube(80.0, 60.0, 90.0, 1.0, true, true));
    b.put("packs/camp/Assets/Vendor/Camp/Models/Tent_01.fbx", &fixture::cube(300.0, 200.0, 300.0, 1.0, true, true));
    b.put("packs/fort/Assets/Vendor/Fort/Textures/Fort_Atlas.png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x02\0\0\0\x01\0");
    let scene = |n: &str| format!("[gd_scene format=3]\n\n[node name=\"{n}\" type=\"Node3D\"]\n");
    for (p, c) in [("Prefabs/Tower_01.tscn", scene("Tower_01").into_bytes()), ("Models/Tower_01.fbx", cube.clone()), ("Prefabs/Gate_01.tscn", scene("Gate_01").into_bytes()), ("Models/Gate_01.fbx", cube.clone())] {
        b.put(&format!("share/fort/Assets/Vendor/Fort/{p}"), &c);
    }
    b.put("share/fort/PACK.md", b"fort");
    b.put("share/fort/Assets/Vendor/Fort/Textures/Fort_Atlas.png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x02\0\0\0\x01\0");
    b.ok(&["add", b.dir.join("packs").to_str().unwrap(), "--name", "packs"]);
    b.ok(&["index"]);
    let tower = b.id("tower");
    let shown = b.ok(&["show", &tower]);
    b.ok(&["add", b.dir.join("share/fort").to_str().unwrap(), "--name", "fort"]);
    b.ok(&["index"]);
    (tower, shown)
}

#[test]
fn a_pack_two_sources_hold_is_one_pack() {
    let b = Box_::new("twobuilds");
    let (tower, was) = two_builds(&b);
    let o = b.ok(&["find", "tower"]);
    assert_eq!(o.lines().filter(|l| l.contains("Tower_01")).count(), 1, "one record: {o}");
    assert_eq!(b.id("tower"), tower, "the first source's id");
    let shown = b.ok(&["show", &tower]);
    let share = b.dir.join("share/fort/Assets/Vendor/Fort");
    assert!(shown.contains(&format!("  {}\n", share.join("Prefabs/Tower_01.tscn").display())) && shown.contains(&format!("  {}\n", share.join("Models/Tower_01.fbx").display())), "every build: {shown}");
    let size = |s: &str| s.lines().next().unwrap().split("  ").nth(2).unwrap().to_string();
    assert_eq!(size(&shown), size(&was), "its measures stay: {shown}{was}");
    // a build that joins a measured thing is not measured again; a thing of its own is
    let facts = std::fs::read_to_string(b.dir.join("home/facts.tsv")).unwrap();
    let read = |f: &str| facts.lines().any(|l| l.starts_with(&format!("fort/Assets/Vendor/Fort/{f}\t")));
    assert!(!read("Models/Tower_01.fbx") && read("Models/Gate_01.fbx"), "{facts}");
    // a picture kept under other folders of the pack is one thing too
    let atlas = b.ok(&["find", "fort atlas", "-k", "texture"]);
    assert_eq!(atlas.lines().filter(|l| l.contains("Fort_Atlas")).count(), 1, "{atlas}");
    assert!(b.ok(&["show", &atlas.lines().nth(1).unwrap()[..8]]).contains(&share.join("Textures/Fort_Atlas.png").display().to_string()), "{atlas}");
    // a thing only the second source has is its own
    let gate = b.id("gate");
    assert!(b.ok(&["show", &gate]).contains(&share.join("Prefabs/Gate_01.tscn").display().to_string()));
}

#[test]
fn pick_for_an_engine_prints_the_file_it_reads() {
    let b = Box_::new("pickfor");
    let (tower, _) = two_builds(&b);
    let share = b.dir.join("share/fort/Assets/Vendor/Fort");
    let gate = b.id("gate");
    b.ok(&["sheet", &tower, &gate]);
    let pick = |args: &[&str]| { let (c, o, e) = split(&b, &[&["pick"], args].concat(), &[]); assert_eq!(c, 0, "{e}"); o };
    let at = |o: &str, n: usize| o.lines().nth(n).unwrap().split('\t').nth(4).unwrap().to_string();
    let w = format!("tower={tower}");
    let packs = b.dir.join("packs/fort/Assets/Vendor/Fort");
    assert_eq!(at(&pick(&[&w]), 0), packs.join("Prefabs/Tower_01.prefab").display().to_string(), "without --for as before");
    assert_eq!(at(&pick(&[&w, "--for", "godot"]), 0), share.join("Prefabs/Tower_01.tscn").display().to_string());
    assert_eq!(at(&pick(&[&w, "--for", "unity"]), 0), packs.join("Prefabs/Tower_01.prefab").display().to_string());
    // a model file both hold: the library's for the engine that reads it as it is, afk's prefab for the one whose it is
    let crate_ = b.id("crate");
    b.ok(&["sheet", &crate_]);
    let c = format!("crate={crate_}");
    assert_eq!(at(&pick(&[&c, "--for", "godot"]), 0), share.join("Models/Crate_01.fbx").display().to_string());
    assert_eq!(at(&pick(&[&c, "--for", "unity"]), 0), packs.join("Prefabs/Crate_01.prefab").display().to_string());
    assert_eq!(at(&pick(&[&c]), 0), packs.join("Prefabs/Crate_01.prefab").display().to_string(), "without --for as before");
    assert_eq!(at(&pick(&[&format!("gate={gate}"), "--for", "godot"]), 0), share.join("Prefabs/Gate_01.tscn").display().to_string());
    assert!(b.ok(&["show", &tower, "--for", "godot"]).contains(&format!("  for godot: {}\n", share.join("Prefabs/Tower_01.tscn").display())));
    // a build of the second source is handed out from there
    let dest = b.dir.join("game/got");
    let o = b.ok(&["get", &tower, dest.to_str().unwrap(), "--as", "tscn"]);
    assert!(o.lines().any(|l| l.starts_with("copied ") && l.ends_with("Tower_01.tscn")) && o.contains("credit"), "{o}");
    // nothing the engine reads as it is: the best file, and what makes one
    let wall = b.id("wall");
    b.ok(&["sheet", &wall]);
    let o = pick(&[&format!("wall={wall}"), "--for", "godot"]);
    assert!(o.contains("Wall_01.prefab\t(nothing godot reads as it is: afk get ") && o.contains(&format!("afk get {wall} DEST --for godot makes one")), "{o}");
    assert!(pick(&[&w, "--for", "godot", "--json"]).contains("Tower_01.tscn\",\"as_is\":true"));
}

#[test]
fn without_the_second_source_as_it_was() {
    let b = Box_::new("twogone");
    let (tower, was) = two_builds(&b);
    b.ok(&["sheet", &tower]);
    let pick = |args: &[&str]| { let (c, o, e) = split(&b, &[&["pick"], args].concat(), &[]); assert_eq!(c, 0, "{e}"); o };
    let at = |o: &str, n: usize| o.lines().nth(n).unwrap().split('\t').nth(4).unwrap().to_string();
    let w = format!("tower={tower}");
    let packs = b.dir.join("packs/fort/Assets/Vendor/Fort");
    b.ok(&["remove", "fort"]);
    b.ok(&["index"]);
    assert_eq!(b.ok(&["show", &tower]), was);
    let o = pick(&[&w, "--for", "godot"]);
    assert!(at(&o, 0) == packs.join("Models/Tower_01.fbx").display().to_string() && !o.contains("(nothing"), "{o}");
}
/// A package of one picture, as `nas/import.sh` finds them: `lib/_originals/PACK/FILE`.
#[cfg(unix)]
fn original(b: &Box_, pack: &str, file: &str) -> PathBuf {
    let g = "22222222222222222222222222222222";
    let z = package(&[(format!("{g}/asset"), fixture::frame_png(8, 8, 2)), (format!("{g}/asset.meta"), format!("fileFormatVersion: 2\nguid: {g}\n").into_bytes()), (format!("{g}/pathname"), format!("Assets/Icons/ICON_{pack}.png\n00").into_bytes())]);
    let rel = format!("lib/_originals/{pack}/{file}");
    b.put(&rel, &z);
    b.dir.join(rel)
}
#[cfg(unix)]
fn importer(b: &Box_, settle: &str) -> Command {
    let mut c = Command::new("sh");
    c.arg(concat!(env!("CARGO_MANIFEST_DIR"), "/nas/import.sh")).env("LIBRARY", b.dir.join("lib")).env("AFK_HOME", b.dir.join("home")).env("TMPDIR", b.tmp()).env("AFK", env!("CARGO_BIN_EXE_afk")).env("SETTLE", settle);
    c
}
#[cfg(unix)]
fn import(b: &Box_) -> (i32, String) {
    let o = importer(b, "0").output().unwrap();
    (o.status.code().unwrap(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
}
#[cfg(unix)]
#[test]
fn new_packages_are_unpacked_and_indexed_once() {
    let b = Box_::new("import");
    original(&b, "farm pack", "Farm Pack v1.unitypackage");
    original(&b, "left", "Left.unitypackage");
    b.put("home/import.skip", b"left\n");
    let (c, o) = import(&b);
    assert!(c == 0 && o.contains("unpacking ") && o.contains("indexed"), "{o}");
    assert!(b.dir.join("lib/packs/farm pack/Assets/Icons/ICON_farm pack.png").is_file() && !b.dir.join("lib/packs/left").exists(), "{o}");
    assert!(b.ok(&["find", "farm pack"]).contains("ICON_farm pack"));
    // nothing new: nothing said, nothing done
    let (c, o) = import(&b);
    assert!(c == 0 && o.is_empty(), "{o}");
    // a pack that is there is never replaced by another file, and that is said once
    original(&b, "farm pack", "Farm Pack v2.unitypackage");
    let (_, o) = import(&b);
    assert!(o.contains("left alone") && !o.contains("unpacking"), "{o}");
    assert_eq!(std::fs::read_to_string(b.dir.join("lib/packs/farm pack/.afk-package")).unwrap(), "Farm Pack v1.unitypackage\n");
    let (_, o) = import(&b);
    assert!(o.is_empty(), "{o}");
    // a run that stopped before the index was made is finished by the next
    std::fs::remove_file(b.dir.join("home/index.tsv")).unwrap();
    b.put("home/import.dirty", b"");
    let (c, o) = import(&b);
    assert!(c == 0 && o.contains("indexed") && b.dir.join("home/index.tsv").is_file() && !b.dir.join("home/import.dirty").exists(), "{o}");
}
#[cfg(unix)]
#[test]
fn a_damaged_package_is_said_once_and_tried_again_when_it_changes() {
    let b = Box_::new("damaged");
    let p = original(&b, "barn", "Barn.unitypackage");
    let whole = std::fs::read(&p).unwrap();
    std::fs::write(&p, &whole[..whole.len() / 2]).unwrap();
    let (c, o) = import(&b);
    assert!(c != 0 && o.contains("failed: ") && !b.dir.join("lib/packs/barn").exists(), "{o}");
    let (c, o) = import(&b);
    assert!(c == 0 && o.is_empty(), "{o}");
    std::fs::write(&p, &whole).unwrap();
    let (c, o) = import(&b);
    assert!(c == 0 && o.contains("unpacking ") && b.dir.join("lib/packs/barn/Assets/Icons/ICON_barn.png").is_file(), "{o}");
}
#[cfg(unix)]
#[test]
fn a_package_still_being_copied_is_left_for_later() {
    use std::io::Write;
    let b = Box_::new("arriving");
    let p = original(&b, "mill", "Mill.unitypackage");
    let run = importer(&b, "3").stdout(std::process::Stdio::piped()).spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1000));
    std::fs::OpenOptions::new().append(true).open(&p).unwrap().write_all(b"more").unwrap();
    let o = run.wait_with_output().unwrap();
    let o = String::from_utf8_lossy(&o.stdout);
    assert!(o.contains("still arriving") && !b.dir.join("lib/packs/mill").exists(), "{o}");
}

#[test]
fn an_id_holds_when_an_earlier_pack_comes_to_ship_the_same_file() {
    let b = Box_::new("takeover");
    let cube = fixture::cube(50.0, 300.0, 100.0, 1.0, true, true);
    for p in ["bravo-pack", "charlie-pack"] { b.put(&format!("lib/models/{p}/FBX/SM_Prop_Anvil_01.fbx"), &cube); }
    b.ok(&["add", b.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
    b.ok(&["index"]);
    let old = b.id("anvil");
    assert_eq!(b.fed(&["describe", "add", "-", "--by", "mine"], &format!("{old}\twhat: blacksmith block\n")).0, 0);
    b.put("lib/models/alpha-pack/FBX/SM_Prop_Anvil_01.fbx", &cube);
    b.ok(&["index"]);
    let new = b.id("anvil");
    assert_ne!(old, new, "the first pack in order names it");
    let said = |id: &str| b.afk(&["show", id]);
    for again in [false, true] {
        // index.tsv alone keeps the other ids
        if again { b.ok(&["rebuild"]); }
        let (c, o) = said(&old);
        assert!(c == 0 && o.starts_with(&new) && o.contains("alpha-pack"), "the old id answers: {o}");
        assert!(o.contains("is: what: blacksmith block"), "and what was said under it holds: {o}");
    }
    assert!(b.ok(&["find", "blacksmith"]).contains(&new));
    let o = b.ok(&["score", &gold(&b, &format!("anvil\t\t{old}\n"))]);
    assert!(o.contains("1 queries: hit@5 100.0%") || o.contains("1 query: hit@5 100.0%"), "a gold answer under the old id: {o}");
    // words under the id it has come before words under one it had, whichever line is first
    let words = b.dir.join("home/words/mine.tsv");
    for lines in [format!("{old}\twhat: stale words\n{new}\twhat: fresh words\n"), format!("{new}\twhat: fresh words\n{old}\twhat: stale words\n")] {
        std::fs::write(&words, lines).unwrap();
        let o = said(&new).1;
        assert!(o.contains("fresh words") && !o.contains("stale words"), "{o}");
    }
    // words added under an old id are kept under the one it has
    assert_eq!(b.fed(&["describe", "add", "-", "--by", "mine"], &format!("{old}\twhat: newest words\n")).0, 0);
    assert!(std::fs::read_to_string(&words).unwrap().contains(&format!("{new}\twhat: newest words")));
    assert!(said(&new).1.contains("newest words"));
}

#[test]
fn two_assets_never_share_an_id() {
    let b = Box_::new("clash");
    // two names whose ids, made in this source and pack, are one and the same
    for n in ["rock1791", "rock3276"] { b.put(&format!("lib/models/clash-pack/FBX/{n}.obj"), b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n"); }
    b.ok(&["add", b.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
    b.ok(&["index"]);
    let t = std::fs::read_to_string(b.dir.join("home/index.tsv")).unwrap();
    let ids: Vec<&str> = t.lines().skip(1).map(|l| &l[..8]).collect();
    assert!(ids.len() == 2 && ids[0] != ids[1] && !ids.contains(&"5839c5c7"), "{t}");
    for id in &ids { assert!(b.ok(&["show", id]).starts_with(id)); }
    // asked for the shared one, both are listed and neither is handed out
    let (c, o) = b.afk(&["show", "5839c5c7"]);
    assert!(c != 0 && o.contains("could be") && o.contains(ids[0]) && o.contains(ids[1]), "{o}");
}
#[test]
fn unity_is_given_a_sprite_border_and_told_a_scene_is_one_mesh() {
    let b = Box_::new("unity-said");
    b.put("lib/kit/project.godot", b"config_version=5\n");
    b.put("lib/kit/UI/Panel_Frame.png", &fixture::frame_png(64, 32, 6));
    let boxes = "[sub_resource type=\"BoxMesh\" id=\"B\"]\n\n[node name=\"Yard\" type=\"Node3D\"]\n\n[node name=\"A\" type=\"MeshInstance3D\" parent=\".\"]\nmesh = SubResource(\"B\")\n\n[node name=\"C\" type=\"MeshInstance3D\" parent=\".\"]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 3, 0, 0)\nmesh = SubResource(\"B\")\n";
    b.put("lib/kit/Scenes/Yard.tscn", format!("[gd_scene format=3]\n\n{boxes}").as_bytes());
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let o = b.ok(&["get", &b.id("panel frame"), "u", "--for", "unity"]);
    let meta = std::fs::read_to_string(b.dir.join("game/u/Panel_Frame.png.meta")).unwrap();
    assert!(meta.contains("textureType: 8") && meta.contains("spriteBorder: {x: 6, y: 6, z: 6, w: 6}"), "{meta}");
    assert!(o.contains("stretch borders measured from the picture"), "{o}");
    let o = b.ok(&["get", &b.id("yard"), "s", "--for", "unity"]);
    assert!(b.dir.join("game/s/Yard.fbx").is_file() && o.contains("Yard: one mesh of what the scene places"), "{o}");
}

/// A prefab whose model is far smaller than such things are in other packs: `--real-size` makes its scene's root as much
/// larger (no import setting reaches the meshes a scene shows), the fitted body is as large, and the manifest says so.
/// One nothing says is off is said to be left out of it, and not noted.
#[test]
fn real_size_reaches_a_prefab_made_into_a_scene() {
    let b = Box_::new("realprefab");
    let things = [("Barrel", 100.0), ("Crate", 120.0), ("Tower", 900.0), ("Fence", 200.0), ("Truck", 600.0)];
    for i in 0..6 { for (n, h) in things { b.put(&format!("lib/models/pack{i}/S{i}/{n}.fbx"), &fixture::cube(50.0 + i as f64, h, 60.0, 1.0, true, true)); } }
    let put = |rel: &str, c: &[u8], g: &str, note: &str| { b.put(&format!("lib/models/{rel}"), c); b.put(&format!("lib/models/{rel}.meta"), format!("fileFormatVersion: 2\nguid: {g}\n{note}").as_bytes()); };
    // a hundredth of the others, and of what is right: 9 cm for a tower; a gadget of its own pack is as it is
    for (k, (n, h)) in things.iter().map(|(n, h)| (format!("tiny/Assets/{n}"), [0.5, h / 100.0, 0.6])).chain([("gadgets/Assets/Gadget".to_string(), [50.0, 40.0, 60.0])]).enumerate() {
        let fbx = format!("{k}a").repeat(16);
        let (d, n) = n.rsplit_once('/').unwrap();
        let put = |rel: &str, c: &[u8], g: &str, note: &str| put(&format!("{d}/{rel}"), c, g, note);
        put(&format!("Models/{n}.fbx"), &fixture::cube(h[0], h[1], h[2], 1.0, true, true), &fbx, "ModelImporter:\n  globalScale: 1\n  useFileScale: 1\n");
        let own = format!("%YAML 1.1\n--- !u!1 &1\nGameObject:\n  m_Name: {n}\n  m_IsActive: 1\n--- !u!4 &2\nTransform:\n  m_GameObject: {{fileID: 1}}\n  m_Father: {{fileID: 0}}\n--- !u!33 &3\nMeshFilter:\n  m_GameObject: {{fileID: 1}}\n  m_Mesh: {{fileID: 4300000, guid: {fbx}, type: 3}}\n--- !u!23 &4\nMeshRenderer:\n  m_GameObject: {{fileID: 1}}\n  m_Enabled: 1\n  m_Materials: []\n");
        put(&format!("Prefabs/{n}.prefab"), own.as_bytes(), &format!("{k}b").repeat(16), "");
    }
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let tower = b.ok(&["find", "tower", "-p", "tiny"]);
    assert!(tower.contains("x100?"), "{tower}");
    let read = |p: &str| std::fs::read_to_string(b.dir.join("game").join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
    let o = b.ok(&["get", &tower[tower.find('\n').unwrap() + 1..][..8], "got", "--for", "godot", "--collider", "--real-size"]);
    assert!(o.contains("Tower: x100 on its scene's root (far smaller than such things are in other packs)"), "{o}");
    let scene = read("got/Prefabs/Tower.tscn");
    assert!(scene.contains("[node name=\"Tower\" type=\"MeshInstance3D\"]\ntransform = Transform3D(100, 0, 0, 0, 100, 0, 0, 0, 100, 0, 0, 0)"), "{scene}");
    assert!(!read("got/Models/Tower.fbx.import").contains("root_scale"), "the mesh is not made larger a second time");
    assert_eq!(boxes(&read("got/Prefabs/Tower_body.tscn")).iter().map(|x| x.0).collect::<Vec<_>>(), [[0.5, 9.0, 0.6]], "the body is as large as the scene");
    let line = |id: &str| read(".afk/assets.tsv").lines().find(|l| l.starts_with(id)).unwrap().split('\t').nth(7).unwrap().to_string();
    assert!(line(&tower[tower.find('\n').unwrap() + 1..][..8]).contains("--real-size"), "{}", read(".afk/assets.tsv"));
    // nothing says what size a gadget should be
    let gadget = b.ok(&["find", "gadget"]);
    let id = &gadget[gadget.find('\n').unwrap() + 1..][..8];
    let o = b.ok(&["get", id, "got", "--for", "godot", "--real-size"]);
    assert!(o.contains("Gadget: --real-size, as neither its name nor its pack says what size it should be"), "{o}");
    assert!(!read("got/Prefabs/Gadget.tscn").contains("transform"), "{o}");
    assert!(!line(id).contains("--real-size"), "{}", read(".afk/assets.tsv"));
}

/// A prefab handed to Unity as it is brings no scripts: one without the scripts it uses would stop the whole project
/// compiling. They are said, with how many, and so are references found in neither the pack nor the project, by kind.
#[test]
fn a_prefab_for_unity_as_it_is_brings_no_scripts() {
    let b = Box_::new("noscripts");
    let put = |rel: &str, c: &[u8], g: &str| { b.put(&format!("lib/ui/menu-kit/Assets/{rel}"), c); b.put(&format!("lib/ui/menu-kit/Assets/{rel}.meta"), format!("fileFormatVersion: 2\nguid: {g}\n").as_bytes()); };
    let (spin, glow, ease, pic, ui) = ("51".repeat(16), "52".repeat(16), "53".repeat(16), "54".repeat(16), "fe".repeat(16));
    put("Scripts/Spinner.cs", b"public class Spinner : UnityEngine.MonoBehaviour { void Update() { Ease.Step(); } }", &spin);
    put("Scripts/Glow.cs", b"public class Glow : UnityEngine.MonoBehaviour {}", &glow);
    put("Scripts/Ease.cs", b"public static class Ease { public static void Step() {} }", &ease);
    put("Art/Button.png", &fixture::frame_png(16, 16, 3), &pic);
    let prefab = format!("%YAML 1.1\n--- !u!1 &1\nGameObject:\n  m_Name: Menu_Button\n  m_IsActive: 1\n--- !u!224 &2\nRectTransform:\n  m_GameObject: {{fileID: 1}}\n  m_Father: {{fileID: 0}}\n--- !u!114 &3\nMonoBehaviour:\n  m_GameObject: {{fileID: 1}}\n  m_Script: {{fileID: 11500000, guid: {spin}, type: 3}}\n--- !u!114 &4\nMonoBehaviour:\n  m_GameObject: {{fileID: 1}}\n  m_Script: {{fileID: 11500000, guid: {glow}, type: 3}}\n--- !u!114 &5\nMonoBehaviour:\n  m_GameObject: {{fileID: 1}}\n  m_Script: {{fileID: 11500000, guid: {ui}, type: 3}}\n  m_Sprite: {{fileID: 21300000, guid: {pic}, type: 3}}\n  m_Material: {{fileID: 2100000, guid: {}, type: 2}}\n", "ab".repeat(16));
    put("Prefabs/Menu_Button.prefab", prefab.as_bytes(), &"55".repeat(16));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let id = b.ok(&["find", "menu button"]).lines().nth(1).unwrap()[..8].to_string();
    // into a Unity project
    b.put("game/ProjectSettings/ProjectVersion.txt", b"m_EditorVersion: 6000.0.0f1\n");
    b.put("game/Assets/Art/Mine.png.meta", format!("fileFormatVersion: 2\nguid: {ui}\n").as_bytes());
    let o = b.ok(&["get", &id, "Assets/u", "--for", "unity"]);
    let files: Vec<String> = walk(&b.dir.join("game/Assets/u")).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert!(files.contains(&"Menu_Button.prefab".to_string()) && files.contains(&"Button.png.meta".to_string()), "{files:?} {o}");
    assert!(!files.iter().any(|f| f.contains(".cs")), "no script is copied: {files:?}");
    assert!(o.contains("Menu_Button: 2 scripts (Glow.cs, Spinner.cs): afk carries no game logic; its script components show as missing"), "{o}");
    assert!(o.contains("Menu_Button: 1 reference found in neither the pack nor this project: 1 material"), "{o}");
    assert!(!o.contains("guid "), "{o}");
    // out of one, what is missing is not looked for in it
    let o = b.ok(&["get", &id, b.dir.join("out").to_str().unwrap(), "--for", "unity"]);
    assert!(o.contains("Menu_Button: 2 references not in the pack (DEST is in no Unity project to look in): 1 material, 1 script"), "{o}");
}

/// A material drawn by a Shader Graph, handed to Unity as it is: a project on the built-in pipeline gets a Standard
/// material of what its inputs say, under the same guid, and is told why; one with the pipeline gets it byte for byte.
#[test]
fn a_shader_graph_material_for_a_project_that_cannot_draw_it_is_made_standard() {
    let b = Box_::new("graph");
    let put = |rel: &str, c: &[u8], g: &str| { b.put(&format!("lib/props/glow-kit/Assets/{rel}"), c); b.put(&format!("lib/props/glow-kit/Assets/{rel}.meta"), format!("fileFormatVersion: 2\nguid: {g}\n").as_bytes()); };
    let (graph, sub, pic) = ("61".repeat(16), "62".repeat(16), "63".repeat(16));
    put("Shaders/Glow.shadergraph", format!("{{\"m_SGVersion\": 3, \"m_SubGraph\": {{\"guid\": \"{sub}\"}}}}").as_bytes(), &graph);
    put("Art/Crystal.png", &fixture::png(8, 8, |_, _| [90, 200, 250, 255]), &pic);
    let mat = format!("%YAML 1.1\n--- !u!21 &2100000\nMaterial:\n  m_Name: Crystal\n  m_Shader: {{fileID: -6465566751694194690, guid: {graph}, type: 3}}\n  m_SavedProperties:\n    m_TexEnvs:\n    - _BaseMap:\n        m_Texture: {{fileID: 2800000, guid: {pic}, type: 3}}\n        m_Scale: {{x: 1, y: 1}}\n        m_Offset: {{x: 0, y: 0}}\n    m_Floats:\n    - _Smoothness: 0.7\n    m_Colors:\n    - _BaseColor: {{r: 0.5, g: 0.8, b: 1, a: 1}}\n");
    put("Materials/Crystal.mat", mat.as_bytes(), &"64".repeat(16));
    b.ok(&["add", b.dir.join("lib").to_str().unwrap()]);
    b.ok(&["index"]);
    let id = b.ok(&["find", "crystal", "-k", "material"]).lines().nth(1).unwrap()[..8].to_string();
    let lib = b.dir.join("lib/props/glow-kit/Assets/Materials/Crystal.mat");
    // a project on the built-in pipeline
    b.put("built/Assets/.keep", b"");
    b.put("built/ProjectSettings/GraphicsSettings.asset", b"GraphicsSettings:\n  m_CustomRenderPipeline: {fileID: 0}\n");
    b.put("built/Packages/manifest.json", b"{\"dependencies\": {\"com.unity.ugui\": \"2.0.0\"}}\n");
    let o = b.ok(&["get", &id, b.dir.join("built/Assets/got").to_str().unwrap(), "--for", "unity"]);
    let got = b.dir.join("built/Assets/got/Materials/Crystal.mat");
    let t = std::fs::read_to_string(&got).unwrap_or_else(|e| panic!("{e}: {o}"));
    assert!(t.contains("m_Shader: {fileID: 46, guid: 0000000000000000f000000000000000, type: 0}") && t.contains(&format!("guid: {pic}")) && t.contains("_Glossiness: 0.7"), "{t}");
    assert_eq!(std::fs::read(got.with_extension("mat.meta")).unwrap(), std::fs::read(lib.with_extension("mat.meta")).unwrap(), "the same guid");
    assert!(!b.dir.join("built/Assets/got/Shaders").exists(), "the graph it cannot draw is not brought");
    assert!(o.contains("approximated: Crystal: Crystal.mat: its shader needs Shader Graph and a scriptable render pipeline, and this project has neither Shader Graph nor a scriptable render pipeline; made a Standard material"), "{o}");
    assert!(!o.contains("reference"), "the graph's subgraph is not looked for: {o}");
    // a project with the pipeline gets it as it is
    b.put("urp/Assets/.keep", b"");
    b.put("urp/ProjectSettings/GraphicsSettings.asset", b"GraphicsSettings:\n  m_CustomRenderPipeline: {fileID: 11400000, guid: 4b83569d67af61e458304325a23e5dfd, type: 2}\n");
    b.put("urp/Packages/manifest.json", b"{\"dependencies\": {\"com.unity.render-pipelines.universal\": \"17.0.3\"}}\n");
    let o = b.ok(&["get", &id, b.dir.join("urp/Assets/got").to_str().unwrap(), "--for", "unity"]);
    assert_eq!(std::fs::read(b.dir.join("urp/Assets/got/Materials/Crystal.mat")).unwrap(), std::fs::read(&lib).unwrap(), "{o}");
    assert!(b.dir.join("urp/Assets/got/Shaders/Glow.shadergraph").is_file() && !o.contains("error shader"), "{o}");
    // and one out of any project is told what it needs
    let o = b.ok(&["get", &id, b.dir.join("loose").to_str().unwrap(), "--for", "unity"]);
    assert!(o.contains("Crystal: Crystal.mat: its shader needs Shader Graph and a scriptable render pipeline; in a project without them it shows the error shader"), "{o}");
}
#[test]
fn a_sheet_drawn_again_is_kept_and_the_same_until_a_file_changes() {
    let b = Box_::new("kepttiles");
    let red = fixture::png(300, 300, |x, _| [200, (x % 7) as u8 * 30, 20, 255]);
    b.put("lib/pot-pack/Models/Pot.fbx", &fixture::skinned("Skin.png"));
    b.put("lib/pot-pack/Textures/Skin.png", &red);
    b.ok(&["add", b.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
    b.ok(&["index"]);
    let id = b.id("pot");
    let sheet = |n: &str| { b.ok(&["sheet", &id, "-o", &format!("../{n}.png")]); std::fs::read(b.dir.join(format!("{n}.png"))).unwrap() };
    let first = sheet("a");
    let kept = |d: &str| std::fs::read_dir(b.dir.join("home/cache").join(d)).map(|r| r.flatten().map(|e| e.path()).collect::<Vec<_>>()).unwrap_or_default();
    assert_eq!((kept("tiles").len(), kept("pictures").len()), (1, 1));
    // drawn from what was kept, to the byte
    assert_eq!(sheet("b"), first);
    // what was kept is what is shown: a tile changed there shows
    let tile = &kept("tiles")[0];
    let mut t = b"afk tile\n".to_vec();
    t.extend(2u32.to_le_bytes());
    t.extend(b"ok");
    t.extend(fixture::png(320, 320, |_, _| [0, 0, 255, 255]));
    std::fs::write(tile, &t).unwrap();
    assert_ne!(sheet("c"), first);
    // so is a small picture, once the tile is gone
    std::fs::remove_file(tile).unwrap();
    std::fs::write(&kept("pictures")[0], fixture::png(4, 4, |_, _| [0, 255, 0, 255])).unwrap();
    assert_ne!(sheet("d"), first);
    // a picture of its pack with another time is read again, and so is the tile
    let f = std::fs::File::options().write(true).open(b.dir.join("lib/pot-pack/Textures/Skin.png")).unwrap();
    f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(60)).unwrap();
    drop(f);
    assert_eq!(sheet("e"), first);
    assert_eq!(kept("tiles").len(), 2);
}
