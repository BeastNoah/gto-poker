//! Postflop betting tree for two or three players, with chance nodes for the turn
//! and river cards.

use crate::config::PostflopConfig;
use serde::Serialize;
use std::collections::HashMap;

pub const MAX_PLAYERS: usize = 3;
const EPS: f32 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    Fold,
    Check,
    Call,
    Bet,
    Raise,
    AllIn,
    /// Chance: a turn or river card. `amount` holds the card.
    Deal,
}

#[derive(Clone, Copy, Debug)]
pub struct Action {
    pub kind: ActionKind,
    /// The player's contribution on this street after the action (bb), or the card dealt.
    pub amount: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Decision(u8),
    Chance,
    /// Everyone but one player folded.
    Fold,
    Showdown,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: Kind,
    pub parent: Option<(u32, u8)>,
    pub board: [u8; 5],
    pub board_len: u8,
    /// Total each player has put in since the start of the spot.
    pub contrib: [f32; MAX_PLAYERS],
    /// What each player has put in on the current street.
    pub street: [f32; MAX_PLAYERS],
    /// Bit `p` set while player `p` has not folded.
    pub active: u8,
    pub actions: Vec<Action>,
    pub children: Vec<u32>,
    /// Offset of this decision node's `actions × hands` block in the solver storage.
    pub offset: usize,
    /// Index into `Tree::boards` for showdown nodes.
    pub board_id: u32,
}

impl Node {
    pub fn player(&self) -> Option<usize> {
        match self.kind {
            Kind::Decision(p) => Some(p as usize),
            _ => None,
        }
    }

    pub fn board_mask(&self) -> u64 {
        self.board[..self.board_len as usize]
            .iter()
            .fold(0u64, |m, &c| m | (1u64 << c))
    }

    pub fn is_active(&self, p: usize) -> bool {
        self.active & (1 << p) != 0
    }
}

pub struct Tree {
    pub nodes: Vec<Node>,
    /// Distinct five-card boards that reach a showdown.
    pub boards: Vec<[u8; 5]>,
    pub storage: usize,
    pub num_players: usize,
    pub start_pot: f32,
    pub stack: f32,
}

#[derive(Clone)]
struct State {
    contrib: [f32; MAX_PLAYERS],
    street: [f32; MAX_PLAYERS],
    active: u8,
    raises: u8,
    last_inc: f32,
    board: [u8; 5],
    board_len: u8,
}

struct Builder<'a> {
    cfg: &'a PostflopConfig,
    n: usize,
    hands: &'a [usize],
    tree: Tree,
    board_ids: HashMap<u64, u32>,
    max_storage: usize,
    max_nodes: usize,
}

#[derive(Debug)]
pub struct TooBig {
    pub nodes: usize,
    pub storage: usize,
}

impl Tree {
    /// Build the tree. `hands[p]` is the number of combos in player `p`'s range,
    /// which sizes the strategy storage; building stops with `TooBig` once storage
    /// passes `max_storage` slots.
    pub fn build(cfg: &PostflopConfig, hands: &[usize], max_storage: usize) -> Result<Tree, TooBig> {
        let board = cfg.board_cards().expect("validated board");
        let n = cfg.players.len();
        let mut b = [0u8; 5];
        b[..board.len()].copy_from_slice(&board);
        let mut builder = Builder {
            cfg,
            n,
            hands,
            tree: Tree {
                nodes: Vec::new(),
                boards: Vec::new(),
                storage: 0,
                num_players: n,
                start_pot: cfg.pot,
                stack: cfg.stack,
            },
            board_ids: HashMap::new(),
            max_storage,
            max_nodes: 4_000_000,
        };
        let state = State {
            contrib: [0.0; MAX_PLAYERS],
            street: [0.0; MAX_PLAYERS],
            active: ((1u16 << n) - 1) as u8,
            raises: 0,
            last_inc: 0.0,
            board: b,
            board_len: board.len() as u8,
        };
        let pending = builder.actors_from(&state, 0, None);
        builder.round(state, pending, None)?;
        Ok(builder.tree)
    }

