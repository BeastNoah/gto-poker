use serde::{Deserialize, Serialize};

/// Everything that defines a preflop game. All amounts are in big blinds.
///
/// Player 0 acts first preflop (SB heads-up, BTN in "BTN vs BB", …).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PreflopConfig {
    pub id: String,
    pub name: String,
    pub description: String,
    pub players: [String; 2],
    /// Effective stack, including the blind already posted.
    pub stack: f32,
    /// Amount each player has posted before acting.
    pub blinds: [f32; 2],
    /// Money in the pot that belongs to neither player (antes, folded blinds).
    pub dead_money: f32,
    /// Whether player 0 is in position after the flop.
    pub first_in_position: bool,
    /// Can player 0 just call the big blind ("limp") at the root?
    pub allow_limp: bool,
    /// Raise-to sizes (bb) for the first raise.
    pub open_sizes: Vec<f32>,
    /// Raise-to sizes (bb) for the big blind raising a limp.
    pub limp_raise_sizes: Vec<f32>,
    /// 3-bet sizes as a multiple of the raise faced (raise-to ÷ bet faced).
    pub threebet_sizes: Vec<f32>,
    /// 4-bet sizes as a multiple of the 3-bet faced.
    pub fourbet_sizes: Vec<f32>,
    /// 5-bet sizes as a multiple of the 4-bet faced (empty = all-in only).
    pub fivebet_sizes: Vec<f32>,
    /// Always offer an all-in option when a raise is allowed.
    pub allow_allin: bool,
    /// A raise that would put in at least this fraction of the stack becomes all-in.
    pub allin_threshold: f32,
    /// Share of raw equity the in-position player realizes postflop.
    pub realization_ip: f32,
    /// Share of raw equity the out-of-position player realizes postflop.
    pub realization_oop: f32,
}

impl Default for PreflopConfig {
    fn default() -> Self {
        Self {
            id: "custom".into(),
            name: "Custom".into(),
            description: String::new(),
            players: ["SB".into(), "BB".into()],
            stack: 100.0,
            blinds: [0.5, 1.0],
            dead_money: 0.0,
            first_in_position: true,
            allow_limp: true,
            open_sizes: vec![2.5],
            limp_raise_sizes: vec![4.0],
            threebet_sizes: vec![4.0],
            fourbet_sizes: vec![2.3],
            fivebet_sizes: vec![],
            allow_allin: true,
            allin_threshold: 0.45,
            realization_ip: 1.0,
            realization_oop: 0.85,
        }
    }
}

impl PreflopConfig {
    pub fn validate(&self) -> Result<(), String> {
        let finite = |x: f32| x.is_finite();
        if !(finite(self.stack) && self.stack >= 1.0 && self.stack <= 1000.0) {
            return Err("stack must be between 1 and 1000 bb".into());
        }
        if self
            .blinds
            .iter()
            .any(|&b| !finite(b) || b < 0.0 || b >= self.stack)
        {
            return Err("blinds must be ≥ 0 and smaller than the stack".into());
        }
        if self.blinds[1] <= 0.0 {
            return Err("the second player must post a blind".into());
        }
        if !finite(self.dead_money) || self.dead_money < 0.0 {
            return Err("dead money must be ≥ 0".into());
        }
        let lists = [
            ("open sizes", &self.open_sizes, 0.0),
            ("limp-raise sizes", &self.limp_raise_sizes, 0.0),
            ("3-bet sizes", &self.threebet_sizes, 1.0),
            ("4-bet sizes", &self.fourbet_sizes, 1.0),
            ("5-bet sizes", &self.fivebet_sizes, 1.0),
        ];
        for (name, list, min) in lists {
            if list.len() > 4 {
                return Err(format!("at most 4 {name}"));
            }
            if list.iter().any(|&x| !finite(x) || x <= min) {
                return Err(format!("{name} must be > {min}"));
            }
        }
        if !(0.05..=1.0).contains(&self.allin_threshold) {
            return Err("all-in threshold must be between 0.05 and 1".into());
        }
        for r in [self.realization_ip, self.realization_oop] {
            if !(finite(r) && r > 0.0 && r <= 2.0) {
                return Err("equity realization must be between 0 and 2".into());
            }
        }
        Ok(())
    }

    /// Which player (0 or 1) is in position postflop.
    pub fn ip_player(&self) -> usize {
        if self.first_in_position {
            0
        } else {
            1
        }
    }
}

/// Ready-made scenarios shown in the UI.
pub fn presets() -> Vec<PreflopConfig> {
    vec![
        PreflopConfig {
            id: "hu-100".into(),
            name: "Heads-up · 100bb".into(),
            description: "Two-handed cash game. SB is the button and in position after the flop."
                .into(),
            ..Default::default()
        },
        PreflopConfig {
            id: "hu-40".into(),
            name: "Heads-up · 40bb".into(),
            description: "Shallower heads-up spot. 4-bets are all-in.".into(),
            stack: 40.0,
            open_sizes: vec![2.0],
            limp_raise_sizes: vec![3.5],
            threebet_sizes: vec![3.5],
            fourbet_sizes: vec![],
            ..Default::default()
        },
        PreflopConfig {
            id: "btn-bb-100".into(),
            name: "6-max BTN vs BB · 100bb".into(),
            description: "Folded to the button; the small blind folds and its 0.5bb is dead money."
                .into(),
            players: ["BTN".into(), "BB".into()],
            blinds: [0.0, 1.0],
            dead_money: 0.5,
            allow_limp: false,
            open_sizes: vec![2.5],
            threebet_sizes: vec![4.5],
            fourbet_sizes: vec![2.2],
            realization_oop: 0.8,
            ..Default::default()
        },
        PreflopConfig {
            id: "sb-bb-100".into(),
            name: "6-max SB vs BB · 100bb".into(),
            description:
                "Blind battle. SB acts first preflop but is out of position after the flop.".into(),
            first_in_position: false,
            open_sizes: vec![3.0],
            limp_raise_sizes: vec![3.5],
            threebet_sizes: vec![3.0],
            fourbet_sizes: vec![2.3],
            realization_oop: 0.8,
            ..Default::default()
        },
        PreflopConfig {
            id: "pushfold-10".into(),
            name: "Push/fold · 10bb".into(),
            description:
                "SB shoves or folds, BB calls or folds. Fully exact, no equity model involved."
                    .into(),
            stack: 10.0,
            allow_limp: false,
            open_sizes: vec![],
            limp_raise_sizes: vec![],
            threebet_sizes: vec![],
            fourbet_sizes: vec![],
            ..Default::default()
        },
    ]
}
