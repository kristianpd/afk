//! A Unity file saved as binary, said as the text Unity would have written, so that one reader serves both.
//! Such a file carries the layout of every type it holds (a type tree); one without it (a built game's) is not read.
//! Versions 9, 15 and 17 of the format (Unity 4 and 5), written little end first.
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write as _;

const MOST_NODES: usize = 100_000;
const DEEP: usize = 32;
const MOST_NAME: usize = 200;
const MOST_TEXT: usize = 256 << 20;
/// A part is aligned to four bytes after it.
const ALIGN: u32 = 0x4000;
/// Names every file may use without holding them: a type tree points here with the top bit set.
const COMMON: &str = "AABB\0AnimationClip\0AnimationCurve\0AnimationState\0Array\0Base\0BitField\0bitset\0bool\0char\0ColorRGBA\0Component\0data\0deque\0double\0dynamic_array\0FastPropertyName\0first\0float\0Font\0GameObject\0Generic Mono\0GradientNEW\0GUID\0GUIStyle\0int\0list\0long long\0map\0Matrix4x4f\0MdFour\0MonoBehaviour\0MonoScript\0m_ByteSize\0m_Curve\0m_EditorClassIdentifier\0m_EditorHideFlags\0m_Enabled\0m_ExtensionPtr\0m_GameObject\0m_Index\0m_IsArray\0m_IsStatic\0m_MetaFlag\0m_Name\0m_ObjectHideFlags\0m_PrefabInternal\0m_PrefabParentObject\0m_Script\0m_StaticEditorFlags\0m_Type\0m_Version\0Object\0pair\0PPtr<Component>\0PPtr<GameObject>\0PPtr<Material>\0PPtr<MonoBehaviour>\0PPtr<MonoScript>\0PPtr<Object>\0PPtr<Prefab>\0PPtr<Sprite>\0PPtr<TextAsset>\0PPtr<Texture>\0PPtr<Texture2D>\0PPtr<Transform>\0Prefab\0Quaternionf\0Rectf\0RectInt\0RectOffset\0second\0set\0short\0size\0SInt16\0SInt32\0SInt64\0SInt8\0staticvector\0string\0TextAsset\0TextMesh\0Texture\0Texture2D\0Transform\0TypelessData\0UInt16\0UInt32\0UInt64\0UInt8\0unsigned int\0unsigned long long\0unsigned short\0vector\0Vector2f\0Vector3f\0Vector4f\0m_ScriptingClassIdentifier\0Gradient\0Type*\0int2_storage\0int3_storage\0BoundsInt\0m_CorrespondingSourceObject\0m_PrefabInstance\0m_PrefabAsset\0FileSize\0Hash128\0";

type Res<T> = Result<T, &'static str>;
const SHORT: &str = "cut short or damaged";

/// What a Unity file says, however it was saved.
pub fn said(b: &[u8]) -> Result<Cow<'_, str>, String> {
    if is(b) { text(b).map(Cow::Owned).map_err(|e| format!("saved as binary: {e}")) } else { Ok(String::from_utf8_lossy(b)) }
}
/// Whether it begins as a file Unity saved as binary does: its own length and a version, big end first.
pub fn is(b: &[u8]) -> bool {
    let n = |i: usize| b.get(i..i + 4).map_or(0, |x| u32::from_be_bytes(x.try_into().unwrap()));
    b.len() >= 20 && n(4) as u64 == b.len() as u64 && (5..=21).contains(&n(8)) && n(12) as usize <= b.len() && b[16] <= 1 && b[17..20] == [0; 3]
}

