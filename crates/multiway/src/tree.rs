//! Preflop betting tree for two to six players with equal stacks.

use crate::config::MultiwayConfig;
use poker_core::NUM_CLASSES;
use serde::Serialize;

const EPS: f32 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    Fold,
    Check,
    Call,
    Raise,
    AllIn,
}

#[derive(Clone, Debug)]
pub struct Action {
    pub kind: ActionKind,
    /// The player's total contribution after the action (bb).
    pub amount: f32,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Decision(u8),
    /// Everyone else folded.
    Fold,
    /// All-in and called: settled by the cards.
    Showdown,
    /// A called pot that sees a flop: settled by the equity-realization model.
    Flop,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: Kind,
    pub parent: Option<(u32, u8)>,
    pub contrib: Vec<f32>,
    pub active: u8,
    pub actions: Vec<Action>,
    pub children: Vec<u32>,
    pub offset: usize,
}

impl Node {
    pub fn player(&self) -> Option<usize> {
        match self.kind {
            Kind::Decision(p) => Some(p as usize),
            _ => None,
        }
    }

    pub fn is_active(&self, p: usize) -> bool {
        self.active & (1 << p) != 0
    }
}

pub struct Tree {
    pub nodes: Vec<Node>,
    pub storage: usize,
}

#[derive(Clone)]
struct State {
    contrib: Vec<f32>,
    active: u8,
    voluntary: u8,
    raises: u8,
    last_inc: f32,
    callers: u8,
}

struct Builder<'a> {
    cfg: &'a MultiwayConfig,
    n: usize,
    tree: Tree,
    max_nodes: usize,
}

