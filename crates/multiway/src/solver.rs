//! External-sampling Monte Carlo CFR, vectorized over the traverser's 169 classes.
//!
//! Each iteration picks a traverser, deals every other player two cards and a
//! board, then walks the tree: at the traverser's nodes every action is explored
//! for all classes at once; at other players' nodes one action is sampled from
//! that player's current strategy for the hand they were dealt. A class's value
//! sums over its combos that don't touch the dealt cards, which makes card removal
//! exact in expectation. Regrets and averages use linear weights (Linear CFR).

use crate::config::MultiwayConfig;
use crate::tree::{ActionKind, Kind, Tree};
use poker_core::card::Card;
use poker_core::eval::evaluate;
use poker_core::hands::HandClass;
use poker_core::profile::{self, Move, Tendency};
use poker_core::rng::WyRand;
use poker_core::NUM_CLASSES as H;

pub type Row = [f32; H];

/// Iterations per weight step: the weight of an update is `1 + iteration / STEP`.
const STEP: u64 = 256;

#[derive(Clone, Debug, serde::Serialize)]
pub struct ExploitInfo {
    pub hero: usize,
    pub tendencies: Vec<Tendency>,
    pub iterations: u64,
}

/// Dealt cards for one iteration.
struct Deal {
    hole: Vec<(Card, Card)>,
    board: [Card; 5],
    strength: Vec<u32>,
}

/// Per-iteration values for the traverser, keyed by who is still in.
struct Cache {
    traverser: usize,
    /// Number of the traverser's combos per class that avoid the dealt cards.
    comp: Row,
    /// Traverser's strength per combo of each class (0 = conflicts), grouped by class.
    combo_strength: Vec<Vec<u32>>,
    /// `[active mask] → (showdown share sum, realized share sum)` per class.
    by_mask: Vec<Option<Box<(Row, Row)>>>,
}

pub struct MultiwaySolver {
    pub config: MultiwayConfig,
    pub tree: Tree,
    regrets: Vec<f32>,
    strat_sum: Vec<f32>,
    locks: Vec<Option<Vec<f32>>>,
    gto: Option<Vec<f32>>,
    pub iteration: u64,
    rng: WyRand,
    combos: Vec<Vec<(Card, Card)>>,
    /// Equity of each class against a random hand (a static strength order).
    pub strength: Row,
    prev_avg: Vec<f32>,
    pub exploit: Option<ExploitInfo>,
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

impl MultiwaySolver {
    pub fn new(config: MultiwayConfig) -> Result<Self, String> {
        config.validate()?;
        let tree = Tree::build(&config, 300_000)?;
        let n = tree.storage;
        let combos = (0..H).map(|c| HandClass::from_id(c).combos()).collect();
        let eq = preflop::data::equity();
        let w = preflop::data::pair_weights();
        let mut strength = [0f32; H];
        for i in 0..H {
            let (mut num, mut den) = (0f64, 0f64);
            for j in 0..H {
                num += (w[i * H + j] * eq.get(i, j)) as f64;
                den += w[i * H + j] as f64;
            }
            strength[i] = (num / den) as f32;
        }
        let nodes = tree.nodes.len();
        Ok(Self {
            config,
            tree,
            regrets: vec![0.0; n],
            strat_sum: vec![0.0; n],
            locks: vec![None; nodes],
            gto: None,
            iteration: 0,
            rng: WyRand::new(0x5eed),
            combos,
            strength,
            prev_avg: Vec::new(),
            exploit: None,
        })
    }

    pub fn num_players(&self) -> usize {
        self.config.players.len()
    }

    pub fn memory_bytes(&self) -> usize {
        self.tree.storage * 8 + self.gto.as_ref().map_or(0, |g| g.len() * 4)
    }

    // ----- strategies ---------------------------------------------------------