struct Cur<'a> { b: &'a [u8], at: usize }
impl<'a> Cur<'a> {
    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        let x = self.at.checked_add(n).and_then(|end| self.b.get(self.at..end)).ok_or(SHORT)?;
        self.at += n;
        Ok(x)
    }
    fn n<const N: usize>(&mut self) -> Res<[u8; N]> { Ok(self.take(N)?.try_into().unwrap()) }
    fn u8(&mut self) -> Res<u8> { Ok(self.n::<1>()?[0]) }
    fn u16(&mut self) -> Res<u16> { Ok(u16::from_le_bytes(self.n()?)) }
    fn u32(&mut self) -> Res<u32> { Ok(u32::from_le_bytes(self.n()?)) }
    fn i32(&mut self) -> Res<i32> { Ok(i32::from_le_bytes(self.n()?)) }
    fn i64(&mut self) -> Res<i64> { Ok(i64::from_le_bytes(self.n()?)) }
    /// A count or a length. Nothing is set aside by one: each thing counted is read, so it ends where the bytes do.
    fn count(&mut self) -> Res<usize> { Ok(self.u32()? as usize) }
    /// Text that ends at a nought.
    fn word(&mut self) -> Res<&'a [u8]> {
        let n = self.b.get(self.at..).ok_or(SHORT)?.iter().position(|c| *c == 0).ok_or(SHORT)?;
        let x = self.take(n)?;
        self.at += 1;
        Ok(x)
    }
    fn align(&mut self) { self.at = self.at.saturating_add(3) & !3; }
}
/// Text that stays on its line and opens nothing: a name cannot start a part of its own.
fn clean(b: &[u8]) -> String { String::from_utf8_lossy(b).chars().map(|c| match c { '{' => '(', '}' => ')', c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => ' ', c => c }).collect() }
fn name(b: &[u8]) -> Res<String> { if b.len() > MOST_NAME { return Err("a name too long in its layout"); } Ok(clean(b)) }

/// One part of a type's layout.
struct Node { kind: String, name: String, size: i32, flags: u32, kids: Vec<Node> }
impl Node {
    /// Version 9 writes a tree as one.
    fn old(c: &mut Cur, deep: usize, all: &mut usize) -> Res<Node> {
        *all += 1;
        if deep > DEEP || *all > MOST_NODES { return Err("its layout is too large"); }
        let (kind, name_) = (name(c.word()?)?, name(c.word()?)?);
        let size = c.i32()?;
        c.take(12)?; // index, whether a list, version
        let flags = c.u32()?;
        let n = c.count()?;
        let mut kids = Vec::new();
        for _ in 0..n { kids.push(Node::old(c, deep + 1, all)?); }
        Ok(Node { kind, name: name_, size, flags, kids })
    }
    /// Later ones write the parts in a row, each saying how deep it lies, and their names after.
    fn flat(c: &mut Cur, all: &mut usize) -> Res<Node> {
        let (n, long) = (c.u32()? as usize, c.u32()? as usize);
        *all = all.saturating_add(n);
        if n == 0 || *all > MOST_NODES { return Err("its layout is too large"); }
        let rows = c.take(n * 24)?;
        let strings = c.take(long)?;
        let word = |at: u32| -> Res<String> {
            let (from, at) = if at & 0x8000_0000 != 0 { (COMMON.as_bytes(), (at & 0x7fff_ffff) as usize) } else { (strings, at as usize) };
            let w = from.get(at..).filter(|w| !w.is_empty()).ok_or("a name afk does not know")?;
            name(&w[..w.iter().take(MOST_NAME + 1).position(|c| *c == 0).unwrap_or(w.len().min(MOST_NAME + 1))])
        };
        // the parts still open, outermost first
        let mut open: Vec<Node> = Vec::new();
        let close = |open: &mut Vec<Node>, to: usize| while open.len() > to.max(1) { let x = open.pop().unwrap(); open.last_mut().unwrap().kids.push(x); };
        for row in rows.chunks_exact(24) {
            let n32 = |i: usize| u32::from_le_bytes(row[i..i + 4].try_into().unwrap());
            let deep = row[2] as usize;
            if deep > DEEP || deep > open.len() || (deep == 0) != open.is_empty() { return Err("its layout does not hang together"); }
            close(&mut open, deep);
            open.push(Node { kind: word(n32(4))?, name: word(n32(8))?, size: n32(12) as i32, flags: n32(20), kids: Vec::new() });
        }
        close(&mut open, 1);
        open.pop().ok_or(SHORT)
    }
    fn leaf(&self) -> bool { self.kids.is_empty() }
    /// The list this is, or holds alone: its count and what each of it is.
    fn list(&self) -> Option<(&Node, &Node)> {
        let l = match &self.kids[..] { [one] if one.kind == "Array" => one, _ if self.kind == "Array" || self.kind == "TypelessData" => self, _ => return None };
        match &l.kids[..] { [count, item] if count.leaf() => Some((l, item)), _ => None }
    }
    fn pointer(&self) -> bool { self.kind.starts_with("PPtr<") && matches!(&self.kids[..], [a, b] if a.name == "m_FileID" && b.name == "m_PathID" && a.leaf() && b.leaf()) }
    /// A place, turn or colour, which Unity writes in braces.
    fn braced(&self) -> bool { !self.leaf() && self.kids.len() <= 4 && self.kids.iter().all(|k| k.leaf() && matches!(k.name.as_str(), "x" | "y" | "z" | "w" | "r" | "g" | "b" | "a")) }
    /// A pair whose first is a name, which Unity writes as `name: second`.
    fn named(&self) -> Option<(&Node, &Node)> {
        let [a, b] = &self.kids[..] else { return None };
        let text = |n: &Node| n.kind == "string" || matches!(&n.kids[..], [s] if s.kind == "string");
        (self.kind == "pair" && text(a)).then_some((a, b))
    }
}

