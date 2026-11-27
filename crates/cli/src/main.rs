//! `gto` – command-line front end.
//!
//! ```text
//! gto presets                         list built-in scenarios
//! gto solve <preset|config.json> [iterations] [--json out.json]
//! gto equity <class> <class>          e.g. gto equity AKs QQ
//! gto vsrandom <class>                equity vs a random hand
//! gto postflop <preset|config.json> [iterations]
//! gto multiway <preset|config.json> [iterations]
//! ```

use poker_core::hands::{HandClass, NUM_CLASSES};
use preflop::data::{class_combos, equity, pair_weights};
use preflop::{presets, PreflopConfig, PreflopSolver, Snapshot};
use std::time::Instant;

fn class_id(label: &str) -> Option<usize> {
    let up = label.trim();
    (0..NUM_CLASSES).find(|&i| HandClass::from_id(i).label().eq_ignore_ascii_case(up))
}

fn load_config(arg: &str) -> Result<PreflopConfig, String> {
    if let Some(p) = presets().into_iter().find(|c| c.id == arg) {
        return Ok(p);
    }
    let text = std::fs::read_to_string(arg).map_err(|e| format!("{arg}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{arg}: {e}"))
}

fn print_grid(title: &str, values: &[f32]) {
    println!("\n{title}");
    let ranks = "AKQJT98765432";
    print!("     ");
    for c in ranks.chars() {
        print!("{c:>5}");
    }
    println!();
    for (r, rc) in ranks.chars().enumerate() {
        print!("{rc:>5}");
        for c in 0..13 {
            print!("{:>5.0}", values[r * 13 + c] * 100.0);
        }
        println!();
    }
}

fn solve(args: &[String]) -> Result<(), String> {
    let cfg = load_config(
        args.first()
            .ok_or("usage: gto solve <preset|config.json> [iterations]")?,
    )?;
    let iters: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1000);
    let json_out = args
        .iter()
        .position(|a| a == "--json")
        .and_then(|i| args.get(i + 1));

    let mut s = PreflopSolver::new(cfg)?;
    println!(
        "{} — {} decision nodes, {} terminals",
        s.config.name,
        s.tree.num_decisions(),
        s.tree.num_terminals()
    );
    let start = Instant::now();
    let mut done = 0;
    let checkpoints = [10, 50, 100, 250, 500, 1000, 2000, 5000, 10000, 20000];
    for &cp in checkpoints
        .iter()
        .filter(|&&c| c <= iters)
        .chain(std::iter::once(&iters))
    {
        if cp <= done {
            continue;
        }
        s.run(cp - done);
        done = cp;
        let e = s.exploitability();
        println!(
            "  iter {:>6}  exploitability {:>9.3} mbb/hand  ({:.4}% pot)  {:>7.0} ms",
            done,
            e.mbb_per_hand,
            e.pct_pot,
            start.elapsed().as_secs_f64() * 1000.0
        );
    }
    let gv = s.game_value();
    println!(
        "game value: {} {:+.4} bb, {} {:+.4} bb",
        s.config.players[0], gv[0], s.config.players[1], gv[1]
    );

    let snap = Snapshot::capture(&s);
    let combos = class_combos();
    let root = &snap.nodes[0];
    println!("\n{} at root:", s.config.players[0]);
    for (a, act) in root.actions.iter().enumerate() {
        let f: f64 = (0..NUM_CLASSES)
            .map(|i| (root.strategy[a * NUM_CLASSES + i] * combos[i]) as f64)
            .sum::<f64>()
            / 1326.0;
        println!("  {:<14} {:>6.1}%", act.label, f * 100.0);
    }
    for (a, act) in root.actions.iter().enumerate() {
        if act.kind != preflop::ActionKind::Fold {
            print_grid(
                &format!("{} {} (% of hand)", s.config.players[0], act.label),
                &root.strategy[a * NUM_CLASSES..(a + 1) * NUM_CLASSES],
            );
        }
    }
    if let Some(path) = json_out {
        std::fs::write(path, snap.to_json()).map_err(|e| e.to_string())?;
        println!("\nwrote snapshot to {path}");
    }
    Ok(())
}

