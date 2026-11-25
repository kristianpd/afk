//! What an animation does: where it goes and how fast, whether it loops, which limbs move and how much, how the body is
//! held. Worked out from where the joints are, frame by frame.
use crate::art::Pic;

/// Joints in metres, y up, the body facing +z. `turn`: which way the body faces, in degrees, frame by frame.
#[derive(Clone, Debug, Default)]
pub struct Take { pub joints: Vec<(String, Option<usize>)>, pub frames: Vec<Vec<[f32; 3]>>, pub secs: f32 }
#[derive(Clone, Debug, Default)]
pub struct Motion {
    pub secs: f32, pub joints: usize,
    /// How far it goes over the ground, sideways (its left is positive) and forwards.
    pub go: [f32; 2],
    /// Metres a second the feet on the floor would push it along, when it stays in place.
    pub feet: [f32; 2],
    pub turn: f32, pub loops: bool,
    /// Metres a second, held against the middle of the body: head and back, left arm, right arm, left leg, right leg.
    pub limbs: [f32; 5],
    pub energy: f32,
    /// How much of its full height the body takes up, at the start, the least, and at the end.
    pub held: [f32; 3],
    pub raised: f32, pub air: f32,
    pub human: bool, pub print: [u8; 32],
}
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn len(a: [f32; 3]) -> f32 { (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt() }
/// A joint's name without what its skeleton puts before every name, and which side it is on.
fn plain(n: &str) -> (String, i8) {
    let l = n.rsplit(':').next().unwrap_or(n).to_ascii_lowercase();
    let w = crate::util::words(n.rsplit(':').next().unwrap_or(n));
    let side = if w.iter().any(|x| x == "l" || x == "left") || l.starts_with("left") { 1 } else if w.iter().any(|x| x == "r" || x == "right") || l.starts_with("right") { -1 } else { 0 };
    (l, side)
}
fn limb(n: &str) -> Option<usize> {
    let (l, side) = plain(n);
    let has = |v: &[&str]| v.iter().any(|x| l.contains(x));
    let k = if has(&["hand", "elbow", "forearm", "lowerarm", "arm", "wrist", "shoulder", "clavicle"]) { 1 }
        else if has(&["foot", "ankle", "knee", "calf", "thigh", "leg", "toe", "ball"]) { 3 }
        else if has(&["head", "neck", "spine", "chest"]) { return Some(0) }
        else { return None };
    // fingers say nothing about the limb
    if has(&["finger", "thumb", "index", "middle", "ring", "pinky", "prop", "attach", "twist", "ik"]) { return None; }
    match side { 1 => Some(k), -1 => Some(k + 1), _ => None }
}
/// Whether these are the joints of a body with two arms and two legs.
pub fn human<'a>(names: impl Iterator<Item = &'a str>) -> bool {
    let mut g = [0; 5];
    for n in names { if let Some(k) = limb(n) { g[k] += 1; } }
    g.iter().all(|n| *n >= 2)
}
pub fn measure(t: &Take) -> Option<Motion> {
    let n = t.joints.len();
    if n < 2 || t.frames.len() < 2 || t.secs <= 0.0 || t.frames.iter().any(|f| f.len() != n) || t.frames.iter().flatten().flatten().any(|x| !x.is_finite()) { return None; }
    let find = |v: &[&str]| t.joints.iter().position(|j| v.iter().any(|x| plain(&j.0).0 == *x)).or_else(|| t.joints.iter().position(|j| v.iter().any(|x| plain(&j.0).0.contains(x))));
    let hips = find(&["hips", "pelvis", "hip"]).unwrap_or(0);
    let mut m = Motion { secs: t.secs, joints: n, human: human(t.joints.iter().map(|j| j.0.as_str())), ..Default::default() };
    let dt = t.secs / (t.frames.len() - 1) as f32;
    let (first, last) = (&t.frames[0], &t.frames[t.frames.len() - 1]);
    // which way it faces: from right hip or shoulder to left, turned a quarter
    let pair: Vec<(usize, usize)> = [["thigh", "upleg", "upperleg", "leg"], ["upperarm", "shoulder", "arm", "clavicle"]].iter().filter_map(|k| {
        k.iter().find_map(|x| { let f = |s: i8| t.joints.iter().position(|j| { let p = plain(&j.0); p.1 == s && p.0.contains(x) }); Some((f(1)?, f(-1)?)) })
    }).collect();
    let face = |f: &Vec<[f32; 3]>| pair.first().map(|(l, r)| { let d = sub(f[*l], f[*r]); (-d[2]).atan2(d[0]) });
    let way = face(first).unwrap_or(0.0);
    if let Some(_) = face(first) {
        let (mut was, mut sum) = (way, 0.0);
        for f in &t.frames[1..] {
            let now = face(f).unwrap_or(was);
            sum += (now - was + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            was = now;
        }
        m.turn = sum.to_degrees();
    }
    let g = sub(last[hips], first[hips]);
    let (s, c) = way.sin_cos();
    m.go = [g[0] * c - g[2] * s, g[0] * s + g[2] * c];
    // a body's full height: up one leg and on to the head
    let chain = |j: usize, to: usize| { let (mut at, mut l, mut k) = (j, 0.0, 0); while at != to && k < 40 { let Some(p) = t.joints[at].1 else { break }; l += len(sub(first[at], first[p])); at = p; k += 1; } l };
    let head = find(&["head"]);
    let foot = t.joints.iter().position(|j| { let p = plain(&j.0); p.1 == 1 && (p.0.contains("foot") || p.0.contains("ankle")) });
    let full = head.map_or(0.0, |h| chain(h, hips)) + foot.map_or(0.0, |f| chain(f, hips));
    let size = { let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]); for p in first { for k in 0..3 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]); } } len(sub(hi, lo)).max(1e-6) };
    // the hips' own sway counts; only the way over the ground is taken out
    let rel = |f: &Vec<[f32; 3]>, j: usize| { let d = sub(f[j], f[hips]); [d[0], f[j][1], d[2]] };
    let own: Vec<Option<usize>> = t.joints.iter().map(|j| limb(&j.0)).collect();
    let (mut sum, mut cnt, mut each) = ([0f32; 5], [0f32; 5], vec![0f32; t.frames.len() - 1]);
    for (k, w) in t.frames.windows(2).enumerate() {
        for j in 0..n {
            let v = len(sub(rel(&w[1], j), rel(&w[0], j))) / dt;
            each[k] += v / n as f32;
            if let Some(l) = own[j] { sum[l] += v; cnt[l] += 1.0; }
        }
    }
    for k in 0..5 { m.limbs[k] = sum[k] / cnt[k].max(1.0); }
    m.energy = each.iter().sum::<f32>() / each.len() as f32;
    let gap = |a: &Vec<[f32; 3]>, b: &Vec<[f32; 3]>| (0..n).map(|j| len(sub(rel(a, j), rel(b, j)))).sum::<f32>() / n as f32;
    let most = t.frames.iter().map(|f| gap(first, f)).fold(0.0, f32::max);
    let ends = gap(first, last);
    m.loops = t.secs > 0.25 && ends < size * 0.012 && (most > size * 0.004) && ends < most * 0.35;
    if m.human && full > 0.0 {
        let low = |f: &Vec<[f32; 3]>| { let (mut lo, mut hi) = (f32::MAX, f32::MIN); for (j, p) in f.iter().enumerate() { if own[j].is_some() { lo = lo.min(p[1]); } if Some(j) == head || own[j] == Some(0) { hi = hi.max(p[1]); } } (hi - lo).max(0.0) / full };
        m.held = [low(first), t.frames.iter().map(low).fold(f32::MAX, f32::min), low(last)];
        let hands: Vec<usize> = (0..n).filter(|j| { let p = plain(&t.joints[*j].0); p.0.contains("hand") && own[*j].is_some() }).collect();
        if let Some(h) = head { m.raised = t.frames.iter().filter(|f| hands.iter().any(|j| f[*j][1] > f[h][1])).count() as f32 / t.frames.len() as f32; }
        let feet: Vec<usize> = (0..n).filter(|j| own[*j].is_some_and(|k| k >= 3)).collect();
        let floor = |f: &Vec<[f32; 3]>| feet.iter().map(|j| f[*j][1]).fold(f32::MAX, f32::min);
        let ground = t.frames.iter().map(floor).fold(f32::MAX, f32::min);
        // a foot on the floor slides back as far as the body would have gone forward
        let (mut push, mut on) = ([0f32; 2], 0u32);
        for w in t.frames.windows(2) {
            let Some(j) = feet.iter().copied().min_by(|a, b| w[0][*a][1].total_cmp(&w[0][*b][1])) else { break };
            if w[0][j][1] > ground + full * 0.04 || w[1][j][1] > ground + full * 0.06 { continue; }
            let d = sub(sub(w[1][j], w[1][hips]), sub(w[0][j], w[0][hips]));
            push[0] -= d[0] / dt;
            push[1] -= d[2] / dt;
            on += 1;
        }
        if on * 6 > t.frames.len() as u32 { let p = push.map(|x| x / on as f32); m.feet = [p[0] * c - p[1] * s, p[0] * s + p[1] * c]; }
        m.air = t.frames.iter().map(|f| floor(f) - ground).fold(0.0, f32::max);
    }
    let q = |x: f32| (x * 255.0).clamp(0.0, 255.0) as u8;
    let mut o = [0u8; 32];
    o[0] = 5;
    for k in 0..5 { o[1 + k] = q((m.limbs[k] / 4.0).sqrt()); }
    let (speed, p) = (m.speed(), m.pace());
    for (k, v) in [(m.energy / 3.0).sqrt(), (speed / 6.0).sqrt(), p[0] / 6.0 + 0.5, p[1] / 6.0 + 0.5, m.turn / 720.0 + 0.5, m.loops as u8 as f32 * 0.5, m.held[0], m.held[1], m.held[2], m.raised, m.air, (t.secs / 10.0).sqrt()].into_iter().enumerate() { o[6 + k] = q(v); }
    for k in 0..14 { o[18 + k] = q((each[k * each.len() / 14] / 4.0).sqrt()); }
    m.print = o;
    Some(m)
}
impl Motion {
    fn far(&self) -> bool { self.go[0].hypot(self.go[1]) > 0.25 }
    /// Metres a second, its own or what its steps are made for.
    fn pace(&self) -> [f32; 2] { if self.far() { self.go.map(|x| x / self.secs) } else if self.loops { self.feet } else { [0.0; 2] } }
    fn speed(&self) -> f32 { let p = self.pace(); p[0].hypot(p[1]) }
    fn way(&self) -> &'static str {
        let p = self.pace();
        let a = p[0].atan2(p[1]).to_degrees();
        match a.abs() { x if x < 30.0 => "forward", x if x > 150.0 => "backward", x if x < 60.0 => if a > 0.0 { "forward left" } else { "forward right" }, x if x > 120.0 => if a > 0.0 { "backward left" } else { "backward right" }, _ => if a > 0.0 { "left" } else { "right" } }
    }
    pub fn tags(&self) -> Vec<&'static str> {
        let mut t = Vec::new();
        let mut put = |on: bool, w: &'static str| if on && !t.contains(&w) { t.push(w) };
        put(self.loops, "looping");
        let far = self.far();
        put(far, "travels");
        let steps = !far && self.speed() > 0.5;
        if far && self.speed() > 0.25 || steps { for w in self.way().split(' ') { put(true, w); } }
        let legs = self.limbs[3].max(self.limbs[4]);
        let arms = self.limbs[1].max(self.limbs[2]);
        put(steps, "in-place");
        put(self.turn.abs() > 30.0, "turning");
        put(self.human, "humanoid");
        put(self.energy < 0.08, "still");
        put((0.08..0.35).contains(&self.energy), "calm");
        put(self.energy > 1.3, "energetic");
        if self.human {
            put(arms > 0.35 && legs < arms * 0.3, "upper-body");
            put(self.limbs[1] > 0.3 && self.limbs[1] > self.limbs[2] * 2.5, "left-handed");
            put(self.limbs[2] > 0.3 && self.limbs[2] > self.limbs[1] * 2.5, "right-handed");
            put(self.raised > 0.25, "arms-raised");
            put(self.air > 0.2, "airborne");
            let [a, low, z] = self.held;
            put(a > 0.75 && z < 0.5, "falls");
            put(a < 0.5 && z > 0.75, "gets-up");
            put(a < 0.45 && z < 0.45, "lying");
            put((0.45..0.78).contains(&a) && (0.45..0.78).contains(&z), "crouched");
            put(a >= 0.78 && z >= 0.78 && low >= 0.7, "standing");
        }
        t
    }
    pub fn text(&self) -> String {
        let mut v = vec![format!("{:.2} s, {} joints", self.secs, self.joints)];
        let d = self.go[0].hypot(self.go[1]);
        v.push(if !self.far() && self.speed() > 0.5 { format!("steps in place as if going {} at {:.1} m/s", self.way(), self.speed()) } else if self.far() { format!("goes {d:.2} m {} at {:.2} m/s", self.way(), self.speed()) } else { "stays where it is".into() });
        if self.turn.abs() > 15.0 { v.push(format!("turns {:.0} degrees {}", self.turn.abs(), if self.turn > 0.0 { "left" } else { "right" })); }
        if self.loops { v.push("ends as it starts".into()); }
        if self.human {
            v.push(format!("body at {:.0}% of its height{}", self.held[0] * 100.0, if (self.held[2] - self.held[0]).abs() > 0.1 { format!(", then {:.0}%", self.held[2] * 100.0) } else { String::new() }));
            let n = ["back and head", "left arm", "right arm", "left leg", "right leg"];
            let mut k: Vec<usize> = (0..5).filter(|k| self.limbs[*k] > 0.15).collect();
            k.sort_by(|a, b| self.limbs[*b].total_cmp(&self.limbs[*a]));
            if !k.is_empty() { v.push(format!("moves most: {}", k.iter().take(3).map(|k| format!("{} {:.1} m/s", n[*k], self.limbs[*k])).collect::<Vec<_>>().join(", "))); }
            if self.air > 0.2 { v.push(format!("{:.1} m off the ground", self.air)); }
        }
        v.join("; ")
    }
}
/// Five moments of it side by side, as sticks, seen from the front left.
pub fn strip(t: &Take, side: usize) -> Pic {
    let mut o = Pic::new(side, side, [0; 4]);
    if t.frames.is_empty() || side < 8 { return o; }
    let hips = t.joints.iter().position(|j| { let l = plain(&j.0).0; l.contains("hips") || l.contains("pelvis") }).unwrap_or(0);
    let (c, s) = (0.8f32.cos(), 0.8f32.sin());
    let pick: Vec<&Vec<[f32; 3]>> = (0..5).map(|k| &t.frames[k * (t.frames.len() - 1) / 4]).collect();
    let flat = |f: &Vec<[f32; 3]>| -> Vec<[f32; 2]> { f.iter().map(|p| { let d = [p[0] - f[hips.min(f.len() - 1)][0], p[2] - f[hips.min(f.len() - 1)][2]]; [d[0] * c + d[1] * s, p[1]] }).collect() };
    let all: Vec<Vec<[f32; 2]>> = pick.iter().map(|f| flat(f)).collect();
    let (mut lo, mut hi, mut wide) = (f32::MAX, f32::MIN, 1e-6f32);
    for p in all.iter().flatten().filter(|p| p[0].is_finite() && p[1].is_finite()) { lo = lo.min(p[1]); hi = hi.max(p[1]); wide = wide.max(p[0].abs()); }
    // poses may overlap a little: the middle of each has its own place
    let step = side as f32 / 5.0;
    let scale = (step * 1.1 / wide).min(side as f32 * 0.9 / (hi - lo).max(1e-6));
    for (k, f) in all.iter().enumerate() {
        let mid = step * (k as f32 + 0.5);
        let at = |p: [f32; 2]| [mid + p[0] * scale, side as f32 * 0.95 - (p[1] - lo) * scale];
        for (j, (n, up)) in t.joints.iter().enumerate() {
            let Some(p) = up else { continue };
            if *p == 0 && limb(n).is_none() { continue; }
            let shade = 0.55 + 0.45 * k as f32 / 4.0;
            let col = match limb(n) { Some(1 | 3) => [90, 170, 255], Some(2 | 4) => [255, 150, 80], _ => [230, 230, 230] }.map(|x: i32| (x as f32 * shade) as u8);
            let (a, b) = (at(f[j]), at(f[*p]));
            let l = (a[0] - b[0]).hypot(a[1] - b[1]);
            if !l.is_finite() || l > side as f32 * 2.0 { continue; }
            let n = (l * 2.0) as usize + 1;
            for i in 0..=n {
                let u = i as f32 / n as f32;
                let (x, y) = (a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u);
                for (dx, dy) in [(0.0, 0.0), (0.7, 0.0), (0.0, 0.7), (0.7, 0.7)] {
                    let (x, y) = (x + dx, y + dy);
                    if x >= 0.0 && y >= 0.0 && (x as usize) < side && (y as usize) < side { o.px[y as usize * side + x as usize] = [col[0], col[1], col[2], 255]; }
                }
            }
        }
    }
    o
}

