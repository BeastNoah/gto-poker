//! `gto` – command-line front end.
//!
//! ```text
//! gto tree                              tree sizes for every table size and depth
//! gto solve <seats> <stack> [iterations] [config.json]
//! gto equity <class> <class>            e.g. gto equity AKs QQ
//! gto vsrandom <class>                  equity vs a random hand
//! ```

use poker_core::hands::{HandClass, NUM_CLASSES};
use preflop::data::{equity, pair_weights};
use preflop::{Solver, TableConfig, Tree, STACK_DEPTHS, TABLE_SIZES};
use std::time::Instant;

const H: usize = NUM_CLASSES;

fn class_id(label: &str) -> Option<usize> {
    (0..H).find(|&i| {
        HandClass::from_id(i)
            .label()
            .eq_ignore_ascii_case(label.trim())
    })
}

fn print_grid(title: &str, values: &[f32]) {
    println!("\n{title}");
    let ranks = "AKQJT98765432";
    print!("     ");
    for c in ranks.chars() {
        print!("{c:>4}");
    }
    println!();
    for (r, rc) in ranks.chars().enumerate() {
        print!("{rc:>5}");
        for c in 0..13 {
            print!("{:>4.0}", values[r * 13 + c] * 100.0);
        }
        println!();
    }
}

fn solve(args: &[String]) -> Result<(), String> {
    let seats: usize = args.first().and_then(|s| s.parse().ok()).unwrap_or(6);
    let stack: f32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(100.0);
    let iters: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1000);
    let cfg = match args.get(3) {
        Some(path) => {
            let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            serde_json::from_str(&text).map_err(|e| e.to_string())?
        }
        None => TableConfig::for_depth(seats, stack),
    };
    let mut s = Solver::new(cfg)?;
    let names = s.config.position_names();
    println!(
        "{}-handed, {}bb — {} decisions, {} terminals",
        s.seats(),
        s.config.stack,
        s.tree.num_decisions(),
        s.tree.num_terminals()
    );
    let mut solve_ms = 0.0;
    let mut done = 0;
    let checkpoints = [10, 25, 50, 100, 200, 400, 800, 1600, 3200, 6400, 12800];
    for &cp in checkpoints
        .iter()
        .filter(|&&c| c < iters)
        .chain(std::iter::once(&iters))
    {
        if cp <= done {
            continue;
        }
        let t = Instant::now();
        s.run(cp - done);
        solve_ms += t.elapsed().as_secs_f64() * 1000.0;
        done = cp;
        let e = s.exploitability();
        let gains: Vec<String> = e
            .gains
            .iter()
            .map(|g| format!("{:.0}", g * 1000.0))
            .collect();
        println!(
            "  iter {:>6}  {:>9.2} mbb/hand ({:.3}% pot)  per seat [{}]  solve {:>8.0} ms",
            done,
            e.mbb_per_hand,
            e.pct_pot,
            gains.join(" "),
            solve_ms
        );
    }
    let e = s.exploitability();
    let vals: Vec<String> = names
        .iter()
        .zip(&e.values)
        .map(|(n, v)| format!("{n} {v:+.3}"))
        .collect();
    println!(
        "values (bb/hand): {}  (sum {:+.4})",
        vals.join(", "),
        e.values.iter().sum::<f64>()
    );

    println!("\nFirst-in strategy (everyone before folds):");
    let mut sigma = vec![0f32; 5 * H];
    for (seat, name) in names.iter().enumerate().take(s.seats() - 1) {
        let node = s.jump_to_seat(0, seat).unwrap();
        s.average_strategy(node, &mut sigma);
        let n = &s.tree.nodes[node];
        let parts: Vec<String> = n
            .actions
            .iter()
            .enumerate()
            .map(|(a, act)| {
                let f: f32 = (0..H)
                    .map(|i| sigma[a * H + i] * s.combos()[i])
                    .sum::<f32>()
                    / 1326.0;
                format!("{} {:.1}%", act.label, f * 100.0)
            })
            .collect();
        println!("  {:<6} {}", name, parts.join(", "));
    }
    let node = s.jump_to_seat(0, 0).unwrap();
    s.average_strategy(node, &mut sigma);
    let open: Vec<f32> = (0..H).map(|i| 1.0 - sigma[i]).collect();
    print_grid(&format!("{} opens (% of hand)", names[0]), &open);
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result: Result<(), String> = match args.first().map(|s| s.as_str()) {
        Some("tree") => {
            for &seats in &TABLE_SIZES {
                for &d in &STACK_DEPTHS {
                    let t = Tree::build(&TableConfig::for_depth(seats, d)).unwrap();
                    println!(
                        "{seats}-handed {d:>4}bb: {:>6} decisions, {:>6} terminals",
                        t.num_decisions(),
                        t.num_terminals()
                    );
                }
            }
            Ok(())
        }
        Some("solve") => solve(&args[1..]),
        Some("equity") => (|| {
            let a =
                class_id(args.get(1).ok_or("usage: gto equity AKs QQ")?).ok_or("unknown hand")?;
            let b =
                class_id(args.get(2).ok_or("usage: gto equity AKs QQ")?).ok_or("unknown hand")?;
            println!(
                "{} vs {}: {:.2}%",
                HandClass::from_id(a).label(),
                HandClass::from_id(b).label(),
                equity().get(a, b) * 100.0
            );
            Ok(())
        })(),
        Some("vsrandom") => (|| {
            let a = class_id(args.get(1).ok_or("usage: gto vsrandom AA")?).ok_or("unknown hand")?;
            let w = pair_weights();
            let (mut num, mut den) = (0f64, 0f64);
            for j in 0..H {
                let k = a * H + j;
                num += (w[k] * equity().get(a, j)) as f64;
                den += w[k] as f64;
            }
            println!(
                "{} vs random: {:.2}%",
                HandClass::from_id(a).label(),
                num / den * 100.0
            );
            Ok(())
        })(),
        _ => {
            eprintln!("usage: gto <tree|solve|equity|vsrandom> …");
            Ok(())
        }
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
