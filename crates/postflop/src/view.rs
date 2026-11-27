//! What the UI shows for one node, computed on demand: strategies and ranges
//! summed up per hand class (for the 13×13 grid) plus per-combo detail.

use crate::showdown::{hu_terminal, hu_total, three_share, three_total, BoardEval};
use crate::solver::{PostflopSolver, Reach, Src};
use crate::tree::{ActionKind, Kind};
use poker_core::{card, combo, NUM_CLASSES as H};

pub use poker_core::view::{ActionView, HandView, NodeView, PathStep};

fn kind_str(k: ActionKind) -> &'static str {
    match k {
        ActionKind::Fold => "fold",
        ActionKind::Check => "check",
        ActionKind::Call => "call",
        ActionKind::Bet => "bet",
        ActionKind::Raise => "raise",
        ActionKind::AllIn => "all_in",
        ActionKind::Deal => "deal",
    }
}

fn round(x: f32, k: f32) -> f32 {
    (x * k).round() / k
}

fn street_name(len: u8) -> &'static str {
    match len {
        3 => "flop",
        4 => "turn",
        _ => "river",
    }
}

/// Every unordered completion of the board to five cards, at most `limit` of them
/// (evenly spaced when there are more).
fn runouts(board: &[u8], limit: usize) -> Vec<[u8; 5]> {
    let mask = board.iter().fold(0u64, |m, &c| m | (1u64 << c));
    let deck: Vec<u8> = (0..52u8).filter(|c| mask & (1u64 << c) == 0).collect();
    let mut out = Vec::new();
    let mut b = [0u8; 5];
    b[..board.len()].copy_from_slice(board);
    match board.len() {
        5 => out.push(b),
        4 => {
            for &c in &deck {
                b[4] = c;
                out.push(b);
            }
        }
        _ => {
            for i in 0..deck.len() {
                for j in i + 1..deck.len() {
                    b[3] = deck[i];
                    b[4] = deck[j];
                    out.push(b);
                }
            }
        }
    }
    if out.len() > limit {
        let step = out.len() as f64 / limit as f64;
        out = (0..limit).map(|k| out[(k as f64 * step) as usize]).collect();
    }
    out
}

impl PostflopSolver {
    /// Showdown equity of each of `hero`'s hands against everyone still in at `node`.
    pub fn equity(&self, node: usize, hero: usize, reach: &Reach) -> Vec<f32> {
        let n = &self.tree.nodes[node];
        let np = self.num_players();
        let limit = if np == 2 { 2000 } else { 60 };
        let nh = self.hands[hero].len();
        let mut acc_share = vec![0f64; nh];
        let mut acc_total = vec![0f64; nh];
        let opps: Vec<usize> = (0..np).filter(|&p| p != hero).collect();
        let mut total = vec![0f64; nh];
        let mut share = vec![0f64; nh];
        let mut out32 = vec![0f32; nh];
        for b in runouts(&n.board[..n.board_len as usize], limit) {
            let mask = b.iter().fold(0u64, |m, &c| m | (1u64 << c));
            let r: Reach = reach
                .iter()
                .enumerate()
                .map(|(p, v)| {
                    v.iter()
                        .zip(&self.hands[p].cards)
                        .map(|(&x, &(c1, c2))| if (1u64 << c1 | 1u64 << c2) & mask != 0 { 0.0 } else { x })
                        .collect()
                })
                .collect();
            let be = BoardEval::new(&b, &self.hands);
            if np == 2 {
                let o = opps[0];
                hu_total(&self.hands[hero], &self.hands[o], &r[o], &mut total);
                let same: Vec<i32> = self.hands[hero].combos.iter().map(|&g| self.hands[o].local[g as usize]).collect();
                hu_terminal(&self.hands[hero], &self.hands[o], &same, &r[o], Some((&be, hero, o)), 1.0, 0.0, 0.0, &mut out32);
                for i in 0..nh {
                    share[i] = out32[i] as f64;
                }
            } else {
                let o = [&self.hands[opps[0]], &self.hands[opps[1]]];
                let ro = [r[opps[0]].as_slice(), r[opps[1]].as_slice()];
                three_total(&self.hands[hero], o, ro, &mut total);
                let folded = [!n.is_active(opps[0]), !n.is_active(opps[1])];
                three_share(&self.hands[hero], hero, o, [opps[0], opps[1]], ro, folded, &be, &mut share);
            }
            for (i, &(c1, c2)) in self.hands[hero].cards.iter().enumerate() {
                if (1u64 << c1 | 1u64 << c2) & mask != 0 {
                    continue;
                }
                acc_share[i] += share[i];
                acc_total[i] += total[i];
            }
        }
        (0..nh)
            .map(|i| if acc_total[i] > 0.0 { (acc_share[i] / acc_total[i]) as f32 } else { 0.0 })
            .collect()
    }

