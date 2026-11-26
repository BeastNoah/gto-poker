//! Preflop all-in equity between hand classes.
//!
//! `EquityTable::get(i, j)` is the probability that a random combo of class `i`
//! beats a random (non-overlapping) combo of class `j` by the river, with ties
//! counted as half. Averages are taken uniformly over non-conflicting combo pairs,
//! which is exactly how the deal distributes them.
//!
//! The table is generated once by Monte Carlo (`cargo run --release -p poker-core
//! --example gen_equity`) and shipped as `data/preflop_equity.bin`.

use crate::card::Card;
use crate::eval::evaluate;
use crate::hands::{HandClass, NUM_CLASSES};
use crate::rng::WyRand;

pub const MAGIC: &[u8; 8] = b"GTOEQ001";

#[derive(Clone)]
pub struct EquityTable {
    /// Row-major 169×169.
    pub values: Vec<f32>,
}

impl EquityTable {
    #[inline]
    pub fn get(&self, i: usize, j: usize) -> f32 {
        self.values[i * NUM_CLASSES + j]
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + self.values.len() * 4);
        out.extend_from_slice(MAGIC);
        for v in &self.values {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let n = NUM_CLASSES * NUM_CLASSES;
        if bytes.len() != 8 + 4 * n || &bytes[..8] != MAGIC {
            return Err("not a preflop equity table".into());
        }
        let values = bytes[8..]
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        Ok(Self { values })
    }

    /// Build the full table from the upper triangle produced by [`class_vs_class`].
    pub fn from_upper(upper: &[(usize, usize, f64)]) -> Self {
        let mut values = vec![0.5f32; NUM_CLASSES * NUM_CLASSES];
        for &(i, j, e) in upper {
            values[i * NUM_CLASSES + j] = e as f32;
            values[j * NUM_CLASSES + i] = (1.0 - e) as f32;
        }
        Self { values }
    }
}

/// Monte Carlo equity of class `i` vs class `j`, stratified over every
/// non-conflicting concrete combo pair, `samples` boards in total.
pub fn class_vs_class(i: usize, j: usize, samples: u32, seed: u64) -> f64 {
    let ci = HandClass::from_id(i).combos();
    let cj = HandClass::from_id(j).combos();
    let mut matchups: Vec<[(Card, Card); 2]> = Vec::new();
    for &a in &ci {
        for &b in &cj {
            let ma = (1u64 << a.0) | (1u64 << a.1);
            let mb = (1u64 << b.0) | (1u64 << b.1);
            if ma & mb == 0 {
                matchups.push([a, b]);
            }
        }
    }
    let per = (samples as usize).div_ceil(matchups.len()).max(1) as u32;
    let mut rng = WyRand::new(seed);
    let mut score = 0u64; // 2 per win, 1 per tie
    let mut total = 0u64;
    let mut deck = [0u8; 48];
    for [a, b] in &matchups {
        let used = (1u64 << a.0) | (1u64 << a.1) | (1u64 << b.0) | (1u64 << b.1);
        let mut k = 0;
        for c in 0..52u8 {
            if used & (1u64 << c) == 0 {
                deck[k] = c;
                k += 1;
            }
        }
        let mut h1 = [a.0, a.1, 0, 0, 0, 0, 0];
        let mut h2 = [b.0, b.1, 0, 0, 0, 0, 0];
        for _ in 0..per {
            // Partial Fisher–Yates: the deck stays a permutation between samples.
            for slot in 0..5 {
                let r = slot + rng.below((48 - slot) as u32) as usize;
                deck.swap(slot, r);
                h1[2 + slot] = deck[slot];
                h2[2 + slot] = deck[slot];
            }
            let v1 = evaluate(&h1);
            let v2 = evaluate(&h2);
            score += if v1 > v2 {
                2
            } else if v1 == v2 {
                1
            } else {
                0
            };
            total += 2;
        }
    }
    score as f64 / total as f64
}

/// Exact equity of one concrete hand vs another by full board enumeration
/// (1,712,304 boards). Used to validate the Monte Carlo table.
pub fn exact_combo_vs_combo(a: (Card, Card), b: (Card, Card)) -> f64 {
    let used = (1u64 << a.0) | (1u64 << a.1) | (1u64 << b.0) | (1u64 << b.1);
    let deck: Vec<Card> = (0..52u8).filter(|c| used & (1u64 << c) == 0).collect();
    let n = deck.len();
    let mut score = 0u64;
    let mut total = 0u64;
    let mut h1 = [a.0, a.1, 0, 0, 0, 0, 0];
    let mut h2 = [b.0, b.1, 0, 0, 0, 0, 0];
    for p in 0..n {
        for q in p + 1..n {
            for r in q + 1..n {
                for s in r + 1..n {
                    for t in s + 1..n {
                        let board = [deck[p], deck[q], deck[r], deck[s], deck[t]];
                        h1[2..].copy_from_slice(&board);
                        h2[2..].copy_from_slice(&board);
                        let (v1, v2) = (evaluate(&h1), evaluate(&h2));
                        score += if v1 > v2 {
                            2
                        } else if v1 == v2 {
                            1
                        } else {
                            0
                        };
                        total += 2;
                    }
                }
            }
        }
    }
    score as f64 / total as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::parse_many;

    #[test]
    fn aa_vs_kk_monte_carlo() {
        // AA (class 0) vs KK (class 14) ≈ 0.82.
        let e = class_vs_class(0, 14, 200_000, 7);
        assert!((e - 0.82).abs() < 0.01, "{e}");
    }

    #[test]
    #[ignore]
    fn exact_reference_values() {
        // All four suits different: aces' pot share ≈ 81.3% (published reference).
        let c = parse_many("AsAhKdKc").unwrap();
        let e = exact_combo_vs_combo((c[0], c[1]), (c[2], c[3]));
        assert!((e - 0.8126).abs() < 0.0005, "{e}");
        // Shared suits favour the aces (≈ 82.6%).
        let c = parse_many("AsAhKsKh").unwrap();
        let e = exact_combo_vs_combo((c[0], c[1]), (c[2], c[3]));
        assert!((e - 0.826).abs() < 0.002, "{e}");
    }
}
