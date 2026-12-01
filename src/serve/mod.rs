//! `afk serve`: one server beside the library for the command line, agents and a browser (docs/API.md).
//! A thread a connection, at most `MOST_AT_ONCE`; a request that panics is answered 500 and harms no other.
pub mod http;
pub mod keys;
pub mod mcp;
pub mod routes;

use crate::search::Index;
use http::{Request, Response};
use keys::{Keys, Who};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Connections answered at once, and from one address; past these one is turned away with 429.
pub const MOST_AT_ONCE: usize = 64;
pub const MOST_FROM_ONE: usize = 16;
/// Gets made and sent at once; past this one is turned away with 429. Each holds its staged files on disk, not in memory.
pub const MOST_GETS: usize = 8;
/// What is read and let go of a caller turned away, at most, before its socket closes.
const MOST_REFUSED_READ: usize = 2 * 1024 * 1024;

/// A place among the gets, given back when dropped: when the get's tar has been sent or its caller has gone.
pub struct Slot(Arc<AtomicUsize>);
impl Slot {
    /// A place among `most`, or None when all are taken.
    pub fn take(n: &Arc<AtomicUsize>, most: usize) -> Option<Slot> {
        n.try_update(Ordering::SeqCst, Ordering::SeqCst, |k| (k < most).then_some(k + 1)).ok().map(|_| Slot(n.clone()))
    }
}
impl Drop for Slot { fn drop(&mut self) { self.0.fetch_sub(1, Ordering::SeqCst); } }

pub struct Server {
    pub home: PathBuf,
    /// `serve/` in afk's home: the server's only folder of its own.
    pub dir: PathBuf,
    pub web: Option<PathBuf>,
    /// Names the server may be asked by besides an address and localhost (`--host`): a name of another's
    /// (DNS rebinding) is refused.
    pub hosts: Vec<String>,
    pub keys: Keys,
    /// How many gets are being made or sent now: at most `MOST_GETS`.
    pub gets: Arc<AtomicUsize>,
    ix: Mutex<Option<(Stamp, Arc<Index>)>>,
    /// One writer of notes and sets at a time.
    writing: Mutex<()>,
}
/// When and how long `index.bin` is, and each describer's words file: a search sees words kept a moment ago.
type Stamp = (Option<std::time::SystemTime>, u64, Vec<(std::ffi::OsString, u64, Option<std::time::SystemTime>)>);

