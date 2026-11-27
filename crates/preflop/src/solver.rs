//! Discounted CFR (Brown & Sandholm, 2019) over the preflop tree.
//!
//! * Information sets are `(decision node, hand class)`.
//! * Terminal values use 169×169 matrices that already include the number of
//!   non-conflicting combo pairs, so card removal is exact.
//! * Alternating updates, DCFR with α = 1.5, β = 0, γ = 2.

use crate::config::PreflopConfig;
use crate::data::{equity, pair_weights, TOTAL_DEALS};
use crate::tree::{ActionKind, Terminal, Tree, MAX_ACTIONS};
use poker_core::profile::{self, Move, Tendency};
use poker_core::NUM_CLASSES as H;

pub type Row = [f32; H];

const ALPHA: f64 = 1.5;
const BETA: f64 = 0.0;
const GAMMA: f64 = 2.0;

/// Payoff matrices, all row-major `[hero class][villain class]` and pre-multiplied
/// by the blocker-aware deal counts.
struct Matrices {
    /// Deal counts.
    w: Vec<f32>,
    /// Deal counts × all-in equity.
    allin: Vec<f32>,
    /// Deal counts × postflop pot share, indexed by the hero's seat.
    flop: [Vec<f32>; 2],
}

impl Matrices {
    fn new(cfg: &PreflopConfig) -> Self {
        let eq = equity();
        let w = pair_weights().to_vec();
        let ip = cfg.ip_player();
        let (r_ip, r_oop) = (cfg.realization_ip, cfg.realization_oop);
        let mut allin = vec![0f32; H * H];
        let mut flop = [vec![0f32; H * H], vec![0f32; H * H]];
        for i in 0..H {
            for j in 0..H {
                let k = i * H + j;
                let e = eq.get(i, j);
                allin[k] = w[k] * e;
                // Hero's share when hero is in position / out of position.
                let share_ip = e * r_ip / (e * r_ip + (1.0 - e) * r_oop);
                let share_oop = e * r_oop / (e * r_oop + (1.0 - e) * r_ip);
                for seat in 0..2 {
                    let share = if seat == ip { share_ip } else { share_oop };
                    flop[seat][k] = w[k] * share;
                }
            }
        }
        Self { w, allin, flop }
    }
}

/// `out[i] = Σ_j m[i][j] · r[j]`, with lane-parallel accumulators so it vectorizes.
#[inline]
fn matvec(m: &[f32], r: &Row, out: &mut Row) {
    for (i, o) in out.iter_mut().enumerate() {
        let row = &m[i * H..(i + 1) * H];
        let mut acc = [0f32; 8];
        let (chunks, tail) = row.split_at(H - H % 8);
        let (rc, rt) = r.split_at(H - H % 8);
        for (mc, vc) in chunks.chunks_exact(8).zip(rc.chunks_exact(8)) {
            for l in 0..8 {
                acc[l] += mc[l] * vc[l];
            }
        }
        let mut s = acc.iter().sum::<f32>();
        for (a, b) in tail.iter().zip(rt) {
            s += a * b;
        }
        *o = s;
    }
}

#[inline]
fn is_zero(r: &Row) -> bool {
    r.iter().all(|&x| x == 0.0)
}

