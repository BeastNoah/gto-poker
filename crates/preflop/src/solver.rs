//! Discounted CFR (Brown & Sandholm, 2019) for the full-table preflop game.
//!
//! * Information sets are `(decision node, hand class)`; every traversal updates
//!   all 169 classes of one player at once (vector CFR), alternating players.
//! * Each player's range is carried as a 169-vector of reach probabilities.
//! * In a pot between two players, payoffs use 169×169 matrices pre-multiplied by
//!   the non-overlapping combo-pair weights, so card removal between those two
//!   players is exact. Players who folded are weighted by their total range mass.
//! * Matrix products skip hands with zero reach, so narrow ranges deep in the
//!   tree are cheap.

use crate::config::{TableConfig, MAX_SEATS};
use crate::data::{equity, pair_weights};
use crate::tree::{Terminal, Tree, MAX_ACTIONS};
use poker_core::NUM_CLASSES as H;

pub type Row = [f32; H];
pub type Reach = [Row; MAX_SEATS];

const ALPHA: f64 = 1.5;
const BETA: f64 = 0.0;
const GAMMA: f64 = 2.0;
const TOTAL_COMBOS: f32 = 1326.0;
/// During training, opponents take every action with at least this probability
/// (spread evenly). Without it, a line nobody currently takes stops being
/// explored, the responses there freeze, and a frozen response can make the line
/// look bad forever (a non-credible threat). Reported strategies are unperturbed.
const EXPLORE: f32 = 0.002;
/// During training, terminal payoffs skip hands whose reach is below this share of
/// the range's largest reach. On lines that are really played this drops only
/// exploration noise; on lines reached only by exploration nothing is dropped.
const SKIP_BELOW: f32 = 1e-3;

struct Matrices {
    combos: Row,
    /// Pair weights normalized so each row sums to the class's combo count.
    /// Symmetric, so it is its own transpose.
    w: Vec<f32>,
    /// Transposed `w × all-in equity`: `[villain * H + hero]`.
    allin_t: Vec<f32>,
    /// Per realization pair: transposed `w × postflop share` for hero in position
    /// (`[0]`) and out of position (`[1]`).
    flop_t: Vec<[Vec<f32>; 2]>,
}

impl Matrices {
    fn new(tree: &Tree) -> Self {
        let eq = equity();
        let w: Vec<f32> = pair_weights().iter().map(|&x| x / 1225.0).collect();
        let mut combos = [0f32; H];
        for (i, c) in combos.iter_mut().enumerate() {
            *c = poker_core::HandClass::from_id(i).num_combos() as f32;
        }
        let mut allin_t = vec![0f32; H * H];
        for i in 0..H {
            for j in 0..H {
                allin_t[j * H + i] = w[i * H + j] * eq.get(i, j);
            }
        }
        let flop_t = tree
            .realization
            .iter()
            .map(|&(r_ip, r_oop)| {
                let mut ip = vec![0f32; H * H];
                let mut oop = vec![0f32; H * H];
                for i in 0..H {
                    for j in 0..H {
                        let e = eq.get(i, j);
                        let wij = w[i * H + j];
                        // Hero's share of the pot, normalized so both shares sum to 1.
                        ip[j * H + i] = wij * e * r_ip / (e * r_ip + (1.0 - e) * r_oop);
                        oop[j * H + i] = wij * e * r_oop / (e * r_oop + (1.0 - e) * r_ip);
                    }
                }
                [ip, oop]
            })
            .collect();
        Self {
            combos,
            w,
            allin_t,
            flop_t,
        }
    }

    #[inline]
    fn mass(&self, r: &Row) -> f32 {
        dot(&self.combos, r) / TOTAL_COMBOS
    }
}

/// Dot product with eight independent accumulators so it vectorizes.
#[inline]
fn dot(a: &Row, b: &Row) -> f32 {
    let mut acc = [0f32; 8];
    let (ah, at) = a.split_at(H - H % 8);
    let (bh, bt) = b.split_at(H - H % 8);
    for (x, y) in ah.chunks_exact(8).zip(bh.chunks_exact(8)) {
        for l in 0..8 {
            acc[l] += x[l] * y[l];
        }
    }
    let mut s: f32 = acc.iter().sum();
    for (x, y) in at.iter().zip(bt) {
        s += x * y;
    }
    s
}

