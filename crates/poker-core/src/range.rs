//! Hand ranges: a weight in `[0, 1]` for each of the 1,326 combos.
//!
//! Text format (the one most poker tools share), tokens separated by commas or spaces:
//!
//! * `AA`, `AKs`, `AKo`, `AK` (suited and offsuit)
//! * `TT+`, `ATs+`, `KTo+` (up to the next-highest kicker), `22-66`, `A2s-A5s`
//! * `AsKs` for a single combo
//! * `random` or `any` for every hand
//! * an optional weight: `AKo:0.5` or `AKo:50%`
//!
//! Later tokens override earlier ones.

use crate::card::{self, rank_from_char};
use crate::combo::{self, NUM_COMBOS};
use crate::hands::{HandClass, Shape, NUM_CLASSES};

#[derive(Clone, Debug, PartialEq)]
pub struct Range {
    pub weights: Vec<f32>,
}

impl Default for Range {
    fn default() -> Self {
        Self {
            weights: vec![0.0; NUM_COMBOS],
        }
    }
}

impl Range {
    pub fn full() -> Self {
        Self {
            weights: vec![1.0; NUM_COMBOS],
        }
    }

    /// Spread per-class weights (grid order) over each class's combos.
    pub fn from_class_weights(w: &[f32]) -> Self {
        assert_eq!(w.len(), NUM_CLASSES);
        let mut weights = vec![0f32; NUM_COMBOS];
        for (i, slot) in weights.iter_mut().enumerate() {
            *slot = w[combo::class_of(i)].clamp(0.0, 1.0);
        }
        Self { weights }
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut r = Self::default();
        for raw in text.split(|c: char| c == ',' || c.is_whitespace()) {
            let tok = raw.trim();
            if tok.is_empty() {
                continue;
            }
            let (body, weight) = match tok.split_once(':') {
                Some((b, w)) => (b, parse_weight(w).ok_or_else(|| format!("bad weight in '{tok}'"))?),
                None => (tok, 1.0),
            };
            let combos = expand(body).ok_or_else(|| format!("can't read '{tok}'"))?;
            for c in combos {
                r.weights[c] = weight;
            }
        }
        Ok(r)
    }

    /// Number of combos, counting partial weights.
    pub fn combos(&self) -> f32 {
        self.weights.iter().sum()
    }

    /// Compact text: one token per class when all its combos share a weight.
    pub fn to_text(&self) -> String {
        let mut parts = Vec::new();
        for cls in 0..NUM_CLASSES {
            let hc = HandClass::from_id(cls);
            let idx: Vec<usize> = hc.combos().iter().map(|&(a, b)| combo::index(a, b)).collect();
            let ws: Vec<f32> = idx.iter().map(|&i| self.weights[i]).collect();
            if ws.iter().all(|&w| w <= 0.0) {
                continue;
            }
            let same = ws.iter().all(|&w| (w - ws[0]).abs() < 1e-4);
            if same {
                parts.push(with_weight(hc.label(), ws[0]));
            } else {
                for (&i, &w) in idx.iter().zip(&ws) {
                    if w > 0.0 {
                        parts.push(with_weight(combo::to_string(i), w));
                    }
                }
            }
        }
        parts.join(",")
    }
}

fn with_weight(label: String, w: f32) -> String {
    if (w - 1.0).abs() < 1e-4 {
        label
    } else {
        let s = format!("{:.3}", w);
        format!("{label}:{}", s.trim_end_matches('0').trim_end_matches('.'))
    }
}

fn parse_weight(s: &str) -> Option<f32> {
    let s = s.trim();
    let (num, pct) = match s.strip_suffix('%') {
        Some(n) => (n, true),
        None => (s, false),
    };
    let v: f32 = num.trim().parse().ok()?;
    let v = if pct { v / 100.0 } else { v };
    (v.is_finite() && (0.0..=1.0).contains(&v)).then_some(v)
}

