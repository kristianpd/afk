//! `afk serve` on a small library written by the test, spoken to over a raw socket as any caller could.
mod fixture;
use std::io::{BufRead, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

struct Lib { dir: PathBuf }
impl Drop for Lib { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }
impl Lib {
    fn new(name: &str) -> Lib {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let dir = std::env::temp_dir().canonicalize().unwrap().join(format!("afk-serve-{name}-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("tmp")).unwrap();
        let l = Lib { dir };
        let put = |rel: &str, b: &[u8]| { let p = l.dir.join(rel); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, b).unwrap(); };
        let cube = |h| fixture::cube(50.0, h, 100.0, 1.0, true, true);
        for (p, h) in [("SM_Bld_GuardTower_01", 900.0), ("SM_Bld_GuardTower_02", 800.0), ("SM_Prop_Crate_01", 100.0)] { put(&format!("lib/models/fort-pack/FBX/{p}.fbx"), &cube(h)); }
        put("lib/audio/noise-pack/rifle_shot_far.wav", &fixture::wav_bytes(1500));
        l.ok(&["add", l.dir.join("lib").to_str().unwrap(), "--name", "lib"]);
        l.ok(&["index"]);
        l
    }
    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_afk"));
        c.args(args).env("AFK_HOME", self.dir.join("home")).env("TMPDIR", self.dir.join("tmp")).current_dir(&self.dir);
        c
    }
    fn ok(&self, args: &[&str]) -> String {
        let o = self.cmd(args).output().unwrap();
        assert!(o.status.success(), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).into_owned()
    }
    fn token(&self, name: &str, can: &str) -> String { self.ok(&["token", "new", name, "--can", can]).lines().next().unwrap().to_string() }
    fn id(&self, q: &str) -> String { self.ok(&["find", q]).lines().nth(1).unwrap()[..8].to_string() }
    fn serve(&self, extra: &[&str]) -> Server {
        let mut args = vec!["serve", "--port", "0"];
        args.extend_from_slice(extra);
        let mut c = self.cmd(&args).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let mut line = String::new();
        std::io::BufReader::new(c.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let at = line.trim().rsplit("http://").next().unwrap().to_string();
        assert!(line.starts_with("afk serve: listening on http://127.0.0.1:"), "{line}");
        Server { child: c, at }
    }
}
struct Server { child: Child, at: String }
impl Drop for Server { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }
struct Got { status: u16, head: String, body: Vec<u8> }
impl Got { fn text(&self) -> String { String::from_utf8_lossy(&self.body).into_owned() } fn has(&self, h: &str) -> bool { self.head.to_ascii_lowercase().contains(&h.to_ascii_lowercase()) } }
impl Server {
    /// Bytes as they are, and what came back.
    fn raw(&self, req: &[u8]) -> Got {
        let mut s = TcpStream::connect(&self.at).unwrap();
        let _ = s.write_all(req);
        let mut b = Vec::new();
        let _ = s.read_to_end(&mut b);
        let end = b.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(b.len());
        let head = String::from_utf8_lossy(&b[..end]).into_owned();
        let status = head.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
        Got { status, head, body: b.get(end + 4..).unwrap_or(&[]).to_vec() }
    }
    fn ask(&self, method: &str, path: &str, headers: &[&str], body: &str) -> Got {
        let mut r = format!("{method} {path} HTTP/1.1\r\nHost: {}\r\n", self.at);
        for h in headers { r.push_str(h); r.push_str("\r\n"); }
        if !body.is_empty() { r.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n", body.len())); }
        r.push_str("\r\n");
        r.push_str(body);
        self.raw(r.as_bytes())
    }
}
fn bearer(t: &str) -> String { format!("Authorization: Bearer {t}") }

#[test]
fn a_key_is_needed_and_checked_whole() {
    let l = Lib::new("keys");
    let look = l.token("mac", "look");
    let s = l.serve(&[]);
    assert_eq!(s.ask("GET", "/api/v1/me", &[], "").status, 401);
    assert_eq!(s.ask("GET", "/api/v1/me", &[&bearer(&look[..look.len() - 1])], "").status, 401, "a token cut short is no token");
    assert_eq!(s.ask("GET", "/api/v1/me", &[&format!("Authorization: Basic {look}")], "").status, 401);
    let me = s.ask("GET", "/api/v1/me", &[&bearer(&look)], "");
    assert_eq!(me.status, 200, "{}", me.text());
    assert!(me.text().contains("\"who\":\"mac\"") && me.text().contains("\"can\":[\"look\"]"), "{}", me.text());
    // one that may only look may not change, get or run
    let id = l.id("crate");
    let put = s.ask("PUT", &format!("/api/v1/things/{id}/tags"), &[&bearer(&look)], "{\"tags\":[\"x\"]}");
    assert_eq!(put.status, 403);
    assert!(put.text().contains("\"needs\":\"note\""), "{}", put.text());
    assert_eq!(s.ask("POST", "/api/v1/get", &[&bearer(&look)], &format!("{{\"ids\":[\"{id}\"]}}")).status, 403);
    assert_eq!(s.ask("GET", "/api/v1/tokens", &[&bearer(&look)], "").status, 403);
    // a token made while it runs is known at once; one dropped is gone at once
    let more = l.token("pc", "look,run");
    assert!(s.ask("GET", "/api/v1/tokens", &[&bearer(&more)], "").text().contains("\"name\":\"mac\""));
    let list = l.ok(&["token", "list"]);
    assert!(list.contains("mac\tlook") && !list.contains(&look[4..]), "{list}");
    let file = std::fs::read_to_string(l.dir.join("home/serve/tokens.tsv")).unwrap();
    assert!(!file.contains(&look[4..]) && !file.contains(&more[4..]), "only hashes are kept");
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; assert_eq!(std::fs::metadata(l.dir.join("home/serve/tokens.tsv")).unwrap().permissions().mode() & 0o777, 0o600); }
    l.ok(&["token", "drop", "mac"]);
    assert_eq!(s.ask("GET", "/api/v1/me", &[&bearer(&look)], "").status, 401);
}

#[test]
fn requests_are_read_within_limits() {
    let l = Lib::new("limits");
    let t = l.token("mac", "look");
    std::fs::create_dir_all(l.dir.join("web/a")).unwrap();
    std::fs::write(l.dir.join("web/index.html"), "<p>afk</p>").unwrap();
    std::fs::write(l.dir.join("secret.txt"), "not for you").unwrap();
    let s = l.serve(&["--web", l.dir.join("web").to_str().unwrap()]);
    let h = &s.at;
    assert_eq!(s.raw(format!("GET /api/v1/me HTTP/1.1\r\nHost: {h}\r\nContent-Length: 0\r\nContent-Length: 5\r\n\r\n").as_bytes()).status, 400, "Content-Length twice");
    assert_eq!(s.raw(format!("POST /api/v1/run HTTP/1.1\r\nHost: {h}\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n").as_bytes()).status, 400, "no chunks");
    assert_eq!(s.raw(format!("POST /api/v1/run HTTP/1.1\r\nHost: {h}\r\nContent-Length: 99999999\r\n\r\n").as_bytes()).status, 413);
    assert_eq!(s.raw(format!("GET / HTTP/1.1\r\nHost: {h}\r\nX: {}\r\n\r\n", "a".repeat(20000)).as_bytes()).status, 431);
    assert_eq!(s.raw(b"GET /\r\n\r\n").status, 400);
    assert_eq!(s.raw(b"get / HTTP/1.1\r\n\r\n").status, 400);
    assert_eq!(s.raw(format!("GET http://x/ HTTP/1.1\r\nHost: {h}\r\n\r\n").as_bytes()).status, 400);
    // a body must say it is JSON: a form from another site is not one
    let form = s.raw(format!("POST /api/v1/run HTTP/1.1\r\nHost: {h}\r\n{}\r\nContent-Type: text/plain\r\nContent-Length: 16\r\n\r\n{{\"argv\":[\"version\"]}}", bearer(&t)).as_bytes());
    assert_eq!(form.status, 400, "{}", form.text());
    // the pages' folder and nothing above it
    let page = s.ask("GET", "/", &[], "");
    assert_eq!(page.status, 200);
    assert!(page.text().contains("afk") && page.has("Content-Security-Policy: default-src 'self'") && page.has("X-Content-Type-Options: nosniff"));
    for p in ["/../secret.txt", "/%2e%2e/secret.txt", "/a/..%2f..%2fsecret.txt", "/.%2e/secret.txt", "/a/%2e%2e/%2e%2e/secret.txt", "/%00", "/a\\..\\..\\secret.txt"] {
        let g = s.ask("GET", p, &[], "");
        assert!(!g.text().contains("not for you") && g.status != 200, "{p}: {}", g.status);
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(l.dir.join("secret.txt"), l.dir.join("web/a/out.txt")).unwrap();
        assert_eq!(s.ask("GET", "/a/out.txt", &[], "").status, 404, "a link out of the pages' folder");
    }
    assert_eq!(s.ask("POST", "/", &[], "").status, 405);
    // a name the server is not asked by is a page of another site that took over a name (DNS rebinding)
    assert_eq!(s.raw(format!("GET /api/v1/me HTTP/1.1\r\nHost: evil.example:1\r\n{}\r\n\r\n", bearer(&t)).as_bytes()).status, 421);
    assert_eq!(s.raw(format!("GET /api/v1/me HTTP/1.1\r\nHost: localhost\r\n{}\r\n\r\n", bearer(&t)).as_bytes()).status, 200);
    // callers that say nothing hold a few places of their address's, not the server
    let quiet: Vec<TcpStream> = (0..16).map(|_| TcpStream::connect(&s.at).unwrap()).collect();
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(s.ask("GET", "/api/v1/me", &[&bearer(&t)], "").status, 429, "sixteen from one address at most: a browser holds six and a few it opened ahead");
    drop(quiet);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(s.ask("GET", "/api/v1/me", &[&bearer(&t)], "").status, 200);
}

#[test]
fn a_browser_session_comes_from_the_same_address() {
    let l = Lib::new("session");
    let t = l.token("mac", "look,note");
    let s = l.serve(&[]);
    let body = format!("{{\"token\":\"{t}\"}}");
    assert_eq!(s.ask("POST", "/api/v1/session", &["Origin: http://evil.example"], &body).status, 403);
    assert_eq!(s.ask("POST", "/api/v1/session", &[], "{\"token\":\"afk_00\"}").status, 401);
    let g = s.ask("POST", "/api/v1/session", &[&format!("Origin: http://{}", s.at)], &body);
    assert_eq!(g.status, 204, "{}", g.text());
    let set = g.head.lines().find(|l| l.to_ascii_lowercase().starts_with("set-cookie:")).unwrap().to_string();
    assert!(set.contains("HttpOnly") && set.contains("SameSite=Strict"), "{set}");
    let sid = set.split("afk=").nth(1).unwrap().split(';').next().unwrap().to_string();
    let c = format!("Cookie: afk={sid}");
    assert!(s.ask("GET", "/api/v1/me", &[&c], "").text().contains("\"who\":\"mac\""));
    assert_eq!(s.ask("GET", "/api/v1/me", &[&c, "Origin: http://evil.example"], "").status, 403, "a page of another site");
    let id = l.id("crate");
    let path = format!("/api/v1/things/{id}/tags");
    assert_eq!(s.ask("PUT", &path, &[&c], "{\"tags\":[\"box\"]}").status, 403, "a change by cookie says it is afk's own page");
    let put = s.ask("PUT", &path, &[&c, "X-Afk: 1"], "{\"tags\":[\"box\"]}");
    assert_eq!(put.status, 200, "{}", put.text());
    assert!(!std::fs::read_to_string(l.dir.join("home/serve/sessions.tsv")).unwrap().contains(&sid), "a session is kept as a hash");
    assert_eq!(s.ask("DELETE", "/api/v1/session", &[&c, "X-Afk: 1"], "").status, 204);
    assert_eq!(s.ask("GET", "/api/v1/me", &[&c], "").status, 401);
}

#[test]
fn routes_answer_as_the_doc_says() {
    let l = Lib::new("routes");
    let t = l.token("mac", "look,get,note,run");
    let s = l.serve(&[]);
    let a = bearer(&t);
    let get = |p: &str| s.ask("GET", p, &[&a], "");
    let f = get("/api/v1/find?q=guard+tower,crate");
    assert_eq!(f.status, 200, "{}", f.text());
    assert!(f.text().contains("\"question\":\"guard tower\"") && f.text().contains("SM_Bld_GuardTower_01") && f.text().contains("SM_Prop_Crate_01"), "{}", f.text());
    let none = get("/api/v1/find?q=zebra+saddle").text();
    assert!(none.contains("no good match"), "{none}");
    let id = l.id("crate");
    let th = get(&format!("/api/v1/things/{id}"));
    assert_eq!(th.status, 200, "{}", th.text());
    // what is said of a file starts at the library's top folder and never above it
    assert!(th.text().contains("\"paths\":[\"lib/models/fort-pack/FBX/SM_Prop_Crate_01.fbx\"") && !th.text().contains(l.dir.to_str().unwrap()), "{}", th.text());
    for bad in ["../../etc", "0000000g", "%2e%2e", "ffffffff"] { assert!(matches!(get(&format!("/api/v1/things/{bad}")).status, 400 | 404), "{bad}"); }
    let p = get(&format!("/api/v1/things/{id}/picture?side=64"));
    assert_eq!(p.status, 200, "{}", p.text());
    assert!(p.body.starts_with(b"\x89PNG") && p.has("Content-Type: image/png"));
    let etag = p.head.lines().find(|l| l.to_ascii_lowercase().starts_with("etag:")).unwrap()[5..].trim().to_string();
    assert_eq!(s.ask("GET", &format!("/api/v1/things/{id}/picture?side=64"), &[&a, &format!("If-None-Match: {etag}")], "").status, 304);
    let on = get(&format!("/api/v1/things/{id}/picture?on=/etc/passwd"));
    assert!(on.status == 400 && on.text().contains("on: dark"), "a background is a word, never a file: {}", on.text());
    let snd = l.id("rifle shot");
    let w = get(&format!("/api/v1/things/{snd}/sound"));
    assert!(w.status == 200 && w.body.starts_with(b"RIFF"), "{}", w.status);
    assert_eq!(get(&format!("/api/v1/things/{id}/sound")).status, 404);
    // notes: a tag, a name of one's own, and hiding
    let put = s.ask("PUT", &format!("/api/v1/things/{id}/tags"), &[&a], "{\"tags\":[\"loot box\",\"loot box\"]}");
    assert!(put.text().contains("\"mine\":[\"loot box\"]"), "{}", put.text());
    assert_eq!(s.ask("PUT", &format!("/api/v1/things/{id}/tags"), &[&a], "{\"tags\":[\"a\tb\"]} x").status, 400, "one JSON value");
    assert!(s.ask("PUT", &format!("/api/v1/things/{id}/hidden"), &[&a], "{\"hidden\":true}").status == 200);
    assert!(!get("/api/v1/find?q=crate").text().contains(&format!("\"id\":\"{id}\"")), "a hidden thing is out of every search");
    s.ask("PUT", &format!("/api/v1/things/{id}/hidden"), &[&a], "{\"hidden\":false}");
    // a sheet, drawn for this caller and handed over as a picture
    let sh = get(&format!("/api/v1/sheet?ids={id}&cell=64"));
    assert!(sh.status == 200 && sh.body.starts_with(b"\x89PNG"), "{}", sh.text());
    assert_eq!(get("/api/v1/sheet?ids=../x").status, 400);
    // run: reading commands only, and a sheet by address
    let run = |argv: &str| s.ask("POST", "/api/v1/run", &[&a], &format!("{{\"argv\":{argv}}}"));
    let r = run("[\"find\",\"guard tower\",\"--sheet\"]");
    assert_eq!(r.status, 200, "{}", r.text());
    assert!(r.text().contains("SM_Bld_GuardTower_01") && r.text().contains("sheet: /api/v1/sheets/afk-sheet-"), "{}", r.text());
    let at = r.text().split("/api/v1/sheets/").nth(1).unwrap()[..46].to_string();
    assert!(get(&format!("/api/v1/sheets/{at}")).body.starts_with(b"\x89PNG"), "{at}");
    assert_eq!(get("/api/v1/sheets/..%2findex.bin").status, 404);
    for argv in ["[\"get\",\"x\",\"/tmp\"]", "[\"index\"]", "[\"add\",\"/\"]", "[\"find\",\"x\",\"-o\",\"/tmp/a\"]", "[\"sheet\",\"x\",\"--on\",\"/etc/passwd\"]", "[\"label\",\"x\"]", "[\"reject\",\"x\"]", "[\"describe\",\"add\",\"x.tsv\"]"] {
        assert_eq!(run(argv).status, 400, "{argv}: {}", run(argv).text());
    }
    assert_eq!(run("[\"find\",\"crate\",\"-n\",\"18446744073709551615\"]").status, 400, "a count past what the routes allow");
    // the server's own folders are never said
    std::fs::remove_file(l.dir.join("lib/models/fort-pack/FBX/SM_Bld_GuardTower_02.fbx")).unwrap();
    let tsv = std::fs::read_to_string(l.dir.join("home/index.tsv")).unwrap();
    let gone = tsv.lines().find(|x| x.contains("\tSM_Bld_GuardTower_02\t")).unwrap()[..8].to_string();
    for t in [run(&format!("[\"collider\",\"{gone}\"]")), s.ask("POST", "/api/v1/get", &[&a], &format!("{{\"ids\":[\"{gone}\"]}}"))] {
        assert!(t.text().contains("GuardTower_02") && !t.text().contains(l.dir.to_str().unwrap()), "{}", t.text());
    }
    // get: the files as a tar, written nowhere but a folder of the server's own that is gone after
    let tar = s.ask("POST", "/api/v1/get", &[&a], &format!("{{\"ids\":[\"{id}\"]}}"));
    assert_eq!(tar.status, 200, "{}", tar.text());
    assert!(tar.has("Content-Type: application/x-tar") && tar.body.len() % 512 == 0 && String::from_utf8_lossy(&tar.body).contains("SM_Prop_Crate_01.fbx\0"), "{}", tar.text());
    assert_eq!(std::fs::read_dir(l.dir.join("home/serve/get")).map(|d| d.count()).unwrap_or(0), 0);
    assert_eq!(s.ask("POST", "/api/v1/get", &[&a], "{\"ids\":[\"../../x\"]}").status, 400);
    // the rest
    assert!(get("/api/v1/packs").text().contains("\"pack\":\"fort-pack\""));
    let pk = get("/api/v1/packs/fort-pack");
    assert!(pk.status == 200 && pk.text().contains("SM_Prop_Crate_01"), "{}", pk.text());
    assert_eq!(get("/api/v1/packs/..").status, 404);
    assert_eq!(get("/api/v1/theme?q=fort").status, 200);
    assert!(get("/api/v1/status").text().contains("\"name\":\"lib\""), "{}", get("/api/v1/status").text());
    assert!(get(&format!("/api/v1/things/{id}/like")).status == 200);
    assert_eq!(get("/api/v1/nothing").status, 404);
    assert_eq!(s.ask("DELETE", "/api/v1/find", &[&a], "").status, 405);
}

#[test]
fn sets_tags_and_hiding_work_from_the_command_line_and_the_server_alike() {
    let l = Lib::new("sets");
    let crate_id = l.id("crate");
    let tower = l.id("guard tower");
    // a picture must have been on a sheet before it is picked
    l.ok(&["sheet", &crate_id, &tower]);
    let o = l.cmd(&["pick", &format!("box={crate_id}"), &format!("lookout={tower}"), "fire=none", "--save", "camp"]).output().unwrap();
    assert!(o.status.success() && String::from_utf8_lossy(&o.stderr).contains("saved in set camp"), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(l.ok(&["set"]).contains("camp\t3 roles, 2 filled\tby here"));
    let dest = l.dir.join("dest");
    l.ok(&["get", "--set", "camp", dest.to_str().unwrap()]);
    let got: Vec<String> = std::fs::read_dir(&dest).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert!(got.iter().any(|f| f.starts_with("SM_Prop_Crate_01")) && got.iter().any(|f| f.starts_with("SM_Bld_GuardTower_01")), "every thing of the set: {got:?}");
    let s = l.ok(&["set", "camp", "fire=", &format!("box={tower}")]);
    assert!(s.contains(&format!("box\t{tower}\tmodel\tfort-pack\tSM_Bld_GuardTower")) && !s.contains("fire"), "{s}");
    assert!(l.cmd(&["pick", "x", "--save", "../up"]).output().unwrap().status.code() != Some(0));
    // the server reads and changes the same sets
    let t = l.token("pc", "look,note");
    let sv = l.serve(&[]);
    let a = bearer(&t);
    let g = sv.ask("GET", "/api/v1/sets/camp", &[&a], "");
    assert!(g.status == 200 && g.text().contains("\"role\":\"lookout\""), "{}", g.text());
    let put = sv.ask("PUT", "/api/v1/sets/camp/roles/fire%20pit", &[&a], &format!("{{\"id\":\"{crate_id}\",\"note\":\"by the gate\"}}"));
    assert!(put.status == 200 && put.text().contains("\"by\":\"pc\"") && put.text().contains("by the gate"), "{}", put.text());
    assert!(l.ok(&["set", "camp"]).contains(&format!("fire pit\t{crate_id}")));
    assert!(matches!(sv.ask("PUT", "/api/v1/sets/camp/roles/a%2Fb", &[&a], "{\"none\":true}").status, 400 | 404));
    assert!(!std::fs::read_to_string(l.dir.join("home/serve/sets.tsv")).unwrap().contains("a/b"));
    assert!(matches!(sv.ask("PUT", "/api/v1/sets/..%2Fx/roles/a", &[&a], "{\"none\":true}").status, 400 | 404));
    // a name of one's own is searched as a name is, on the command line too; what is hidden is found by neither
    sv.ask("PUT", &format!("/api/v1/things/{crate_id}/called"), &[&a], "{\"name\":\"treasure chest\"}");
    assert!(l.ok(&["find", "treasure chest"]).contains(&crate_id), "{}", l.ok(&["find", "treasure chest"]));
    sv.ask("PUT", &format!("/api/v1/things/{tower}/tags"), &[&a], "{\"tags\":[\"lighthouse\"]}");
    assert!(sv.ask("GET", "/api/v1/find?q=lighthouse", &[&a], "").text().contains(&format!("\"match\":[{{\"id\":\"{tower}\"")));
    sv.ask("PUT", &format!("/api/v1/things/{crate_id}/hidden"), &[&a], "{\"hidden\":true}");
    let said = |q: &str| String::from_utf8_lossy(&l.cmd(&["find", q]).output().unwrap().stdout).into_owned();
    assert!(!said("crate").contains(&crate_id) && !said("treasure chest").contains(&crate_id));
    assert!(l.ok(&["show", &crate_id]).contains("SM_Prop_Crate_01"), "a hidden thing is still there by its id");
    // pick --save through run needs note
    let look = l.token("ro", "look");
    let r = sv.ask("POST", "/api/v1/run", &[&bearer(&look)], &format!("{{\"argv\":[\"pick\",\"a={tower}\",\"--save\",\"camp\"]}}"));
    assert_eq!(r.status, 403, "{}", r.text());
}

#[test]
fn a_scene_is_drafted_from_the_packs_that_make_it_up() {
    let l = Lib::new("scene");
    let put = |rel: &str, b: &[u8]| { let p = l.dir.join(rel); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, b).unwrap(); };
    let cube = |h| fixture::cube(50.0, h, 100.0, 1.0, true, true);
    for (p, h) in [("SM_Prop_Camp_Fire_01", 60.0), ("SM_Prop_Camp_Tent_01", 300.0), ("SM_Prop_Camp_Tent_02", 320.0), ("CampCharacters", 180.0), ("SM_Prop_Knight_Statue_01", 400.0)] { put(&format!("lib/models/camp-pack/FBX/{p}.fbx"), &cube(h)); }
    put("lib/audio/noise-pack/camp_night_ambience_loop.wav", &fixture::wav_bytes(3000));
    put("lib/audio/noise-pack/happy_music_loop.wav", &fixture::wav_bytes(30000));
    l.ok(&["index"]);
    let t = l.token("pc", "look,note");
    let sv = l.serve(&[]);
    let a = bearer(&t);
    let g = sv.ask("GET", "/api/v1/scene?q=guard%20tower%20camp%20at%20night&n=8", &[&a], "");
    let s = g.text();
    assert_eq!(g.status, 200, "{s}");
    // two packs, each bringing what the other lacks
    assert!(s.contains("{\"pack\":\"fort-pack\",\"words\":[\"guard\",\"tower\"]}") && s.contains("{\"pack\":\"camp-pack\",\"words\":[\"camp\",\"night\"]}"), "{s}");
    assert!(s.contains("\"role\":\"fire\",\"thing\":{") && s.contains("\"role\":\"tent\",\"thing\":{"), "{s}");
    assert!(s.contains("SM_Bld_GuardTower_0"), "{s}");
    // a tent's other copy is one of its variants, not a role of its own
    assert_eq!(s.matches("\"role\":\"tent\"").count(), 1, "{s}");
    // a set of characters is no role; night is not found inside knight, and what a word names comes before
    // what only its pack has (the statue is of the camp's pack)
    assert!(!s.contains("CampCharacters") && !s.contains("\"role\":\"knight"), "{s}");
    let at = |r: &str| s.find(&format!("\"role\":\"{r}\"")).unwrap_or(usize::MAX);
    assert!(at("tent") < at("statue") && at("fire") < at("statue"), "{s}");
    // the scene's own ambience; music of none of its words is no answer
    assert!(s.contains("\"role\":\"ambience\",\"thing\":{") && s.contains("camp_night_ambience_loop"), "{s}");
    assert!(s.contains("\"role\":\"music\",\"thing\":null,\"other\":[],\"say\":\"no good match\""), "{s}");
    assert_eq!(sv.ask("GET", "/api/v1/scene?q=", &[&a], "").status, 400);
    assert_eq!(sv.ask("GET", "/api/v1/scene?q=camp&n=99", &[&a], "").status, 400);
    // the draft is kept whole with one PUT, and a second PUT replaces it
    let fire = l.id("camp fire");
    let body = format!("{{\"roles\":[{{\"role\":\"fire\",\"id\":\"{fire}\",\"note\":\"by the tents\"}},{{\"role\":\"music\",\"none\":true}}]}}");
    let p = sv.ask("PUT", "/api/v1/sets/night-camp", &[&a], &body);
    assert!(p.status == 200 && p.text().contains("by the tents") && p.text().contains("\"by\":\"pc\""), "{}", p.text());
    assert!(l.ok(&["set", "night-camp"]).contains(&format!("fire\t{fire}")));
    let p = sv.ask("PUT", "/api/v1/sets/night-camp", &[&a], "{\"roles\":[{\"role\":\"music\",\"none\":true}]}");
    assert!(p.status == 200 && !p.text().contains("\"role\":\"fire\""), "{}", p.text());
    assert!(!l.ok(&["set", "night-camp"]).contains("fire"), "a PUT of the whole set replaces it");
    assert_eq!(sv.ask("PUT", "/api/v1/sets/night-camp", &[&a], "{\"roles\":[{\"role\":\"a\",\"none\":true},{\"role\":\"a\",\"none\":true}]}").status, 400);
    assert_eq!(sv.ask("PUT", "/api/v1/sets/night-camp", &[&a], "{\"roles\":[{\"role\":\"a\",\"id\":\"ffffffff\"}]}").status, 404);
    assert_eq!(sv.ask("PUT", "/api/v1/sets/night-camp", &[&bearer(&l.token("ro", "look"))], "{\"roles\":[]}").status, 403);
}

#[test]
fn a_machine_signed_in_to_a_server_asks_it() {
    let l = Lib::new("login");
    let t = l.token("laptop", "look,get,note");
    let sv = l.serve(&[]);
    let url = format!("http://{}", sv.at);
    // the other machine: a home of its own with no index, a game folder
    let far = l.dir.join("far");
    std::fs::create_dir_all(far.join("game")).unwrap();
    std::fs::write(far.join("game/project.godot"), "[application]\n").unwrap();
    let afk = |args: &[&str], input: &str| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_afk"));
        c.args(args).env("AFK_HOME", far.join("home")).env("TMPDIR", far.join("tmp")).current_dir(far.join("game"));
        let mut p = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        p.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let o = p.wait_with_output().unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
    };
    std::fs::create_dir_all(far.join("tmp")).unwrap();
    // a wrong token, https and a path are refused, and nothing is kept
    assert_ne!(afk(&["login", &url], "afk_wrong\n").0, 0);
    assert_ne!(afk(&["login", &format!("https://{}", sv.at)], &format!("{t}\n")).0, 0);
    assert_ne!(afk(&["login", &format!("{url}/api")], &format!("{t}\n")).0, 0);
    assert!(!far.join("home/remote").exists());
    let (c, o, e) = afk(&["login", &url], &format!("{t}\n"));
    assert!(c == 0 && o.contains("as laptop (can look,get,note)") && !o.contains(&t) && !e.contains(&t), "{o}{e}");
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; assert_eq!(std::fs::metadata(far.join("home/remote")).unwrap().permissions().mode() & 0o777, 0o600); }
    assert!(afk(&["where"], "").1.contains(&format!("{url} as laptop")));
    // reading commands are the server's; the sheet is fetched here and said by its path
    let (c, o, _) = afk(&["find", "crate", "--sheet"], "");
    let crate_id = o.lines().find(|l| l.contains("SM_Prop_Crate_01")).map(|l| l[..8].to_string()).unwrap_or_else(|| panic!("{o}"));
    let sheet = o.lines().next().and_then(|l| l.strip_prefix("sheet: ")).unwrap_or_else(|| panic!("{o}")).to_string();
    assert!(c == 0 && std::fs::read(&sheet).unwrap().starts_with(b"\x89PNG") && sheet.starts_with(far.join("tmp").to_str().unwrap()), "{o}");
    let tower = afk(&["find", "guard tower"], "").1.lines().nth(1).unwrap()[..8].to_string();
    // pick says what this key has not seen, and takes it
    let (c, _, e) = afk(&["pick", &format!("lookout={tower}")], "");
    assert!(c == 0 && e.contains("not on a recent sheet"), "{e}");
    let (c, _, e) = afk(&["pick", &format!("box={crate_id}"), "--save", "far-camp"], "");
    assert!(c == 0 && e.contains("saved in set far-camp"), "{e}");
    assert!(afk(&["set"], "").1.contains("far-camp\t1 roles, 1 filled\tby laptop"));
    assert!(l.ok(&["set", "far-camp"]).contains(&crate_id), "the server's own sets");
    // the files come as a tar, unpacked under DEST alone and never over what is there
    let dest = far.join("game/assets");
    let (c, o, e) = afk(&["get", "--set", "far-camp", dest.to_str().unwrap()], "");
    assert!(c == 0 && dest.join("CREDITS.md").exists() && o.contains("copied"), "{o}{e}");
    std::fs::write(dest.join("CREDITS.md"), "mine\n").unwrap();
    let (_, o, _) = afk(&["get", &crate_id, dest.to_str().unwrap()], "");
    let credits = std::fs::read_to_string(dest.join("CREDITS.md")).unwrap();
    assert!(o.contains("already there") && credits.starts_with("mine\n") && credits.contains("- SM_Prop_Crate_01 from fort-pack"), "the credits are added to, never replaced: {o}{credits}");
    // every option of get goes to the server, and what it said of the files comes back
    let game = far.join("game/whole");
    let (c, o, e) = afk(&["get", &tower, game.to_str().unwrap(), "--for", "godot", "--collider", "--fit", "loose", "--real-size", "--credits", far.join("game/THANKS.md").to_str().unwrap()], "");
    assert!(c == 0 && game.join("SM_Bld_GuardTower_01_body.tscn").is_file() && o.contains("fitted") && o.contains("carried over") && !o.contains("DEST/") && !o.contains(l.dir.join("home").to_str().unwrap()), "{o}{e}");
    assert!(std::fs::read_to_string(far.join("game/THANKS.md")).unwrap().contains("SM_Bld_GuardTower"), "--credits is this machine's file");
    assert!(!game.join(".afk/get.txt").exists() && !game.join("CREDITS.md").exists(), "the report is said, not written");
    // the manifest is this game's, its paths from here
    let m = std::fs::read_to_string(far.join("game/.afk/assets.tsv")).unwrap_or_default();
    assert!(m.contains(&format!("{tower}\tmodel\tSM_Bld_GuardTower_01\tfort-pack\tgodot\twhole\twhole/SM_Bld_GuardTower_01.fbx;")) && m.contains("\t--collider --fit=loose\t") && o.contains("manifest "), "{m}{o}");
    // nothing says the tower is off its real size, so --real-size did nothing and is not noted
    assert!(o.contains("--real-size, as neither its name nor its pack says what size it should be"), "{o}");
    let (c, o, e) = afk(&["get", "--again", game.to_str().unwrap(), "--for", "unity"], "");
    assert!(c == 0 && game.join("SM_Bld_GuardTower_01.fbx.meta").is_file() && o.contains("--collider left out"), "{o}{e}");
    let m = std::fs::read_to_string(far.join("game/.afk/assets.tsv")).unwrap();
    assert!(m.lines().count() == 5 && far.join("game/assets/SM_Prop_Crate_01.fbx.meta").is_file(), "a heading, the crate as it is and for unity, the tower for godot and unity: {m}");
    assert_ne!(afk(&["get", &crate_id, dest.to_str().unwrap(), "--kind", "model"], "").0, 0, "an option get does not take");
    assert_eq!(sv.ask("POST", "/api/v1/get", &[&bearer(&t)], &format!(r#"{{"ids":["{crate_id}"],"options":["--credits","/tmp/x"]}}"#)).status, 400, "nothing that names a file on the server");
    // a reject is the game's own, and the server is told it with every search
    let (c, o, _) = afk(&["reject", &crate_id, "--why", "look"], "");
    assert!(c == 0 && o.contains("rejected SM_Prop_Crate_01") && far.join("game/.afk/log.tsv").exists(), "{o}");
    assert!(!afk(&["find", "crate"], "").1.contains(&crate_id));
    assert!(afk(&["logout"], "").1.contains("signed out") && !far.join("home/remote").exists());
    assert!(afk(&["where"], "").1.contains("index.tsv"), "signed out, where says this machine's index");
}

#[test]
fn a_machine_signed_in_to_a_server_describes_its_library() {
    let l = Lib::new("describe");
    let t = l.token("laptop", "look,note");
    let look = l.token("viewer", "look");
    let sv = l.serve(&[]);
    let far = l.dir.join("far");
    std::fs::create_dir_all(far.join("tmp")).unwrap();
    let afk = |args: &[&str], input: &str| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_afk"));
        c.args(args).env("AFK_HOME", far.join("home")).env("TMPDIR", far.join("tmp")).current_dir(&far);
        let mut p = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        p.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let o = p.wait_with_output().unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
    };
    assert_eq!(afk(&["login", &format!("http://{}", sv.at)], &format!("{t}\n")).0, 0);
    // a search first, so the server holds its index open before any words are kept
    assert!(!afk(&["find", "crate"], "").1.contains("is:"));
    // todo is the server's, and its sheet is fetched here
    let (c, o, e) = afk(&["describe", "todo", "--by", "mine"], "");
    let sheet = o.lines().next().and_then(|l| l.strip_prefix("sheet: ")).unwrap_or_else(|| panic!("{o}{e}")).to_string();
    assert!(c == 0 && std::fs::read(&sheet).unwrap().starts_with(b"\x89PNG") && sheet.starts_with(far.join("tmp").to_str().unwrap()), "{o}{e}");
    let crate_id = o.lines().find(|l| l.contains("SM_Prop_Crate_01")).and_then(|l| l.split('\t').nth(1)).unwrap_or_else(|| panic!("{o}")).to_string();
    // add reads its words here and the server keeps them, as an add there would
    let (c, o, e) = afk(&["describe", "add", "-", "--by", "mine"], &format!("{crate_id}\twhat: wooden supply box; use: prop\nnot-an-id\twords\n"));
    assert!(c == 1 && o.contains("line 2: not-an-id: not an id") && o.contains("stored 1 by mine (1 in all), 1 bad lines skipped"), "{o}{e}");
    assert!(std::fs::read_to_string(l.dir.join("home/words/mine.tsv")).unwrap().contains("what: wooden supply box") && !far.join("home/words").exists());
    // a search on the server sees them at once, and todo no longer asks for them
    let (_, o, e) = afk(&["find", "crate"], "");
    assert!(o.contains("  is: what: wooden supply box; use: prop"), "{o}{e}");
    // --no-words searches without them there too
    assert!(afk(&["find", "supply"], "").1.contains(&crate_id));
    let (c, o, e) = afk(&["find", "supply", "--no-words"], "");
    assert!(c == 1 && !o.contains("is:") && !o.contains(&crate_id), "{o}{e}");
    assert!(!afk(&["describe", "todo", "--by", "mine"], "").1.contains(&crate_id));
    // a file is read on this machine
    std::fs::write(far.join("w.tsv"), format!("{crate_id}\twhat: old supply box; use: prop\n")).unwrap();
    let (c, o, _) = afk(&["describe", "add", far.join("w.tsv").to_str().unwrap(), "--by", "mine"], "");
    assert!(c == 0 && o == "stored 1 by mine (1 in all)\n", "{o}");
    // keeping words needs note, a describer's name is checked, and add does not run through /run
    let words = |key: &str, name: &str| sv.ask("POST", &format!("/api/v1/words/{name}"), &[&bearer(key)], &format!(r#"{{"words":"{crate_id}\twhat: box"}}"#));
    let g = words(&look, "mine");
    assert!(g.status == 403 && g.text().contains("needs note"), "{}", g.text());
    assert_eq!(words(&t, "none").status, 400);
    assert_eq!(words(&t, "a.b").status, 400);
    let g = sv.ask("POST", "/api/v1/run", &[&bearer(&t)], r#"{"argv":["describe","add","-","--by","mine"]}"#);
    assert!(g.status == 400 && g.text().contains("/api/v1/words/NAME"), "{}", g.text());
    assert_eq!(sv.ask("POST", "/api/v1/run", &[&bearer(&t)], r#"{"argv":["find","crate","--by","mine"]}"#).status, 400, "--by is describe's alone");
    assert!(!std::fs::read_to_string(l.dir.join("home/words/mine.tsv")).unwrap().contains("what: box\n"));
}

#[test]
fn what_a_server_answers_is_read_within_bounds() {
    // a server that says a body past what afk will hold is refused before anything is read into memory
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = l.local_addr().unwrap();
    std::thread::spawn(move || for s in l.incoming().flatten() {
        let mut s = s;
        let mut b = [0u8; 4096];
        let _ = s.read(&mut b);
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 99999999999\r\n\r\n{");
    });
    let home = std::env::temp_dir().join(format!("afk-far-{}", std::process::id()));
    let mut p = Command::new(env!("CARGO_BIN_EXE_afk")).args(["login", &format!("http://{at}")]).env("AFK_HOME", &home).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    p.stdin.take().unwrap().write_all(b"afk_0123456789abcdef\n").unwrap();
    let o = p.wait_with_output().unwrap();
    let e = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success() && e.contains("past 300"), "{e}");
    assert!(!home.join("remote").exists());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn agents_speak_mcp_over_http_and_standard_input() {
    let l = Lib::new("mcp");
    let t = l.token("agent", "look");
    let sv = l.serve(&[]);
    let a = bearer(&t);
    let rpc = |headers: &[&str], body: &str| sv.ask("POST", "/mcp", headers, body);
    // 2025: initialize, then tools
    let i = rpc(&[&a], r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#);
    assert!(i.status == 200 && i.text().contains("\"protocolVersion\":\"2025-06-18\"") && i.text().contains("\"instructions\":\"afk, the asset fitting kit"), "{}", i.text());
    assert_eq!(rpc(&[&a, "MCP-Protocol-Version: 2025-06-18"], r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).status, 202);
    let v = "MCP-Protocol-Version: 2025-11-25";
    let tl = rpc(&[&a, v], r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).text();
    for n in ["theme", "packs", "find", "show", "like", "sheet", "pick", "sets"] { assert!(tl.contains(&format!("\"name\":\"{n}\"")), "{n}: {tl}"); }
    assert!(!tl.contains("\"name\":\"get\""), "no tool hands out files");
    let f = rpc(&[&a, v], r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"find","arguments":{"what":"crate"}}}"#).text();
    assert!(f.contains("SM_Prop_Crate_01") && f.contains("\"type\":\"image\",\"data\":\"iVBORw0KGgo") && f.contains("\"isError\":false"), "{f}");
    let crate_id = f.split("SM_Prop_Crate_01").next().unwrap().rsplit("\\n").next().unwrap()[..8].to_string();
    let tower = l.id("guard tower");
    let p = rpc(&[&a, v], &format!(r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":"pick","arguments":{{"roles":{{"box":"{crate_id}","lookout":"{tower}"}}}}}}}}"#)).text();
    assert!(p.contains("\"isError\":false") && p.contains(&format!("not on a recent sheet: {tower}")) && p.contains("\"type\":\"image\""), "pick says what no sheet showed this key, and draws it: {p}");
    let p = rpc(&[&a, v], &format!(r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":"pick","arguments":{{"roles":{{"box":"{crate_id}"}}}}}}}}"#)).text();
    assert!(p.contains("\"isError\":false") && p.contains("\"type\":\"image\""), "a pick of what was seen, with the set's sheet: {p}");
    let bad = rpc(&[&a, v], r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"find","arguments":{"what":"--godot /etc/x"}}}"#).text();
    assert!(bad.contains("\"isError\":true") && !bad.contains("SM_"), "{bad}");
    assert!(rpc(&[&a, v], r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"get","arguments":{}}}"#).text().contains("-32602"));
    assert!(rpc(&[&a, v], r#"{"jsonrpc":"2.0","id":7,"method":"nope"}"#).text().contains("-32601"));
    // 2026: no initialize; the version, method and tool are said in headers and _meta alike
    let meta = r#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}"#;
    let n = "MCP-Protocol-Version: 2026-07-28";
    let d = rpc(&[&a, n, "Mcp-Method: server/discover"], &format!(r#"{{"jsonrpc":"2.0","id":8,"method":"server/discover","params":{{{meta}}}}}"#)).text();
    assert!(d.contains("\"supportedVersions\":[\"2025-06-18\",\"2025-11-25\",\"2026-07-28\"]") && d.contains("\"resultType\":\"complete\""), "{d}");
    let c = rpc(&[&a, n, "Mcp-Method: tools/call", "Mcp-Name: =?base64?c2hvdw==?="], &format!(r#"{{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{{"name":"show","arguments":{{"ids":["{tower}"]}},{meta}}}}}"#));
    assert!(c.status == 200 && c.text().contains("SM_Bld_GuardTower_01") && c.text().contains("\"resultType\":\"complete\""), "{}", c.text());
    let c = rpc(&[&a, n, "Mcp-Method: tools/call", "Mcp-Name: find"], &format!(r#"{{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{{"name":"show","arguments":{{"ids":["{tower}"]}},{meta}}}}}"#));
    assert!(c.status == 400 && c.text().contains("-32020"), "{}", c.text());
    let c = rpc(&[&a, n, "Mcp-Method: tools/list", "Mcp-Name: show"], &format!(r#"{{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{{"name":"show","arguments":{{"ids":["{tower}"]}},{meta}}}}}"#));
    assert!(c.status == 400 && c.text().contains("-32020"), "{}", c.text());
    assert!(rpc(&[&a, n, "Mcp-Method: tools/list"], r#"{"jsonrpc":"2.0","id":11,"method":"tools/list"}"#).text().contains("-32602"), "_meta is needed");
    let u = rpc(&[&a, "MCP-Protocol-Version: 1999-01-01"], r#"{"jsonrpc":"2.0","id":12,"method":"tools/list"}"#);
    assert!(u.status == 400 && u.text().contains("-32022") && u.text().contains("\"requested\":\"1999-01-01\""), "{}", u.text());
    // the key, the page's address and the method
    assert_eq!(rpc(&[], r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#).status, 401);
    assert_eq!(rpc(&[&bearer(&l.token("files", "get"))], r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#).status, 403, "the tools need look");
    assert_eq!(rpc(&[&a, "Origin: http://evil.example"], r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#).status, 403);
    assert_eq!(sv.ask("GET", "/mcp", &[&a], "").status, 405);
    assert_eq!(rpc(&[&a], r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#).status, 400);
    // standard input: the same tools on this machine's library, nothing on stdout but answers
    let mut p = l.cmd(&["mcp"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    p.stdin.take().unwrap().write_all(format!("{}\n{}\n\n{}\n", r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{}}}"#, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"find","arguments":{"what":"crate"}}}"#).as_bytes()).unwrap();
    let o = p.wait_with_output().unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    let lines: Vec<&str> = out.lines().collect();
    assert!(o.status.success() && lines.len() == 2 && lines[0].contains("\"id\":1,\"result\"") && lines[1].contains("SM_Prop_Crate_01") && lines[1].contains("\"type\":\"image\""), "{out}");
}

#[test]
fn the_server_writes_in_its_own_folder_alone() {
    // as on the library's machine: afk's home read only but serve/, the library read only
    use std::os::unix::fs::PermissionsExt;
    let l = Lib::new("ro");
    let t = l.token("all", "look,get,note");
    let mode = |p: &std::path::Path, m: u32| std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
    let home = l.dir.join("home");
    let lib = l.dir.join("lib");
    let dirs: Vec<PathBuf> = [home.clone(), lib.clone(), lib.join("models"), lib.join("models/fort-pack"), lib.join("models/fort-pack/FBX")].into();
    for d in &dirs { mode(d, 0o555); }
    let sv = l.serve(&[]);
    let a = bearer(&t);
    let tower = l.id("guard tower");
    let f = sv.ask("POST", "/api/v1/run", &[&a], r#"{"argv":["find","guard tower","--sheet"]}"#);
    let p = sv.ask("GET", &format!("/api/v1/things/{tower}/picture?side=128"), &[&a], "");
    let g = sv.ask("POST", "/api/v1/get", &[&a], &format!(r#"{{"ids":["{tower}"],"for":"godot"}}"#));
    let s = sv.ask("PUT", "/api/v1/sets/ro/roles/tower", &[&a], &format!(r#"{{"id":"{tower}"}}"#));
    let c = sv.ask("PUT", &format!("/api/v1/things/{tower}/tags"), &[&a], r#"{"tags":["keep"]}"#);
    for d in &dirs { mode(d, 0o755); }
    assert!(f.status == 200 && f.text().contains("\"sheets\":[\"/api/v1/sheets/"), "{}", f.text());
    assert_eq!(p.status, 200, "{}", p.text());
    assert!(g.status == 200 && g.has("application/x-tar"), "{}", g.text());
    assert_eq!(s.status, 200, "{}", s.text());
    assert_eq!(c.status, 200, "{}", c.text());
}

/// Every file under `d`, from `d`, and its bytes.
fn files(d: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn walk(base: &std::path::Path, d: &std::path::Path, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() { walk(base, &p, out); } else { out.insert(p.strip_prefix(base).unwrap().to_string_lossy().into_owned(), std::fs::read(&p).unwrap()); }
        }
    }
    let mut out = Default::default();
    walk(d, d, &mut out);
    out
}

#[test]
fn a_get_through_a_server_writes_what_a_get_here_writes() {
    let l = Lib::new("parity");
    let p = l.dir.join("lib/ui/hud-pack/Icons/ICON_Skull.png");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, fixture::png(64, 64, |x, y| if (8..56).contains(&x) && (8..56).contains(&y) { [200, 40, 40, 255] } else { [0; 4] })).unwrap();
    std::fs::write(p.with_file_name("ICON_Heart.png"), fixture::png(64, 64, |x, y| if (4..40).contains(&x) && (16..60).contains(&y) { [40, 200, 40, 255] } else { [0; 4] })).unwrap();
    std::fs::create_dir_all(l.dir.join("lib/models/hero-pack/FBX")).unwrap();
    std::fs::write(l.dir.join("lib/models/hero-pack/FBX/Hero.fbx"), fixture::skinned("Skin.png")).unwrap();
    std::fs::write(l.dir.join("lib/models/hero-pack/FBX/Skin.png"), fixture::png(16, 16, |x, _| [x as u8 * 16, 90, 60, 255])).unwrap();
    l.ok(&["index"]);
    let t = l.token("laptop", "look,get");
    let sv = l.serve(&[]);
    let ids = [l.id("guard tower"), l.ok(&["find", "skull", "-k", "ui"]).lines().nth(1).unwrap()[..8].to_string(), l.id("rifle shot")];
    let (heart, hero) = (l.ok(&["find", "heart", "-k", "ui"]).lines().nth(1).unwrap()[..8].to_string(), l.ok(&["find", "hero", "-k", "model"]).lines().nth(1).unwrap()[..8].to_string());
    let far = l.dir.join("far");
    std::fs::create_dir_all(far.join("tmp")).unwrap();
    let afk = |args: &[&str], input: &str| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_afk"));
        c.args(args).env("AFK_HOME", far.join("home")).env("TMPDIR", far.join("tmp")).current_dir(&far);
        let mut p = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        p.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let o = p.wait_with_output().unwrap();
        assert!(o.status.success(), "{args:?}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    afk(&["login", &format!("http://{}", sv.at)], &format!("{t}\n"));
    // the same get, here and through the server, into a folder deep in a project of each engine; then into the
    // same folders again, now that they hold assets: what is there shapes what is written
    for (engine, extra) in [("godot", &["--collider", "--side", "32"][..]), ("unity", &["--side", "32"][..])] {
        let games = [l.dir.join(format!("games/{engine}-here")), l.dir.join(format!("games/{engine}-far"))];
        for game in &games {
            if engine == "godot" { std::fs::create_dir_all(game).unwrap(); std::fs::write(game.join("project.godot"), "[application]\n").unwrap(); }
            else { for d in ["Assets", "ProjectSettings"] { std::fs::create_dir_all(game.join(d)).unwrap(); } }
        }
        let first = [ids[0].as_str(), ids[1].as_str(), ids[2].as_str(), hero.as_str()];
        for (round, these, force) in [(1, &first[..], false), (2, &[heart.as_str(), hero.as_str()][..], false), (3, &[heart.as_str(), hero.as_str()][..], true)] {
            if round == 2 {
                // Unity gave the game's files guids of its own, and the game keeps a sprite list of its own
                for game in &games {
                    for (k, v) in files(game) {
                        if k.ends_with(".meta") { let t = String::from_utf8(v).unwrap(); let g = t.lines().find_map(|l| l.strip_prefix("guid: ")).unwrap().to_string(); std::fs::write(game.join(&k), t.replace(&g, &g.chars().rev().collect::<String>())).unwrap(); }
                    }
                }
            }
            let (mut said, mut wrote) = (Vec::new(), Vec::new());
            for (who, game) in [("here", &games[0]), ("far", &games[1])] {
                let dest = game.join(if engine == "godot" { "assets/props" } else { "Assets/Art/Props" });
                let mut args = vec!["get"];
                args.extend(these.iter());
                args.extend([dest.to_str().unwrap(), "--for", engine]);
                args.extend_from_slice(extra);
                if force { args.push("--force"); }
                // kept as they were, the files keep the options their line has
                if round == 2 && engine == "godot" { args.extend(["--fit", "loose"]); }
                let o = if who == "here" { l.ok(&args) } else { afk(&args, "") };
                let mut lines: Vec<String> = o.replace(game.to_str().unwrap(), "GAME").lines().map(String::from).collect();
                lines.sort();
                said.push(lines);
                wrote.push(files(game));
            }
            assert_eq!(said[0], said[1], "{engine} {round}: what it says");
            assert_eq!(wrote[0].keys().collect::<Vec<_>>(), wrote[1].keys().collect::<Vec<_>>(), "{engine} {round}: the files");
            for (k, v) in &wrote[0] { assert!(wrote[1][k] == *v, "{engine} {round}: {k} differs:\n{}\n---\n{}", String::from_utf8_lossy(v), String::from_utf8_lossy(&wrote[1][k])); }
            if engine == "godot" && round == 1 {
                let body = String::from_utf8_lossy(&wrote[1]["assets/props/SM_Bld_GuardTower_01_body.tscn"]).into_owned();
                assert!(body.contains("res://assets/props/SM_Bld_GuardTower_01.fbx") && said[1].iter().any(|l| l.ends_with("place res://assets/props/SM_Bld_GuardTower_01_body.tscn")), "{body}{:?}", said[1]);
            }
            if round == 2 {
                let sprites = String::from_utf8_lossy(&wrote[1][if engine == "godot" { "assets/props/sprites.json" } else { "Assets/Art/Props/sprites.json" }]).into_owned();
                assert!(sprites.contains(&ids[1]) && sprites.contains(&heart), "{engine}: both sprites are listed: {sprites}");
            }
            if engine == "unity" && round > 1 {
                // the material wears the texture by the guid the game gave it
                let meta = String::from_utf8_lossy(&wrote[1]["Assets/Art/Props/Textures/Skin.png.meta"]).into_owned();
                let g = meta.lines().find_map(|l| l.strip_prefix("guid: ")).unwrap();
                assert!(wrote[1].iter().any(|(k, v)| k.ends_with(".mat") && String::from_utf8_lossy(v).contains(g)), "{engine} {round}: no material wears {g}");
            }
        }
    }
    // a get that fails part way, here and there alike: what was written comes, is noted and credited, and the failure is said
    std::fs::remove_file(l.dir.join("lib/audio/noise-pack/rifle_shot_far.wav")).unwrap();
    let mut wrote = Vec::new();
    for (who, home) in [("here", l.dir.join("home")), ("far", far.join("home"))] {
        let game = l.dir.join(format!("games/part-{who}"));
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("project.godot"), "[application]\n").unwrap();
        let o = Command::new(env!("CARGO_BIN_EXE_afk")).args(["get", &ids[0], &ids[2], game.join("assets").to_str().unwrap(), "--for", "godot"]).env("AFK_HOME", home).current_dir(&l.dir).output().unwrap();
        let said = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
        assert!(o.status.code() == Some(2) && said.contains("not got rifle_shot_far") && said.contains("1 of 2 not got"), "{who}: {said}");
        wrote.push(files(&game));
    }
    assert!(wrote[0] == wrote[1] && wrote[1].contains_key("assets/SM_Bld_GuardTower_01.fbx") && wrote[1].contains_key(".afk/assets.tsv"), "{:?} {:?}", wrote[0].keys(), wrote[1].keys());
}

#[test]
fn a_get_through_a_server_into_a_project_root_keeps_the_project() {
    let l = Lib::new("root");
    let t = l.token("laptop", "look,get");
    let sv = l.serve(&[]);
    let crate_id = l.id("crate");
    let far = l.dir.join("far");
    std::fs::create_dir_all(far.join("tmp")).unwrap();
    let afk = |args: &[&str], input: &str| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_afk"));
        c.args(args).env("AFK_HOME", far.join("home")).env("TMPDIR", far.join("tmp")).current_dir(&far);
        let mut p = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        p.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let o = p.wait_with_output().unwrap();
        assert!(o.status.success(), "{args:?}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    afk(&["login", &format!("http://{}", sv.at)], &format!("{t}\n"));
    let game = l.dir.join("games/rooted");
    std::fs::create_dir_all(&game).unwrap();
    let settings = "config_version=5\n\n[application]\nconfig/name=\"mine\"\n";
    std::fs::write(game.join("project.godot"), settings).unwrap();
    for force in [false, true] {
        let mut args = vec!["get", &crate_id, game.to_str().unwrap(), "--for", "godot"];
        if force { args.push("--force"); }
        let o = afk(&args, "");
        assert!(!o.contains("project.godot"), "{o}");
        assert_eq!(std::fs::read_to_string(game.join("project.godot")).unwrap(), settings, "the game's settings are its own");
    }
    assert!(game.join("SM_Prop_Crate_01.fbx").is_file());
    // a file of the tar that cannot be written here: what was written before it is said, noted and credited
    std::fs::create_dir_all(l.dir.join("lib/models/hero-pack/FBX")).unwrap();
    std::fs::write(l.dir.join("lib/models/hero-pack/FBX/Hero.fbx"), fixture::skinned("Skin.png")).unwrap();
    std::fs::write(l.dir.join("lib/models/hero-pack/FBX/Skin.png"), fixture::png(16, 16, |x, _| [x as u8 * 16, 90, 60, 255])).unwrap();
    l.ok(&["index"]);
    let hero = l.ok(&["find", "hero", "-k", "model"]).lines().nth(1).unwrap()[..8].to_string();
    let dest = game.join("hero");
    std::fs::create_dir_all(dest.join("Textures")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dest.join("Textures"), std::fs::Permissions::from_mode(0o555)).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_afk")).args(["get", &hero, dest.to_str().unwrap(), "--for", "godot"]).env("AFK_HOME", far.join("home")).env("TMPDIR", far.join("tmp")).current_dir(&far).output().unwrap();
    std::fs::set_permissions(dest.join("Textures"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let said = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    let m = std::fs::read_to_string(game.join(".afk/assets.tsv")).unwrap_or_default();
    assert!(o.status.code() == Some(2) && said.contains("wrote ") && said.contains("Hero.fbx") && m.contains(&format!("{hero}\tmodel\tHero")) && !m.contains("hero/Textures/Skin.png"), "{said}{m}");
    assert!(std::fs::read_to_string(dest.join("CREDITS.md")).unwrap_or_default().contains("- Hero from hero-pack"), "{said}");
}

#[test]
fn several_gets_are_sent_at_once_and_a_ninth_waits() {
    let l = Lib::new("many");
    // a sound too large to sit in a socket's buffers: a caller that does not read holds its get open
    let big = l.dir.join("lib/audio/noise-pack/engine_hum_long.wav");
    std::fs::write(&big, fixture::wav_bytes(3_000_000)).unwrap();
    l.ok(&["index"]);
    let t = l.token("team", "look,get");
    let sv = l.serve(&[]);
    let hum = l.id("engine hum");
    let crate_ = l.id("crate");
    let req = |id: &str| { let b = format!("{{\"ids\":[\"{id}\"]}}"); format!("POST /api/v1/get HTTP/1.1\r\nHost: {}\r\n{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{b}", sv.at, bearer(&t), b.len()) };
    // eight at once: each is answered, its tar coming as the caller reads it
    let held: Vec<TcpStream> = (0..8).map(|_| {
        let mut s = TcpStream::connect(&sv.at).unwrap();
        s.write_all(req(&hum).as_bytes()).unwrap();
        let mut head = Vec::new();
        let mut b = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") { assert_eq!(s.read(&mut b).unwrap(), 1, "{}", String::from_utf8_lossy(&head)); head.push(b[0]); }
        let head = String::from_utf8_lossy(&head).into_owned();
        assert!(head.starts_with("HTTP/1.1 200") && head.contains("application/x-tar"), "{head}");
        s
    }).collect();
    // a ninth is turned away while they are sent
    let ninth = sv.ask("POST", "/api/v1/get", &[&bearer(&t)], &format!("{{\"ids\":[\"{crate_}\"]}}"));
    assert!(ninth.status == 429 && ninth.text().contains("too many gets at once"), "{} {}", ninth.status, ninth.text());
    // a machine signed in waits for a place: one is let go a moment after it asks
    let far = l.dir.join("far");
    std::fs::create_dir_all(far.join("tmp")).unwrap();
    std::fs::create_dir_all(far.join("game")).unwrap();
    let afk = |args: &[&str], input: &str| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_afk"));
        c.args(args).env("AFK_HOME", far.join("home")).env("TMPDIR", far.join("tmp")).current_dir(far.join("game"));
        let mut p = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        p.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        p
    };
    assert!(afk(&["login", &format!("http://{}", sv.at)], &format!("{t}\n")).wait().unwrap().success());
    let got = afk(&["get", &crate_, "out"], "");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    drop(held);
    let o = got.wait_with_output().unwrap();
    assert!(o.status.success() && far.join("game/out/SM_Prop_Crate_01.fbx").is_file(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(!String::from_utf8_lossy(&o.stderr).contains("429"), "a wait that ends well says nothing");
    // one read whole is the file, and every staged folder is gone once its tar has been sent or its caller has left
    let whole = sv.ask("POST", "/api/v1/get", &[&bearer(&t)], &format!("{{\"ids\":[\"{hum}\"]}}"));
    assert_eq!(whole.status, 200, "{}", whole.text());
    let len: usize = whole.head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length: ").map(|v| v.parse().unwrap())).unwrap();
    assert_eq!(whole.body.len(), len);
    let size = std::fs::metadata(&big).unwrap().len() as usize;
    assert!(whole.body.windows(4).position(|w| w == b"RIFF").is_some_and(|i| whole.body[i..i + size] == std::fs::read(&big).unwrap()[..]));
    let staged = || std::fs::read_dir(l.dir.join("home/serve/get")).map(|d| d.count()).unwrap_or(0);
    for _ in 0..50 { if staged() == 0 { break; } std::thread::sleep(std::time::Duration::from_millis(100)); }
    assert_eq!(staged(), 0);
}

#[test]
fn a_caller_turned_away_hears_why_and_a_signed_in_machine_asks_again() {
    let l = Lib::new("full");
    let t = l.token("team", "look");
    let sv = l.serve(&[]);
    // sixteen connections from this address that say nothing hold every place it has
    let idle: Vec<TcpStream> = (0..16).map(|_| TcpStream::connect(&sv.at).unwrap()).collect();
    std::thread::sleep(std::time::Duration::from_millis(200));
    // a seventeenth, with a body the server never needs, is answered 429 whole, not reset
    let body = format!("{{\"q\":\"{}\"}}", "x".repeat(200_000));
    for _ in 0..5 {
        let full = sv.ask("POST", "/api/v1/find", &[&bearer(&t)], &body);
        assert_eq!(full.status, 429, "{}", full.head);
        assert!(full.text().contains("try again"), "{}", full.text());
    }
    // a machine signed in waits for a place: the idle ones go a moment after it asks
    let far = l.dir.join("far");
    std::fs::create_dir_all(far.join("tmp")).unwrap();
    let afk = |args: &[&str], input: &str| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_afk"));
        c.args(args).env("AFK_HOME", far.join("home")).env("TMPDIR", far.join("tmp")).current_dir(&far);
        let mut p = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        p.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        p
    };
    drop(idle);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(afk(&["login", &format!("http://{}", sv.at)], &format!("{t}\n")).wait().unwrap().success());
    let idle: Vec<TcpStream> = (0..16).map(|_| TcpStream::connect(&sv.at).unwrap()).collect();
    std::thread::sleep(std::time::Duration::from_millis(200));
    let found = afk(&["find", "crate"], "");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    drop(idle);
    let o = found.wait_with_output().unwrap();
    assert!(o.status.success() && String::from_utf8_lossy(&o.stdout).contains("SM_Prop_Crate_01"), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
}