    pub fn node_view(&self, id: usize, with_ev: bool) -> NodeView {
        let n = &self.tree.nodes[id];
        let np = self.num_players();
        let board_mask = n.board_mask();
        let reach = self.reach_at(id);
        let pot = self.tree.pot(id);
        let level = n.street.iter().cloned().fold(0.0, f32::max);
        let actor = n.player();

        // Combos of each class still possible on this board.
        let mut class_count = [0f32; H];
        for g in 0..combo::NUM_COMBOS {
            if combo::mask(g) & board_mask == 0 {
                class_count[combo::class_of(g)] += 1.0;
            }
        }
        let class_sum = |p: usize, v: &[f32]| -> Vec<f32> {
            let mut out = vec![0f32; H];
            for (i, &g) in self.hands[p].combos.iter().enumerate() {
                out[combo::class_of(g as usize)] += v[i];
            }
            out
        };
        let reach_cls: Vec<Vec<f32>> = (0..np)
            .map(|p| {
                class_sum(p, &reach[p])
                    .iter()
                    .zip(&class_count)
                    .map(|(&s, &c)| if c > 0.0 { round((s / c).min(1.0), 1e4) } else { 0.0 })
                    .collect()
            })
            .collect();

        let per_class = |p: usize, na: usize, sigma: &[f32]| -> Vec<f32> {
            let nh = self.hands[p].len();
            let mut num = vec![0f32; na * H];
            let mut den = [0f32; H];
            for i in 0..nh {
                let c = combo::class_of(self.hands[p].combos[i] as usize);
                let w = reach[p][i];
                den[c] += w;
                for a in 0..na {
                    num[a * H + c] += w * sigma[a * nh + i];
                }
            }
            for a in 0..na {
                for c in 0..H {
                    num[a * H + c] = if den[c] > 0.0 { round(num[a * H + c] / den[c], 1e4) } else { 0.0 };
                }
            }
            num
        };

        let na = n.actions.len();
        let mut strategy = Vec::new();
        let mut gto_strategy = None;
        let mut sigma = Vec::new();
        if let Some(q) = actor {
            sigma = self.average_strategy(id);
            strategy = per_class(q, na, &sigma);
            if self.exploit.is_some() {
                gto_strategy = Some(per_class(q, na, &self.gto_strategy(id)));
            }
        }

        let mut ev = None;
        let mut action_ev = None;
        let mut equity = None;
        let mut hand_ev: Vec<f32> = Vec::new();
        let mut hand_action_ev: Vec<Vec<f32>> = Vec::new();
        let mut hand_eq: Vec<f32> = Vec::new();
        if with_ev {
            let mut evs = Vec::with_capacity(np);
            for p in 0..np {
                let mut acts = Vec::new();
                let want_actions = actor == Some(p);
                let v = self.evaluate(id, p, &reach, Src::Average, want_actions.then_some(&mut acts));
                let w = self.weight(id, p, &reach);
                let nh = self.hands[p].len();
                let mut num = vec![0f32; H];
                let mut den = vec![0f32; H];
                for i in 0..nh {
                    let c = combo::class_of(self.hands[p].combos[i] as usize);
                    num[c] += reach[p][i] * v[i];
                    den[c] += reach[p][i] * w[i] as f32;
                }
                evs.push((0..H).map(|c| if den[c] > 0.0 { round(num[c] / den[c], 1e3) } else { 0.0 }).collect::<Vec<_>>());
                if want_actions {
                    let per_hand = |x: &[f32]| -> Vec<f32> {
                        (0..nh).map(|i| if w[i] > 0.0 { x[i] / w[i] as f32 } else { 0.0 }).collect()
                    };
                    hand_ev = per_hand(&v);
                    hand_action_ev = acts.iter().map(|a| per_hand(a)).collect();
                    let mut cls = vec![0f32; na * H];
                    for (a, av) in acts.iter().enumerate() {
                        let mut num = [0f32; H];
                        for i in 0..nh {
                            num[combo::class_of(self.hands[p].combos[i] as usize)] += reach[p][i] * av[i];
                        }
                        for c in 0..H {
                            cls[a * H + c] = if den[c] > 0.0 { round(num[c] / den[c], 1e3) } else { 0.0 };
                        }
                    }
                    action_ev = Some(cls);
                }
            }
            ev = Some(evs);
            if let Some(q) = actor {
                hand_eq = self.equity(id, q, &reach);
                let mut num = [0f32; H];
                let mut den = [0f32; H];
                for i in 0..self.hands[q].len() {
                    let c = combo::class_of(self.hands[q].combos[i] as usize);
                    num[c] += reach[q][i] * hand_eq[i];
                    den[c] += reach[q][i];
                }
                equity = Some((0..H).map(|c| if den[c] > 0.0 { round(num[c] / den[c], 1e4) } else { 0.0 }).collect());
            }
        }

        let hands = actor.map(|q| {
            let nh = self.hands[q].len();
            (0..nh)
                .filter(|&i| reach[q][i] > 1e-6)
                .map(|i| HandView {
                    label: combo::to_string(self.hands[q].combos[i] as usize),
                    class: combo::class_of(self.hands[q].combos[i] as usize),
                    reach: round(reach[q][i], 1e4),
                    strategy: (0..na).map(|a| round(sigma[a * nh + i], 1e4)).collect(),
                    ev: hand_ev.get(i).map(|&x| round(x, 1e3)),
                    action_ev: (!hand_action_ev.is_empty())
                        .then(|| hand_action_ev.iter().map(|a| round(a[i], 1e3)).collect()),
                    equity: hand_eq.get(i).map(|&x| round(x, 1e4)),
                })
                .collect()
        });

        let path = self
            .tree
            .path(id)
            .into_iter()
            .map(|(node, a)| PathStep {
                node,
                action: a,
                label: self.tree.action_label(node, a),
                player: self.tree.nodes[node].player(),
            })
            .collect();

        let actions = n
            .actions
            .iter()
            .enumerate()
            .map(|(a, act)| {
                let pot_frac = match (act.kind, actor) {
                    (ActionKind::Bet, Some(p)) => Some((act.amount - n.street[p]) / pot),
                    (ActionKind::Raise, Some(p)) => {
                        let to_call = level - n.street[p];
                        Some((act.amount - level) / (pot + to_call))
                    }
                    (ActionKind::AllIn, Some(p)) => Some((act.amount - n.street[p]) / pot),
                    _ => None,
                };
                ActionView {
                    label: self.tree.action_label(id, a),
                    kind: kind_str(act.kind),
                    amount: act.amount,
                    child: n.children[a] as usize,
                    pot_frac: pot_frac.map(|x| round(x, 1e3)),
                }
            })
            .collect();

        NodeView {
            id,
            kind: match n.kind {
                Kind::Decision(_) => "decision",
                Kind::Chance => "chance",
                Kind::Fold => "fold",
                Kind::Showdown => "showdown",
            },
            player: actor,
            street: street_name(n.board_len),
            board: n.board[..n.board_len as usize].iter().map(|&c| card::to_string(c)).collect(),
            active: (0..np).map(|p| n.is_active(p)).collect(),
            contrib: n.contrib[..np].to_vec(),
            pot,
            to_call: actor.map_or(0.0, |p| level - n.street[p]),
            stack_left: (0..np).map(|p| self.config.stack - n.contrib[p]).collect(),
            path,
            actions,
            strategy,
            gto_strategy,
            reach: reach_cls,
            range_combos: reach.iter().map(|r| round(r.iter().sum(), 100.0)).collect(),
            ev,
            action_ev,
            equity,
            hands,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::config::presets;
    use crate::solver::PostflopSolver;

    #[test]
    fn root_view_is_consistent() {
        let cfg = presets().into_iter().find(|c| c.id == "srp-river").unwrap();
        let mut s = PostflopSolver::new(cfg, 256).unwrap();
        s.run(100);
        let v = s.node_view(0, true);
        assert_eq!(v.kind, "decision");
        assert_eq!(v.street, "river");
        let na = v.actions.len();
        // Class strategies sum to 1 wherever the class is in range.
        for c in 0..169 {
            if v.reach[0][c] > 0.0 {
                let sum: f32 = (0..na).map(|a| v.strategy[a * 169 + c]).sum();
                assert!((sum - 1.0).abs() < 1e-3, "class {c}: {sum}");
            }
        }
        let eq = v.equity.unwrap();
        // 77 is a set on K7294: far ahead of the button's range.
        let sevens = 7 * 13 + 7;
        assert!(eq[sevens] > 0.85, "77 equity {}", eq[sevens]);
        assert!(v.hands.unwrap().len() > 100);
        let json = serde_json::to_string(&s.node_view(v.actions[1].child, false)).unwrap();
        assert!(json.contains("\"kind\":\"decision\""));
    }
}
