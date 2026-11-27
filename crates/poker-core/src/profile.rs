//! Player profiles: systematic ways real opponents deviate from equilibrium.
//!
//! A profile turns a baseline strategy (normally the solver's equilibrium) into the
//! strategy of a player with that tendency. It works per hand, using where the hand
//! sits by strength (0 = weakest, 1 = strongest) in three groups: the whole range
//! at the node, the part of it that continues (doesn't fold), and the part that
//! bets or raises. "Fold more" trims the weak end of what would continue; "bluff
//! less" trims the weak end of what would bet. The solvers then lock that
//! player's strategy and re-solve for the hero, which gives the hero's best
//! adjustment to the tendency.
//!
//! `intensity` (0..1) scales every shift: 0 is the baseline, 1 the full tendency.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    #[default]
    Balanced,
    CallingStation,
    Nit,
    Maniac,
    Polarized,
    Honest,
}

impl Profile {
    pub const ALL: [Profile; 6] = [
        Profile::Balanced,
        Profile::CallingStation,
        Profile::Nit,
        Profile::Maniac,
        Profile::Polarized,
        Profile::Honest,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tendency {
    pub profile: Profile,
    #[serde(default = "full")]
    pub intensity: f32,
}

fn full() -> f32 {
    0.7
}

impl Default for Tendency {
    fn default() -> Self {
        Self {
            profile: Profile::Balanced,
            intensity: full(),
        }
    }
}

impl Tendency {
    pub fn is_balanced(&self) -> bool {
        self.profile == Profile::Balanced || self.intensity <= 0.0
    }
}

/// What an action does, independent of any tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Fold,
    Check,
    Call,
    /// A bet or raise that is not all-in. Sizes are assumed to be listed smallest first.
    Bet,
    AllIn,
}

/// Strength percentile of each hand within the range, weighted by `weight`.
/// Ties share the midpoint of their block.
pub fn percentiles(weight: &[f32], strength: &[f32]) -> Vec<f32> {
    let n = weight.len();
    let mut idx: Vec<usize> = (0..n).collect();
    idx.sort_by(|&a, &b| strength[a].partial_cmp(&strength[b]).unwrap_or(std::cmp::Ordering::Equal));
    let total: f64 = weight.iter().map(|&w| w.max(0.0) as f64).sum();
    let mut q = vec![0.5f32; n];
    if total <= 0.0 {
        for (rank, &i) in idx.iter().enumerate() {
            q[i] = (rank as f32 + 0.5) / n.max(1) as f32;
        }
        return q;
    }
    let mut below = 0f64;
    let mut k = 0;
    while k < n {
        let mut j = k;
        let mut block = 0f64;
        while j < n && strength[idx[j]] == strength[idx[k]] {
            block += weight[idx[j]].max(0.0) as f64;
            j += 1;
        }
        let mid = ((below + block / 2.0) / total) as f32;
        for &i in &idx[k..j] {
            q[i] = mid;
        }
        below += block;
        k = j;
    }
    q
}

struct Slots {
    fold: Option<usize>,
    passive: Option<usize>,
    aggr: Vec<usize>,
}

impl Slots {
    fn new(moves: &[Move]) -> Self {
        let mut s = Slots {
            fold: None,
            passive: None,
            aggr: Vec::new(),
        };
        for (a, m) in moves.iter().enumerate() {
            match m {
                Move::Fold => s.fold = Some(a),
                Move::Check | Move::Call => s.passive = s.passive.or(Some(a)),
                Move::Bet | Move::AllIn => s.aggr.push(a),
            }
        }
        s
    }

