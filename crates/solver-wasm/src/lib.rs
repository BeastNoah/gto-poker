//! Browser bindings. The web UI runs these inside a Web Worker.
//!
//! One [`Session`] type drives every engine:
//! * `"preflop"`: two-player preflop, exact (vector-form DCFR over 169 classes);
//! * `"multiway"`: preflop for three to six players (sampled MCCFR);
//! * `"postflop"`: flop, turn or river for two or three players (DCFR over combos).

use multiway::{MultiwayConfig, MultiwaySolver};
use poker_core::hands::{all_classes, Shape};
use poker_core::profile::Tendency;
use poker_core::range::Range;
use postflop::{PostflopConfig, PostflopSolver, Src};
use preflop::{PreflopConfig, PreflopSolver};
use serde_json::json;
use wasm_bindgen::prelude::*;

enum Engine {
    Preflop(Box<PreflopSolver>),
    Multiway(Box<MultiwaySolver>),
    Postflop(Box<PostflopSolver>),
}

#[wasm_bindgen]
pub struct Session {
    engine: Engine,
}

fn err(e: impl ToString) -> JsError {
    JsError::new(&e.to_string())
}

#[wasm_bindgen]
impl Session {
    /// `kind` is `preflop`, `multiway` or `postflop`; `config_json` the matching config.
    /// `max_mb` caps the postflop tree's memory.
    #[wasm_bindgen(constructor)]
    pub fn new(kind: &str, config_json: &str, max_mb: u32) -> Result<Session, JsError> {
        let engine = match kind {
            "preflop" => {
                let cfg: PreflopConfig = serde_json::from_str(config_json).map_err(err)?;
                Engine::Preflop(Box::new(PreflopSolver::new(cfg).map_err(err)?))
            }
            "multiway" => {
                let cfg: MultiwayConfig = serde_json::from_str(config_json).map_err(err)?;
                Engine::Multiway(Box::new(MultiwaySolver::new(cfg).map_err(err)?))
            }
            "postflop" => {
                let cfg: PostflopConfig = serde_json::from_str(config_json).map_err(err)?;
                Engine::Postflop(Box::new(PostflopSolver::new(cfg, max_mb as usize).map_err(err)?))
            }
            _ => return Err(err(format!("unknown solver '{kind}'"))),
        };
        Ok(Session { engine })
    }

    /// Static facts about the spot as JSON.
    pub fn info(&self) -> String {
        let v = match &self.engine {
            Engine::Preflop(s) => json!({
                "kind": "preflop",
                "players": s.config.players,
                "nodes": s.tree.nodes.len(),
                "decisions": s.tree.num_decisions(),
                "memory_mb": 0.0,
                "start_pot": s.config.blinds[0] + s.config.blinds[1] + s.config.dead_money,
                "stack": s.config.stack,
                "ip_player": s.config.ip_player(),
                "exact": true,
            }),
            Engine::Multiway(s) => json!({
                "kind": "multiway",
                "players": s.config.players,
                "nodes": s.tree.nodes.len(),
                "decisions": s.tree.num_decisions(),
                "memory_mb": s.memory_bytes() as f64 / 1048576.0,
                "start_pot": s.config.start_pot(),
                "stack": s.config.stack,
                "ip_player": s.config.postflop_order.last(),
                "exact": false,
            }),
            Engine::Postflop(s) => json!({
                "kind": "postflop",
                "players": s.config.players,
                "nodes": s.tree.nodes.len(),
                "decisions": s.tree.num_decisions(),
                "memory_mb": s.memory_bytes() as f64 / 1048576.0,
                "start_pot": s.config.pot,
                "stack": s.config.stack,
                "ip_player": s.config.players.len() - 1,
                "exact": s.config.players.len() == 2,
                "hands": s.hands.iter().map(|h| h.len()).collect::<Vec<_>>(),
                "board": s.config.board,
            }),
        };
        v.to_string()
    }

    pub fn run(&mut self, iterations: u32) {
        match &mut self.engine {
            Engine::Preflop(s) => s.run(iterations),
            Engine::Multiway(s) => s.run(iterations),
            Engine::Postflop(s) => s.run(iterations),
        }
    }

    pub fn iteration(&self) -> f64 {
        match &self.engine {
            Engine::Preflop(s) => s.iteration as f64,
            Engine::Multiway(s) => s.iteration as f64,
            Engine::Postflop(s) => s.iteration as f64,
        }
    }

