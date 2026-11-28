//! Pictures: reads PNG, says what a sprite can be used as, and draws numbered contact sheets.
use std::path::Path;

pub type Px = [u8; 4];
#[derive(Clone)]
pub struct Pic { pub w: usize, pub h: usize, pub px: Vec<Px> }
pub const SIDE: usize = 16384;
pub const AREA: usize = 64 << 20;

impl Pic {
    pub fn new(w: usize, h: usize, c: Px) -> Pic { Pic { w, h, px: vec![c; w * h] } }
    fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, c: Px) {
        for j in y..(y + h).min(self.h) { for i in x..(x + w).min(self.w) { self.px[j * self.w + i] = c; } }
    }
    /// Drawn over what is there.
    fn over(&mut self, p: &Pic, x: usize, y: usize) {
        for j in 0..p.h.min(self.h.saturating_sub(y)) {
            for i in 0..p.w.min(self.w.saturating_sub(x)) {
                let (s, d) = (p.px[j * p.w + i], &mut self.px[(y + j) * self.w + x + i]);
                let a = s[3] as u32;
                for k in 0..3 { d[k] = ((s[k] as u32 * a + d[k] as u32 * (255 - a) + 127) / 255) as u8; }
                d[3] = 255;
            }
        }
    }
    /// Made smaller only, to hold many at once; its own size is kept for the caller to say.
    pub fn shrunk(self, side: usize) -> Pic { if self.w > side || self.h > side { self.fit(side, side) } else { self } }
    /// The average of what each new pixel covers, weighted by how solid it is.
    /// The sum of what can be seen of it: what is wholly see-through has no colour.
    pub fn sum(&self) -> String {
        let mut s = crate::util::Sum::new();
        s.add(format!("{}x{}", self.w, self.h).as_bytes());
        for c in self.px.chunks(4096) { s.add(&c.iter().flat_map(|p| if p[3] == 0 { [0; 4] } else { *p }).collect::<Vec<_>>()); }
        s.end()
    }
    pub fn fit(&self, w: usize, h: usize) -> Pic {
        let k = (w as f64 / self.w as f64).min(h as f64 / self.h as f64);
        let (nw, nh) = (((self.w as f64 * k) as usize).max(1), ((self.h as f64 * k) as usize).max(1));
        let mut o = Pic::new(nw, nh, [0; 4]);
        let span = |i: usize, n: usize, from: usize| { let a = i * from / n; (a, ((i + 1) * from).div_ceil(n).max(a + 1).min(from)) };
        for y in 0..nh {
            let (y0, y1) = span(y, nh, self.h);
            for x in 0..nw {
                let (x0, x1) = span(x, nw, self.w);
                let (mut c, mut a) = ([0u64; 3], 0u64);
                for j in y0..y1 { for p in &self.px[j * self.w + x0..j * self.w + x1] { let q = p[3] as u64; a += q; for i in 0..3 { c[i] += p[i] as u64 * q; } } }
                if a > 0 { o.px[y * nw + x] = [(c[0] / a) as u8, (c[1] / a) as u8, (c[2] / a) as u8, (a / ((x1 - x0) * (y1 - y0)) as u64) as u8]; }
            }
        }
        o
    }
}

