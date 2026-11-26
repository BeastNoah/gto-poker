//! Full-table preflop solver.
//!
//! The game: 2 to 8 players, blinds and antes, a configurable raise tree (open,
//! 3-bet/squeeze, 4-bet, 5-bet, all-in). Every pot that reaches the flop is
//! heads-up (see [`tree`]). When an all-in is called the hand is settled by exact
//! preflop all-in equity; when a smaller bet is called the hand goes to the flop
//! and is settled by an *equity realization* model.
//!
//! Strategies live on the 169 hand classes. Card removal between the two players
//! in a pot is exact (combo-pair weights); removal against players who folded is
//! ignored, as in most preflop solvers.

#![allow(clippy::needless_range_loop)]

pub mod config;
pub mod data;
pub mod query;
pub mod solver;
pub mod tree;

pub use config::{TableConfig, STACK_DEPTHS, TABLE_SIZES};
pub use query::NodeInfo;
pub use solver::{Exploitability, Solver};
pub use tree::{ActionKind, Tree};
