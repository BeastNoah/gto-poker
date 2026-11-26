//! Hand evaluator for 5, 6 or 7 cards.
//!
//! Returns a `u32` where a larger value is a stronger hand. Layout:
//! `category << 20 | k1 << 16 | k2 << 12 | k3 << 8 | k4 << 4 | k5`, where the
//! kickers are ranks `0..13` in descending order of importance.
//!
//! The evaluator works on per-suit 13-bit rank masks, which keeps it branch-light
//! and fast enough for Monte Carlo equity work (tens of millions of hands/second/core).

use crate::card::Card;

pub const HIGH_CARD: u32 = 0;
pub const PAIR: u32 = 1;
pub const TWO_PAIR: u32 = 2;
pub const TRIPS: u32 = 3;
pub const STRAIGHT: u32 = 4;
pub const FLUSH: u32 = 5;
pub const FULL_HOUSE: u32 = 6;
pub const QUADS: u32 = 7;
pub const STRAIGHT_FLUSH: u32 = 8;

pub const CATEGORY_NAMES: [&str; 9] = [
    "High card",
    "Pair",
    "Two pair",
    "Three of a kind",
    "Straight",
    "Flush",
    "Full house",
    "Four of a kind",
    "Straight flush",
];

#[inline]
pub fn category(value: u32) -> u32 {
    value >> 20
}

/// Highest rank of a straight contained in `mask` (13-bit rank mask), if any.
#[inline]
fn straight_high(mask: u16) -> Option<u32> {
    // Bit 0 = ace playing low, bits 1..=13 = deuce..ace.
    let m = ((mask as u32) << 1) | ((mask as u32 >> 12) & 1);
    let s = m & (m >> 1) & (m >> 2) & (m >> 3) & (m >> 4);
    if s == 0 {
        None
    } else {
        // Lowest bit index k of the 5-run; high card bit = k + 4, rank = k + 3.
        let k = 31 - s.leading_zeros();
        Some(k + 3)
    }
}

/// Pack the `n` highest set ranks of `mask` into kicker slots starting at slot 0.
#[inline]
fn top_ranks(mut mask: u16, n: u32) -> u32 {
    let mut out = 0u32;
    for slot in 0..n {
        if mask == 0 {
            break;
        }
        let r = 15 - mask.leading_zeros();
        out |= r << (16 - 4 * slot);
        mask &= !(1 << r);
    }
    out
}

/// Evaluate 5–7 cards. Cards must be distinct.
#[inline]
pub fn evaluate(cards: &[Card]) -> u32 {
    let mut suit_masks = [0u16; 4];
    for &c in cards {
        suit_masks[(c & 3) as usize] |= 1 << (c >> 2);
    }

    // With at most 7 cards a flush excludes quads and full houses,
    // so only a straight flush can beat it.
    for &m in &suit_masks {
        if m.count_ones() >= 5 {
            if let Some(h) = straight_high(m) {
                return (STRAIGHT_FLUSH << 20) | (h << 16);
            }
            return (FLUSH << 20) | top_ranks(m, 5);
        }
    }

    let [a, b, c, d] = suit_masks;
    let any = a | b | c | d;
    // Ranks held at least twice / three times / four times.
    let two_plus = (a & b) | (a & c) | (a & d) | (b & c) | (b & d) | (c & d);
    let three_plus = (a & b & c) | (a & b & d) | (a & c & d) | (b & c & d);
    let quads = a & b & c & d;

    if quads != 0 {
        let q = 15 - quads.leading_zeros();
        let kick = top_ranks(any & !(1 << q), 1) >> 4;
        return (QUADS << 20) | (q << 16) | kick;
    }

    if three_plus != 0 {
        let t = 15 - three_plus.leading_zeros();
        let pairs = two_plus & !(1 << t);
        if pairs != 0 {
            let p = 15 - pairs.leading_zeros();
            return (FULL_HOUSE << 20) | (t << 16) | (p << 12);
        }
    }

    if let Some(h) = straight_high(any) {
        return (STRAIGHT << 20) | (h << 16);
    }

    if three_plus != 0 {
        let t = 15 - three_plus.leading_zeros();
        let kick = top_ranks(any & !(1 << t), 2) >> 4;
        return (TRIPS << 20) | (t << 16) | kick;
    }

    if two_plus != 0 {
        let p1 = 15 - two_plus.leading_zeros();
        let rest_pairs = two_plus & !(1 << p1);
        if rest_pairs != 0 {
            let p2 = 15 - rest_pairs.leading_zeros();
            let kick = top_ranks(any & !(1 << p1) & !(1 << p2), 1) >> 8;
            return (TWO_PAIR << 20) | (p1 << 16) | (p2 << 12) | kick;
        }
        let kick = top_ranks(any & !(1 << p1), 3) >> 4;
        return (PAIR << 20) | (p1 << 16) | kick;
    }

    (HIGH_CARD << 20) | top_ranks(any, 5)
}

