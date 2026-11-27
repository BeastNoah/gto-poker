//! Node views for the UI. EVs and equities are estimated by sampling deals from
//! the ranges that reach the node.

use crate::solver::{MultiwaySolver, Row};
use crate::tree::{ActionKind, Kind};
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

impl MultiwaySolver {
    /// All-in equity per class of `hero` against everyone still in at `node`.
    pub fn sampled_equity(&mut self, node: usize, hero: usize, samples: u32, reaches: &[Vec<Row>]) -> Row {
        let active = self.tree.nodes[node].active;
        let (num, den) = self.sampled_showdown(node, hero, active, samples, reaches);
        std::array::from_fn(|c| if den[c] > 0.0 { (num[c] / den[c]) as f32 } else { 0.0 })
    }

    /// `samples`: deals used to estimate EVs and equities (0 = skip them).
    pub fn node_view(&mut self, id: usize, samples: u32) -> NodeView {
        let reaches = self.reaches();
        let n = self.tree.nodes[id].clone();
        let np = self.num_players();
        let actor = n.player();
        let combos: Vec<f32> = (0..H).map(|c| poker_core::HandClass::from_id(c).num_combos() as f32).collect();
        let level = n.contrib.iter().cloned().fold(0.0, f32::max);

        let mut strategy = Vec::new();
        let mut gto_strategy = None;
        if actor.is_some() {
            strategy = self.average_strategy(id).iter().map(|&x| round(x, 1e4)).collect();
            if self.exploit.is_some() {
                gto_strategy = Some(self.gto_strategy(id).iter().map(|&x| round(x, 1e4)).collect());
            }
        }

        let (mut ev, mut action_ev, mut equity) = (None, None, None);
        if samples > 0 {
            let mut evs = Vec::with_capacity(np);
            for p in 0..np {
                if !n.is_active(p) {
                    evs.push(vec![round(-n.contrib[p], 1e3); H]);
                    continue;
                }
                let (e, acts) = self.sampled_ev(id, p, samples, &reaches);
                evs.push(e.iter().map(|&x| round(x, 1e3)).collect());
                if actor == Some(p) {
                    action_ev = Some(acts.iter().flat_map(|r| r.iter().map(|&x| round(x, 1e3))).collect());
                }
            }
            ev = Some(evs);
            if let Some(q) = actor {
                let eq = self.sampled_equity(id, q, samples, &reaches);
                equity = Some(eq.iter().map(|&x| round(x, 1e4)).collect());
            }
        }

        let path = self
            .tree
            .path(id)
            .into_iter()
            .map(|(node, a)| PathStep {
                node,
                action: a,
                label: self.tree.nodes[node].actions[a].label.clone(),
                player: self.tree.nodes[node].player(),
            })
            .collect();

        NodeView {
            id,
            kind: match n.kind {
                Kind::Decision(_) => "decision",
                Kind::Fold => "fold",
                Kind::Showdown => "showdown",
                Kind::Flop => "flop",
            },
            player: actor,
            street: "preflop",
            board: Vec::new(),
            active: (0..np).map(|p| n.is_active(p)).collect(),
            contrib: n.contrib.clone(),
            pot: self.tree.pot(id, self.config.dead_money),
            to_call: actor.map_or(0.0, |p| level - n.contrib[p]),
            stack_left: n.contrib.iter().map(|&c| self.config.stack - c).collect(),
            path,
            actions: n
                .actions
                .iter()
                .zip(&n.children)
                .map(|(a, &child)| ActionView {
                    label: a.label.clone(),
                    kind: kind_str(a.kind),
                    amount: a.amount,
                    child: child as usize,
                    pot_frac: None,
                })
                .collect(),
            strategy,
            gto_strategy,
            reach: reaches[id].iter().map(|r| r.iter().map(|&x| round(x, 1e4)).collect()).collect(),
            range_combos: reaches[id]
                .iter()
                .map(|r| round(r.iter().zip(&combos).map(|(&x, &c)| x * c).sum(), 100.0))
                .collect(),
            ev,
            action_ev,
            equity,
            hands: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::config::presets;
    use crate::solver::MultiwaySolver;

    #[test]
    fn views_serialize_and_make_sense() {
        let cfg = presets().into_iter().find(|c| c.id == "3max-100").unwrap();
        let mut s = MultiwaySolver::new(cfg).unwrap();
        s.run(20_000);
        let v = s.node_view(0, 300);
        assert_eq!(v.kind, "decision");
        assert_eq!(v.player, Some(0));
        let eq = v.equity.as_ref().unwrap();
        // AA against two random hands: about 73%.
        assert!((eq[0] - 0.73).abs() < 0.05, "AA {}", eq[0]);
        let json = serde_json::to_string(&v).unwrap();
        assert!(json.contains("\"street\":\"preflop\""));
        let child = v.actions[0].child;
        let folded = s.node_view(child, 100);
        assert_eq!(folded.ev.unwrap()[0][0], 0.0);
    }
}