/// `out[i] = Σ_j m_t[j][i] · r[j]`, skipping zero entries of `r`.
#[inline]
fn matvec_t(m_t: &[f32], r: &Row, out: &mut Row) {
    *out = [0f32; H];
    for j in 0..H {
        let rj = r[j];
        if rj == 0.0 {
            continue;
        }
        let col: &Row = m_t[j * H..(j + 1) * H].try_into().unwrap();
        for (o, c) in out.iter_mut().zip(col) {
            *o += rj * c;
        }
    }
}

/// Two products with the same vector in one pass. Entries of `r` at or below
/// `rel × max(r)` are skipped (`rel = 0` is exact).
#[inline]
fn matvec2_t(a_t: &[f32], b_t: &[f32], r: &Row, rel: f32, out_a: &mut Row, out_b: &mut Row) {
    *out_a = [0f32; H];
    *out_b = [0f32; H];
    let cut = if rel > 0.0 {
        r.iter().cloned().fold(0.0, f32::max) * rel
    } else {
        0.0
    };
    for j in 0..H {
        let rj = r[j];
        if rj <= cut {
            continue;
        }
        let ca: &Row = a_t[j * H..(j + 1) * H].try_into().unwrap();
        let cb: &Row = b_t[j * H..(j + 1) * H].try_into().unwrap();
        for (o, c) in out_a.iter_mut().zip(ca) {
            *o += rj * c;
        }
        for (o, c) in out_b.iter_mut().zip(cb) {
            *o += rj * c;
        }
    }
}

/// Turn `na` rows of per-class weights into a strategy (columns sum to 1);
/// `positive` clips negatives first (regret matching). Uniform where all are zero.
#[inline]
fn normalize_rows(src: &[f32], na: usize, positive: bool, out: &mut [f32]) {
    let mut total = [0f32; H];
    for a in 0..na {
        let row: &Row = src[a * H..(a + 1) * H].try_into().unwrap();
        for (t, &x) in total.iter_mut().zip(row) {
            *t += if positive { x.max(0.0) } else { x };
        }
    }
    let uniform = 1.0 / na as f32;
    let mut inv = [0f32; H];
    for (v, &t) in inv.iter_mut().zip(&total) {
        *v = if t > 0.0 { 1.0 / t } else { 0.0 };
    }
    for a in 0..na {
        let row: &Row = src[a * H..(a + 1) * H].try_into().unwrap();
        let o: &mut Row = (&mut out[a * H..(a + 1) * H]).try_into().unwrap();
        for i in 0..H {
            let x = if positive { row[i].max(0.0) } else { row[i] };
            o[i] = if total[i] > 0.0 { x * inv[i] } else { uniform };
        }
    }
}

struct Discount {
    pos: f32,
    neg: f32,
    strat: f32,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Exploitability {
    /// Average gain a best-responding player could make, in milli-big-blinds per hand.
    pub mbb_per_hand: f64,
    /// The same as a percentage of the starting pot (blinds + antes).
    pub pct_pot: f64,
    /// Each seat's best-response gain (bb/hand).
    pub gains: Vec<f64>,
    /// Each seat's value under the current strategies (bb/hand).
    pub values: Vec<f64>,
}

#[derive(PartialEq)]
enum Mode {
    BestResponse,
    Average,
}

pub struct Solver {
    pub config: TableConfig,
    pub tree: Tree,
    mats: Matrices,
    regrets: Vec<f32>,
    strat_sum: Vec<f32>,
    pub iteration: u32,
}

impl Solver {
    pub fn new(config: TableConfig) -> Result<Self, String> {
        let tree = Tree::build(&config)?;
        let mats = Matrices::new(&tree);
        let n = tree.storage;
        Ok(Self {
            config,
            tree,
            mats,
            regrets: vec![0.0; n],
            strat_sum: vec![0.0; n],
            iteration: 0,
        })
    }

    pub fn seats(&self) -> usize {
        self.tree.seats
    }