    pub fn num_decisions(&self) -> usize {
        self.nodes.iter().filter(|n| matches!(n.kind, Kind::Decision(_))).count()
    }

    pub fn pot(&self, node: usize) -> f32 {
        self.start_pot + self.nodes[node].contrib.iter().sum::<f32>()
    }

    /// Path of `(node, action)` pairs from the root to `id`.
    pub fn path(&self, id: usize) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut cur = id;
        while let Some((p, a)) = self.nodes[cur].parent {
            out.push((p as usize, a as usize));
            cur = p as usize;
        }
        out.reverse();
        out
    }

    pub fn action_label(&self, node: usize, a: usize) -> String {
        let n = &self.nodes[node];
        let act = n.actions[a];
        match act.kind {
            ActionKind::Fold => "Fold".into(),
            ActionKind::Check => "Check".into(),
            ActionKind::Call => {
                let p = n.player().unwrap_or(0);
                if act.amount - n.street[p] + n.contrib[p] >= self.stack - EPS {
                    "Call all-in".into()
                } else {
                    format!("Call {}", fmt_bb(act.amount - n.street[p]))
                }
            }
            ActionKind::Bet => format!("Bet {}", fmt_bb(act.amount)),
            ActionKind::Raise => format!("Raise to {}", fmt_bb(act.amount)),
            ActionKind::AllIn => {
                let p = n.player().unwrap_or(0);
                format!("All-in {}", fmt_bb(self.stack - n.contrib[p] + n.street[p]))
            }
            ActionKind::Deal => poker_core::card::to_string(act.amount as u8),
        }
    }
}

