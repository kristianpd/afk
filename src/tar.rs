//! A POSIX ustar archive, written and read by hand. Regular files only; an
//! archive from outside is checked whole before anything is written.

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

/// Makes a tar of these files: relative `/` paths and their bytes. What `send` streams is checked against it.
#[cfg(test)]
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

/// What one file of a streamed tar holds: bytes at hand, or a file on disk of this many bytes.
pub enum Part {
    Bytes(Vec<u8>),
    File(PathBuf, u64),
}
impl Part {
    fn len(&self) -> u64 {
        match self { Part::Bytes(b) => b.len() as u64, Part::File(_, n) => *n }
    }
}

/// How long the tar of these files is, every name checked as `write` checks it: known before a byte is sent.
pub fn length(entries: &[(String, Part)]) -> Result<u64, String> {
    let mut n = 2 * BLOCK as u64;
    for (path, data) in entries {
        clean(path)?;
        split(path)?;
        if data.len() > 0o77777777777 {
            return Err(format!("file too big for tar: {:?}", path));
        }
        n += BLOCK as u64 + data.len().div_ceil(BLOCK as u64) * BLOCK as u64;
    }
    Ok(n)
}

/// Writes the tar of these files to `w` as `write` makes it, a file's bytes read from disk a piece at a time: what is
/// held at once is one piece, whatever the size. Check the names with `length` first. A file that is shorter now
/// than it was said to be is an error, and one that is longer is cut at its size, so the length said holds.
pub fn send(entries: &[(String, Part)], w: &mut dyn std::io::Write) -> std::io::Result<()> {
    use std::io::Read;
    let bad = |e: String| std::io::Error::new(std::io::ErrorKind::InvalidInput, e);
    let mut buf = vec![0u8; 64 * 1024];
    for (path, data) in entries {
        let (prefix, name) = split(path).map_err(bad)?;
        let size = data.len();
        w.write_all(&header(name, prefix, size, b'0'))?;
        match data {
            Part::Bytes(b) => w.write_all(b)?,
            Part::File(p, n) => {
                let mut f = std::fs::File::open(p)?.take(*n);
                let mut sent = 0u64;
                loop {
                    let k = f.read(&mut buf)?;
                    if k == 0 { break; }
                    w.write_all(&buf[..k])?;
                    sent += k as u64;
                }
                if sent != *n {
                    return Err(bad(format!("{path}: shorter than it was")));
                }
            }
        }
        let pad = (BLOCK - (size % BLOCK as u64) as usize) % BLOCK;
        w.write_all(&[0u8; BLOCK][..pad])?;
    }
    w.write_all(&[0u8; 2 * BLOCK])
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

/// Writes each regular file of an untrusted tar under `dest`, as every write of `get` goes (crate::dest); says
/// for each whether it was written or kept (already there, no `force`). The whole archive is checked first, so a
/// bad one writes nothing. `most` bounds the bytes of all files together. A file `aside` takes is not written but
/// handed back with its bytes. A file that cannot be written stops it: what was written before is handed back with
/// what went wrong.
#[allow(clippy::type_complexity)]
pub fn unpack(tar: &[u8], dest: &Path, force: bool, most: u64, aside: &dyn Fn(&str) -> bool) -> Result<(Vec<(PathBuf, bool)>, Vec<(String, Vec<u8>)>, Option<String>), String> {
    let items = scan(tar, most)?;
    let (set, items): (Vec<Item>, Vec<Item>) = items.into_iter().partition(|it| !it.dir && aside(&it.rel));
    let set = set.into_iter().map(|it| (it.rel, tar[it.start..it.start + it.size].to_vec())).collect();
    let at = |it: &Item| if it.dir { dest.join(&it.rel).join("x") } else { dest.join(&it.rel) };
    for it in &items {
        crate::dest::check(dest, &at(it))?;
    }
    let mut done = Vec::new();
    for it in &items {
        let path = dest.join(&it.rel);
        let r = if it.dir { crate::dest::folder(dest, &path).map(|_| None) } else { crate::dest::write(dest, &path, &tar[it.start..it.start + it.size], force).map(Some) };
        match r {
            Ok(Some(wrote)) => done.push((path, wrote)),
            Ok(None) => {}
            Err(e) => return Ok((done, set, Some(e))),
        }
    }
    Ok((done, set, None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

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

    #[test]
    fn a_streamed_tar_is_the_tar_write_makes() {
        let d = fresh("stream");
        let long = format!("{}/{}/f.bin", "a".repeat(60), "b".repeat(60));
        let es: Vec<(String, Vec<u8>)> = vec![
            (".afk/report.txt".to_string(), b"said\n".to_vec()),
            ("one.txt".to_string(), b"hello".to_vec()),
            ("dir/sub/two.bin".to_string(), (0..200_000u32).map(|i| (i * 7 % 251) as u8).collect()),
            (long, vec![9u8; 512]),
            ("empty".to_string(), vec![]),
        ];
        // the first from memory, the rest from disk
        let parts: Vec<(String, Part)> = es.iter().enumerate().map(|(i, (n, b))| {
            if i == 0 { return (n.clone(), Part::Bytes(b.clone())); }
            let p = d.join(format!("f{i}"));
            fs::write(&p, b).unwrap();
            (n.clone(), Part::File(p, b.len() as u64))
        }).collect();
        let want = write(&es).unwrap();
        let mut got = Vec::new();
        send(&parts, &mut got).unwrap();
        assert_eq!(length(&parts).unwrap(), want.len() as u64);
        assert!(got == want, "{} bytes streamed, {} written", got.len(), want.len());
        // a file shorter than it was said to be stops it; a bad name is refused before a byte is sent
        let short = vec![("x".to_string(), Part::File(d.join("f1"), 6))];
        assert!(send(&short, &mut Vec::new()).is_err());
        assert!(length(&[("../x".to_string(), Part::Bytes(vec![]))]).is_err());
        fs::remove_dir_all(&d).unwrap();
    }
}