    pub fn combos(&self) -> &Row {
        &self.mats.combos
    }

    pub fn mass(&self, r: &Row) -> f32 {
        self.mats.mass(r)
    }

    pub fn full_reach() -> (Reach, [f32; MAX_SEATS]) {
        ([[1f32; H]; MAX_SEATS], [1f32; MAX_SEATS])
    }

    /// Run `iters` more DCFR iterations.
    pub fn run(&mut self, iters: u32) {
        let (mut reach, mass) = Self::full_reach();
        for _ in 0..iters {
            self.iteration += 1;
            let t = self.iteration as f64;
            let tp = t - 1.0;
            let a = tp.powf(ALPHA);
            let b = tp.powf(BETA);
            let disc = Discount {
                pos: (a / (a + 1.0)) as f32,
                neg: (b / (b + 1.0)) as f32,
                strat: (tp / t).powf(GAMMA) as f32,
            };
            for hero in 0..self.seats() {
                self.cfr(0, hero, &mut reach, &mass, &disc);
            }
        }
    }

    fn current_strategy(&self, node: usize, out: &mut [f32]) {
        let n = &self.tree.nodes[node];
        let na = n.actions.len();
        normalize_rows(&self.regrets[n.offset..n.offset + na * H], na, true, out);
    }

    /// Average strategy at `node` into `out[a * H + i]`.
    pub fn average_strategy(&self, node: usize, out: &mut [f32]) {
        let n = &self.tree.nodes[node];
        let na = n.actions.len();
        normalize_rows(&self.strat_sum[n.offset..n.offset + na * H], na, false, out);
    }

    /// Product of the opponents' range masses, optionally leaving one out.
    #[inline]
    fn others(&self, hero: usize, mass: &[f32; MAX_SEATS], skip: Option<usize>) -> f32 {
        let mut f = 1f32;
        for o in 0..self.seats() {
            if o != hero && Some(o) != skip {
                f *= mass[o];
            }
        }
        f
    }

    /// Normalizer that turns counterfactual values into per-hand EVs.
    pub fn ev_norm(&self, hero: usize, reach: &Reach, mass: &[f32; MAX_SEATS]) -> Row {
        let mut out = [0f32; H];
        if self.seats() == 2 {
            matvec_t(&self.mats.w, &reach[1 - hero], &mut out);
        } else {
            let f = self.others(hero, mass, None);
            for i in 0..H {
                out[i] = self.mats.combos[i] * f;
            }
        }
        out
    }

    fn terminal_value(
        &self,
        node: usize,
        hero: usize,
        reach: &Reach,
        mass: &[f32; MAX_SEATS],
        rel: f32,
    ) -> Row {
        let n = &self.tree.nodes[node];
        let c = n.contrib[hero];
        let pot = n.pot;
        let mut out = [0f32; H];
        let flat = |u: f32, f: f32, out: &mut Row| {
            for i in 0..H {
                out[i] = u * f * self.mats.combos[i];
            }
        };
        match n.terminal.expect("terminal") {
            Terminal::Uncontested { winner } => {
                let u = if winner as usize == hero { pot - c } else { -c };
                if self.seats() == 2 {
                    matvec_t(&self.mats.w, &reach[1 - hero], &mut out);
                    for x in out.iter_mut() {
                        *x *= u;
                    }
                } else {
                    flat(u, self.others(hero, mass, None), &mut out);
                }
            }
            t @ (Terminal::Showdown { .. } | Terminal::Flop { .. }) => {
                let (a, b) = match t {
                    Terminal::Showdown { a, b } => (a as usize, b as usize),
                    Terminal::Flop { ip, oop, .. } => (ip as usize, oop as usize),
                    _ => unreachable!(),
                };
                if hero != a && hero != b {
                    flat(-c, self.others(hero, mass, None), &mut out);
                } else {
                    let v = if hero == a { b } else { a };
                    let f = self.others(hero, mass, Some(v));
                    if f == 0.0 {
                        return out;
                    }
                    let share = match t {
                        Terminal::Flop { ip, share, .. } => {
                            &self.mats.flop_t[share as usize]
                                [if hero == ip as usize { 0 } else { 1 }]
                        }
                        _ => &self.mats.allin_t,
                    };
                    let mut weight = [0f32; H];
                    let mut won = [0f32; H];
                    matvec2_t(&self.mats.w, share, &reach[v], rel, &mut weight, &mut won);
                    for i in 0..H {
                        out[i] = f * (pot * won[i] - c * weight[i]);
                    }
                }
            }
        }
        out
    }

