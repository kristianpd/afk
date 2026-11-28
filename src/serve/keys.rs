//! Keys: tokens afk made, and browser sessions opened with one. Only a hash of either is kept (`util::Sum`,
//! SHA-256 cut to 128 bits: a token is 256 random bits, so nothing can be guessed back from it), and a key
//! shown is compared with every kept hash in constant time.
use crate::util::{random_hex, Sum};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const ABILITIES: [&str; 4] = ["look", "get", "note", "run"];
/// A browser session lasts this long.
pub const SESSION_SECS: u64 = 30 * 24 * 3600;

#[derive(Clone)]
pub struct Token { pub name: String, pub can: Vec<String>, pub made: u64, pub used: u64, hash: String }

pub fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }
fn hash(secret: &str) -> String { let mut s = Sum::new(); s.add(b"afk key\0"); s.add(secret.as_bytes()); s.end() }
/// The same length and bytes, in a time that does not depend on where they differ.
pub fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() { return false; }
    a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}
/// A token's name: letters, digits, `-` and `_`, at most 40.
pub fn name_ok(n: &str) -> bool { !n.is_empty() && n.len() <= 40 && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') }

/// The server's own folder in afk's home, readable by its owner only.
pub fn folder(home: &Path) -> Result<PathBuf, String> {
    let d = home.join("serve");
    std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    private(&d, 0o700);
    Ok(d)
}
pub fn private(p: &Path, mode: u32) {
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)); }
}
/// Written so no one but the owner can read it at any moment.
pub fn write_private(p: &Path, b: &[u8]) -> Result<(), String> {
    let tmp = p.with_extension("new");
    let _ = std::fs::remove_file(&tmp);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); }
    use std::io::Write;
    o.open(&tmp).and_then(|mut f| { f.write_all(b)?; f.sync_all() }).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, p).map_err(|e| format!("{}: {e}", p.display()))
}

fn read_used(dir: &Path) -> HashMap<String, u64> {
    std::fs::read_to_string(dir.join("used.tsv")).unwrap_or_default().lines().filter_map(|l| { let (h, u) = l.split_once('\t')?; Some((h.to_string(), u.parse().ok()?)) }).collect()
}
/// The tokens, with when each was last used.
pub fn tokens(dir: &Path) -> Vec<Token> {
    let used = read_used(dir);
    let mut v = read_tokens(dir);
    for t in v.iter_mut() { if let Some(u) = used.get(&t.hash) { t.used = t.used.max(*u); } }
    v
}
pub fn read_tokens(dir: &Path) -> Vec<Token> {
    std::fs::read_to_string(dir.join("tokens.tsv")).unwrap_or_default().lines().filter_map(|l| {
        let c: Vec<&str> = l.split('\t').collect();
        if c.len() != 5 || !name_ok(c[0]) || c[4].len() != 32 { return None; }
        Some(Token { name: c[0].into(), can: c[1].split(',').filter(|x| ABILITIES.contains(x)).map(String::from).collect(), made: c[2].parse().ok()?, used: c[3].parse().unwrap_or(0), hash: c[4].into() })
    }).collect()
}
fn save_tokens(dir: &Path, t: &[Token]) -> Result<(), String> {
    let s: String = t.iter().map(|t| format!("{}\t{}\t{}\t{}\t{}\n", t.name, t.can.join(","), t.made, t.used, t.hash)).collect();
    write_private(&dir.join("tokens.tsv"), s.as_bytes())
}

