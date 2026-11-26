//! Preflop betting tree.

use crate::config::PreflopConfig;
use poker_core::NUM_CLASSES;
use serde::Serialize;

/// Upper bound on actions at one node (fold, call, up to 4 sizes, all-in, spare).
pub const MAX_ACTIONS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    Fold,
    Check,
    Call,
    Raise,
    AllIn,
}

#[derive(Clone, Debug, Serialize)]
pub struct Action {
    pub kind: ActionKind,
    /// Player's total contribution after taking the action (bb).
    pub amount: f32,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terminal {
    Fold {
        folder: usize,
    },
    /// Both players all-in: settled by raw preflop equity.
    Showdown,
    /// A call that is not all-in: settled by the equity-realization model.
    Flop,
}

#[derive(Clone, Debug)]
pub struct Node {
    /// Acting player (decision nodes only).
    pub player: Option<usize>,
    pub terminal: Option<Terminal>,
    pub contrib: [f32; 2],
    pub pot: f32,
    pub raises: u8,
    pub actions: Vec<Action>,
    pub children: Vec<usize>,
    pub parent: Option<(usize, usize)>,
    /// Offset of this node's `actions × 169` block in the strategy storage.
    pub offset: usize,
}

#[derive(Clone, Debug)]
pub struct Tree {
    pub nodes: Vec<Node>,
    /// Total number of `f32` slots needed for per-action, per-class storage.
    pub storage: usize,
}

impl Tree {
    pub fn build(cfg: &PreflopConfig) -> Self {
        let mut b = Builder {
            cfg,
            tree: Tree {
                nodes: Vec::new(),
                storage: 0,
            },
        };
        b.decision(
            0,
            cfg.blinds,
            0,
            (cfg.blinds[1] - cfg.blinds[0]).max(cfg.blinds[1]),
            None,
            false,
        );
        b.tree
    }

    pub fn num_decisions(&self) -> usize {
        self.nodes.iter().filter(|n| n.player.is_some()).count()
    }

    pub fn num_terminals(&self) -> usize {
        self.nodes.iter().filter(|n| n.terminal.is_some()).count()
    }

    /// Human-readable action line leading to `node`, e.g. `SB Raise 2.5 · BB 3-bet 10`.
    pub fn line(&self, node: usize, players: &[String; 2]) -> String {
        let mut parts = Vec::new();
        let mut cur = node;
        while let Some((parent, a)) = self.nodes[cur].parent {
            let p = self.nodes[parent].player.unwrap_or(0);
            parts.push(format!(
                "{} {}",
                players[p], self.nodes[parent].actions[a].label
            ));
            cur = parent;
        }
        parts.reverse();
        parts.join(" · ")
    }
}

struct Builder<'a> {
    cfg: &'a PreflopConfig,
    tree: Tree,
}

fn round2(x: f32) -> f32 {
    (x * 100.0).round() / 100.0
}

