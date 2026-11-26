//! Full-table preflop betting tree.
//!
//! Rules:
//! * Seats act in preflop order; blinds are posted; antes are dead money.
//! * Only the small blind may limp (when folded to it). Everyone else opens or folds.
//! * Every pot that reaches the flop is heads-up: a player may call only while
//!   fewer than two players are in at the current bet. Once a raise has been
//!   called, players behind can fold or re-raise (squeeze), not call.
//! * Facing a 3-bet or more, only players who already put chips in voluntarily
//!   may call; from the 5-bet on, only they may make a sized raise (others can
//!   still fold or go all-in). Cold-calling 3-bets and small cold 5-bets are
//!   rare in equilibrium play and would multiply the tree size.
//! * Raise sizes come from [`TableConfig`]: open, 3-bet (in/out of position,
//!   bigger when squeezing), 4-bet, 5-bet, then all-in only.

use crate::config::{TableConfig, MAX_SEATS};
use poker_core::NUM_CLASSES;
use serde::Serialize;

/// Upper bound on actions at one node: fold, call/check, one sized raise, all-in.
pub const MAX_ACTIONS: usize = 4;
/// Safety cap on tree size.
pub const MAX_NODES: usize = 2_000_000;
/// Stack-to-pot ratio at and above which the configured realization applies in full.
const SPR_FULL_REALIZATION: f32 = 4.0;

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
    /// Player's total contribution after the action (bb).
    pub amount: f32,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Terminal {
    /// Everyone else folded.
    Uncontested { winner: u8 },
    /// Two players all-in: settled by raw all-in equity.
    Showdown { a: u8, b: u8 },
    /// Two players see a flop: settled by the realization model.
    /// `share` indexes [`Tree::realization`].
    Flop { ip: u8, oop: u8, share: u16 },
}

#[derive(Clone, Debug)]
pub struct Node {
    pub player: Option<u8>,
    pub terminal: Option<Terminal>,
    pub contrib: [f32; MAX_SEATS],
    /// Bit `s` set when seat `s` has folded.
    pub folded: u16,
    pub pot: f32,
    pub raises: u8,
    pub actions: Vec<Action>,
    pub children: Vec<u32>,
    pub parent: Option<(u32, u8)>,
    /// Offset of this node's `actions × 169` block in strategy storage.
    pub offset: usize,
}

#[derive(Clone, Debug)]
pub struct Tree {
    pub seats: usize,
    pub nodes: Vec<Node>,
    pub storage: usize,
    /// Distinct (in-position, out-of-position) realization pairs used by flop terminals.
    pub realization: Vec<(f32, f32)>,
}

#[derive(Clone)]
struct State {
    contrib: [f32; MAX_SEATS],
    folded: u16,
    /// Seats that have acted since the last raise.
    acted: u16,
    bet: f32,
    last_inc: f32,
    raises: u8,
    /// Players in at the current bet (the raiser, or the big blind, plus callers).
    matched: u8,
    callers: u8,
    limped: bool,
    aggressor: usize,
    /// Seats that have put chips in voluntarily (raised or called).
    involved: u16,
}

const EPS: f32 = 1e-4;

fn round2(x: f32) -> f32 {
    (x * 100.0).round() / 100.0
}