/// `afk token new NAME --can look,get`: the token, said once and kept only as its hash.
pub fn make(dir: &Path, name: &str, can: &str) -> Result<String, String> {
    if !name_ok(name) { return Err(format!("{name:?}: a token's name is letters, digits, - and _, at most 40")); }
    let can: Vec<String> = can.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).map(String::from).collect();
    if let Some(b) = can.iter().find(|c| !ABILITIES.contains(&c.as_str())) { return Err(format!("--can {b}: abilities are {}", ABILITIES.join(", "))); }
    if can.is_empty() { return Err(format!("--can: one or more of {}", ABILITIES.join(","))); }
    let mut all = read_tokens(dir);
    if all.iter().any(|t| t.name == name) { return Err(format!("there is a token called {name}: afk token drop {name} first")); }
    let secret = format!("afk_{}", random_hex(32)?);
    all.push(Token { name: name.into(), can, made: now(), used: 0, hash: hash(&secret) });
    save_tokens(dir, &all)?;
    Ok(secret)
}
pub fn drop_token(dir: &Path, name: &str) -> Result<bool, String> {
    let mut all = read_tokens(dir);
    let n = all.len();
    all.retain(|t| t.name != name);
    if all.len() == n { return Ok(false); }
    save_tokens(dir, &all)?;
    // its sessions end with it
    let s: String = std::fs::read_to_string(dir.join("sessions.tsv")).unwrap_or_default().lines().filter(|l| l.split('\t').nth(1) != Some(name)).map(|l| format!("{l}\n")).collect();
    write_private(&dir.join("sessions.tsv"), s.as_bytes())?;
    Ok(true)
}

/// Who a request is, and what it may do.
#[derive(Clone, Debug, PartialEq)]
pub struct Who { pub name: String, pub can: Vec<String>, pub by_cookie: bool }
impl Who { pub fn may(&self, a: &str) -> bool { self.can.iter().any(|c| c == a) } }

