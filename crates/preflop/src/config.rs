//! Table configuration: seats, positions, stack depth and the bet-size menu.

use serde::{Deserialize, Serialize};

pub const MAX_SEATS: usize = 8;

/// Stack depths offered in the UI (big blinds).
pub const STACK_DEPTHS: [f32; 9] = [10.0, 20.0, 40.0, 60.0, 80.0, 100.0, 150.0, 200.0, 500.0];

/// Table sizes offered in the UI.
pub const TABLE_SIZES: [usize; 3] = [2, 6, 8];

/// Everything that defines a preflop game. All amounts are in big blinds.
///
/// Seats are numbered in preflop acting order: seat 0 acts first
/// (UTG at a full table, the small blind/button heads-up) and the last seat is
/// the big blind.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct TableConfig {
    /// 2 (heads-up), 6 or 8.
    pub seats: usize,
    /// Effective stack for every player, including blinds.
    pub stack: f32,
    pub small_blind: f32,
    pub big_blind: f32,
    /// Ante per player. Antes are dead money.
    pub ante: f32,
    /// Raise-to for a first-in raise (bb).
    pub open_size: f32,
    /// Raise-to when the small blind opens at a full table (bb).
    pub sb_open_size: f32,
    /// May the small blind complete when folded to? (Other seats never open-limp.)
    pub sb_limp: bool,
    /// Big blind's raise-to after a small-blind limp (bb).
    pub iso_size: f32,
    /// 3-bet as a multiple of the open, in position / out of position. 0 = all-in only.
    pub threebet_ip: f32,
    pub threebet_oop: f32,
    /// Added to the 3-bet multiple for every player who called the open (squeezes).
    pub squeeze_extra: f32,
    /// 4-bet and 5-bet as multiples of the bet faced. 0 = all-in only.
    pub fourbet: f32,
    pub fivebet: f32,
    /// All-in is offered alongside sized raises from this raise level on
    /// (0 = open, 1 = 3-bet, 2 = 4-bet, …). Levels without a size are all-in only.
    pub allin_from_level: u8,
    /// A raise committing at least this share of the stack becomes all-in.
    pub allin_threshold: f32,
    /// Share of raw equity realized after the flop at high stack-to-pot ratios.
    /// Realization moves toward 100% as the stack-to-pot ratio falls.
    pub realization_ip: f32,
    pub realization_oop: f32,
}

impl Default for TableConfig {
    fn default() -> Self {
        Self::for_depth(6, 100.0)
    }
}