pub fn fmt_bb(x: f32) -> String {
    let r = round2(x);
    if (r - r.round()).abs() < 1e-4 {
        format!("{}", r.round() as i64)
    } else {
        let s = format!("{r:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

impl Tree {
    pub fn build(cfg: &TableConfig) -> Result<Self, String> {
        cfg.validate()?;
        let mut b = Builder {
            cfg,
            tree: Tree {
                seats: cfg.seats,
                nodes: Vec::new(),
                storage: 0,
                realization: Vec::new(),
            },
            overflow: false,
        };
        let mut contrib = [0f32; MAX_SEATS];
        contrib[cfg.sb_seat()] = cfg.small_blind;
        contrib[cfg.bb_seat()] = cfg.big_blind;
        let s = State {
            contrib,
            folded: 0,
            acted: 0,
            bet: cfg.big_blind,
            last_inc: cfg.big_blind,
            raises: 0,
            matched: 1,
            callers: 0,
            limped: false,
            aggressor: cfg.bb_seat(),
            involved: 0,
        };
        b.decision(&s, 0, None);
        if b.overflow {
            return Err(format!(
                "the betting tree is larger than {MAX_NODES} nodes; use fewer raise sizes"
            ));
        }
        Ok(b.tree)
    }

    pub fn num_decisions(&self) -> usize {
        self.nodes.iter().filter(|n| n.player.is_some()).count()
    }

    pub fn num_terminals(&self) -> usize {
        self.nodes.iter().filter(|n| n.terminal.is_some()).count()
    }

    /// `(seat, action index, node)` steps from the root to `node`.
    pub fn path(&self, node: usize) -> Vec<(u8, usize, usize)> {
        let mut out = Vec::new();
        let mut cur = node;
        while let Some((parent, a)) = self.nodes[cur].parent {
            let p = parent as usize;
            out.push((self.nodes[p].player.unwrap_or(0), a as usize, p));
            cur = p;
        }
        out.reverse();
        out
    }

    pub fn is_folded(&self, node: usize, seat: usize) -> bool {
        self.nodes[node].folded & (1 << seat) != 0
    }
}

struct Builder<'a> {
    cfg: &'a TableConfig,
    tree: Tree,
    overflow: bool,
}

impl Builder<'_> {
    fn n(&self) -> usize {
        self.cfg.seats
    }

    fn push(&mut self, node: Node) -> u32 {
        if self.tree.nodes.len() >= MAX_NODES {
            self.overflow = true;
        }
        self.tree.nodes.push(node);
        (self.tree.nodes.len() - 1) as u32
    }

    fn pot(&self, s: &State) -> f32 {
        s.contrib[..self.n()].iter().sum::<f32>() + self.cfg.dead_money()
    }

    fn next_actor(&self, s: &State, from: usize) -> Option<usize> {
        let n = self.n();
        let stack = self.cfg.stack;
        (1..=n).map(|k| (from + k) % n).find(|&q| {
            s.folded & (1 << q) == 0
                && s.contrib[q] < stack - EPS
                && (s.acted & (1 << q) == 0 || s.contrib[q] < s.bet - EPS)
        })
    }

    fn realization_index(&mut self, s: &State) -> u16 {
        let pot = self.pot(s);
        let spr = (self.cfg.stack - s.bet).max(0.0) / pot;
        let k = (spr / SPR_FULL_REALIZATION).min(1.0);
        let adj = |r: f32| ((1.0 - (1.0 - r) * k) * 100.0).round() / 100.0;
        let pair = (adj(self.cfg.realization_ip), adj(self.cfg.realization_oop));
        if let Some(i) = self.tree.realization.iter().position(|&p| p == pair) {
            return i as u16;
        }
        self.tree.realization.push(pair);
        (self.tree.realization.len() - 1) as u16
    }

    fn finish(&mut self, s: &State, parent: (u32, u8)) -> u32 {
        let n = self.n();
        let active: Vec<usize> = (0..n).filter(|&q| s.folded & (1 << q) == 0).collect();
        let terminal = match active.len() {
            1 => Terminal::Uncontested {
                winner: active[0] as u8,
            },
            2 => {
                let (a, b) = (active[0], active[1]);
                if s.bet >= self.cfg.stack - EPS {
                    Terminal::Showdown {
                        a: a as u8,
                        b: b as u8,
                    }
                } else {
                    let (ip, oop) = if self.cfg.postflop_rank(a) > self.cfg.postflop_rank(b) {
                        (a, b)
                    } else {
                        (b, a)
                    };
                    let share = self.realization_index(s);
                    Terminal::Flop {
                        ip: ip as u8,
                        oop: oop as u8,
                        share,
                    }
                }
            }
            k => unreachable!(
                "{k} players left at the end of preflop; pots are heads-up by construction"
            ),
        };
        let pot = self.pot(s);
        self.push(Node {
            player: None,
            terminal: Some(terminal),
            contrib: s.contrib,
            folded: s.folded,
            pot,
            raises: s.raises,
            actions: Vec::new(),
            children: Vec::new(),
            parent: Some(parent),
            offset: 0,
        })
    }

    fn raise_targets(&self, s: &State, p: usize) -> Vec<f32> {
        let cfg = self.cfg;
        let stack = cfg.stack;
        let mut sized = Vec::new();
        let cold = s.involved & (1 << p) == 0;
        match s.raises {
            0 => sized.push(if s.limped {
                cfg.iso_size
            } else if cfg.seats > 2 && p == cfg.sb_seat() {
                cfg.sb_open_size
            } else {
                cfg.open_size
            }),
            1 => {
                let ip = cfg.postflop_rank(p) > cfg.postflop_rank(s.aggressor);
                let m = if ip {
                    cfg.threebet_ip
                } else {
                    cfg.threebet_oop
                };
                if m > 0.0 {
                    sized.push((m + cfg.squeeze_extra * s.callers as f32) * s.bet);
                }
            }
            2 if cfg.fourbet > 0.0 => sized.push(cfg.fourbet * s.bet),
            3 if cfg.fivebet > 0.0 && !cold => sized.push(cfg.fivebet * s.bet),
            _ => {}
        }
        let mut out: Vec<f32> = sized
            .into_iter()
            .map(|x| {
                let x = round2(x.max(s.bet + s.last_inc));
                if x >= stack * cfg.allin_threshold || x >= stack {
                    stack
                } else {
                    x
                }
            })
            .collect();
        if s.raises >= cfg.allin_from_level || out.is_empty() {
            out.push(stack);
        }
        out.sort_by(|a, b| a.partial_cmp(b).unwrap());
        out.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
        out.retain(|&x| x > s.bet + EPS);
        out
    }

    fn actions(&self, s: &State, p: usize) -> Vec<Action> {
        let cfg = self.cfg;
        let stack = cfg.stack;
        let to_call = s.bet - s.contrib[p];
        let mut out = Vec::new();
        if to_call > EPS {
            out.push(Action {
                kind: ActionKind::Fold,
                amount: s.contrib[p],
                label: "Fold".into(),
            });
            let limp = s.raises == 0;
            let involved = s.involved & (1 << p) != 0;
            let call_ok = s.matched < 2
                && (!limp || (p == cfg.sb_seat() && cfg.sb_limp))
                && (s.raises < 2 || involved);
            if call_ok {
                let amount = s.bet.min(stack);
                let label = if limp {
                    "Limp".to_string()
                } else if amount >= stack - EPS {
                    "Call all-in".to_string()
                } else {
                    format!("Call {}", fmt_bb(amount))
                };
                out.push(Action {
                    kind: ActionKind::Call,
                    amount,
                    label,
                });
            }
        } else {
            out.push(Action {
                kind: ActionKind::Check,
                amount: s.contrib[p],
                label: "Check".into(),
            });
        }
        if s.bet < stack - EPS {
            let name = match s.raises {
                1 if s.callers > 0 => "Squeeze",
                1 => "3-bet",
                2 => "4-bet",
                3 => "5-bet",
                _ => "Raise",
            };
            for x in self.raise_targets(s, p) {
                if x >= stack - EPS {
                    out.push(Action {
                        kind: ActionKind::AllIn,
                        amount: stack,
                        label: format!("All-in {}", fmt_bb(stack)),
                    });
                } else {
                    out.push(Action {
                        kind: ActionKind::Raise,
                        amount: x,
                        label: format!("{name} {}", fmt_bb(x)),
                    });
                }
            }
        }
        out.truncate(MAX_ACTIONS);
        out
    }

    fn decision(&mut self, s: &State, p: usize, parent: Option<(u32, u8)>) -> u32 {
        let actions = self.actions(s, p);
        let offset = self.tree.storage;
        self.tree.storage += actions.len() * NUM_CLASSES;
        let pot = self.pot(s);
        let id = self.push(Node {
            player: Some(p as u8),
            terminal: None,
            contrib: s.contrib,
            folded: s.folded,
            pot,
            raises: s.raises,
            actions: actions.clone(),
            children: Vec::with_capacity(actions.len()),
            parent,
            offset,
        });
        if self.overflow {
            return id;
        }
        for (a, act) in actions.iter().enumerate() {
            let mut c = s.clone();
            let bit = 1u16 << p;
            match act.kind {
                ActionKind::Fold => {
                    c.folded |= bit;
                    c.acted |= bit;
                }
                ActionKind::Check => c.acted |= bit,
                ActionKind::Call => {
                    c.contrib[p] = act.amount;
                    c.matched += 1;
                    c.acted |= bit;
                    c.involved |= bit;
                    if s.raises == 0 {
                        c.limped = true;
                    } else {
                        c.callers += 1;
                    }
                }
                ActionKind::Raise | ActionKind::AllIn => {
                    c.contrib[p] = act.amount;
                    c.last_inc = (act.amount - s.bet).max(s.last_inc);
                    c.bet = act.amount;
                    c.raises += 1;
                    c.matched = 1;
                    c.callers = 0;
                    c.acted = bit;
                    c.aggressor = p;
                    c.involved |= bit;
                }
            }
            let parent = (id, a as u8);
            let child = match self.next_actor(&c, p) {
                // Everyone else folded: no one is left to act against.
                Some(_) if (0..self.n()).filter(|&q| c.folded & (1 << q) == 0).count() == 1 => {
                    self.finish(&c, parent)
                }
                Some(q) => self.decision(&c, q, Some(parent)),
                None => self.finish(&c, parent),
            };
            self.tree.nodes[id as usize].children.push(child);
        }
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{STACK_DEPTHS, TABLE_SIZES};

    fn labels(t: &Tree, n: usize) -> Vec<String> {
        t.nodes[n].actions.iter().map(|a| a.label.clone()).collect()
    }

    #[test]
    fn six_max_root_and_btn_vs_utg() {
        let cfg = TableConfig::for_depth(6, 100.0);
        let t = Tree::build(&cfg).unwrap();
        assert_eq!(t.nodes[0].player, Some(0));
        assert_eq!(labels(&t, 0), ["Fold", "Raise 2.5"]);
        // UTG opens, HJ folds, CO folds → BTN faces the open.
        let hj = t.nodes[0].children[1] as usize;
        let co = t.nodes[hj].children[0] as usize;
        let btn = t.nodes[co].children[0] as usize;
        assert_eq!(t.nodes[btn].player, Some(3));
        assert_eq!(labels(&t, btn), ["Fold", "Call 2.5", "3-bet 7.5"]);
        // BTN calls → SB can fold or squeeze, not call.
        let sb = t.nodes[btn].children[1] as usize;
        assert_eq!(t.nodes[sb].player, Some(4));
        assert_eq!(labels(&t, sb), ["Fold", "Squeeze 12.5"]);
    }

    #[test]
    fn sb_limp_and_bb_option() {
        let cfg = TableConfig::for_depth(6, 100.0);
        let t = Tree::build(&cfg).unwrap();
        // Fold to SB.
        let mut n = 0usize;
        for _ in 0..4 {
            n = t.nodes[n].children[0] as usize;
        }
        assert_eq!(t.nodes[n].player, Some(4));
        assert_eq!(labels(&t, n), ["Fold", "Limp", "Raise 3"]);
        let bb = t.nodes[n].children[1] as usize;
        assert_eq!(labels(&t, bb), ["Check", "Raise 4"]);
        let flop = t.nodes[bb].children[0] as usize;
        assert!(matches!(
            t.nodes[flop].terminal,
            Some(Terminal::Flop { ip: 5, oop: 4, .. })
        ));
    }

    #[test]
    fn every_pot_is_heads_up_and_trees_stay_bounded() {
        for &seats in &TABLE_SIZES {
            for &d in &STACK_DEPTHS {
                let t = Tree::build(&TableConfig::for_depth(seats, d)).unwrap();
                for n in &t.nodes {
                    let alive = (0..seats).filter(|&q| n.folded & (1 << q) == 0).count();
                    match n.terminal {
                        Some(Terminal::Uncontested { .. }) => assert_eq!(alive, 1),
                        Some(_) => assert_eq!(alive, 2),
                        None => assert!(alive >= 2),
                    }
                    assert!(n.contrib.iter().all(|&c| c <= d + 1e-3));
                }
                eprintln!(
                    "{seats}-max {d:>3}bb: {:>7} decisions, {:>7} terminals, {:.1} MB strategy storage",
                    t.num_decisions(),
                    t.num_terminals(),
                    (t.storage * 8) as f64 / 1e6
                );
            }
        }
    }

    #[test]
    fn pushfold_heads_up() {
        let mut cfg = TableConfig::for_depth(2, 10.0);
        cfg.sb_limp = false;
        cfg.open_size = 2.0;
        let t = Tree::build(&cfg).unwrap();
        assert_eq!(labels(&t, 0), ["Fold", "Raise 2", "All-in 10"]);
    }
}
