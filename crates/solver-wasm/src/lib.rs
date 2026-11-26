//! Browser bindings. The web UI runs these inside a Web Worker.

use poker_core::hands::{all_classes, Shape};
use preflop::{Solver, TableConfig, STACK_DEPTHS, TABLE_SIZES};
use wasm_bindgen::prelude::*;

fn js_err(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

#[wasm_bindgen]
pub struct TableSession {
    solver: Solver,
}

#[wasm_bindgen]
impl TableSession {
    /// Create a session from a JSON-encoded `TableConfig`.
    #[wasm_bindgen(constructor)]
    pub fn new(config_json: &str) -> Result<TableSession, JsError> {
        let cfg: TableConfig = serde_json::from_str(config_json).map_err(js_err)?;
        let solver = Solver::new(cfg).map_err(js_err)?;
        Ok(Self { solver })
    }

    /// Run more iterations.
    pub fn run(&mut self, iterations: u32) {
        self.solver.run(iterations);
    }

    pub fn iteration(&self) -> u32 {
        self.solver.iteration
    }

    /// Exploitability report as JSON (`mbb_per_hand`, `pct_pot`, per-seat gains and values).
    pub fn exploitability(&self) -> String {
        serde_json::to_string(&self.solver.exploitability()).unwrap()
    }

    pub fn num_decisions(&self) -> usize {
        self.solver.tree.num_decisions()
    }

    /// One node: actions, the actor's strategy, every seat's range, EVs, the line so far.
    pub fn node(&self, id: usize) -> Result<String, JsError> {
        if id >= self.solver.tree.nodes.len() {
            return Err(js_err("no such node"));
        }
        Ok(serde_json::to_string(&self.solver.node_info(id)).unwrap())
    }

    /// Where `seat` next decides from `from`, folding everyone in between; -1 if nowhere.
    pub fn jump(&self, from: usize, seat: usize) -> i32 {
        self.solver
            .jump_to_seat(from, seat)
            .map(|n| n as i32)
            .unwrap_or(-1)
    }
}

/// Default sizes for a table size and stack depth, as JSON `TableConfig`.
#[wasm_bindgen]
pub fn default_config(seats: usize, stack: f32) -> String {
    serde_json::to_string(&TableConfig::for_depth(seats, stack)).unwrap()
}

/// Position names for a table size.
#[wasm_bindgen]
pub fn position_names(seats: usize) -> String {
    serde_json::to_string(&TableConfig::for_depth(seats, 100.0).position_names()).unwrap()
}

/// Offered table sizes and stack depths.
#[wasm_bindgen]
pub fn options() -> String {
    serde_json::json!({ "table_sizes": TABLE_SIZES, "stack_depths": STACK_DEPTHS }).to_string()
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
