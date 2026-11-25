//! Small shared pieces: name splitting, hashing, memory mapping, threads, JSON.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

/// Split a file or folder name into lowercase words: `SM_Bld_GuardTower_01` -> sm bld guard tower 01.
pub fn words(s: &str) -> Vec<String> {
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    for i in 0..c.len() {
        let ch = c[i];
        if !ch.is_alphanumeric() {
            if !cur.is_empty() { out.push(std::mem::take(&mut cur)); }
            continue;
        }
        if i > 0 && !cur.is_empty() {
            let p = c[i - 1];
            let next_lower = c.get(i + 1).is_some_and(|n| n.is_lowercase());
            let cut = (p.is_lowercase() && ch.is_uppercase())
                || (p.is_uppercase() && ch.is_uppercase() && next_lower)
                || (p.is_alphabetic() != ch.is_alphabetic());
            if cut { out.push(std::mem::take(&mut cur)); }
        }
        cur.extend(ch.to_lowercase());
    }
    if !cur.is_empty() { out.push(cur); }
    out
}

/// Plural to singular, nothing cleverer.
pub fn singular(w: &str) -> String {
    let n = w.len();
    if n < 4 || !w.is_ascii() || w.ends_with("ss") || w.ends_with("us") || w.ends_with("is") { return w.to_string(); }
    if n > 4 && w.ends_with("ies") { return format!("{}y", &w[..n - 3]); }
    for e in ["ches", "shes", "xes", "sses"] { if w.ends_with(e) { return w[..n - 2].to_string(); } }
    if w.ends_with('s') { return w[..n - 1].to_string(); }
    w.to_string()
}

pub fn is_num(w: &str) -> bool { w.bytes().all(|b| b.is_ascii_digit()) }

pub fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}
/// Ids come from source, pack, kind and name, so they survive a re-index and a moved library.
pub fn id_of(key: &str) -> u32 { let h = fnv(key); (h ^ (h >> 32)) as u32 }

pub fn home() -> PathBuf {
    if let Some(h) = std::env::var_os("AFK_HOME") { return h.into(); }
    let h = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_default();
    Path::new(&h).join(".afk")
}

pub fn threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4)
}

/// Run `f` over `items` on `n` threads; results arrive at `sink` on this thread, in any order.
pub fn par<T: Sync, R: Send>(items: &[T], n: usize, f: impl Fn(&T) -> R + Sync, mut sink: impl FnMut(usize, R)) {
    let next = AtomicUsize::new(0);
    let (tx, rx) = mpsc::channel();
    std::thread::scope(|s| {
        for _ in 0..n.min(items.len()).max(1) {
            let (tx, next, f) = (tx.clone(), &next, &f);
            s.spawn(move || loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= items.len() || tx.send((i, f(&items[i]))).is_err() { break; }
            });
        }
        drop(tx);
        for (i, r) in rx { sink(i, r); }
    });
}

/// A file as bytes: mapped on unix (so only the pages a search touches are read), read whole elsewhere.
pub struct Map { ptr: *const u8, len: usize, _own: Vec<u64> }
unsafe impl Sync for Map {}
unsafe impl Send for Map {}
#[cfg(unix)]
extern "C" {
    fn mmap(a: *mut u8, l: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn munmap(a: *mut u8, l: usize) -> i32;
}
impl Map {
    pub fn open(p: &Path) -> std::io::Result<Map> {
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            let f = std::fs::File::open(p)?;
            let len = f.metadata()?.len() as usize;
            if len == 0 { return Ok(Map { ptr: std::ptr::NonNull::<u64>::dangling().as_ptr() as *const u8, len: 0, _own: vec![] }); }
            // PROT_READ, MAP_PRIVATE. The index is only ever replaced by rename, so the mapped file cannot shrink.
            let q = unsafe { mmap(std::ptr::null_mut(), len, 1, 2, f.as_raw_fd(), 0) };
            if q as isize == -1 { return Err(std::io::Error::last_os_error()); }
            Ok(Map { ptr: q, len, _own: vec![] })
        }
        #[cfg(not(unix))]
        {
            let b = std::fs::read(p)?;
            let mut own = vec![0u64; b.len().div_ceil(8)];
            unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), own.as_mut_ptr() as *mut u8, b.len()) };
            Ok(Map { ptr: own.as_ptr() as *const u8, len: b.len(), _own: own })
        }
    }
    pub fn bytes(&self) -> &[u8] { unsafe { std::slice::from_raw_parts(self.ptr, self.len) } }
}
#[cfg(unix)]
impl Drop for Map { fn drop(&mut self) { if self.len > 0 { unsafe { munmap(self.ptr as *mut u8, self.len); } } } }

/// Write through a temporary file, so a reader never sees half of it.
pub fn write_atomic(p: &Path, b: &[u8]) -> std::io::Result<()> {
    let t = p.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&t, b)?;
    std::fs::rename(&t, p)
}

pub fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"), '\t' => o.push_str("\\t"),
            c if (c as u32) < 32 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

