//! A POSIX ustar archive, written and read by hand. Regular files only; an
//! archive from outside is checked whole before anything is written.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const BLOCK: usize = 512;

/// One header block: name, prefix, size, type flag, with the checksum filled in.
fn header(name: &str, prefix: &str, size: u64, flag: u8) -> [u8; BLOCK] {
    let mut h = [0u8; BLOCK];
    h[..name.len()].copy_from_slice(name.as_bytes());
    h[100..108].copy_from_slice(b"0000644\0");
    h[108..116].copy_from_slice(b"0000000\0");
    h[116..124].copy_from_slice(b"0000000\0");
    h[124..136].copy_from_slice(format!("{:011o}\0", size).as_bytes());
    h[136..148].copy_from_slice(b"00000000000\0");
    h[156] = flag;
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    h[345..345 + prefix.len()].copy_from_slice(prefix.as_bytes());
    let sum = checksum(&h);
    h[148..156].copy_from_slice(format!("{:06o}\0 ", sum).as_bytes());
    h
}

/// The sum of a header's bytes with the checksum field taken as spaces.
fn checksum(h: &[u8]) -> u64 {
    h.iter().enumerate().map(|(i, &b)| if (148..156).contains(&i) { 32 } else { b as u64 }).sum()
}

/// A path that is relative, with `/` only, and no empty, `.` or `..` component.
fn clean(name: &str) -> Result<(), String> {
    if name.is_empty() || name.starts_with('/') || name.contains('\\') || name.contains('\0') {
        return Err(format!("bad path: {:?}", name));
    }
    for (i, c) in name.split('/').enumerate() {
        let b = c.as_bytes();
        let drive = i == 0 && b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
        if c.is_empty() || c == "." || c == ".." || drive {
            return Err(format!("bad path: {:?}", name));
        }
    }
    Ok(())
}

/// Splits a long path at a `/` into prefix (up to 155 bytes) and name (up to 100).
fn split(path: &str) -> Result<(&str, &str), String> {
    if path.len() <= 100 {
        return Ok(("", path));
    }
    for (i, _) in path.match_indices('/') {
        if i <= 155 && path.len() - i - 1 <= 100 {
            return Ok((&path[..i], &path[i + 1..]));
        }
    }
    Err(format!("path too long for tar: {:?}", path))
}

/// Makes a tar of these files: relative `/` paths and their bytes.
pub fn write(entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    for (path, data) in entries {
        clean(path)?;
        let (prefix, name) = split(path)?;
        if data.len() as u64 > 0o77777777777 {
            return Err(format!("file too big for tar: {:?}", path));
        }
        out.extend_from_slice(&header(name, prefix, data.len() as u64, b'0'));
        out.extend_from_slice(data);
        out.resize(out.len().div_ceil(BLOCK) * BLOCK, 0);
    }
    out.resize(out.len() + 2 * BLOCK, 0);
    Ok(out)
}

/// A text field up to its first NUL.
fn field(b: &[u8]) -> &[u8] {
    &b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]
}

/// An octal number field; the GNU base-256 form is refused.
fn octal(b: &[u8]) -> Result<u64, String> {
    if b.first().is_some_and(|c| c & 0x80 != 0) {
        return Err("damaged archive: size form not read".into());
    }
    let mut n: u64 = 0;
    let mut seen = false;
    for &c in b {
        match c {
            b'0'..=b'7' => {
                n = n.checked_mul(8).and_then(|n| n.checked_add((c - b'0') as u64))
                    .ok_or("damaged archive: number too big")?;
                seen = true;
            }
            b' ' if !seen => {}
            b' ' | 0 => break,
            _ => return Err("damaged archive: bad number".into()),
        }
    }
    Ok(n)
}

struct Item {
    rel: String,
    dir: bool,
    start: usize,
    size: usize,
}

