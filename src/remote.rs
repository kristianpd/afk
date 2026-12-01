//! The command line far from the library: `afk login URL` keeps a token, and from then on the reading commands
//! and `get` are asked of that `afk serve` (docs/API.md). reject, want and log stay with the game here.
//! What comes back is untrusted: read within bounds, a tar unpacked only under DEST.
use crate::util::{json_str, Json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

/// The file in afk's home that holds where and the token, readable by its owner alone.
const FILE: &str = "remote";
/// What one answer may be: a run's text and a sheet are far less; a get is at most 256 MB and its tar's headers.
const MOST_ANSWER: usize = 300 << 20;
const MOST_HEAD: usize = 16 << 10;

pub struct Remote { pub url: String, host: String, port: u16, token: String }

/// `http://HOST[:PORT]`, nothing after but a slash: (host as the Host header says it, host to connect, port).
fn parse_url(u: &str) -> Result<(String, String, u16), String> {
    if u.starts_with("https://") { return Err("afk speaks http:// to afk serve; a sign-in proxy in front of it is not afk's to speak to".into()); }
    let rest = u.strip_prefix("http://").ok_or("the server's address: http://HOST:PORT")?.trim_end_matches('/');
    if rest.is_empty() || rest.contains(['/', '?', '#', '@', ' ']) { return Err("the server's address: http://HOST:PORT and nothing after it".into()); }
    let (name, port) = if let Some(v6) = rest.strip_prefix('[') {
        let (h, p) = v6.split_once(']').ok_or("an address in [ ] is closed with ]")?;
        (h.to_string(), p.strip_prefix(':').unwrap_or(if p.is_empty() { "80" } else { "x" }).to_string())
    } else {
        match rest.rsplit_once(':') { Some((h, p)) => (h.to_string(), p.to_string()), None => (rest.to_string(), "80".into()) }
    };
    let port: u16 = port.parse().map_err(|_| format!("{u}: the port is a number"))?;
    if name.is_empty() { return Err(format!("{u}: no host")); }
    Ok((rest.to_string(), name, port))
}

/// The server this machine is signed in to, if any.
pub fn load(home: &Path) -> Option<Remote> {
    let s = std::fs::read_to_string(home.join(FILE)).ok()?;
    let mut l = s.lines();
    let url = l.next()?.trim().to_string();
    let token = l.next()?.trim().to_string();
    let (host, name, port) = parse_url(&url).ok()?;
    (!token.is_empty()).then(|| Remote { url, host: format!("{host}\n{name}"), port, token })
}

/// What came back: the status, the content type, the body.
pub struct Answer { pub status: u16, pub kind: String, pub body: Vec<u8> }
impl Answer {
    /// What the server said went wrong, or the status alone.
    fn said(&self) -> String {
        Json::whole(&self.body).and_then(|j| j.get("error").and_then(|e| e.str()).map(String::from)).unwrap_or_else(|| format!("answered {}", self.status))
    }
}

impl Remote {
    fn names(&self) -> (&str, &str) { self.host.split_once('\n').unwrap_or((&self.host, &self.host)) }
    /// One request on its own connection, asked again while the server says it has too many at once (429).
    pub fn ask(&self, method: &str, path: &str, body: Option<&str>, wait: Duration) -> Result<Answer, String> {
        patient(|| self.once(method, path, body, wait), std::thread::sleep)
    }
    fn once(&self, method: &str, path: &str, body: Option<&str>, wait: Duration) -> Result<Answer, String> {
        let (host, name) = self.names();
        let addr = (name.trim_start_matches('[').trim_end_matches(']'), self.port);
        let addrs: Vec<_> = std::net::ToSocketAddrs::to_socket_addrs(&addr).map_err(|e| format!("{}: {e}", self.url))?.collect();
        let mut s = addrs.iter().find_map(|a| TcpStream::connect_timeout(a, Duration::from_secs(10)).ok()).ok_or_else(|| format!("{}: no answer; is afk serve running there?", self.url))?;
        let _ = s.set_read_timeout(Some(wait));
        let _ = s.set_write_timeout(Some(Duration::from_secs(30)));
        let mut r = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {}\r\nConnection: close\r\nUser-Agent: afk/{}\r\n", self.token, env!("CARGO_PKG_VERSION"));
        if let Some(b) = body { r.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{b}", b.len())); } else { r.push_str("\r\n"); }
        s.write_all(r.as_bytes()).map_err(|e| format!("{}: {e}", self.url))?;
        read_answer(&mut s).map_err(|e| format!("{}: {e}", self.url))
    }
    fn json(&self, method: &str, path: &str, body: Option<&str>) -> Result<Json, String> {
        let a = self.ask(method, path, body, Duration::from_secs(120))?;
        if a.status != 200 { return Err(format!("{}: {}", self.url, a.said())); }
        Json::whole(&a.body).ok_or_else(|| format!("{}: an answer that is not JSON", self.url))
    }
}

/// How long all the waits for a server with too many at once come to, at most.
const PATIENCE: Duration = Duration::from_secs(30);
/// `ask` asked again after a 429, waiting 0.2 s and twice as long each time (at most 5 s), until about `PATIENCE`
/// has passed in waits; then the last answer is given as it is. Nothing is said of a wait.
fn patient(mut ask: impl FnMut() -> Result<Answer, String>, mut wait: impl FnMut(Duration)) -> Result<Answer, String> {
    let (mut pause, mut waited) = (Duration::from_millis(200), Duration::ZERO);
    loop {
        let a = ask()?;
        if a.status != 429 || waited >= PATIENCE { return Ok(a); }
        let p = pause.min(PATIENCE - waited);
        wait(p);
        waited += p;
        pause = (pause * 2).min(Duration::from_secs(5));
    }
}

/// An answer read within bounds: headers of at most 16 KB, a body of the length it says and no more than 300 MB.
fn read_answer(s: &mut impl Read) -> Result<Answer, String> {
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > MOST_HEAD { return Err("headers past 16 KB".into()); }
        match s.read(&mut b) { Ok(1) => head.push(b[0]), Ok(_) => return Err("the answer ended in its headers".into()), Err(e) => return Err(e.to_string()) }
    }
    let head = String::from_utf8_lossy(&head);
    let mut lines = head.split("\r\n");
    let status: u16 = lines.next().and_then(|l| l.split(' ').nth(1)).and_then(|c| c.parse().ok()).ok_or("not an HTTP answer")?;
    let (mut len, mut kind) = (None, String::new());
    for l in lines {
        let Some((k, v)) = l.split_once(':') else { continue };
        let v = v.trim();
        if k.eq_ignore_ascii_case("content-length") { len = Some(v.parse::<usize>().map_err(|_| "a length that is not a number")?); }
        if k.eq_ignore_ascii_case("content-type") { kind = v.to_string(); }
        if k.eq_ignore_ascii_case("transfer-encoding") { return Err("an answer in chunks; afk serve sends none".into()); }
    }
    let mut body = Vec::new();
    match len {
        Some(n) if n > MOST_ANSWER => return Err(format!("an answer of {} MB, past {}", n >> 20, MOST_ANSWER >> 20)),
        Some(n) => { s.take(n as u64).read_to_end(&mut body).map_err(|e| e.to_string())?; if body.len() != n { return Err("the answer ended early".into()); } }
        None => { s.take(MOST_ANSWER as u64 + 1).read_to_end(&mut body).map_err(|e| e.to_string())?; if body.len() > MOST_ANSWER { return Err("an answer past 300 MB".into()); } }
    }
    Ok(Answer { status, kind, body })
}

/// The token, read from standard input; not echoed when it is typed.
fn read_token() -> Result<String, String> {
    use std::io::IsTerminal;
    let tty = std::io::stdin().is_terminal();
    let stty = |a: &str| { let _ = std::process::Command::new("stty").arg(a).stdin(std::process::Stdio::inherit()).status(); };
    if tty { eprint!("token (afk token new NAME on the server's machine): "); stty("-echo"); }
    let mut t = String::new();
    let r = std::io::BufRead::read_line(&mut std::io::BufReader::new(std::io::stdin().take(4096)), &mut t);
    if tty { stty("echo"); eprintln!(); }
    r.map_err(|e| e.to_string())?;
    let t = t.trim().to_string();
    if !t.starts_with("afk_") || t.len() > 200 || !t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') { return Err("a token is afk_ and letters; afk token new NAME makes one".into()); }
    Ok(t)
}

/// `afk login URL`: the token from standard input, checked against the server, kept for its owner alone.
pub fn login(home: &Path, url: &str, out: &mut String) -> Result<(), String> {
    let url = url.trim_end_matches('/').to_string();
    let (host, name, port) = parse_url(&url)?;
    let token = read_token()?;
    let r = Remote { url: url.clone(), host: format!("{host}\n{name}"), port, token };
    let me = r.json("GET", "/api/v1/me", None)?;
    std::fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let p = home.join(FILE);
    let t = home.join(format!("{FILE}.tmp{}", std::process::id()));
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let _ = std::fs::remove_file(&t);
    let mut f = o.open(&t).map_err(|e| format!("{}: {e}", t.display()))?;
    f.write_all(format!("{url}\n{}\n", r.token).as_bytes()).map_err(|e| e.to_string())?;
    drop(f);
    std::fs::rename(&t, &p).map_err(|e| e.to_string())?;
    let _ = writeln!(out, "signed in to {url} as {}{}", who(&me), "; afk logout to use this machine's library again");
    Ok(())
}
fn who(me: &Json) -> String {
    let can: Vec<&str> = me.list("can").iter().filter_map(|c| c.str()).collect();
    format!("{} (can {}), {} things", me.get("who").and_then(|w| w.str()).unwrap_or("?"), can.join(","), me.index("things").unwrap_or(0))
}
use std::fmt::Write as _;

pub fn logout(home: &Path, out: &mut String) -> Result<(), String> {
    match std::fs::remove_file(home.join(FILE)) {
        Ok(()) => { out.push_str("signed out; afk uses this machine's library\n"); Ok(()) }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => { out.push_str("not signed in to a server\n"); Ok(()) }
        Err(e) => Err(e.to_string()),
    }
}

/// `afk where`: the library afk asks.
pub fn where_(home: &Path, out: &mut String) -> Result<(), String> {
    match load(home) {
        None => { let _ = writeln!(out, "this machine's library (afk login URL asks a server's instead)"); }
        Some(r) => { let me = r.json("GET", "/api/v1/me", None)?; let _ = writeln!(out, "{} as {}", r.url, who(&me)); }
    }
    Ok(())
}

/// A reading command, run by the server as the command line would; its sheets fetched to this machine.
pub fn run(r: &Remote, argv: &[String], rejected: &[String], sheets: &Path, err: &mut String, out: &mut String) -> Result<i32, String> {
    let a: Vec<String> = argv.iter().map(|w| json_str(w)).collect();
    let rj: Vec<String> = rejected.iter().map(|w| json_str(w)).collect();
    let j = r.json("POST", "/api/v1/run", Some(&format!("{{\"argv\":[{}],\"rejected\":[{}]}}", a.join(","), rj.join(","))))?;
    let mut text = j.get("out").and_then(|x| x.str()).unwrap_or("").to_string();
    let mut said = j.get("err").and_then(|x| x.str()).unwrap_or("").to_string();
    // the sheets it names, in its list and in what it printed (pick says its sheet on stderr)
    let mut all: Vec<String> = j.list("sheets").iter().filter_map(|s| s.str().map(String::from)).collect();
    for t in [&text, &said] {
        for (i, _) in t.match_indices("/api/v1/sheets/") {
            let s: String = t[i..].chars().take_while(|c| !c.is_whitespace()).collect();
            if !all.contains(&s) { all.push(s); }
        }
    }
    for s in all.iter().take(20) {
        let Some(name) = s.strip_prefix("/api/v1/sheets/").filter(|n| n.len() < 80 && n.ends_with(".png") && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')) else { continue };
        let got = r.ask("GET", s, None, Duration::from_secs(60))?;
        if got.status != 200 || !got.body.starts_with(b"\x89PNG") { let _ = writeln!(said, "afk: {s}: {}", got.said()); continue; }
        std::fs::create_dir_all(sheets).map_err(|e| e.to_string())?;
        let p = sheets.join(name);
        std::fs::write(&p, &got.body).map_err(|e| format!("{}: {e}", p.display()))?;
        text = text.replace(s.as_str(), &p.display().to_string());
        said = said.replace(s.as_str(), &p.display().to_string());
    }
    err.push_str(&said);
    out.push_str(&text);
    Ok(j.get("code").and_then(|c| c.num()).map_or(0, |c| c as i32))
}

/// `afk describe add FILE.tsv|- --by NAME`: the words read here, kept by the server as a local add keeps them.
pub fn words(r: &Remote, by: &str, text: &str, out: &mut String) -> Result<i32, String> {
    let body = format!("{{\"words\":{}}}", json_str(text));
    if body.len() > crate::serve::http::MOST_WORDS_BODY { return Err(format!("words of {} MB; the server takes at most {} MB at once, so add them in parts", body.len() >> 20, crate::serve::http::MOST_WORDS_BODY >> 20)); }
    let j = r.json("POST", &format!("/api/v1/words/{by}"), Some(&body))?;
    out.push_str(j.get("out").and_then(|x| x.str()).unwrap_or(""));
    Ok(j.get("code").and_then(|c| c.num()).map_or(0, |c| c as i32))
}

/// What the server calls a thing, for a note of the game's own.
pub fn name_of(r: &Remote, id: &str) -> Result<String, String> {
    let j = r.json("GET", &format!("/api/v1/things/{id}"), None)?;
    Ok(j.get("name").and_then(|n| n.str()).unwrap_or("").to_string())
}

/// `afk get ID... DEST` or `--set NAME DEST`: the server's tar, unpacked under DEST alone.
/// `afk get` asked of the server: `opts` are the options that shape the files (routes::GET_OPTS), as typed. The
/// tar is unpacked under DEST; what the server said of the files is said here, and its credits are added to `credits`.
#[allow(clippy::too_many_arguments)]
pub fn get(r: &Remote, ids: &[String], set: Option<&str>, to: Option<&str>, opts: &[String], dest: &Path, force: bool, credits: (&Path, bool), out: &mut String) -> Result<i32, String> {
    let what = match set { Some(s) => format!("\"set\":{}", json_str(s)), None => format!("\"ids\":[{}]", ids.iter().map(|i| json_str(i)).collect::<Vec<_>>().join(",")) };
    let engine = to;
    let to = to.map(|t| format!(",\"for\":{}", json_str(t))).unwrap_or_default();
    let opts = if opts.is_empty() { String::new() } else { format!(",\"options\":[{}]", opts.iter().map(|o| json_str(o)).collect::<Vec<_>>().join(",")) };
    // the server writes as if its DEST sat where this one does in its project, so the paths from the project's root are these
    let project = match engine { None | Some("godot") => crate::get::place_in(dest, false).map(|p| ("godot", p)), Some("unity") => crate::get::place_in(dest, true).map(|p| ("unity", p)), _ => None };
    let place = project.map(|(e, p)| format!(",\"project\":\"{e}\",\"at\":{}", json_str(&p))).unwrap_or_default();
    let have = format!("{}{}", held(dest)?, if force { ",\"force\":true" } else { "" });
    let a = r.ask("POST", "/api/v1/get", Some(&format!("{{{what}{to}{opts}{place}{have}}}")), Duration::from_secs(600))?;
    if a.status != 200 { return Err(format!("{}: {}", r.url, a.said())); }
    if !a.kind.starts_with("application/x-tar") { return Err(format!("{}: an answer that is not a tar", r.url)); }
    std::fs::create_dir_all(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let (done, aside, broke) = crate::tar::unpack(&a.body, dest, force, MOST_ANSWER as u64, &|p| p == "CREDITS.md" || p == SPRITES || p.starts_with(".afk/"))?;
    let mut kept = 0;
    for (p, wrote) in &done {
        let _ = writeln!(out, "{} {}", if !*wrote { "already there" } else if engine.is_some() { "wrote" } else { "copied" }, p.display());
        kept += usize::from(!wrote);
    }
    // what went wrong once files were written: said at the end, after what was written is noted
    let mut wrong: Vec<String> = broke.into_iter().collect();
    // the sprite list the server made of DEST's and this get's sprites, afk's own to replace
    if let Some((_, b)) = aside.iter().find(|x| x.0 == SPRITES).filter(|_| wrong.is_empty()) {
        let p = dest.join(SPRITES);
        match crate::dest::own(dest, &p, b) { Ok(()) => { let _ = writeln!(out, "wrote {}", p.display()); } Err(e) => wrong.push(e) }
    }
    if kept > 0 { out.push_str("--force writes over what is there\n"); }
    let here = format!("{}/", dest.display().to_string().trim_end_matches('/'));
    // all of it: the tar it came in is already held, within MOST_ANSWER
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    if let Some((_, b)) = aside.iter().find(|x| x.0 == crate::serve::routes::REPORT) {
        for l in text(b).lines() { let _ = writeln!(out, "{}", l.chars().filter(|c| !c.is_control()).collect::<String>().replace("DEST/", &here)); }
    }
    // the server's manifest, its paths from DEST, made this game's
    let mut named: Vec<String> = Vec::new();
    if let Some((_, b)) = aside.iter().find(|x| x.0 == crate::manifest::FILE) {
        let root = crate::manifest::root(dest);
        let at = crate::manifest::from_root(&root, dest).unwrap_or_default();
        // a file not written here, as the unpacking stopped, is not noted, nor an asset none of whose files is here
        let short = !wrong.is_empty();
        let lines: Vec<crate::manifest::Line> = text(b).lines().filter_map(crate::manifest::Line::parse).map(|mut l| {
            l.paths = l.paths.iter().filter(|p| !p.split('/').any(|c| c == ".." || c.is_empty())).filter(|p| !short || dest.join(p).is_file()).filter_map(|p| crate::manifest::from_root(&root, &dest.join(p))).collect();
            l.dest = at.clone();
            l.date = crate::manifest::today();
            l
        }).filter(|l| !short || !l.paths.is_empty()).collect();
        named = lines.iter().map(|l| format!("- {} from ", l.name)).collect();
        // one whose files were all kept here keeps the options its line had, as a get here does
        let written: std::collections::HashSet<&Path> = done.iter().filter(|d| d.1).map(|d| d.0.as_path()).collect();
        let same: Vec<String> = text(b).lines().filter_map(crate::manifest::Line::parse).filter(|l| !l.paths.iter().any(|p| written.contains(dest.join(p).as_path()))).map(|l| l.id).collect();
        if !lines.is_empty() {
            match crate::manifest::add(&root, lines.clone(), &same) { Ok(p) => { let _ = writeln!(out, "manifest {}: {} {}", p.display(), lines.len(), if lines.len() == 1 { "line" } else { "lines" }); } Err(e) => wrong.push(e) }
        }
    }
    if let Some((_, b)) = aside.iter().find(|x| x.0 == "CREDITS.md") {
        // what is here is credited
        let here = |l: &&str| wrong.is_empty() || named.iter().any(|n| l.starts_with(n.as_str()));
        let r = text(b).lines().filter(|l| l.starts_with("- ")).filter(here).try_for_each(|l| crate::dest::add_line(credits.1.then_some(dest), credits.0, &l.chars().filter(|c| !c.is_control()).collect::<String>()));
        match r { Ok(()) => { let _ = writeln!(out, "credit {}", credits.0.display()); } Err(e) => wrong.push(format!("credits: {e}")) }
    }
    if let Some((_, b)) = aside.iter().find(|x| x.0 == crate::serve::routes::FAILED) { wrong.insert(0, text(b).chars().filter(|c| !c.is_control()).collect()); }
    if !wrong.is_empty() { return Err(format!("{}\nwhat was written is noted; running it again is safe", wrong.join("\n"))); }
    Ok(0)
}

const SPRITES: &str = "sprites.json";
/// Past this, DEST is too much to tell a server of.
const MOST_HELD: usize = (4 << 20) - (64 << 10);
/// What DEST holds, as a get through a server says it (docs/API.md), so the server's get is shaped by it as a get
/// here is: each file's path from DEST, the guid in each Unity note, and the files afk reads again (the sprite list,
/// materials). Not what is in folders whose names start with a dot, links, or the credits, which are this machine's.
fn held(dest: &Path) -> Result<String, String> {
    fn walk(base: &Path, d: &Path, out: &mut Vec<(String, std::path::PathBuf)>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') { continue; }
            let p = e.path();
            let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
            if m.is_dir() { walk(base, &p, out); continue; }
            if !m.is_file() { continue; }
            if let Ok(r) = p.strip_prefix(base) { out.push((r.to_string_lossy().replace('\\', "/"), p)); }
        }
    }
    let mut all = Vec::new();
    walk(dest, dest, &mut all);
    all.sort();
    let (mut have, mut guids, mut texts) = (Vec::new(), Vec::new(), Vec::new());
    let mut size = 0;
    for (rel, p) in all {
        if rel == "CREDITS.md" { continue; }
        let low = rel.to_ascii_lowercase();
        let small = |most: u64| std::fs::metadata(&p).is_ok_and(|m| m.len() <= most);
        if low.ends_with(".meta") && small(64 << 10) {
            let t = String::from_utf8_lossy(&std::fs::read(&p).unwrap_or_default()).into_owned();
            if let Some(g) = t.lines().find_map(|l| l.strip_prefix("guid:")).map(str::trim).filter(|g| g.len() == 32 && g.bytes().all(|b| b.is_ascii_hexdigit())) {
                size += rel.len() + 40;
                guids.push(format!("{}:{}", json_str(&rel), json_str(g)));
                continue;
            }
        }
        if rel == SPRITES || low.ends_with(".mat") || low.ends_with(".tres") {
            let t = small(256 << 10).then(|| std::fs::read(&p).ok().and_then(|b| String::from_utf8(b).ok())).flatten();
            match t {
                Some(t) => { let j = json_str(&t); size += rel.len() + j.len() + 4; texts.push(format!("{}:{j}", json_str(&rel))); continue; }
                // the list a get adds to cannot be left out of what the server is told
                None if rel == SPRITES => return Err(format!("{}: over 256 KB, or not text; afk cannot add to it", p.display())),
                None => {}
            }
        }
        size += rel.len() + 4;
        have.push(json_str(&rel));
        if size > MOST_HELD { return Err(format!("{}: too many files to tell the server of; get into a folder of their own", dest.display())); }
    }
    if size > MOST_HELD { return Err(format!("{}: too many files to tell the server of; get into a folder of their own", dest.display())); }
    Ok(format!(",\"have\":[{}],\"guids\":{{{}}},\"texts\":{{{}}}", have.join(","), guids.join(","), texts.join(",")))
}

/// The sets, read and changed on the server as `afk set` does here.
pub fn set(r: &Remote, words: &[String], out: &mut String) -> Result<i32, String> {
    let Some(name) = words.first() else {
        let j = r.json("GET", "/api/v1/sets", None)?;
        if j.list("sets").is_empty() { out.push_str("no sets; afk pick ROLE=ID... --save NAME makes one\n"); }
        for s in j.list("sets") { let _ = writeln!(out, "{}\t{} roles, {} filled\tby {}", s.get("name").and_then(|x| x.str()).unwrap_or(""), s.index("roles").unwrap_or(0), s.index("filled").unwrap_or(0), s.get("by").and_then(|x| x.str()).unwrap_or("")); }
        return Ok(0);
    };
    if !crate::notes::set_ok(name) { return Err(format!("{name}: a set's name is letters, digits, - and _, at most 60")); }
    let pct = |w: &str| w.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    let path = |role: &str| format!("/api/v1/sets/{name}/roles/{}", pct(role));
    for w in &words[1..] {
        let (role, v) = w.split_once('=').ok_or(format!("{w}: ROLE=ID, ROLE=none, or ROLE= to take it out"))?;
        if v.is_empty() { r.json("DELETE", &path(role), None)?; continue; }
        let body = if v.eq_ignore_ascii_case("none") { "{\"none\":true}".to_string() } else { format!("{{\"id\":{}}}", json_str(v)) };
        r.json("PUT", &path(role), Some(&body))?;
    }
    let j = r.json("GET", &format!("/api/v1/sets/{name}"), None)?;
    for x in j.list("roles") {
        let role = x.get("role").and_then(|v| v.str()).unwrap_or("");
        match x.get("thing").filter(|t| !matches!(t, Json::Null)) {
            None => { let _ = writeln!(out, "{role}\t{}", if x.get("none").and_then(|n| n.bool()) == Some(true) { "none" } else { "-" }); }
            Some(t) => {
                let s = |k: &str| t.get(k).and_then(|v| v.str()).unwrap_or("").to_string();
                if t.get("gone").and_then(|g| g.bool()) == Some(true) { let _ = writeln!(out, "{role}\t{}\tgone from the library", s("id")); } else { let _ = writeln!(out, "{role}\t{}\t{}\t{}\t{}", s("id"), s("kind"), s("pack"), s("name")); }
            }
        }
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn said(status: u16) -> Result<Answer, String> { Ok(Answer { status, kind: String::new(), body: vec![] }) }

    #[test]
    fn a_server_with_too_many_at_once_is_asked_again() {
        // two 429s, then the answer: it comes back with nothing said, after short waits
        let mut n = 0;
        let mut waits = vec![];
        let a = patient(|| { n += 1; said(if n < 3 { 429 } else { 200 }) }, |d| waits.push(d)).unwrap();
        assert_eq!((a.status, n), (200, 3));
        assert_eq!(waits, [Duration::from_millis(200), Duration::from_millis(400)]);
        // one that stays full is given up on after about 30 s of waits, its 429 given as it is
        let mut waits = vec![];
        let a = patient(|| said(429), |d| waits.push(d)).unwrap();
        assert_eq!(a.status, 429);
        assert_eq!(waits.iter().sum::<Duration>(), PATIENCE);
        assert!(waits.iter().all(|w| *w <= Duration::from_secs(5)), "{waits:?}");
        // another status, or no answer at all, is not asked again
        let mut n = 0;
        assert_eq!(patient(|| { n += 1; said(400) }, |_| panic!("no wait")).unwrap().status, 400);
        assert!(patient(|| Err("gone".into()), |_| panic!("no wait")).is_err());
        assert_eq!(n, 1);
    }
}