    /// The largest non-all-in bet, or the all-in when there is no other.
    fn largest(&self, moves: &[Move]) -> Option<usize> {
        self.aggr
            .iter()
            .rev()
            .find(|&&a| moves[a] == Move::Bet)
            .or(self.aggr.last())
            .copied()
    }
}

/// A hand's strength percentile in the whole range, among continuing hands and
/// among betting hands.
#[derive(Clone, Copy, Debug)]
pub struct Rank {
    pub all: f32,
    pub cont: f32,
    pub aggr: f32,
}

impl Rank {
    pub fn uniform(q: f32) -> Self {
        Self { all: q, cont: q, aggr: q }
    }
}

/// Move `frac` of the mass of every action in `from` into `to`, split by `to_weights`.
fn shift(p: &mut [f32], from: &[usize], to: &[(usize, f32)], frac: f32) {
    let frac = frac.clamp(0.0, 1.0);
    let wsum: f32 = to.iter().map(|t| t.1).sum();
    if to.is_empty() || wsum <= 0.0 || frac <= 0.0 {
        return;
    }
    let mut moved = 0f32;
    for &a in from {
        if to.iter().any(|t| t.0 == a) {
            continue;
        }
        let m = p[a] * frac;
        p[a] -= m;
        moved += m;
    }
    for &(a, w) in to {
        p[a] += moved * w / wsum;
    }
}

/// Weights for spreading mass over bets: bigger sizes get more.
fn favor_big(aggr: &[usize]) -> Vec<(usize, f32)> {
    aggr.iter().enumerate().map(|(k, &a)| (a, (k + 1) as f32)).collect()
}

fn one(a: Option<usize>) -> Vec<(usize, f32)> {
    a.map(|a| vec![(a, 1.0)]).unwrap_or_default()
}

/// Transform one hand's action distribution `p`.
pub fn transform_hand(t: Tendency, moves: &[Move], p: &mut [f32], rank: Rank) {
    let q = rank.all;
    if t.is_balanced() {
        return;
    }
    let k = t.intensity.clamp(0.0, 1.0);
    let s = Slots::new(moves);
    let facing = s.fold.is_some();
    let passive: Vec<usize> = s.passive.into_iter().collect();
    let fold: Vec<usize> = s.fold.into_iter().collect();
    // Where a hand that gives up on aggression goes: check/call, else fold.
    let retreat = if s.passive.is_some() { one(s.passive) } else { one(s.fold) };
    match t.profile {
        Profile::Balanced => {}
        Profile::CallingStation => {
            if facing {
                shift(p, &fold, &one(s.passive), k * (0.5 + 0.4 * q));
                if rank.aggr < 0.8 {
                    shift(p, &s.aggr, &one(s.passive), 0.7 * k);
                }
            } else {
                let f = if rank.aggr < 0.7 { 0.7 } else { 0.3 };
                shift(p, &s.aggr, &one(s.passive), f * k);
            }
        }
        Profile::Nit => {
            if facing {
                let cont: Vec<usize> = passive.iter().chain(&s.aggr).copied().collect();
                shift(p, &cont, &one(s.fold), k * (1.0 - rank.cont / 0.6).clamp(0.0, 1.0));
                if rank.aggr < 0.7 {
                    shift(p, &s.aggr, &retreat, 0.5 * k);
                }
            } else {
                let f = if rank.aggr < 0.5 { 0.9 } else { 0.2 };
                shift(p, &s.aggr, &retreat, f * k);
            }
        }
        Profile::Maniac => {
            let big = favor_big(&s.aggr);
            if facing {
                if let Some(f) = s.fold {
                    let mass = p[f];
                    if s.aggr.is_empty() {
                        shift(p, &fold, &one(s.passive), 0.7 * k);
                    } else {
                        // Split the fold mass: most into raises, some into calls.
                        let to_aggr = mass * 0.45 * k;
                        let to_call = if s.passive.is_some() { mass * 0.25 * k } else { 0.0 };
                        p[f] -= to_aggr + to_call;
                        let wsum: f32 = big.iter().map(|b| b.1).sum();
                        for &(a, w) in &big {
                            p[a] += to_aggr * w / wsum;
                        }
                        if let Some(c) = s.passive {
                            p[c] += to_call;
                        }
                    }
                }
                shift(p, &passive, &big, 0.5 * k);
            } else {
                shift(p, &passive, &big, 0.75 * k);
            }
        }
        Profile::Polarized => {
            if let Some(big) = s.largest(moves) {
                let polar = !(0.25..0.8).contains(&q);
                if polar {
                    let others: Vec<usize> = passive
                        .iter()
                        .chain(s.aggr.iter().filter(|&&a| a != big))
                        .copied()
                        .collect();
                    shift(p, &others, &[(big, 1.0)], 0.85 * k);
                    if facing && q <= 0.15 {
                        shift(p, &fold, &[(big, 1.0)], 0.3 * k);
                    }
                } else {
                    shift(p, &s.aggr, &retreat, 0.85 * k);
                }
            }
        }
        Profile::Honest => {
            if q < 0.55 {
                shift(p, &s.aggr, &retreat, 0.9 * k);
            }
            if facing && rank.cont < 0.3 {
                shift(p, &passive, &one(s.fold), 0.4 * k);
            }
        }
    }
    // Guard against rounding drift.
    let sum: f32 = p.iter().map(|x| x.max(0.0)).sum();
    if sum > 0.0 {
        for x in p.iter_mut() {
            *x = x.max(0.0) / sum;
        }
    }
}

/// Apply a tendency to a whole node. `strategy[a * n + i]` is the probability that
/// hand `i` takes action `a`; `weight[i]` how much of hand `i` reaches the node;
/// `strength[i]` any monotone measure of hand strength.
pub fn apply(t: Tendency, moves: &[Move], strategy: &mut [f32], weight: &[f32], strength: &[f32]) {
    if t.is_balanced() {
        return;
    }
    let n = weight.len();
    let na = moves.len();
    assert_eq!(strategy.len(), na * n);
    let fold = moves.iter().position(|&m| m == Move::Fold);
    let aggr: Vec<usize> = (0..na).filter(|&a| matches!(moves[a], Move::Bet | Move::AllIn)).collect();
    let cont_w: Vec<f32> = (0..n)
        .map(|i| weight[i] * (1.0 - fold.map_or(0.0, |f| strategy[f * n + i])))
        .collect();
    let aggr_w: Vec<f32> = (0..n)
        .map(|i| weight[i] * aggr.iter().map(|&a| strategy[a * n + i]).sum::<f32>())
        .collect();
    let q_all = percentiles(weight, strength);
    let q_cont = percentiles(&cont_w, strength);
    let q_aggr = percentiles(&aggr_w, strength);
    let mut p = vec![0f32; na];
    for i in 0..n {
        for a in 0..na {
            p[a] = strategy[a * n + i];
        }
        let rank = Rank {
            all: q_all[i],
            cont: q_cont[i],
            aggr: q_aggr[i],
        };
        transform_hand(t, moves, &mut p, rank);
        for a in 0..na {
            strategy[a * n + i] = p[a];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tend(profile: Profile) -> Tendency {
        Tendency {
            profile,
            intensity: 1.0,
        }
    }

    const FACING: [Move; 3] = [Move::Fold, Move::Call, Move::Bet];
    const OPEN: [Move; 3] = [Move::Check, Move::Bet, Move::AllIn];

    fn after(profile: Profile, moves: &[Move], p: &[f32], q: f32) -> Vec<f32> {
        let mut v = p.to_vec();
        transform_hand(tend(profile), moves, &mut v, Rank::uniform(q));
        assert!((v.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        assert!(v.iter().all(|&x| x >= 0.0));
        v
    }

    #[test]
    fn calling_station_calls_more() {
        let v = after(Profile::CallingStation, &FACING, &[0.6, 0.3, 0.1], 0.3);
        assert!(v[1] > 0.6 && v[0] < 0.3 && v[2] < 0.1);
    }

    #[test]
    fn nit_folds_weak_hands_and_keeps_strong_ones() {
        let weak = after(Profile::Nit, &FACING, &[0.2, 0.6, 0.2], 0.1);
        assert!(weak[0] > 0.8);
        let strong = after(Profile::Nit, &FACING, &[0.0, 0.5, 0.5], 0.95);
        assert!(strong[0] < 1e-6 && strong[2] > 0.49);
    }

    #[test]
    fn maniac_bets_more() {
        let v = after(Profile::Maniac, &OPEN, &[0.8, 0.15, 0.05], 0.4);
        assert!(v[0] < 0.3 && v[2] > v[1] * 0.5);
    }

    #[test]
    fn polarized_bets_ends_checks_middle() {
        let air = after(Profile::Polarized, &OPEN, &[0.7, 0.3, 0.0], 0.1);
        assert!(air[1] > 0.8);
        let mid = after(Profile::Polarized, &OPEN, &[0.4, 0.6, 0.0], 0.5);
        assert!(mid[0] > 0.85);
    }

    #[test]
    fn honest_stops_bluffing() {
        let v = after(Profile::Honest, &OPEN, &[0.5, 0.5, 0.0], 0.1);
        assert!(v[0] > 0.9);
    }

    #[test]
    fn percentiles_are_weighted() {
        let q = percentiles(&[1.0, 1.0, 2.0], &[3.0, 1.0, 2.0]);
        assert!((q[1] - 0.125).abs() < 1e-6);
        assert!((q[2] - 0.5).abs() < 1e-6);
        assert!((q[0] - 0.875).abs() < 1e-6);
    }
}
