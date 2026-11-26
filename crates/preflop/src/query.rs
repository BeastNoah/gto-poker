//! What the UI asks for: one node at a time, plus seat navigation.

use crate::solver::{Row, Solver};
use crate::tree::{ActionKind, Terminal, MAX_ACTIONS};
use poker_core::NUM_CLASSES as H;
use serde::Serialize;

#[derive(Serialize)]
pub struct ActionView {
    pub label: String,
    pub kind: ActionKind,
    pub amount: f32,
    pub child: usize,
}

#[derive(Serialize)]
pub struct Step {
    pub seat: u8,
    pub label: String,
    pub kind: ActionKind,
    /// The decision node this action was taken at.
    pub node: usize,
}

#[derive(Serialize)]
pub struct NodeInfo {
    pub id: usize,
    pub player: Option<u8>,
    /// `"uncontested"`, `"showdown"` or `"flop"` at the end of the hand.
    pub terminal: Option<&'static str>,
    pub winner: Option<u8>,
    /// The two seats in the pot at a showdown/flop end.
    pub in_pot: Vec<u8>,
    pub contrib: Vec<f32>,
    pub folded: Vec<bool>,
    pub pot: f32,
    pub to_call: f32,
    pub actions: Vec<ActionView>,
    /// Actor's average strategy, `actions × 169`.
    pub strategy: Vec<f32>,
    /// Every seat's reach per class (share of each hand still in the range).
    pub reach: Vec<Vec<f32>>,
    /// Combos in each seat's range.
    pub combos: Vec<f32>,
    /// Actor's expected net result per class (bb), and per class after each action.
    pub ev: Vec<f32>,
    pub action_ev: Vec<Vec<f32>>,
    pub path: Vec<Step>,
}

fn r4(x: f32) -> f32 {
    (x * 10_000.0).round() / 10_000.0
}

fn r3(x: f32) -> f32 {
    (x * 1000.0).round() / 1000.0
}

impl Solver {
    pub fn node_info(&self, id: usize) -> NodeInfo {
        let n = &self.tree.nodes[id];
        let seats = self.seats();
        let (reach, mass) = self.reach_at(id);
        let (terminal, winner, in_pot) = match n.terminal {
            Some(Terminal::Uncontested { winner }) => {
                (Some("uncontested"), Some(winner), vec![winner])
            }
            Some(Terminal::Showdown { a, b }) => (Some("showdown"), None, vec![a, b]),
            Some(Terminal::Flop { ip, oop, .. }) => (Some("flop"), None, vec![oop, ip]),
            None => (None, None, Vec::new()),
        };

        let mut strategy = Vec::new();
        let mut ev = Vec::new();
        let mut action_ev = Vec::new();
        let mut to_call = 0.0;
        if let Some(p) = n.player {
            let p = p as usize;
            let na = n.actions.len();
            let mut sigma = [0f32; MAX_ACTIONS * H];
            self.average_strategy(id, &mut sigma);
            strategy = sigma[..na * H].iter().map(|&x| r4(x)).collect();
            to_call = n.contrib[..seats].iter().cloned().fold(0.0, f32::max) - n.contrib[p];

            let norm = self.ev_norm(p, &reach, &mass);
            let to_ev = |v: &Row| -> Vec<f32> {
                (0..H)
                    .map(|i| {
                        if norm[i] > 1e-9 {
                            r3(v[i] / norm[i])
                        } else {
                            0.0
                        }
                    })
                    .collect()
            };
            let mut total = [0f32; H];
            for a in 0..na {
                let v = self.values_from(n.children[a] as usize, p, &reach, &mass);
                for i in 0..H {
                    total[i] += sigma[a * H + i] * v[i];
                }
                action_ev.push(to_ev(&v));
            }
            ev = to_ev(&total);
        }

        let path = self
            .tree
            .path(id)
            .into_iter()
            .map(|(seat, a, node)| {
                let act = &self.tree.nodes[node].actions[a];
                Step {
                    seat,
                    label: act.label.clone(),
                    kind: act.kind,
                    node,
                }
            })
            .collect();

        NodeInfo {
            id,
            player: n.player,
            terminal,
            winner,
            in_pot,
            contrib: n.contrib[..seats].to_vec(),
            folded: (0..seats).map(|s| n.folded & (1 << s) != 0).collect(),
            pot: n.pot,
            to_call,
            actions: n
                .actions
                .iter()
                .zip(&n.children)
                .map(|(a, &c)| ActionView {
                    label: a.label.clone(),
                    kind: a.kind,
                    amount: a.amount,
                    child: c as usize,
                })
                .collect(),
            strategy,
            reach: (0..seats)
                .map(|s| reach[s].iter().map(|&x| r4(x)).collect())
                .collect(),
            combos: (0..seats).map(|s| r3(mass[s] * 1326.0)).collect(),
            ev,
            action_ev,
            path,
        }
    }

    /// The node where `seat` next has to decide, starting from `from` and folding
    /// every player in between. If `seat` doesn't act again on that line, go back
    /// to its most recent decision. `None` if neither exists.
    pub fn jump_to_seat(&self, from: usize, seat: usize) -> Option<usize> {
        let mut cur = from;
        loop {
            let n = &self.tree.nodes[cur];
            match n.player {
                Some(p) if p as usize == seat => return Some(cur),
                Some(_) => match n.actions.iter().position(|a| a.kind == ActionKind::Fold) {
                    Some(f) => cur = n.children[f] as usize,
                    None => break,
                },
                None => break,
            }
        }
        self.tree
            .path(from)
            .into_iter()
            .rev()
            .find(|&(s, _, _)| s as usize == seat)
            .map(|(_, _, node)| node)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Solver, TableConfig};

    #[test]
    fn jump_folds_to_the_seat_and_back() {
        let mut s = Solver::new(TableConfig::for_depth(6, 100.0)).unwrap();
        s.run(5);
        // From the root, BTN (seat 3) is reached by folding UTG, HJ, CO.
        let btn = s.jump_to_seat(0, 3).unwrap();
        let info = s.node_info(btn);
        assert_eq!(info.player, Some(3));
        assert_eq!(info.path.len(), 3);
        assert!(info.folded[..3].iter().all(|&f| f));
        // UTG opens, then jump to BB: everyone between folds and BB faces the open.
        let utg_open = s.tree.nodes[0].children[1] as usize;
        let bb = s.jump_to_seat(utg_open, 5).unwrap();
        let info = s.node_info(bb);
        assert_eq!(info.player, Some(5));
        assert!(info.to_call > 1.4 && info.to_call < 1.6);
        assert_eq!(info.ev.len(), 169);
        // Jumping to UTG from there goes back to UTG's first decision.
        assert_eq!(s.jump_to_seat(bb, 0), Some(0));
    }
}
