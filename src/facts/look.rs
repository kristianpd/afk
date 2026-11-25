//! What a picture is like, worked out from its pixels: its colours by name, how light, how busy, whether it repeats,
//! whether it is a colour chart for a whole pack, and which map of a material it is.
use crate::art::{Pic, Px};
pub const COLOURS: [&str; 15] = ["red", "orange", "yellow", "olive", "green", "teal", "blue", "navy", "purple", "pink", "brown", "beige", "white", "grey", "black"];

#[derive(Debug, Default)]
pub struct Look {
    /// Shares of the named colours, most first; what is see-through is not counted.
    pub colours: Vec<(&'static str, f32)>,
    /// Lightness and strength of colour, 0 to 1, on average; how far lightness spreads.
    pub light: f32, pub chroma: f32, pub contrast: f32,
    /// How much neighbouring points differ, 0 to 1.
    pub busy: f32,
    pub across: bool, pub down: bool,
    /// Share that is see-through, and share in between.
    pub clear: f32, pub soft: f32,
    pub flat: bool, pub chart: bool, pub normal: bool, pub grey: bool,
    pub print: [u8; 32],
}
/// Lightness, then how red and how yellow (OKLab): distances in it match what an eye sees.
pub fn lab(c: Px) -> [f32; 3] {
    let l = |v: u8| { let x = v as f32 / 255.0; if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) } };
    let (r, g, b) = (l(c[0]), l(c[1]), l(c[2]));
    let (x, y, z) = ((0.412_221_47 * r + 0.536_332_54 * g + 0.051_445_995 * b).cbrt(), (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt(), (0.088_302_46 * r + 0.281_718_84 * g + 0.629_978_7 * b).cbrt());
    [0.210_454_26 * x + 0.793_617_8 * y - 0.004_072_047 * z, 1.977_998_5 * x - 2.428_592_2 * y + 0.450_593_7 * z, 0.025_904_37 * x + 0.782_771_8 * y - 0.808_675_77 * z]
}
/// The everyday name of a colour.
pub fn name(o: [f32; 3]) -> &'static str {
    let (l, c, h) = (o[0], o[1].hypot(o[2]), o[2].atan2(o[1]).to_degrees().rem_euclid(360.0));
    if l < 0.22 { return "black"; }
    // dull wood and earth are brown to an eye well before they are strong in colour
    if c >= 0.022 && (40.0..92.0).contains(&h) && l < 0.62 { return "brown"; }
    if c < 0.035 || (c < 0.05 && l < 0.35) { return if l > 0.93 { "white" } else if l < 0.3 { "black" } else { "grey" }; }
    match h {
        h if !(12.0..350.0).contains(&h) => if l > 0.7 { "pink" } else { "red" },
        h if h < 40.0 => if l > 0.78 { "pink" } else if c < 0.1 { "brown" } else { "red" },
        h if h < 72.0 => if l < 0.62 || c < 0.09 { if l > 0.78 { "beige" } else { "brown" } } else { "orange" },
        h if h < 92.0 => if l > 0.82 && c < 0.1 { "beige" } else if c < 0.09 { if l > 0.62 { "beige" } else { "brown" } } else if l < 0.6 { "brown" } else { "yellow" },
        h if h < 115.0 => if l < 0.62 { "olive" } else if c < 0.07 { "beige" } else { "yellow" },
        h if h < 128.0 && l < 0.6 => "olive",
        h if h < 165.0 => "green",
        h if h < 215.0 => "teal",
        h if h < 285.0 => if l < 0.4 { "navy" } else { "blue" },
        h if h < 325.0 => "purple",
        _ => if l > 0.6 { "pink" } else { "purple" },
    }
}
pub fn look(p: &Pic) -> Look {
    let n = p.w * p.h;
    let mut o = Look::default();
    let at = |x: usize, y: usize| p.px[y * p.w + x];
    let near = |a: Px, b: Px| (0..3).map(|k| a[k].abs_diff(b[k]) as u32).sum::<u32>();
    // one point in so many, so a huge picture takes no longer than a large one
    let step = ((n as f32 / 400_000.0).sqrt() as usize).max(1);
    let (mut clear, mut soft, mut seen, mut same, mut grey, mut bent) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    let mut mean = [0f64; 3];
    let mut kinds = std::collections::HashMap::<u16, u32>::new();
    for y in (0..p.h).step_by(step) {
        for x in (0..p.w).step_by(step) {
            let c = at(x, y);
            seen += 1;
            match c[3] { 0..=24 => { clear += 1; continue; } 25..=230 => soft += 1, _ => {} }
            if x + 1 < p.w && near(c, at(x + 1, y)) <= 3 && (y + 1 >= p.h || near(c, at(x, y + 1)) <= 3) { same += 1; }
            if c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]) <= 8 { grey += 1; }
            // a normal map's colours all lie one unit from its middle
            let v = [0, 1, 2].map(|k| c[k] as f32 / 127.5 - 1.0);
            if v[2] > 0.0 && ((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() - 1.0).abs() < 0.12 { bent += 1; }
            for k in 0..3 { mean[k] += c[k] as f64; }
            *kinds.entry((c[0] as u16 >> 3) << 10 | (c[1] as u16 >> 3) << 5 | c[2] as u16 >> 3).or_default() += 1;
        }
    }
    let solid = (seen - clear).max(1);
    let part = |k: u32| k as f32 / solid as f32;
    (o.clear, o.soft) = (clear as f32 / seen.max(1) as f32, soft as f32 / seen.max(1) as f32);
    let m = mean.map(|v| v / solid as f64);
    o.normal = part(bent) > 0.9 && m[2] > 190.0 && (m[0] - 128.0).abs() < 24.0 && (m[1] - 128.0).abs() < 24.0;
    o.grey = part(grey) > 0.97;
    let many = kinds.values().filter(|k| **k as f32 > solid as f32 * 0.002).count();
    o.flat = kinds.len() <= 2 && part(same) > 0.98;
    o.chart = !o.flat && part(same) > 0.8 && many >= 12 && o.clear < 0.5 && !o.normal && !o.grey;
    // colours, from a small copy
    let s = p.fit(96.min(p.w), 96.min(p.h));
    let (mut by, mut all) = (std::collections::BTreeMap::<&'static str, f32>::new(), 0f32);
    let labs: Vec<([f32; 3], f32)> = s.px.iter().map(|c| (lab(*c), c[3] as f32 / 255.0)).collect();
    let (mut sum, mut sq, mut ch) = (0f32, 0f32, 0f32);
    for (l, a) in &labs {
        all += a;
        sum += l[0] * a;
        sq += l[0] * l[0] * a;
        ch += l[1].hypot(l[2]) * a;
        if *a > 0.1 { *by.entry(name(*l)).or_default() += a; }
    }
    let all = all.max(1e-6);
    o.light = sum / all;
    o.contrast = (sq / all - o.light * o.light).max(0.0).sqrt();
    o.chroma = ch / all;
    let mut v: Vec<_> = by.into_iter().map(|(k, a)| (k, a / all)).collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    o.colours = v;
    let grad = |dx: usize, dy: usize| -> f32 {
        let (mut t, mut k) = (0f32, 0u32);
        for y in 0..s.h.saturating_sub(dy) { for x in 0..s.w.saturating_sub(dx) {
            let (a, b) = (labs[y * s.w + x], labs[(y + dy) * s.w + x + dx]);
            if a.1 > 0.5 && b.1 > 0.5 { t += (a.0[0] - b.0[0]).abs(); k += 1; }
        } }
        t / k.max(1) as f32
    };
    o.busy = (grad(1, 0) + grad(0, 1)) / 2.0;
    // it repeats when its two edges are no more different than two neighbouring lines inside it
    let col = |a: usize, b: usize| (0..p.h).step_by((p.h / 512).max(1)).map(|y| near(at(a, y), at(b, y)) as f64).sum::<f64>() / p.h.div_ceil((p.h / 512).max(1)) as f64;
    let row = |a: usize, b: usize| (0..p.w).step_by((p.w / 512).max(1)).map(|x| near(at(x, a), at(x, b)) as f64).sum::<f64>() / p.w.div_ceil((p.w / 512).max(1)) as f64;
    let repeats = |n: usize, d: &dyn Fn(usize, usize) -> f64| -> bool {
        if n < 16 { return false; }
        let mut inner: Vec<f64> = (0..n - 1).step_by((n / 256).max(1)).map(|i| d(i, i + 1)).collect();
        let usual = inner.iter().sum::<f64>() / inner.len() as f64;
        inner.sort_by(f64::total_cmp);
        // a joint between bricks may fall right on the edge, so the strongest lines inside count too
        let top = inner[inner.len() * 97 / 100];
        // where the ends and everything between are one colour there is nothing to see
        usual > 0.25 && d(n - 1, 0) <= (usual * 1.5 + 1.0).max(top * 1.1)
    };
    if o.clear < 0.02 && !o.chart && !o.flat {
        o.across = repeats(p.w, &col);
        o.down = repeats(p.h, &row);
    }
    o.print = print(&s, &labs, &o);
    o
}
fn print(s: &Pic, labs: &[([f32; 3], f32)], l: &Look) -> [u8; 32] {
    let mut o = [0u8; 32];
    o[0] = 2;
    let all = labs.iter().map(|x| x.1).sum::<f32>().max(1e-6);
    let q = |x: f32| (x * 255.0).clamp(0.0, 255.0) as u8;
    // which hues there are, then how light the greys are
    let mut h = [0f32; 12];
    for (c, a) in labs {
        let ch = c[1].hypot(c[2]);
        let i = if ch < 0.04 { 8 + (c[0] * 3.999) as usize } else { (c[2].atan2(c[1]).to_degrees().rem_euclid(360.0) / 45.0) as usize };
        h[i.min(11)] += a / all;
    }
    for i in 0..12 { o[1 + i] = q(h[i].sqrt()); }
    // how much it changes over small and large steps, each way: grain, planks and bricks differ here
    for (k, d) in [1usize, 3, 8, 20].into_iter().enumerate() {
        for (j, (dx, dy)) in [(d, 0), (0, d), (d, d)].into_iter().enumerate() {
            let (mut t, mut n) = (0f32, 0u32);
            for y in 0..s.h.saturating_sub(dy) { for x in 0..s.w.saturating_sub(dx) { t += (labs[y * s.w + x].0[0] - labs[(y + dy) * s.w + x + dx].0[0]).abs(); n += 1; } }
            o[13 + k * 3 + j] = q((t / n.max(1) as f32 * 4.0).sqrt());
        }
    }
    o[25] = q(l.light);
    o[26] = q(l.contrast * 3.0);
    o[27] = q(l.chroma * 4.0);
    o[28] = q(l.clear);
    o[29] = q(l.soft);
    o[30] = (l.across && l.down) as u8 * 255;
    o[31] = (l.normal as u8 * 3 + l.chart as u8 * 2 + l.grey as u8) * 85;
    o
}
/// Which map of a material a picture is, by its name.
pub fn role(name: &str) -> Option<&'static str> {
    let w = crate::util::words(name);
    let last: Vec<&str> = w.iter().rev().filter(|x| x.len() > 1 || matches!(x.as_str(), "n" | "r" | "m")).map(|s| s.as_str()).filter(|x| !crate::util::is_num(x)).take(2).collect();
    for x in &last {
        return Some(match *x {
            "normal" | "normals" | "nrm" | "norm" | "bump" => "normal",
            "roughness" | "rough" | "gloss" | "smoothness" => "roughness",
            "metallic" | "metalness" | "metal" if last[0] == *x && w.len() > 1 && *x != "metal" => "metallic",
            "emissive" | "emission" | "emit" | "emis" => "emission",
            "occlusion" | "ao" => "occlusion",
            "height" | "displacement" | "parallax" => "height",
            "mask" | "masks" => "mask",
            "orm" | "arm" | "rma" | "mra" => "packed",
            "albedo" | "diffuse" | "basecolor" | "basecolour" => "colour",
            "color" | "colour" if w.len() > 1 && w.contains(&"base".to_string()) => "colour",
            _ => continue,
        });
    }
    None
}
impl Look {
    pub fn tags(&self, name: &str) -> Vec<&'static str> {
        let mut t = Vec::new();
        let role = role(name).or(self.normal.then_some("normal"));
        if let Some(r) = role { t.push(r); t.push("map"); }
        if self.normal || matches!(role, Some("normal" | "packed")) {
            if self.across && self.down { t.push("tiling"); }
            return t;
        }
        let mut put = |on: bool, w: &'static str| if on && !t.contains(&w) { t.push(w) };
        put(self.flat, "plain");
        put(self.chart, "palette");
        put(self.across && self.down && role.is_none_or(|r| r != "mask"), "tiling");
        put(self.across && !self.down, "strip");
        put(self.clear > 0.02 && self.soft < 0.08, "cutout");
        put(self.soft >= 0.08, "see-through");
        put(self.grey, "greyscale");
        if !self.chart && !self.grey { for (c, a) in self.colours.iter().take(3) { put(*a >= 0.22, c); } }
        if !self.chart {
            put(self.light < 0.33, "dark");
            put(self.light > 0.82, "light");
            put(self.chroma > 0.13, "vivid");
            put((0.004..0.03).contains(&self.chroma) && !self.grey, "muted");
            put(self.busy > 0.05, "busy");
            put(self.busy < 0.008 && !self.flat, "smooth");
            let warm: f32 = self.colours.iter().filter(|c| matches!(c.0, "red" | "orange" | "yellow" | "brown" | "beige")).map(|c| c.1).sum();
            let cool: f32 = self.colours.iter().filter(|c| matches!(c.0, "blue" | "navy" | "teal")).map(|c| c.1).sum();
            put(warm > 0.6, "warm");
            put(cool > 0.6, "cool");
        }
        t
    }
    pub fn text(&self, name: &str) -> String {
        let mut v = vec![self.tags(name).join(" ")];
        if !self.normal { v.push(self.colours.iter().take(4).filter(|c| c.1 > 0.05).map(|c| format!("{} {:.0}%", c.0, c.1 * 100.0)).collect::<Vec<_>>().join(", ")); }
        v.push(match (self.across, self.down) { (true, true) => "repeats both ways", (true, false) => "repeats across only", (false, true) => "repeats down only", _ if self.flat => "one colour", _ => "does not repeat" }.into());
        if self.chart { v.push("a chart of colours for models, not a surface".into()); }
        v.retain(|s| !s.is_empty());
        v.join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pic(w: usize, h: usize, f: impl Fn(usize, usize) -> Px) -> Pic { let mut p = Pic::new(w, h, [0; 4]); for y in 0..h { for x in 0..w { p.px[y * w + x] = f(x, y); } } p }
    fn grain(x: usize, y: usize) -> u8 { ((x * 73 ^ y * 151).wrapping_mul(2654435761) >> 11 & 31) as u8 }
    #[test]
    fn every_colour_named_is_in_the_list_and_every_one_listed_is_named() {
        let mut seen = std::collections::BTreeSet::new();
        for l in 0..=50 { for c in 0..=30 { for h in 0..180 {
            let a = (h as f32 * 2.0).to_radians();
            let (l, c) = (l as f32 / 50.0, c as f32 / 100.0);
            seen.insert(name([l, c * a.cos(), c * a.sin()]));
        } } }
        assert_eq!(seen, COLOURS.into_iter().collect());
    }
    #[test]
    fn everyday_colours() {
        for (c, n) in [([250, 250, 250], "white"), ([10, 10, 12], "black"), ([128, 128, 130], "grey"), ([200, 30, 30], "red"), ([240, 140, 20], "orange"), ([245, 220, 40], "yellow"),
            ([40, 150, 50], "green"), ([40, 90, 220], "blue"), ([20, 30, 90], "navy"), ([110, 70, 40], "brown"), ([90, 74, 60], "brown"), ([84, 70, 58], "brown"), ([128, 122, 115], "grey"), ([105, 100, 95], "grey"), ([100, 104, 110], "grey"), ([220, 200, 160], "beige"), ([130, 50, 170], "purple"), ([250, 150, 190], "pink"), ([90, 95, 40], "olive"), ([30, 160, 160], "teal")] {
            assert_eq!(name(lab([c[0], c[1], c[2], 255])), n, "{c:?}");
        }
    }
    #[test]
    fn surfaces_charts_and_cutouts() {
        // bricks that meet themselves at the edges
        let brick = look(&pic(128, 128, |x, y| { let m = y % 32 < 3 || (x + if y / 32 % 2 == 0 { 0 } else { 32 }) % 64 < 3; let g = grain(x, y) / 2; if m { [150 + g, 150 + g, 150 + g, 255] } else { [140 + g, 60 + g, 40 + g, 255] } }));
        assert!(brick.across && brick.down && !brick.chart, "{brick:?}");
        let t = brick.tags("Wall_Bricks_01");
        assert!(t.contains(&"tiling") && (t.contains(&"red") || t.contains(&"brown")) && t.contains(&"warm"), "{t:?}");
        // a slope from dark to light does not meet itself
        let slope = look(&pic(128, 128, |x, y| { let v = (x * 2).min(255) as u8 / 2 + grain(x, y) / 4; [v, v, v, 255] }));
        assert!(!slope.across && slope.down, "{slope:?}");
        let chart = look(&pic(256, 256, |x, y| { let k = (x / 32 + y / 32 * 8) as u8; [k.wrapping_mul(67), k.wrapping_mul(131), k.wrapping_mul(29), 255] }));
        assert!(chart.chart && chart.tags("Atlas_01").contains(&"palette") && !chart.tags("Atlas_01").contains(&"tiling"), "{chart:?}");
        let leaf = look(&pic(64, 64, |x, y| if (x as i32 - 32).pow(2) + (y as i32 - 32).pow(2) < 400 { [40, 140 + grain(x, y), 40, 255] } else { [0; 4] }));
        let t = leaf.tags("Leaf");
        assert!(t.contains(&"cutout") && t.contains(&"green") && !t.contains(&"tiling"), "{t:?}");
        assert!(look(&pic(64, 64, |_, _| [9, 9, 200, 255])).tags("x").contains(&"plain"));
    }
    #[test]
    fn maps_are_told_apart() {
        let n = look(&pic(64, 64, |x, y| { let (a, b) = ((x as f32 / 5.0).sin() * 0.4, (y as f32 / 7.0).sin() * 0.4); let z = (1.0 - a * a - b * b).sqrt(); [((a + 1.0) * 127.5) as u8, ((b + 1.0) * 127.5) as u8, ((z + 1.0) * 127.5) as u8, 255] }));
        assert!(n.normal && n.tags("Thing")[..2] == ["normal", "map"], "{n:?}");
        for (s, r) in [("Wall_01_Normals", Some("normal")), ("Wall_Roughness", Some("roughness")), ("T_Wall_ORM", Some("packed")), ("Sign_Emissive_01", Some("emission")), ("Wall_Metal_01", None), ("Wall_01_Metallic", Some("metallic")), ("Wall_BaseColor", Some("colour")), ("Wall_01", None)] { assert_eq!(role(s), r, "{s}"); }
    }
    #[test]
    fn small_and_empty_pictures() { for (w, h) in [(1, 1), (2, 1), (1, 40), (17, 3)] { look(&pic(w, h, |_, _| [0; 4])); look(&pic(w, h, |x, _| [x as u8, 3, 4, 255])); } }
}
