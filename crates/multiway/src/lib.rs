//! Preflop for two to six players.
//!
//! CFR for more than two players has no equilibrium guarantee, and exact
//! vector-form CFR needs multiway equity tables that are far too large. This crate
//! uses Monte Carlo CFR with external sampling instead: each iteration deals the
//! opponents' hands and a board, samples the opponents' actions, and updates the
//! traversing player for all 169 hand classes at once (only hands that don't
//! conflict with the dealt cards count, so card removal is exact in expectation).
//!
//! All-in pots are settled by the dealt board. Called pots that see a flop use a
//! linear equity-realization model: every player keeps `realization` of their
//! equity, and what the others give up goes to the player in position.

#![allow(clippy::needless_range_loop)]

pub mod config;
pub mod solver;
pub mod tree;
pub mod view;

pub use config::{presets, MultiwayConfig};
pub use solver::MultiwaySolver;
