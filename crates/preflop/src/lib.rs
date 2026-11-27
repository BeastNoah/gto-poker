//! Heads-up preflop solver.
//!
//! The game: two players, blinds/dead money as configured, a configurable raise
//! tree (open → 3-bet → 4-bet → 5-bet, plus all-in). When an all-in is called the
//! hand is settled by exact preflop all-in equity. When a non-all-in bet is called
//! the hand goes to the flop and is settled with an *equity realization* model:
//! the in-position player realizes `realization_ip` of their equity and the
//! out-of-position player `realization_oop`, normalized so the pot is shared in
//! full. A real postflop solve will replace that model later (see docs/ROADMAP.md).
//!
//! Strategies live on the 169 hand classes. Card removal between the two players
//! is exact: every class matchup is weighted by the number of non-conflicting
//! combo pairs, so the result equals solving over all 1326 combos.

#![allow(clippy::needless_range_loop)]

pub mod config;
pub mod data;
pub mod snapshot;
pub mod solver;
pub mod tree;
pub mod view;

pub use config::{presets, PreflopConfig};
pub use snapshot::Snapshot;
pub use solver::{ExploitInfo, Exploitability, PreflopSolver};
pub use tree::{ActionKind, Tree};