    /// Value of `hero` at a node after `hero` has folded: the blind or bet already
    /// in is lost whatever happens next, so the subtree need not be walked.
    #[inline]
    fn folded_value(&self, node: usize, hero: usize, mass: &[f32; MAX_SEATS]) -> Option<Row> {
        let n = &self.tree.nodes[node];
        if self.seats() == 2 || n.terminal.is_some() || n.folded & (1 << hero) == 0 {
            return None;
        }
        let f = -n.contrib[hero] * self.others(hero, mass, None);
        let mut out = [0f32; H];
        for i in 0..H {
            out[i] = f * self.mats.combos[i];
        }
        Some(out)
    }

    /// One CFR traversal for `hero`. `reach` is modified in place and restored.
    fn cfr(
        &mut self,
        node: usize,
        hero: usize,
        reach: &mut Reach,
        mass: &[f32; MAX_SEATS],
        disc: &Discount,
    ) -> Row {
        if self.tree.nodes[node].terminal.is_some() {
            return self.terminal_value(node, hero, reach, mass, SKIP_BELOW);
        }
        if let Some(v) = self.folded_value(node, hero, mass) {
            return v;
        }
        let (actor, na, offset) = {
            let n = &self.tree.nodes[node];
            (n.player.unwrap() as usize, n.actions.len(), n.offset)
        };
        let mut sigma = [0f32; MAX_ACTIONS * H];
        self.current_strategy(node, &mut sigma);
        let mut value = [0f32; H];
        let saved = reach[actor];

        let row = |a: usize| -> &Row { sigma[a * H..(a + 1) * H].try_into().unwrap() };
        if actor == hero {
            let mut child_vals = [[0f32; H]; MAX_ACTIONS];
            for a in 0..na {
                for ((r, &s), &p) in reach[hero].iter_mut().zip(&saved).zip(row(a)) {
                    *r = s * p;
                }
                let child = self.tree.nodes[node].children[a] as usize;
                child_vals[a] = self.cfr(child, hero, reach, mass, disc);
            }
            reach[hero] = saved;
            for a in 0..na {
                for ((v, &p), &c) in value.iter_mut().zip(row(a)).zip(&child_vals[a]) {
                    *v += p * c;
                }
            }
            let (pos, neg, strat) = (disc.pos, disc.neg, disc.strat);
            for a in 0..na {
                let regrets: &mut Row = (&mut self.regrets[offset + a * H..offset + (a + 1) * H])
                    .try_into()
                    .unwrap();
                let sums: &mut Row = (&mut self.strat_sum[offset + a * H..offset + (a + 1) * H])
                    .try_into()
                    .unwrap();
                let sig = row(a);
                let cv = &child_vals[a];
                for i in 0..H {
                    let r = regrets[i];
                    let r = if r > 0.0 { r * pos } else { r * neg };
                    regrets[i] = r + cv[i] - value[i];
                    sums[i] = sums[i] * strat + saved[i] * sig[i];
                }
            }
        } else {
            let floor = EXPLORE / na as f32;
            let keep = 1.0 - EXPLORE;
            let mut ms = *mass;
            for a in 0..na {
                for ((r, &s), &p) in reach[actor].iter_mut().zip(&saved).zip(row(a)) {
                    *r = s * (p * keep + floor);
                }
                let m = self.mats.mass(&reach[actor]);
                if m <= 0.0 {
                    continue;
                }
                ms[actor] = m;
                let child = self.tree.nodes[node].children[a] as usize;
                let v = self.cfr(child, hero, reach, &ms, disc);
                for (x, y) in value.iter_mut().zip(&v) {
                    *x += y;
                }
            }
            reach[actor] = saved;
        }
        value
    }