impl Server {
    pub fn new(home: PathBuf, web: Option<PathBuf>, hosts: Vec<String>) -> Result<Server, String> {
        let dir = keys::folder(&home)?;
        Ok(Server { keys: Keys::new(dir.clone()), home, dir, web, hosts, gets: Arc::default(), ix: Mutex::new(None), writing: Mutex::new(()) })
    }
    fn stamp(&self) -> Stamp {
        let m = std::fs::metadata(self.home.join("index.bin")).ok();
        let mut words: Vec<_> = std::fs::read_dir(self.home.join("words")).into_iter().flatten().flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tsv"))
            .map(|e| { let m = e.metadata().ok(); (e.file_name(), m.as_ref().map_or(0, |m| m.len()), m.and_then(|m| m.modified().ok())) }).collect();
        words.sort();
        (m.as_ref().and_then(|m| m.modified().ok()), m.map_or(0, |m| m.len()), words)
    }
    /// The index, opened once and opened again when `index.bin` or a describer's words change.
    pub fn index(&self) -> Result<Arc<Index>, String> {
        let st = self.stamp();
        let mut g = self.ix.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((s, ix)) = g.as_ref() { if *s == st { return Ok(ix.clone()); } }
        let ix = Arc::new(Index::open()?);
        *g = Some((st, ix.clone()));
        Ok(ix)
    }
    /// Held while notes or sets are read and written again.
    pub fn lock(&self) -> std::sync::MutexGuard<'_, ()> { self.writing.lock().unwrap_or_else(|e| e.into_inner()) }
    /// An address, localhost, or a name given with `--host`.
    pub fn host_ok(&self, h: &str) -> bool {
        let name = if let Some(v6) = h.strip_prefix('[') { v6.split(']').next().unwrap_or("") } else { h.rsplit_once(':').filter(|(_, p)| p.bytes().all(|b| b.is_ascii_digit())).map_or(h, |x| x.0) };
        let name = name.to_ascii_lowercase();
        !name.is_empty() && (name.parse::<std::net::IpAddr>().is_ok() || name == "localhost" || self.hosts.iter().any(|x| x.eq_ignore_ascii_case(&name)))
    }
    /// When the index was last made.
    pub fn indexed(&self) -> u64 { self.stamp().0.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs()) }

    /// One request, whole: who asks, then what.
    pub fn answer(&self, r: &Request) -> Response {
        if !self.host_ok(r.header("host").unwrap_or("")) { return Response::error(421, "not a name this server answers to; afk serve --host NAME"); }
        if r.path == "/api/v1" || r.path.starts_with("/api/v1/") { return self.api(r); }
        if r.path == "/mcp" { return routes::mcp(self, r); }
        match &self.web {
            Some(w) if matches!(r.method.as_str(), "GET" | "HEAD") => page(w, &r.path),
            Some(_) => Response::error(405, "pages are only read"),
            None => Response::error(404, "nothing here; the routes are under /api/v1"),
        }
    }
    fn api(&self, r: &Request) -> Response {
        let rest = r.path["/api/v1".len()..].trim_start_matches('/');
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.first() == Some(&"session") && parts.len() == 1 { return self.session(r); }
        let who = match self.who(r) { Ok(w) => w, Err(e) => return e };
        // a change that comes by cookie must say it comes from afk's own pages
        if who.by_cookie && !matches!(r.method.as_str(), "GET" | "HEAD") && r.header("x-afk") != Some("1") { return Response::error(403, "a change by cookie needs the header X-Afk: 1"); }
        routes::api(self, r, &who, &parts)
    }
    /// The key a request shows: a bearer token, else a session cookie from a page of this same address.
    pub fn who(&self, r: &Request) -> Result<Who, Response> {
        if let Some(a) = r.header("authorization") {
            let t = a.strip_prefix("Bearer ").ok_or_else(|| Response::error(401, "Authorization: Bearer afk_..."))?;
            return self.keys.token(t.trim()).ok_or_else(|| Response::error(401, "no such token"));
        }
        if let Some(sid) = cookie(r) {
            if !same_origin(r) { return Err(Response::error(403, "a cookie from a page of another address")); }
            return self.keys.session(&sid).ok_or_else(|| Response::error(401, "the session has ended; sign in again"));
        }
        Err(Response::error(401, "no key: Authorization: Bearer afk_..., or a session"))
    }
    /// `POST /session` with a token opens a browser session; `DELETE` ends it.
    fn session(&self, r: &Request) -> Response {
        if !same_origin(r) { return Response::error(403, "a sign-in from a page of another address"); }
        let gone = "afk=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0";
        match r.method.as_str() {
            "POST" => {
                let tok = routes::body(r).ok().and_then(|j| j.get("token").and_then(|t| t.str()).map(String::from));
                let Some(tok) = tok else { return Response::error(400, "body {\"token\": \"afk_...\"}") };
                let Some(who) = self.keys.token(&tok) else { return Response::error(401, "no such token") };
                match self.keys.open(&who) {
                    Ok(sid) => Response::empty(204).with("Set-Cookie", &format!("afk={sid}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}", keys::SESSION_SECS)),
                    Err(e) => Response::error(500, &e),
                }
            }
            "DELETE" => {
                if let Some(sid) = cookie(r) {
                    if r.header("x-afk") != Some("1") { return Response::error(403, "a change by cookie needs the header X-Afk: 1"); }
                    self.keys.close(&sid);
                }
                Response::empty(204).with("Set-Cookie", gone)
            }
            _ => Response::error(405, "POST to sign in, DELETE to sign out"),
        }
    }
}

/// The session cookie, when one is sent.
fn cookie(r: &Request) -> Option<String> {
    r.header("cookie")?.split(';').filter_map(|c| c.trim().strip_prefix("afk=")).find(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit())).map(String::from)
}
/// A page that says where it is from is from this same address (scheme and host as the Host header gives them).
pub fn same_origin(r: &Request) -> bool {
    let Some(o) = r.header("origin") else { return true };
    let host = r.header("host").unwrap_or("");
    o == format!("http://{host}") || o == format!("https://{host}")
}

