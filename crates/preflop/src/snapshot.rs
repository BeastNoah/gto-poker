//! A serializable view of a solve: the tree plus, per node, the average strategy,
//! both players' reach and per-hand EVs. This is what the UI consumes.

use crate::solver::{Exploitability, PreflopSolver, Row};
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
pub struct NodeView {
    pub id: usize,
    pub parent: Option<usize>,
    pub parent_action: Option<usize>,
    pub player: Option<usize>,
    /// `"fold"`, `"showdown"` or `"flop"` for terminal nodes.
    pub terminal: Option<&'static str>,
    pub folder: Option<usize>,
    pub contrib: [f32; 2],
    pub pot: f32,
    pub line: String,
    pub actions: Vec<ActionView>,
    /// Average strategy, `actions × 169`, rounded to 4 decimals.
    pub strategy: Vec<f32>,
    /// Probability each class of each player plays to this node.
    pub reach: [Vec<f32>; 2],
    /// Expected net result (bb) of each class for each player, given it reaches this node.
    pub ev: [Vec<f32>; 2],
}

#[derive(Serialize)]
pub struct Snapshot {
    pub iteration: u32,
    pub exploitability: Exploitability,
    pub game_value: [f64; 2],
    pub players: [String; 2],
    pub ip_player: usize,
    pub stack: f32,
    pub nodes: Vec<NodeView>,
}

fn round4(x: f32) -> f32 {
    (x * 10_000.0).round() / 10_000.0
}

fn round3(x: f32) -> f32 {
    (x * 1000.0).round() / 1000.0
}

impl Snapshot {
    pub fn capture(s: &PreflopSolver) -> Self {
        let n_nodes = s.tree.nodes.len();
        let reaches = s.reaches();
        let ones = [1f32; H];
        let mut ev: [Vec<Row>; 2] = [vec![[0f32; H]; n_nodes], vec![[0f32; H]; n_nodes]];
        let mut game_value = [0f64; 2];
        for p in 0..2 {
            let v = s.evaluate(0, p, &ones, &mut ev[p]);
            game_value[p] = v.iter().map(|&x| x as f64).sum::<f64>() / crate::data::TOTAL_DEALS;
        }

        let mut sigma = [0f32; MAX_ACTIONS * H];
        let nodes = s
            .tree
            .nodes
            .iter()
            .enumerate()
            .map(|(id, n)| {
                let strategy = if n.player.is_some() {
                    s.average_strategy(id, &mut sigma);
                    sigma[..n.actions.len() * H]
                        .iter()
                        .map(|&x| round4(x))
                        .collect()
                } else {
                    Vec::new()
                };
                let (terminal, folder) = match n.terminal {
                    Some(Terminal::Fold { folder }) => (Some("fold"), Some(folder)),
                    Some(Terminal::Showdown) => (Some("showdown"), None),
                    Some(Terminal::Flop) => (Some("flop"), None),
                    None => (None, None),
                };
                NodeView {
                    id,
                    parent: n.parent.map(|p| p.0),
                    parent_action: n.parent.map(|p| p.1),
                    player: n.player,
                    terminal,
                    folder,
                    contrib: n.contrib,
                    pot: n.pot,
                    line: s.tree.line(id, &s.config.players),
                    actions: n
                        .actions
                        .iter()
                        .zip(&n.children)
                        .map(|(a, &child)| ActionView {
                            label: a.label.clone(),
                            kind: a.kind,
                            amount: a.amount,
                            child,
                        })
                        .collect(),
                    strategy,
                    reach: [
                        reaches[id][0].iter().map(|&x| round4(x)).collect(),
                        reaches[id][1].iter().map(|&x| round4(x)).collect(),
                    ],
                    ev: [
                        ev[0][id].iter().map(|&x| round3(x)).collect(),
                        ev[1][id].iter().map(|&x| round3(x)).collect(),
                    ],
                }
            })
            .collect();

        Snapshot {
            iteration: s.iteration,
            exploitability: s.exploitability(),
            game_value,
            players: s.config.players.clone(),
            ip_player: s.config.ip_player(),
            stack: s.config.stack,
            nodes,
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("snapshot serializes")
    }
}
