//! Real sizes: whether a model named for a common thing (a cow, a door, a chair) is near that thing's size, and by how
//! much to scale it when it is several times off. The sizes are in `words::REAL_SIZE`.
use crate::words;

/// A model several times off its thing's real size: the thing, whether it is small, and the scale that brings its
/// longest side to the middle of the thing's usual range.
#[derive(Debug, Clone, PartialEq)]
pub struct Fit { pub thing: String, pub small: bool, pub scale: f32 }

/// How far out of the usual range a longest side must be before it is called off.
const OFF: f32 = 2.0;

/// The usual range of a word's thing, when the table has it.
fn range(w: &str) -> Option<(f32, f32)> {
    for l in words::REAL_SIZE {
        let Some((names, r)) = l.split_once(':') else { continue };
        if !names.split(' ').any(|n| n == w) { continue; }
        let mut it = r.split_whitespace().filter_map(|x| x.parse::<f32>().ok());
        let (Some(a), Some(b)) = (it.next(), it.next()) else { continue };
        return Some((a, b));
    }
    None
}

/// The thing a name says it is, when that thing has a real size: the last word of the name the table knows, with only
/// numbers and words that say which one it is (colour, body, variant) after it. A word that is the later half of one
/// written together (`HotDog`) names the thing only when the half before it does too (`CowBull`).
pub fn thing(name: &str) -> Option<String> {
    let mut all: Vec<(String, bool)> = Vec::new();
    for tok in name.split(|c: char| !c.is_alphanumeric()) {
        for (k, w) in crate::util::words(tok).into_iter().enumerate() { all.push((w, k > 0)); }
    }
    let low: Vec<String> = all.iter().map(|(w, _)| crate::util::singular(w)).collect();
    if low.iter().any(|w| words::NOT_FULL_SIZE.contains(&w.as_str())) { return None; }
    for i in (0..all.len()).rev() {
        let w = &low[i];
        if range(w).is_some() {
            let joined = all[i].1;
            if joined && i > 0 && range(&low[i - 1]).is_none() { return None; }
            // of two written together, the first says it (a CowBull is a cow)
            let mut j = i;
            while all[j].1 && j > 0 && range(&low[j - 1]).is_some() { j -= 1; }
            return Some(low[j].clone());
        }
        let minor = w.bytes().all(|b| b.is_ascii_digit()) || w.len() <= 2 || words::WHICH_ONE.contains(&w.as_str()) || words::BROKEN.contains(&w.as_str());
        if !minor { return None; }
    }
    None
}

/// Whether a model of this name and size (metres, width x height x depth) is several times off its thing's real size.
pub fn fit(name: &str, size: [f32; 3]) -> Option<Fit> {
    let long = size.iter().copied().fold(0.0, f32::max);
    if !long.is_finite() || long <= 0.0 { return None; }
    let thing = thing(name)?;
    let (a, b) = range(&thing)?;
    if long * OFF >= a && long <= b * OFF { return None; }
    let scale = (a * b).sqrt() / long;
    Some(Fit { thing, small: long < a, scale })
}

/// A scale said shortly: whole numbers from 2 up, two figures below.
pub fn said(s: f32) -> String {
    if s >= 2.0 { format!("{}", s.round()) } else { let t = format!("{s:.2}"); t.trim_end_matches('0').trim_end_matches('.').to_string() }
}

impl Fit {
    /// The words a result line adds after the size: `small for a cow: x5 to fit`.
    pub fn line(&self) -> String { format!("{} for a {}: x{} to fit", if self.small { "small" } else { "big" }, self.thing, said(self.scale)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_model_several_times_off_its_things_real_size_is_said_to_be() {
        let f = fit("SA_Animal_CowBull", [0.2, 0.3, 0.5]).expect("a half-metre cow is off");
        assert_eq!((f.thing.as_str(), f.small), ("cow", true));
        assert_eq!(said(f.scale), "5");
        assert_eq!(f.line(), "small for a cow: x5 to fit");
        assert!(fit("SM_Prop_Door_01", [1.0, 2.1, 0.1]).is_none(), "a door of 2 m is fine");
        assert!(fit("SM_Chr_Soldier_Male_01", [0.6, 1.8, 0.3]).is_none(), "which one it is comes after the thing");
        let big = fit("SM_Prop_Chair_01", [50.0, 90.0, 50.0]).expect("a 90 m chair");
        assert!(!big.small && big.scale < 0.02, "{big:?}");
    }
    #[test]
    fn what_only_holds_or_shows_a_thing_is_not_held_to_its_size() {
        for n in ["SM_Prop_Cow_Skull_01", "Toy_Car", "SM_Prop_Door_Handle_01", "Cart_HotDog", "SM_Icon_Dog", "Dog_Bowl", "Barrel_Large"] {
            assert!(fit(n, [0.1, 0.1, 0.1]).is_none() && fit(n, [90.0, 90.0, 90.0]).is_none(), "{n}");
        }
        assert!(fit("x", [0.0; 3]).is_none() && fit("cow", [f32::NAN, 0.0, 0.0]).is_none());
    }
}