/// Reads and checks every header; nothing is written.
fn scan(tar: &[u8], most: u64) -> Result<Vec<Item>, String> {
    let mut items = Vec::new();
    let mut at = 0usize;
    let mut total: u64 = 0;
    loop {
        let left = tar.len() - at;
        if left == 0 {
            break;
        }
        if left < BLOCK {
            return Err("damaged archive: truncated".into());
        }
        let h = &tar[at..at + BLOCK];
        if h.iter().all(|&b| b == 0) {
            break;
        }
        if octal(&h[148..156])? != checksum(h) {
            return Err("damaged archive: bad checksum".into());
        }
        let text = |b: &[u8]| String::from_utf8(field(b).to_vec()).map_err(|_| "damaged archive: name is not text".to_string());
        let (name, prefix) = (text(&h[..100])?, text(&h[345..500])?);
        let mut rel = if prefix.is_empty() { name } else { format!("{}/{}", prefix, name) };
        let flag = h[156];
        let shown = rel.clone();
        let dir = match flag {
            b'0' | 0 => false,
            b'5' => true,
            _ => return Err(format!("entry not taken (type {:?}): {:?}", flag as char, shown)),
        };
        if dir && rel.ends_with('/') {
            rel.pop();
        }
        clean(&rel)?;
        let size = octal(&h[124..136])?;
        let body = at + BLOCK;
        let room = (tar.len() - body) as u64;
        if size.div_ceil(BLOCK as u64).saturating_mul(BLOCK as u64) > room {
            return Err(format!("damaged archive: {:?} runs past the end", shown));
        }
        if !dir {
            total = total.checked_add(size).ok_or("archive too big")?;
            if total > most {
                return Err(format!("archive over {} bytes", most));
            }
        }
        let size = size as usize;
        items.push(Item { rel, dir, start: body, size });
        at = body + size.div_ceil(BLOCK) * BLOCK;
    }
    Ok(items)
}

