//! HTTP/1.1 by hand, one request a connection. Every byte that comes in is a stranger's: limits come first.
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// Past this the headers are refused.
pub const MOST_HEAD: usize = 16 * 1024;
/// Past this a body is refused.
pub const MOST_BODY: usize = 1024 * 1024;
/// A get says what its DEST holds, so its body may be larger.
pub const MOST_GET_BODY: usize = 4 * 1024 * 1024;
/// A describer's words may come many at once, so theirs may be larger too.
pub const MOST_WORDS_BODY: usize = 4 * 1024 * 1024;
/// Silence for this long drops the connection, and so does a request whose headers take longer than `HEAD_TIME`
/// or that takes longer than twice `QUIET` in all: a caller that dribbles holds its place only that long.
pub const QUIET: Duration = Duration::from_secs(30);
pub const HEAD_TIME: Duration = Duration::from_secs(10);
/// The time left before a deadline, as a socket timeout (never zero, which would mean none).
fn left(s: &TcpStream, start: Instant, most: Duration) -> bool {
    let Some(l) = most.checked_sub(start.elapsed()).filter(|l| !l.is_zero()) else { return false };
    s.set_read_timeout(Some(l.min(QUIET))).is_ok()
}

pub struct Request {
    pub method: String,
    /// The path, percent-decoded, without the query.
    pub path: String,
    pub query: HashMap<String, String>,
    /// Names in lower case.
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}
impl Request {
    pub fn header(&self, k: &str) -> Option<&str> { self.headers.get(k).map(|s| s.as_str()) }
    pub fn q(&self, k: &str) -> Option<&str> { self.query.get(k).map(|s| s.as_str()) }
}

pub struct Response { pub status: u16, pub kind: &'static str, pub headers: Vec<(String, String)>, pub body: Vec<u8>, pub tail: Option<Tail> }
/// A body written as it is sent, not held: its length, known before, and what writes exactly that many bytes. What it
/// owns (a folder to remove, a place among the gets) is let go once it has been sent or the caller has gone.
pub struct Tail { pub len: u64, pub send: Box<dyn FnOnce(&mut dyn Write) -> std::io::Result<()>> }
impl Response {
    pub fn json(status: u16, body: String) -> Response { Response { status, kind: "application/json; charset=utf-8", headers: vec![], body: body.into_bytes(), tail: None } }
    /// A failure: a status and one plain sentence.
    pub fn error(status: u16, said: &str) -> Response { Response::json(status, format!("{{\"error\":{}}}\n", crate::util::json_str(said))) }
    pub fn empty(status: u16) -> Response { Response { status, kind: "", headers: vec![], body: vec![], tail: None } }
    pub fn bytes(kind: &'static str, body: Vec<u8>) -> Response { Response { status: 200, kind, headers: vec![], body, tail: None } }
    /// A body of `len` bytes written by `send` as it goes out.
    pub fn streamed(kind: &'static str, len: u64, send: Box<dyn FnOnce(&mut dyn Write) -> std::io::Result<()>>) -> Response { Response { status: 200, kind, headers: vec![], body: vec![], tail: Some(Tail { len, send }) } }
    pub fn with(mut self, k: &str, v: &str) -> Response { self.headers.push((k.into(), v.into())); self }
}

fn reason(s: u16) -> &'static str {
    match s {
        200 => "OK", 202 => "Accepted", 204 => "No Content", 304 => "Not Modified", 400 => "Bad Request", 401 => "Unauthorized", 403 => "Forbidden",
        404 => "Not Found", 405 => "Method Not Allowed", 408 => "Request Timeout", 413 => "Content Too Large", 421 => "Misdirected Request", 429 => "Too Many Requests",
        431 => "Request Header Fields Too Large", 500 => "Internal Server Error", 503 => "Service Unavailable", _ => "",
    }
}

/// Why a request could not be read: the answer to give, or none when the caller went quiet or away.
pub enum Bad { Answer(Response), Gone }

/// Reads one request. Only `Content-Length` bodies; no chunked uploads, no pipelining.
pub fn read(s: &mut TcpStream) -> Result<Request, Bad> {
    let _ = s.set_read_timeout(Some(QUIET));
    let start = Instant::now();
    let mut buf: Vec<u8> = Vec::with_capacity(4096);
    let mut chunk = [0u8; 8192];
    let end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") { break i; }
        if buf.len() > MOST_HEAD { return Err(Bad::Answer(Response::error(431, "headers over 16 KB"))); }
        if !left(s, start, HEAD_TIME) { return Err(Bad::Gone); }
        match s.read(&mut chunk) {
            Ok(0) | Err(_) => return Err(Bad::Gone),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    };
    if end > MOST_HEAD { return Err(Bad::Answer(Response::error(431, "headers over 16 KB"))); }
    let bad = |m: &str| Bad::Answer(Response::error(400, m));
    let head = std::str::from_utf8(&buf[..end]).map_err(|_| bad("headers are not text"))?;
    let mut lines = head.split("\r\n");
    let first = lines.next().unwrap_or("");
    let mut parts = first.split(' ');
    let (method, target, version) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    if parts.next().is_some() || !matches!(version, "HTTP/1.1" | "HTTP/1.0") || method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase()) { return Err(bad("not an HTTP/1.1 request")); }
    if !target.starts_with('/') { return Err(bad("a path starts with /")); }
    let mut headers = HashMap::new();
    for l in lines {
        let (k, v) = l.split_once(':').ok_or_else(|| bad("a header without a colon"))?;
        if k.is_empty() || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)) { return Err(bad("a header's name")); }
        let k = k.to_ascii_lowercase();
        // one of each: a second Content-Length or Host is how requests are smuggled
        if headers.contains_key(&k) && matches!(k.as_str(), "content-length" | "host" | "transfer-encoding" | "authorization" | "cookie") { return Err(bad("a header given twice")); }
        headers.insert(k, v.trim().to_string());
    }
    if headers.contains_key("transfer-encoding") { return Err(bad("send a Content-Length, not chunks")); }
    let len = match headers.get("content-length") {
        None => 0,
        Some(v) => v.parse::<usize>().ok().filter(|_| v.bytes().all(|b| b.is_ascii_digit())).ok_or_else(|| bad("Content-Length is not a number"))?,
    };
    let most = if target == "/api/v1/get" { MOST_GET_BODY } else if target.starts_with("/api/v1/words/") { MOST_WORDS_BODY } else { MOST_BODY };
    if len > most { return Err(Bad::Answer(Response::error(413, &format!("a body over {} MB", most >> 20)))); }
    let mut body = buf[end + 4..].to_vec();
    if body.len() > len { return Err(bad("more body than Content-Length says")); }
    body.reserve_exact(len - body.len());
    while body.len() < len {
        if !left(s, start, QUIET * 2) { return Err(Bad::Gone); }
        let want = (len - body.len()).min(chunk.len());
        match s.read(&mut chunk[..want]) {
            Ok(0) | Err(_) => return Err(Bad::Gone),
            Ok(n) => body.extend_from_slice(&chunk[..n]),
        }
    }
    let (p, q) = target.split_once('?').unwrap_or((target, ""));
    let path = decode(p, false).ok_or_else(|| bad("a path that is not UTF-8"))?;
    let mut query = HashMap::new();
    for kv in q.split('&').filter(|x| !x.is_empty()) {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        query.insert(decode(k, true).ok_or_else(|| bad("a query that is not UTF-8"))?, decode(v, true).ok_or_else(|| bad("a query that is not UTF-8"))?);
    }
    Ok(Request { method: method.into(), path, query, headers, body })
}