    fn current_row(&self, node: usize, class: usize, out: &mut [f32]) {
        let n = &self.tree.nodes[node];
        let na = n.actions.len();
        if let Some(l) = &self.locks[node] {
            for a in 0..na {
                out[a] = l[a * H + class];
            }
            return;
        }
        let r = &self.regrets[n.offset..n.offset + na * H];
        let mut sum = 0f32;
        for a in 0..na {
            sum += r[a * H + class].max(0.0);
        }
        for a in 0..na {
            out[a] = if sum > 0.0 { r[a * H + class].max(0.0) / sum } else { 1.0 / na as f32 };
        }
    }

    fn current_strategy(&self, node: usize) -> Vec<f32> {
        let na = self.tree.nodes[node].actions.len();
        let mut out = vec![0f32; na * H];
        let mut row = [0f32; 8];
        for c in 0..H {
            self.current_row(node, c, &mut row);
            for a in 0..na {
                out[a * H + c] = row[a];
            }
        }
        out
    }

    fn normalized(sums: &[f32], na: usize) -> Vec<f32> {
        let mut out = vec![0f32; na * H];
        for c in 0..H {
            let t: f32 = (0..na).map(|a| sums[a * H + c]).sum();
            for a in 0..na {
                out[a * H + c] = if t > 0.0 { sums[a * H + c] / t } else { 1.0 / na as f32 };
            }
        }
        out
    }

    pub fn average_strategy(&self, node: usize) -> Vec<f32> {
        if let Some(l) = &self.locks[node] {
            return l.clone();
        }
        let n = &self.tree.nodes[node];
        let na = n.actions.len();
        Self::normalized(&self.strat_sum[n.offset..n.offset + na * H], na)
    }

    pub fn gto_strategy(&self, node: usize) -> Vec<f32> {
        match &self.gto {
            Some(g) => {
                let n = &self.tree.nodes[node];
                let na = n.actions.len();
                Self::normalized(&g[n.offset..n.offset + na * H], na)
            }
            None => self.average_strategy(node),
        }
    }

    /// Each player's per-class reach at every node under the average strategies.
    pub fn reaches(&self) -> Vec<Vec<Row>> {
        let np = self.num_players();
        let mut out = vec![vec![[0f32; H]; np]; self.tree.nodes.len()];
        out[0] = vec![[1f32; H]; np];
        for id in 0..self.tree.nodes.len() {
            let n = &self.tree.nodes[id];
            let Some(p) = n.player() else { continue };
            let sigma = self.average_strategy(id);
            for (a, &child) in n.children.iter().enumerate() {
                let mut r = out[id].clone();
                for c in 0..H {
                    r[p][c] *= sigma[a * H + c];
                }
                out[child as usize] = r;
            }
        }
        out
    }

    // ----- dealing and terminal values ------------------------------------------

    fn deal(&mut self, traverser: Option<usize>) -> Deal {
        let np = self.num_players();
        let mut deck: [Card; 52] = std::array::from_fn(|i| i as Card);
        let mut k = 0;
        let mut take = |rng: &mut WyRand| {
            let r = k + rng.below((52 - k) as u32) as usize;
            deck.swap(k, r);
            k += 1;
            deck[k - 1]
        };
        let mut hole = vec![(0u8, 0u8); np];
        for p in 0..np {
            if Some(p) != traverser {
                hole[p] = (take(&mut self.rng), take(&mut self.rng));
            }
        }
        let board = [0; 5].map(|_| take(&mut self.rng));
        Self::finish_deal(hole, board, traverser)
    }

    fn finish_deal(hole: Vec<(Card, Card)>, board: [Card; 5], traverser: Option<usize>) -> Deal {
        let mut strength = vec![0u32; hole.len()];
        for (p, &(a, b)) in hole.iter().enumerate() {
            if Some(p) == traverser {
                continue;
            }
            strength[p] = evaluate(&[a, b, board[0], board[1], board[2], board[3], board[4]]);
        }
        Deal { hole, board, strength }
    }