/// Checks that no part of `rel` under `dest` is a symlink or a file in the way.
/// Says whether the whole path is already there.
fn under(dest: &Path, rel: &str, dir: bool) -> Result<bool, String> {
    let mut p = dest.to_path_buf();
    let parts: Vec<&str> = rel.split('/').collect();
    for (i, c) in parts.iter().enumerate() {
        p.push(c);
        match fs::symlink_metadata(&p) {
            Ok(m) if m.file_type().is_symlink() => return Err(format!("symlink in the way: {}", p.display())),
            Ok(m) => {
                let last = i + 1 == parts.len();
                if !last && !m.is_dir() {
                    return Err(format!("not a folder: {}", p.display()));
                }
                if last && m.is_dir() != dir {
                    return Err(format!("wrong kind in the way: {}", p.display()));
                }
                if last {
                    return Ok(true);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(format!("{}: {}", p.display(), e)),
        }
    }
    Ok(false)
}

/// Writes each regular file of an untrusted tar under `dest`; says for each
/// whether it was written or kept (already there, no `force`). The whole
/// archive is checked first, so a bad one writes nothing. `most` bounds the
/// bytes of all files together. A file `aside` takes is not written but handed back with its bytes.
pub fn unpack(tar: &[u8], dest: &Path, force: bool, most: u64, aside: &dyn Fn(&str) -> bool) -> Result<(Vec<(PathBuf, bool)>, Vec<(String, Vec<u8>)>), String> {
    let items = scan(tar, most)?;
    let (set, items): (Vec<Item>, Vec<Item>) = items.into_iter().partition(|it| !it.dir && aside(&it.rel));
    let set = set.into_iter().map(|it| (it.rel, tar[it.start..it.start + it.size].to_vec())).collect();
    for it in &items {
        under(dest, &it.rel, it.dir)?;
    }
    let mut done = Vec::new();
    for it in &items {
        let exists = under(dest, &it.rel, it.dir)?;
        let path = dest.join(&it.rel);
        if it.dir {
            fs::create_dir_all(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
            continue;
        }
        if exists && !force {
            done.push((path, false));
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {}", parent.display(), e))?;
        }
        let data = &tar[it.start..it.start + it.size];
        let put = if force {
            fs::write(&path, data)
        } else {
            match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut f) => f.write_all(data),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    done.push((path, false));
                    continue;
                }
                Err(e) => Err(e),
            }
        };
        put.map_err(|e| format!("{}: {}", path.display(), e))?;
        done.push((path, true));
    }
    Ok((done, set))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("afk-tar-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// An archive from raw entries (name, type flag, data), names unchecked.
    fn raw(items: &[(&str, u8, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        for (n, f, d) in items {
            out.extend_from_slice(&header(n, "", d.len() as u64, *f));
            out.extend_from_slice(d);
            out.resize(out.len().div_ceil(BLOCK) * BLOCK, 0);
        }
        out.resize(out.len() + 2 * BLOCK, 0);
        out
    }

    fn count(d: &Path) -> usize {
        fs::read_dir(d).map(|r| r.count()).unwrap_or(0)
    }

    #[test]
    fn round_trip() {
        let d = fresh("round");
        let long = format!("{}/{}/f.txt", "a".repeat(60), "b".repeat(60));
        let es = vec![
            ("one.txt".to_string(), b"hello".to_vec()),
            ("dir/sub/two.bin".to_string(), vec![7u8; 1000]),
            (long.clone(), b"long".to_vec()),
            ("empty".to_string(), vec![]),
        ];
        let t = write(&es).unwrap();
        assert_eq!(t.len() % BLOCK, 0);
        let got = unpack(&t, &d, false, 1 << 20, &|_| false).unwrap().0;
        assert_eq!(got.len(), 4);
        assert!(got.iter().all(|g| g.1));
        for (p, data) in &es {
            assert_eq!(&fs::read(d.join(p)).unwrap(), data);
        }
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn write_refuses() {
        for bad in ["", "/a", "a/../b", "a/./b", "a\\b", "a\0b", "a//b", "a/", "./a", "C:/x"] {
            assert!(write(&[(bad.to_string(), vec![])]).is_err(), "{:?}", bad);
        }
        assert!(write(&[("x".repeat(300), vec![])]).is_err());
    }

    #[test]
    fn existing_kept_unless_force() {
        let d = fresh("force");
        fs::write(d.join("a"), b"old").unwrap();
        let t = write(&[("a".to_string(), b"new".to_vec())]).unwrap();
        let got = unpack(&t, &d, false, 100, &|_| false).unwrap().0;
        assert_eq!(got, vec![(d.join("a"), false)]);
        assert_eq!(fs::read(d.join("a")).unwrap(), b"old");
        let got = unpack(&t, &d, true, 100, &|_| false).unwrap().0;
        assert_eq!(got, vec![(d.join("a"), true)]);
        assert_eq!(fs::read(d.join("a")).unwrap(), b"new");
        fs::remove_dir_all(&d).unwrap();
    }

    fn refused(name: &str, tar: Vec<u8>, most: u64) {
        let d = fresh(name);
        assert!(unpack(&tar, &d, true, most, &|_| false).is_err(), "{}", name);
        assert_eq!(count(&d), 0, "{} wrote something", name);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn bad_names_refused() {
        // A good file first: the bad one after it must stop everything.
        for (n, bad) in [("dotdot", "../x"), ("abs", "/etc/x"), ("dot", "a/./b"), ("back", "a\\b"), ("drive", "C:/x"), ("empty", "a//b")] {
            refused(n, raw(&[("ok", b'0', b"1"), (bad, b'0', b"x")]), 100);
        }
    }

    #[test]
    fn bad_types_refused() {
        for (n, f) in [("sym", b'2'), ("hard", b'1'), ("dev", b'3'), ("fifo", b'6'), ("pax", b'x'), ("gnu", b'L')] {
            refused(n, raw(&[("ok", b'0', b"1"), ("l", f, b"")]), 100);
        }
    }

    #[test]
    fn damage_refused() {
        let good = raw(&[("ok", b'0', b"1"), ("b", b'0', b"2")]);
        let mut bad = good.clone();
        bad[0] ^= 1;
        refused("sum", bad, 100);
        refused("cut", good[..BLOCK + 100].to_vec(), 100);
        refused("cut2", good[..BLOCK * 3 + 10].to_vec(), 100);
        let mut big = good.clone();
        big[124..136].copy_from_slice(b"00000100000\0");
        let sum = checksum(&big[..BLOCK]);
        big[148..156].copy_from_slice(format!("{:06o}\0 ", sum).as_bytes());
        refused("size", big, u64::MAX);
        refused("most", good, 1);
    }

    #[cfg(unix)]
    #[test]
    fn planted_symlink_refused() {
        let d = fresh("link");
        let away = fresh("link-away");
        std::os::unix::fs::symlink(&away, d.join("link")).unwrap();
        let t = raw(&[("fine", b'0', b"1"), ("link/x", b'0', b"x")]);
        assert!(unpack(&t, &d, true, 100, &|_| false).is_err());
        assert_eq!(count(&away), 0);
        assert!(!d.join("fine").exists());
        fs::remove_dir_all(&d).unwrap();
        fs::remove_dir_all(&away).unwrap();
    }
}
