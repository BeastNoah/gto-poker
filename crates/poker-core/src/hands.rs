//! The 169 strategically distinct preflop hands, laid out as the standard 13×13 grid.
//!
//! Grid row/column `0` is the ace, `12` the deuce. Class id = `row * 13 + col`.
//! * diagonal (`row == col`)  → pocket pair, 6 combos
//! * above diagonal (`col > row`) → suited, 4 combos
//! * below diagonal (`col < row`) → offsuit, 12 combos

use crate::card::{self, Card, RANK_CHARS};

pub const NUM_CLASSES: usize = 169;
pub const NUM_COMBOS: usize = 1326;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Pair,
    Suited,
    Offsuit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandClass {
    pub id: usize,
    /// Higher card rank (0 = 2 … 12 = A).
    pub high: u8,
    /// Lower card rank (equal to `high` for pairs).
    pub low: u8,
    pub shape: Shape,
}

impl HandClass {
    pub fn from_id(id: usize) -> Self {
        assert!(id < NUM_CLASSES);
        let row = id / 13;
        let col = id % 13;
        let rank_of = |grid: usize| (12 - grid) as u8;
        if row == col {
            HandClass {
                id,
                high: rank_of(row),
                low: rank_of(row),
                shape: Shape::Pair,
            }
        } else if col > row {
            HandClass {
                id,
                high: rank_of(row),
                low: rank_of(col),
                shape: Shape::Suited,
            }
        } else {
            HandClass {
                id,
                high: rank_of(col),
                low: rank_of(row),
                shape: Shape::Offsuit,
            }
        }
    }

    pub fn row(&self) -> usize {
        self.id / 13
    }

    pub fn col(&self) -> usize {
        self.id % 13
    }

    /// Class id for an arbitrary two-card combo.
    pub fn of_cards(a: Card, b: Card) -> Self {
        let (ra, rb) = (card::rank(a), card::rank(b));
        let (hi, lo) = if ra >= rb { (ra, rb) } else { (rb, ra) };
        let row_hi = 12 - hi as usize;
        let row_lo = 12 - lo as usize;
        let id = if hi == lo {
            row_hi * 13 + row_hi
        } else if card::suit(a) == card::suit(b) {
            row_hi * 13 + row_lo
        } else {
            row_lo * 13 + row_hi
        };
        Self::from_id(id)
    }

    pub fn num_combos(&self) -> usize {
        match self.shape {
            Shape::Pair => 6,
            Shape::Suited => 4,
            Shape::Offsuit => 12,
        }
    }

    pub fn label(&self) -> String {
        let h = RANK_CHARS[self.high as usize];
        let l = RANK_CHARS[self.low as usize];
        match self.shape {
            Shape::Pair => format!("{h}{l}"),
            Shape::Suited => format!("{h}{l}s"),
            Shape::Offsuit => format!("{h}{l}o"),
        }
    }

    /// All concrete two-card combos of this class.
    pub fn combos(&self) -> Vec<(Card, Card)> {
        let mut out = Vec::with_capacity(self.num_combos());
        match self.shape {
            Shape::Pair => {
                for s1 in 0..4 {
                    for s2 in s1 + 1..4 {
                        out.push((card::make(self.high, s1), card::make(self.low, s2)));
                    }
                }
            }
            Shape::Suited => {
                for s in 0..4 {
                    out.push((card::make(self.high, s), card::make(self.low, s)));
                }
            }
            Shape::Offsuit => {
                for s1 in 0..4 {
                    for s2 in 0..4 {
                        if s1 != s2 {
                            out.push((card::make(self.high, s1), card::make(self.low, s2)));
                        }
                    }
                }
            }
        }
        out
    }
}

pub fn all_classes() -> Vec<HandClass> {
    (0..NUM_CLASSES).map(HandClass::from_id).collect()
}

pub fn class_labels() -> Vec<String> {
    all_classes().iter().map(|c| c.label()).collect()
}

/// `pairs[i * 169 + j]` = number of (combo of class i, combo of class j) pairs that
/// share no card. This is exactly how often each class matchup is dealt (out of
/// 1326 × 1225 = 1,624,350 ordered deals), so it encodes all card-removal effects
/// between the two players.
pub fn blocker_pair_counts() -> Vec<u32> {
    let classes = all_classes();
    let combos: Vec<Vec<(Card, Card)>> = classes.iter().map(|c| c.combos()).collect();
    let mut out = vec![0u32; NUM_CLASSES * NUM_CLASSES];
    for i in 0..NUM_CLASSES {
        for j in 0..NUM_CLASSES {
            let mut n = 0;
            for &(a, b) in &combos[i] {
                let mask_i = (1u64 << a) | (1u64 << b);
                for &(c, d) in &combos[j] {
                    let mask_j = (1u64 << c) | (1u64 << d);
                    if mask_i & mask_j == 0 {
                        n += 1;
                    }
                }
            }
            out[i * NUM_CLASSES + j] = n;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_layout() {
        assert_eq!(HandClass::from_id(0).label(), "AA");
        assert_eq!(HandClass::from_id(1).label(), "AKs");
        assert_eq!(HandClass::from_id(13).label(), "AKo");
        assert_eq!(HandClass::from_id(168).label(), "22");
        assert_eq!(HandClass::from_id(12).label(), "A2s");
        let total: usize = all_classes().iter().map(|c| c.num_combos()).sum();
        assert_eq!(total, NUM_COMBOS);
    }

    #[test]
    fn of_cards_matches_combos() {
        for cls in all_classes() {
            for (a, b) in cls.combos() {
                assert_eq!(HandClass::of_cards(a, b).id, cls.id);
                assert_eq!(HandClass::of_cards(b, a).id, cls.id);
            }
        }
    }

    #[test]
    fn pair_counts() {
        let p = blocker_pair_counts();
        let total: u64 = p.iter().map(|&x| x as u64).sum();
        assert_eq!(total, 1326 * 1225);
        // AA vs AA: only one way (two aces each, all four used).
        assert_eq!(p[0], 6);
        // AKs vs AKs: suits must differ -> 4 * 3.
        assert_eq!(p[169 + 1], 12);
        // Symmetry.
        for i in 0..NUM_CLASSES {
            for j in 0..NUM_CLASSES {
                assert_eq!(p[i * 169 + j], p[j * 169 + i]);
            }
        }
    }
}