    /// Strength of every combo of every class on the board (`evaluate + 1`).
    fn board_strengths(&self, board: &[Card; 5]) -> Vec<Vec<u32>> {
        let b = board;
        let bm = b.iter().fold(0u64, |m, &c| m | (1u64 << c));
        self.combos
            .iter()
            .map(|list| {
                list.iter()
                    .map(|&(x, y)| {
                        if bm & ((1u64 << x) | (1u64 << y)) != 0 {
                            0
                        } else {
                            evaluate(&[x, y, b[0], b[1], b[2], b[3], b[4]]) + 1
                        }
                    })
                    .collect()
            })
            .collect()
    }

    /// Cards everyone but `traverser` holds, plus the board.
    fn mask_without(deal: &Deal, traverser: usize) -> u64 {
        let mut m = deal.board.iter().fold(0u64, |m, &c| m | (1u64 << c));
        for (q, &(a, b)) in deal.hole.iter().enumerate() {
            if q != traverser {
                m |= (1u64 << a) | (1u64 << b);
            }
        }
        m
    }

    fn cache_from(&self, deal: &Deal, traverser: usize, strengths: &[Vec<u32>]) -> Cache {
        let mask = Self::mask_without(deal, traverser);
        let mut comp = [0f32; H];
        let combo_strength = self
            .combos
            .iter()
            .enumerate()
            .map(|(c, list)| {
                list.iter()
                    .zip(&strengths[c])
                    .map(|(&(x, y), &st)| {
                        if mask & ((1u64 << x) | (1u64 << y)) != 0 {
                            0
                        } else {
                            comp[c] += 1.0;
                            st
                        }
                    })
                    .collect()
            })
            .collect();
        Cache {
            traverser,
            comp,
            combo_strength,
            by_mask: vec![None; 256],
        }
    }

    fn cache(&self, deal: &Deal, traverser: usize) -> Cache {
        let strengths = self.board_strengths(&deal.board);
        self.cache_from(deal, traverser, &strengths)
    }

    /// Showdown and realized pot shares, summed over each class's combos.
    fn shares(&self, cache: &mut Cache, deal: &Deal, active: u8) -> (Row, Row) {
        if let Some(v) = &cache.by_mask[active as usize] {
            return **v;
        }
        let p = cache.traverser;
        let cfg = &self.config;
        let ip = *cfg.postflop_order.iter().rev().find(|&&q| active & (1 << q) != 0).unwrap();
        let real = |q: usize| if q == ip { cfg.realization_ip } else { cfg.realization_oop };
        // Strongest opponent hand and the realization they give up when they win.
        let mut best = 0u32;
        let mut at_best = 0f32;
        let mut give_up = 0f32;
        for q in 0..self.num_players() {
            if q == p || active & (1 << q) == 0 {
                continue;
            }
            let s = deal.strength[q] + 1;
            if s > best {
                best = s;
                at_best = 1.0;
                give_up = 1.0 - real(q);
            } else if s == best {
                at_best += 1.0;
                give_up += 1.0 - real(q);
            }
        }
        let (rp, hero_ip) = (real(p), p == ip);
        let mut sd = [0f32; H];
        let mut rl = [0f32; H];
        for c in 0..H {
            for &s in &cache.combo_strength[c] {
                if s == 0 {
                    continue;
                }
                let (e_p, others) = if s > best {
                    (1.0, 0.0)
                } else if s == best {
                    (1.0 / (at_best + 1.0), give_up / (at_best + 1.0))
                } else {
                    (0.0, give_up / at_best)
                };
                sd[c] += e_p;
                rl[c] += e_p * rp + if hero_ip { e_p * (1.0 - rp) + others } else { 0.0 };
            }
        }
        cache.by_mask[active as usize] = Some(Box::new((sd, rl)));
        (sd, rl)
    }

    fn terminal(&self, node: usize, cache: &mut Cache, deal: &Deal) -> Row {
        let n = &self.tree.nodes[node];
        let p = cache.traverser;
        let pot = self.tree.pot(node, self.config.dead_money);
        let c = n.contrib[p];
        let mut out = [0f32; H];
        if !n.is_active(p) || n.kind == Kind::Fold {
            let u = if n.is_active(p) { pot - c } else { -c };
            for i in 0..H {
                out[i] = u * cache.comp[i];
            }
            return out;
        }
        let (sd, rl) = self.shares(cache, deal, n.active);
        let share = if n.kind == Kind::Showdown { &sd } else { &rl };
        for i in 0..H {
            out[i] = pot * share[i] - c * cache.comp[i];
        }
        out
    }

