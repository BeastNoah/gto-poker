# GTO Poker

[![Tests](https://github.com/BeastNoah/gto-poker/actions/workflows/ci.yml/badge.svg)](https://github.com/BeastNoah/gto-poker/actions/workflows/ci.yml)

A solver for game-theory-optimal poker, written in Rust. It computes Nash equilibrium strategies for heads-up play by counterfactual regret minimization, extends the same methods to games with up to six players, and finds the best response to opponents who play badly in a specific way. The engine runs natively or in the browser through WebAssembly, with a React interface for studying the results.

![Three-way river: the small blind plays like a maniac, the button's strategy adjusts](docs/screenshot.png)

## At a glance

| Topic | In this project |
| --- | --- |
| Equilibrium computation | Discounted CFR, solved to 0.01% of the pot heads-up preflop, with exploitability measured exactly by best response |
| Monte Carlo methods | External-sampling MCCFR for three to six players, where exact equity tables would be too large |
| Exact probability | Card removal between all players by combo counting and inclusion–exclusion, checked against brute force |
| Best response | Opponents locked to a biased strategy, and the expected value gained by exploiting them |
| Performance | O(n) showdown evaluation, parallel turn and river solving with rayon, SIMD in WebAssembly |
| Validation | Published equities, a known push/fold equilibrium and a textbook toy game ([results](#checks-it-passes)) |

**Known limits:** preflop pots that see a flop are valued with an equity-realization model, not a full postflop solve. With three or more players, CFR has no equilibrium guarantee, so those results are approximations. The [roadmap](docs/ROADMAP.md) covers both.

## What it does

- **Heads-up preflop, exact**: blinds, dead money, stack depth, open / limp / 3-bet / 4-bet / 5-bet sizes and all-in rules are all configurable. Presets: heads-up 100bb and 40bb, 6-max BTN vs BB, 6-max SB vs BB, and 10bb push/fold.
- **Preflop with three to six players**: three-handed, 6-max from the cutoff, the full 6-max table and three-handed push/fold, with sizes, raise caps, limps and cold-calls configurable.
- **Postflop for two or three players**: pick a board (flop, turn or river), give each player a range in the usual text format, set the pot, stacks and bet sizes per street. Turn and river cards are dealt in the tree, so you can walk any runout. "Play this flop" on a preflop result opens the postflop solver with both (or all three) ranges, the pot and stacks filled in.
- **Player profiles**: give each opponent a profile (balanced, calling station, nit, maniac, polarized, honest) and an intensity. The opponent is locked to that tendency and your strategy is re-solved as the best response, so you see how to exploit them, how far that strays from GTO (a "change vs GTO" heat map) and how much it gains.
- **Strategy explorer**: walk the action tree, see every hand's action mix in the 13×13 grid (cell height shows how much of the hand is still in range), switch to a per-hand EV heat map, and pin a hand to see its frequencies, EV per action, equity, and postflop its individual combos.
- **Runs in the browser**: the solvers run in a Web Worker. Heads-up 100bb preflop solves to 0.01% of the pot in about a second; a river in well under a second; a turn in about ten seconds; three-handed preflop in about half a minute.

## How it solves

- **Heads-up preflop**: Discounted CFR (α = 1.5, β = 0, γ = 2) over the 169 hand classes. Every class matchup is weighted by its number of non-overlapping combo pairs, so card removal is exact. All-in pots use a 169×169 equity table (400,000 boards per matchup); called pots that see a flop use an equity-realization model. Exploitability is exact.
- **Postflop**: the same Discounted CFR, over concrete combos. Showdowns are evaluated with an O(n) sweep over hands sorted by strength; with three players, an inclusion–exclusion over shared cards keeps card removal between *all three* players exact (checked against brute force). Every node is visited every iteration so the discounting stays consistent (pruning unreached branches stalled convergence behind rarely used all-ins). Natively the turn and river chance nodes are solved in parallel.
- **Preflop with three or more players**: CFR has no equilibrium guarantee beyond two players, and exact multiway equity tables would be enormous, so this uses Monte Carlo CFR with external sampling: each iteration deals the other players' hands and a board, samples their actions, and updates the traversing player for all 169 classes at once (only hands that avoid the dealt cards count, so card removal is exact in expectation). All-in pots are settled by the dealt board; called pots use a linear equity-realization model where what the out-of-position players give up goes to the player in position. Convergence is shown as how far the strategy still moves.
- **Profiles**: a profile transforms the equilibrium per hand, using where the hand ranks in the player's range, among the hands that would continue, and among the hands that would bet. A nit trims the weak end of what would continue, a calling station turns folds into calls, a maniac turns checks into bets, and so on. The profiled players are locked and only the hero keeps learning, warm-started from the equilibrium, so the result is the hero's best response. Profiles work the same in every solver.

### Checks it passes

| Check | Result |
| --- | --- |
| 7-card evaluator over all 133,784,560 hands | Category counts match exactly |
| AsAh vs KdKc, exact enumeration | 81.26% (published: 81.3%) |
| AA / 72o / 32o vs a random hand | 85.20% / 34.58% / 32.31% |
| AA vs two random hands (sampled solver) | ≈ 73% (published: 73.4%) |
| 10bb heads-up push/fold Nash, exact solver | SB shoves 58.3%, published ≈ 58% |
| 10bb heads-up push/fold Nash, sampled multiway solver | SB shoves 53–63%, BB calls 32–42% |
| River toy game (Mathematics of Poker, ch. 14), pot-sized bet | Bluffs 1 for every 2 value bets, caller calls 50% |
| Two- and three-player showdown sums vs brute force (incl. ties on paired and board-plays boards) | Equal to 1e-6 |
| Constant-sum check (game values add up to the pot) | Holds within 0.002 bb |

## Run it

You need Rust (stable) with the WebAssembly target, `wasm-bindgen-cli` 0.2.130 and Node 20 or newer.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130

cd web
npm install
npm run wasm      # builds the Rust solver into web/src/wasm/
npm run dev       # http://localhost:5173
```

Command line:

```sh
cargo run --release -p gto-cli -- presets
cargo run --release -p gto-cli -- solve hu-100 5000          # prints convergence + SB opening grids
cargo run --release -p gto-cli -- solve my-spot.json 2000 --json out.json
cargo run --release -p gto-cli -- equity AKs QQ
cargo run --release -p gto-cli -- postflop srp-turn 200      # presets: srp-river, srp-turn, srp-flop, 3way-river, 3way-turn
cargo run --release -p gto-cli -- multiway 6max-100 1000000  # presets: 3max-100, 6max-co-100, 6max-100, 3max-pushfold-10
```

The postflop and multiway commands also take a JSON config file (the same fields as the presets in `crates/postflop/src/config.rs` and `crates/multiway/src/config.rs`).

Tests:

```sh
cargo test --release                                   # fast suite
cargo test --release -p poker-core -- --include-ignored  # adds exhaustive evaluator checks
```

Regenerate the equity table (about 2.5 minutes on 2 cores):

```sh
cargo run --release -p poker-core --example gen_equity -- 400000 data/preflop_equity.bin
```

## Layout

```
crates/poker-core    cards, combos, ranges, 7-card evaluator, 169 hand classes, equity table,
                     player profiles, the node view every solver produces
crates/preflop       heads-up preflop: config + presets, betting tree, DCFR solver
crates/multiway      preflop for 2–6 players: N-player tree, sampled MCCFR
crates/postflop      flop/turn/river for 2–3 players: tree with chance nodes, exact showdowns, DCFR
crates/solver-wasm   wasm-bindgen bindings used by the web worker (one Session type for all solvers)
crates/cli           `gto` command-line tool
data/                precomputed preflop equity table
web/                 React + Vite UI (solver runs in src/solver.worker.ts)
docs/                roadmap, screenshot
```
