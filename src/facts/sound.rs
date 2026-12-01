//! What a sound is like, worked out from its samples: how loud, how long it takes to start and to fade, how bright,
//! how many hits. Also the words its author left in the file. Plain arithmetic; nothing is learnt or looked up.
use std::f32::consts::PI;

/// Sound as numbers from -1 to 1, one list a channel.
#[derive(Clone)]
pub struct Pcm { pub rate: u32, pub bits: u32, pub ch: Vec<Vec<f32>>, pub looped: bool, pub words: Vec<String> }
/// Nothing needs more than this much of a file to be described.
const SECONDS: usize = 60;
pub const SILENT: f32 = -120.0;

fn le16(b: &[u8], o: usize) -> Option<u32> { Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?) as u32) }
fn le(b: &[u8], o: usize) -> Option<u32> { Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?)) }

/// A WAV of whole numbers of 8 to 32 bits, or 32-bit floats. `most` seconds of it, or all.
pub fn wav(b: &[u8], most: Option<usize>) -> Option<Pcm> {
    if !b.starts_with(b"RIFF") || b.get(8..12)? != b"WAVE" { return None; }
    let (mut p, mut fmt, mut data, mut looped) = (12usize, None, None, false);
    let mut words = Vec::new();
    while let (Some(t), Some(n)) = (b.get(p..p + 4), le(b, p + 4)) {
        let end = (p + 8).saturating_add(n as usize).min(b.len());
        let d = &b[p + 8..end];
        match t {
            b"fmt " => {
                let mut kind = le16(d, 0)?;
                if kind == 0xfffe { kind = le16(d, 24)?; }
                fmt = Some((kind, le16(d, 2)? as usize, le(d, 4)?, le16(d, 14)?));
            }
            b"data" => data = data.or(Some(d)),
            b"smpl" => looped |= le(d, 28).is_some_and(|n| n > 0),
            b"LIST" if d.starts_with(b"INFO") => {
                let mut q = 4;
                while let (Some(k), Some(m)) = (d.get(q..q + 4), le(d, q + 4)) {
                    let e = (q + 8).saturating_add(m as usize).min(d.len());
                    if matches!(k, b"IKEY" | b"ISBJ" | b"IGNR" | b"ICMT" | b"INAM") { say(&mut words, &d[q + 8..e]); }
                    q = e + (m & 1) as usize;
                }
            }
            b"bext" => say(&mut words, &d[..d.len().min(256)]),
            _ => {}
        }
        p = end + (n & 1) as usize;
    }
    let ((kind, n, rate, bits), d) = (fmt?, data?);
    if n == 0 || n > 16 || !(1000..=768000).contains(&rate) { return None; }
    let w = bits as usize / 8;
    let one = |c: &[u8]| -> f32 {
        match (kind, w) {
            (1, 1) => (c[0] as f32 - 128.0) / 128.0,
            (1, 2) => i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0,
            (1, 3) => (i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8) as f32 / 8388608.0,
            (1, 4) => i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f32 / 2147483648.0,
            _ => { let f = f32::from_le_bytes([c[0], c[1], c[2], c[3]]); if f.is_finite() { f.clamp(-16.0, 16.0) } else { 0.0 } }
        }
    };
    if !matches!((kind, bits), (1, 8 | 16 | 24 | 32) | (3, 32)) { return None; }
    let frames = (d.len() / (w * n)).min(most.map_or(usize::MAX, |s| s * rate as usize));
    let ch = (0..n).map(|k| (0..frames).map(|i| one(&d[(i * n + k) * w..][..w])).collect()).collect();
    Some(Pcm { rate, bits, ch, looped, words })
}
/// Words an author wrote into the file. Anything long or odd is left out: it is shown to agents.
fn say(out: &mut Vec<String>, b: &[u8]) {
    let s = String::from_utf8_lossy(b);
    for w in s.split('\0').next().unwrap_or("").split(|c: char| !c.is_ascii_alphanumeric()) {
        let w = w.to_ascii_lowercase();
        if out.len() < 24 && (3..=16).contains(&w.len()) && w.bytes().all(|c| c.is_ascii_lowercase()) && !out.contains(&w) && !DULL.contains(&w.as_str()) { out.push(w); }
    }
}
/// Words in such notes that say nothing about the sound.
const DULL: &[&str] = &["www", "http", "https", "com", "wav", "mp3", "ogg", "the", "and", "for", "with", "from", "copyright", "rights", "reserved", "all", "sound", "effect", "effects", "sounds",
    "royalty", "free", "library", "pack", "file", "recorded", "processed", "edited", "audio", "sfx", "untitled", "track", "project", "reaper", "audacity", "adobe", "audition", "ltd", "inc"];