struct Say<'a> { c: Cur<'a>, files: &'a [(String, i32)], out: &'a mut String }
impl Say<'_> {
    fn full(&self) -> Res<()> { if self.out.len() > MOST_TEXT { Err("too much in it") } else { Ok(()) } }
    fn pad(&mut self, n: usize) { for _ in 0..n { self.out.push(' '); } }
    fn done(&mut self, n: &Node) { if n.flags & ALIGN != 0 { self.c.align(); } }
    fn number(&mut self, n: &Node) -> Res<String> {
        let size = usize::try_from(n.size).ok().filter(|s| matches!(s, 0 | 1 | 2 | 4 | 8)).ok_or("a number of no known size")?;
        let b = self.c.take(size)?;
        let mut w = [0u8; 8];
        w[..size].copy_from_slice(b);
        let u = u64::from_le_bytes(w);
        let v = match (n.kind.as_str(), size) {
            (_, 0) => String::new(),
            ("float", 4) => format!("{}", f32::from_bits(u as u32)),
            ("double", 8) => format!("{}", f64::from_bits(u)),
            (k, _) if k == "bool" || k == "char" || k == "FileSize" || k.starts_with("UInt") || k.starts_with("unsigned") => format!("{u}"),
            _ => { let s = 64 - 8 * size as u32; format!("{}", ((u << s) as i64) >> s) }
        };
        self.done(n);
        Ok(v)
    }
    fn string(&mut self, n: &Node) -> Res<String> {
        let (l, _) = n.list().ok_or("a text of no known layout")?;
        let len = self.c.count()?;
        let v = clean(self.c.take(len)?);
        self.done(l);
        if !std::ptr::eq(l, n) { self.done(n); }
        Ok(v)
    }
    /// A value that goes on its key's own line, if this is one.
    fn short(&mut self, n: &Node) -> Res<Option<String>> {
        if n.kind == "string" { return self.string(n).map(Some); }
        if n.pointer() {
            let file = self.number(&n.kids[0])?.parse::<usize>().unwrap_or(0);
            let id = self.number(&n.kids[1])?;
            self.done(n);
            return Ok(Some(match file.checked_sub(1).and_then(|i| self.files.get(i)) { Some((g, t)) => format!("{{fileID: {id}, guid: {g}, type: {t}}}"), None => format!("{{fileID: {id}}}") }));
        }
        if n.braced() {
            let mut v = String::from("{");
            for (i, k) in n.kids.iter().enumerate() { let x = self.number(k)?; let _ = write!(v, "{}{}: {x}", if i > 0 { ", " } else { "" }, k.name); }
            v.push('}');
            self.done(n);
            return Ok(Some(v));
        }
        if n.leaf() { return self.number(n).map(Some); }
        Ok(None)
    }
    /// What follows `key:`, on its line or on lines of its own below a key that stands `at` spaces in.
    fn after(&mut self, n: &Node, at: usize) -> Res<()> {
        self.full()?;
        if n.kind != "string" {
            if let Some((l, item)) = n.list() {
                let count = self.c.count()?;
                if item.leaf() && item.size == 1 {
                    // bytes are written in one run of hex
                    let b = self.c.take(count)?;
                    if self.out.len().saturating_add(2 * count) > MOST_TEXT { return Err("too much in it"); }
                    self.out.push(' ');
                    for x in b { let _ = write!(self.out, "{x:02x}"); }
                    self.out.push('\n');
                } else if count == 0 { self.out.push_str(" []\n"); }
                else {
                    self.out.push('\n');
                    for _ in 0..count {
                        let was = self.c.at;
                        self.item(item, at)?;
                        // or a count could go round for nothing
                        if self.c.at == was { return Err("a list of nothing"); }
                    }
                }
                self.done(l);
                if !std::ptr::eq(l, n) { self.done(n); }
                return Ok(());
            }
        }
        match self.short(n)? {
            Some(v) => { self.out.push(' '); self.out.push_str(&v); self.out.push('\n'); }
            None => { self.out.push('\n'); for k in &n.kids { self.field(k, at + 2)?; } self.done(n); }
        }
        Ok(())
    }
    fn field(&mut self, n: &Node, at: usize) -> Res<()> {
        self.pad(at);
        self.out.push_str(&n.name);
        self.out.push(':');
        self.after(n, at)
    }
    /// One of a list, behind its dash.
    fn item(&mut self, n: &Node, at: usize) -> Res<()> {
        self.full()?;
        self.pad(at);
        self.out.push_str("- ");
        if let Some((first, second)) = n.named() {
            let key = match &first.kids[..] { [s] if s.kind == "string" => { let k = self.string(s)?; self.done(first); k } _ => self.string(first)? };
            self.out.push_str(&key);
            self.out.push(':');
            self.after(second, at + 2)?;
            self.done(n);
        } else if n.kind != "string" && n.list().is_some() {
            self.out.push_str("list:");
            self.after(n, at + 2)?;
        } else if let Some(v) = self.short(n)? {
            self.out.push_str(&v);
            self.out.push('\n');
        } else {
            for (i, k) in n.kids.iter().enumerate() {
                if i > 0 { self.pad(at + 2); }
                self.out.push_str(&k.name);
                self.out.push(':');
                self.after(k, at + 2)?;
            }
            self.done(n);
        }
        Ok(())
    }
}

