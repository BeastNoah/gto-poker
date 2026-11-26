//! Generate `data/preflop_equity.bin` (169×169 class-vs-class all-in equity).
//!
//! ```sh
//! cargo run --release -p poker-core --example gen_equity -- [samples_per_matchup] [out_path]
//! ```
//! Default: 200,000 boards per class matchup (standard error ≈ 0.1 percentage points).

use poker_core::equity::{class_vs_class, EquityTable};
use poker_core::hands::NUM_CLASSES;
use rayon::prelude::*;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let samples: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(200_000);
    let out = args
        .get(2)
        .cloned()
        .unwrap_or_else(|| "data/preflop_equity.bin".to_string());

    let pairs: Vec<(usize, usize)> = (0..NUM_CLASSES)
        .flat_map(|i| (i + 1..NUM_CLASSES).map(move |j| (i, j)))
        .collect();
    eprintln!(
        "computing {} class matchups × {} boards on {} threads…",
        pairs.len(),
        samples,
        rayon::current_num_threads()
    );
    let start = Instant::now();
    let upper: Vec<(usize, usize, f64)> = pairs
        .par_iter()
        .map(|&(i, j)| {
            let seed = (i as u64) << 32 | j as u64;
            (i, j, class_vs_class(i, j, samples, seed))
        })
        .collect();
    let table = EquityTable::from_upper(&upper);
    std::fs::write(&out, table.to_bytes()).expect("write equity table");
    eprintln!("wrote {out} in {:.1}s", start.elapsed().as_secs_f64());
}