/// A WAV of 16-bit numbers.
pub fn encode(p: &Pcm) -> Vec<u8> {
    let (n, frames) = (p.ch.len(), p.ch.first().map_or(0, |c| c.len()));
    let len = (frames * n * 2) as u32;
    let mut o = b"RIFF".to_vec();
    o.extend((36 + len).to_le_bytes());
    o.extend(b"WAVEfmt \x10\0\0\0\x01\0");
    o.extend((n as u16).to_le_bytes());
    o.extend(p.rate.to_le_bytes());
    o.extend((p.rate * n as u32 * 2).to_le_bytes());
    o.extend((n as u16 * 2).to_le_bytes());
    o.extend(16u16.to_le_bytes());
    o.extend(b"data");
    o.extend(len.to_le_bytes());
    for i in 0..frames { for c in &p.ch { o.extend(((c[i] * 32767.0).round().clamp(-32768.0, 32767.0) as i16).to_le_bytes()); } }
    o
}

pub fn db(x: f32) -> f32 { if x > 1e-6 { 20.0 * x.log10() } else { SILENT } }
/// In place, length a power of two.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 { j ^= bit; bit >>= 1; }
        j |= bit;
        if i < j { re.swap(i, j); im.swap(i, j); }
    }
    let mut len = 2;
    while len <= n {
        let (ws, wc) = (-2.0 * PI / len as f32).sin_cos();
        for s in (0..n).step_by(len) {
            let (mut c, mut d) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (s + k, s + k + len / 2);
                let (x, y) = (re[b] * c - im[b] * d, re[b] * d + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                re[a] += x;
                im[a] += y;
                (c, d) = (c * wc - d * ws, c * ws + d * wc);
            }
        }
        len *= 2;
    }
}
const WIN: usize = 2048;
/// The power in each step of pitch of one window of sound.
fn power(x: &[f32], at: usize) -> Vec<f32> {
    let (mut re, mut im) = (vec![0f32; WIN], vec![0f32; WIN]);
    for (i, r) in re.iter_mut().enumerate() { *r = x.get(at + i).copied().unwrap_or(0.0) * (0.5 - 0.5 * (2.0 * PI * i as f32 / WIN as f32).cos()); }
    fft(&mut re, &mut im);
    (0..WIN / 2).map(|i| re[i] * re[i] + im[i] * im[i]).collect()
}
/// Columns of a picture of it: time across, pitch up, each from 0 to 1. For people and agents to look at.
pub fn picture(p: &Pcm, w: usize, h: usize) -> Vec<Vec<f32>> {
    let x = mono(p);
    let top = (p.rate as f32 / 2.0).min(16000.0);
    let cols: Vec<Vec<f32>> = (0..w).map(|i| {
        let s = power(&x, (x.len().saturating_sub(WIN / 2) * i / w).saturating_sub(0));
        (0..h).map(|j| {
            let f = |k: usize| 60.0 * (top / 60.0).powf(k as f32 / h as f32) / p.rate as f32 * WIN as f32;
            let (a, b) = (f(j) as usize, (f(j + 1) as usize).max(f(j) as usize + 1));
            s[a.min(s.len() - 1)..b.min(s.len())].iter().copied().fold(0.0, f32::max)
        }).collect()
    }).collect();
    let max = cols.iter().flatten().copied().fold(1e-9, f32::max);
    cols.into_iter().map(|c| c.into_iter().map(|v| (1.0 + 10.0 * (v / max).max(1e-9).log10() / 70.0).clamp(0.0, 1.0)).collect()).collect()
}
pub fn mono(p: &Pcm) -> Vec<f32> {
    match &p.ch[..] {
        [] => vec![],
        [c] => c.clone(),
        c => (0..c[0].len()).map(|i| c.iter().map(|c| c[i]).sum::<f32>() / c.len() as f32).collect(),
    }
}
/// Loudness as broadcasters measure it (ITU-R BS.1770): what the ear weighs, the quiet parts left out.
pub fn loudness(p: &Pcm) -> f32 {
    let fs = p.rate as f64;
    let shelf = {
        let (g, q, f) = (3.999_843_853_973_347f64, 0.707_175_236_955_419_6f64, 1_681.974_450_955_533f64);
        let k = (std::f64::consts::PI * (f / fs).min(0.49)).tan();
        let (vh, vb) = (10f64.powf(g / 20.0), 10f64.powf(g / 20.0).powf(0.499_666_774_154_541_6));
        let a0 = 1.0 + k / q + k * k;
        [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0]
    };
    let high = {
        let (q, f) = (0.500_327_037_323_877_3f64, 38.135_470_876_024_44f64);
        let k = (std::f64::consts::PI * f / fs).tan();
        let a0 = 1.0 + k / q + k * k;
        [1.0, -2.0, 1.0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0]
    };
    let run = |x: &[f32]| -> Vec<f64> {
        let mut s = [[0f64; 4]; 2];
        x.iter().map(|v| {
            let mut v = *v as f64;
            for (c, s) in [shelf, high].iter().zip(s.iter_mut()) {
                let y = c[0] * v + c[1] * s[0] + c[2] * s[1] - c[3] * s[2] - c[4] * s[3];
                *s = [v, s[0], y, s[2]];
                v = y;
            }
            v * v
        }).collect()
    };
    let e: Vec<Vec<f64>> = p.ch.iter().map(|c| run(c)).collect();
    let n = e.first().map_or(0, |c| c.len());
    let (len, step) = ((p.rate as usize * 2 / 5).max(1), (p.rate as usize / 10).max(1));
    let mut blocks: Vec<f64> = Vec::new();
    let mut at = 0;
    // a sound shorter than a block is one block
    while at == 0 || at + len <= n {
        let end = (at + len).min(n);
        if end > at { blocks.push(e.iter().map(|c| c[at..end].iter().sum::<f64>() / (end - at) as f64).sum()); }
        at += step;
    }
    let lufs = |x: f64| -0.691 + 10.0 * x.max(1e-12).log10();
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    blocks.retain(|b| lufs(*b) > -70.0);
    if blocks.is_empty() { return SILENT; }
    let gate = lufs(mean(&blocks)) - 10.0;
    blocks.retain(|b| lufs(*b) > gate);
    lufs(mean(&blocks)) as f32
}