/// A small copy made of the picture's own points, so a chart's colours stay what they are.
pub fn points(p: &Pic, side: usize) -> Pic {
    if p.w <= side && p.h <= side { return p.clone(); }
    let (w, h) = (p.w.min(side), p.h.min(side));
    let mut o = Pic::new(w, h, [0; 4]);
    for y in 0..h { for x in 0..w { o.px[y * w + x] = p.px[(y * 2 + 1) * p.h / (h * 2) * p.w + (x * 2 + 1) * p.w / (w * 2)]; } }
    o
}
pub fn load(p: &Path) -> Result<Pic, String> {
    let b = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let is_tga = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("tga"));
    if is_tga { tga(&b) } else { decode(&b) }.ok_or_else(|| format!("{}: not a picture that can be read (TGA, or PNG that is not interlaced)", p.display()))
}
/// TGA: grey, palette or colour, packed or not.
pub fn tga(b: &[u8]) -> Option<Pic> {
    let u = |o: usize| Some(u16::from_le_bytes([*b.get(o)?, *b.get(o + 1)?]) as usize);
    let (id, kind, w, h, bits, how) = (*b.first()? as usize, *b.get(2)?, u(12)?, u(14)?, *b.get(16)? as usize, *b.get(17)?);
    if w == 0 || h == 0 || w > SIDE || h > SIDE || w * h > AREA { return None; }
    let colour = |c: &[u8]| -> Px { match c.len() { 1 => [c[0], c[0], c[0], 255], 2 => { let v = u16::from_le_bytes([c[0], c[1]]); let k = |s: u16| ((v >> s & 31) * 255 / 31) as u8; [k(10), k(5), k(0), 255] } 3 => [c[2], c[1], c[0], 255], _ => [c[2], c[1], c[0], c[3]] } };
    let (first, count, each) = (u(3)?, u(5)?, *b.get(7)? as usize);
    let mut at = 18 + id;
    let mut pal = Vec::new();
    if *b.get(1)? == 1 {
        let n = each.div_ceil(8);
        if !matches!(n, 2..=4) { return None; }
        pal = b.get(at..at + count * n)?.chunks_exact(n).map(colour).collect();
        at += count * n;
    }
    let n = bits.div_ceil(8);
    let ok = match kind & 7 { 1 => n == 1 && !pal.is_empty(), 2 => matches!(n, 2..=4), 3 => n == 1, _ => false };
    if !ok || !matches!(kind, 1..=3 | 9..=11) { return None; }
    // the alpha of a file that says it keeps none is not alpha
    let bare = how & 15 == 0 && n == 4;
    let px = |c: &[u8]| -> Option<Px> { let mut q = if kind & 7 == 1 { *pal.get((c[0] as usize).checked_sub(first)?)? } else { colour(c) }; if bare { q[3] = 255; } Some(q) };
    let mut v: Vec<Px> = Vec::new();
    while v.len() < w * h {
        if kind < 8 { v.push(px(b.get(at..at + n)?)?); at += n; continue; }
        let head = *b.get(at)?;
        at += 1;
        let many = (head & 127) as usize + 1;
        if head & 128 != 0 { let c = px(b.get(at..at + n)?)?; at += n; v.resize((v.len() + many).min(w * h), c); }
        else { for _ in 0..many { if v.len() < w * h { v.push(px(b.get(at..at + n)?)?); } at += n; } }
    }
    let mut o = Pic::new(w, h, [0; 4]);
    for y in 0..h { for x in 0..w { o.px[y * w + x] = v[(if how & 32 == 0 { h - 1 - y } else { y }) * w + if how & 16 != 0 { w - 1 - x } else { x }]; } }
    Some(o)
}
pub fn decode(b: &[u8]) -> Option<Pic> {
    if !b.starts_with(b"\x89PNG\r\n\x1a\n") { return None; }
    let be = |o: usize| Some(u32::from_be_bytes(b.get(o..o + 4)?.try_into().ok()?) as usize);
    let (mut at, mut z, mut pal, mut trns, mut head) = (8, Vec::new(), Vec::new(), Vec::new(), None);
    while let (Some(n), Some(t)) = (be(at), b.get(at + 4..at + 8)) {
        let Some(d) = b.get(at + 8..(at + 8).checked_add(n)?) else { break };
        match t {
            b"IHDR" if n >= 13 => head = Some((be(at + 8)?, be(at + 12)?, d[8] as usize, d[9], d[12])),
            b"PLTE" => pal = d.to_vec(),
            b"tRNS" => trns = d.to_vec(),
            b"IDAT" => z.extend_from_slice(d),
            b"IEND" => break,
            _ => {}
        }
        at += n + 12;
    }
    let (w, h, depth, kind, lace) = head?;
    let ch = match kind { 0 | 3 => 1, 2 => 3, 4 => 2, 6 => 4, _ => return None };
    if w == 0 || h == 0 || w > SIDE || h > SIDE || w * h > AREA || lace != 0 || !matches!(depth, 1 | 2 | 4 | 8 | 16) { return None; }
    if depth < 8 && ch > 1 { return None; }
    let (row, bpp) = ((w * ch * depth).div_ceil(8), (ch * depth / 8).max(1));
    let mut d = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&z, (row + 1) * h + 64).ok()?;
    if d.len() < (row + 1) * h { return None; }
    for y in 0..h {
        let (a, f) = (y * (row + 1) + 1, d[y * (row + 1)]);
        for i in 0..row {
            let l = if i >= bpp { d[a + i - bpp] as i32 } else { 0 };
            let u = if y > 0 { d[a + i - row - 1] as i32 } else { 0 };
            let c = if y > 0 && i >= bpp { d[a + i - row - 1 - bpp] as i32 } else { 0 };
            let p = match f {
                0 => 0, 1 => l, 2 => u, 3 => (l + u) / 2,
                4 => { let q = l + u - c; let (x, y, z) = ((q - l).abs(), (q - u).abs(), (q - c).abs()); if x <= y && x <= z { l } else if y <= z { u } else { c } }
                _ => return None,
            };
            d[a + i] = d[a + i].wrapping_add(p as u8);
        }
    }
    let mut o = Pic::new(w, h, [0, 0, 0, 255]);
    let key16 = |i: usize| trns.get(i * 2..i * 2 + 2).map(|v| u16::from_be_bytes([v[0], v[1]]));
    for y in 0..h {
        let r = &d[y * (row + 1) + 1..][..row];
        let s = |i: usize| -> u16 { match depth { 16 => u16::from_be_bytes([r[i * 2], r[i * 2 + 1]]), 8 => r[i] as u16, _ => (r[i * depth / 8] >> (8 - depth - i * depth % 8) & ((1 << depth) - 1)) as u16 } };
        let e = |v: u16| -> u8 { match depth { 16 => (v >> 8) as u8, 8 => v as u8, _ => (v as u32 * 255 / ((1 << depth) - 1)) as u8 } };
        for x in 0..w {
            o.px[y * w + x] = match kind {
                0 => { let v = s(x); let g = e(v); [g, g, g, if key16(0) == Some(v) { 0 } else { 255 }] }
                2 => { let v = [s(x * 3), s(x * 3 + 1), s(x * 3 + 2)]; [e(v[0]), e(v[1]), e(v[2]), if trns.len() >= 6 && (0..3).all(|k| key16(k) == Some(v[k])) { 0 } else { 255 }] }
                3 => { let i = s(x) as usize; let c = pal.get(i * 3..i * 3 + 3)?; [c[0], c[1], c[2], trns.get(i).copied().unwrap_or(255)] }
                4 => { let g = e(s(x * 2)); [g, g, g, e(s(x * 2 + 1))] }
                _ => [e(s(x * 4)), e(s(x * 4 + 1)), e(s(x * 4 + 2)), e(s(x * 4 + 3))],
            };
        }
    }
    Some(o)
}
pub fn encode(p: &Pic) -> Vec<u8> {
    let mut raw = Vec::with_capacity(p.h * (p.w * 3 + 1));
    let n = if p.px.iter().all(|c| c[3] == 255) { 3 } else { 4 };
    for y in 0..p.h { raw.push(0); for c in &p.px[y * p.w..(y + 1) * p.w] { raw.extend_from_slice(&c[..n]); } }
    let mut o = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |t: &[u8], d: &[u8]| {
        o.extend_from_slice(&(d.len() as u32).to_be_bytes());
        let at = o.len();
        o.extend_from_slice(t);
        o.extend_from_slice(d);
        let crc = o[at..].iter().fold(!0u32, |mut c, b| { c ^= *b as u32; for _ in 0..8 { c = if c & 1 == 1 { c >> 1 ^ 0xedb88320 } else { c >> 1 }; } c });
        o.extend_from_slice(&(!crc).to_be_bytes());
    };
    let mut head = Vec::new();
    for v in [p.w, p.h] { head.extend_from_slice(&(v as u32).to_be_bytes()); }
    head.extend_from_slice(&[8, if n == 3 { 2 } else { 6 }, 0, 0, 0]);
    chunk(b"IHDR", &head);
    chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
    chunk(b"IEND", &[]);
    o
}

