//! Shared, lazily built lookup data: the embedded equity table and blocker counts.

use poker_core::equity::EquityTable;
use poker_core::hands::{blocker_pair_counts, NUM_CLASSES};
use std::sync::OnceLock;

static EQUITY_BYTES: &[u8] = include_bytes!("../../../data/preflop_equity.bin");

pub fn equity() -> &'static EquityTable {
    static TABLE: OnceLock<EquityTable> = OnceLock::new();
    TABLE.get_or_init(|| EquityTable::from_bytes(EQUITY_BYTES).expect("embedded equity table"))
}

/// Non-conflicting combo-pair counts, row-major 169×169, as f32.
pub fn pair_weights() -> &'static [f32] {
    static W: OnceLock<Vec<f32>> = OnceLock::new();
    W.get_or_init(|| {
        blocker_pair_counts()
            .into_iter()
            .map(|x| x as f32)
            .collect()
    })
}

/// Total number of ordered (hero combo, villain combo) deals: 1326 × 1225.
pub const TOTAL_DEALS: f64 = 1_624_350.0;

/// Combo count per class (6 / 4 / 12).
pub fn class_combos() -> &'static [f32; NUM_CLASSES] {
    static C: OnceLock<[f32; NUM_CLASSES]> = OnceLock::new();
    C.get_or_init(|| {
        let mut out = [0f32; NUM_CLASSES];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = poker_core::HandClass::from_id(i).num_combos() as f32;
        }
        out
    })
}

/// Equity of each class against a random hand: a static strength order.
pub fn strength_vs_random() -> &'static [f32] {
    static S: OnceLock<Vec<f32>> = OnceLock::new();
    S.get_or_init(|| {
        let eq = equity();
        let w = pair_weights();
        (0..NUM_CLASSES)
            .map(|i| {
                let (mut num, mut den) = (0f64, 0f64);
                for j in 0..NUM_CLASSES {
                    num += (w[i * NUM_CLASSES + j] * eq.get(i, j)) as f64;
                    den += w[i * NUM_CLASSES + j] as f64;
                }
                (num / den) as f32
            })
            .collect()
    })
}
