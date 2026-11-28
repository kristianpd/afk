//! What people said of things, and the sets they made: plain TSV in afk's home under `serve/`, keyed by id, read by
//! the server and the command line alike. Every name is checked before it touches the disk.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const MOST_TAGS: usize = 20;
pub const TAG_LEN: usize = 40;
pub const CALLED_LEN: usize = 60;
pub const SET_LEN: usize = 60;
pub const ROLE_LEN: usize = 40;
pub const NOTE_LEN: usize = 200;

/// A person's words on one short line: no tabs, line breaks or `|`, single spaces; None when empty or too long.
pub fn said(s: &str, most: usize) -> Option<String> {
    let t = s.split(|c: char| c.is_whitespace() || c.is_control() || c == '|').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    (!t.is_empty() && t.chars().count() <= most).then_some(t)
}
/// A set's name: letters, digits, `-` and `_`, at most 60.
pub fn set_ok(n: &str) -> bool { !n.is_empty() && n.len() <= SET_LEN && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') }
/// An id as afk prints it.
pub fn id_ok(s: &str) -> bool { s.len() == 8 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) }

#[derive(Default, Clone)]
pub struct Notes { pub tags: BTreeMap<String, Vec<String>>, pub called: BTreeMap<String, String>, pub hidden: BTreeSet<String> }

pub fn dir(home: &Path) -> PathBuf { home.join("serve") }
fn lines(p: &Path) -> Vec<Vec<String>> { std::fs::read_to_string(p).unwrap_or_default().lines().map(|l| l.split('\t').map(String::from).collect()).collect() }

impl Notes {
    /// What is kept; a damaged line is passed over.
    pub fn read(home: &Path) -> Notes {
        let d = dir(home);
        let mut n = Notes::default();
        for c in lines(&d.join("tags.tsv")) {
            if c.len() != 2 || !id_ok(&c[0]) { continue; }
            let v: Vec<String> = c[1].split('|').filter_map(|t| said(t, TAG_LEN)).take(MOST_TAGS).collect();
            if !v.is_empty() { n.tags.insert(c[0].clone(), v); }
        }
        for c in lines(&d.join("called.tsv")) { if c.len() == 2 && id_ok(&c[0]) { if let Some(s) = said(&c[1], CALLED_LEN) { n.called.insert(c[0].clone(), s); } } }
        for c in lines(&d.join("hidden.tsv")) { if c.len() == 1 && id_ok(&c[0]) { n.hidden.insert(c[0].clone()); } }
        n
    }
    pub fn save(&self, home: &Path) -> Result<(), String> {
        let d = dir(home);
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        let w = |f: &str, t: String| crate::util::write_atomic(&d.join(f), t.as_bytes()).map_err(|e| format!("{f}: {e}"));
        w("tags.tsv", self.tags.iter().map(|(k, v)| format!("{k}\t{}\n", v.join("|"))).collect())?;
        w("called.tsv", self.called.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect())?;
        w("hidden.tsv", self.hidden.iter().map(|k| format!("{k}\n")).collect())
    }
    /// Tags as a person gives them, checked: each at most 40 letters, at most 20, the same one once.
    pub fn check_tags(v: &[String]) -> Result<Vec<String>, String> {
        let mut out: Vec<String> = Vec::new();
        for t in v {
            let s = said(t, TAG_LEN).ok_or(format!("a tag is 1 to {TAG_LEN} letters, without tabs or |"))?;
            if !out.iter().any(|o| o.eq_ignore_ascii_case(&s)) { out.push(s); }
        }
        if out.len() > MOST_TAGS { return Err(format!("a thing holds at most {MOST_TAGS} tags")); }
        Ok(out)
    }
}

/// One role of a set: the thing in it (None: still to fill), or left empty on purpose.
#[derive(Clone, Debug, PartialEq)]
pub struct Role { pub role: String, pub id: Option<String>, pub none: bool, pub by: String, pub when: u64, pub note: String }
#[derive(Clone, Debug, Default)]
pub struct Set { pub name: String, pub roles: Vec<Role> }
impl Set {
    pub fn changed(&self) -> u64 { self.roles.iter().map(|r| r.when).max().unwrap_or(0) }
    pub fn by(&self) -> String { self.roles.iter().max_by_key(|r| r.when).map(|r| r.by.clone()).unwrap_or_default() }
}
/// A role's name: a person's words, at most 40 letters, and no `/` (it is part of an address).
pub fn role_ok(r: &str) -> Option<String> { said(r, ROLE_LEN).filter(|r| !r.contains(['/', '='])) }

