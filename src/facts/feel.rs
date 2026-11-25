//! What a surface would be like to touch: how bumpy and how finely, how rough or shiny and how evenly, how much of it
//! is metal. Read from the maps that say so.
use super::mat::{Alpha, Mat, Slot};
use crate::art::Pic;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Feel {
    /// How far its bumps lean from flat, in degrees, and how fine they are: 1 when neighbouring points have nothing in common.
    pub bump: f32, pub fine: f32,
    pub rough: Option<f32>, pub uneven: f32,
    pub metal: Option<f32>,
}
/// A normal map. Its third channel is worked out from the other two, as engines do.
pub fn bumps(p: &Pic, by: f32) -> (f32, f32) {
    if p.w < 2 || p.h < 2 { return (0.0, 0.0); }
    let at = |x: usize, y: usize| { let c = p.px[(y % p.h) * p.w + x % p.w]; [0, 1].map(|k| (c[k] as f32 / 127.5 - 1.0) * by) };
    let gap = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) as f64;
    let (mut lean, mut near, mut far, mut n) = (0f64, 0f64, 0f64, 0u32);
    let (sx, sy) = ((p.w / 256).max(1), (p.h / 256).max(1));
    for y in (0..p.h).step_by(sy) { for x in (0..p.w).step_by(sx) {
        let a = at(x, y);
        let l = a[0].hypot(a[1]).min(0.999);
        lean += l.asin().to_degrees() as f64;
        near += gap(a, at(x + sx, y)) + gap(a, at(x, y + sy));
        far += gap(a, at(x + sx * 23, y + sy * 7)) + gap(a, at(x + sx * 7, y + sy * 31));
        n += 1;
    } }
    ((lean / n as f64) as f32, if far > 0.0 { (near / far).min(1.0) as f32 } else { 0.0 })
}
/// Mean and spread of one channel, 0 to 1.
pub fn channel(p: &Pic, s: &Slot) -> (f32, f32) {
    let (mut t, mut q, mut n) = (0f64, 0f64, 0f64);
    let step = (p.px.len() / 65536).max(1) | 1;
    for c in p.px.iter().step_by(step) {
        let v = if s.ch < 4 { c[s.ch as usize] as f64 } else { (c[0] as f64 + c[1] as f64 + c[2] as f64) / 3.0 } / 255.0;
        let v = if s.inv { 1.0 - v } else { v };
        t += v;
        q += v * v;
        n += 1.0;
    }
    if n == 0.0 { return (0.0, 0.0); }
    ((t / n) as f32, (q / n - (t / n) * (t / n)).max(0.0).sqrt() as f32)
}
impl Feel {
    pub fn of(m: &Mat, get: &dyn Fn(&str) -> Option<std::sync::Arc<Pic>>) -> Feel {
        let mut f = Feel::default();
        // a shader of its own may not use what its inputs are named after
        let known = m.shader.is_none();
        if let Some(p) = m.normal.as_deref().and_then(get) { (f.bump, f.fine) = bumps(&p, m.bump); }
        match &m.rough_tex {
            Some(s) => if let Some(p) = get(&s.tex) { let (a, b) = channel(&p, s); (f.rough, f.uneven) = (Some((a * m.rough).min(1.0)), b * m.rough); },
            // left as engines start it, a setting says nothing
            None if known && m.rough < 1.0 => f.rough = Some(m.rough),
            None => {}
        }
        match &m.metal_tex {
            Some(s) => f.metal = get(&s.tex).map(|p| channel(&p, s).0 * m.metal),
            None if known => f.metal = Some(m.metal),
            None => {}
        }
        if m.unlit { f = Feel { bump: 0.0, rough: None, metal: None, ..f }; }
        // glass is smooth by nature: only what its file says counts
        if matches!(m.alpha, Alpha::Add) { f.rough = None; }
        f
    }
    /// What one map of a material says by itself.
    pub fn map(role: &str, name: &str, p: &Pic) -> Feel {
        let g = |ch| Slot { tex: String::new(), ch, inv: false };
        let w = crate::util::words(name);
        let shine = w.iter().any(|x| matches!(x.as_str(), "gloss" | "smoothness"));
        let mut f = Feel::default();
        match role {
            "normal" => (f.bump, f.fine) = bumps(p, 1.0),
            "roughness" => { let (a, b) = channel(p, &Slot { inv: shine, ..g(4) }); (f.rough, f.uneven) = (Some(a), b); }
            "metallic" => f.metal = Some(channel(p, &g(0)).0),
            "packed" if w.iter().any(|x| matches!(x.as_str(), "orm" | "arm")) => { let (a, b) = channel(p, &g(1)); (f.rough, f.uneven, f.metal) = (Some(a), b, Some(channel(p, &g(2)).0)); }
            _ => {}
        }
        f
    }
    pub fn tags(&self) -> Vec<&'static str> {
        let mut t = Vec::new();
        let mut put = |on: bool, w: &'static str| if on { t.push(w) };
        put(self.bump >= 3.0, "bumpy");
        put(self.bump >= 12.0, "deep");
        put(self.bump >= 3.0 && self.fine > 0.7, "grainy");
        if let Some(r) = self.rough {
            put(r < 0.15, "polished");
            put(r < 0.35, "shiny");
            put(r < 0.35 && self.bump < 3.0, "smooth");
            put((0.35..0.6).contains(&r), "satin");
            put(r >= 0.6, "rough");
            put(r >= 0.85, "matte");
            put(self.uneven > 0.15, "uneven");
        }
        if let Some(m) = self.metal { put(m > 0.6, "metallic"); put((0.08..=0.6).contains(&m), "part-metal"); }
        t
    }
    pub fn text(&self) -> String {
        let mut v = vec![];
        if self.bump >= 0.5 { v.push(format!("bumps lean {:.0} degrees{}", self.bump, if self.fine > 0.7 { ", fine grain" } else if self.fine < 0.25 { ", broad" } else { "" })); }
        if let Some(r) = self.rough { v.push(format!("roughness {r:.2}{}", if self.uneven > 0.15 { format!(", uneven by {:.2}", self.uneven) } else { String::new() })); }
        if let Some(m) = self.metal.filter(|m| *m > 0.02) { v.push(format!("{:.0}% metal", m * 100.0)); }
        v.join(", ")
    }
}
/// The words a surface gets from its maps, for passing on to the picture they belong to.
pub const WORDS: &[&str] = &["bumpy", "deep", "grainy", "polished", "shiny", "smooth", "satin", "rough", "matte", "uneven", "metallic", "part-metal"];

