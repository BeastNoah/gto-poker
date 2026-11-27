use poker_core::card;
use poker_core::range::Range;
use serde::{Deserialize, Serialize};

/// A postflop spot. Amounts are in big blinds.
///
/// `players` are listed in postflop action order: the first acts first on every
/// street (out of position), the last is the button side. Two or three players.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PostflopConfig {
    pub id: String,
    pub name: String,
    pub description: String,
    pub players: Vec<String>,
    /// One range per player in the usual text format (`AA,AKs,KQo:0.5`).
    pub ranges: Vec<String>,
    /// Three to five cards, e.g. `Kh7d2c`.
    pub board: String,
    /// Pot at the start of the first street solved (everything put in before).
    pub pot: f32,
    /// Stack each player still has behind.
    pub stack: f32,
    /// Bet sizes per street (flop, turn, river) as a fraction of the pot.
    pub bet_sizes: [Vec<f32>; 3],
    /// Raise sizes per street as a fraction of the pot after calling.
    pub raise_sizes: [Vec<f32>; 3],
    /// Raises allowed per street after the first bet.
    pub max_raises: u8,
    /// Always offer all-in when betting or raising is allowed.
    pub allow_allin: bool,
    /// A bet that would put in at least this share of the remaining stack becomes all-in.
    pub allin_threshold: f32,
}

impl Default for PostflopConfig {
    fn default() -> Self {
        Self {
            id: "custom".into(),
            name: "Custom".into(),
            description: String::new(),
            players: vec!["BB".into(), "BTN".into()],
            ranges: vec![BB_DEFEND.into(), BTN_OPEN.into()],
            board: "Kh7d2c".into(),
            pot: 5.5,
            stack: 97.5,
            bet_sizes: [vec![0.33], vec![0.75], vec![0.75]],
            raise_sizes: [vec![0.6], vec![0.6], vec![0.6]],
            max_raises: 1,
            allow_allin: false,
            allin_threshold: 0.67,
        }
    }
}

/// A typical 100bb button opening range (about 45% of hands).
pub const BTN_OPEN: &str = "22+,A2s+,K2s+,Q5s+,J6s+,T6s+,96s+,85s+,75s+,64s+,54s,A2o+,K8o+,Q9o+,J9o+,T8o+,98o";
/// A typical big blind flatting range against a 2.5bb button open (3-bets removed).
pub const BB_DEFEND: &str = "22-JJ,A2s-AJs,K2s-KJs,Q4s-QJs,J6s+,T6s+,96s+,85s+,74s+,63s+,53s+,43s,A2o-AJo,K8o-KJo,Q9o+,J9o+,T8o+,98o,87o";
/// A small blind flatting range in a three-way pot (a tight, condensed range).
pub const SB_FLAT: &str = "22-TT,A9s-AJs,A5s-A4s,KTs+,QTs+,JTs,T9s,98s,87s,76s,AJo,KQo";
/// Big blind closing the action three-way with a good price.
pub const BB_MULTI: &str = "22-TT,A2s-AJs,K6s-KJs,Q8s+,J8s+,T8s+,97s+,86s+,75s+,64s+,54s,A8o-AJo,KTo+,QTo+,JTo";

impl PostflopConfig {
    pub fn board_cards(&self) -> Result<Vec<u8>, String> {
        let cards = card::parse_many(&self.board).ok_or("board: use cards like Kh7d2c")?;
        if !(3..=5).contains(&cards.len()) {
            return Err("the board needs three to five cards".into());
        }
        let mut mask = 0u64;
        for &c in &cards {
            if mask & (1 << c) != 0 {
                return Err("the board has the same card twice".into());
            }
            mask |= 1 << c;
        }
        Ok(cards)
    }

    pub fn parsed_ranges(&self) -> Result<Vec<Range>, String> {
        self.ranges
            .iter()
            .zip(&self.players)
            .map(|(r, p)| Range::parse(r).map_err(|e| format!("{p}'s range: {e}")))
            .collect()
    }

