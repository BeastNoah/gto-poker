//! Core poker primitives shared by every solver in this workspace.
//!
//! * [`card`]   – card encoding (`0..52`, `rank * 4 + suit`) and parsing.
//! * [`combo`]  – dense indexing of the 1,326 two-card combos.
//! * [`range`]  – hand ranges and the usual range text format.
//! * [`profile`] – player profiles (calling station, nit, …) as strategy transforms.
//! * [`eval`]   – a branch-light 5–7 card hand evaluator.
//! * [`hands`]  – the 169 preflop hand classes laid out as the familiar 13×13 grid.
//! * [`equity`] – the preflop all-in equity table (169×169) and its generator.
//! * [`rng`]    – a tiny, dependency-free PRNG for Monte Carlo work.

// Index loops over fixed-size 169-element rows are the clearest form for this maths.
#![allow(clippy::needless_range_loop)]

pub mod card;
pub mod combo;
pub mod equity;
pub mod eval;
pub mod hands;
pub mod profile;
pub mod range;
pub mod view;
pub mod rng;

pub use card::Card;
pub use hands::{HandClass, NUM_CLASSES};
