//! The text form of an FBX file, from version 7, read into the same nodes as the binary form.
use super::{N, P};

struct T<'a> { b: &'a [u8], at: usize }
impl<'a> T<'a> {
    fn peek(&self) -> Option<u8> { self.b.get(self.at).copied() }
    /// Past the blanks on this line; with `lines`, past line ends and comments too.
    fn skip(&mut self, lines: bool) {
        while let Some(c) = self.peek() {
            match c {
                b' ' | b'\t' | b'\r' => self.at += 1,
                b'\n' if lines => self.at += 1,
                b';' if lines => while self.peek().is_some_and(|c| c != b'\n') { self.at += 1 },
                _ => return,
            }
        }
    }
    fn eat(&mut self, c: u8) -> Option<()> {
        if self.peek()? != c { return None; }
        self.at += 1;
        Some(())
    }
    fn until(&mut self, end: impl Fn(u8) -> bool) -> &'a [u8] {
        let from = self.at;
        while self.peek().is_some_and(|c| !end(c)) { self.at += 1; }
        &self.b[from..self.at]
    }
    fn name(&mut self) -> Option<&'a [u8]> {
        let n = self.until(|c| matches!(c, b':' | b'\n' | b'{' | b'}' | b'"' | b','));
        self.eat(b':')?;
        let n = n.trim_ascii();
        (!n.is_empty()).then_some(n)
    }
    fn value(&mut self) -> Option<P<'a>> {
        if self.peek()? == b'"' {
            self.at += 1;
            let s = self.until(|c| c == b'"');
            self.eat(b'"')?;
            return Some(P::S(s));
        }
        let w = self.until(|c| matches!(c, b',' | b'{' | b'}' | b' ' | b'\t' | b'\r' | b'\n' | b';'));
        if w.is_empty() { return None; }
        let t = std::str::from_utf8(w).ok();
        Some(match (t.and_then(|t| t.parse().ok()), t.and_then(|t| t.parse().ok())) {
            (Some(i), _) => P::I(i),
            (None, Some(f)) => P::F(f),
            (None, None) => P::S(w),
        })
    }
    /// `*12 { a: 1,2,3 }`: how many numbers, and the text that holds them.
    fn array(&mut self) -> Option<P<'a>> {
        self.eat(b'*')?;
        let n = std::str::from_utf8(self.until(|c| !c.is_ascii_digit())).ok()?.parse().ok()?;
        self.skip(true);
        self.eat(b'{')?;
        self.skip(true);
        // an empty one may leave the line of numbers out
        let text = if self.peek()? == b'}' { &self.b[self.at..self.at] } else {
            if self.name()? != b"a" { return None; }
            self.until(|c| matches!(c, b'{' | b'}'))
        };
        self.eat(b'}')?;
        Some(P::T { n, text })
    }
    fn node(&mut self, depth: usize) -> Option<N<'a>> {
        if depth > 64 { return None; }
        let name = self.name()?;
        let (mut p, mut k) = (Vec::new(), Vec::new());
        self.skip(false);
        if self.peek() == Some(b'*') { p.push(self.array()?); return Some(N { name, p, k }); }
        loop {
            match self.peek() {
                // a list goes on to the next line past its comma
                Some(b',') => { self.at += 1; self.skip(true); }
                None | Some(b'\n' | b'{' | b'}' | b';') => break,
                _ => {
                    p.push(self.value()?);
                    self.skip(false);
                    let end = self.at;
                    self.skip(true);
                    if self.peek() != Some(b',') { self.at = end; }
                }
            }
        }
        self.skip(false);
        if self.peek() == Some(b'{') {
            self.at += 1;
            loop {
                self.skip(true);
                if self.eat(b'}').is_some() { break; }
                k.push(self.node(depth + 1)?);
            }
        }
        Some(N { name, p, k })
    }
}

/// The nodes at the top of a file, as far as it can be read.
pub(super) fn top(b: &[u8]) -> Result<Vec<N<'_>>, &'static str> {
    let b = b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b);
    if !b.trim_ascii_start().starts_with(b";") { return Err("not an FBX file"); }
    // version 6 holds its meshes and connections another way
    let head = &b[..b.len().min(4096)];
    let version = head.windows(11).position(|w| w == b"FBXVersion:").and_then(|i| {
        let rest = head[i + 11..].trim_ascii_start();
        std::str::from_utf8(&rest[..rest.iter().take_while(|c| c.is_ascii_digit()).count()]).ok()?.parse::<u32>().ok()
    });
    if version.is_some_and(|v| v < 7000) { return Err("text FBX 6, not measured"); }
    let mut t = T { b, at: 0 };
    let mut out = Vec::new();
    loop {
        t.skip(true);
        let Some(mut n) = t.node(0) else { break };
        // an object is named `Class::name` here, and the name alone is wanted
        if n.name == b"Objects" {
            for o in &mut n.k {
                if let Some(P::S(s)) = o.p.get_mut(1) { if let Some(i) = s.windows(2).position(|w| w == b"::") { *s = &s[i + 2..]; } }
            }
        }
        out.push(n);
    }
    Ok(out)
}

/// The numbers of an array, when there are as many as it says.
pub(super) fn numbers<T: std::str::FromStr>(n: usize, text: &[u8]) -> Option<Vec<T>> {
    let mut v = Vec::new();
    for w in std::str::from_utf8(text).ok()?.split(',').map(str::trim).filter(|w| !w.is_empty()) {
        if v.len() == n { return None; }
        v.push(w.parse().ok()?);
    }
    (v.len() == n).then_some(v)
}
