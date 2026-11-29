//! What `afk get` put in a game, kept in the game: `.afk/assets.tsv` at the game's root, a line an asset,
//! engine and folder. The root is the game's (`root`), the same folder the game's log is kept in. `afk get --again` reads it to get the same things for
//! another engine. Ids survive a re-index, so a line still names its asset after one.
use std::path::{Path, PathBuf};

pub const FILE: &str = ".afk/assets.tsv";
const HEAD: &str = "# id\tkind\tname\tpack\tengine\tdest\tpaths\toptions\tdate";

/// One asset got for one engine (`-` for the files as they are). `dest` and `paths` are from the root, `paths`
/// split by `;`; `options` are the get options that shaped the files, as typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub id: String, pub kind: String, pub name: String, pub pack: String, pub engine: String, pub dest: String, pub paths: Vec<String>, pub options: String, pub date: String }

fn clean(s: &str) -> String { s.replace(['\t', '\n', '\r'], " ") }
/// A path as the manifest holds it: `%`, `;`, tabs and line ends as `%` and two hex digits, so any name reads back.
fn coded(p: &str) -> String {
    let mut o = String::with_capacity(p.len());
    for c in p.chars() { if matches!(c, '%' | ';' | '\t' | '\n' | '\r') { o.push_str(&format!("%{:02X}", c as u32)); } else { o.push(c); } }
    o
}
/// A path read back; only what `coded` writes is read as a code, so a line from an older afk reads as it did.
fn decoded(p: &str) -> String {
    let mut o = String::with_capacity(p.len());
    let mut rest = p;
    while let Some(i) = rest.find('%') {
        o.push_str(&rest[..i]);
        let c = match rest.get(i + 1..i + 3) { Some("25") => Some('%'), Some("3B") => Some(';'), Some("09") => Some('\t'), Some("0A") => Some('\n'), Some("0D") => Some('\r'), _ => None };
        match c { Some(c) => { o.push(c); rest = &rest[i + 3..]; } None => { o.push('%'); rest = &rest[i + 1..]; } }
    }
    o.push_str(rest);
    o
}
impl Line {
    fn text(&self) -> String {
        let paths: Vec<String> = self.paths.iter().map(|p| coded(p)).collect();
        [&self.id, &self.kind, &self.name, &self.pack, &self.engine, &self.dest].map(|s| clean(s)).into_iter().chain([paths.join(";")]).chain([&self.options, &self.date].map(|s| clean(s))).collect::<Vec<_>>().join("\t")
    }
    pub fn parse(l: &str) -> Option<Line> {
        let c: Vec<&str> = l.split('\t').collect();
        if c.len() != 9 || l.starts_with('#') || !crate::notes::id_ok(c[0]) { return None; }
        let s = |i: usize| c[i].to_string();
        Some(Line { id: s(0), kind: s(1), name: s(2), pack: s(3), engine: s(4), dest: s(5), paths: c[6].split(';').filter(|p| !p.is_empty()).map(decoded).collect(), options: s(7), date: s(8) })
    }
}

/// The game's root for a folder in it (DEST, or where afk runs), one rule for the manifest and the game's log: the
/// nearest folder at or above it with a project file (project.godot, or a Unity project's Assets and ProjectSettings),
/// else the nearest with a `.afk` of its own (afk's home is not one), else the nearest with `.git`, else the folder
/// itself. Absolute, its links resolved as far as it exists.
pub fn root(dest: &Path) -> PathBuf {
    let there = crate::dest::real(dest);
    let home = crate::dest::real(&crate::util::home());
    let up = || there.ancestors().take(64);
    up().find(|a| a.join("project.godot").is_file() || (a.join("Assets").is_dir() && a.join("ProjectSettings").is_dir()))
        .or_else(|| up().find(|a| a.join(".afk").is_dir() && a.join(".afk") != home))
        .or_else(|| up().find(|a| a.join(".git").exists()))
        .map(Path::to_path_buf).unwrap_or(there.clone())
}
/// `p` from the root, `/` between folders; None when it is not under it.
pub fn from_root(root: &Path, p: &Path) -> Option<String> {
    let c = std::fs::canonicalize(p).ok().or_else(|| Some(crate::dest::absolute(p)))?;
    let r = c.strip_prefix(root).ok()?;
    Some(r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/"))
}

/// Every line of the manifest: those afk reads, and those it cannot (a comment, a line from a newer afk, bytes that
/// are not text) as they are, so a write keeps them. Nothing when there is none; an error when it is too big to read.
pub fn lines(root: &Path) -> Result<(Vec<Line>, Vec<Vec<u8>>), String> {
    let p = root.join(FILE);
    let m = match std::fs::metadata(&p) { Ok(m) => m, Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Default::default()), Err(e) => return Err(format!("{}: {e}", p.display())) };
    if m.len() > 256 << 20 { return Err(format!("{}: past 256 MB, so afk leaves it as it is", p.display())); }
    let b = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    let (mut good, mut kept) = (Vec::new(), Vec::new());
    for l in b.split(|c| *c == b'\n') {
        let l = l.strip_suffix(b"\r").unwrap_or(l);
        if l.is_empty() || l == HEAD.as_bytes() { continue; }
        match std::str::from_utf8(l).ok().and_then(Line::parse) { Some(x) => good.push(x), None => kept.push(l.to_vec()) }
    }
    Ok((good, kept))
}
/// The lines afk reads.
pub fn read(root: &Path) -> Result<Vec<Line>, String> { lines(root).map(|x| x.0) }

