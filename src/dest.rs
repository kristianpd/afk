//! Where `get`, the engine writers and `migrate` write: one policy for every file they put in a destination.
//! A file goes under DEST and nowhere else, also where a link on its way would lead; a file that is there is
//! kept unless `force`; a credit is added to its file, never written over it; afk's own lists and reports
//! (sprites.json, migration.txt, .afk/assets.tsv) are afk's to replace, under DEST like the rest.
use std::io::Write;
use std::path::{Component, Path, PathBuf};

/// Says why `p` may not be written for DEST: it is not under DEST, or a link on its way leads out of it, or
/// something not a folder is where a folder must be, or a folder where the file goes.
pub fn check(dest: &Path, p: &Path) -> Result<(), String> {
    let rel = p.strip_prefix(dest).map_err(|_| format!("{}: not under {}", p.display(), dest.display()))?;
    let parts: Vec<_> = rel.components().collect();
    if parts.is_empty() || parts.iter().any(|c| !matches!(c, Component::Normal(_))) { return Err(format!("{}: not a place under {}", p.display(), dest.display())); }
    let Ok(top) = std::fs::canonicalize(dest) else { return Ok(()) }; // DEST is still to be made, so nothing in it is
    let mut at = top.clone();
    for (i, c) in parts.iter().enumerate() {
        let next = at.join(c);
        let last = i + 1 == parts.len();
        let m = match std::fs::symlink_metadata(&next) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(format!("{}: {e}", next.display())),
        };
        at = if m.file_type().is_symlink() {
            let to = std::fs::canonicalize(&next).map_err(|_| format!("{}: a link that leads nowhere", next.display()))?;
            if !to.starts_with(&top) { return Err(format!("{}: a link that leads out of {}", next.display(), dest.display())); }
            to
        } else { next };
        let dir = std::fs::metadata(&at).map(|m| m.is_dir()).unwrap_or(false);
        if !last && !dir { return Err(format!("{}: not a folder", at.display())); }
        if last && dir { return Err(format!("{}: a folder where a file goes", at.display())); }
    }
    Ok(())
}

fn made(dest: &Path, p: &Path) -> Result<(), String> {
    check(dest, p)?;
    in_no_source(p)?;
    if let Some(d) = p.parent() { std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?; }
    // a folder made on the way is checked again: nothing may have put a link there in the meantime
    check(dest, p)
}

/// A folder under DEST.
pub fn folder(dest: &Path, p: &Path) -> Result<(), String> {
    let rel = p.strip_prefix(dest).map_err(|_| format!("{}: not under {}", p.display(), dest.display()))?;
    if rel.components().any(|c| !matches!(c, Component::Normal(_))) { return Err(format!("{}: not a place under {}", p.display(), dest.display())); }
    let probe = p.join("x");
    check(dest, &probe)?;
    in_no_source(&probe)?;
    std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
    check(dest, &probe)
}