fn fmt_bb(x: f32) -> String {
    let r = (x * 100.0).round() / 100.0;
    if (r - r.round()).abs() < 1e-4 {
        format!("{}", r.round() as i64)
    } else {
        let s = format!("{r:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

impl Tree {
    pub fn build(cfg: &MultiwayConfig, max_nodes: usize) -> Result<Tree, String> {
        let n = cfg.players.len();
        let mut b = Builder {
            cfg,
            n,
            tree: Tree {
                nodes: Vec::new(),
                storage: 0,
            },
            max_nodes,
        };
        let s = State {
            contrib: cfg.posts.clone(),
            active: ((1u16 << n) - 1) as u8,
            voluntary: 0,
            raises: 0,
            last_inc: cfg.big_blind(),
            callers: 0,
        };
        let pending: Vec<usize> = (0..n).collect();
        b.round(s, pending, None)?;
        Ok(b.tree)
    }

    pub fn num_decisions(&self) -> usize {
        self.nodes.iter().filter(|n| n.player().is_some()).count()
    }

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

    pub fn pot(&self, id: usize, dead: f32) -> f32 {
        self.nodes[id].contrib.iter().sum::<f32>() + dead
    }
}

impl Builder<'_> {
    fn can_act(&self, s: &State, p: usize) -> bool {
        s.active & (1 << p) != 0 && s.contrib[p] < self.cfg.stack - EPS
    }

    fn push(&mut self, node: Node) -> Result<u32, String> {
        if self.tree.nodes.len() >= self.max_nodes {
            return Err(format!(
                "This tree has more than {} nodes. Allow fewer raises or sizes, or leave out limps.",
                self.max_nodes
            ));
        }
        self.tree.nodes.push(node);
        Ok((self.tree.nodes.len() - 1) as u32)
    }

    fn leaf(&mut self, s: &State, kind: Kind, parent: Option<(u32, u8)>) -> Result<u32, String> {
        self.push(Node {
            kind,
            parent,
            contrib: s.contrib.clone(),
            active: s.active,
            actions: Vec::new(),
            children: Vec::new(),
            offset: 0,
        })
    }

    fn round(&mut self, s: State, pending: Vec<usize>, parent: Option<(u32, u8)>) -> Result<u32, String> {
        if s.active.count_ones() == 1 {
            return self.leaf(&s, Kind::Fold, parent);
        }
        match pending.first() {
            Some(&p) => self.decision(s, p, pending, parent),
            None => {
                let level = s.contrib.iter().cloned().fold(0.0, f32::max);
                let kind = if level >= self.cfg.stack - EPS { Kind::Showdown } else { Kind::Flop };
                self.leaf(&s, kind, parent)
            }
        }
    }

    fn targets(&self, s: &State, level: f32) -> Vec<f32> {
        let cfg = self.cfg;
        let stack = cfg.stack;
        let extra = cfg.per_caller * s.callers as f32 * level;
        let mut out: Vec<f32> = if s.raises + 1 >= cfg.max_raises {
            vec![stack]
        } else {
            let raw: Vec<f32> = match s.raises {
                0 => cfg.open_sizes.iter().map(|&x| x + cfg.per_caller * s.callers as f32 * cfg.big_blind()).collect(),
                1 => cfg.threebet_sizes.iter().map(|&m| m * level + extra).collect(),
                2 => cfg.fourbet_sizes.iter().map(|&m| m * level + extra).collect(),
                _ => Vec::new(),
            };
            let mut v: Vec<f32> = raw
                .into_iter()
                .map(|t| {
                    let t = t.max(level + s.last_inc);
                    if t >= stack * cfg.allin_threshold {
                        stack
                    } else {
                        (t * 100.0).round() / 100.0
                    }
                })
                .collect();
            if cfg.allow_allin {
                v.push(stack);
            }
            v
        };
        out.iter_mut().for_each(|t| *t = t.min(stack));
        out.sort_by(|a, b| a.partial_cmp(b).unwrap());
        out.dedup_by(|a, b| (*a - *b).abs() < 0.01);
        out.retain(|&t| t > level + EPS);
        out
    }

    fn decision(&mut self, s: State, p: usize, pending: Vec<usize>, parent: Option<(u32, u8)>) -> Result<u32, String> {
        let cfg = self.cfg;
        let stack = cfg.stack;
        let level = s.contrib.iter().cloned().fold(0.0, f32::max);
        let to_call = level - s.contrib[p];
        let others = (0..self.n).any(|q| q != p && self.can_act(&s, q));
        let raise_names = ["Raise", "3-bet", "4-bet", "5-bet", "6-bet", "7-bet"];

        let mut actions = Vec::new();
        if to_call > EPS {
            actions.push(Action {
                kind: ActionKind::Fold,
                amount: s.contrib[p],
                label: "Fold".into(),
            });
            let limp = s.raises == 0;
            let cold = s.raises >= 2 && s.voluntary & (1 << p) == 0 && !cfg.cold_call_3bets;
            if !(limp && !cfg.allow_limp) && !cold {
                let amount = level.min(stack);
                let label = if limp {
                    "Limp".to_string()
                } else if amount >= stack - EPS {
                    "Call all-in".to_string()
                } else {
                    format!("Call {}", fmt_bb(amount))
                };
                actions.push(Action {
                    kind: ActionKind::Call,
                    amount,
                    label,
                });
            }
        } else {
            actions.push(Action {
                kind: ActionKind::Check,
                amount: s.contrib[p],
                label: "Check".into(),
            });
        }
        if others && s.raises < cfg.max_raises && stack - s.contrib[p] > to_call + EPS {
            for t in self.targets(&s, level) {
                let all_in = t >= stack - EPS;
                let label = if all_in {
                    format!("All-in {}", fmt_bb(stack))
                } else {
                    format!("{} {}", raise_names[(s.raises as usize).min(5)], fmt_bb(t))
                };
                actions.push(Action {
                    kind: if all_in { ActionKind::AllIn } else { ActionKind::Raise },
                    amount: t,
                    label,
                });
            }
        }

        let offset = self.tree.storage;
        self.tree.storage += actions.len() * NUM_CLASSES;
        let id = self.push(Node {
            kind: Kind::Decision(p as u8),
            parent,
            contrib: s.contrib.clone(),
            active: s.active,
            actions: actions.clone(),
            children: Vec::new(),
            offset,
        })?;

        for (a, act) in actions.iter().enumerate() {
            let mut ns = s.clone();
            let mut next = pending.clone();
            next.remove(0);
            match act.kind {
                ActionKind::Fold => ns.active &= !(1u8 << p),
                ActionKind::Check => {}
                ActionKind::Call => {
                    ns.contrib[p] = act.amount;
                    ns.voluntary |= 1 << p;
                    ns.callers += 1;
                }
                ActionKind::Raise | ActionKind::AllIn => {
                    ns.last_inc = ns.last_inc.max(act.amount - level);
                    ns.contrib[p] = act.amount;
                    ns.voluntary |= 1 << p;
                    ns.raises += 1;
                    ns.callers = 0;
                    next = (1..self.n).map(|k| (p + k) % self.n).filter(|&q| self.can_act(&ns, q)).collect();
                }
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

    fn preset(id: &str) -> MultiwayConfig {
        presets().into_iter().find(|c| c.id == id).unwrap()
    }

    #[test]
    fn pushfold_three_handed() {
        let t = Tree::build(&preset("3max-pushfold-10"), 100_000).unwrap();
        let labels: Vec<_> = t.nodes[0].actions.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(labels, ["Fold", "All-in 10"]);
        // BTN folds, SB shoves, BB calls: a two-way all-in.
        let sb = t.nodes[0].children[0] as usize;
        let bb = t.nodes[sb].children[1] as usize;
        let call = t.nodes[bb].children[1] as usize;
        assert_eq!(t.nodes[call].kind, Kind::Showdown);
        assert_eq!(t.nodes[call].active, 0b110);
        // Everyone folds to the big blind.
        let folded = t.nodes[sb].children[0] as usize;
        assert_eq!(t.nodes[folded].kind, Kind::Fold);
    }

    #[test]
    fn sizes_and_shape() {
        for p in presets() {
            let t = Tree::build(&p, 2_000_000).unwrap();
            for (i, n) in t.nodes.iter().enumerate() {
                assert!(n.contrib.iter().all(|&c| c <= p.stack + 1e-3));
                assert!(n.children.iter().all(|&c| c as usize > i));
            }
            assert!(t.nodes.len() < 200_000, "{}: {} nodes", p.id, t.nodes.len());
        }
        let t = Tree::build(&preset("3max-100"), 100_000).unwrap();
        let labels: Vec<_> = t.nodes[0].actions.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(labels, ["Fold", "Raise 2.5", "All-in 100"]);
        let sb = t.nodes[0].children[1] as usize;
        let labels: Vec<_> = t.nodes[sb].actions.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(labels, ["Fold", "Call 2.5", "3-bet 8.75", "All-in 100"]);
    }
}