    fn sample_action(&mut self, node: usize, class: usize, avg: bool) -> usize {
        let na = self.tree.nodes[node].actions.len();
        let mut row = [0f32; 8];
        if avg {
            let s = self.average_strategy(node);
            for a in 0..na {
                row[a] = s[a * H + class];
            }
        } else {
            self.current_row(node, class, &mut row);
        }
        let u = (self.rng.next_u64() >> 40) as f32 / (1u64 << 24) as f32;
        let mut acc = 0f32;
        for a in 0..na {
            acc += row[a];
            if u < acc {
                return a;
            }
        }
        na - 1
    }

    // ----- training -------------------------------------------------------------

    fn traverse(&mut self, node: usize, reach: &Row, cache: &mut Cache, deal: &Deal, w: f32) -> Row {
        let p = cache.traverser;
        let n = &self.tree.nodes[node];
        if n.player().is_none() || !n.is_active(p) {
            return self.terminal(node, cache, deal);
        }
        let q = n.player().unwrap();
        if q != p {
            let (a0, a1) = deal.hole[q];
            let cls = HandClass::of_cards(a0, a1).id;
            let a = self.sample_action(node, cls, false);
            let child = self.tree.nodes[node].children[a] as usize;
            return self.traverse(child, reach, cache, deal, w);
        }
        let na = n.actions.len();
        let sigma = self.current_strategy(node);
        let mut vals = Vec::with_capacity(na);
        for a in 0..na {
            let mut r = *reach;
            for c in 0..H {
                r[c] *= sigma[a * H + c];
            }
            let child = self.tree.nodes[node].children[a] as usize;
            vals.push(self.traverse(child, &r, cache, deal, w));
        }
        let mut value = [0f32; H];
        for a in 0..na {
            for c in 0..H {
                value[c] += sigma[a * H + c] * vals[a][c];
            }
        }
        if self.locks[node].is_none() {
            let off = self.tree.nodes[node].offset;
            for a in 0..na {
                for c in 0..H {
                    let k = off + a * H + c;
                    self.regrets[k] += w * (vals[a][c] - value[c]);
                    self.strat_sum[k] += w * reach[c] * sigma[a * H + c];
                }
            }
        }
        value
    }

    /// Run `iters` more traversals. One full deal serves every player in turn (each
    /// ignores their own cards), so the board is evaluated once per deal.
    pub fn run(&mut self, iters: u32) {
        let np = self.num_players();
        let ones = [1f32; H];
        let mut left = iters;
        while left > 0 {
            let deal = self.deal(None);
            let strengths = self.board_strengths(&deal.board);
            let players: Vec<usize> = match &self.exploit {
                Some(e) => vec![e.hero],
                None => (0..np).collect(),
            };
            for p in players {
                if left == 0 {
                    break;
                }
                left -= 1;
                let w = (1 + self.iteration / STEP) as f32;
                self.iteration += 1;
                let mut cache = self.cache_from(&deal, p, &strengths);
                self.traverse(0, &ones, &mut cache, &deal, w);
                if let Some(e) = &mut self.exploit {
                    e.iterations += 1;
                }
            }
        }
    }

    /// How much the average strategy moved since the last call, as a reach-weighted
    /// mean absolute change in action frequencies (0..1).
    pub fn movement(&mut self) -> f64 {
        let reaches = self.reaches();
        let mut cur = vec![0f32; self.tree.storage];
        let mut weight = vec![0f32; self.tree.storage];
        for (id, n) in self.tree.nodes.iter().enumerate() {
            let Some(p) = n.player() else { continue };
            let s = self.average_strategy(id);
            let na = n.actions.len();
            cur[n.offset..n.offset + na * H].copy_from_slice(&s);
            for a in 0..na {
                for c in 0..H {
                    weight[n.offset + a * H + c] = reaches[id][p][c] * self.combos[c].len() as f32;
                }
            }
        }
        let out = if self.prev_avg.len() == cur.len() {
            let (mut num, mut den) = (0f64, 0f64);
            for k in 0..cur.len() {
                num += (weight[k] * (cur[k] - self.prev_avg[k]).abs()) as f64;
                den += weight[k] as f64;
            }
            if den > 0.0 {
                num / den * 2.0
            } else {
                0.0
            }
        } else {
            1.0
        };
        self.prev_avg = cur;
        out
    }