/// Everything measured of a sound.
#[derive(Default, Debug)]
pub struct Sound {
    pub rate: u32, pub bits: u32, pub channels: usize, pub seconds: f32,
    /// Loudest sample, in decibels under full; and loudness in LUFS.
    pub peak: f32, pub loud: f32,
    pub clipped: bool,
    /// Seconds of silence before and after.
    pub lead: f32, pub tail: f32,
    /// Seconds from where it can be heard to its loudest, and from there until it is twenty decibels quieter.
    pub attack: f32, pub decay: f32,
    /// How much the loudness moves while it can be heard, in decibels.
    pub swing: f32,
    pub hits: usize,
    /// Where its energy is centred, in hertz; the share under 150 and over 4000; how far from one tone to plain noise.
    pub centre: f32, pub low: f32, pub high: f32, pub noisy: f32,
    /// How much brighter its end is than its start, as a ratio.
    pub climb: f32,
    /// How unlike its two sides are; none when there is one.
    pub wide: Option<f32>,
    /// Its end runs on into its start, or the file says it loops.
    pub looped: bool,
    pub bands: [f32; 16], pub curve: [f32; 8],
}
pub fn measure(p: &Pcm) -> Option<Sound> {
    let x = mono(p);
    let rate = p.rate as f32;
    if x.len() < 64 { return None; }
    let peak = p.ch.iter().flatten().fold(0f32, |m, v| m.max(v.abs()));
    let mut s = Sound { rate: p.rate, bits: p.bits, channels: p.ch.len(), seconds: x.len() as f32 / rate, peak: db(peak), loud: loudness(p), looped: p.looped, ..Default::default() };
    if peak < 1e-4 { return Some(s); }
    s.clipped = peak > 0.98 && p.ch.iter().any(|c| c.windows(4).filter(|w| w.iter().all(|v| v.abs() >= peak * 0.9995)).count() > 8);
    // loudness over time, in steps of five thousandths of a second
    let step = (rate as usize / 200).max(1);
    let env: Vec<f32> = x.chunks(step).map(|c| db((c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt())).collect();
    let sec = step as f32 / rate;
    let top = env.iter().copied().fold(SILENT, f32::max);
    let heard = |v: &f32| *v > (top - 45.0).max(-75.0);
    let (a, z) = (env.iter().position(heard).unwrap_or(0), env.iter().rposition(heard).unwrap_or(0));
    s.lead = a as f32 * sec;
    s.tail = (env.len() - 1 - z) as f32 * sec;
    let begin = (a..=z).find(|i| env[*i] > top - 25.0).unwrap_or(a);
    // the first time it is nearly at its loudest, so a later louder hit does not make a sharp start look slow
    let at = (begin..=z).find(|i| env[*i] >= top - 4.0).unwrap_or(begin);
    s.attack = (at - begin) as f32 * sec;
    let end = (at..=z).rev().find(|i| env[*i] > top - 20.0).unwrap_or(at);
    s.decay = (end - at) as f32 * sec;
    let body: Vec<f32> = env[begin..=end.max(begin)].to_vec();
    let mean = body.iter().sum::<f32>() / body.len() as f32;
    s.swing = (body.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / body.len() as f32).sqrt();
    // a hit: much louder than just before it
    let (back, mut last) = ((0.05 / sec) as usize, None::<usize>);
    for i in a..=z {
        let was = |k: usize| i.checked_sub(k).map_or(SILENT, |j| env[j]);
        let low = env[i.saturating_sub(back)..i].iter().copied().fold(if i == 0 { SILENT } else { 0.0 }, f32::min);
        let next = env[i..=(i + 4).min(z)].iter().copied().fold(SILENT, f32::max);
        let fresh = last.is_none_or(|l| i - l >= (0.06 / sec) as usize);
        if fresh && next > top - 14.0 && next - low > 9.0 && env[i] - was(2) > 4.0 { s.hits += 1; last = Some(i); }
    }
    s.hits = s.hits.max(1);
    // pitch: up to 160 windows spread over what can be heard
    let (from, to) = (a * step, ((z + 1) * step).min(x.len()));
    let n = ((to - from) / (WIN / 2)).clamp(1, 160);
    let mut sum = vec![0f32; WIN / 2];
    let mut parts = [(0f32, 0f32); 3];
    let hz = rate / WIN as f32;
    for k in 0..n {
        let w = power(&x, from + (to - from).saturating_sub(WIN) * k / n.max(2).saturating_sub(1).max(1));
        let (mut e, mut c) = (0.0, 0.0);
        for (i, v) in w.iter().enumerate().skip(1) { sum[i] += v; e += v; c += v * (i as f32 * hz).ln(); }
        let t = &mut parts[k * 3 / n];
        t.0 += e;
        t.1 += c;
    }
    let total: f32 = sum.iter().skip(1).sum::<f32>().max(1e-12);
    let share = |lo: f32, hi: f32| sum.iter().enumerate().skip(1).filter(|(i, _)| { let f = *i as f32 * hz; f >= lo && f < hi }).map(|x| x.1).sum::<f32>() / total;
    s.centre = (sum.iter().enumerate().skip(1).map(|(i, v)| v * (i as f32 * hz).ln()).sum::<f32>() / total).exp();
    (s.low, s.high) = (share(0.0, 150.0), share(4000.0, f32::MAX));
    let mid: Vec<f32> = sum.iter().enumerate().filter(|(i, _)| (100.0..8000.0).contains(&(*i as f32 * hz))).map(|x| x.1 + 1e-12).collect();
    s.noisy = (mid.iter().map(|v| v.ln()).sum::<f32>() / mid.len().max(1) as f32).exp() / (mid.iter().sum::<f32>() / mid.len().max(1) as f32).max(1e-12);
    let c = |p: (f32, f32)| if p.0 > 0.0 { (p.1 / p.0).exp() } else { 0.0 };
    s.climb = if n >= 3 && parts[0].0 > 0.0 && parts[2].0 > 1e-4 * parts[0].0 { c(parts[2]) / c(parts[0]).max(1.0) } else { 1.0 };
    for (i, b) in s.bands.iter_mut().enumerate() { let f = |k: usize| 40.0 * 400f32.powf(k as f32 / 16.0); *b = share(f(i), f(i + 1)); }
    let len = (z - a + 1).max(1);
    for (i, v) in s.curve.iter_mut().enumerate() {
        let (f, t) = (a + len * i / 8, (a + len * (i + 1) / 8).max(a + len * i / 8 + 1).min(env.len()));
        *v = env[f.min(env.len() - 1)..t].iter().copied().fold(SILENT, f32::max) - top;
    }
    if let [l, r, ..] = &p.ch[..] {
        let (mut d, mut m) = (0f32, 1e-12f32);
        for (a, b) in l.iter().zip(r) { d += (a - b) * (a - b); m += (a + b) * (a + b); }
        s.wide = Some(d / m);
    }
    // it loops when nothing is silent at either end and it goes on as it began
    let k = (0.05 / sec) as usize;
    if s.seconds > 0.8 && s.lead < 0.02 && s.tail < 0.02 && env.len() > 2 * k {
        let e = |r: &[f32]| r.iter().sum::<f32>() / r.len() as f32;
        let (st, en) = (e(&env[..k]), e(&env[env.len() - k..]));
        s.looped |= (st - en).abs() < 4.0 && st > top - 16.0 && s.swing < 6.0 && s.climb < 1.4 && s.climb > 0.7;
    }
    Some(s)
}
/// Every word `Sound::tags` may say: how a sound sounds, as measured, not what it is.
pub const MEASURED: [&str; 24] = ["silent", "mono", "stereo", "wide", "short", "long", "loop", "quiet", "loud", "clipped", "deep", "muffled",
    "bright", "rumbling", "tonal", "noisy", "punchy", "swelling", "ringing", "steady", "rapid", "repeated", "rising", "falling"];
impl Sound {
    /// One word for each thing that stands out; a sound in the middle of a scale has no word for it.
    pub fn tags(&self) -> Vec<&'static str> {
        if self.peak <= -80.0 { return vec!["silent"]; }
        let mut t = Vec::new();
        let body = self.seconds - self.lead - self.tail;
        let mut put = |on: bool, w: &'static str| { debug_assert!(MEASURED.contains(&w), "{w} is not in MEASURED"); if on { t.push(w) } };
        put(self.channels == 1, "mono");
        put(self.wide.is_some_and(|w| w < 1e-4), "mono");
        put(self.wide.is_some_and(|w| w >= 1e-4), "stereo");
        put(self.wide.is_some_and(|w| w > 0.4), "wide");
        put(body < 0.35, "short");
        put(body > 6.0, "long");
        put(self.looped, "loop");
        put(self.loud < -32.0, "quiet");
        put(self.loud > -13.0, "loud");
        put(self.clipped, "clipped");
        put(self.centre < 160.0 || (self.low > 0.45 && self.centre < 400.0), "deep");
        put(self.centre < 420.0 && self.high < 0.004, "muffled");
        put(self.centre > 3200.0, "bright");
        put(self.centre < 300.0 && self.noisy > 0.004 && body > 1.0, "rumbling");
        put(self.noisy < 0.004 && self.centre > 150.0, "tonal");
        put(self.noisy > 0.25, "noisy");
        put(self.attack <= 0.012 && !self.looped && self.decay < 0.45, "punchy");
        put(self.attack > 0.35 && self.attack > body * 0.25 && !self.looped, "swelling");
        put(self.attack <= 0.06 && self.decay < body * 0.4 && body > 1.5 && !self.looped, "ringing");
        put(body > 1.0 && self.swing < 2.2, "steady");
        put(self.hits >= 3 && self.hits as f32 / body.max(0.1) >= 5.0, "rapid");
        put(self.hits >= 4 && self.hits as f32 / body.max(0.1) < 5.0, "repeated");
        put(self.climb > 2.2 && !self.looped, "rising");
        put(self.climb < 0.4 && body > 0.3 && !self.looped, "falling");
        t
    }
    /// The numbers, for someone choosing between a few.
    pub fn text(&self) -> String {
        if self.peak <= -80.0 { return "silent".into(); }
        let ms = |s: f32| format!("{:.0} ms", s * 1000.0);
        let mut v = vec![format!("{} channel{} {} Hz {} bit", self.channels, if self.channels == 1 { "" } else { "s" }, self.rate, self.bits), format!("loudness {:.0} LUFS, peak {:.1} dB", self.loud, self.peak),
            format!("starts in {}, fades in {}", ms(self.attack), ms(self.decay)), format!("centre {:.0} Hz, {:.0}% under 150 Hz, {:.0}% over 4 kHz", self.centre, self.low * 100.0, self.high * 100.0)];
        if self.lead > 0.02 || self.tail > 0.1 { v.push(format!("silence {} before, {} after", ms(self.lead), ms(self.tail))); }
        if self.hits > 1 { v.push(format!("{} hits", self.hits)); }
        v.join("; ")
    }
    /// Close numbers for sounds that are alike.
    pub fn print(&self) -> [u8; 32] {
        let mut o = [0u8; 32];
        o[0] = 1;
        let q = |x: f32, lo: f32, hi: f32| ((x - lo) / (hi - lo) * 255.0).clamp(0.0, 255.0) as u8;
        for i in 0..16 { o[1 + i] = q(10.0 * self.bands[i].max(1e-6).log10(), -45.0, 0.0); }
        for i in 0..8 { o[17 + i] = q(self.curve[i], -45.0, 0.0); }
        o[25] = q(self.seconds.max(0.02).ln(), -3.0, 4.0);
        o[26] = q(self.attack.max(0.004).ln(), -5.5, 1.5);
        o[27] = q(self.decay.max(0.004).ln(), -5.5, 3.0);
        o[28] = q(self.noisy.max(1e-4).ln(), -8.0, 0.0);
        o[29] = q((self.hits as f32 / self.seconds.max(0.1)).max(0.1).ln(), -2.3, 3.0);
        o[30] = q(self.climb.max(0.05).ln(), -2.0, 2.0);
        o[31] = q(self.swing, 0.0, 15.0);
        o
    }
}
/// Tags and print of a whole WAV file, and its length.
pub fn read(b: &[u8]) -> Option<(Vec<String>, [u8; 32], String)> {
    let p = wav(b, Some(SECONDS))?;
    let s = measure(&p)?;
    let mut t: Vec<String> = Vec::new();
    for w in s.tags().into_iter().map(String::from).chain(p.words) { if !t.contains(&w) { t.push(w); } }
    let mut sum = crate::util::Sum::new();
    for c in &p.ch { for x in c.chunks(4096) { sum.add(&x.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>()); } }
    Some((t, s.print(), sum.end()))
}