/// Writes `b` at `p` under DEST: true when written, false when a file was there and `force` was not given.
pub fn write(dest: &Path, p: &Path, b: &[u8], force: bool) -> Result<bool, String> {
    made(dest, p)?;
    // a file written over is a new one: what is hard linked to the old one elsewhere is not changed
    if force { crate::util::write_atomic(p, b).map_err(|e| format!("{}: {e}", p.display()))?; return Ok(true); }
    match std::fs::OpenOptions::new().write(true).create_new(true).open(p) {
        Ok(mut f) => f.write_all(b).map_err(|e| format!("{}: {e}", p.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(format!("{}: {e}", p.display())),
    }
    Ok(true)
}

/// Copies the file `from` to `p` under DEST, as `write` does. A file is never copied onto itself.
pub fn copy(dest: &Path, p: &Path, from: &Path, force: bool) -> Result<bool, String> {
    made(dest, p)?;
    if same_file(from, p) { return Err(format!("{}: it is the file it would be copied from", p.display())); }
    let mut src = std::fs::File::open(from).map_err(|e| format!("{}: {e}", from.display()))?;
    if force {
        crate::util::replace(p, &mut |f| std::io::copy(&mut src, f).map(|_| ())).map_err(|e| format!("{}: {e}", p.display()))?;
        return Ok(true);
    }
    let f = match std::fs::OpenOptions::new().write(true).create_new(true).open(p) {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(false),
        f => f,
    };
    let mut f = f.map_err(|e| format!("{}: {e}", p.display()))?;
    std::io::copy(&mut src, &mut f).map_err(|e| format!("{}: {e}", from.display()))?;
    Ok(true)
}

/// afk's own file at `p` under DEST, replaced whole or not at all.
pub fn own(dest: &Path, p: &Path, b: &[u8]) -> Result<(), String> {
    made(dest, p)?;
    crate::util::write_atomic(p, b).map_err(|e| format!("{}: {e}", p.display()))
}

/// A line added to the end of a file, once: a credit. `dest` is where the file must be, when afk chose it; a
/// file the caller named (`--credits FILE`) is theirs.
pub fn add_line(dest: Option<&Path>, p: &Path, l: &str) -> Result<(), String> {
    match dest { Some(d) => made(d, p)?, None => { in_no_source(p)?; if let Some(d) = p.parent().filter(|d| !d.as_os_str().is_empty()) { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; } } }
    let t = std::fs::read_to_string(p).unwrap_or_default();
    if t.lines().any(|x| x == l) { return Ok(()); }
    let sep = if t.is_empty() || t.ends_with('\n') { "" } else { "\n" };
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    f.write_all(format!("{sep}{l}\n").as_bytes()).map_err(|e| format!("{}: {e}", p.display()))
}

/// Whether two paths are one file, through links and hard links.
fn same_file(a: &Path, b: &Path) -> bool {
    let (Ok(x), Ok(y)) = (std::fs::metadata(a), std::fs::metadata(b)) else { return false };
    #[cfg(unix)]
    { use std::os::unix::fs::MetadataExt; if x.dev() == y.dev() && x.ino() == y.ino() { return true; } }
    let _ = (x, y);
    matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
}

/// A path as it really is: absolute, each link on it that is there resolved, `.` and `..` taken as the system takes them.
pub fn real(p: &Path) -> PathBuf {
    let mut at = PathBuf::new();
    for c in absolute(p).components() {
        match c {
            Component::ParentDir => { at.pop(); }
            Component::CurDir => {}
            c => { at.push(c); if let Ok(r) = std::fs::canonicalize(&at) { at = r; } }
        }
    }
    at
}

/// Refuses a place to write that is at, under or above a source folder (`afk add`), or one of `more` (name and
/// folder): the library is read only. Compared as real paths, through links.
pub fn not_a_source(p: &Path, more: &[(String, PathBuf)]) -> Result<(), String> {
    let d = real(p);
    let all = crate::index::sources().into_iter().map(|s| (s.name, s.path)).chain(more.iter().cloned());
    for (name, s) in all {
        let s = real(&s);
        let how = if d == s { "is" } else if d.starts_with(&s) { "is in" } else if s.starts_with(&d) { "holds" } else { continue };
        return Err(format!("{}: {how} the source folder {name}; afk never writes to a source", p.display()));
    }
    Ok(())
}

/// The net under every write: a file is never put at or under a source folder, wherever DEST is.
fn in_no_source(p: &Path) -> Result<(), String> {
    let d = real(p);
    match crate::index::sources().into_iter().find(|s| d.starts_with(real(&s.path))) {
        Some(s) => Err(format!("{}: in the source folder {}; afk never writes to a source", p.display(), s.name)),
        None => Ok(()),
    }
}

/// DEST as the writers hold it: absolute, so a path under it is under it.
pub fn absolute(p: &Path) -> PathBuf { if p.is_absolute() { p.into() } else { std::env::current_dir().unwrap_or_default().join(p) } }

#[cfg(test)]
mod tests {
    use super::*;
    fn fresh(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("afk-dest-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::canonicalize(&d).unwrap()
    }

    #[test]
    fn a_file_is_kept_unless_forced() {
        let d = fresh("keep");
        let p = d.join("a/b.txt");
        assert!(write(&d, &p, b"one", false).unwrap());
        assert!(!write(&d, &p, b"two", false).unwrap());
        assert_eq!(std::fs::read(&p).unwrap(), b"one");
        assert!(write(&d, &p, b"two", true).unwrap());
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert!(write(&d, &d.join("../x"), b"", true).is_err());
        assert!(write(&d, Path::new("/tmp/afk-not-under"), b"", true).is_err());
        add_line(Some(&d), &d.join("CREDITS.md"), "- a").unwrap();
        add_line(Some(&d), &d.join("CREDITS.md"), "- b").unwrap();
        add_line(Some(&d), &d.join("CREDITS.md"), "- a").unwrap();
        assert_eq!(std::fs::read_to_string(d.join("CREDITS.md")).unwrap(), "- a\n- b\n");
        // a file is never copied onto itself, with --force or without
        assert!(copy(&d, &p, &p, true).is_err() && copy(&d, &d.join("a/../a/b.txt"), &p, true).is_err());
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert_eq!(real(&d.join("a/new/../b.txt")), d.join("a/b.txt"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_link_never_leads_a_write_out_of_dest() {
        let (d, away) = (fresh("link"), fresh("link-away"));
        std::fs::write(away.join("theirs.txt"), b"theirs").unwrap();
        std::os::unix::fs::symlink(&away, d.join("out")).unwrap();
        std::os::unix::fs::symlink(away.join("theirs.txt"), d.join("file.txt")).unwrap();
        std::fs::create_dir_all(d.join("in")).unwrap();
        std::os::unix::fs::symlink(d.join("in"), d.join("inside")).unwrap();
        assert!(write(&d, &d.join("out/x.txt"), b"x", true).is_err());
        assert!(copy(&d, &d.join("out/deep/x.txt"), &away.join("theirs.txt"), false).is_err());
        assert!(write(&d, &d.join("file.txt"), b"mine", true).is_err());
        assert!(add_line(Some(&d), &d.join("out/CREDITS.md"), "- x").is_err());
        assert!(folder(&d, &d.join("out/made")).is_err());
        assert_eq!(std::fs::read_dir(&away).unwrap().count(), 1);
        assert_eq!(std::fs::read(away.join("theirs.txt")).unwrap(), b"theirs");
        // a link that stays in DEST is a folder of DEST
        assert!(write(&d, &d.join("inside/x.txt"), b"x", false).unwrap());
        assert!(d.join("in/x.txt").is_file());
        std::fs::remove_dir_all(&d).unwrap();
        std::fs::remove_dir_all(&away).unwrap();
    }
}