struct Discount {
    pos: f32,
    neg: f32,
    strat: f32,
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Exploitability {
    /// Milli-big-blinds per hand.
    pub mbb_per_hand: f64,
    /// Percent of the starting pot (blinds + dead money).
    pub pct_pot: f64,
    /// Best-response values (bb/hand) of each player against the other's average strategy.
    pub best_response: [f64; 2],
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct ExploitInfo {
    pub hero: usize,
    pub tendencies: Vec<Tendency>,
    pub iterations: u32,
    /// Hero's value (bb/hand) playing the equilibrium against the profiled opponent.
    pub gto_value: f64,
}

pub fn to_move(k: ActionKind) -> Move {
    match k {
        ActionKind::Fold => Move::Fold,
        ActionKind::Check => Move::Check,
        ActionKind::Call => Move::Call,
        ActionKind::Raise => Move::Bet,
        ActionKind::AllIn => Move::AllIn,
    }
}

pub struct PreflopSolver {
    pub config: PreflopConfig,
    pub tree: Tree,
    mats: Matrices,
    regrets: Vec<f32>,
    strat_sum: Vec<f32>,
    locks: Vec<Option<Vec<f32>>>,
    gto: Option<Vec<f32>>,
    pub iteration: u32,
    pub exploit: Option<ExploitInfo>,
}

impl PreflopSolver {
    pub fn new(config: PreflopConfig) -> Result<Self, String> {
        config.validate()?;
        let tree = Tree::build(&config);
        let mats = Matrices::new(&config);
        let n = tree.storage;
        let nodes = tree.nodes.len();
        Ok(Self {
            config,
            tree,
            mats,
            regrets: vec![0.0; n],
            strat_sum: vec![0.0; n],
            locks: vec![None; nodes],
            gto: None,
            iteration: 0,
            exploit: None,
        })
    }

    /// Run `iters` more DCFR iterations.
    pub fn run(&mut self, iters: u32) {
        let ones = [1f32; H];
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
            for p in 0..2 {
                if self.exploit.as_ref().is_some_and(|e| e.hero != p) {
                    continue;
                }
                self.cfr(0, p, &ones, &ones, &disc);
            }
            if let Some(e) = &mut self.exploit {
                e.iterations += 1;
            }
        }
    }

    /// Regret-matching strategy at `node` into `out[a * H + i]`.
    fn current_strategy(&self, node: usize, out: &mut [f32]) {
        let n = &self.tree.nodes[node];
        let na = n.actions.len();
        if let Some(l) = &self.locks[node] {
            out[..na * H].copy_from_slice(l);
            return;
        }
        let regrets = &self.regrets[n.offset..n.offset + na * H];
        for i in 0..H {
            let mut sum = 0f32;
            for a in 0..na {
                sum += regrets[a * H + i].max(0.0);
            }
            if sum > 0.0 {
                for a in 0..na {
                    out[a * H + i] = regrets[a * H + i].max(0.0) / sum;
                }
            } else {
                for a in 0..na {
                    out[a * H + i] = 1.0 / na as f32;
                }
            }
        }
    }

    /// Average strategy at `node` into `out[a * H + i]`.
    pub fn average_strategy(&self, node: usize, out: &mut [f32]) {
        let n = &self.tree.nodes[node];
        let na = n.actions.len();
        if let Some(l) = &self.locks[node] {
            out[..na * H].copy_from_slice(l);
            return;
        }
        Self::normalize(&self.strat_sum[n.offset..n.offset + na * H], na, out);
    }

    /// The equilibrium strategy saved before profiles were applied.
    pub fn gto_strategy(&self, node: usize, out: &mut [f32]) {
        let n = &self.tree.nodes[node];
        let na = n.actions.len();
        match &self.gto {
            Some(g) => Self::normalize(&g[n.offset..n.offset + na * H], na, out),
            None => self.average_strategy(node, out),
        }
    }

    fn normalize(sums: &[f32], na: usize, out: &mut [f32]) {
        for i in 0..H {
            let mut total = 0f32;
            for a in 0..na {
                total += sums[a * H + i];
            }
            for a in 0..na {
                out[a * H + i] = if total > 0.0 {
                    sums[a * H + i] / total
                } else {
                    1.0 / na as f32
                };
            }
        }
    }

    /// Counterfactual value of every hero class at a terminal node.
    fn terminal_value(&self, node: usize, hero: usize, reach_opp: &Row) -> Row {
        let n = &self.tree.nodes[node];
        let mut out = [0f32; H];
        if is_zero(reach_opp) {
            return out;
        }
        let c = n.contrib[hero];
        let mut weight = [0f32; H];
        matvec(&self.mats.w, reach_opp, &mut weight);
        match n.terminal.expect("terminal") {
            Terminal::Fold { folder } => {
                let u = if folder == hero { -c } else { n.pot - c };
                for i in 0..H {
                    out[i] = u * weight[i];
                }
            }
            Terminal::Showdown | Terminal::Flop => {
                let m = match n.terminal {
                    Some(Terminal::Showdown) => &self.mats.allin,
                    _ => &self.mats.flop[hero],
                };
                let mut share = [0f32; H];
                matvec(m, reach_opp, &mut share);
                for i in 0..H {
                    out[i] = n.pot * share[i] - c * weight[i];
                }
            }
        }
        out
    }

    fn cfr(
        &mut self,
        node: usize,
        hero: usize,
        reach_hero: &Row,
        reach_opp: &Row,
        disc: &Discount,
    ) -> Row {
        if self.tree.nodes[node].terminal.is_some() {
            return self.terminal_value(node, hero, reach_opp);
        }
        let (actor, na, offset) = {
            let n = &self.tree.nodes[node];
            (n.player.unwrap(), n.actions.len(), n.offset)
        };
        let mut sigma = [0f32; MAX_ACTIONS * H];
        self.current_strategy(node, &mut sigma);
        let mut value = [0f32; H];

        if actor == hero {
            let mut child_vals = [[0f32; H]; MAX_ACTIONS];
            for a in 0..na {
                let mut rh = *reach_hero;
                for i in 0..H {
                    rh[i] *= sigma[a * H + i];
                }
                let child = self.tree.nodes[node].children[a];
                child_vals[a] = self.cfr(child, hero, &rh, reach_opp, disc);
            }
            for a in 0..na {
                for i in 0..H {
                    value[i] += sigma[a * H + i] * child_vals[a][i];
                }
            }
            if self.locks[node].is_some() {
                return value;
            }
            let regrets = &mut self.regrets[offset..offset + na * H];
            let sums = &mut self.strat_sum[offset..offset + na * H];
            for a in 0..na {
                for i in 0..H {
                    let k = a * H + i;
                    let r = regrets[k];
                    let r = if r > 0.0 { r * disc.pos } else { r * disc.neg };
                    regrets[k] = r + child_vals[a][i] - value[i];
                    sums[k] = sums[k] * disc.strat + reach_hero[i] * sigma[k];
                }
            }
        } else {
            for a in 0..na {
                let mut ro = *reach_opp;
                for i in 0..H {
                    ro[i] *= sigma[a * H + i];
                }
                if is_zero(&ro) {
                    continue;
                }
                let child = self.tree.nodes[node].children[a];
                let v = self.cfr(child, hero, reach_hero, &ro, disc);
                for i in 0..H {
                    value[i] += v[i];
                }
            }
        }
        value
    }

    /// Best-response counterfactual values for `hero` vs the opponent's average strategy.
    fn best_response(&self, node: usize, hero: usize, reach_opp: &Row) -> Row {
        let n = &self.tree.nodes[node];
        if n.terminal.is_some() {
            return self.terminal_value(node, hero, reach_opp);
        }
        let actor = n.player.unwrap();
        let na = n.actions.len();
        let mut value = [0f32; H];
        if actor == hero {
            value = [f32::NEG_INFINITY; H];
            for a in 0..na {
                let v = self.best_response(n.children[a], hero, reach_opp);
                for i in 0..H {
                    value[i] = value[i].max(v[i]);
                }
            }
        } else {
            let mut sigma = [0f32; MAX_ACTIONS * H];
            self.average_strategy(node, &mut sigma);
            for a in 0..na {
                let mut ro = *reach_opp;
                for i in 0..H {
                    ro[i] *= sigma[a * H + i];
                }
                if is_zero(&ro) {
                    continue;
                }
                let v = self.best_response(n.children[a], hero, &ro);
                for i in 0..H {
                    value[i] += v[i];
                }
            }
        }
        value
    }

    pub fn exploitability(&self) -> Exploitability {
        let ones = [1f32; H];
        let mut br = [0f64; 2];
        for (p, slot) in br.iter_mut().enumerate() {
            let v = self.best_response(0, p, &ones);
            *slot = v.iter().map(|&x| x as f64).sum::<f64>() / TOTAL_DEALS;
        }
        let dead = self.config.dead_money as f64;
        let expl = match &self.exploit {
            // What the hero still leaves on the table against the profiled opponent.
            Some(e) => (br[e.hero] - self.value(e.hero, false)).max(0.0),
            None => ((br[0] + br[1] - dead) / 2.0).max(0.0),
        };
        let start_pot = (self.config.blinds[0] + self.config.blinds[1]) as f64 + dead;
        Exploitability {
            mbb_per_hand: expl * 1000.0,
            pct_pot: expl / start_pot * 100.0,
            best_response: br,
        }
    }

    /// Values of every class for `hero` at every node under both average strategies.
    /// Fills `ev[node][i]` with the hand's expected net result (bb) given it reaches the node.
    pub(crate) fn evaluate(&self, node: usize, hero: usize, reach_opp: &Row, ev: &mut [Row]) -> Row {
        self.evaluate_as(node, hero, reach_opp, ev, false)
    }

    /// Like `evaluate`, with the hero playing the equilibrium when `hero_gto` is set.
    pub(crate) fn evaluate_as(
        &self,
        node: usize,
        hero: usize,
        reach_opp: &Row,
        ev: &mut [Row],
        hero_gto: bool,
    ) -> Row {
        let n = &self.tree.nodes[node];
        let value = if n.terminal.is_some() {
            self.terminal_value(node, hero, reach_opp)
        } else {
            let actor = n.player.unwrap();
            let na = n.actions.len();
            let mut sigma = [0f32; MAX_ACTIONS * H];
            if actor == hero && hero_gto {
                self.gto_strategy(node, &mut sigma);
            } else {
                self.average_strategy(node, &mut sigma);
            }
            let mut value = [0f32; H];
            for a in 0..na {
                let child = n.children[a];
                if actor == hero {
                    let v = self.evaluate_as(child, hero, reach_opp, ev, hero_gto);
                    for i in 0..H {
                        value[i] += sigma[a * H + i] * v[i];
                    }
                } else {
                    let mut ro = *reach_opp;
                    for i in 0..H {
                        ro[i] *= sigma[a * H + i];
                    }
                    let v = self.evaluate_as(child, hero, &ro, ev, hero_gto);
                    for i in 0..H {
                        value[i] += v[i];
                    }
                }
            }
            value
        };
        let mut norm = [0f32; H];
        matvec(&self.mats.w, reach_opp, &mut norm);
        for i in 0..H {
            ev[node][i] = if norm[i] > 1e-9 {
                value[i] / norm[i]
            } else {
                0.0
            };
        }
        value
    }

    /// Per-node reach probability of each class for both players (average strategies).
    pub(crate) fn reaches(&self) -> Vec<[Row; 2]> {
        let mut out = vec![[[0f32; H]; 2]; self.tree.nodes.len()];
        out[0] = [[1f32; H]; 2];
        let mut sigma = [0f32; MAX_ACTIONS * H];
        for id in 0..self.tree.nodes.len() {
            let n = &self.tree.nodes[id];
            let Some(p) = n.player else { continue };
            self.average_strategy(id, &mut sigma);
            for (a, &child) in n.children.iter().enumerate() {
                let mut r = out[id];
                for i in 0..H {
                    r[p][i] *= sigma[a * H + i];
                }
                out[child] = r;
            }
        }
        out
    }

    /// Value (bb/hand) of `hero`, playing the equilibrium when `hero_gto` is set.
    pub fn value(&self, hero: usize, hero_gto: bool) -> f64 {
        let ones = [1f32; H];
        let mut scratch = vec![[0f32; H]; self.tree.nodes.len()];
        let v = self.evaluate_as(0, hero, &ones, &mut scratch, hero_gto);
        v.iter().map(|&x| x as f64).sum::<f64>() / TOTAL_DEALS
    }

    /// Lock the opponent to its profile applied to the equilibrium and let the hero
    /// adjust. Call again to change the profile.
    pub fn apply_profiles(&mut self, hero: usize, tendencies: &[Tendency]) {
        match &self.gto {
            Some(g) => self.strat_sum.copy_from_slice(g),
            None => self.gto = Some(self.strat_sum.clone()),
        }
        self.locks = vec![None; self.tree.nodes.len()];
        let villain = 1 - hero;
        let t = tendencies.get(villain).copied().unwrap_or_default();
        if !t.is_balanced() {
            let strength = crate::data::strength_vs_random();
            let combos = crate::data::class_combos();
            let mut reach = vec![[0f32; H]; self.tree.nodes.len()];
            reach[0] = [1.0; H];
            let mut sigma = [0f32; MAX_ACTIONS * H];
            for id in 0..self.tree.nodes.len() {
                let n = &self.tree.nodes[id];
                let Some(q) = n.player else { continue };
                let na = n.actions.len();
                self.gto_strategy(id, &mut sigma);
                if q == villain {
                    let moves: Vec<Move> = n.actions.iter().map(|a| to_move(a.kind)).collect();
                    let w: Vec<f32> = (0..H).map(|c| reach[id][c] * combos[c]).collect();
                    profile::apply(t, &moves, &mut sigma[..na * H], &w, strength);
                    self.locks[id] = Some(sigma[..na * H].to_vec());
                }
                for (a, &child) in n.children.iter().enumerate() {
                    let mut r = reach[id];
                    if q == villain {
                        for c in 0..H {
                            r[c] *= sigma[a * H + c];
                        }
                    }
                    reach[child] = r;
                }
            }
        }
        for n in &self.tree.nodes {
            if n.player == Some(hero) {
                let len = n.actions.len() * H;
                self.strat_sum[n.offset..n.offset + len].iter_mut().for_each(|x| *x = 0.0);
            }
        }
        self.exploit = Some(ExploitInfo {
            hero,
            tendencies: tendencies.to_vec(),
            iterations: 0,
            gto_value: 0.0,
        });
        let gv = self.value(hero, true);
        if let Some(e) = &mut self.exploit {
            e.gto_value = gv;
        }
    }

    pub fn clear_profiles(&mut self) {
        if let Some(g) = self.gto.take() {
            self.strat_sum = g;
        }
        self.locks = vec![None; self.tree.nodes.len()];
        self.exploit = None;
    }

    /// Expected value (bb/hand) of each seat under the average strategies.
    pub fn game_value(&self) -> [f64; 2] {
        let ones = [1f32; H];
        let mut scratch = vec![[0f32; H]; self.tree.nodes.len()];
        let mut out = [0f64; 2];
        for (p, slot) in out.iter_mut().enumerate() {
            let v = self.evaluate(0, p, &ones, &mut scratch);
            *slot = v.iter().map(|&x| x as f64).sum::<f64>() / TOTAL_DEALS;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::presets;
    use crate::data::class_combos;
    use poker_core::hands::HandClass;

    fn preset(id: &str) -> PreflopConfig {
        presets().into_iter().find(|c| c.id == id).unwrap()
    }

    fn label_id(label: &str) -> usize {
        (0..H)
            .find(|&i| HandClass::from_id(i).label() == label)
            .unwrap()
    }

    /// Combo-weighted frequency of action `a` at `node` over the actor's full range.
    fn freq(s: &PreflopSolver, node: usize, a: usize) -> f64 {
        let reach = s.reaches();
        let p = s.tree.nodes[node].player.unwrap();
        let mut sigma = [0f32; MAX_ACTIONS * H];
        s.average_strategy(node, &mut sigma);
        let combos = class_combos();
        let (mut num, mut den) = (0f64, 0f64);
        for i in 0..H {
            let w = (reach[node][p][i] * combos[i]) as f64;
            num += w * sigma[a * H + i] as f64;
            den += w;
        }
        num / den
    }

    #[test]
    fn pushfold_10bb_converges_to_known_equilibrium() {
        let mut s = PreflopSolver::new(preset("pushfold-10")).unwrap();
        s.run(2000);
        let e = s.exploitability();
        assert!(e.mbb_per_hand < 1.0, "exploitability {e:?}");
        // Constant-sum: values add up to the dead money (zero here).
        let gv = s.game_value();
        assert!((gv[0] + gv[1]).abs() < 1e-4, "{gv:?}");

        let push = freq(&s, 0, 1);
        let bb = s.tree.nodes[0].children[1];
        let call = freq(&s, bb, 1);
        // Published 10bb heads-up Nash: SB shoves roughly 58%, BB calls roughly 37%.
        assert!((0.53..0.63).contains(&push), "push {push}");
        assert!((0.32..0.42).contains(&call), "call {call}");

        let mut sigma = [0f32; MAX_ACTIONS * H];
        s.average_strategy(0, &mut sigma);
        assert!(sigma[H + label_id("AA")] > 0.99);
        assert!(sigma[H + label_id("72o")] < 0.01);
        s.average_strategy(bb, &mut sigma);
        assert!(sigma[H + label_id("KK")] > 0.99);
        assert!(sigma[H + label_id("72o")] < 0.01);
    }

    #[test]
    fn hu100_exploitability_falls() {
        let mut s = PreflopSolver::new(preset("hu-100")).unwrap();
        s.run(50);
        let early = s.exploitability().mbb_per_hand;
        s.run(950);
        let late = s.exploitability();
        assert!(late.mbb_per_hand < early, "{early} -> {late:?}");
        assert!(late.mbb_per_hand < 5.0, "{late:?}");
        let gv = s.game_value();
        assert!(
            (gv[0] + gv[1] - s.config.dead_money as f64).abs() < 1e-3,
            "{gv:?}"
        );
        // AA never folds preflop.
        let mut sigma = [0f32; MAX_ACTIONS * H];
        s.average_strategy(0, &mut sigma);
        assert!(sigma[label_id("AA")] < 0.001);
    }

    #[test]
    fn exploiting_a_station_and_a_nit() {
        use poker_core::profile::Profile;
        let mut s = PreflopSolver::new(preset("pushfold-10")).unwrap();
        s.run(2000);
        let push = freq(&s, 0, 1);
        let gto_value = s.value(0, false);
        // Against a big blind that calls too much, the small blind shoves tighter.
        let station = Tendency { profile: Profile::CallingStation, intensity: 1.0 };
        s.apply_profiles(0, &[Tendency::default(), station]);
        s.run(1500);
        let tight = freq(&s, 0, 1);
        assert!(tight < push - 0.02, "{push} -> {tight}");
        let e = s.exploitability();
        assert!(e.mbb_per_hand < 2.0, "{e:?}");
        let info = s.exploit.clone().unwrap();
        assert!(s.value(0, false) > info.gto_value, "adjusting must gain");
        // Against a nit it shoves wider.
        let nit = Tendency { profile: Profile::Nit, intensity: 1.0 };
        s.apply_profiles(0, &[Tendency::default(), nit]);
        s.run(1500);
        assert!(freq(&s, 0, 1) > push + 0.05);
        s.clear_profiles();
        assert!((freq(&s, 0, 1) - push).abs() < 1e-6);
        assert!((s.value(0, false) - gto_value).abs() < 1e-6);
    }
}