#[cfg(test)]
mod tests {
    use super::*;
    fn pic(f: impl Fn(usize, usize) -> [u8; 4]) -> Pic { let mut p = Pic::new(64, 64, [0; 4]); for y in 0..64 { for x in 0..64 { p.px[y * 64 + x] = f(x, y); } } p }
    fn bent(a: f32, b: f32) -> [u8; 4] { [((a + 1.0) * 127.5) as u8, ((b + 1.0) * 127.5) as u8, 240, 255] }
    #[test]
    fn bumps_have_a_height_and_a_grain() {
        let (d, _) = bumps(&pic(|_, _| bent(0.0, 0.0)), 1.0);
        assert!(d < 0.8, "{d}");
        let wave = pic(|x, _| bent((x as f32 / 32.0 * std::f32::consts::TAU).sin() * 0.5, 0.0));
        let sand = pic(|x, y| { let k = ((x * 73 ^ y * 151).wrapping_mul(2654435761) >> 9 & 255) as f32 / 255.0 - 0.5; bent(k, -k) });
        let (a, b) = (bumps(&wave, 1.0), bumps(&sand, 1.0));
        assert!(a.0 > 12.0 && a.1 < 0.35 && b.0 > 12.0 && b.1 > 0.7, "{a:?} {b:?}");
        // turned down to a tenth, hardly any are left
        assert!(bumps(&wave, 0.1).0 < 3.0);
    }
    #[test]
    fn maps_say_rough_and_metal() {
        let orm = pic(|x, _| [255, if x < 32 { 90 } else { 230 }, 200, 255]);
        let f = Feel::map("packed", "Wall_ORM", &orm);
        let t = f.tags();
        assert!(t.contains(&"rough") && t.contains(&"uneven") && t.contains(&"metallic"), "{f:?} {t:?}");
        let light = pic(|_, _| [250, 250, 250, 255]);
        assert!(Feel::map("roughness", "Wall_Roughness", &light).tags().contains(&"matte"));
        assert!(Feel::map("roughness", "Wall_Smoothness", &light).tags().contains(&"polished"));
        // Unity keeps smoothness in the see-through channel of the metal map
        let m = Mat { rough: 1.0, metal: 1.0, metal_tex: Some(Slot { tex: "a".into(), ch: 0, inv: false }), rough_tex: Some(Slot { tex: "a".into(), ch: 3, inv: true }), ..Default::default() };
        let a = std::sync::Arc::new(pic(|_, _| [10, 0, 0, 240]));
        let t = Feel::of(&m, &|_| Some(a.clone())).tags();
        assert_eq!(t, ["polished", "shiny", "smooth"]);
        assert!(Feel::of(&Mat::default(), &|_| None).tags().is_empty(), "nothing set says nothing");
        assert!(Feel::of(&Mat { shader: Some("x".into()), rough: 0.1, metal: 1.0, ..Default::default() }, &|_| None).tags().is_empty());
    }
}