/// Combos of a class given its two ranks (high, low) and shape filter.
fn class_combos(hi: u8, lo: u8, shape: Option<Shape>) -> Vec<usize> {
    let mut out = Vec::new();
    for s1 in 0..4u8 {
        for s2 in 0..4u8 {
            let (a, b) = (card::make(hi, s1), card::make(lo, s2));
            if a == b {
                continue;
            }
            if hi == lo {
                if s1 < s2 {
                    out.push(combo::index(a, b));
                }
                continue;
            }
            let suited = s1 == s2;
            let ok = match shape {
                Some(Shape::Suited) => suited,
                Some(Shape::Offsuit) => !suited,
                _ => true,
            };
            if ok {
                out.push(combo::index(a, b));
            }
        }
    }
    out
}

/// `(high, low, shape)` from `AKs`, `AKo`, `AK`, `TT`.
fn parse_class(s: &str) -> Option<(u8, u8, Option<Shape>)> {
    let ch: Vec<char> = s.chars().collect();
    if ch.len() < 2 || ch.len() > 3 {
        return None;
    }
    let r1 = rank_from_char(ch[0])?;
    let r2 = rank_from_char(ch[1])?;
    let (hi, lo) = (r1.max(r2), r1.min(r2));
    let shape = match ch.get(2).map(|c| c.to_ascii_lowercase()) {
        None => None,
        Some('s') if hi != lo => Some(Shape::Suited),
        Some('o') if hi != lo => Some(Shape::Offsuit),
        _ => return None,
    };
    if hi == lo {
        return Some((hi, lo, Some(Shape::Pair)));
    }
    Some((hi, lo, shape))
}

fn expand(tok: &str) -> Option<Vec<usize>> {
    let lower = tok.to_ascii_lowercase();
    if lower == "random" || lower == "any" || lower == "100%" {
        return Some((0..NUM_COMBOS).collect());
    }
    // A single combo like AsKs.
    if tok.len() == 4 {
        if let Some(c) = card::parse_many(tok) {
            if c[0] != c[1] {
                return Some(vec![combo::index(c[0], c[1])]);
            }
            return None;
        }
    }
    if let Some(base) = tok.strip_suffix('+') {
        let (hi, lo, shape) = parse_class(base)?;
        let mut out = Vec::new();
        if hi == lo {
            for r in hi..13 {
                out.extend(class_combos(r, r, shape));
            }
        } else {
            for k in lo..hi {
                out.extend(class_combos(hi, k, shape));
            }
        }
        return Some(out);
    }
    if let Some((a, b)) = tok.split_once('-') {
        let (h1, l1, s1) = parse_class(a)?;
        let (h2, l2, s2) = parse_class(b)?;
        let pair1 = h1 == l1;
        let pair2 = h2 == l2;
        let mut out = Vec::new();
        if pair1 && pair2 {
            for r in h1.min(h2)..=h1.max(h2) {
                out.extend(class_combos(r, r, Some(Shape::Pair)));
            }
            return Some(out);
        }
        if pair1 || pair2 || h1 != h2 || s1 != s2 {
            return None;
        }
        for k in l1.min(l2)..=l1.max(l2) {
            out.extend(class_combos(h1, k, s1));
        }
        return Some(out);
    }
    let (hi, lo, shape) = parse_class(tok)?;
    Some(class_combos(hi, lo, shape))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> f32 {
        Range::parse(s).unwrap().combos()
    }

    #[test]
    fn counts() {
        assert_eq!(n("AA"), 6.0);
        assert_eq!(n("AKs"), 4.0);
        assert_eq!(n("AKo"), 12.0);
        assert_eq!(n("AK"), 16.0);
        assert_eq!(n("TT+"), 30.0);
        assert_eq!(n("ATs+"), 16.0);
        assert_eq!(n("22-44"), 18.0);
        assert_eq!(n("A2s-A5s"), 16.0);
        assert_eq!(n("AsKs"), 1.0);
        assert_eq!(n("random"), 1326.0);
        assert_eq!(n("AKo:0.5"), 6.0);
        assert_eq!(n("AK, AKo:50%"), 10.0);
        assert!(Range::parse("AXs").is_err());
        assert!(Range::parse("AK:2").is_err());
    }

    #[test]
    fn text_roundtrip() {
        let r = Range::parse("QQ+,AKs,AQo:0.5,AsKd").unwrap();
        let back = Range::parse(&r.to_text()).unwrap();
        assert_eq!(r, back);
    }
}
