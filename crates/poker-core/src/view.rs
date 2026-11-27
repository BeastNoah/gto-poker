//! The node view every solver produces for the UI: one decision, chance or
//! terminal node with strategies and ranges summed up per hand class.

use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
pub struct PathStep {
    pub node: usize,
    pub action: usize,
    pub label: String,
    pub player: Option<usize>,
}

#[derive(Serialize, Clone, Debug)]
pub struct ActionView {
    pub label: String,
    /// `fold`, `check`, `call`, `bet`, `raise`, `all_in` or `deal`.
    pub kind: &'static str,
    pub amount: f32,
    pub child: usize,
    /// Bet or raise size as a share of the pot (postflop).
    pub pot_frac: Option<f32>,
}

#[derive(Serialize, Clone, Debug)]
pub struct HandView {
    pub label: String,
    pub class: usize,
    pub reach: f32,
    pub strategy: Vec<f32>,
    pub ev: Option<f32>,
    pub action_ev: Option<Vec<f32>>,
    pub equity: Option<f32>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct NodeView {
    pub id: usize,
    /// `decision`, `chance`, `fold`, `showdown` or `flop`.
    pub kind: &'static str,
    pub player: Option<usize>,
    /// `preflop`, `flop`, `turn` or `river`.
    pub street: &'static str,
    pub board: Vec<String>,
    pub active: Vec<bool>,
    pub contrib: Vec<f32>,
    pub pot: f32,
    pub to_call: f32,
    pub stack_left: Vec<f32>,
    pub path: Vec<PathStep>,
    pub actions: Vec<ActionView>,
    /// Actor's strategy, `actions × 169`.
    pub strategy: Vec<f32>,
    /// The equilibrium strategy, when player profiles are applied.
    pub gto_strategy: Option<Vec<f32>>,
    /// Share of each class in each player's range, `players × 169`.
    pub reach: Vec<Vec<f32>>,
    pub range_combos: Vec<f32>,
    /// Net EV (bb) per class for each player, given the class reaches the node.
    pub ev: Option<Vec<Vec<f32>>>,
    /// Actor's EV per action, `actions × 169`.
    pub action_ev: Option<Vec<f32>>,
    /// Actor's equity per class against everyone still in.
    pub equity: Option<Vec<f32>>,
    /// Per-combo detail for the actor (postflop).
    pub hands: Option<Vec<HandView>>,
}

pub fn round(x: f32, k: f32) -> f32 {
    (x * k).round() / k
}
