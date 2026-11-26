//! Browser bindings. The web UI runs these inside a Web Worker.

use poker_core::hands::{all_classes, Shape};
use preflop::{presets, PreflopConfig, PreflopSolver, Snapshot};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct PreflopSession {
    solver: PreflopSolver,
}

#[wasm_bindgen]
impl PreflopSession {
    /// Create a session from a JSON-encoded `PreflopConfig`.
    #[wasm_bindgen(constructor)]
    pub fn new(config_json: &str) -> Result<PreflopSession, JsError> {
        let cfg: PreflopConfig =
            serde_json::from_str(config_json).map_err(|e| JsError::new(&e.to_string()))?;
        let solver = PreflopSolver::new(cfg).map_err(|e| JsError::new(&e))?;
        Ok(Self { solver })
    }

    /// Run more iterations.
    pub fn run(&mut self, iterations: u32) {
        self.solver.run(iterations);
    }

    pub fn iteration(&self) -> u32 {
        self.solver.iteration
    }

    /// Exploitability in milli-big-blinds per hand.
    pub fn exploitability(&self) -> f64 {
        self.solver.exploitability().mbb_per_hand
    }

    pub fn num_decision_nodes(&self) -> usize {
        self.solver.tree.num_decisions()
    }

    /// Full snapshot (tree, strategies, reach, EVs) as JSON.
    pub fn snapshot(&self) -> String {
        Snapshot::capture(&self.solver).to_json()
    }
}

/// Built-in scenarios as a JSON array of `PreflopConfig`.
#[wasm_bindgen]
pub fn preset_configs() -> String {
    serde_json::to_string(&presets()).unwrap()
}

/// Static info about the 169 classes: `[{label, combos, shape}]` in grid order.
#[wasm_bindgen]
pub fn hand_classes() -> String {
    let items: Vec<serde_json::Value> = all_classes()
        .iter()
        .map(|c| {
            serde_json::json!({
                "label": c.label(),
                "combos": c.num_combos(),
                "shape": match c.shape { Shape::Pair => "pair", Shape::Suited => "suited", Shape::Offsuit => "offsuit" },
            })
        })
        .collect();
    serde_json::to_string(&items).unwrap()
}

/// 169×169 all-in equity table (row hero, column villain), flattened.
#[wasm_bindgen]
pub fn equity_table() -> Vec<f32> {
    preflop::data::equity().values.clone()
}

/// 169×169 non-conflicting combo-pair counts (card removal weights), flattened.
#[wasm_bindgen]
pub fn pair_weights() -> Vec<f32> {
    preflop::data::pair_weights().to_vec()
}