fn fmt_bb(x: f32) -> String {
    let r = round2(x);
    if (r - r.round()).abs() < 1e-4 {
        format!("{}", r.round() as i64)
    } else {
        let s = format!("{r:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

impl Builder<'_> {
    fn push(&mut self, node: Node) -> usize {
        self.tree.nodes.push(node);
        self.tree.nodes.len() - 1
    }

    fn terminal(
        &mut self,
        t: Terminal,
        contrib: [f32; 2],
        raises: u8,
        parent: (usize, usize),
    ) -> usize {
        let pot = contrib[0] + contrib[1] + self.cfg.dead_money;
        self.push(Node {
            player: None,
            terminal: Some(t),
            contrib,
            pot,
            raises,
            actions: Vec::new(),
            children: Vec::new(),
            parent: Some(parent),
            offset: 0,
        })
    }

    /// Raise-to candidates for player `p` given the bet faced.
    fn raise_targets(&self, raises: u8, limped: bool, bet: f32, min_inc: f32) -> Vec<f32> {
        let cfg = self.cfg;
        let stack = cfg.stack;
        let raw: Vec<f32> = match raises {
            0 if limped => cfg.limp_raise_sizes.clone(),
            0 => cfg.open_sizes.clone(),
            1 => cfg.threebet_sizes.iter().map(|m| m * bet).collect(),
            2 => cfg.fourbet_sizes.iter().map(|m| m * bet).collect(),
            3 => cfg.fivebet_sizes.iter().map(|m| m * bet).collect(),
            _ => Vec::new(),
        };
        let mut out: Vec<f32> = Vec::new();
        for s in raw {
            let mut s = round2(s.max(bet + min_inc));
            if s >= stack * cfg.allin_threshold || s >= stack {
                s = stack;
            }
            out.push(s);
        }
        if cfg.allow_allin {
            out.push(stack);
        }
        out.sort_by(|a, b| a.partial_cmp(b).unwrap());
        out.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
        out.retain(|&s| s > bet + 1e-6);
        out
    }

    fn decision(
        &mut self,
        p: usize,
        contrib: [f32; 2],
        raises: u8,
        min_inc: f32,
        parent: Option<(usize, usize)>,
        limped: bool,
    ) -> usize {
        let cfg = self.cfg;
        let o = 1 - p;
        let stack = cfg.stack;
        let bet = contrib[0].max(contrib[1]);
        let to_call = bet - contrib[p];

        let mut actions: Vec<Action> = Vec::new();
        if to_call > 1e-6 {
            actions.push(Action {
                kind: ActionKind::Fold,
                amount: contrib[p],
                label: "Fold".into(),
            });
            let is_limp = raises == 0 && p == 0;
            if !is_limp || cfg.allow_limp {
                let all_in = bet >= stack - 1e-6;
                let label = if is_limp {
                    "Limp".to_string()
                } else if all_in {
                    "Call all-in".to_string()
                } else {
                    format!("Call {}", fmt_bb(bet))
                };
                actions.push(Action {
                    kind: ActionKind::Call,
                    amount: bet,
                    label,
                });
            }
        } else {
            actions.push(Action {
                kind: ActionKind::Check,
                amount: contrib[p],
                label: "Check".into(),
            });
        }
        if bet < stack - 1e-6 {
            for s in self.raise_targets(raises, limped, bet, min_inc) {
                let all_in = s >= stack - 1e-6;
                let name = match raises {
                    1 => "3-bet",
                    2 => "4-bet",
                    3 => "5-bet",
                    _ => "Raise",
                };
                let (kind, label) = if all_in {
                    (ActionKind::AllIn, format!("All-in {}", fmt_bb(stack)))
                } else {
                    (ActionKind::Raise, format!("{name} {}", fmt_bb(s)))
                };
                actions.push(Action {
                    kind,
                    amount: s,
                    label,
                });
            }
        }
        actions.truncate(MAX_ACTIONS);

        let offset = self.tree.storage;
        self.tree.storage += actions.len() * NUM_CLASSES;
        let id = self.push(Node {
            player: Some(p),
            terminal: None,
            contrib,
            pot: contrib[0] + contrib[1] + cfg.dead_money,
            raises,
            actions: actions.clone(),
            children: Vec::new(),
            parent,
            offset,
        });

        for (a, act) in actions.iter().enumerate() {
            let mut c = contrib;
            let child = match act.kind {
                ActionKind::Fold => self.terminal(Terminal::Fold { folder: p }, c, raises, (id, a)),
                ActionKind::Check => self.terminal(Terminal::Flop, c, raises, (id, a)),
                ActionKind::Call => {
                    c[p] = act.amount;
                    if act.amount >= stack - 1e-6 {
                        self.terminal(Terminal::Showdown, c, raises, (id, a))
                    } else if raises == 0 && p == 0 {
                        // Limp: the big blind gets the option to check or raise.
                        self.decision(o, c, 0, cfg.blinds[1], Some((id, a)), true)
                    } else {
                        self.terminal(Terminal::Flop, c, raises, (id, a))
                    }
                }
                ActionKind::Raise | ActionKind::AllIn => {
                    c[p] = act.amount;
                    let inc = (act.amount - bet).max(min_inc);
                    self.decision(o, c, raises + 1, inc, Some((id, a)), limped)
                }
            };
            self.tree.nodes[id].children.push(child);
        }
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::presets;

    #[test]
    fn pushfold_tree_shape() {
        let cfg = presets()
            .into_iter()
            .find(|c| c.id == "pushfold-10")
            .unwrap();
        let t = Tree::build(&cfg);
        let root = &t.nodes[0];
        let labels: Vec<_> = root.actions.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(labels, ["Fold", "All-in 10"]);
        let bb = &t.nodes[root.children[1]];
        let labels: Vec<_> = bb.actions.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(labels, ["Fold", "Call all-in"]);
        assert_eq!(t.nodes[bb.children[1]].terminal, Some(Terminal::Showdown));
        assert_eq!(t.num_decisions(), 2);
    }

    #[test]
    fn hu100_tree_is_sane() {
        let cfg = presets().into_iter().find(|c| c.id == "hu-100").unwrap();
        let t = Tree::build(&cfg);
        let root = &t.nodes[0];
        let labels: Vec<_> = root.actions.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(labels, ["Fold", "Limp", "Raise 2.5", "All-in 100"]);
        // Limp → BB option: check or raise.
        let bb_vs_limp = &t.nodes[root.children[1]];
        assert_eq!(bb_vs_limp.actions[0].kind, ActionKind::Check);
        // Every node's contributions are bounded by the stack and children come after parents.
        for (i, n) in t.nodes.iter().enumerate() {
            assert!(n.contrib.iter().all(|&c| c <= cfg.stack + 1e-4));
            for &c in &n.children {
                assert!(c > i);
            }
            assert!(n.actions.len() <= MAX_ACTIONS);
        }
        // The open → 3-bet line exists with the configured size.
        let bb_vs_open = &t.nodes[root.children[2]];
        assert!(bb_vs_open.actions.iter().any(|a| a.label == "3-bet 10"));
    }
}
