//! What one game has said about assets. Kept in the game's own folder, in plain text, so it can be committed.
use crate::util::*;
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const REASONS: &[&str] = &["thing", "look", "size", "broken", "need"];

/// The nearest `.afk` folder at or above here (the index folder itself does not count).
pub fn find() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    let h = home();
    cwd.ancestors().map(|a| a.join(".afk")).find(|p| p.is_dir() && *p != h)
}
/// The project's folder, made at the root of the repository (or here) the first time something is noted.
pub fn ensure() -> Result<PathBuf, String> {
    if let Some(p) = find() { return Ok(p); }
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let root = cwd.ancestors().find(|a| a.join(".git").exists()).unwrap_or(&cwd);
    let p = root.join(".afk");
    if p == home() { return Err("this folder is where the index lives; run this inside a game".into()); }
    std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
    Ok(p)
}
pub fn note(verb: &str, id: &str, name: &str, why: &str, text: &str, more: &[&str]) -> Result<PathBuf, String> {
    let p = ensure()?.join("log.tsv");
    let c = |s: &str| s.replace(['\t', '\n', '\r'], " ");
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&p).map_err(|e| e.to_string())?;
    let more: String = more.iter().map(|m| format!("\t{}", c(m))).collect();
    writeln!(f, "{t}\t{verb}\t{id}\t{}\t{why}\t{}{more}", c(name), c(text)).map_err(|e| e.to_string())?;
    Ok(p)
}
/// Ids this game turned down for good. "need" only says it was wrong for one need, so it stays findable.
pub fn rejected(dir: Option<&Path>) -> HashSet<String> {
    let mut out = HashSet::new();
    let t = dir.and_then(|d| std::fs::read_to_string(d.join("log.tsv")).ok()).unwrap_or_default();
    for l in t.lines() {
        let c: Vec<&str> = l.split('\t').collect();
        match c.get(1) {
            Some(&"reject") if c.len() > 4 && c[4] != "need" => { out.insert(c[2].to_string()); }
            Some(&"unreject") if c.len() > 2 => { out.remove(c[2]); }
            _ => {}
        }
    }
    out
}

/// A look is a named set of picks, such as `hud` or `desert`. Picks are suggestions until somebody approves them.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick { pub id: String, pub look: String, pub name: String, pub note: String, pub approved: bool, pub key: String, pub side: usize, pub border: Option<[usize; 4]> }
/// Letters, digits, - and _ only.
pub fn plain(s: &str) -> String { s.chars().filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_')).collect() }
/// `left,top,right,bottom` in pixels.
/// A file name of one part, with nothing in it that means something to a file system.
pub fn file(s: &str) -> String { let t: String = s.chars().map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c }).collect(); if t.trim_matches(['.', ' ']).is_empty() { "_".into() } else { t } }
pub fn border(s: &str) -> Option<[usize; 4]> {
    let v: Vec<usize> = s.split(',').map(|n| n.trim().parse().ok()).collect::<Option<_>>()?;
    v.try_into().ok()
}
pub fn picks(dir: Option<&Path>, look: Option<&str>) -> Vec<Pick> {
    let mut v: Vec<Pick> = Vec::new();
    let t = dir.and_then(|d| std::fs::read_to_string(d.join("log.tsv")).ok()).unwrap_or_default();
    for l in t.lines() {
        let c: Vec<&str> = l.split('\t').collect();
        if c.len() < 6 || !matches!(c[1], "pick" | "unpick" | "approve") { continue; }
        // the log is plain text anybody may have written, and a key becomes a file name
        let key = c.get(6).map(|k| plain(k)).unwrap_or_default();
        let side = c.get(7).and_then(|s| s.parse().ok()).unwrap_or(0);
        let border = c.get(8).and_then(|s| border(s)).filter(|b| b.iter().all(|n| *n <= 16384));
        let old = v.iter().position(|p| p.id == c[2] && p.look == c[4]);
        match (c[1], old) {
            ("unpick", Some(i)) => { v.remove(i); }
            ("unpick", None) => {}
            (verb, Some(i)) => { if verb == "approve" { v[i].approved = true; } if !c[5].is_empty() { v[i].note = c[5].into(); } if !key.is_empty() { v[i].key = key; } if side > 0 { v[i].side = side; } if border.is_some() { v[i].border = border; } }
            (verb, None) => v.push(Pick { id: c[2].into(), look: c[4].into(), name: c[3].into(), note: c[5].into(), approved: verb == "approve", key, side, border }),
        }
    }
    v.retain(|p| look.is_none_or(|l| l == p.look));
    v
}