/// Adds these lines to the manifest of DEST's game: a line of the same id, engine and folder is replaced, a line afk
/// cannot read is kept as it is, and the file is written whole or not at all, its lines in order of id (so two
/// branches that each add one merge). An id in `same` had its files kept as they were, so the options its line
/// had stay. Says where the manifest is.
pub fn add(root: &Path, new: Vec<Line>, same: &[String]) -> Result<PathBuf, String> {
    // two gets at once each read, add and write: one at a time, or one's lines are lost
    let _held = Lock::take(&root.join(".afk"))?;
    let (mut all, kept) = lines(root)?;
    for mut l in new {
        match all.iter_mut().find(|x| x.id == l.id && x.engine == l.engine && x.dest == l.dest) {
            Some(x) => { if same.contains(&l.id) { l.options = std::mem::take(&mut x.options); } *x = l }
            None => all.push(l),
        }
    }
    all.sort_by(|a, b| (&a.id, &a.engine, &a.dest).cmp(&(&b.id, &b.engine, &b.dest)));
    let mut t = format!("{HEAD}\n").into_bytes();
    for l in &kept { t.extend_from_slice(l); t.push(b'\n'); }
    for l in &all { t.extend_from_slice(l.text().as_bytes()); t.push(b'\n'); }
    let p = root.join(FILE);
    crate::dest::own(root, &p, &t)?;
    Ok(p)
}

/// `.afk/assets.tsv.lock`, made by one writer alone and gone when it is done. One left by a writer that died is
/// taken after a minute.
struct Lock(PathBuf);
impl Lock {
    fn take(dir: &Path) -> Result<Lock, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let p = dir.join("assets.tsv.lock");
        for _ in 0..400 {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
                Ok(_) => return Ok(Lock(p)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let old = std::fs::metadata(&p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 60);
                    if old { let _ = std::fs::remove_file(&p); continue; }
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                Err(e) => return Err(format!("{}: {e}", p.display())),
            }
        }
        Err(format!("{}: another get has held it for 10 s; it goes when that get ends", p.display()))
    }
}
impl Drop for Lock { fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); } }

/// The day as the calendar has it, in UTC: 2026-11-29.
pub fn today() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let z = s.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_line_reads_back_and_a_damaged_one_is_passed_over() {
        let l = Line { id: "0a1b2c3d".into(), kind: "model".into(), name: "Hut".into(), pack: "p".into(), engine: "godot".into(), dest: "assets".into(), paths: vec!["assets/Hut.fbx".into(), "assets/a;b.png".into()], options: "--collider".into(), date: "2026-11-29".into() };
        let back = Line::parse(&l.text()).unwrap();
        assert_eq!(back, l, "a path reads back as it was");
        let odd = Line { paths: vec!["a/50%;b.png".into(), "tab\there.png".into(), "%3B.png".into()], ..l.clone() };
        assert_eq!(Line::parse(&odd.text()).unwrap(), odd);
        // a line an older afk wrote reads as it did
        assert_eq!(Line::parse("0a1b2c3d\tmodel\tHut\tp\tgodot\tassets\tassets/Hut.fbx;assets/a,b.png\t\t2026-11-29").unwrap().paths, vec!["assets/Hut.fbx", "assets/a,b.png"]);
        for bad in ["", "# id", "zz\tmodel", "0a1b2c3d\tmodel\tHut", "../../x\ta\tb\tc\td\te\tf\tg\th"] { assert!(Line::parse(bad).is_none(), "{bad}"); }
        assert_eq!(today().len(), 10);
    }

    #[test]
    fn gets_at_once_lose_no_line() {
        let root = std::env::temp_dir().join(format!("afk-manifest-once-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".afk")).unwrap();
        let root = std::fs::canonicalize(&root).unwrap();
        let l = |id: String| Line { id, kind: "model".into(), name: "Hut".into(), pack: "p".into(), engine: "godot".into(), dest: "a".into(), paths: vec!["a/Hut.fbx".into()], options: String::new(), date: "2026-11-29".into() };
        std::thread::scope(|s| for t in 0..8u32 {
            let (root, l) = (&root, &l);
            s.spawn(move || for k in 0..10u32 { add(root, vec![l(format!("{:08x}", t * 100 + k))], &[]).unwrap(); });
        });
        assert_eq!(read(&root).unwrap().len(), 80);
        assert!(!root.join(".afk/assets.tsv.lock").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_write_keeps_what_it_cannot_read_and_each_folder_its_own_line() {
        let root = std::env::temp_dir().join(format!("afk-manifest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".afk")).unwrap();
        let root = std::fs::canonicalize(&root).unwrap();
        let l = |id: &str, dest: &str| Line { id: id.into(), kind: "model".into(), name: "Hut".into(), pack: "p".into(), engine: "godot".into(), dest: dest.into(), paths: vec![format!("{dest}/Hut.fbx")], options: String::new(), date: "2026-11-29".into() };
        let mut was = format!("{HEAD}\n# ours: keep\n{}\textra\n", l("0000000a", "x").text()).into_bytes();
        was.extend_from_slice(b"\xff\xfe not text\n");
        was.extend_from_slice(format!("{}\n", l("0000000f", "a").text()).as_bytes());
        std::fs::write(root.join(FILE), &was).unwrap();
        add(&root, vec![l("0000000f", "b"), l("00000001", "a")], &[]).unwrap();
        let b = std::fs::read(root.join(FILE)).unwrap();
        for keep in [&b"# ours: keep\n"[..], b"\textra\n", b"\xff\xfe not text\n"] { assert!(b.windows(keep.len()).any(|w| w == keep), "{}", String::from_utf8_lossy(&b)); }
        let got = read(&root).unwrap();
        assert_eq!(got.iter().map(|x| (x.id.as_str(), x.dest.as_str())).collect::<Vec<_>>(), [("00000001", "a"), ("0000000f", "a"), ("0000000f", "b")], "sorted by id, a line a folder");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