    /// Counterfactual values for `hero` when everyone plays the average strategy
    /// (`Average`) or when `hero` best-responds (`BestResponse`).
    fn walk(
        &self,
        node: usize,
        hero: usize,
        reach: &mut Reach,
        mass: &[f32; MAX_SEATS],
        mode: &Mode,
    ) -> Row {
        let n = &self.tree.nodes[node];
        if n.terminal.is_some() {
            return self.terminal_value(node, hero, reach, mass, 0.0);
        }
        if let Some(v) = self.folded_value(node, hero, mass) {
            return v;
        }
        let actor = n.player.unwrap() as usize;
        let na = n.actions.len();
        let mut sigma = [0f32; MAX_ACTIONS * H];
        self.average_strategy(node, &mut sigma);
        if actor == hero {
            let mut value = if *mode == Mode::BestResponse {
                [f32::NEG_INFINITY; H]
            } else {
                [0f32; H]
            };
            for a in 0..na {
                let v = self.walk(n.children[a] as usize, hero, reach, mass, mode);
                for i in 0..H {
                    if *mode == Mode::BestResponse {
                        value[i] = value[i].max(v[i]);
                    } else {
                        value[i] += sigma[a * H + i] * v[i];
                    }
                }
            }
            value
        } else {
            let saved = reach[actor];
            let mut value = [0f32; H];
            let mut ms = *mass;
            for a in 0..na {
                for i in 0..H {
                    reach[actor][i] = saved[i] * sigma[a * H + i];
                }
                let m = self.mats.mass(&reach[actor]);
                if m <= 0.0 {
                    continue;
                }
                ms[actor] = m;
                let v = self.walk(n.children[a] as usize, hero, reach, &ms, mode);
                for i in 0..H {
                    value[i] += v[i];
                }
            }
            reach[actor] = saved;
            value
        }
    }

    /// Per-class values of `hero` from `node` under the average strategies.
    pub fn values_from(
        &self,
        node: usize,
        hero: usize,
        reach: &Reach,
        mass: &[f32; MAX_SEATS],
    ) -> Row {
        let mut r = *reach;
        self.walk(node, hero, &mut r, mass, &Mode::Average)
    }

    /// Per-class values of `hero` from `node` if `hero` plays perfectly from here.
    pub fn best_values_from(
        &self,
        node: usize,
        hero: usize,
        reach: &Reach,
        mass: &[f32; MAX_SEATS],
    ) -> Row {
        let mut r = *reach;
        self.walk(node, hero, &mut r, mass, &Mode::BestResponse)
    }

    pub fn exploitability(&self) -> Exploitability {
        let (mut reach, mass) = Self::full_reach();
        let n = self.seats();
        let mut gains = Vec::with_capacity(n);
        let mut values = Vec::with_capacity(n);
        for p in 0..n {
            let total = |v: Row| v.iter().map(|&x| x as f64).sum::<f64>() / TOTAL_COMBOS as f64;
            let br = total(self.walk(0, p, &mut reach, &mass, &Mode::BestResponse));
            let avg = total(self.walk(0, p, &mut reach, &mass, &Mode::Average));
            gains.push((br - avg).max(0.0));
            values.push(avg);
        }
        let mean_gain = gains.iter().sum::<f64>() / n as f64;
        let start_pot =
            (self.config.small_blind + self.config.big_blind + self.config.dead_money()) as f64;
        Exploitability {
            mbb_per_hand: mean_gain * 1000.0,
            pct_pot: mean_gain / start_pot * 100.0,
            gains,
            values,
        }
    }