/// What a sprite can be used as, worked out from its pixels.
#[derive(Debug, PartialEq)]
pub struct Sprite {
    /// Where anything is drawn: x, y, width, height.
    pub drawn: [usize; 4],
    /// One grey or white tone: it takes any colour it is multiplied by.
    pub tint: bool,
    /// Average colour of what is drawn.
    pub colour: [u8; 3],
    /// Share of the drawn box that is filled.
    pub filled: f32,
    /// Left, right, top and bottom borders to keep when it is stretched; none in a direction it cannot stretch.
    pub across: Option<[usize; 2]>,
    pub down: Option<[usize; 2]>,
    /// No pixel is see-through.
    pub opaque: bool,
    /// A frame's empty middle: how far in it starts from each side (left, right, top, bottom).
    pub hole: Option<[usize; 4]>,
    /// The borders are of a frame whose edges vary a little, so stretching shows slightly.
    pub about: bool,
}
pub fn sprite(p: &Pic) -> Option<Sprite> {
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    let (mut c, mut a, mut grey, mut opaque) = ([0u64; 3], 0u64, 0u64, true);
    for (i, q) in p.px.iter().enumerate() {
        if q[3] != 255 { opaque = false; }
        if q[3] < 8 { continue; }
        let (x, y) = (i % p.w, i / p.w);
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        let w = q[3] as u64;
        a += w;
        for k in 0..3 { c[k] += q[k] as u64 * w; }
        let (lo, hi) = (q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2]));
        if hi - lo <= 12 { grey += w; }
    }
    if a == 0 { return None; }
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    let colour = c.map(|k| (k / a) as u8);
    let at = |x: usize, y: usize| p.px[y * p.w + x];
    let same = |a: Px, b: Px| (a[3] < 4 && b[3] < 4) || (0..4).all(|k| a[k].abs_diff(b[k]) <= 3);
    // the longest run of neighbours that are all alike is what may be stretched
    let run = |n: usize, alike: &dyn Fn(usize) -> bool| -> Option<[usize; 2]> {
        let (mut best, mut from) = ((0, 0), 0);
        for i in 0..n {
            if i + 1 == n || !alike(i) { if i + 1 - from > best.1 - best.0 { best = (from, i + 1); } from = i + 1; }
        }
        let len = best.1 - best.0;
        (len >= 4 && len * 8 >= n).then_some([best.0, n - best.1])
    };
    // a frame: empty from its middle outwards, as far as a box can grow and stay empty
    let hole = {
        let empty = |a: usize, b: usize, c: usize, d: usize| (c..=d).all(|y| (a..=b).all(|x| at(x, y)[3] < 8));
        let (mut a, mut c) = (x0 + w / 2, y0 + h / 2);
        let (mut b, mut d) = (a, c);
        let mut go = empty(a, b, c, d);
        let found = go;
        while go {
            go = false;
            if a > x0 && empty(a - 1, a - 1, c, d) { a -= 1; go = true; }
            if b < x1 && empty(b + 1, b + 1, c, d) { b += 1; go = true; }
            if c > y0 && empty(a, b, c - 1, c - 1) { c -= 1; go = true; }
            if d < y1 && empty(a, b, d + 1, d + 1) { d += 1; go = true; }
        }
        // open at a side, or too small to hold anything: not a frame
        (found && a > x0 && b < x1 && c > y0 && d < y1 && (b - a) * 3 > w && (d - c) * 3 > h).then_some([a, p.w - 1 - b, c, p.h - 1 - d])
    };
    let across = run(w, &|i| (y0..=y1).all(|y| same(at(x0 + i, y), at(x0 + i + 1, y))));
    let down = run(h, &|i| (x0..=x1).all(|x| same(at(x, y0 + i), at(x, y0 + i + 1))));
    // painted metal never repeats exactly: in a frame, what looks like its middle may be stretched
    let near = |n: usize, off: &dyn Fn(usize, usize) -> u64, over: usize| -> Option<[usize; 2]> {
        let like = |i: usize| off(i, n / 2) <= 12 * over as u64;
        let (mut l, mut r) = (n / 2, n / 2);
        while l > 0 && like(l - 1) { l -= 1; }
        while r + 1 < n && like(r + 1) { r += 1; }
        ((r - l) * 5 >= n).then_some([l, n - 1 - r])
    };
    let diff = |a: Px, b: Px| (0..4).map(|k| a[k] as i64 * if k < 3 { a[3] as i64 } else { 255 } - b[k] as i64 * if k < 3 { b[3] as i64 } else { 255 }).map(|d| d.unsigned_abs() / 255).sum::<u64>() / 4;
    let (mut across, mut down, mut about) = (across, down, false);
    if hole.is_some() {
        // only the drawn parts are compared, or the empty middle would hide every difference
        let solid = |a: Px, b: Px| if a[3].max(b[3]) < 8 { None } else { Some(diff(a, b)) };
        // an even stretch of nothing but corner is not what a frame stretches by
        if across.is_none_or(|b| b[0] > w / 2 || b[1] > w / 2) {
            let f = |i: usize, j: usize| { let v: Vec<u64> = (y0..=y1).filter_map(|y| solid(at(x0 + i, y), at(x0 + j, y))).collect(); v.iter().sum::<u64>() * h as u64 / v.len().max(1) as u64 };
            if let Some(b) = near(w, &f, h) { across = Some(b); about = true; }
        }
        if down.is_none_or(|b| b[0] > h / 2 || b[1] > h / 2) {
            let f = |i: usize, j: usize| { let v: Vec<u64> = (x0..=x1).filter_map(|x| solid(at(x, y0 + i), at(x, y0 + j))).collect(); v.iter().sum::<u64>() * w as u64 / v.len().max(1) as u64 };
            if let Some(b) = near(h, &f, w) { down = Some(b); about = true; }
        }
    }
    // borders are counted from the edge of the file, as engines do
    let across = across.map(|[l, r]| [l + x0, r + p.w - 1 - x1]);
    let down = down.map(|[t, b]| [t + y0, b + p.h - 1 - y1]);
    Some(Sprite { drawn: [x0, y0, w, h], tint: grey * 100 >= a * 98 && colour.iter().all(|k| *k >= 190), colour, filled: a as f32 / 255.0 / (w * h) as f32, across, down, opaque, hole, about })
}
/// A sprite made ready for a game: cut to what is drawn, no side longer than `side`, and the borders it then has.
pub fn ready(p: &Pic, side: usize) -> Option<(Pic, Sprite)> {
    let mut s = sprite(p)?;
    let [x, y, w, h] = s.drawn;
    let mut c = Pic::new(w, h, [0; 4]);
    for j in 0..h { c.px[j * w..(j + 1) * w].copy_from_slice(&p.px[(y + j) * p.w + x..][..w]); }
    let (right, bottom) = (p.w - x - w, p.h - y - h);
    let mut c = c.shrunk(side.max(1));
    // what is empty takes the sprite's own colour, so no edge is darkened when it is drawn smoothed
    for q in &mut c.px { if q[3] == 0 { *q = [s.colour[0], s.colour[1], s.colour[2], 0]; } }
    // rounded up, and always leaving something between the two to stretch
    let part = |b: Option<[usize; 2]>, off: [usize; 2], from: usize, to: usize| {
        let b = b.map(|b| [0, 1].map(|i| (b[i].saturating_sub(off[i]) * to).div_ceil(from)))?;
        (b[0] + b[1] < to).then_some(b)
    };
    s.across = part(s.across, [x, right], w, c.w);
    s.down = part(s.down, [y, bottom], h, c.h);
    s.hole = s.hole.map(|b| [(b[0] - x) * c.w / w, (b[1] - right) * c.w / w, (b[2] - y) * c.h / h, (b[3] - bottom) * c.h / h]);
    s.drawn = [0, 0, c.w, c.h];
    Some((c, s))
}
impl Sprite {
    pub fn json(&self) -> String {
        let l = |v: Option<[usize; 2]>| v.map(|v| format!("[{},{}]", v[0], v[1])).unwrap_or("null".into());
        let [x, y, w, h] = self.drawn;
        format!("\"drawn\":[{x},{y},{w},{h}],\"tint\":{},\"colour\":\"#{:02x}{:02x}{:02x}\",\"filled\":{:.2},\"across\":{},\"down\":{},\"opaque\":{},\"hole\":{},\"about\":{}", self.tint, self.colour[0], self.colour[1], self.colour[2], self.filled, l(self.across), l(self.down), self.opaque, self.hole.map(|h| format!("[{},{},{},{}]", h[0], h[1], h[2], h[3])).unwrap_or("null".into()), self.about)
    }
    pub fn text(&self, p: &Pic) -> String {
        let mut s = Vec::new();
        if self.drawn != [0, 0, p.w, p.h] { let d = self.drawn; s.push(format!("drawn {}x{} at {},{}", d[2], d[3], d[0], d[1])); }
        s.push(if self.tint { "white: tint it".into() } else { format!("colour #{:02x}{:02x}{:02x}: not for tinting", self.colour[0], self.colour[1], self.colour[2]) });
        s.push(match (self.across, self.down) {
            (Some(a), Some(d)) => format!("stretches, borders left {} right {} top {} bottom {}", a[0], a[1], d[0], d[1]),
            (Some(a), None) => format!("stretches across, borders left {} right {}", a[0], a[1]),
            (None, Some(d)) => format!("stretches down, borders top {} bottom {}", d[0], d[1]),
            _ => "fixed shape".into(),
        });
        if self.about { s.push("not quite even, so check it".into()); }
        if let Some(h) = self.hole { s.push(format!("hole in from left {} right {} top {} bottom {}", h[0], h[1], h[2], h[3])); }
        s.push(if self.opaque { "no see-through".into() } else { format!("{:.0}% filled", self.filled * 100.0) });
        s.join(", ")
    }
}