pub fn fmt_bb(x: f32) -> String {
    let r = (x * 100.0).round() / 100.0;
    if (r - r.round()).abs() < 1e-4 {
        format!("{}", r.round() as i64)
    } else {
        let s = format!("{r:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

impl Builder<'_> {
    fn stack_left(&self, s: &State, p: usize) -> f32 {
        (self.cfg.stack - s.contrib[p]).max(0.0)
    }

    fn can_act(&self, s: &State, p: usize) -> bool {
        s.active & (1 << p) != 0 && self.stack_left(s, p) > EPS
    }

    /// Players who still need to act, in order, starting after `after` (or from
    /// the first seat when `None`), excluding `skip`.
    fn actors_from(&self, s: &State, start: usize, skip: Option<usize>) -> Vec<usize> {
        (0..self.n)
            .map(|k| (start + k) % self.n)
            .filter(|&p| Some(p) != skip && self.can_act(s, p))
            .collect()
    }

    fn push(&mut self, node: Node) -> Result<u32, TooBig> {
        if self.tree.nodes.len() >= self.max_nodes || self.tree.storage > self.max_storage {
            return Err(TooBig {
                nodes: self.tree.nodes.len(),
                storage: self.tree.storage,
            });
        }
        self.tree.nodes.push(node);
        Ok((self.tree.nodes.len() - 1) as u32)
    }

    fn base_node(&self, s: &State, kind: Kind, parent: Option<(u32, u8)>) -> Node {
        Node {
            kind,
            parent,
            board: s.board,
            board_len: s.board_len,
            contrib: s.contrib,
            street: s.street,
            active: s.active,
            actions: Vec::new(),
            children: Vec::new(),
            offset: 0,
            board_id: u32::MAX,
        }
    }

    fn round(&mut self, s: State, pending: Vec<usize>, parent: Option<(u32, u8)>) -> Result<u32, TooBig> {
        if s.active.count_ones() == 1 {
            let node = self.base_node(&s, Kind::Fold, parent);
            return self.push(node);
        }
        match pending.first() {
            None => self.end_round(s, parent),
            Some(&p) => self.decision(s, p, pending, parent),
        }
    }

    fn end_round(&mut self, s: State, parent: Option<(u32, u8)>) -> Result<u32, TooBig> {
        if s.board_len == 5 {
            let mask = s.board.iter().fold(0u64, |m, &c| m | (1u64 << c));
            let next = self.tree.boards.len() as u32;
            let id = *self.board_ids.entry(mask).or_insert(next);
            if id == next {
                self.tree.boards.push(s.board);
            }
            let mut node = self.base_node(&s, Kind::Showdown, parent);
            node.board_id = id;
            return self.push(node);
        }
        let can = (0..self.n).filter(|&p| self.can_act(&s, p)).count();
        let id = self.push(self.base_node(&s, Kind::Chance, parent))?;
        let mask = s.board[..s.board_len as usize]
            .iter()
            .fold(0u64, |m, &c| m | (1u64 << c));
        for card in 0..52u8 {
            if mask & (1 << card) != 0 {
                continue;
            }
            let mut ns = s.clone();
            ns.board[ns.board_len as usize] = card;
            ns.board_len += 1;
            let a = self.tree.nodes[id as usize].actions.len() as u8;
            self.tree.nodes[id as usize].actions.push(Action {
                kind: ActionKind::Deal,
                amount: card as f32,
            });
            let child = if can <= 1 {
                // Nobody can bet any more: deal straight to the river.
                self.end_round(ns, Some((id, a)))?
            } else {
                ns.street = [0.0; MAX_PLAYERS];
                ns.raises = 0;
                ns.last_inc = 0.0;
                let pending = self.actors_from(&ns, 0, None);
                self.round(ns, pending, Some((id, a)))?
            };
            self.tree.nodes[id as usize].children.push(child);
        }
        Ok(id)
    }

    fn targets(&self, s: &State, p: usize, facing: bool) -> Vec<f32> {
        let cfg = self.cfg;
        let street = (s.board_len - 3) as usize;
        let pot = self.cfg.pot + s.contrib.iter().sum::<f32>();
        let level = s.street.iter().cloned().fold(0.0, f32::max);
        let left = self.stack_left(s, p);
        let max_target = s.street[p] + left;
        let mut out = Vec::new();
        if facing {
            let to_call = level - s.street[p];
            let after_call = pot + to_call;
            let min_target = level + s.last_inc.max(1.0);
            for &x in &cfg.raise_sizes[street] {
                let mut t = (level + x * after_call).max(min_target);
                if t - s.street[p] >= cfg.allin_threshold * left {
                    t = max_target;
                }
                out.push(t.min(max_target));
            }
        } else {
            for &x in &cfg.bet_sizes[street] {
                let mut t = (x * pot).max(1.0);
                if t >= cfg.allin_threshold * left {
                    t = max_target;
                }
                out.push(t.min(max_target));
            }
        }
        if cfg.allow_allin && (!out.is_empty() || facing) {
            out.push(max_target);
        }
        out.iter_mut().for_each(|t| *t = (*t * 100.0).round() / 100.0);
        out.sort_by(|a, b| a.partial_cmp(b).unwrap());
        out.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        out.retain(|&t| t > level + EPS);
        out
    }

    fn decision(&mut self, s: State, p: usize, pending: Vec<usize>, parent: Option<(u32, u8)>) -> Result<u32, TooBig> {
        let level = s.street.iter().cloned().fold(0.0, f32::max);
        let to_call = level - s.street[p];
        let left = self.stack_left(&s, p);
        let others_can_act = (0..self.n).any(|q| q != p && self.can_act(&s, q));
        let facing = to_call > EPS;

        let mut actions = Vec::new();
        if facing {
            actions.push(Action {
                kind: ActionKind::Fold,
                amount: s.street[p],
            });
            actions.push(Action {
                kind: ActionKind::Call,
                amount: s.street[p] + to_call.min(left),
            });
        } else {
            actions.push(Action {
                kind: ActionKind::Check,
                amount: s.street[p],
            });
        }
        let may_raise = if facing { s.raises < self.cfg.max_raises && left > to_call + EPS } else { true };
        if others_can_act && may_raise {
            for t in self.targets(&s, p, facing) {
                let all_in = t >= s.street[p] + left - EPS;
                let kind = if all_in {
                    ActionKind::AllIn
                } else if facing {
                    ActionKind::Raise
                } else {
                    ActionKind::Bet
                };
                actions.push(Action { kind, amount: t });
            }
        }

        let mut node = self.base_node(&s, Kind::Decision(p as u8), parent);
        node.offset = self.tree.storage;
        node.actions = actions.clone();
        self.tree.storage += actions.len() * self.hands[p];
        let id = self.push(node)?;

        for (a, act) in actions.iter().enumerate() {
            let mut ns = s.clone();
            let mut next = pending.clone();
            next.remove(0);
            match act.kind {
                ActionKind::Fold => {
                    ns.active &= !(1u8 << p);
                }
                ActionKind::Check => {}
                ActionKind::Call => {
                    let add = act.amount - ns.street[p];
                    ns.street[p] = act.amount;
                    ns.contrib[p] += add;
                }
                ActionKind::Bet | ActionKind::Raise | ActionKind::AllIn => {
                    let add = act.amount - ns.street[p];
                    ns.last_inc = ns.last_inc.max(act.amount - level);
                    if facing {
                        ns.raises += 1;
                    }
                    ns.street[p] = act.amount;
                    ns.contrib[p] += add;
                    next = self.actors_from(&ns, (p + 1) % self.n, Some(p));
                }
                ActionKind::Deal => unreachable!(),
            }
            let child = self.round(ns, next, Some((id, a as u8)))?;
            self.tree.nodes[id as usize].children.push(child);
        }
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::presets;

    fn preset(id: &str) -> PostflopConfig {
        presets().into_iter().find(|c| c.id == id).unwrap()
    }

    #[test]
    fn river_tree_shape() {
        let mut cfg = preset("srp-river");
        cfg.bet_sizes[2] = vec![1.0];
        cfg.raise_sizes[2] = vec![];
        cfg.max_raises = 0;
        cfg.allow_allin = false;
        let t = Tree::build(&cfg, &[100, 100], usize::MAX).unwrap();
        // OOP: check / bet. After check IP: check / bet. Facing a bet: fold / call.
        let root = &t.nodes[0];
        assert_eq!(root.actions.len(), 2);
        assert_eq!(t.num_decisions(), 4);
        assert_eq!(t.boards.len(), 1);
        assert_eq!(t.action_label(0, 1), "Bet 5.5");
        let vs_bet = &t.nodes[root.children[1] as usize];
        assert_eq!(vs_bet.player(), Some(1));
        assert_eq!(t.action_label(root.children[1] as usize, 1), "Call 5.5");
        // Contributions never exceed the stack, and children follow parents.
        for (i, n) in t.nodes.iter().enumerate() {
            assert!(n.contrib.iter().all(|&c| c <= cfg.stack + 1e-3));
            assert!(n.children.iter().all(|&c| c as usize > i));
        }
    }

    #[test]
    fn turn_tree_deals_rivers() {
        let cfg = preset("srp-turn");
        let t = Tree::build(&cfg, &[100, 100], usize::MAX).unwrap();
        assert_eq!(t.boards.len(), 48);
        let chance = t.nodes.iter().filter(|n| n.kind == Kind::Chance).count();
        assert!(chance > 0);
        for n in t.nodes.iter().filter(|n| n.kind == Kind::Chance) {
            assert_eq!(n.children.len(), 48);
        }
    }

    #[test]
    fn three_way_round_closes() {
        let cfg = preset("3way-river");
        let t = Tree::build(&cfg, &[50, 50, 50], usize::MAX).unwrap();
        // Check, check, check reaches a showdown with everyone in.
        let mut cur = 0usize;
        for _ in 0..3 {
            let n = &t.nodes[cur];
            assert_eq!(n.actions[0].kind, ActionKind::Check);
            cur = n.children[0] as usize;
        }
        assert_eq!(t.nodes[cur].kind, Kind::Showdown);
        assert_eq!(t.nodes[cur].active, 0b111);
        // Bet, fold, fold ends the hand.
        let bet = t.nodes[0].children[1] as usize;
        let f1 = t.nodes[bet].children[0] as usize;
        let f2 = t.nodes[f1].children[0] as usize;
        assert_eq!(t.nodes[f2].kind, Kind::Fold);
    }

    #[test]
    fn storage_limit_stops_the_build() {
        let cfg = preset("srp-turn");
        assert!(Tree::build(&cfg, &[500, 500], 10_000).is_err());
    }
}
