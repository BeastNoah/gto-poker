//! Node views in the shape every solver shares (see `poker_core::view`).

use crate::data::{class_combos, equity, pair_weights};
use crate::solver::{PreflopSolver, Row};
use crate::tree::{ActionKind, Terminal, MAX_ACTIONS};
use poker_core::view::{round, ActionView, NodeView, PathStep};
use poker_core::NUM_CLASSES as H;

fn kind_str(k: ActionKind) -> &'static str {
    match k {
        ActionKind::Fold => "fold",
        ActionKind::Check => "check",
        ActionKind::Call => "call",
        ActionKind::Raise => "raise",
        ActionKind::AllIn => "all_in",
    }
}

impl PreflopSolver {
    pub fn node_view(&self, id: usize) -> NodeView {
        let reaches = self.reaches();
        let n = &self.tree.nodes[id];
        let nodes = self.tree.nodes.len();
        let ones = [1f32; H];
        let mut ev: [Vec<Row>; 2] = [vec![[0f32; H]; nodes], vec![[0f32; H]; nodes]];
        for p in 0..2 {
            self.evaluate(0, p, &ones, &mut ev[p]);
        }
        let actor = n.player;
        let na = n.actions.len();
        let mut sigma = [0f32; MAX_ACTIONS * H];
        let (mut strategy, mut gto_strategy, mut action_ev, mut eq) = (Vec::new(), None, None, None);
        if let Some(p) = actor {
            self.average_strategy(id, &mut sigma);
            strategy = sigma[..na * H].iter().map(|&x| round(x, 1e4)).collect();
            if self.exploit.is_some() {
                self.gto_strategy(id, &mut sigma);
                gto_strategy = Some(sigma[..na * H].iter().map(|&x| round(x, 1e4)).collect());
            }
            action_ev = Some(
                n.children
                    .iter()
                    .flat_map(|&c| ev[p][c].iter().map(|&x| round(x, 1e3)).collect::<Vec<_>>())
                    .collect(),
            );
            // All-in equity against the other player's range here, card removal included.
            let (table, w, opp) = (equity(), pair_weights(), &reaches[id][1 - p]);
            eq = Some(
                (0..H)
                    .map(|i| {
                        let (mut num, mut den) = (0f32, 0f32);
                        for j in 0..H {
                            let x = w[i * H + j] * opp[j];
                            num += x * table.get(i, j);
                            den += x;
                        }
                        if den > 0.0 { round(num / den, 1e4) } else { 0.0 }
                    })
                    .collect(),
            );
        }
        let level = n.contrib[0].max(n.contrib[1]);
        let combos = class_combos();
        let active = match n.terminal {
            Some(Terminal::Fold { folder }) => (0..2).map(|p| p != folder).collect(),
            _ => vec![true, true],
        };
        NodeView {
            id,
            kind: match n.terminal {
                None => "decision",
                Some(Terminal::Fold { .. }) => "fold",
                Some(Terminal::Showdown) => "showdown",
                Some(Terminal::Flop) => "flop",
            },
            player: actor,
            street: "preflop",
            board: Vec::new(),
            active,
            contrib: n.contrib.to_vec(),
            pot: n.pot,
            to_call: actor.map_or(0.0, |p| level - n.contrib[p]),
            stack_left: n.contrib.iter().map(|&c| self.config.stack - c).collect(),
            path: {
                let mut out = Vec::new();
                let mut cur = id;
                while let Some((parent, a)) = self.tree.nodes[cur].parent {
                    out.push(PathStep {
                        node: parent,
                        action: a,
                        label: self.tree.nodes[parent].actions[a].label.clone(),
                        player: self.tree.nodes[parent].player,
                    });
                    cur = parent;
                }
                out.reverse();
                out
            },
            actions: n
                .actions
                .iter()
                .zip(&n.children)
                .map(|(a, &child)| ActionView {
                    label: a.label.clone(),
                    kind: kind_str(a.kind),
                    amount: a.amount,
                    child,
                    pot_frac: None,
                })
                .collect(),
            strategy,
            gto_strategy,
            reach: (0..2).map(|p| reaches[id][p].iter().map(|&x| round(x, 1e4)).collect()).collect(),
            range_combos: (0..2)
                .map(|p| round((0..H).map(|c| reaches[id][p][c] * combos[c]).sum(), 100.0))
                .collect(),
            ev: Some((0..2).map(|p| ev[p][id].iter().map(|&x| round(x, 1e3)).collect()).collect()),
            action_ev,
            equity: eq,
            hands: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::config::presets;
    use crate::solver::PreflopSolver;

    #[test]
    fn view_matches_snapshot() {
        let cfg = presets().into_iter().find(|c| c.id == "hu-100").unwrap();
        let mut s = PreflopSolver::new(cfg).unwrap();
        s.run(300);
        let snap = crate::Snapshot::capture(&s);
        let v = s.node_view(0);
        assert_eq!(v.actions.len(), snap.nodes[0].actions.len());
        for k in 0..v.strategy.len() {
            assert!((v.strategy[k] - snap.nodes[0].strategy[k]).abs() < 1e-3);
        }
        let ev = v.ev.as_ref().unwrap();
        assert!((ev[0][0] - snap.nodes[0].ev[0][0]).abs() < 1e-2);
        assert_eq!(v.path.len(), 0);
        let child = s.node_view(v.actions[2].child);
        assert_eq!(child.path.len(), 1);
        assert_eq!(child.path[0].label, "Raise 2.5");
    }
}
