//! Postflop solver for two or three players.
//!
//! The game starts on a given flop, turn or river with a range for each player, a
//! pot and equal stacks behind. Betting follows a configurable tree (bet sizes as a
//! share of the pot per street, raises, all-in rules); the turn and river are chance
//! nodes over every remaining card.
//!
//! Strategies live on concrete combos. Showdowns and folds are evaluated with exact
//! card removal between every pair of players (see [`showdown`]), and the solver is
//! the same Discounted CFR used preflop. With three players CFR has no equilibrium
//! guarantee; the solver reports each player's best-response gain instead.

#![allow(clippy::needless_range_loop)]

pub mod config;
pub mod showdown;
pub mod solver;
pub mod tree;
pub mod view;

pub use config::{presets, PostflopConfig};
pub use solver::{Exploitability, PostflopSolver, Src};