/// The keys the server knows, read again when their file changes (`afk token` writes it from outside).
pub struct Keys { dir: PathBuf, state: Mutex<State> }
/// A session: its hash, the token's name, until when, and the hash of the token it was opened with (a token made
/// again under the same name opens nothing an old cookie held).
type Session = (String, String, u64, String);
#[derive(Default)]
struct State { stamp: Option<std::time::SystemTime>, tokens: Vec<Token>, sessions: Vec<Session>, saved_used: HashMap<String, u64> }
impl Keys {
    pub fn new(dir: PathBuf) -> Keys {
        let sessions = std::fs::read_to_string(dir.join("sessions.tsv")).unwrap_or_default().lines().filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (c.len() == 4 && c[0].len() == 32 && c[3].len() == 32).then(|| Some((c[0].to_string(), c[1].to_string(), c[2].parse().ok()?, c[3].to_string()))).flatten()
        }).filter(|s| s.2 > now()).collect();
        Keys { dir, state: Mutex::new(State { sessions, ..Default::default() }) }
    }
    fn fresh(&self, s: &mut State) {
        let stamp = std::fs::metadata(self.dir.join("tokens.tsv")).and_then(|m| m.modified()).ok();
        if stamp != s.stamp || s.stamp.is_none() {
            s.tokens = read_tokens(&self.dir);
            // when each was last used is the server's own file: tokens.tsv is only ever written by afk token
            let used = read_used(&self.dir);
            for t in s.tokens.iter_mut() { if let Some(u) = used.get(&t.hash) { t.used = t.used.max(*u); } }
            s.saved_used = s.tokens.iter().map(|t| (t.hash.clone(), t.used)).collect();
            s.stamp = stamp;
        }
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, State> { self.state.lock().unwrap_or_else(|e| e.into_inner()) }
    /// The token's holder, by a token shown in full.
    pub fn token(&self, secret: &str) -> Option<Who> {
        let h = hash(secret);
        let mut s = self.lock();
        self.fresh(&mut s);
        let mut found = None;
        // every hash is compared, found or not
        for (i, t) in s.tokens.iter().enumerate() { if same(&t.hash, &h) { found = Some(i); } }
        let i = found?;
        let t = &mut s.tokens[i];
        t.used = now();
        let who = Who { name: t.name.clone(), can: t.can.clone(), by_cookie: false };
        // when it was last used is written at most once a minute
        let h = t.hash.clone();
        if s.saved_used.get(&h).is_none_or(|u| now() >= u + 60) { self.keep_used(&mut s); }
        Some(who)
    }
    fn keep_used(&self, s: &mut State) {
        let t: String = s.tokens.iter().filter(|t| t.used > 0).map(|t| format!("{}\t{}\n", t.hash, t.used)).collect();
        if write_private(&self.dir.join("used.tsv"), t.as_bytes()).is_ok() { s.saved_used = s.tokens.iter().map(|t| (t.hash.clone(), t.used)).collect(); }
    }
    /// The holder of a browser session, whose token is still there.
    pub fn session(&self, sid: &str) -> Option<Who> {
        let h = hash(sid);
        let mut s = self.lock();
        self.fresh(&mut s);
        let t = now();
        let mut found = None;
        for (k, name, until, by) in &s.sessions { if same(k, &h) && *until > t { found = Some((name.clone(), by.clone())); } }
        let (name, by) = found?;
        let tok = s.tokens.iter().find(|x| x.name == name && same(&x.hash, &by))?;
        Some(Who { name, can: tok.can.clone(), by_cookie: true })
    }
    /// A new session for a token's holder: the cookie's value.
    pub fn open(&self, who: &Who) -> Result<String, String> {
        let sid = random_hex(32)?;
        let mut s = self.lock();
        self.fresh(&mut s);
        let by = s.tokens.iter().find(|x| x.name == who.name).map(|x| x.hash.clone()).ok_or("no such token")?;
        let t = now();
        s.sessions.retain(|x| x.2 > t);
        s.sessions.push((hash(&sid), who.name.clone(), t + SESSION_SECS, by));
        self.save_sessions(&s)?;
        Ok(sid)
    }
    pub fn close(&self, sid: &str) {
        let h = hash(sid);
        let mut s = self.lock();
        s.sessions.retain(|x| !same(&x.0, &h));
        let _ = self.save_sessions(&s);
    }
    fn save_sessions(&self, s: &State) -> Result<(), String> {
        let t: String = s.sessions.iter().map(|x| format!("{}\t{}\t{}\t{}\n", x.0, x.1, x.2, x.3)).collect();
        write_private(&self.dir.join("sessions.tsv"), t.as_bytes())
    }
    pub fn list(&self) -> Vec<Token> { let mut s = self.lock(); self.fresh(&mut s); s.tokens.clone() }
    pub fn drop(&self, name: &str) -> Result<bool, String> {
        let mut s = self.lock();
        let r = drop_token(&self.dir, name)?;
        s.stamp = None;
        s.sessions.retain(|x| x.1 != name);
        self.fresh(&mut s);
        Ok(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_token_is_kept_as_a_hash_and_checked_whole() {
        let d = std::env::temp_dir().join(format!("afk-keys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let t = make(&d, "mac", "look,get").unwrap();
        assert!(t.starts_with("afk_") && t.len() == 68);
        let file = std::fs::read_to_string(d.join("tokens.tsv")).unwrap();
        assert!(!file.contains(&t[4..]), "the token itself is never kept");
        let k = Keys::new(d.clone());
        assert_eq!(k.token(&t).map(|w| w.can), Some(vec!["look".to_string(), "get".to_string()]));
        assert_eq!(k.token(&t[..67]), None);
        assert_eq!(k.token(&format!("{t}0")), None);
        assert_eq!(k.token(""), None);
        assert!(make(&d, "mac", "look").is_err(), "one token a name");
        assert!(make(&d, "../x", "look").is_err() && make(&d, "pc", "fly").is_err());
        let sid = k.open(&k.token(&t).unwrap()).unwrap();
        assert_eq!(k.session(&sid).map(|w| w.by_cookie), Some(true));
        assert!(k.drop("mac").unwrap());
        assert_eq!(k.token(&t), None);
        assert_eq!(k.session(&sid), None, "a dropped token's sessions end");
        let sid = k.open(&k.token(&make(&d, "pc", "look").unwrap()).unwrap()).unwrap();
        drop_token(&d, "pc").unwrap();
        // made again from outside while the server holds the old session in memory
        make(&d, "pc", "look,get,note,run").unwrap();
        assert_eq!(k.session(&sid), None, "a token made again under the same name is not the old one");
        assert!(same("abc", "abc") && !same("abc", "abd") && !same("abc", "ab"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
