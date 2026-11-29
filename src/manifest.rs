//! What `afk get` put in a game, kept in the game: `.afk/assets.tsv` at the game's root, a line an asset and
//! engine. The root is the folder above DEST that holds project.godot (as res:// paths are rewritten) or a Unity
//! project's Assets and ProjectSettings, else DEST itself. `afk get --again` reads it to get the same things for
//! another engine. Ids survive a re-index, so a line still names its asset after one.
use std::path::{Path, PathBuf};

pub const FILE: &str = ".afk/assets.tsv";
const HEAD: &str = "# id\tkind\tname\tpack\tengine\tdest\tpaths\toptions\tdate";
/// Lines a manifest holds at most; past it the oldest go.
const MOST: usize = 100_000;

/// One asset got for one engine (`-` for the files as they are). `dest` and `paths` are from the root, `paths`
/// split by `;`; `options` are the get options that shaped the files, as typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub id: String, pub kind: String, pub name: String, pub pack: String, pub engine: String, pub dest: String, pub paths: Vec<String>, pub options: String, pub date: String }

fn clean(s: &str) -> String { s.replace(['\t', '\n', '\r'], " ") }
impl Line {
    fn text(&self) -> String {
        let paths: Vec<String> = self.paths.iter().map(|p| clean(p).replace(';', ",")).collect();
        [&self.id, &self.kind, &self.name, &self.pack, &self.engine, &self.dest, &paths.join(";"), &self.options, &self.date].map(|s| clean(s)).join("\t")
    }
    pub fn parse(l: &str) -> Option<Line> {
        let c: Vec<&str> = l.split('\t').collect();
        if c.len() != 9 || l.starts_with('#') || !crate::notes::id_ok(c[0]) { return None; }
        let s = |i: usize| c[i].to_string();
        Some(Line { id: s(0), kind: s(1), name: s(2), pack: s(3), engine: s(4), dest: s(5), paths: c[6].split(';').filter(|p| !p.is_empty()).map(String::from).collect(), options: s(7), date: s(8) })
    }
}

/// The game's root for DEST: absolute, its links resolved as far as it exists.
pub fn root(dest: &Path) -> PathBuf {
    let d = crate::dest::absolute(dest);
    // DEST may still be to be made: its nearest folder that is there says where it is
    let there = d.ancestors().find(|a| a.is_dir()).and_then(|a| std::fs::canonicalize(a).ok().map(|c| c.join(d.strip_prefix(a).unwrap_or(Path::new(""))))).unwrap_or(d.clone());
    there.ancestors().take(32).find(|a| a.join("project.godot").is_file() || (a.join("Assets").is_dir() && a.join("ProjectSettings").is_dir())).map(Path::to_path_buf).unwrap_or(there)
}
/// `p` from the root, `/` between folders; None when it is not under it.
pub fn from_root(root: &Path, p: &Path) -> Option<String> {
    let c = std::fs::canonicalize(p).ok().or_else(|| Some(crate::dest::absolute(p)))?;
    let r = c.strip_prefix(root).ok()?;
    Some(r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/"))
}

pub fn read(root: &Path) -> Vec<Line> {
    let p = root.join(FILE);
    if std::fs::metadata(&p).map_or(true, |m| m.len() > 256 << 20) { return vec![]; }
    std::fs::read_to_string(p).unwrap_or_default().lines().filter_map(Line::parse).collect()
}

/// Adds these lines to the manifest of DEST's game: a line of the same id and engine is replaced where it is,
/// the rest go at the end. Says where the manifest is.
pub fn add(root: &Path, new: Vec<Line>) -> Result<PathBuf, String> {
    let mut all = read(root);
    for l in new {
        match all.iter_mut().find(|x| x.id == l.id && x.engine == l.engine) { Some(x) => *x = l, None => all.push(l) }
    }
    if all.len() > MOST { all.drain(..all.len() - MOST); }
    let mut t = format!("{HEAD}\n");
    for l in &all { t.push_str(&l.text()); t.push('\n'); }
    let p = root.join(FILE);
    crate::dest::own(root, &p, t.as_bytes())?;
    Ok(p)
}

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
        assert_eq!(back.paths, vec!["assets/Hut.fbx", "assets/a,b.png"]);
        assert_eq!(Line { paths: l.paths.clone(), ..back }, l);
        for bad in ["", "# id", "zz\tmodel", "0a1b2c3d\tmodel\tHut", "../../x\ta\tb\tc\td\te\tf\tg\th"] { assert!(Line::parse(bad).is_none(), "{bad}"); }
        assert_eq!(today().len(), 10);
    }
}