/// Percent-decoding (and `+` as a space in a query). None when it is not UTF-8 or holds a NUL.
pub fn decode(s: &str, plus: bool) -> Option<String> {
    let b = s.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                let h = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                match h { Some(x) => { o.push(x); i += 3; } None => { o.push(b'%'); i += 1; } }
            }
            b'+' if plus => { o.push(b' '); i += 1; }
            x => { o.push(x); i += 1; }
        }
    }
    String::from_utf8(o).ok().filter(|s| !s.contains('\0'))
}

/// A socket written within a deadline: each write may wait no longer than what is left of it, and at most `QUIET`.
struct Paced<'a> { s: &'a mut TcpStream, start: Instant, most: Duration }
impl Write for Paced<'_> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let Some(l) = self.most.checked_sub(self.start.elapsed()).filter(|l| !l.is_zero()) else { return Err(std::io::ErrorKind::TimedOut.into()) };
        let _ = self.s.set_write_timeout(Some(l.min(QUIET)));
        self.s.write(&b[..b.len().min(64 * 1024)])
    }
    fn flush(&mut self) -> std::io::Result<()> { self.s.flush() }
}

/// Writes the answer and closes. What is sent with every answer keeps a browser from guessing or framing it.
pub fn write(s: &mut TcpStream, r: Response) {
    let len = r.tail.as_ref().map_or(r.body.len() as u64, |t| t.len);
    let mut h = format!("HTTP/1.1 {} {}\r\nConnection: close\r\nContent-Length: {len}\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n", r.status, reason(r.status));
    if !r.kind.is_empty() { h.push_str(&format!("Content-Type: {}\r\n", r.kind)); }
    if !r.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("cache-control")) { h.push_str("Cache-Control: no-store\r\n"); }
    for (k, v) in &r.headers {
        // what is set here never carries a line break
        if k.contains(['\r', '\n']) || v.contains(['\r', '\n']) { continue; }
        h.push_str(&format!("{k}: {v}\r\n"));
    }
    h.push_str("\r\n");
    // a caller that reads slowly has the answer for as long as it would take at 64 KB a second, and a minute more
    let start = Instant::now();
    let most = Duration::from_secs(60 + len / 65536);
    let mut w = Paced { s, start, most };
    if w.write_all(h.as_bytes()).is_err() || w.write_all(&r.body).is_err() { return; }
    // a body that cannot be sent whole is cut off: the caller sees fewer bytes than the length said
    if let Some(t) = r.tail { if (t.send)(&mut w).is_err() { return; } }
    let _ = w.flush();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decoding_is_strict() {
        assert_eq!(decode("a%20b+c", true).as_deref(), Some("a b c"));
        assert_eq!(decode("a+b", false).as_deref(), Some("a+b"));
        assert_eq!(decode("%zz%4", false).as_deref(), Some("%zz%4"));
        assert_eq!(decode("%00", false), None);
        assert_eq!(decode("%ff", false), None);
        assert_eq!(decode("%2e%2e%2f", false).as_deref(), Some("../"));
    }
}
