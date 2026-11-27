//! The 1,326 two-card combos, indexed densely.
//!
//! `index(a, b)` for distinct cards `a`, `b`: with `hi > lo`, `hi * (hi - 1) / 2 + lo`.
//! That puts every combo in `0..1326`.

use crate::card::{self, Card};
use crate::hands::HandClass;
use std::sync::OnceLock;

pub const NUM_COMBOS: usize = 1326;

/// Dense index of the combo made of two distinct cards (order does not matter).
#[inline]
pub fn index(a: Card, b: Card) -> usize {
    debug_assert!(a != b);
    let (hi, lo) = if a > b { (a, b) } else { (b, a) };
    (hi as usize) * (hi as usize - 1) / 2 + lo as usize
}

/// The two cards of combo `idx`, higher card first.
pub fn cards(idx: usize) -> (Card, Card) {
    table().cards[idx]
}

/// Bit mask (bit = card) of combo `idx`.
#[inline]
pub fn mask(idx: usize) -> u64 {
    let (a, b) = cards(idx);
    (1u64 << a) | (1u64 << b)
}

/// Hand class (0..169) of combo `idx`.
pub fn class_of(idx: usize) -> usize {
    table().class[idx] as usize
}

/// `pair_index()[a][b]` = combo index of cards `a`, `b`; `u16::MAX` when `a == b`.
pub fn pair_index() -> &'static [[u16; 52]; 52] {
    &table().pair
}

pub fn to_string(idx: usize) -> String {
    let (a, b) = cards(idx);
    format!("{}{}", card::to_string(a), card::to_string(b))
}

struct Table {
    cards: Vec<(Card, Card)>,
    class: Vec<u8>,
    pair: [[u16; 52]; 52],
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let mut cards = vec![(0u8, 0u8); NUM_COMBOS];
        let mut class = vec![0u8; NUM_COMBOS];
        let mut pair = [[u16::MAX; 52]; 52];
        for hi in 1..52u8 {
            for lo in 0..hi {
                let i = index(hi, lo);
                cards[i] = (hi, lo);
                class[i] = HandClass::of_cards(hi, lo).id as u8;
                pair[hi as usize][lo as usize] = i as u16;
                pair[lo as usize][hi as usize] = i as u16;
            }
        }
        Table { cards, class, pair }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dense_and_invertible() {
        let mut seen = vec![false; NUM_COMBOS];
        for a in 0..52u8 {
            for b in 0..52u8 {
                if a == b {
                    continue;
                }
                let i = index(a, b);
                assert!(i < NUM_COMBOS);
                seen[i] = true;
                let (x, y) = cards(i);
                assert_eq!((x.max(y), x.min(y)), (a.max(b), a.min(b)));
                assert_eq!(pair_index()[a as usize][b as usize] as usize, i);
            }
        }
        assert!(seen.iter().all(|&s| s));
    }
}
