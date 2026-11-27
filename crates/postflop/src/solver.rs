//! Discounted CFR over the postflop tree, vectorized over each player's combos.
//!
//! Information sets are `(decision node, combo)`. One traversal per player per
//! iteration carries every player's reach vector; chance nodes enumerate all
//! remaining cards, each with probability `1 / (52 − board − 2·players)`.

use crate::config::PostflopConfig;
use crate::showdown::{hu_terminal, hu_total, three_share, three_total, BoardEval, Hands};
use crate::tree::{ActionKind, Kind, Tree, TooBig, MAX_PLAYERS};
use poker_core::eval::evaluate;
use poker_core::profile::{self, Move, Tendency};

const ALPHA: f64 = 1.5;
const BETA: f64 = 0.0;
const GAMMA: f64 = 2.0;

pub type Reach = Vec<Vec<f32>>;

#[derive(Clone, Copy)]
struct Opps {
    ids: [usize; 2],
    len: usize,
}

impl Opps {
    fn len(&self) -> usize {
        self.len
    }
}

impl std::ops::Index<usize> for Opps {
    type Output = usize;
    fn index(&self, i: usize) -> &usize {
        &self.ids[i]
    }
}
/// Borrowed reach vectors, one per player (unused seats are empty).
type R<'a> = [&'a [f32]; MAX_PLAYERS];

fn borrow(r: &Reach) -> R<'_> {
    let mut out: R = [&[], &[], &[]];
    for (slot, v) in out.iter_mut().zip(r) {
        *slot = v;
    }
    out
}

/// Raw access to the regret and strategy-sum storage so chance nodes can be
/// solved in parallel. Sound because every decision node owns a disjoint slice
/// and a traversal visits each node at most once.
struct Storage {
    regrets: *mut f32,
    sums: *mut f32,
}
unsafe impl Send for Storage {}
unsafe impl Sync for Storage {}

/// Evaluate `f` for every child index, in parallel where available.
fn map_children<F>(n: usize, f: F) -> Vec<Vec<f32>>
where
    F: Fn(usize) -> Vec<f32> + Send + Sync,
{
    #[cfg(feature = "parallel")]
    {
        use rayon::prelude::*;
        (0..n).into_par_iter().map(f).collect()
    }
    #[cfg(not(feature = "parallel"))]
    {
        (0..n).map(f).collect()
    }
}