/// The parts of a binary file, each under the heading text gives it.
pub fn text(b: &[u8]) -> Result<String, &'static str> {
    if !is(b) { return Err(SHORT); }
    let be = |i: usize| u32::from_be_bytes(b[i..i + 4].try_into().unwrap());
    let (version, data) = (be(8), be(12) as usize);
    if !matches!(version, 9 | 15 | 17) { return Err("by a version of Unity afk does not read"); }
    if b[16] != 0 { return Err("written big end first"); }
    let mut c = Cur { b, at: 20 };
    c.word()?; // the version of Unity
    c.i32()?; // the platform
    if version >= 15 && c.u8()? == 0 { return Err("it does not describe its own layout"); }
    // the layout of each type, by the number objects name it with, and its class where that is said here
    let mut types: HashMap<i32, (i32, Node)> = HashMap::new();
    let mut nodes = 0;
    let n = c.count()?;
    if n == 0 { return Err("it does not describe its own layout"); }
    for i in 0..n {
        let class = c.i32()?;
        let t = if version == 9 { (class, (class, Node::old(&mut c, 0, &mut nodes)?)) } else {
            if version == 17 {
                c.take(3)?; // whether stripped, which script
                if class == 114 { c.take(16)?; }
            } else if class < 0 { c.take(16)?; }
            c.take(16)?; // a hash of the layout
            let key = if version == 17 { i as i32 } else { class };
            (key, (class, Node::flat(&mut c, &mut nodes)?))
        };
        types.insert(t.0, t.1);
    }
    let long = version < 14 && c.i32()? != 0;
    let n = c.count()?;
    let mut objects = Vec::new();
    for _ in 0..n {
        let id = if version >= 14 { c.align(); c.i64()? } else if long { c.i64()? } else { c.i32()? as i64 };
        let (at, len, key) = (c.u32()? as usize, c.u32()? as usize, c.i32()?);
        let class = match version { 9 => { let x = c.u16()?; c.u16()?; Some(x as i32) } 15 => { let x = c.u16()?; c.take(3)?; Some(x as i32) } _ => None };
        objects.push((id, data.checked_add(at).ok_or(SHORT)?, len, key, class));
    }
    if version >= 11 {
        for _ in 0..c.count()? { c.i32()?; c.align(); c.i64()?; }
    }
    let mut files = Vec::new();
    for _ in 0..c.count()? {
        c.word()?;
        // as text writes it: each byte's low half first
        let guid: String = c.take(16)?.iter().map(|x| format!("{:x}{:x}", x & 15, x >> 4)).collect();
        let kind = c.i32()?;
        c.word()?; // its path
        files.push((guid, kind));
    }
    let mut out = String::from("%YAML 1.1\n");
    for (id, at, len, key, class) in objects {
        let (of, tree) = types.get(&key).ok_or("an object of a type it does not describe")?;
        let part = at.checked_add(len).and_then(|end| b.get(at..end)).ok_or(SHORT)?;
        // an object that only stands for one in a prefab held here
        let stripped = tree.kind == "EditorExtension";
        let class = class.unwrap_or(*of);
        let _ = writeln!(out, "--- !u!{class} &{id}{}\n{}:", if stripped { " stripped" } else { "" }, tree.kind);
        let mut s = Say { c: Cur { b: part, at: 0 }, files: &files, out: &mut out };
        for k in &tree.kids { s.field(k, 2)?; }
        s.full()?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{saved, Y};
    /// A name every file may use is found where Unity's own files point for it.
    #[test]
    fn common_names_stand_where_unity_points() {
        for (at, w) in [(49, "Array"), (172, "GameObject"), (263, "MonoBehaviour"), (427, "m_Name"), (734, "Prefab"), (884, "Transform")] {
            assert_eq!(COMMON[at..].split('\0').next(), Some(w), "{at}");
        }
    }
    fn small() -> Vec<(i32, i64, Y)> {
        vec![(1, 7, Y::s("GameObject", vec![
            ("m_Name", Y::T("A {brace\n--- !u!1 &9".into())),
            ("m_IsActive", Y::B(true)),
            ("m_Component", Y::L(vec![Y::Pair(Box::new(Y::I(4)), Box::new(Y::P(0, 8)))])),
            ("m_Offsets", Y::L(vec![])),
            ("m_Data", Y::Bytes(vec![0, 171, 5])),
            ("m_TexEnvs", Y::L(vec![Y::Pair(Box::new(Y::s("FastPropertyName", vec![("name", Y::T("_MainTex".into()))])), Box::new(Y::s("UnityTexEnv", vec![("m_Texture", Y::P(1, 2800000)), ("m_Scale", Y::V(vec![("x", 1.5), ("y", -2.0)]))])))])),
            ("m_Floats", Y::L(vec![Y::Pair(Box::new(Y::T("_Cut".into())), Box::new(Y::F(0.25)))])),
            ("m_LODs", Y::L(vec![Y::s("LOD", vec![("screenRelativeHeight", Y::F(0.5)), ("renderers", Y::L(vec![Y::s("LODRenderer", vec![("renderer", Y::P(0, -3))])]))])])),
        ]))]
    }
    /// Every version afk reads says the same text, as Unity writes it.
    #[test]
    fn a_binary_file_is_said_as_its_text() {
        let guid = "0123456789abcdef0123456789abcdef";
        let want = format!("%YAML 1.1\n--- !u!1 &7\nGameObject:\n  m_Name: A (brace --- !u!1 &9\n  m_IsActive: 1\n  m_Component:\n  - first: 4\n    second: {{fileID: 8}}\n  m_Offsets: []\n  m_Data: 00ab05\n  m_TexEnvs:\n  - _MainTex:\n      m_Texture: {{fileID: 2800000, guid: {guid}, type: 3}}\n      m_Scale: {{x: 1.5, y: -2}}\n  m_Floats:\n  - _Cut: 0.25\n  m_LODs:\n  - screenRelativeHeight: 0.5\n    renderers:\n    - renderer: {{fileID: -3}}\n");
        for v in [9, 15, 17] {
            let b = saved(v, &small(), &[(guid, 3)]);
            assert!(is(&b));
            assert_eq!(text(&b).unwrap(), want, "version {v}");
            assert_eq!(said(&b).unwrap(), want);
        }
        assert_eq!(said(b"%YAML 1.1\nx").unwrap(), "%YAML 1.1\nx");
    }
    /// An object standing for one in a held prefab is marked as stripped.
    #[test]
    fn a_stripped_object_says_so() {
        let b = saved(15, &[(4, 11, Y::s("EditorExtension", vec![("m_PrefabInternal", Y::P(0, 5))]))], &[]);
        assert_eq!(text(&b).unwrap(), "%YAML 1.1\n--- !u!4 &11 stripped\nEditorExtension:\n  m_PrefabInternal: {fileID: 5}\n");
    }
    /// Damage is an error, never a panic, and a length in the file is not taken on trust.
    #[test]
    fn a_damaged_binary_file_is_an_error() {
        for v in [9, 15, 17] {
            let whole = saved(v, &small(), &[("0123456789abcdef0123456789abcdef", 3)]);
            // cut anywhere, with its own length said anew
            for n in 20..whole.len() {
                let mut b = whole[..n].to_vec();
                b[4..8].copy_from_slice(&(n as u32).to_be_bytes());
                if (b[12..16] != [0; 4]) && u32::from_be_bytes(b[12..16].try_into().unwrap()) as usize > n { b[12..16].copy_from_slice(&(n as u32).to_be_bytes()); }
                assert!(is(&b));
                assert!(text(&b).is_err(), "version {v} cut at {n}");
            }
            // any byte made large or odd
            for i in 0..whole.len() {
                for x in [0x00, 0x01, 0x7f, 0x80, 0xff] {
                    let mut b = whole.clone();
                    b[i] = x;
                    let _ = text(&b);
                    let _ = said(&b);
                }
                for x in [i32::MAX, -1, 1 << 24] {
                    let mut b = whole.clone();
                    if i + 4 <= b.len() { b[i..i + 4].copy_from_slice(&x.to_le_bytes()); let _ = text(&b); }
                }
            }
        }
        let mut odd = saved(9, &small(), &[]);
        odd[11] = 14;
        assert_eq!(said(&odd).unwrap_err(), "saved as binary: by a version of Unity afk does not read");
    }
    /// A list of things of no size would go round for as long as it says; a layout has a depth it may not pass.
    #[test]
    fn what_a_file_says_of_itself_is_bounded() {
        let nothing = saved(9, &[(1, 1, Y::s("X", vec![("m_List", Y::L(vec![Y::s("Empty", vec![]), Y::s("Empty", vec![])])), ("m_More", Y::Bytes(vec![0; 64]))]))], &[]);
        assert_eq!(text(&nothing).unwrap_err(), "a list of nothing");
        let mut deep = Y::I(1);
        for _ in 0..40 { deep = Y::s("D", vec![("d", deep)]); }
        for v in [9, 15] { assert!(text(&saved(v, &[(1, 1, Y::s("X", vec![("d", deep.clone())]))], &[])).is_err(), "too deep a layout, version {v}"); }
    }
}
