//! Listing a folder with each file's size and time. On macOS one call returns many entries with their
//! attributes, which on a network share saves a round trip for every file.
use std::path::Path;

pub struct Entry { pub name: String, pub dir: bool, pub size: u64, pub mtime: u64 }

pub fn list(p: &Path) -> Vec<Entry> {
    #[cfg(target_os = "macos")]
    if let Some(v) = bulk(p) { return v; }
    plain(p)
}

/// Links are followed for files and never for folders, so a loop cannot trap the walk.
fn plain(p: &Path) -> Vec<Entry> {
    let Ok(d) = std::fs::read_dir(p) else { return vec![] };
    d.flatten().filter_map(|e| {
        let t = e.file_type().ok()?;
        let name = e.file_name().to_string_lossy().into_owned();
        if t.is_dir() { return Some(Entry { name, dir: true, size: 0, mtime: 0 }); }
        let m = if t.is_symlink() { std::fs::metadata(e.path()).ok()? } else { e.metadata().ok()? };
        if !m.is_file() { return None; }
        Some(Entry { name, dir: false, size: m.len(), mtime: secs(&m) })
    }).collect()
}
fn secs(m: &std::fs::Metadata) -> u64 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(target_os = "macos")]
fn bulk(p: &Path) -> Option<Vec<Entry>> {
    use std::os::fd::AsRawFd;
    #[repr(C)]
    struct List { count: u16, zero: u16, common: u32, vol: u32, dir: u32, file: u32, fork: u32 }
    extern "C" { fn getattrlistbulk(fd: i32, list: *mut List, buf: *mut u8, len: usize, opts: u64) -> i32; }
    const NAME: u32 = 0x1;
    const TYPE: u32 = 0x8;
    const MTIME: u32 = 0x400;
    const LEN: u32 = 0x200;
    let f = std::fs::File::open(p).ok()?;
    let mut l = List { count: 5, zero: 0, common: 0x8000_0000 | NAME | TYPE | MTIME, vol: 0, dir: 0, file: LEN, fork: 0 };
    let mut buf = vec![0u64; 32 * 1024];
    let mut out = Vec::new();
    loop {
        let n = unsafe { getattrlistbulk(f.as_raw_fd(), &mut l, buf.as_mut_ptr() as *mut u8, buf.len() * 8, 0) };
        if n < 0 { return None; }
        if n == 0 { return Some(out); }
        let b = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, buf.len() * 8) };
        let u = |o: usize| Some(u32::from_ne_bytes(b.get(o..o + 4)?.try_into().ok()?));
        let q = |o: usize| Some(u64::from_ne_bytes(b.get(o..o + 8)?.try_into().ok()?));
        let mut at = 0;
        for _ in 0..n {
            let len = u(at)? as usize;
            let (common, file) = (u(at + 4)?, u(at + 16)?);
            let mut o = at + 24;
            // without a name or type there is nothing to go on: let the plain listing do this folder
            if common & NAME == 0 || common & TYPE == 0 { return None; }
            let (noff, nlen) = (u(o)? as usize, u(o + 4)? as usize);
            let name = String::from_utf8_lossy(b.get(o + noff..o + noff + nlen.saturating_sub(1))?).into_owned();
            let kind = u(o + 8)?;
            o += 12;
            let mtime = if common & MTIME != 0 { o += 16; q(o - 16)? } else { 0 };
            match kind {
                1 => out.push(Entry { name, dir: false, size: if file & LEN != 0 { q(o)? } else { 0 }, mtime }),
                2 => out.push(Entry { name, dir: true, size: 0, mtime: 0 }),
                5 => if let Ok(m) = std::fs::metadata(p.join(&name)) {
                    if m.is_file() { out.push(Entry { name, dir: false, size: m.len(), mtime: secs(&m) }); }
                },
                _ => {}
            }
            at += len;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn both_ways_agree() {
        let d = std::env::temp_dir().join(format!("afk-dir-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sub")).unwrap();
        for i in 0..700 { std::fs::write(d.join(format!("file number {i} é.txt")), vec![0; i]).unwrap(); }
        let show = |mut v: Vec<super::Entry>| { v.sort_by(|a, b| a.name.cmp(&b.name)); v.into_iter().map(|e| (e.name, e.dir, e.size, e.mtime)).collect::<Vec<_>>() };
        let (a, b) = (show(super::list(&d)), show(super::plain(&d)));
        assert_eq!(a.len(), 701);
        assert_eq!(a, b);
        #[cfg(target_os = "macos")]
        assert!(super::bulk(&d).is_some());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
