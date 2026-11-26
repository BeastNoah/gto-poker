//! Quick timing: `cargo run --release -p preflop --example bench -- <seats> <stack> <iters>`
use preflop::{Solver, TableConfig};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seats = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(6);
    let stack = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(100.0);
    let iters = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(20);
    let mut s = Solver::new(TableConfig::for_depth(seats, stack)).unwrap();
    let t = std::time::Instant::now();
    s.run(iters);
    println!(
        "{:.2} ms/iter",
        t.elapsed().as_secs_f64() * 1000.0 / iters as f64
    );
}