    // ----- evaluation by sampling -------------------------------------------------

    /// Sample a deal consistent with each player's range at `node` (player `hero`
    /// left out: their classes are enumerated).
    fn deal_at(&mut self, reach: &[Row], hero: usize) -> Option<Deal> {
        let np = self.num_players();
        'retry: for _ in 0..200 {
            let mut used = 0u64;
            let mut hole = vec![(0u8, 0u8); np];
            for q in 0..np {
                if q == hero {
                    continue;
                }
                let total: f32 = (0..H).map(|c| reach[q][c] * self.combos[c].len() as f32).sum();
                if total <= 0.0 {
                    return None;
                }
                let mut u = (self.rng.next_u64() >> 40) as f32 / (1u64 << 24) as f32 * total;
                let mut cls = H - 1;
                for c in 0..H {
                    u -= reach[q][c] * self.combos[c].len() as f32;
                    if u < 0.0 {
                        cls = c;
                        break;
                    }
                }
                let list = &self.combos[cls];
                let (a, b) = list[self.rng.below(list.len() as u32) as usize];
                let m = (1u64 << a) | (1u64 << b);
                if used & m != 0 {
                    continue 'retry;
                }
                used |= m;
                hole[q] = (a, b);
            }
            let mut board = [0u8; 5];
            for slot in board.iter_mut() {
                loop {
                    let c = self.rng.below(52) as u8;
                    if used & (1u64 << c) == 0 {
                        used |= 1u64 << c;
                        *slot = c;
                        break;
                    }
                }
            }
            return Some(Self::finish_deal(hole, board, Some(hero)));
        }
        None
    }

    /// One sampled evaluation: hero plays `hero_gto` (equilibrium) or the average
    /// strategy for all classes, everyone else samples actions from their average.
    fn eval_walk(&mut self, node: usize, cache: &mut Cache, deal: &Deal, hero_gto: bool) -> Row {
        let p = cache.traverser;
        let n = &self.tree.nodes[node];
        if n.player().is_none() || !n.is_active(p) {
            return self.terminal(node, cache, deal);
        }
        let q = n.player().unwrap();
        if q != p {
            let (a0, a1) = deal.hole[q];
            let a = self.sample_action(node, HandClass::of_cards(a0, a1).id, true);
            let child = self.tree.nodes[node].children[a] as usize;
            return self.eval_walk(child, cache, deal, hero_gto);
        }
        let sigma = if hero_gto { self.gto_strategy(node) } else { self.average_strategy(node) };
        let children = self.tree.nodes[node].children.clone();
        let mut value = [0f32; H];
        for (a, &child) in children.iter().enumerate() {
            let v = self.eval_walk(child as usize, cache, deal, hero_gto);
            for c in 0..H {
                value[c] += sigma[a * H + c] * v[c];
            }
        }
        value
    }