struct Discount {
    pos: f32,
    neg: f32,
    strat: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Src {
    /// The current average strategy (with any locks).
    Average,
    /// The equilibrium strategy saved before profiles were applied.
    Gto,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Exploitability {
    /// Milli-big-blinds per hand. With profiles applied: what the hero still
    /// leaves on the table against them.
    pub mbb_per_hand: f64,
    /// The same as a percentage of the starting pot.
    pub pct_pot: f64,
    /// Per player: best-response value minus current value (bb).
    pub gain: Vec<f64>,
    /// Per player: value under the current strategies (bb, net from the start of the spot).
    pub value: Vec<f64>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct ExploitInfo {
    pub hero: usize,
    pub tendencies: Vec<Tendency>,
    pub iterations: u32,
    /// Hero's value playing the equilibrium strategy against the profiled opponents.
    pub gto_value: f64,
}

pub struct PostflopSolver {
    pub config: PostflopConfig,
    pub tree: Tree,
    pub hands: Vec<Hands>,
    pub boards: Vec<BoardEval>,
    regrets: Vec<f32>,
    strat_sum: Vec<f32>,
    locks: Vec<Option<Vec<f32>>>,
    gto: Option<Vec<f32>>,
    init_len: usize,
    /// `same[h][o][i]`: player `o`'s local index of player `h`'s hand `i`, or -1.
    same: Vec<Vec<Vec<i32>>>,
    /// Total weight of compatible starting hand combinations (normalizes values to bb).
    pub total_weight: f64,
    pub iteration: u32,
    pub exploit: Option<ExploitInfo>,
}

/// Bytes per strategy slot: regrets and strategy sums, plus headroom for the
/// equilibrium copy kept while profiles are applied.
pub const BYTES_PER_SLOT: usize = 12;

fn zeros(r: &[f32]) -> bool {
    r.iter().all(|&x| x == 0.0)
}

pub fn to_move(k: ActionKind) -> Move {
    match k {
        ActionKind::Fold => Move::Fold,
        ActionKind::Check => Move::Check,
        ActionKind::Call => Move::Call,
        ActionKind::Bet | ActionKind::Raise => Move::Bet,
        ActionKind::AllIn | ActionKind::Deal => Move::AllIn,
    }
}

impl PostflopSolver {
    pub fn new(config: PostflopConfig, max_mb: usize) -> Result<Self, String> {
        config.validate()?;
        let board = config.board_cards()?;
        let mask = board.iter().fold(0u64, |m, &c| m | (1u64 << c));
        let ranges = config.parsed_ranges()?;
        let hands: Vec<Hands> = ranges.iter().map(|r| Hands::new(&r.weights, mask)).collect();
        for (h, p) in hands.iter().zip(&config.players) {
            if h.is_empty() {
                return Err(format!("{p}'s range has no hands left on this board"));
            }
        }
        let sizes: Vec<usize> = hands.iter().map(|h| h.len()).collect();
        let max_storage = max_mb * (1 << 20) / BYTES_PER_SLOT;
        let tree = Tree::build(&config, &sizes, max_storage).map_err(|TooBig { .. }| {
            format!(
                "This tree needs more than {max_mb} MB. Use fewer bet sizes, fewer raises or start on a later street."
            )
        })?;
        let boards = tree.boards.iter().map(|b| BoardEval::new(b, &hands)).collect();
        let n = tree.storage;
        let nodes = tree.nodes.len();
        let same = hands
            .iter()
            .map(|h| hands.iter().map(|o| h.combos.iter().map(|&g| o.local[g as usize]).collect()).collect())
            .collect();
        let mut s = Self {
            same,
            config,
            tree,
            hands,
            boards,
            regrets: vec![0.0; n],
            strat_sum: vec![0.0; n],
            locks: vec![None; nodes],
            gto: None,
            init_len: board.len(),
            total_weight: 0.0,
            iteration: 0,
            exploit: None,
        };
        let init = s.initial_reach();
        let w = s.weight(0, 0, &init);
        s.total_weight = w.iter().zip(&init[0]).map(|(&x, &r)| x * r as f64).sum();
        if s.total_weight <= 0.0 {
            return Err("the ranges block each other completely".into());
        }
        Ok(s)
    }

    pub fn num_players(&self) -> usize {
        self.hands.len()
    }

    pub fn memory_bytes(&self) -> usize {
        self.tree.storage * 8 + self.gto.as_ref().map_or(0, |g| g.len() * 4)
    }

    pub fn initial_reach(&self) -> Reach {
        self.hands.iter().map(|h| h.init.clone()).collect()
    }

    /// The other players, in seat order (the second entry is unused heads-up).
    fn opponents(&self, hero: usize) -> Opps {
        let mut out = [0usize; 2];
        let mut k = 0;
        for p in 0..self.num_players() {
            if p != hero {
                out[k] = p;
                k += 1;
            }
        }
        Opps { ids: out, len: k }
    }

    // ----- strategies ---------------------------------------------------------

    fn slots(&self, node: usize) -> (usize, usize, usize) {
        let n = &self.tree.nodes[node];
        let p = n.player().unwrap();
        (n.offset, n.actions.len(), self.hands[p].len())
    }

    fn current_strategy(&self, node: usize) -> Vec<f32> {
        if let Some(l) = &self.locks[node] {
            return l.clone();
        }
        let (off, na, nh) = self.slots(node);
        let r = &self.regrets[off..off + na * nh];
        let mut out = vec![0f32; na * nh];
        for i in 0..nh {
            let mut sum = 0f32;
            for a in 0..na {
                sum += r[a * nh + i].max(0.0);
            }
            for a in 0..na {
                out[a * nh + i] = if sum > 0.0 { r[a * nh + i].max(0.0) / sum } else { 1.0 / na as f32 };
            }
        }
        out
    }

    fn normalized(sums: &[f32], na: usize, nh: usize) -> Vec<f32> {
        let mut out = vec![0f32; na * nh];
        for i in 0..nh {
            let mut t = 0f32;
            for a in 0..na {
                t += sums[a * nh + i];
            }
            for a in 0..na {
                out[a * nh + i] = if t > 0.0 { sums[a * nh + i] / t } else { 1.0 / na as f32 };
            }
        }
        out
    }

    /// Average strategy at a decision node, `actions × hands`.
    pub fn average_strategy(&self, node: usize) -> Vec<f32> {
        if let Some(l) = &self.locks[node] {
            return l.clone();
        }
        let (off, na, nh) = self.slots(node);
        Self::normalized(&self.strat_sum[off..off + na * nh], na, nh)
    }

    /// Equilibrium strategy (before profiles were applied).
    pub fn gto_strategy(&self, node: usize) -> Vec<f32> {
        match &self.gto {
            Some(g) => {
                let (off, na, nh) = self.slots(node);
                Self::normalized(&g[off..off + na * nh], na, nh)
            }
            None => self.average_strategy(node),
        }
    }

    fn strategy(&self, node: usize, src: Src) -> Vec<f32> {
        match src {
            Src::Average => self.average_strategy(node),
            Src::Gto => self.gto_strategy(node),
        }
    }

    // ----- terminal values ----------------------------------------------------

    /// Zero hero hands that hold a card dealt after the starting board.
    fn zero_blocked(&self, node: usize, hero: usize, out: &mut [f32]) {
        let n = &self.tree.nodes[node];
        for &c in &n.board[self.init_len..n.board_len as usize] {
            for &i in &self.hands[hero].by_card[c as usize] {
                out[i as usize] = 0.0;
            }
        }
    }

    /// Weight of opponent hand combinations compatible with each hero hand.
    pub fn weight(&self, node: usize, hero: usize, reach: &Reach) -> Vec<f64> {
        self.weight_r(node, hero, borrow(reach))
    }

    fn weight_r(&self, node: usize, hero: usize, reach: R) -> Vec<f64> {
        let mut out = vec![0f64; self.hands[hero].len()];
        let o = self.opponents(hero);
        if o.len() == 1 {
            hu_total(&self.hands[hero], &self.hands[o[0]], reach[o[0]], &mut out);
        } else {
            three_total(
                &self.hands[hero],
                [&self.hands[o[0]], &self.hands[o[1]]],
                [reach[o[0]], reach[o[1]]],
                &mut out,
            );
        }
        let n = &self.tree.nodes[node];
        for &c in &n.board[self.init_len..n.board_len as usize] {
            for &i in &self.hands[hero].by_card[c as usize] {
                out[i as usize] = 0.0;
            }
        }
        out
    }

    fn terminal(&self, node: usize, hero: usize, reach: R) -> Vec<f32> {
        let n = &self.tree.nodes[node];
        let pot = self.tree.pot(node) as f64;
        let c = n.contrib[hero] as f64;
        let nh = self.hands[hero].len();
        let mut out = vec![0f32; nh];
        let hero_in = n.is_active(hero);
        let fold = n.kind == Kind::Fold || !hero_in;
        let u = if hero_in { pot - c } else { -c };
        let o = self.opponents(hero);
        if o.len() == 1 {
            let board = (!fold).then(|| (&self.boards[n.board_id as usize], hero, o[0]));
            hu_terminal(
                &self.hands[hero],
                &self.hands[o[0]],
                &self.same[hero][o[0]],
                reach[o[0]],
                board,
                pot,
                c,
                u,
                &mut out,
            );
        } else {
            let total = self.weight_r(node, hero, reach);
            if fold {
                for i in 0..nh {
                    out[i] = (u * total[i]) as f32;
                }
            } else {
                let mut share = vec![0f64; nh];
                three_share(
                    &self.hands[hero],
                    hero,
                    [&self.hands[o[0]], &self.hands[o[1]]],
                    [o[0], o[1]],
                    [reach[o[0]], reach[o[1]]],
                    [!n.is_active(o[0]), !n.is_active(o[1])],
                    &self.boards[n.board_id as usize],
                    &mut share,
                );
                for i in 0..nh {
                    out[i] = (pot * share[i] - c * total[i]) as f32;
                }
            }
        }
        self.zero_blocked(node, hero, &mut out);
        out
    }

    /// Reach vectors after dealing `card`.
    fn deal(&self, reach: R, card: u8) -> Reach {
        (0..self.num_players())
            .map(|p| {
                let mut v = reach[p].to_vec();
                for &i in &self.hands[p].by_card[card as usize] {
                    v[i as usize] = 0.0;
                }
                v
            })
            .collect()
    }

    fn chance_factor(&self, node: usize) -> f32 {
        let n = &self.tree.nodes[node];
        1.0 / (52 - n.board_len as usize - 2 * self.num_players()) as f32
    }

    /// Short-cuts shared by every traversal: terminals and a hero who already
    /// folded. (Branches no opponent reaches are pruned where reach is scaled.)
    fn leaf(&self, node: usize, hero: usize, reach: R) -> Option<Vec<f32>> {
        let n = &self.tree.nodes[node];
        if matches!(n.kind, Kind::Fold | Kind::Showdown) || !n.is_active(hero) {
            return Some(self.terminal(node, hero, reach));
        }
        None
    }

    /// Sum the children of a chance node, each evaluated by `f` on its dealt reach.
    fn chance<F>(&self, node: usize, reach: R, nh: usize, f: F) -> Vec<f32>
    where
        F: Fn(usize, R) -> Vec<f32> + Send + Sync,
    {
        let n = &self.tree.nodes[node];
        let vals = map_children(n.children.len(), |a| {
            let r = self.deal(reach, n.actions[a].amount as u8);
            f(n.children[a] as usize, borrow(&r))
        });
        let fct = self.chance_factor(node);
        let mut value = vec![0f32; nh];
        for v in vals {
            for i in 0..nh {
                value[i] += v[i];
            }
        }
        value.iter_mut().for_each(|x| *x *= fct);
        value
    }

    /// `reach` with player `q`'s vector scaled by action `a` of `sigma`.
    fn scaled(reach: R<'_>, q: usize, sigma: &[f32], a: usize) -> Vec<f32> {
        let n = reach[q].len();
        reach[q].iter().zip(&sigma[a * n..(a + 1) * n]).map(|(&r, &s)| r * s).collect()
    }

    // ----- CFR ----------------------------------------------------------------

    fn cfr(&self, st: &Storage, node: usize, hero: usize, reach: R, disc: &Discount) -> Vec<f32> {
        if let Some(v) = self.leaf(node, hero, reach) {
            return v;
        }
        let nh = self.hands[hero].len();
        let n = &self.tree.nodes[node];
        match n.kind {
            Kind::Chance => self.chance(node, reach, nh, |child, r| self.cfr(st, child, hero, r, disc)),
            Kind::Decision(q) => {
                let q = q as usize;
                let sigma = self.current_strategy(node);
                let na = n.actions.len();
                let mut value = vec![0f32; nh];
                if q == hero {
                    let mut child_vals = Vec::with_capacity(na);
                    for a in 0..na {
                        let rh = Self::scaled(reach, hero, &sigma, a);
                        let mut r = reach;
                        r[hero] = &rh;
                        child_vals.push(self.cfr(st, n.children[a] as usize, hero, r, disc));
                    }
                    for a in 0..na {
                        for i in 0..nh {
                            value[i] += sigma[a * nh + i] * child_vals[a][i];
                        }
                    }
                    if self.locks[node].is_none() {
                        // SAFETY: this node's slice is touched by no other part of the traversal.
                        let (regrets, sums) = unsafe {
                            (
                                std::slice::from_raw_parts_mut(st.regrets.add(n.offset), na * nh),
                                std::slice::from_raw_parts_mut(st.sums.add(n.offset), na * nh),
                            )
                        };
                        for a in 0..na {
                            for i in 0..nh {
                                let k = a * nh + i;
                                let r = regrets[k];
                                let r = if r > 0.0 { r * disc.pos } else { r * disc.neg };
                                regrets[k] = r + child_vals[a][i] - value[i];
                                sums[k] = sums[k] * disc.strat + reach[hero][i] * sigma[k];
                            }
                        }
                    }
                } else {
                    // No pruning of branches the opponent never takes: every node must be
                    // visited each iteration so DCFR's discounts stay in step. Skipping them
                    // left stale averages behind rarely-used all-ins and stalled convergence.
                    for a in 0..na {
                        let rq = Self::scaled(reach, q, &sigma, a);
                        let mut r = reach;
                        r[q] = &rq;
                        let v = self.cfr(st, n.children[a] as usize, hero, r, disc);
                        for i in 0..nh {
                            value[i] += v[i];
                        }
                    }
                }
                value
            }
            _ => unreachable!(),
        }
    }

    /// Run `iters` more iterations. With profiles applied only the hero learns;
    /// everyone else keeps the strategy they were locked to.
    pub fn run(&mut self, iters: u32) {
        let init = self.initial_reach();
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
            let learners: Vec<usize> = match &self.exploit {
                Some(e) => vec![e.hero],
                None => (0..self.num_players()).collect(),
            };
            let st = Storage {
                regrets: self.regrets.as_mut_ptr(),
                sums: self.strat_sum.as_mut_ptr(),
            };
            for p in learners {
                self.cfr(&st, 0, p, borrow(&init), &disc);
            }
            if let Some(e) = &mut self.exploit {
                e.iterations += 1;
            }
        }
    }

    // ----- best response and evaluation ----------------------------------------

    fn best_response(&self, node: usize, hero: usize, reach: R) -> Vec<f32> {
        if let Some(v) = self.leaf(node, hero, reach) {
            return v;
        }
        let nh = self.hands[hero].len();
        let n = &self.tree.nodes[node];
        match n.kind {
            Kind::Chance => self.chance(node, reach, nh, |child, r| self.best_response(child, hero, r)),
            Kind::Decision(q) => {
                let q = q as usize;
                if q == hero {
                    let mut value = vec![f32::NEG_INFINITY; nh];
                    for &child in &n.children {
                        let v = self.best_response(child as usize, hero, reach);
                        for i in 0..nh {
                            value[i] = value[i].max(v[i]);
                        }
                    }
                    value
                } else {
                    let sigma = self.average_strategy(node);
                    let mut value = vec![0f32; nh];
                    for (a, &child) in n.children.iter().enumerate() {
                        let rq = Self::scaled(reach, q, &sigma, a);
                        if zeros(&rq) {
                            continue;
                        }
                        let mut r = reach;
                        r[q] = &rq;
                        let v = self.best_response(child as usize, hero, r);
                        for i in 0..nh {
                            value[i] += v[i];
                        }
                    }
                    value
                }
            }
            _ => unreachable!(),
        }
    }

    /// Counterfactual values for `hero` with the hero playing `src` and everyone
    /// else their average strategy. When `actions` is set and the hero acts at
    /// `node`, also returns each action's values.
    pub fn evaluate(&self, node: usize, hero: usize, reach: &Reach, src: Src, actions: Option<&mut Vec<Vec<f32>>>) -> Vec<f32> {
        self.eval_r(node, hero, borrow(reach), src, actions)
    }

    fn eval_r(&self, node: usize, hero: usize, reach: R, src: Src, actions: Option<&mut Vec<Vec<f32>>>) -> Vec<f32> {
        if let Some(v) = self.leaf(node, hero, reach) {
            if let Some(acts) = actions {
                *acts = vec![v.clone(); self.tree.nodes[node].actions.len()];
            }
            return v;
        }
        let nh = self.hands[hero].len();
        let n = &self.tree.nodes[node];
        match n.kind {
            Kind::Chance => self.chance(node, reach, nh, |child, r| self.eval_r(child, hero, r, src, None)),
            Kind::Decision(q) => {
                let q = q as usize;
                let sigma = if q == hero { self.strategy(node, src) } else { self.average_strategy(node) };
                let mut value = vec![0f32; nh];
                let mut per_action = Vec::new();
                for (a, &child) in n.children.iter().enumerate() {
                    if q == hero {
                        let v = self.eval_r(child as usize, hero, reach, src, None);
                        for i in 0..nh {
                            value[i] += sigma[a * nh + i] * v[i];
                        }
                        per_action.push(v);
                    } else {
                        let rq = Self::scaled(reach, q, &sigma, a);
                        if zeros(&rq) {
                            continue;
                        }
                        let mut r = reach;
                        r[q] = &rq;
                        let v = self.eval_r(child as usize, hero, r, src, None);
                        for i in 0..nh {
                            value[i] += v[i];
                        }
                    }
                }
                if let Some(acts) = actions {
                    *acts = per_action;
                }
                value
            }
            _ => unreachable!(),
        }
    }

    fn mean(&self, hero: usize, v: &[f32]) -> f64 {
        v.iter()
            .zip(&self.hands[hero].init)
            .map(|(&x, &r)| x as f64 * r as f64)
            .sum::<f64>()
            / self.total_weight
    }

    /// Value (bb) of `hero` from the start of the spot.
    pub fn value(&self, hero: usize, src: Src) -> f64 {
        let init = self.initial_reach();
        self.mean(hero, &self.evaluate(0, hero, &init, src, None))
    }

    pub fn exploitability(&self) -> Exploitability {
        let init = self.initial_reach();
        let np = self.num_players();
        let mut gain = vec![0f64; np];
        let mut value = vec![0f64; np];
        for p in 0..np {
            value[p] = self.mean(p, &self.evaluate(0, p, &init, Src::Average, None));
            if self.exploit.as_ref().is_some_and(|e| e.hero != p) {
                continue;
            }
            let br = self.mean(p, &self.best_response(0, p, borrow(&init)));
            gain[p] = (br - value[p]).max(0.0);
        }
        let x = match &self.exploit {
            Some(e) => gain[e.hero],
            None => gain.iter().sum::<f64>() / np as f64,
        };
        Exploitability {
            mbb_per_hand: x * 1000.0,
            pct_pot: x / self.config.pot as f64 * 100.0,
            gain,
            value,
        }
    }

    /// Every player's reach at `id` under the average strategies.
    pub fn reach_at(&self, id: usize) -> Reach {
        let mut r = self.initial_reach();
        for (node, a) in self.tree.path(id) {
            let n = &self.tree.nodes[node];
            match n.kind {
                Kind::Decision(q) => {
                    let q = q as usize;
                    let sigma = self.average_strategy(node);
                    let nq = self.hands[q].len();
                    for i in 0..nq {
                        r[q][i] *= sigma[a * nq + i];
                    }
                }
                Kind::Chance => r = self.deal(borrow(&r), n.actions[a].amount as u8),
                _ => {}
            }
        }
        r
    }

    // ----- profiles -------------------------------------------------------------

    /// Strength of each of `p`'s hands on `node`'s board (0 for hands that conflict).
    pub fn strengths(&self, node: usize, p: usize) -> Vec<f32> {
        let n = &self.tree.nodes[node];
        let board = &n.board[..n.board_len as usize];
        let mask = n.board_mask();
        let mut cards = [0u8; 7];
        cards[2..2 + board.len()].copy_from_slice(board);
        let len = 2 + board.len();
        self.hands[p]
            .cards
            .iter()
            .map(|&(a, b)| {
                if (1u64 << a | 1u64 << b) & mask != 0 {
                    return 0.0;
                }
                cards[0] = a;
                cards[1] = b;
                (evaluate(&cards[..len]) + 1) as f32
            })
            .collect()
    }

    /// Lock every non-hero player with a profile to that profile applied to the
    /// equilibrium, then let the hero adjust. Call again to change profiles.
    pub fn apply_profiles(&mut self, hero: usize, tendencies: &[Tendency]) {
        match &self.gto {
            Some(g) => self.strat_sum.copy_from_slice(g),
            None => self.gto = Some(self.strat_sum.clone()),
        }
        self.locks = vec![None; self.tree.nodes.len()];
        for v in 0..self.num_players() {
            let t = tendencies.get(v).copied().unwrap_or_default();
            if v == hero || t.is_balanced() {
                continue;
            }
            let mut stack = vec![(0usize, self.hands[v].init.clone())];
            while let Some((node, reach)) = stack.pop() {
                let n = &self.tree.nodes[node];
                match n.kind {
                    Kind::Decision(q) if q as usize == v => {
                        let mut s = self.gto_strategy(node);
                        let moves: Vec<Move> = n.actions.iter().map(|a| to_move(a.kind)).collect();
                        let strength = self.strengths(node, v);
                        profile::apply(t, &moves, &mut s, &reach, &strength);
                        let nv = reach.len();
                        for (a, &child) in n.children.iter().enumerate() {
                            let r: Vec<f32> = (0..nv).map(|i| reach[i] * s[a * nv + i]).collect();
                            if !zeros(&r) {
                                stack.push((child as usize, r));
                            }
                        }
                        self.locks[node] = Some(s);
                    }
                    Kind::Decision(_) => {
                        for &child in &n.children {
                            stack.push((child as usize, reach.clone()));
                        }
                    }
                    Kind::Chance => {
                        for (a, &child) in n.children.iter().enumerate() {
                            let mut r = reach.clone();
                            for &i in &self.hands[v].by_card[n.actions[a].amount as usize] {
                                r[i as usize] = 0.0;
                            }
                            stack.push((child as usize, r));
                        }
                    }
                    _ => {}
                }
            }
        }
        // The hero starts averaging afresh; regrets carry over as a warm start.
        for (id, n) in self.tree.nodes.iter().enumerate() {
            if n.player() == Some(hero) {
                let (off, na, nh) = self.slots(id);
                self.strat_sum[off..off + na * nh].iter_mut().for_each(|x| *x = 0.0);
            }
        }
        self.exploit = Some(ExploitInfo {
            hero,
            tendencies: tendencies.to_vec(),
            iterations: 0,
            gto_value: 0.0,
        });
        let gv = self.value(hero, Src::Gto);
        if let Some(e) = &mut self.exploit {
            e.gto_value = gv;
        }
    }

    /// Back to the equilibrium.
    pub fn clear_profiles(&mut self) {
        if let Some(g) = self.gto.take() {
            self.strat_sum = g;
        }
        self.locks = vec![None; self.tree.nodes.len()];
        self.exploit = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::PostflopConfig;
    use poker_core::profile::Profile;

    /// The classic river toy game (The Mathematics of Poker, ch. 14): the bettor
    /// has the nuts or air, the caller a single bluff-catcher. With a pot-sized bet
    /// the bettor bluffs one combo for every two value combos and the caller calls
    /// half the time.
    fn toy() -> PostflopConfig {
        PostflopConfig {
            players: vec!["OOP".into(), "IP".into()],
            // QQ beats air and loses to AA. The board blocks no hand.
            ranges: vec!["QQ".into(), "AA,65s".into()],
            board: "Ks Td 7h 4c 2d".into(),
            pot: 10.0,
            stack: 100.0,
            bet_sizes: [vec![], vec![], vec![1.0]],
            raise_sizes: [vec![], vec![], vec![]],
            max_raises: 0,
            allow_allin: false,
            ..Default::default()
        }
    }

    fn freq(s: &PostflopSolver, node: usize, a: usize, reach: &[f32]) -> f64 {
        let sigma = s.average_strategy(node);
        let nh = reach.len();
        let (mut num, mut den) = (0f64, 0f64);
        for i in 0..nh {
            num += (reach[i] * sigma[a * nh + i]) as f64;
            den += reach[i] as f64;
        }
        num / den
    }

    #[test]
    fn river_toy_game_matches_theory() {
        let mut s = PostflopSolver::new(toy(), 64).unwrap();
        s.run(3000);
        let e = s.exploitability();
        assert!(e.pct_pot < 0.05, "{e:?}");
        // OOP checks; IP acts.
        let ip = s.tree.nodes[0].children[0] as usize;
        let reach = s.reach_at(ip);
        // IP: AA always bets; 65s bets so that bluffs are 1/3 of the betting range.
        let sigma = s.average_strategy(ip);
        let nh = s.hands[1].len();
        let (mut value, mut bluff) = (0f64, 0f64);
        for i in 0..nh {
            let (a, _) = s.hands[1].cards[i];
            let bet = (reach[1][i] * sigma[nh + i]) as f64;
            if poker_core::card::rank(a) == 12 {
                value += bet;
            } else {
                bluff += bet;
            }
        }
        // 6 AA combos bet; 3 of the 4 65s combos' worth should bluff.
        assert!((value - 6.0).abs() < 0.05, "value {value}");
        assert!((bluff - 3.0).abs() < 0.15, "bluff {bluff}");
        // OOP calls half the time.
        let vs_bet = s.tree.nodes[ip].children[1] as usize;
        let r = s.reach_at(vs_bet);
        let call = freq(&s, vs_bet, 1, &r[0]);
        assert!((call - 0.5).abs() < 0.03, "call {call}");
        // Constant sum: the values add up to the pot.
        let sum: f64 = e.value.iter().sum();
        assert!((sum - 10.0).abs() < 1e-3, "{:?}", e.value);
    }

    #[test]
    fn exploit_calling_station_stops_bluffing() {
        let mut s = PostflopSolver::new(toy(), 64).unwrap();
        s.run(2000);
        let station = Tendency {
            profile: Profile::CallingStation,
            intensity: 1.0,
        };
        s.apply_profiles(1, &[station, Tendency::default()]);
        s.run(1500);
        let ip = s.tree.nodes[0].children[0] as usize;
        let reach = s.reach_at(ip);
        let sigma = s.average_strategy(ip);
        let nh = s.hands[1].len();
        let mut bluff = 0f64;
        for i in 0..nh {
            if poker_core::card::rank(s.hands[1].cards[i].0) != 12 {
                bluff += (reach[1][i] * sigma[nh + i]) as f64;
            }
        }
        assert!(bluff < 0.3, "still bluffing {bluff}");
        let e = s.exploitability();
        let info = s.exploit.as_ref().unwrap();
        assert!(e.value[1] > info.gto_value + 0.1, "{} vs {}", e.value[1], info.gto_value);
        assert!(e.mbb_per_hand < 20.0, "{e:?}");
        s.clear_profiles();
        assert!(s.exploit.is_none());
    }

    #[test]
    fn river_with_all_ins_keeps_converging() {
        // Regression: pruning unreached branches stalled this spot at 0.4% of the pot.
        let cfg = crate::config::presets().into_iter().find(|c| c.id == "srp-river").unwrap();
        let mut s = PostflopSolver::new(cfg, 256).unwrap();
        s.run(1000);
        let e = s.exploitability();
        assert!(e.pct_pot < 0.1, "{e:?}");
    }

    #[test]
    fn three_way_river_is_constant_sum_and_improves() {
        let cfg = crate::config::presets().into_iter().find(|c| c.id == "3way-river").unwrap();
        let mut s = PostflopSolver::new(cfg, 256).unwrap();
        s.run(20);
        let early = s.exploitability();
        s.run(180);
        let late = s.exploitability();
        let sum: f64 = late.value.iter().sum();
        assert!((sum - 7.5).abs() < 2e-3, "{:?}", late.value);
        assert!(late.mbb_per_hand < early.mbb_per_hand, "{early:?} -> {late:?}");
    }
}