/// Every set, in the order its roles were first written. `sets.tsv`: set, role, id (or `none`, or empty), by, when, note.
pub fn sets(home: &Path) -> Vec<Set> {
    let mut out: Vec<Set> = Vec::new();
    for c in lines(&dir(home).join("sets.tsv")) {
        if c.len() != 6 || !set_ok(&c[0]) { continue; }
        let Some(role) = role_ok(&c[1]) else { continue };
        let (id, none) = match c[2].as_str() { "none" => (None, true), "" => (None, false), x if id_ok(x) => (Some(x.to_string()), false), _ => continue };
        let r = Role { role, id, none, by: c[3].clone(), when: c[4].parse().unwrap_or(0), note: c[5].clone() };
        match out.iter_mut().find(|s| s.name == c[0]) {
            Some(s) => match s.roles.iter_mut().find(|x| x.role == r.role) { Some(x) => *x = r, None => s.roles.push(r) },
            None => out.push(Set { name: c[0].clone(), roles: vec![r] }),
        }
    }
    out
}
/// One writer of sets in this process at a time: the server's callers and a command it runs.
static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn writing() -> std::sync::MutexGuard<'static, ()> { WRITING.lock().unwrap_or_else(|e| e.into_inner()) }
pub fn save_sets(home: &Path, all: &[Set]) -> Result<(), String> {
    let d = dir(home);
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let t: String = all.iter().flat_map(|s| s.roles.iter().map(move |r| format!("{}\t{}\t{}\t{}\t{}\t{}\n", s.name, r.role, if r.none { "none" } else { r.id.as_deref().unwrap_or("") }, r.by, r.when, r.note))).collect();
    crate::util::write_atomic(&d.join("sets.tsv"), t.as_bytes()).map_err(|e| format!("sets.tsv: {e}"))
}
/// One set by name.
pub fn set(home: &Path, name: &str) -> Option<Set> { sets(home).into_iter().find(|s| s.name == name) }
/// Puts a role in a set (making the set), replacing what that role held.
pub fn put_role(home: &Path, name: &str, r: Role) -> Result<Set, String> {
    if !set_ok(name) { return Err("a set's name is letters, digits, - and _, at most 60".into()); }
    let _w = writing();
    let mut all = sets(home);
    let i = match all.iter().position(|s| s.name == name) { Some(i) => i, None => { all.push(Set { name: name.into(), roles: vec![] }); all.len() - 1 } };
    match all[i].roles.iter_mut().find(|x| x.role == r.role) { Some(x) => *x = r, None => all[i].roles.push(r) }
    save_sets(home, &all)?;
    Ok(all[i].clone())
}
/// A whole set at once, replacing what it held (no roles: the set is gone).
pub fn put_set(home: &Path, name: &str, roles: Vec<Role>) -> Result<Set, String> {
    if !set_ok(name) { return Err("a set's name is letters, digits, - and _, at most 60".into()); }
    let _w = writing();
    let mut all = sets(home);
    let s = Set { name: name.into(), roles };
    match all.iter_mut().find(|x| x.name == name) { Some(x) => *x = s.clone(), None => all.push(s.clone()) }
    all.retain(|x| !x.roles.is_empty());
    save_sets(home, &all)?;
    Ok(s)
}
/// Takes a role out; None when there was no such set.
pub fn drop_role(home: &Path, name: &str, role: &str) -> Result<Option<Set>, String> {
    let _w = writing();
    let mut all = sets(home);
    let Some(s) = all.iter_mut().find(|s| s.name == name) else { return Ok(None) };
    s.roles.retain(|r| r.role != role);
    let s = s.clone();
    save_sets(home, &all)?;
    Ok(Some(s))
}
pub fn drop_set(home: &Path, name: &str) -> Result<bool, String> {
    let _w = writing();
    let mut all = sets(home);
    let n = all.len();
    all.retain(|s| s.name != name);
    if all.len() == n { return Ok(false); }
    save_sets(home, &all)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notes_and_sets_keep_only_what_is_well_formed() {
        let h = std::env::temp_dir().join(format!("afk-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&h);
        let mut n = Notes::default();
        n.tags.insert("0000abcd".into(), Notes::check_tags(&["getaway  car".into(), "Getaway car".into(), "blue".into()]).unwrap());
        n.hidden.insert("0000abce".into());
        n.save(&h).unwrap();
        let m = Notes::read(&h);
        assert_eq!(m.tags["0000abcd"], vec!["getaway car", "blue"]);
        assert!(m.hidden.contains("0000abce"));
        assert!(Notes::check_tags(&["a|b".into()]).unwrap() == vec!["a b"]);
        assert!(Notes::check_tags(&["x".repeat(41)]).is_err() && Notes::check_tags(&(0..21).map(|i| i.to_string()).collect::<Vec<_>>()).is_err());
        assert!(!set_ok("../x") && !set_ok("") && set_ok("roadside-camp"));
        assert!(role_ok("a/b").is_none() && role_ok("fire sound").is_some());
        let r = |role: &str, id: Option<&str>| Role { role: role.into(), id: id.map(String::from), none: false, by: "mac".into(), when: 5, note: String::new() };
        put_role(&h, "camp", r("tent", Some("0000abcd"))).unwrap();
        put_role(&h, "camp", r("fire", None)).unwrap();
        let s = put_role(&h, "camp", r("tent", Some("0000abce"))).unwrap();
        assert_eq!(s.roles.len(), 2);
        assert_eq!(s.roles[0].id.as_deref(), Some("0000abce"));
        assert!(put_role(&h, "a b", r("tent", None)).is_err());
        assert_eq!(drop_role(&h, "camp", "fire").unwrap().map(|s| s.roles.len()), Some(1));
        assert!(drop_set(&h, "camp").unwrap() && set(&h, "camp").is_none());
        let _ = std::fs::remove_dir_all(&h);
    }
}