#[derive(Debug)]
pub enum Json { Null, Bool(bool), Num(f64), Str(String), Arr(Vec<Json>), Obj(Vec<(String, Json)>) }
impl Json {
    pub fn parse(b: &[u8]) -> Option<Json> { let mut p = 0; val(b, &mut p, 0) }
    pub fn get(&self, k: &str) -> Option<&Json> {
        if let Json::Obj(v) = self { v.iter().find(|(n, _)| n == k).map(|(_, j)| j) } else { None }
    }
    pub fn arr(&self) -> &[Json] { if let Json::Arr(v) = self { v } else { &[] } }
    pub fn num(&self) -> Option<f64> { if let Json::Num(n) = self { Some(*n) } else { None } }
    pub fn str(&self) -> Option<&str> { if let Json::Str(s) = self { Some(s) } else { None } }
    pub fn list(&self, k: &str) -> &[Json] { self.get(k).map(|j| j.arr()).unwrap_or(&[]) }
    pub fn index(&self, k: &str) -> Option<usize> { self.get(k)?.num().map(|n| n as usize) }
}
fn ws(b: &[u8], p: &mut usize) { while *p < b.len() && b[*p].is_ascii_whitespace() { *p += 1; } }
fn val(b: &[u8], p: &mut usize, depth: usize) -> Option<Json> {
    if depth > 128 { return None; }
    ws(b, p);
    match *b.get(*p)? {
        b'{' => {
            *p += 1;
            let mut o = Vec::new();
            loop {
                ws(b, p);
                match *b.get(*p)? {
                    b'}' => { *p += 1; return Some(Json::Obj(o)); }
                    b',' => { *p += 1; }
                    _ => {
                        let Json::Str(k) = val(b, p, depth + 1)? else { return None };
                        ws(b, p);
                        if *b.get(*p)? != b':' { return None; }
                        *p += 1;
                        o.push((k, val(b, p, depth + 1)?));
                    }
                }
            }
        }
        b'[' => {
            *p += 1;
            let mut a = Vec::new();
            loop {
                ws(b, p);
                match *b.get(*p)? {
                    b']' => { *p += 1; return Some(Json::Arr(a)); }
                    b',' => { *p += 1; }
                    _ => a.push(val(b, p, depth + 1)?),
                }
            }
        }
        b'"' => {
            *p += 1;
            let mut s = Vec::new();
            loop {
                let c = *b.get(*p)?;
                *p += 1;
                match c {
                    b'"' => return Some(Json::Str(String::from_utf8_lossy(&s).into_owned())),
                    b'\\' => {
                        let e = *b.get(*p)?;
                        *p += 1;
                        match e {
                            b'n' => s.push(b'\n'), b't' => s.push(b'\t'), b'r' => s.push(b'\r'),
                            b'u' => {
                                let h = std::str::from_utf8(b.get(*p..*p + 4)?).ok()?;
                                let u = u32::from_str_radix(h, 16).ok()?;
                                *p += 4;
                                let mut t = [0; 4];
                                s.extend(char::from_u32(u).unwrap_or('?').encode_utf8(&mut t).bytes());
                            }
                            e => s.push(e),
                        }
                    }
                    c => s.push(c),
                }
            }
        }
        b't' => { *p += 4; Some(Json::Bool(true)) }
        b'f' => { *p += 5; Some(Json::Bool(false)) }
        b'n' => { *p += 4; Some(Json::Null) }
        _ => {
            let s = *p;
            while *p < b.len() && matches!(b[*p], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E') { *p += 1; }
            std::str::from_utf8(&b[s..*p]).ok()?.parse().ok().map(Json::Num)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splits_names() {
        assert_eq!(words("SM_Bld_GuardTower_01"), ["sm", "bld", "guard", "tower", "01"]);
        assert_eq!(words("HUDFrame-large 2"), ["hud", "frame", "large", "2"]);
        assert_eq!(words("ak47"), ["ak", "47"]);
    }
    #[test]
    fn singulars() {
        for (a, b) in [("crates", "crate"), ("boxes", "box"), ("glass", "glass"), ("batteries", "battery"), ("barracks", "barrack"), ("bus", "bus")] {
            assert_eq!(singular(a), b);
        }
    }
    #[test]
    fn json_round() {
        let j = Json::parse(br#"{"a":[1,-2.5e1,"x\"\u0041"],"b":{"c":null,"d":true}}"#).unwrap();
        assert_eq!(j.list("a")[1].num(), Some(-25.0));
        assert_eq!(j.list("a")[2].str(), Some("x\"A"));
        assert!(Json::parse(b"{\"a\":").is_none());
        assert_eq!(json_str("a\"\n"), "\"a\\\"\\n\"");
    }
    #[test]
    fn par_visits_all() {
        let v: Vec<u32> = (0..1000).collect();
        let mut sum = 0;
        par(&v, 8, |x| *x, |_, r| sum += r);
        assert_eq!(sum, 499500);
    }
}