    /// Convergence as JSON: `{metric, mbb, pct, values, exploit}`. For the exact
    /// engines `mbb`/`pct` are exploitability (or, with profiles applied, what the
    /// hero still leaves on the table); for the sampled engine `pct` is how far
    /// the strategy moved since the last call.
    pub fn progress(&mut self) -> String {
        let v = match &mut self.engine {
            Engine::Preflop(s) => {
                let e = s.exploitability();
                let exploit = s.exploit.clone().map(|x| {
                    json!({"hero": x.hero, "iterations": x.iterations, "gto_value": x.gto_value, "value": s.value(x.hero, false)})
                });
                json!({"metric": "exploitability", "mbb": e.mbb_per_hand, "pct": e.pct_pot, "values": s.game_value(), "exploit": exploit})
            }
            Engine::Postflop(s) => {
                let e = s.exploitability();
                let exploit = s.exploit.clone().map(|x| {
                    json!({"hero": x.hero, "iterations": x.iterations, "gto_value": x.gto_value, "value": e.value[x.hero]})
                });
                json!({"metric": "exploitability", "mbb": e.mbb_per_hand, "pct": e.pct_pot, "values": e.value, "exploit": exploit})
            }
            Engine::Multiway(s) => {
                let moved = s.movement();
                let exploit = s.exploit.clone().map(|x| json!({"hero": x.hero, "iterations": x.iterations}));
                json!({"metric": "movement", "mbb": 0.0, "pct": moved * 100.0, "values": serde_json::Value::Null, "exploit": exploit})
            }
        };
        v.to_string()
    }

    /// Hero's value with the equilibrium and with the adjusted strategy (sampled
    /// engine only; the exact engines report these in `progress`).
    pub fn compare_values(&mut self, hero: usize, samples: u32) -> String {
        match &mut self.engine {
            Engine::Multiway(s) => {
                let (g, v) = s.compare_values(hero, samples);
                json!({"gto_value": g, "value": v}).to_string()
            }
            Engine::Preflop(s) => json!({"gto_value": s.value(hero, true), "value": s.value(hero, false)}).to_string(),
            Engine::Postflop(s) => json!({"gto_value": s.value(hero, Src::Gto), "value": s.value(hero, Src::Average)}).to_string(),
        }
    }

    /// One node as JSON (see `poker_core::view::NodeView`). With `detail` off the
    /// expensive parts (EVs, equities) are skipped.
    pub fn node(&mut self, id: usize, detail: bool) -> String {
        let v = match &mut self.engine {
            Engine::Preflop(s) => s.node_view(id.min(s.tree.nodes.len() - 1)),
            Engine::Multiway(s) => {
                let id = id.min(s.tree.nodes.len() - 1);
                s.node_view(id, if detail { 800 } else { 0 })
            }
            Engine::Postflop(s) => s.node_view(id.min(s.tree.nodes.len() - 1), detail),
        };
        serde_json::to_string(&v).unwrap()
    }

    /// Lock every non-hero seat to its profile (JSON array of `{profile, intensity}`)
    /// and let the hero adjust.
    pub fn apply_profiles(&mut self, hero: usize, tendencies_json: &str) -> Result<(), JsError> {
        let t: Vec<Tendency> = serde_json::from_str(tendencies_json).map_err(err)?;
        match &mut self.engine {
            Engine::Preflop(s) => s.apply_profiles(hero, &t),
            Engine::Multiway(s) => s.apply_profiles(hero, &t),
            Engine::Postflop(s) => s.apply_profiles(hero, &t),
        }
        Ok(())
    }

    pub fn clear_profiles(&mut self) {
        match &mut self.engine {
            Engine::Preflop(s) => s.clear_profiles(),
            Engine::Multiway(s) => s.clear_profiles(),
            Engine::Postflop(s) => s.clear_profiles(),
        }
    }
}

/// Built-in scenarios: `{preflop: [...], multiway: [...], postflop: [...]}`.
#[wasm_bindgen]
pub fn preset_configs() -> String {
    json!({
        "preflop": preflop::presets(),
        "multiway": multiway::presets(),
        "postflop": postflop::presets(),
    })
    .to_string()
}

/// Static info about the 169 classes: `[{label, combos, shape}]` in grid order.
#[wasm_bindgen]
pub fn hand_classes() -> String {
    let items: Vec<serde_json::Value> = all_classes()
        .iter()
        .map(|c| {
            json!({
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

/// Check a range: `{ok, combos, classes (169 weights), error}`.
#[wasm_bindgen]
pub fn parse_range(text: &str) -> String {
    match Range::parse(text) {
        Ok(r) => {
            let mut cls = vec![0f32; 169];
            for (g, &w) in r.weights.iter().enumerate() {
                cls[poker_core::combo::class_of(g)] += w;
            }
            let classes: Vec<f32> = cls
                .iter()
                .enumerate()
                .map(|(c, &x)| x / poker_core::HandClass::from_id(c).num_combos() as f32)
                .collect();
            json!({"ok": true, "combos": r.combos(), "classes": classes}).to_string()
        }
        Err(e) => json!({"ok": false, "error": e}).to_string(),
    }
}

/// Range text from per-class weights (grid order), e.g. a preflop solution's range.
#[wasm_bindgen]
pub fn range_text(class_weights: Vec<f32>) -> String {
    let w: Vec<f32> = class_weights.iter().map(|&x| if x < 0.005 { 0.0 } else { (x * 100.0).round() / 100.0 }).collect();
    Range::from_class_weights(&w).to_text()
}