fn postflop_cmd(args: &[String]) -> Result<(), String> {
    let arg = args.first().ok_or("usage: gto postflop <preset|config.json> [iterations]")?;
    let cfg = match postflop::presets().into_iter().find(|c| &c.id == arg) {
        Some(c) => c,
        None => {
            let text = std::fs::read_to_string(arg).map_err(|e| format!("{arg}: {e}"))?;
            serde_json::from_str(&text).map_err(|e| format!("{arg}: {e}"))?
        }
    };
    let iters: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(500);
    let start = Instant::now();
    let mut s = postflop::PostflopSolver::new(cfg, 4096)?;
    println!(
        "{} — {} nodes ({} decisions), {} showdown boards, hands {:?}, {:.0} MB, built in {:.0} ms",
        s.config.name,
        s.tree.nodes.len(),
        s.tree.num_decisions(),
        s.tree.boards.len(),
        s.hands.iter().map(|h| h.len()).collect::<Vec<_>>(),
        s.memory_bytes() as f64 / 1048576.0,
        start.elapsed().as_secs_f64() * 1000.0
    );
    let start = Instant::now();
    let mut done = 0;
    for &cp in [10u32, 25, 50, 100, 200, 500, 1000, 2000, 5000].iter().filter(|&&c| c <= iters).chain(std::iter::once(&iters)) {
        if cp <= done {
            continue;
        }
        s.run(cp - done);
        done = cp;
        let solve_ms = start.elapsed().as_secs_f64() * 1000.0;
        let t = Instant::now();
        let e = s.exploitability();
        println!(
            "  iter {:>5}  exploitability {:>9.3} mbb/hand ({:.3}% pot)  values {:?}  {:>8.0} ms (+{:.0} ms check)",
            done,
            e.mbb_per_hand,
            e.pct_pot,
            e.value.iter().map(|v| (v * 1000.0).round() / 1000.0).collect::<Vec<_>>(),
            solve_ms,
            t.elapsed().as_secs_f64() * 1000.0
        );
    }
    Ok(())
}

fn multiway_cmd(args: &[String]) -> Result<(), String> {
    let arg = args.first().ok_or("usage: gto multiway <preset|config.json> [iterations]")?;
    let cfg = match multiway::presets().into_iter().find(|c| &c.id == arg) {
        Some(c) => c,
        None => {
            let text = std::fs::read_to_string(arg).map_err(|e| format!("{arg}: {e}"))?;
            serde_json::from_str(&text).map_err(|e| format!("{arg}: {e}"))?
        }
    };
    let iters: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(200_000);
    let mut s = multiway::MultiwaySolver::new(cfg)?;
    println!(
        "{} — {} nodes ({} decisions), {:.0} MB",
        s.config.name,
        s.tree.nodes.len(),
        s.tree.num_decisions(),
        s.memory_bytes() as f64 / 1048576.0
    );
    let start = Instant::now();
    let chunk = (iters / 10).max(1);
    let mut done = 0;
    while done < iters {
        let k = chunk.min(iters - done);
        s.run(k);
        done += k;
        println!(
            "  iter {:>9}  strategy moved {:>6.3}%  {:>8.0} ms",
            done,
            s.movement() * 100.0,
            start.elapsed().as_secs_f64() * 1000.0
        );
    }
    let v = s.node_view(0, 0);
    for (a, act) in v.actions.iter().enumerate() {
        let f: f32 = (0..169).map(|c| v.strategy[a * 169 + c] * poker_core::HandClass::from_id(c).num_combos() as f32).sum::<f32>() / 1326.0;
        println!("  {} {:<14} {:>6.1}%", s.config.players[0], act.label, f * 100.0);
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(|s| s.as_str()) {
        Some("presets") => {
            for p in presets() {
                println!("{:<14} {:<28} {}", p.id, p.name, p.description);
            }
            Ok(())
        }
        Some("solve") => solve(&args[1..]),
        Some("postflop") => postflop_cmd(&args[1..]),
        Some("multiway") => multiway_cmd(&args[1..]),
        Some("equity") => (|| {
            let a =
                class_id(args.get(1).ok_or("usage: gto equity AKs QQ")?).ok_or("unknown hand")?;
            let b =
                class_id(args.get(2).ok_or("usage: gto equity AKs QQ")?).ok_or("unknown hand")?;
            let e = equity().get(a, b);
            println!(
                "{} vs {}: {:.2}%",
                HandClass::from_id(a).label(),
                HandClass::from_id(b).label(),
                e * 100.0
            );
            Ok::<(), String>(())
        })(),
        Some("vsrandom") => (|| {
            let a = class_id(args.get(1).ok_or("usage: gto vsrandom AA")?).ok_or("unknown hand")?;
            let w = pair_weights();
            let (mut num, mut den) = (0f64, 0f64);
            for j in 0..NUM_CLASSES {
                let k = a * NUM_CLASSES + j;
                num += (w[k] * equity().get(a, j)) as f64;
                den += w[k] as f64;
            }
            println!(
                "{} vs random: {:.2}%",
                HandClass::from_id(a).label(),
                num / den * 100.0
            );
            Ok::<(), String>(())
        })(),
        _ => {
            eprintln!("usage: gto <presets|solve|equity|vsrandom> …");
            Ok(())
        }
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