/// Convenience for exactly seven cards held in an array.
#[inline]
pub fn evaluate7(cards: &[Card; 7]) -> u32 {
    evaluate(cards)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::parse_many;

    fn ev(s: &str) -> u32 {
        evaluate(&parse_many(s).unwrap())
    }

    #[test]
    fn categories() {
        assert_eq!(category(ev("AsKsQsJsTs")), STRAIGHT_FLUSH);
        assert_eq!(category(ev("5s4s3s2sAs")), STRAIGHT_FLUSH);
        assert_eq!(category(ev("AsAhAdAcKs")), QUADS);
        assert_eq!(category(ev("AsAhAdKcKs")), FULL_HOUSE);
        assert_eq!(category(ev("As9s7s4s2s")), FLUSH);
        assert_eq!(category(ev("5d4s3h2cAs")), STRAIGHT);
        assert_eq!(category(ev("7d7s7h2cAs")), TRIPS);
        assert_eq!(category(ev("7d7s2h2cAs")), TWO_PAIR);
        assert_eq!(category(ev("7d7s3h2cAs")), PAIR);
        assert_eq!(category(ev("Kd7s3h2cAs")), HIGH_CARD);
    }

    #[test]
    fn ordering() {
        // Wheel loses to six-high straight.
        assert!(ev("5d4s3h2cAs") < ev("6d5s4h3c2s"));
        // Two trips make a full house using the higher trips.
        assert_eq!(category(ev("7d7s7hKcKsKh2c")), FULL_HOUSE);
        assert!(ev("7d7s7hKcKsKh2c") > ev("QdQsQhJcJs2h3c"));
        // Three pairs: best two pairs plus best kicker.
        assert!(ev("AsAdKsKd2c2dQh") > ev("AsAdKsKd3c3dJh"));
        // Kickers matter.
        assert!(ev("AsAd9c7d5h") > ev("AhAc9d7c4h"));
        // Seven-card flush picks the top five suited cards.
        assert_eq!(ev("As9s7s4s2s3sKd"), ev("As9s7s4s3sKd2c"));
    }

    /// Exhaustive 5-card category counts (2,598,960 hands).
    #[test]
    fn five_card_counts() {
        let mut counts = [0u64; 9];
        let mut h = [0u8; 5];
        for a in 0..52u8 {
            h[0] = a;
            for b in a + 1..52 {
                h[1] = b;
                for c in b + 1..52 {
                    h[2] = c;
                    for d in c + 1..52 {
                        h[3] = d;
                        for e in d + 1..52 {
                            h[4] = e;
                            counts[category(evaluate(&h)) as usize] += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(
            counts,
            [1_302_540, 1_098_240, 123_552, 54_912, 10_200, 5_108, 3_744, 624, 40]
        );
    }

    /// Exhaustive 7-card category counts (133,784,560 hands). Run with
    /// `cargo test --release -p poker-core -- --ignored`.
    #[test]
    #[ignore]
    fn seven_card_counts() {
        let mut counts = [0u64; 9];
        let mut h = [0u8; 7];
        for a in 0..52u8 {
            h[0] = a;
            for b in a + 1..52 {
                h[1] = b;
                for c in b + 1..52 {
                    h[2] = c;
                    for d in c + 1..52 {
                        h[3] = d;
                        for e in d + 1..52 {
                            h[4] = e;
                            for f in e + 1..52 {
                                h[5] = f;
                                for g in f + 1..52 {
                                    h[6] = g;
                                    counts[category(evaluate(&h)) as usize] += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(
            counts,
            [
                23_294_460, 58_627_800, 31_433_400, 6_461_620, 6_180_020, 4_047_644, 3_473_184,
                224_848, 41_584
            ]
        );
    }
}
