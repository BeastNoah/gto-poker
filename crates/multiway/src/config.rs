use serde::{Deserialize, Serialize};

/// A preflop game for two to six players. Amounts in big blinds.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MultiwayConfig {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Seats in preflop action order (first to act first).
    pub players: Vec<String>,
    /// What each seat has posted before the action (blinds).
    pub posts: Vec<f32>,
    /// Antes and other money that belongs to no one.
    pub dead_money: f32,
    /// Effective stack, including anything posted.
    pub stack: f32,
    /// Seats in postflop action order; the last one is in position.
    pub postflop_order: Vec<usize>,
    /// Raise-to sizes (bb) for the first raise.
    pub open_sizes: Vec<f32>,
    /// 3-bet sizes as a multiple of the raise faced.
    pub threebet_sizes: Vec<f32>,
    /// 4-bet sizes as a multiple of the 3-bet faced.
    pub fourbet_sizes: Vec<f32>,
    /// Extra raise size per player who already called, in multiples of the bet faced.
    pub per_caller: f32,
    /// Raises allowed in total (open, 3-bet, 4-bet, …). The last one is all-in.
    pub max_raises: u8,
    /// May a player just call the big blind in an unopened pot?
    pub allow_limp: bool,
    /// May a player who hasn't put money in voluntarily call a 3-bet or more?
    pub cold_call_3bets: bool,
    pub allow_allin: bool,
    /// A raise that would put in at least this share of the stack becomes all-in.
    pub allin_threshold: f32,
    /// Share of equity the player in position realizes in pots that see a flop.
    pub realization_ip: f32,
    /// Share of equity the other players realize.
    pub realization_oop: f32,
}

impl Default for MultiwayConfig {
    fn default() -> Self {
        Self {
            id: "custom".into(),
            name: "Custom".into(),
            description: String::new(),
            players: vec!["BTN".into(), "SB".into(), "BB".into()],
            posts: vec![0.0, 0.5, 1.0],
            dead_money: 0.0,
            stack: 100.0,
            postflop_order: vec![1, 2, 0],
            open_sizes: vec![2.5],
            threebet_sizes: vec![3.5],
            fourbet_sizes: vec![2.3],
            per_caller: 1.0,
            max_raises: 4,
            allow_limp: false,
            cold_call_3bets: false,
            allow_allin: true,
            allin_threshold: 0.4,
            realization_ip: 1.0,
            realization_oop: 0.85,
        }
    }
}

impl MultiwayConfig {
    pub fn validate(&self) -> Result<(), String> {
        let n = self.players.len();
        if !(2..=6).contains(&n) {
            return Err("two to six players".into());
        }
        if self.posts.len() != n {
            return Err("give one post per player".into());
        }
        let mut order = self.postflop_order.clone();
        order.sort();
        if order != (0..n).collect::<Vec<_>>() {
            return Err("postflop order must list every seat once".into());
        }
        let ok = |x: f32, lo: f32, hi: f32| x.is_finite() && x >= lo && x <= hi;
        if !ok(self.stack, 1.0, 1000.0) {
            return Err("stack must be between 1 and 1000 bb".into());
        }
        if self.posts.iter().any(|&p| !ok(p, 0.0, self.stack - 0.01)) {
            return Err("posts must be ≥ 0 and smaller than the stack".into());
        }
        if self.posts.iter().all(|&p| p <= 0.0) {
            return Err("someone must post a blind".into());
        }
        if !ok(self.dead_money, 0.0, 100.0) {
            return Err("dead money must be ≥ 0".into());
        }
        for (name, list, min) in [
            ("open sizes", &self.open_sizes, 0.0),
            ("3-bet sizes", &self.threebet_sizes, 1.0),
            ("4-bet sizes", &self.fourbet_sizes, 1.0),
        ] {
            if list.len() > 3 {
                return Err(format!("at most 3 {name}"));
            }
            if list.iter().any(|&x| !(x.is_finite() && x > min)) {
                return Err(format!("{name} must be > {min}"));
            }
        }
        if !ok(self.per_caller, 0.0, 5.0) {
            return Err("extra size per caller must be between 0 and 5".into());
        }
        if !(1..=6).contains(&self.max_raises) {
            return Err("allow between 1 and 6 raises".into());
        }
        if !ok(self.allin_threshold, 0.05, 1.0) {
            return Err("all-in threshold must be between 0.05 and 1".into());
        }
        for r in [self.realization_ip, self.realization_oop] {
            if !ok(r, 0.1, 2.0) {
                return Err("equity realization must be between 0.1 and 2".into());
            }
        }
        Ok(())
    }

    pub fn big_blind(&self) -> f32 {
        self.posts.iter().cloned().fold(0.0, f32::max)
    }

    pub fn start_pot(&self) -> f32 {
        self.posts.iter().sum::<f32>() + self.dead_money
    }
}

pub fn presets() -> Vec<MultiwayConfig> {
    vec![
        MultiwayConfig {
            id: "3max-100".into(),
            name: "Three-handed · 100bb".into(),
            description: "Button, small blind and big blind. Cold-calling 3-bets is left out to keep the tree small.".into(),
            ..Default::default()
        },
        MultiwayConfig {
            id: "6max-co-100".into(),
            name: "6-max from the cutoff · 100bb".into(),
            description: "Folded to the cutoff; four players left. Limps and cold-called 3-bets are left out.".into(),
            players: vec!["CO".into(), "BTN".into(), "SB".into(), "BB".into()],
            posts: vec![0.0, 0.0, 0.5, 1.0],
            postflop_order: vec![2, 3, 0, 1],
            open_sizes: vec![2.3],
            threebet_sizes: vec![3.5],
            fourbet_sizes: vec![2.2],
            max_raises: 3,
            ..Default::default()
        },
        MultiwayConfig {
            id: "6max-100".into(),
            name: "6-max full table · 100bb".into(),
            description: "All six seats, one size per raise. 4-bets are all-in, limps and cold-called 3-bets are left out.".into(),
            players: vec!["UTG".into(), "HJ".into(), "CO".into(), "BTN".into(), "SB".into(), "BB".into()],
            posts: vec![0.0, 0.0, 0.0, 0.0, 0.5, 1.0],
            postflop_order: vec![4, 5, 0, 1, 2, 3],
            open_sizes: vec![2.3],
            threebet_sizes: vec![3.5],
            fourbet_sizes: vec![],
            max_raises: 3,
            ..Default::default()
        },
        MultiwayConfig {
            id: "3max-pushfold-10".into(),
            name: "Three-handed push/fold · 10bb".into(),
            description: "Shove or fold, call or fold. All-in pots only, so no equity model is involved.".into(),
            stack: 10.0,
            open_sizes: vec![],
            threebet_sizes: vec![],
            fourbet_sizes: vec![],
            max_raises: 1,
            ..Default::default()
        },
        MultiwayConfig {
            id: "hu-pushfold-10".into(),
            name: "Heads-up push/fold · 10bb".into(),
            description: "The two-player push/fold game, solved by sampling. A check against the exact solver.".into(),
            players: vec!["SB".into(), "BB".into()],
            posts: vec![0.5, 1.0],
            postflop_order: vec![1, 0],
            stack: 10.0,
            open_sizes: vec![],
            threebet_sizes: vec![],
            fourbet_sizes: vec![],
            max_raises: 1,
            ..Default::default()
        },
    ]
}
