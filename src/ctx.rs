//! What a command reads from outside itself, gathered into one value a call, so one long-lived process can run
//! commands for many callers: the command line makes one from its environment and folder, the server one a request.
use crate::search::Index;
use crate::util::home;
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Ctx {
    /// afk's home: the index, the sources, and the server's own folder.
    pub home: PathBuf,
    /// The caller's log of what its sheets showed, which `pick` reads.
    pub seen: PathBuf,
    /// How long a sheet counts as looked at.
    pub seen_hours: f64,
    /// The game's own folder (`.afk`), where reject, want and log write; none for a caller far away.
    pub project: Option<PathBuf>,
    /// Ids the caller's game turned down, left out of every search unless `--all`.
    pub rejected: HashSet<String>,
    /// Where sheets are written, and how long afk's own are kept there.
    pub sheets: PathBuf,
    pub keep_secs: u64,
    /// When set, a sheet is said by this address and its file name, not its path, and named so it cannot be guessed.
    pub sheet_url: Option<String>,
    /// When set, paths are printed from the library's top folder, never the disk's own layout.
    pub top: Option<PathBuf>,
    /// The index, when the caller holds it open.
    pub ix: Option<Arc<Index>>,
    /// Who a set's change is said to be by: the key's name, or `here` on the command line.
    pub by: String,
    /// What the command line would print on stderr.
    pub err: RefCell<String>,
    /// The sheets the command drew.
    pub drew: RefCell<Vec<PathBuf>>,
    /// Where drawn tiles and small copies of textures are kept for the next sheet: afk's own, never the library.
    pub cache: PathBuf,
}

impl Ctx {
    /// The command line's: from the environment and the folder it runs in.
    pub fn local() -> Ctx {
        let home = home();
        let seen = std::env::var_os("AFK_SEEN").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join("seen.tsv"));
        let seen_hours = std::env::var("AFK_SEEN_HOURS").ok().and_then(|h| h.parse().ok()).unwrap_or(2.0);
        let project = crate::project::find();
        let rejected = crate::project::rejected(project.as_deref());
        let sheets = std::env::temp_dir().join("afk-sheets");
        let sheets = std::path::absolute(&sheets).unwrap_or(sheets);
        Ctx { home: home.clone(), seen, seen_hours, project, rejected, sheets, keep_secs: 24 * 3600, sheet_url: None, top: None, ix: None, by: "here".into(), err: RefCell::default(), drew: RefCell::default(), cache: home.join("cache") }
    }
    /// A server's, for one caller: nothing from the folder the server runs in or its environment but afk's home.
    pub fn server(home: &Path) -> Ctx {
        Ctx { home: home.to_path_buf(), seen: home.join("seen.tsv"), seen_hours: 2.0, project: None, rejected: Default::default(), sheets: home.join("serve").join("sheets"), keep_secs: 600, sheet_url: None, top: None, ix: None, by: "here".into(), err: RefCell::default(), drew: RefCell::default(), cache: home.join("serve").join("cache") }
    }
    /// The index: the one held open, else opened now.
    pub fn index(&self) -> Result<Arc<Index>, String> {
        match &self.ix { Some(i) => Ok(i.clone()), None => Index::open().map(Arc::new) }
    }
    /// A path as it is printed: whole, or from the library's top folder (a file outside it by its name alone).
    pub fn shown(&self, p: &str) -> String {
        let Some(top) = &self.top else { return p.to_string() };
        let q = Path::new(p);
        match q.strip_prefix(top) {
            Ok(r) => r.to_string_lossy().replace('\\', "/"),
            Err(_) => q.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        }
    }
    /// What a sheet is said to be: its path, or its address.
    pub fn sheet_said(&self, f: &Path) -> String {
        match &self.sheet_url { Some(u) => format!("{u}{}", f.file_name().unwrap_or_default().to_string_lossy()), None => f.display().to_string() }
    }
    pub fn say(&self, l: &str) { self.err.borrow_mut().push_str(l); }
}

/// The library's top folder: the deepest folder that holds every library source's folder (games are not the library).
pub fn top(sources: &[crate::index::Source]) -> Option<PathBuf> {
    let mut it = sources.iter().filter(|s| !s.game).map(|s| s.path.parent().unwrap_or(&s.path).to_path_buf());
    let mut t = it.next()?;
    for p in it { while !p.starts_with(&t) { t = t.parent()?.to_path_buf(); } }
    Some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::Source;
    #[test]
    fn paths_are_said_from_the_library_top_and_never_above_it() {
        let s = |n: &str, p: &str, game: bool| Source { name: n.into(), game, path: p.into() };
        let t = top(&[s("packs", "/v/assets/packs", false), s("town", "/v/assets/models/town", false), s("mygame", "/home/me/game", true)]);
        assert_eq!(t.as_deref(), Some(Path::new("/v/assets")));
        let mut cx = Ctx::local();
        cx.top = t;
        assert_eq!(cx.shown("/v/assets/models/town/FBX/car.fbx"), "models/town/FBX/car.fbx");
        assert_eq!(cx.shown("/home/me/game/assets/car.fbx"), "car.fbx");
        cx.top = None;
        assert_eq!(cx.shown("/home/me/game/assets/car.fbx"), "/home/me/game/assets/car.fbx");
    }
}