    pub fn validate(&self) -> Result<(), String> {
        let n = self.players.len();
        if !(2..=3).contains(&n) {
            return Err("postflop spots need two or three players".into());
        }
        if self.ranges.len() != n {
            return Err("give one range per player".into());
        }
        self.board_cards()?;
        let ranges = self.parsed_ranges()?;
        for (r, p) in ranges.iter().zip(&self.players) {
            if r.combos() <= 0.0 {
                return Err(format!("{p}'s range is empty"));
            }
        }
        let ok = |x: f32, lo: f32, hi: f32| x.is_finite() && x >= lo && x <= hi;
        if !ok(self.pot, 0.1, 10_000.0) {
            return Err("the pot must be positive".into());
        }
        if !ok(self.stack, 0.0, 10_000.0) {
            return Err("the stack can't be negative".into());
        }
        for street in 0..3 {
            for (name, list) in [("bet", &self.bet_sizes[street]), ("raise", &self.raise_sizes[street])] {
                if list.len() > 4 {
                    return Err(format!("at most 4 {name} sizes per street"));
                }
                if list.iter().any(|&x| !ok(x, 0.01, 10.0)) {
                    return Err(format!("{name} sizes must be between 1% and 1000% of the pot"));
                }
            }
        }
        if self.max_raises > 4 {
            return Err("at most 4 raises per street".into());
        }
        if !ok(self.allin_threshold, 0.05, 1.0) {
            return Err("all-in threshold must be between 0.05 and 1".into());
        }
        Ok(())
    }
}

pub fn presets() -> Vec<PostflopConfig> {
    vec![
        PostflopConfig {
            id: "srp-river".into(),
            name: "River · BTN vs BB".into(),
            description: "Single-raised pot, checked to the river on K72-9-4. One bet size and a raise.".into(),
            board: "Kh7d2c9s4h".into(),
            ranges: vec![
                "22-JJ,A2s-AJs,K2s-KJs,Q9s+,J9s+,T8s+,98s,87s,76s,65s,A2o-AJo,K8o-KJo,QTo+,JTo,T9o,98o".into(),
                "22-QQ,A2s+,K2s-KJs,Q9s+,J9s+,T8s+,98s,87s,76s,65s,54s,A2o+,K8o-KJo,QTo+,JTo,T9o".into(),
            ],
            bet_sizes: [vec![], vec![], vec![0.5, 1.0]],
            raise_sizes: [vec![], vec![], vec![0.7]],
            max_raises: 2,
            allow_allin: true,
            ..Default::default()
        },
        PostflopConfig {
            id: "srp-turn".into(),
            name: "Turn · BTN vs BB".into(),
            description: "Single-raised pot after a checked flop. Two turn sizes, one river size.".into(),
            board: "Kh7d2c9s".into(),
            bet_sizes: [vec![], vec![0.5, 1.0], vec![0.75]],
            raise_sizes: [vec![], vec![0.7], vec![0.7]],
            ..Default::default()
        },
        PostflopConfig {
            id: "srp-flop".into(),
            name: "Flop · BTN vs BB".into(),
            description: "Single-raised pot on K72 rainbow, the full flop, turn and river with a compact tree.".into(),
            bet_sizes: [vec![0.33], vec![0.75], vec![0.75]],
            raise_sizes: [vec![], vec![], vec![]],
            max_raises: 0,
            ..Default::default()
        },
        PostflopConfig {
            id: "3way-river".into(),
            name: "Three-way river · SB, BB, BTN".into(),
            description: "Button opened, both blinds called and it checked to the river.".into(),
            players: vec!["SB".into(), "BB".into(), "BTN".into()],
            ranges: vec![SB_FLAT.into(), BB_MULTI.into(), BTN_OPEN.into()],
            board: "Jh8d3c5s2h".into(),
            pot: 7.5,
            stack: 97.5,
            bet_sizes: [vec![], vec![], vec![0.66]],
            raise_sizes: [vec![], vec![], vec![0.7]],
            max_raises: 1,
            ..Default::default()
        },
        PostflopConfig {
            id: "3way-turn".into(),
            name: "Three-way turn · SB, BB, BTN".into(),
            description: "Button opened, both blinds called, the flop went check-check-check.".into(),
            players: vec!["SB".into(), "BB".into(), "BTN".into()],
            ranges: vec![SB_FLAT.into(), BB_MULTI.into(), BTN_OPEN.into()],
            board: "Jh8d3c5s".into(),
            pot: 7.5,
            stack: 97.5,
            bet_sizes: [vec![], vec![0.66], vec![0.66]],
            raise_sizes: [vec![], vec![], vec![]],
            max_raises: 0,
            ..Default::default()
        },
    ]
}
