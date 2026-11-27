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
pub fn ensure(cx: &crate::ctx::Ctx) -> Result<PathBuf, String> {
    if let Some(p) = &cx.project { return Ok(p.clone()); }
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let root = cwd.ancestors().find(|a| a.join(".git").exists()).unwrap_or(&cwd);
    let p = root.join(".afk");
    if p == home() { return Err("this folder is where the index lives; run this inside a game".into()); }
    std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
    Ok(p)
}
pub fn note(cx: &crate::ctx::Ctx, verb: &str, id: &str, name: &str, why: &str, text: &str, more: &[&str]) -> Result<PathBuf, String> {
    let p = ensure(cx)?.join("log.tsv");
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

/// Letters, digits, - and _ only.
pub fn plain(s: &str) -> String { s.chars().filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_')).collect() }
/// A file name of one part, with nothing in it that means something to a file system.
pub fn file(s: &str) -> String { let t: String = s.chars().map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c }).collect(); if t.trim_matches(['.', ' ']).is_empty() { "_".into() } else { t } }