    /// Estimated EV (bb, net from the deal) per class for `hero` at `node`, and per
    /// action when the hero acts there. Uses `samples` deals drawn from the ranges
    /// that reach the node.
    pub fn sampled_ev(&mut self, node: usize, hero: usize, samples: u32, reaches: &[Vec<Row>]) -> (Row, Vec<Row>) {
        let n = self.tree.nodes[node].clone();
        let acting = n.player() == Some(hero);
        let na = if acting { n.actions.len() } else { 0 };
        let mut num = [0f64; H];
        let mut num_a = vec![[0f64; H]; na];
        let mut den = [0f64; H];
        for _ in 0..samples {
            let Some(deal) = self.deal_at(&reaches[node], hero) else { break };
            let mut cache = self.cache(&deal, hero);
            if acting {
                let sigma = self.average_strategy(node);
                for a in 0..na {
                    let v = self.eval_walk(n.children[a] as usize, &mut cache, &deal, false);
                    for c in 0..H {
                        num_a[a][c] += v[c] as f64;
                        num[c] += (sigma[a * H + c] * v[c]) as f64;
                    }
                }
            } else {
                let v = self.eval_walk(node, &mut cache, &deal, false);
                for c in 0..H {
                    num[c] += v[c] as f64;
                }
            }
            for c in 0..H {
                den[c] += cache.comp[c] as f64;
            }
        }
        let div = |x: f64, d: f64| if d > 0.0 { (x / d) as f32 } else { 0.0 };
        let ev = std::array::from_fn(|c| div(num[c], den[c]));
        let action_ev = num_a.iter().map(|row| std::array::from_fn(|c| div(row[c], den[c]))).collect();
        (ev, action_ev)
    }

    /// Sums of showdown shares and of compatible combos per class for `hero`
    /// against the players in `active`, over deals drawn from the ranges at `node`.
    pub fn sampled_showdown(&mut self, node: usize, hero: usize, active: u8, samples: u32, reaches: &[Vec<Row>]) -> ([f64; H], [f64; H]) {
        let mut num = [0f64; H];
        let mut den = [0f64; H];
        for _ in 0..samples {
            let Some(deal) = self.deal_at(&reaches[node], hero) else { break };
            let mut cache = self.cache(&deal, hero);
            let (sd, _) = self.shares(&mut cache, &deal, active);
            for c in 0..H {
                num[c] += sd[c] as f64;
                den[c] += cache.comp[c] as f64;
            }
        }
        (num, den)
    }

    /// Hero's value (bb per hand) from the deal, playing the equilibrium and playing
    /// the current average, estimated on the same sampled deals.
    pub fn compare_values(&mut self, hero: usize, samples: u32) -> (f64, f64) {
        let (mut gto, mut now, mut den) = (0f64, 0f64, 0f64);
        for _ in 0..samples {
            let deal = self.deal(Some(hero));
            let mut cache = self.cache(&deal, hero);
            let state = self.rng.clone();
            let g = self.eval_walk(0, &mut cache, &deal, true);
            self.rng = state;
            let v = self.eval_walk(0, &mut cache, &deal, false);
            for c in 0..H {
                gto += g[c] as f64;
                now += v[c] as f64;
                den += cache.comp[c] as f64;
            }
        }
        (gto / den, now / den)
    }

    // ----- profiles ---------------------------------------------------------------

    pub fn apply_profiles(&mut self, hero: usize, tendencies: &[Tendency]) {
        match &self.gto {
            Some(g) => self.strat_sum.copy_from_slice(g),
            None => self.gto = Some(self.strat_sum.clone()),
        }
        self.locks = vec![None; self.tree.nodes.len()];
        let combos: Vec<f32> = self.combos.iter().map(|l| l.len() as f32).collect();
        for v in 0..self.num_players() {
            let t = tendencies.get(v).copied().unwrap_or_default();
            if v == hero || t.is_balanced() {
                continue;
            }
            // Top-down: the locked strategy upstream shapes the range downstream.
            let mut reach = vec![[0f32; H]; self.tree.nodes.len()];
            reach[0] = [1.0; H];
            for id in 0..self.tree.nodes.len() {
                let n = &self.tree.nodes[id];
                let Some(q) = n.player() else { continue };
                let sigma = if q == v {
                    let mut s = self.gto_strategy(id);
                    let moves: Vec<Move> = n.actions.iter().map(|a| to_move(a.kind)).collect();
                    let w: Vec<f32> = (0..H).map(|c| reach[id][c] * combos[c]).collect();
                    profile::apply(t, &moves, &mut s, &w, &self.strength);
                    self.locks[id] = Some(s.clone());
                    Some(s)
                } else {
                    None
                };
                for (a, &child) in n.children.iter().enumerate() {
                    let mut r = reach[id];
                    if let Some(s) = &sigma {
                        for c in 0..H {
                            r[c] *= s[a * H + c];
                        }
                    }
                    reach[child as usize] = r;
                }
            }
        }
        for n in &self.tree.nodes {
            if n.player() == Some(hero) {
                let len = n.actions.len() * H;
                self.strat_sum[n.offset..n.offset + len].iter_mut().for_each(|x| *x = 0.0);
            }
        }
        self.prev_avg.clear();
        self.exploit = Some(ExploitInfo {
            hero,
            tendencies: tendencies.to_vec(),
            iterations: 0,
        });
    }