#[cfg(test)]
pub mod tests {
    use super::*;
    /// A stick body: hips, spine, head, two arms, two legs. `pose` moves a joint at a moment from 0 to 1.
    pub fn body(secs: f32, pose: impl Fn(&str, f32) -> [f32; 3]) -> Take {
        let j: &[(&str, Option<usize>, [f32; 3])] = &[("Root", None, [0.0; 3]), ("Hips", Some(0), [0.0, 1.0, 0.0]), ("Spine", Some(1), [0.0, 1.3, 0.0]), ("Head", Some(2), [0.0, 1.7, 0.0]),
            ("UpperArm_L", Some(2), [0.2, 1.5, 0.0]), ("Hand_L", Some(4), [0.3, 1.0, 0.0]), ("UpperArm_R", Some(2), [-0.2, 1.5, 0.0]), ("Hand_R", Some(6), [-0.3, 1.0, 0.0]),
            ("Thigh_L", Some(1), [0.1, 0.9, 0.0]), ("Foot_L", Some(8), [0.1, 0.0, 0.0]), ("Thigh_R", Some(1), [-0.1, 0.9, 0.0]), ("Foot_R", Some(10), [-0.1, 0.0, 0.0])];
        let frames = (0..=30).map(|k| j.iter().map(|(n, _, p)| { let d = pose(n, k as f32 / 30.0); [p[0] + d[0], p[1] + d[1], p[2] + d[2]] }).collect()).collect();
        Take { joints: j.iter().map(|x| (x.0.into(), x.1)).collect(), frames, secs }
    }
    fn swing(n: &str, t: f32) -> f32 { let s = (t * std::f32::consts::TAU).sin() * 0.4; match n { "Foot_L" | "Hand_R" => s, "Foot_R" | "Hand_L" => -s, _ => 0.0 } }
    #[test]
    fn a_walk_is_told_from_a_wave_and_a_fall() {
        let walk = measure(&body(1.0, |n, t| [0.0, 0.0, 1.5 * t + swing(n, t)])).unwrap();
        let t = walk.tags();
        assert!(["looping", "travels", "forward", "humanoid", "standing"].iter().all(|w| t.contains(w)), "{t:?} {walk:?}");
        assert!(walk.text().contains("1.50 m forward at 1.50 m/s"), "{}", walk.text());
        // a foot is lifted while it swings forward
        let lift = |n: &str, t: f32| { let c = (t * std::f32::consts::TAU).cos(); if n == "Foot_L" { c.max(0.0) * 0.2 } else if n == "Foot_R" { (-c).max(0.0) * 0.2 } else { 0.0 } };
        let m = measure(&body(1.0, |n, t| [0.0, lift(n, t), swing(n, t)])).unwrap();
        let place = m.tags();
        assert!(place.contains(&"in-place") && place.contains(&"forward") && !place.contains(&"travels"), "{place:?} {m:?}");
        assert!(measure(&body(1.0, |n, t| [0.0, lift(n, 1.0 - t), swing(n, 1.0 - t)])).unwrap().tags().contains(&"backward"));
        let side = measure(&body(1.0, |n, t| [2.0 * t, 0.0, swing(n, t)])).unwrap().tags();
        assert!(side.contains(&"left") && !side.contains(&"forward"), "{side:?}");
        let wave = measure(&body(2.0, |n, t| if n == "Hand_R" { [(t * 12.0).sin() * 0.3, 0.9, 0.0] } else { [0.0; 3] })).unwrap().tags();
        assert!(["upper-body", "right-handed", "arms-raised"].iter().all(|w| wave.contains(w)), "{wave:?}");
        let fall = measure(&body(1.0, |n, t| { let h = body_y(n); [0.0, -h * t * 0.9, h * t] })).unwrap();
        assert!(fall.tags().contains(&"falls") && !fall.loops, "{:?} {:?}", fall.tags(), fall);
    }
    fn body_y(n: &str) -> f32 { match n { "Hips" => 1.0, "Spine" => 1.3, "Head" => 1.7, "UpperArm_L" | "UpperArm_R" => 1.5, "Hand_L" | "Hand_R" => 1.0, "Thigh_L" | "Thigh_R" => 0.9, _ => 0.0 } }
    #[test]
    fn the_way_is_its_own_and_not_the_files() {
        // the same walk by a body that faces +x
        let mut w = body(1.0, |n, t| [0.0, 0.0, 1.5 * t + swing(n, t)]);
        for p in w.frames.iter_mut().flatten() { *p = [p[2], p[1], -p[0]]; }
        let m = measure(&w).unwrap();
        assert!(m.tags().contains(&"forward") && (m.go[1] - 1.5).abs() < 0.01, "{m:?}");
        // turning on the spot
        let mut w = body(1.0, |_, _| [0.0; 3]);
        for (k, f) in w.frames.iter_mut().enumerate() { let a = k as f32 / 30.0 * std::f32::consts::FRAC_PI_2; for p in f { *p = [p[0] * a.cos() + p[2] * a.sin(), p[1], p[2] * a.cos() - p[0] * a.sin()]; } }
        let m = measure(&w).unwrap();
        assert!((m.turn.abs() - 90.0).abs() < 1.0 && m.tags().contains(&"turning"), "{m:?}");
        assert!(m.turn > 0.0, "from +z towards its left, +x");
    }
    #[test]
    fn alike_moves_are_near_and_a_strip_is_drawn() {
        let p = |v: f32| measure(&body(1.0, move |n, t| [0.0, 0.0, v * t + swing(n, t)])).unwrap().print;
        let d = |a: [u8; 32], b: [u8; 32]| super::super::apart(&a, &b).unwrap();
        let fall = measure(&body(1.0, |n, t| { let h = body_y(n); [0.0, -h * t * 0.9, h * t] })).unwrap().print;
        assert!(d(p(1.5), p(1.6)) * 4.0 < d(p(1.5), fall));
        let s = strip(&body(1.0, |n, t| [0.0, 0.0, swing(n, t)]), 100);
        assert!(s.px.iter().filter(|c| c[3] > 0).count() > 300);
        assert!(measure(&Take::default()).is_none());
        strip(&Take::default(), 50);
    }
}