// ---- made to order

pub struct Want { pub mono: bool, pub rate: Option<u32>, pub trim: bool, pub level: Option<f32> }
/// The sound changed as asked; what was done is said.
pub fn made(mut p: Pcm, w: &Want) -> (Pcm, Vec<String>) {
    let mut said = Vec::new();
    if w.mono && p.ch.len() > 1 { p.ch = vec![mono(&p)]; said.push("mono".into()); }
    if w.trim {
        if let Some(s) = measure(&p) {
            let n = p.ch[0].len();
            // a little is left on each side, and faded, so nothing clicks
            let a = ((s.lead - 0.005).max(0.0) * p.rate as f32) as usize;
            let z = n - (((s.tail - 0.03).max(0.0) * p.rate as f32) as usize).min(n - a);
            if (a > 0 || z < n) && s.peak > -80.0 {
                for c in &mut p.ch {
                    *c = c[a..z].to_vec();
                    let f = (p.rate as usize / 200).min(c.len());
                    for i in 0..f { let k = i as f32 / f as f32; if a > 0 { c[i] *= k; } if z < n { let e = c.len() - 1 - i; c[e] *= k; } }
                }
                said.push(format!("trimmed {:.0} ms", (n - (z - a)) as f32 * 1000.0 / p.rate as f32));
            }
        }
    }
    if let Some(r) = w.rate.filter(|r| *r != p.rate) {
        for c in &mut p.ch { *c = resample(c, p.rate, r); }
        said.push(format!("{} to {r} Hz", p.rate));
        p.rate = r;
    }
    if let Some(l) = w.level {
        let (now, peak) = (loudness(&p), p.ch.iter().flatten().fold(0f32, |m, v| m.max(v.abs())));
        if now > SILENT && peak > 0.0 {
            // never so loud that it would be cut off
            let want = 10f32.powf((l - now) / 20.0);
            let k = want.min(0.891 / peak);
            for c in &mut p.ch { for v in c { *v *= k; } }
            said.push(format!("{:+.1} dB{}", db(k), if k < want { ", held back by its peaks" } else { "" }));
        }
    }
    if p.bits != 16 { said.push(format!("{} bit to 16", p.bits)); }
    p.bits = 16;
    (p, said)
}
/// Windowed sinc, cut off under whichever rate is lower, so nothing folds back.
fn resample(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    let (ratio, n) = (from as f64 / to as f64, (x.len() as u64 * to as u64).div_ceil(from as u64) as usize);
    let cut = (to as f64 / from as f64).min(1.0) * 0.97;
    let half = (24.0 / cut).ceil() as i64;
    (0..n).map(|i| {
        let at = i as f64 * ratio;
        let mid = at.floor() as i64;
        let (mut s, mut w) = (0f64, 0f64);
        for k in mid - half + 1..=mid + half {
            let d = at - k as f64;
            let a = d * cut * std::f64::consts::PI;
            let t = d / half as f64;
            if t.abs() >= 1.0 { continue; }
            let c = if a.abs() < 1e-9 { 1.0 } else { a.sin() / a } * (0.42 + 0.5 * (std::f64::consts::PI * t).cos() + 0.08 * (2.0 * std::f64::consts::PI * t).cos());
            w += c;
            if k >= 0 { s += c * x.get(k as usize).copied().unwrap_or(0.0) as f64; }
        }
        (s / w.max(1e-9)) as f32
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pcm(rate: u32, s: f32, f: impl Fn(f32) -> f32) -> Pcm {
        Pcm { rate, bits: 16, ch: vec![(0..(rate as f32 * s) as usize).map(|i| f(i as f32 / rate as f32)).collect()], looped: false, words: vec![] }
    }
    fn tone(hz: f32) -> impl Fn(f32) -> f32 { move |t| 0.5 * (2.0 * PI * hz * t).sin() }
    fn noise(t: f32) -> f32 { let h = ((t * 44100.0) as u64).wrapping_mul(0x9e3779b97f4a7c15); ((h ^ h >> 29).wrapping_mul(0xbf58476d1ce4e5b9) >> 40) as f32 / 8388608.0 - 1.0 }
    #[test]
    fn a_tone_is_tonal_steady_and_loops() {
        let s = measure(&pcm(44100, 2.0, tone(1000.0))).unwrap();
        assert!((s.centre - 1000.0).abs() < 40.0, "{}", s.centre);
        // a full-scale 1 kHz sine is -3.01 LUFS, so one of half the height is six less
        assert!((s.loud + 9.03).abs() < 0.3, "{}", s.loud);
        assert!((s.peak + 6.02).abs() < 0.1);
        let t = s.tags();
        for w in ["mono", "tonal", "steady", "loop"] { assert!(t.contains(&w), "{w}: {t:?}"); }
        assert!(!t.contains(&"punchy") && !t.contains(&"deep"));
    }
    #[test]
    fn a_bang_is_punchy_and_its_silence_is_found() {
        let s = measure(&pcm(44100, 2.0, |t| if t < 0.5 { 0.0 } else { 0.8 * noise(t) * (-(t - 0.5) * 25.0).exp() })).unwrap();
        assert!((s.lead - 0.5).abs() < 0.01 && s.tail > 1.0, "{s:?}");
        assert!(s.attack < 0.012 && s.hits == 1, "{s:?}");
        let t = s.tags();
        assert!(t.contains(&"punchy") && t.contains(&"noisy") && !t.contains(&"loop"), "{t:?}");
    }
    #[test]
    fn deep_bright_rising_and_rapid() {
        assert!(measure(&pcm(44100, 1.5, tone(60.0))).unwrap().tags().contains(&"deep"));
        assert!(measure(&pcm(44100, 1.5, tone(6000.0))).unwrap().tags().contains(&"bright"));
        let t = measure(&pcm(44100, 1.0, |t| 0.5 * (2.0 * PI * (200.0 * t + 1500.0 * t * t)).sin())).unwrap().tags();
        assert!(t.contains(&"rising"), "{t:?}");
        let s = measure(&pcm(44100, 1.0, |t| noise(t) * (-(t % 0.1) * 60.0).exp())).unwrap();
        assert!((9..=11).contains(&s.hits), "{}", s.hits);
        assert!(s.tags().contains(&"rapid"));
    }
    #[test]
    fn file_words_and_every_width() {
        let p = pcm(8000, 0.1, tone(440.0));
        let mut b = encode(&p);
        let q = wav(&b, None).unwrap();
        assert!(q.ch[0].iter().zip(&p.ch[0]).all(|(a, b)| (a - b).abs() < 1e-3));
        let info = b"INFOIKEY\x16\0\0\0alien;laser;www;laser\0";
        b.extend(b"LIST");
        b.extend((info.len() as u32).to_le_bytes());
        b.extend(info);
        assert_eq!(wav(&b, None).unwrap().words, ["alien", "laser"]);
        for (bits, kind) in [(8u32, 1u16), (24, 1), (32, 1), (32, 3)] {
            let mut o = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0".to_vec();
            o.extend(kind.to_le_bytes());
            o.extend(1u16.to_le_bytes());
            o.extend(8000u32.to_le_bytes());
            o.extend([0; 6]);
            o.extend((bits as u16).to_le_bytes());
            o.extend(b"data");
            let half: Vec<u8> = match (bits, kind) { (8, _) => vec![192], (24, _) => vec![0, 0, 64], (_, 1) => vec![0, 0, 0, 64], _ => 0.5f32.to_le_bytes().to_vec() };
            o.extend((half.len() as u32).to_le_bytes());
            o.extend(half);
            assert_eq!(wav(&o, None).unwrap().ch, [[0.5]], "{bits} {kind}");
        }
        for i in 0..b.len() { let mut c = b.clone(); c[i] ^= 0x7f; let _ = read(&c); let _ = read(&b[..i]); }
    }
    #[test]
    fn made_to_order() {
        let mut p = pcm(48000, 1.0, |t| if t < 0.3 { 0.0 } else { 0.1 * (2.0 * PI * 440.0 * t).sin() });
        p.ch.push(p.ch[0].clone());
        let (q, _) = made(p.clone(), &Want { mono: true, rate: Some(24000), trim: true, level: Some(-20.0) });
        assert_eq!((q.ch.len(), q.rate), (1, 24000));
        assert!((q.ch[0].len() as f32 / 24000.0 - 0.705).abs() < 0.02, "{}", q.ch[0].len());
        assert!((loudness(&q) + 20.0).abs() < 0.2, "{}", loudness(&q));
        let s = measure(&q).unwrap();
        assert!((s.centre - 440.0).abs() < 25.0, "{}", s.centre);
        // a tone above the new rate's reach is gone, not folded down
        let (r, _) = made(pcm(48000, 0.5, tone(15000.0)), &Want { mono: false, rate: Some(16000), trim: false, level: None });
        assert!(r.ch[0][200..7000].iter().all(|v| v.abs() < 0.01));
        // and nothing is made so loud that it clips
        let (l, said) = made(pcm(48000, 0.5, |t| if (0.2..0.201).contains(&t) { 0.9 } else { 0.001 * noise(t) }), &Want { mono: false, rate: None, trim: false, level: Some(-6.0) });
        assert!(l.ch[0].iter().all(|v| v.abs() <= 0.9) && said[0].contains("held back"), "{said:?}");
    }
}