    pub fn clear_profiles(&mut self) {
        if let Some(g) = self.gto.take() {
            self.strat_sum = g;
        }
        self.locks = vec![None; self.tree.nodes.len()];
        self.exploit = None;
        self.prev_avg.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::presets;
    use poker_core::profile::Profile;

    fn preset(id: &str) -> MultiwayConfig {
        presets().into_iter().find(|c| c.id == id).unwrap()
    }

    /// Combo-weighted frequency of action `a` at `node` over the actor's range.
    fn freq(s: &MultiwaySolver, node: usize, a: usize) -> f64 {
        let reach = s.reaches();
        let p = s.tree.nodes[node].player().unwrap();
        let sigma = s.average_strategy(node);
        let (mut num, mut den) = (0f64, 0f64);
        for c in 0..H {
            let w = (reach[node][p][c] * s.combos[c].len() as f32) as f64;
            num += w * sigma[a * H + c] as f64;
            den += w;
        }
        num / den
    }

    #[test]
    fn heads_up_pushfold_matches_exact_solver() {
        // Same game as preflop's pushfold_10bb test: SB shoves ≈ 58%, BB calls ≈ 37%.
        let mut s = MultiwaySolver::new(preset("hu-pushfold-10")).unwrap();
        s.run(400_000);
        let push = freq(&s, 0, 1);
        let bb = s.tree.nodes[0].children[1] as usize;
        let call = freq(&s, bb, 1);
        assert!((0.53..0.63).contains(&push), "push {push}");
        assert!((0.32..0.42).contains(&call), "call {call}");
    }

    #[test]
    fn three_handed_pushfold_is_sane() {
        let mut s = MultiwaySolver::new(preset("3max-pushfold-10")).unwrap();
        s.run(300_000);
        let btn = freq(&s, 0, 1);
        let sb = s.tree.nodes[0].children[0] as usize;
        let sb_push = freq(&s, sb, 1);
        // The button shoves tighter than the small blind does once the button folds.
        assert!(btn < sb_push, "btn {btn} sb {sb_push}");
        assert!((0.2..0.6).contains(&btn), "btn {btn}");
        // Premium hands always shove, trash never does from the button.
        let sigma = s.average_strategy(0);
        assert!(sigma[H] > 0.95, "AA");
        assert!(sigma[H + 12 * 13 + 7] < 0.1, "72o");
        // Values add up to zero (no dead money).
        let total: f64 = (0..3).map(|p| s.compare_values(p, 20_000).1).sum();
        assert!(total.abs() < 0.15, "{total}");
    }

    #[test]
    fn hero_widens_steals_against_nits() {
        let mut s = MultiwaySolver::new(preset("3max-pushfold-10")).unwrap();
        s.run(200_000);
        let before = freq(&s, 0, 1);
        let nit = Tendency {
            profile: Profile::Nit,
            intensity: 1.0,
        };
        s.apply_profiles(0, &[Tendency::default(), nit, nit]);
        s.run(150_000);
        let after = freq(&s, 0, 1);
        assert!(after > before + 0.1, "{before} -> {after}");
        let (gto, now) = s.compare_values(0, 20_000);
        assert!(now > gto, "{gto} -> {now}");
        s.clear_profiles();
        assert!((freq(&s, 0, 1) - before).abs() < 1e-6);
    }
}