    /// Reach of every seat at `node` under the average strategies.
    pub fn reach_at(&self, node: usize) -> (Reach, [f32; MAX_SEATS]) {
        let (mut reach, mut mass) = Self::full_reach();
        let mut sigma = [0f32; MAX_ACTIONS * H];
        for (seat, a, parent) in self.tree.path(node) {
            self.average_strategy(parent, &mut sigma);
            let s = seat as usize;
            for i in 0..H {
                reach[s][i] *= sigma[a * H + i];
            }
            mass[s] = self.mats.mass(&reach[s]);
        }
        (reach, mass)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::ActionKind;
    use poker_core::hands::HandClass;

    fn class(label: &str) -> usize {
        (0..H)
            .find(|&i| HandClass::from_id(i).label() == label)
            .unwrap()
    }

    /// Combo-weighted frequency of action `a` at `node` over the actor's range.
    fn freq(s: &Solver, node: usize, a: usize) -> f64 {
        let (reach, _) = s.reach_at(node);
        let p = s.tree.nodes[node].player.unwrap() as usize;
        let mut sigma = [0f32; MAX_ACTIONS * H];
        s.average_strategy(node, &mut sigma);
        let (mut num, mut den) = (0f64, 0f64);
        for i in 0..H {
            let w = (reach[p][i] * s.combos()[i]) as f64;
            num += w * sigma[a * H + i] as f64;
            den += w;
        }
        num / den
    }

    fn pushfold(stack: f32) -> TableConfig {
        TableConfig {
            sb_limp: false,
            // Converted to all-in by the threshold, leaving fold / all-in.
            open_size: stack,
            ..TableConfig::for_depth(2, stack)
        }
    }

    #[test]
    fn pushfold_10bb_converges_to_known_equilibrium() {
        let mut s = Solver::new(pushfold(10.0)).unwrap();
        let root: Vec<_> = s.tree.nodes[0].actions.iter().map(|a| a.kind).collect();
        assert_eq!(root, [ActionKind::Fold, ActionKind::AllIn]);
        s.run(2000);
        let e = s.exploitability();
        assert!(e.mbb_per_hand < 1.0, "{e:?}");
        assert!((e.values[0] + e.values[1]).abs() < 1e-4, "{e:?}");
        // Published 10bb heads-up Nash: SB shoves ≈ 58%, BB calls ≈ 37%.
        let push = freq(&s, 0, 1);
        let bb = s.tree.nodes[0].children[1] as usize;
        let call = freq(&s, bb, 1);
        assert!((0.565..0.60).contains(&push), "push {push}");
        assert!((0.32..0.42).contains(&call), "call {call}");
        let mut sigma = [0f32; MAX_ACTIONS * H];
        s.average_strategy(0, &mut sigma);
        assert!(sigma[H + class("AA")] > 0.99);
        assert!(sigma[H + class("72o")] < 0.01);
    }

    #[test]
    fn heads_up_100bb_exploitability_falls() {
        let mut s = Solver::new(TableConfig::for_depth(2, 100.0)).unwrap();
        s.run(50);
        let early = s.exploitability().mbb_per_hand;
        s.run(950);
        let late = s.exploitability();
        assert!(
            late.mbb_per_hand < early && late.mbb_per_hand < 5.0,
            "{early} -> {late:?}"
        );
    }

    #[test]
    fn six_max_converges_and_opens_tighter_early() {
        let mut s = Solver::new(TableConfig::for_depth(6, 100.0)).unwrap();
        s.run(30);
        let early = s.exploitability().mbb_per_hand;
        s.run(170);
        let e = s.exploitability();
        assert!(
            e.mbb_per_hand < early && e.pct_pot < 0.1,
            "{early} -> {e:?}"
        );
        // Money is nearly conserved: values add up to the dead money (0) up to the
        // card-removal approximation against players outside the pot.
        let total: f64 = e.values.iter().sum();
        assert!(total.abs() < 0.04, "{e:?}");
        // UTG opens tighter than the button.
        let utg_open = freq(&s, 0, 1);
        let mut n = 0usize;
        for _ in 0..3 {
            n = s.tree.nodes[n].children[0] as usize;
        }
        assert_eq!(s.tree.nodes[n].player, Some(3));
        let btn_open = 1.0 - freq(&s, n, 0);
        assert!(utg_open < btn_open, "UTG {utg_open} vs BTN {btn_open}");
        // Published 6-max 100bb solutions: UTG opens ≈ 15–18%, BTN ≈ 40–50%.
        assert!((0.13..0.22).contains(&utg_open), "UTG {utg_open}");
        assert!((0.38..0.55).contains(&btn_open), "BTN {btn_open}");
    }
}