/// Every printable ASCII letter, five across and seven down with two more for tails and the underscore, from the space on.
/// Small letters stay small: at this size a big B is easily read as an 8, and D as a 0, so ids are written in small letters.
const FONT: [u64; 95] = [
    0o0, 0o40404040400040000, 0o121200000000000000, 0o121237123712120000, 0o41724160536040000, 0o303102041023030000, 0o142224102522150000, 0o40410000000000000,
    0o20410101004020000, 0o100402020204100000, 0o425162504000000, 0o404370404000000, 0o14140410, 0o370000000000, 0o14140000, 0o10202041010200000,
    0o162123253121160000, 0o41404040404160000, 0o162101020410370000, 0o360101160101360000, 0o20612223702020000, 0o372036010121160000, 0o61020362121160000, 0o370102041010100000,
    0o162121162121160000, 0o162121170102140000, 0o1414001414000000, 0o1414001414041000, 0o20410201004020000, 0o37003700000000, 0o100402010204100000, 0o162101020400040000,
    0o162101152525160000, 0o162121372121210000, 0o362121362121360000, 0o162120202021160000, 0o342221212122340000, 0o372020362020370000, 0o372020362020200000, 0o162120272121170000,
    0o212121372121210000, 0o160404040404160000, 0o70202020222140000, 0o212224302422210000, 0o202020202020370000, 0o213325252121210000, 0o212131252321210000, 0o162121212121160000,
    0o362121362020200000, 0o162121212522150000, 0o362121362422210000, 0o172020160101360000, 0o370404040404040000, 0o212121212121160000, 0o212121212112040000, 0o212121252525120000,
    0o212112041221210000, 0o212112040404040000, 0o370102041020370000, 0o161010101010160000, 0o201010040202010000, 0o160202020202160000, 0o41221000000000000, 0o3700,
    0o100400000000000000, 0o16011721170000, 0o202026312121360000, 0o16202021160000, 0o10115232121170000, 0o16213720160000, 0o61110341010100000, 0o17212121170116,
    0o202026312121210000, 0o40014040404160000, 0o20006020202022214, 0o202022243024220000, 0o140404040404160000, 0o32252525250000, 0o26312121210000, 0o16212121160000,
    0o36212121362020, 0o17212121170101, 0o26312020200000, 0o16201601360000, 0o101034101011060000, 0o21212123150000, 0o21212112040000, 0o21212525120000,
    0o21120412210000, 0o21212121170116, 0o37020410370000, 0o20404100404020000, 0o40404040404040000, 0o100404020404100000, 0o10250200000000,
];
/// How wide a line of `s` is at scale `k`.
fn wide(s: &str, k: usize) -> usize { s.chars().count() * 6 * k }
/// A picture `side` across with a word in a box at its top left, saying what kind of drawing it is.
pub fn marked(p: &Pic, side: usize, word: &str) -> Pic {
    let side = side.max(wide(word, 1) + 8);
    let k = (side as f32 / p.w.max(p.h).max(1) as f32).min(1.0);
    let q = p.fit(((p.w as f32 * k) as usize).clamp(1, side), ((p.h as f32 * k) as usize).clamp(1, side));
    let mut o = Pic::new(side, side, [0; 4]);
    let (x, y) = ((side - q.w) / 2, (side - q.h) / 2);
    for j in 0..q.h { for i in 0..q.w { o.px[(y + j) * side + x + i] = q.px[j * q.w + i]; } }
    o.fill(0, 0, wide(word, 1) + 4, 13, [255, 255, 255, 255]);
    write(&mut o, 2, 2, word, 1, [0, 0, 0, 255]);
    o
}
/// A plain card with a few short lines on it, for a thing nothing can be drawn of.
pub fn card(side: usize, lines: &[&str]) -> Pic {
    let mut o = Pic::new(side, side, [236, 236, 236, 255]);
    for (i, l) in lines.iter().enumerate() { let l = cut(l, side / 6); write(&mut o, side.saturating_sub(wide(&l, 1)) / 2, (side / 2 + i * 12).saturating_sub(lines.len() * 6), &l, 1, [60, 60, 60, 255]); }
    o
}
/// Writes `s`; what the font lacks is written as a question mark.
fn write(p: &mut Pic, x: usize, y: usize, s: &str, k: usize, c: Px) {
    for (i, ch) in s.chars().enumerate() {
        let d = FONT[(ch as usize).checked_sub(32).filter(|d| *d < FONT.len()).unwrap_or(31)];
        for r in 0..9 { for q in 0..5 { if d >> ((8 - r) * 6 + 4 - q) & 1 == 1 { p.fill(x + (i * 6 + q) * k, y + r * k, k, k, c); } } }
    }
}
/// A name cut to `room` letters in the middle, so its start and its number stay.
pub fn cut(s: &str, room: usize) -> String {
    let c: Vec<char> = s.chars().collect();
    if c.len() <= room { return s.into(); }
    if room < 4 { return c[..room].iter().collect(); }
    let tail = (room - 2) / 3;
    let head = room - 2 - tail;
    c[..head].iter().chain(['.', '.'].iter()).chain(c[c.len() - tail..].iter()).collect()
}
/// A texture made smaller, or a normal map turned to the other handedness; what was done is said.
pub fn remade(p: Pic, side: Option<usize>, flip: bool, normal: bool) -> (Pic, Vec<String>) {
    let mut said = Vec::new();
    let was = (p.w, p.h);
    let mut p = match side { Some(s) => {
        let alpha = p.px.iter().any(|c| c[3] < 255);
        // colour under clear points is data in a texture (a mask, smoothness), so the parts are shrunk apart
        if alpha && (p.w > s || p.h > s) {
            let (mut rgb, mut a) = (p.clone(), p);
            for c in &mut rgb.px { c[3] = 255; }
            for c in &mut a.px { *c = [c[3], c[3], c[3], 255]; }
            let (mut rgb, a) = (rgb.shrunk(s), a.shrunk(s));
            for (c, v) in rgb.px.iter_mut().zip(&a.px) { c[3] = v[0]; }
            rgb
        } else { p.shrunk(s) }
    } None => p };
    if (p.w, p.h) != was { said.push(format!("{}x{} to {}x{}", was.0, was.1, p.w, p.h)); }
    if flip { for c in &mut p.px { c[1] = 255 - c[1]; } said.push("green flipped".into()); }
    if normal && ((p.w, p.h) != was) {
        // averaged arrows come out short
        for c in &mut p.px {
            let v = [0, 1, 2].map(|k| c[k] as f32 / 127.5 - 1.0);
            let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-3);
            for k in 0..3 { c[k] = ((v[k] / l + 1.0) * 127.5).round() as u8; }
        }
    }
    (p, said)
}
/// A sound as a picture: how loud over time above, and below it which pitches, low ones at the bottom.
pub fn wave(p: &crate::facts::sound::Pcm, side: usize) -> Pic {
    let (w, h) = (side, side / 2);
    let mut o = Pic::new(w, h, [16, 18, 22, 255]);
    let x = crate::facts::sound::mono(p);
    let top = h * 2 / 5;
    for c in 0..w {
        let (a, b) = (x.len() * c / w, (x.len() * (c + 1) / w).max(x.len() * c / w + 1).min(x.len()));
        let m = x.get(a..b).unwrap_or(&[]).iter().fold(0f32, |m, v| m.max(v.abs())).min(1.0);
        let t = ((m * top as f32 / 2.0) as usize).clamp(1, (top / 2).max(1));
        o.fill(c, top / 2 - t.min(top / 2), 1, t * 2, [120, 200, 255, 255]);
    }
    let low = h - top;
    for (c, col) in crate::facts::sound::picture(p, w, low).into_iter().enumerate() {
        for (k, v) in col.into_iter().enumerate() {
            let v = v.clamp(0.0, 1.0);
            o.px[(h - 1 - k) * w + c] = [(v * 2.0).min(1.0), (v * 2.0 - 0.8).clamp(0.0, 1.0), (0.4 - (v - 0.4).abs()).max(0.0)].map(|q| (q * 255.0) as u8 ).iter().copied().chain([255]).collect::<Vec<_>>().try_into().unwrap();
        }
    }
    o
}
/// The plain back a picture stands out from most. What counts is the part of it nearest the back: dark wheels vanish on dark under a white car.
fn behind(p: &Pic) -> Px {
    let mut l: Vec<u8> = p.px.iter().step_by((p.px.len() / 4096).max(1)).filter(|c| c[3] > 127).map(|c| ((c[0] as u32 * 54 + c[1] as u32 * 183 + c[2] as u32 * 19) >> 8) as u8).collect();
    l.sort_unstable();
    BACKS.into_iter().max_by_key(|c| { let mut d: Vec<u8> = l.iter().map(|v| v.abs_diff(c[1])).collect(); d.sort_unstable(); d.get(d.len() / 5).copied().unwrap_or(0) }).unwrap_or(BACKS[0])
}
const BACKS: [Px; 3] = [[38, 42, 46, 255], [112, 116, 112, 255], [224, 224, 220, 255]];
/// What a reader sees without shrinking it: at most this long a side, at most this many pixels.
const LONG: usize = 1568;
const SEEN: usize = 1_150_000;
/// Pictures are made smaller to fit one sheet down to this; below it they go on more sheets.
const SMALLEST: usize = 140;
const GAP: usize = 6;
/// Above a picture its number and size, under it its name, above a question's first row the question.
const TOP: usize = 18;
const NAME: usize = 12;
const BAND: usize = 20;
/// One picture on a sheet.
pub struct Tile { pub name: String, pub size: String, pub pic: Option<Pic> }
/// Where each tile and each question's label go, and how tall the sheet is. `groups`: the tile each question starts at, and the question.
/// Where each tile goes, where each label goes (its top and its words), and how tall it all is.
type Layout<'a> = (Vec<(usize, usize)>, Vec<(usize, &'a str)>, usize);
fn layout(n: usize, groups: &[(usize, String)], cell: usize, cols: usize) -> Layout<'_> {
    let (mut at, mut labels, mut y, mut col) = (Vec::with_capacity(n), Vec::new(), GAP, 0);
    let row = cell + TOP + NAME + GAP;
    for i in 0..n {
        if let Some((_, q)) = groups.iter().find(|g| g.0 == i) {
            if col > 0 { y += row; col = 0; }
            labels.push((y, q.as_str()));
            y += BAND;
        } else if col == cols { y += row; col = 0; }
        at.push((GAP + col * (cell + GAP), y));
        col += 1;
    }
    (at, labels, if n == 0 { GAP } else { y + row })
}
/// The columns `n` tiles fit in at `cell`, within what a reader sees unshrunk, the smallest picture of them; none if no number does.
fn columns(n: usize, groups: &[(usize, String)], cell: usize) -> Option<usize> {
    (1..=n.min((LONG - GAP) / (cell + GAP)).max(1)).filter_map(|c| {
        let (w, h) = (c * (cell + GAP) + GAP, layout(n, groups, cell, c).2);
        (w <= LONG && h <= LONG && w * h <= SEEN).then_some((w * h, c))
    }).min().map(|x| x.1)
}
/// One sheet: the tiles from `start` to `end`, in `cols` columns, and the questions that start in it (or go on in it), counted from its first tile.
pub struct Page { pub start: usize, pub end: usize, pub cols: usize, pub groups: Vec<(usize, String)> }
/// How `n` tiles are drawn so every one is seen: the cell size, and the sheets. On one sheet if the cells can shrink to fit,
/// down to 140 (or the asked size, if smaller); else on as many sheets of that size as it takes.
pub fn plan(n: usize, groups: &[(usize, String)], cell: usize) -> (usize, Vec<Page>) {
    let least = cell.min(SMALLEST);
    let mut c = cell;
    loop {
        if let Some(cols) = columns(n, groups, c) { return (c, vec![Page { start: 0, end: n, cols, groups: groups.to_vec() }]); }
        if c == least { break; }
        c = (c * 9 / 10).max(least);
    }
    let mut pages = Vec::new();
    let mut start = 0;
    while start < n {
        // the questions as this sheet sees them: one already begun is labelled again at its top
        let mine = |end: usize| -> Vec<(usize, String)> {
            let mut g: Vec<(usize, String)> = groups.iter().filter(|g| g.0 > start && g.0 < end).map(|g| (g.0 - start, g.1.clone())).collect();
            if let Some(q) = groups.iter().rev().find(|g| g.0 <= start) { g.insert(0, (0, q.1.clone())); }
            g
        };
        // as many as fit, and one always
        let (mut end, mut cols) = (start + 1, columns(1, &mine(start + 1), c).unwrap_or(1));
        while end < n { match columns(end + 1 - start, &mine(end + 1), c) { Some(k) => { end += 1; cols = k; } None => break } }
        pages.push(Page { start, end, cols, groups: mine(end) });
        start = end;
    }
    (c, pages)
}
/// Tiles in rows of exactly `cols` on one sheet: the cell shrinks until it is seen whole, down to 64.
pub fn rows(n: usize, groups: &[(usize, String)], cell: usize, cols: usize) -> (usize, Vec<Page>) {
    let cols = cols.max(1);
    let mut c = cell;
    loop {
        let (w, h) = (cols * (c + GAP) + GAP, layout(n, groups, c, cols).2);
        if (w <= LONG && h <= LONG && w * h <= SEEN) || c <= 64 { return (c, vec![Page { start: 0, end: n, cols, groups: groups.to_vec() }]); }
        c = (c * 9 / 10).max(64);
    }
}
/// Numbered tiles on one picture, with each one's name and size. Labels are black on white, which reads right at the smallest size. `back` is a plain colour, or a picture each tile is drawn over.
/// `first`: the number of the first tile.
pub fn sheet(tiles: &[Tile], groups: &[(usize, String)], cell: usize, cols: usize, first: usize, back: &Back) -> Pic {
    let gap = GAP;
    let cols = cols.min(tiles.len()).max(1);
    let (at, labels, h) = layout(tiles.len(), groups, cell, cols);
    let mut o = Pic::new(cols * (cell + gap) + gap, h, [255, 255, 255, 255]);
    let black = [0, 0, 0, 255];
    for (y, q) in labels {
        o.fill(gap, y, o.w - 2 * gap, BAND - 2, [214, 222, 236, 255]);
        let room = (o.w - 2 * gap - 8) / 12;
        write(&mut o, gap + 4, y + 2, &cut(q, room), 2, black);
    }
    for (i, (t, (x, y))) in tiles.iter().zip(at).enumerate() {
        let strip = TOP;
        match back {
            Back::Plain(c) => o.fill(x, y + strip, cell, cell, *c),
            Back::Auto => o.fill(x, y + strip, cell, cell, t.pic.as_ref().map(behind).unwrap_or(BACKS[0])),
            Back::Check => for j in 0..cell { for k in 0..cell { let c = if (j / 12 + k / 12) % 2 == 0 { 70 } else { 110 }; o.px[(y + strip + j) * o.w + x + k] = [c, c, c, 255]; } },
            Back::Pic(b) => for j in 0..cell { for k in 0..cell { let q = b.px[(j + b.h.saturating_sub(cell) / 2) % b.h * b.w + (k + b.w.saturating_sub(cell) / 2) % b.w]; o.px[(y + strip + j) * o.w + x + k] = [q[0], q[1], q[2], 255]; } },
        }
        let n = (first + i).to_string();
        write(&mut o, x + 2, y + 2, &n, 2, black);
        // the size at the right: large if there is room beside the number, else small, else not at all
        let room = cell.saturating_sub(wide(&n, 2) + 8);
        if wide(&t.size, 2) <= room { write(&mut o, x + cell - wide(&t.size, 2), y + 2, &t.size, 2, black); }
        else if wide(&t.size, 1) <= room { write(&mut o, x + cell - wide(&t.size, 1), y + 6, &t.size, 1, black); }
        write(&mut o, x + 1, y + strip + cell + 1, &cut(&t.name, cell / 6), 1, black);
        if let Some(p) = &t.pic {
            let room = cell - 12;
            // small things may be drawn twice as large, never more, so sizes can still be compared a little
            let q = if p.w * 2 <= room && p.h * 2 <= room { p.fit(p.w * 2, p.h * 2) } else { p.fit(room.min(p.w), room.min(p.h)) };
            o.over(&q, x + (cell - q.w) / 2, y + strip + (cell - q.h) / 2);
        }
    }
    o
}
/// One picture alone on a square of `side` over `back`, as large as fits.
pub fn alone(p: &Pic, side: usize, back: &Back) -> Pic {
    let mut o = Pic::new(side, side, match back { Back::Plain(c) => *c, Back::Auto => behind(p), _ => BACKS[0] });
    if let Back::Check = back { for j in 0..side { for k in 0..side { let c = if (j / 12 + k / 12) % 2 == 0 { 70 } else { 110 }; o.px[j * side + k] = [c, c, c, 255]; } } }
    let room = side.saturating_sub(side / 16).max(1);
    let q = if p.w <= room && p.h <= room && p.w * 2 > room { p.fit(p.w.max(1), p.h.max(1)) } else { let k = (room as f32 / p.w.max(p.h).max(1) as f32).min(2.0); p.fit(((p.w as f32 * k) as usize).clamp(1, room), ((p.h as f32 * k) as usize).clamp(1, room)) };
    o.over(&q, (side - q.w) / 2, (side - q.h) / 2);
    o
}
pub enum Back { Auto, Plain(Px), Check, Pic(Pic) }
pub fn back(s: &str) -> Result<Back, String> {
    Ok(match s {
        "auto" => Back::Auto,
        "dark" => Back::Plain(BACKS[0]),
        "mid" => Back::Plain(BACKS[1]),
        "light" => Back::Plain(BACKS[2]),
        "check" => Back::Check,
        f => Back::Pic(load(Path::new(f)).map_err(|e| format!("--on takes auto, dark, mid, light, check or a PNG: {e}"))?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn panel() -> Pic {
        // a white frame with 6 px corners cut off, 2 px of air around it
        let mut p = Pic::new(64, 40, [255, 255, 255, 0]);
        p.fill(2, 2, 60, 36, [255, 255, 255, 255]);
        for i in 0..6 { p.fill(2, 2 + i, 6 - i, 1, [255, 255, 255, 0]); }
        p
    }
    #[test]
    fn sprites_say_what_they_are() {
        let s = sprite(&panel()).unwrap();
        assert_eq!(s.drawn, [2, 2, 60, 36]);
        assert!(s.tint && !s.opaque);
        assert_eq!((s.across, s.down), (Some([8, 2]), Some([8, 2])));
        let mut dot = Pic::new(16, 16, [0; 4]);
        for i in 0..256 { let (x, y) = (i % 16, i / 16); let d = (x as i32 - 8).pow(2) + (y as i32 - 8).pow(2); if d < 40 { dot.px[i] = [200, 30, 30, 255]; } }
        let s = sprite(&dot).unwrap();
        assert!(!s.tint && s.colour == [200, 30, 30]);
        assert!(sprite(&Pic::new(8, 8, [255, 255, 255, 0])).is_none());
    }
    #[test]
    fn pictures_round_trip_and_damage_is_an_error() {
        let mut p = Pic::new(5, 3, [1, 2, 3, 255]);
        p.px[7] = [250, 128, 9, 255];
        let b = encode(&p);
        assert_eq!(decode(&b).unwrap().px, p.px);
        for i in 0..b.len() { let mut c = b.clone(); c[i] ^= 0x55; let _ = decode(&c); let _ = decode(&b[..i]); }
        assert!(decode(&b[..b.len() / 2]).is_none());
    }
    #[test]
    fn tga_plain_packed_and_palette() {
        let head = |kind: u8, pal: u16, bits: u8, how: u8| { let mut o = vec![0, (pal > 0) as u8, kind, 0, 0]; o.extend(pal.to_le_bytes()); o.extend([24, 0, 0, 0, 0, 3, 0, 2, 0, bits, how]); o };
        let want = vec![[1, 2, 3, 255], [1, 2, 3, 255], [1, 2, 3, 255], [9, 8, 7, 255], [4, 5, 6, 255], [4, 5, 6, 255]];
        let mut a = head(2, 0, 24, 32);
        for p in &want { a.extend([p[2], p[1], p[0]]); }
        let mut b = head(10, 0, 24, 32);
        b.extend([130, 3, 2, 1, 0, 7, 8, 9, 129, 6, 5, 4]);
        let mut c = head(1, 3, 8, 32);
        c.extend([3, 2, 1, 7, 8, 9, 6, 5, 4, 0, 0, 0, 1, 2, 2]);
        for (k, f) in [&a, &b, &c].into_iter().enumerate() {
            assert_eq!(tga(f).unwrap().px, want, "{k}");
            for i in 0..f.len() { let mut x = f.clone(); x[i] ^= 0x55; let _ = tga(&x); assert!(tga(&f[..i]).is_none()); }
        }
        // the first row stored is the bottom one unless it says otherwise
        a[17] = 0;
        assert_eq!(tga(&a).unwrap().px[..3], want[3..]);
    }
    #[test]
    fn every_filter_and_depth() {
        // rows filtered by hand: the picture must come out flat grey ramps
        let raw = |rows: &[(u8, &[u8])]| rows.iter().flat_map(|(f, r)| std::iter::once(*f).chain(r.iter().copied())).collect::<Vec<u8>>();
        let png = |w: u32, h: u32, depth: u8, kind: u8, d: &[u8], extra: &[(&[u8], &[u8])]| {
            let mut o = b"\x89PNG\r\n\x1a\n".to_vec();
            let mut put = |t: &[u8], d: &[u8]| { o.extend((d.len() as u32).to_be_bytes()); o.extend(t); o.extend(d); o.extend([0; 4]); };
            let mut head = [w.to_be_bytes(), h.to_be_bytes()].concat();
            head.extend([depth, kind, 0, 0, 0]);
            put(b"IHDR", &head);
            for (t, d) in extra { put(t, d); }
            put(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(d, 6));
            o
        };
        let d = raw(&[(0, &[10, 20, 30]), (1, &[10, 10, 10]), (2, &[0, 0, 0]), (3, &[5, 5, 5]), (4, &[0, 0, 0])]);
        let p = decode(&png(3, 5, 8, 0, &d, &[])).unwrap();
        let g: Vec<u8> = p.px.iter().map(|q| q[0]).collect();
        assert_eq!(g, [10, 20, 30, 10, 20, 30, 10, 20, 30, 10, 20, 30, 10, 20, 30]);
        // two bits a pixel into a palette, one entry see-through
        let p = decode(&png(4, 1, 2, 3, &raw(&[(0, &[0b00011011])]), &[(b"PLTE", &[1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4]), (b"tRNS", &[255, 0])])).unwrap();
        assert_eq!(p.px, [[1, 1, 1, 255], [2, 2, 2, 0], [3, 3, 3, 255], [4, 4, 4, 255]]);
        // a palette index past its end is an error
        assert!(decode(&png(4, 1, 2, 3, &raw(&[(0, &[0b00011011])]), &[(b"PLTE", &[1, 1, 1])])).is_none());
    }
    #[test]
    fn sheets_hold_every_tile() {
        let t: Vec<Tile> = (0..5).map(|i| Tile { name: format!("T{i}"), size: String::new(), pic: if i == 3 { None } else { Some(panel()) } }).collect();
        let s = sheet(&t, &[], 100, 3, 1, &Back::Plain([0, 0, 0, 255]));
        let row = 100 + TOP + NAME + GAP;
        assert_eq!((s.w, s.h), (3 * 106 + 6, 2 * row + 6));
        // the middle of the first tile is the white panel, of the fourth (no picture) the back
        assert_eq!(s.px[(6 + 18 + 50) * s.w + 56], [255, 255, 255, 255]);
        assert_eq!(s.px[(6 + row + 18 + 50) * s.w + 56], [0, 0, 0, 255]);
    }
    fn ink(p: &Pic, x: usize, y: usize, w: usize, h: usize) -> usize { (y..y + h).map(|j| (x..x + w).filter(|i| p.px[j * p.w + i] == [0, 0, 0, 255]).count()).sum() }
    #[test]
    fn tiles_say_their_name_and_size() {
        let t = |name: &str, size: &str| Tile { name: name.into(), size: size.into(), pic: None };
        let s = sheet(&[t("Tent", "3.2m"), t("", "")], &[], 100, 2, 1, &Back::Plain([255, 255, 255, 255]));
        // the name under the picture, the size at the right above it; a tile with neither has only its number
        assert!(ink(&s, 6, 6 + TOP + 100, 100, NAME) > 20);
        assert!(ink(&s, 6 + 50, 6, 50, TOP) > 20);
        assert_eq!(ink(&s, 112, 6 + TOP + 100, 100, NAME), 0);
        assert_eq!(ink(&s, 112 + 50, 6, 50, TOP), 0);
        // every letter that is asked for is drawn, and differs from the next
        let g: Vec<u64> = (32u8..127).map(|c| FONT[c as usize - 32]).collect();
        assert!(g[1..].iter().all(|d| *d != 0) && (1..g.len()).all(|i| !g[..i].contains(&g[i])));
        assert_eq!(cut("SPR_Frame_Steel_Large_01", 12), "SPR_Fra.._01");
        assert_eq!(cut("Tent", 12), "Tent");
    }
    #[test]
    fn each_question_starts_a_row_under_its_label() {
        let t = || Tile { name: "x".into(), size: String::new(), pic: None };
        let g = vec![(0, "tent".to_string()), (2, "campfire".to_string())];
        let s = sheet(&(0..3).map(|_| t()).collect::<Vec<_>>(), &g, 100, 9, 1, &Back::Plain([0, 0, 0, 255]));
        let row = 100 + TOP + NAME + GAP;
        // two rows of tiles, each under a label band, though all three would fit on one
        assert_eq!((s.w, s.h), (3 * 106 + 6, 6 + 2 * (BAND + row)));
        assert!(ink(&s, 6, 6, 200, BAND) > 20 && ink(&s, 6, 6 + BAND + row, 200, BAND) > 20);
        // the third tile is first in the second row
        assert_eq!(s.px[(6 + 2 * BAND + row + TOP + 50) * s.w + 56], [0, 0, 0, 255]);
        assert_eq!(s.px[(6 + BAND + TOP + 50) * s.w + 106 + 106 + 56], [255, 255, 255, 255]);
    }
    #[test]
    fn every_tile_is_on_a_sheet_a_reader_sees_whole() {
        let q = |v: &[usize]| v.iter().map(|i| (*i, format!("q{i}"))).collect::<Vec<(usize, String)>>();
        for (n, groups, cell) in [(36, q(&[]), 256), (9, q(&[]), 512), (5, q(&[0, 2]), 160), (400, q(&[]), 160), (120, q(&[0, 30, 31, 90]), 300), (3, q(&[]), 48), (1, q(&[0]), 512)] {
            let (c, pages) = plan(n, &groups, cell);
            assert!(c <= cell && c >= cell.min(SMALLEST), "{n} at {cell}: {c}");
            // one after the other, none left out, none twice
            assert_eq!((pages[0].start, pages.last().unwrap().end), (0, n));
            assert!(pages.windows(2).all(|w| w[0].end == w[1].start && w[0].start < w[0].end));
            for p in &pages {
                let s = sheet(&(p.start..p.end).map(|_| Tile { name: "x".into(), size: String::new(), pic: None }).collect::<Vec<_>>(), &p.groups, c, p.cols, p.start + 1, &Back::Auto);
                assert!(s.w <= LONG && s.h <= LONG && s.w * s.h <= SEEN, "{n} at {cell}: {}x{}", s.w, s.h);
                if !groups.is_empty() { assert_eq!(p.groups[0].0, 0, "a sheet starts under a label"); }
            }
            // few enough to shrink onto one sheet, they are
            if n <= 36 { assert_eq!(pages.len(), 1, "{n} at {cell}"); }
        }
        // shrunk no further than 140: more go on more sheets
        let (c, pages) = plan(400, &[], 160);
        assert_eq!((c, pages.len() > 1), (SMALLEST, true));
        // 36 large pictures shrink to fit, and use the width
        let (c, pages) = plan(36, &[], 256);
        assert!(c >= SMALLEST && pages[0].cols >= 6, "{c} {}", pages[0].cols);
    }
    #[test]
    fn each_tile_stands_out_from_its_back() {
        let of = |c: Px| { let mut p = Pic::new(40, 40, [0; 4]); p.fill(10, 10, 20, 20, c); p };
        assert_eq!((behind(&of([250, 250, 250, 255])), behind(&of([10, 10, 10, 255]))), (BACKS[0], BACKS[2]));
        // white above, near black below: neither end of the greys hides half of it
        let mut car = of([250, 250, 250, 255]);
        car.fill(10, 22, 20, 8, [20, 20, 20, 255]);
        assert_eq!(behind(&car), BACKS[1]);
        let s = sheet(&[Tile { name: String::new(), size: String::new(), pic: Some(of([10, 10, 10, 255])) }], &[], 100, 1, 1, &Back::Auto);
        assert_eq!((s.px[0], s.px[30 * s.w + 10]), ([255, 255, 255, 255], BACKS[2]));
    }
    #[test]
    fn an_uneven_frame_has_a_hole_and_borders_to_check() {
        let mut p = Pic::new(80, 60, [0; 4]);
        for y in 0..60 { for x in 0..80 {
            let edge = x < 12 || y < 12 || x >= 68 || y >= 52;
            let corner = (x < 20 || x >= 60) && (y < 18 || y >= 42);
            let wear = ((x * 7 + y * 13) % 9) as u8;
            if edge || corner { p.px[y * 80 + x] = if corner { [200, 90, 20, 255] } else { [100 + wear, 100 + wear, 96 + wear, 255] }; }
        } }
        let s = sprite(&p).unwrap();
        assert!(s.about && s.hole.is_some(), "{s:?}");
        assert_eq!((s.across, s.down), (Some([20, 20]), Some([18, 18])));
        // open on one side, it is no frame
        for y in 0..60 { for x in 60..80 { p.px[y * 80 + x] = [0; 4]; } }
        assert_eq!(sprite(&p).unwrap().hole, None, "open at a side");
        let (q, r) = ready(&p, 30).unwrap();
        assert_eq!((q.w, q.h, r.drawn), (30, 30, [0, 0, 30, 30]));
    }
}