/// A file of the pages' folder, and nothing above it.
fn page(root: &Path, path: &str) -> Response {
    let rel = path.trim_start_matches('/');
    let rel = if rel.is_empty() || rel.ends_with('/') { format!("{rel}index.html") } else { rel.to_string() };
    if rel.split('/').any(|c| c.is_empty() || c.starts_with('.') || c.contains(['\\', ':', '\0'])) { return Response::error(404, "no such page"); }
    let Ok(base) = std::fs::canonicalize(root) else { return Response::error(404, "no such page") };
    let Ok(f) = std::fs::canonicalize(base.join(&rel)) else { return Response::error(404, "no such page") };
    if !f.starts_with(&base) || !f.is_file() { return Response::error(404, "no such page"); }
    let kind = match f.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8", "css" => "text/css; charset=utf-8", "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json", "svg" => "image/svg+xml", "png" => "image/png", "ico" => "image/x-icon", "woff2" => "font/woff2",
        "txt" => "text/plain; charset=utf-8", _ => "application/octet-stream",
    };
    match std::fs::read(&f) {
        Ok(b) => Response::bytes(kind, b).with("Content-Security-Policy", "default-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'").with("Cache-Control", "no-cache"),
        Err(_) => Response::error(404, "no such page"),
    }
}

/// One connection: a request read, answered, closed. A panic in answering is a 500 for this caller alone.
pub fn connection(mut s: std::net::TcpStream, answer: &(dyn Fn(&Request) -> Response + Sync)) {
    let r = match http::read(&mut s) {
        Ok(r) => r,
        Err(http::Bad::Answer(a)) => { http::write(&mut s, a); return; }
        Err(http::Bad::Gone) => return,
    };
    let mut a = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| answer(&r))).unwrap_or_else(|_| Response::error(500, "the server failed on this request"));
    if r.method == "HEAD" { a.body.clear(); a.tail = None; }
    http::write(&mut s, a);
}

/// Listens until killed.
pub fn run(home: PathBuf, bind: &str, port: u16, web: Option<PathBuf>, hosts: Vec<String>, out: &mut String) -> Result<(), String> {
    if let Some(w) = &web { if !w.is_dir() { return Err(format!("--web {}: not a folder", w.display())); } }
    let server = Arc::new(Server::new(home, web, hosts)?);
    // the index is opened before the first caller, so a missing one is said at once
    if let Err(e) = server.index() { eprintln!("afk serve: {e}"); }
    let l = std::net::TcpListener::bind((bind, port)).map_err(|e| format!("{bind}:{port}: {e}"))?;
    let at = l.local_addr().map_err(|e| e.to_string())?;
    // the first line says where, for whoever started it (a test reads the port from it)
    println!("afk serve: listening on http://{at}");
    let _ = out;
    let active = Arc::new(AtomicUsize::new(0));
    // callers being turned away now, each on a short thread of its own; past `MOST_AT_ONCE` one is dropped unanswered
    let refusing = Arc::new(AtomicUsize::new(0));
    let from: Arc<Mutex<std::collections::HashMap<std::net::IpAddr, usize>>> = Arc::default();
    for s in l.incoming() {
        let Ok(mut s) = s else { continue };
        let ip = s.peer_addr().map(|a| a.ip()).unwrap_or(std::net::IpAddr::from([0, 0, 0, 0]));
        let mine = { let mut m = from.lock().unwrap_or_else(|e| e.into_inner()); let n = m.entry(ip).or_default(); *n += 1; *n };
        let full = active.fetch_add(1, Ordering::SeqCst) >= MOST_AT_ONCE || mine > MOST_FROM_ONE;
        struct Done(Arc<AtomicUsize>, Arc<Mutex<std::collections::HashMap<std::net::IpAddr, usize>>>, std::net::IpAddr);
        impl Drop for Done {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
                let mut m = self.1.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(n) = m.get_mut(&self.2) { *n -= 1; if *n == 0 { m.remove(&self.2); } }
            }
        }
        let d = Done(active.clone(), from.clone(), ip);
        if full {
            drop(d);
            // the answer is written, then what the caller sent is read and let go before the socket closes: closed with
            // its request unread, the caller would see a reset and not the 429 it can ask again after
            let Some(r) = Slot::take(&refusing, MOST_AT_ONCE) else { continue };
            let _ = std::thread::Builder::new().spawn(move || {
                let _r = r;
                let _ = s.set_write_timeout(Some(std::time::Duration::from_secs(2)));
                http::write(&mut s, Response::error(429, "too many at once; try again"));
                let _ = s.shutdown(std::net::Shutdown::Write);
                let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(1)));
                let mut b = [0u8; 16 * 1024];
                let mut n = 0;
                while n < MOST_REFUSED_READ { match std::io::Read::read(&mut s, &mut b) { Ok(0) | Err(_) => break, Ok(k) => n += k } }
            });
            continue;
        }
        let sv = server.clone();
        let _ = std::thread::Builder::new().stack_size(8 << 20).spawn(move || {
            let _d = d;
            connection(s, &|r| sv.answer(r));
        });
    }
    Ok(())
}