impl TableConfig {
    /// Sensible default sizes for a table size and stack depth.
    pub fn for_depth(seats: usize, stack: f32) -> Self {
        let base = Self {
            seats,
            stack,
            small_blind: 0.5,
            big_blind: 1.0,
            ante: 0.0,
            open_size: 2.5,
            sb_open_size: 3.0,
            sb_limp: true,
            iso_size: 4.0,
            threebet_ip: 3.0,
            threebet_oop: 4.0,
            squeeze_extra: 1.0,
            fourbet: 2.2,
            fivebet: 0.0,
            allin_from_level: 2,
            allin_threshold: 0.4,
            realization_ip: 1.0,
            realization_oop: 0.82,
        };
        if stack <= 15.0 {
            Self {
                open_size: 2.0,
                sb_open_size: 2.0,
                iso_size: 3.0,
                threebet_ip: 0.0,
                threebet_oop: 0.0,
                fourbet: 0.0,
                allin_from_level: 0,
                ..base
            }
        } else if stack <= 30.0 {
            Self {
                open_size: 2.0,
                sb_open_size: 2.5,
                iso_size: 3.5,
                threebet_ip: 0.0,
                threebet_oop: 0.0,
                fourbet: 0.0,
                allin_from_level: 0,
                ..base
            }
        } else if stack <= 50.0 {
            Self {
                open_size: 2.2,
                sb_open_size: 2.5,
                iso_size: 3.5,
                threebet_ip: 3.0,
                threebet_oop: 3.5,
                fourbet: 0.0,
                allin_from_level: 1,
                ..base
            }
        } else if stack <= 70.0 {
            Self {
                open_size: 2.3,
                sb_open_size: 2.8,
                iso_size: 3.5,
                threebet_oop: 3.75,
                ..base
            }
        } else if stack <= 120.0 {
            base
        } else if stack <= 175.0 {
            Self {
                threebet_ip: 3.25,
                threebet_oop: 4.25,
                fourbet: 2.3,
                allin_from_level: 3,
                ..base
            }
        } else if stack <= 300.0 {
            Self {
                threebet_ip: 3.25,
                threebet_oop: 4.25,
                fourbet: 2.3,
                fivebet: 2.2,
                allin_from_level: 3,
                ..base
            }
        } else {
            Self {
                threebet_ip: 3.5,
                threebet_oop: 4.5,
                fourbet: 2.4,
                fivebet: 2.3,
                allin_from_level: 4,
                ..base
            }
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if !matches!(self.seats, 2..=MAX_SEATS) {
            return Err(format!("seats must be between 2 and {MAX_SEATS}"));
        }
        let ok = |x: f32| x.is_finite() && x >= 0.0;
        if !(ok(self.stack) && self.stack >= 2.0 && self.stack <= 1000.0) {
            return Err("stack must be between 2 and 1000 bb".into());
        }
        if !(ok(self.small_blind)
            && ok(self.big_blind)
            && self.big_blind > 0.0
            && self.small_blind <= self.big_blind)
        {
            return Err("blinds must be positive with the small blind ≤ the big blind".into());
        }
        if !ok(self.ante) {
            return Err("ante must be ≥ 0".into());
        }
        for (name, x) in [
            ("open size", self.open_size),
            ("small-blind open size", self.sb_open_size),
            ("raise vs limp", self.iso_size),
        ] {
            if !(ok(x) && x > self.big_blind) {
                return Err(format!("{name} must be bigger than the big blind"));
            }
        }
        for (name, x) in [
            ("3-bet in position", self.threebet_ip),
            ("3-bet out of position", self.threebet_oop),
            ("4-bet", self.fourbet),
            ("5-bet", self.fivebet),
        ] {
            if !(ok(x) && (x == 0.0 || x > 1.0)) {
                return Err(format!(
                    "{name} must be 0 (all-in only) or a multiple above 1"
                ));
            }
        }
        if !ok(self.squeeze_extra) {
            return Err("squeeze extra must be ≥ 0".into());
        }
        if !(0.05..=1.0).contains(&self.allin_threshold) {
            return Err("all-in threshold must be between 0.05 and 1".into());
        }
        for r in [self.realization_ip, self.realization_oop] {
            if !(ok(r) && r > 0.0 && r <= 2.0) {
                return Err("equity realization must be between 0 and 2".into());
            }
        }
        Ok(())
    }

    pub fn sb_seat(&self) -> usize {
        if self.seats == 2 {
            0
        } else {
            self.seats - 2
        }
    }

    pub fn bb_seat(&self) -> usize {
        self.seats - 1
    }

    /// Dead money from antes.
    pub fn dead_money(&self) -> f32 {
        self.ante * self.seats as f32
    }

    /// Order of acting after the flop (higher acts later = in position).
    pub fn postflop_rank(&self, seat: usize) -> usize {
        if self.seats == 2 {
            // Heads-up the small blind is the button and acts last postflop.
            if seat == 0 {
                1
            } else {
                0
            }
        } else if seat == self.sb_seat() {
            0
        } else if seat == self.bb_seat() {
            1
        } else {
            seat + 2
        }
    }

    pub fn position_names(&self) -> Vec<String> {
        let names: &[&str] = match self.seats {
            2 => &["SB", "BB"],
            3 => &["BTN", "SB", "BB"],
            4 => &["CO", "BTN", "SB", "BB"],
            5 => &["HJ", "CO", "BTN", "SB", "BB"],
            6 => &["UTG", "HJ", "CO", "BTN", "SB", "BB"],
            7 => &["UTG", "LJ", "HJ", "CO", "BTN", "SB", "BB"],
            _ => &["UTG", "UTG+1", "LJ", "HJ", "CO", "BTN", "SB", "BB"],
        };
        names.iter().map(|s| s.to_string()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_validate_for_every_offered_depth() {
        for &seats in &TABLE_SIZES {
            for &d in &STACK_DEPTHS {
                TableConfig::for_depth(seats, d).validate().unwrap();
            }
        }
    }

    #[test]
    fn positions_and_order() {
        let c = TableConfig::for_depth(6, 100.0);
        assert_eq!(c.position_names(), ["UTG", "HJ", "CO", "BTN", "SB", "BB"]);
        // BTN is last postflop, SB first.
        let ranks: Vec<_> = (0..6).map(|s| c.postflop_rank(s)).collect();
        assert_eq!(ranks.iter().max(), Some(&c.postflop_rank(3)));
        assert_eq!(c.postflop_rank(4), 0);
        let hu = TableConfig::for_depth(2, 100.0);
        assert!(hu.postflop_rank(0) > hu.postflop_rank(1));
    }
}
