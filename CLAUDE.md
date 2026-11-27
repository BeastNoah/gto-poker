# GTO Poker: notes for Claude

A GTO poker solver: Rust engine (native + WebAssembly) and a React web UI. Heads-up preflop (exact), preflop for 2–6 players (sampled), postflop for 2–3 players, and player profiles that re-solve the hero against locked opponents. See docs/ROADMAP.md. The owner wants it to solve preflop and postflop spots, run efficiently, and look good.

## Commands

- Rust tests: `cargo test --release` (debug builds are slow for the evaluator tests). Exhaustive checks: `cargo test --release -p poker-core -- --include-ignored`.
- CLI: `cargo run --release -p gto-cli -- solve hu-100 5000` prints convergence and the SB opening grids; `postflop <preset> [iters]` and `multiway <preset> [iters]` benchmark the other solvers (postflop runs multithreaded natively, so compare single-threaded with `RAYON_NUM_THREADS=1`).
- Web: `cd web && npm run wasm && npm run dev`. Re-run `npm run wasm` after any Rust change the UI depends on; `web/src/wasm/` is generated and gitignored. The wasm build enables SIMD128.
- Type-check and build the UI: `cd web && npx tsc -p . && npx vite build`.

## Architecture

- `crates/poker-core`: card = `rank * 4 + suit` (rank 0 = 2 … 12 = A; suits c, d, h, s). `eval::evaluate` handles 5–7 cards, higher is better. Hand classes use grid order: id = row * 13 + col, row/col 0 = ace; diagonal pairs, upper-right suited, lower-left offsuit. `combo` indexes the 1,326 combos, `range` parses range text, `profile` holds the player profiles, `view::NodeView` is the one node shape every solver returns to the UI.
- `crates/preflop`: `PreflopConfig` (serde, all amounts in bb; player 0 acts first preflop) → `Tree::build` → `PreflopSolver` (DCFR, alternating updates) → `Snapshot` (JSON the UI reads).
- Terminal values are 169×169 matrices pre-multiplied by `pair_weights` (non-overlapping combo-pair counts). That is what makes card removal exact; keep any new payoff in that form.
- The game is constant-sum: the two players' values always add up to `dead_money`. Exploitability = (BR0 + BR1 − dead) / 2.
- `crates/postflop`: `PostflopConfig` (players in postflop order, ranges as text, board, pot, stack, sizes per street) → `Tree::build` (chance nodes for turn/river, stops at a memory cap) → `PostflopSolver` (DCFR over combos). `showdown.rs` holds the two- and three-player evaluators; keep them exact and keep the brute-force tests. CFR visits every node every iteration; don't prune zero-reach branches in `cfr` (it stalls convergence with DCFR's discounting).
- `crates/multiway`: N-player preflop, external-sampling MCCFR vectorized over the traverser's 169 classes. It's sampled, so tests use wide tolerances; it has no exploitability, the UI shows strategy movement instead.
- Profiles: `apply_profiles(hero, tendencies)` saves the equilibrium, locks profiled opponents to `profile::apply` of it, resets the hero's averages and keeps the hero's regrets; `run` then trains only the hero. `clear_profiles` restores the equilibrium.
- `crates/solver-wasm` exposes one `Session` (kind `preflop` | `multiway` | `postflop`) to `web/src/solver.worker.ts`, which runs the solve, then the profile adjustment, and answers node requests (`node(id, detail)`; detail adds EVs and equities, which are expensive postflop). `App.tsx` asks for nodes on demand; it never holds the whole tree.

## Invariants to keep

- Every solver change keeps `pushfold_10bb_converges_to_known_equilibrium` passing (SB shoves ≈ 58% at 10bb) and exploitability falling in `hu100_exploitability_falls`. Postflop changes keep `river_toy_game_matches_theory` (bluff:value 1:2, call 50%) and `river_with_all_ins_keeps_converging`; multiway changes keep `heads_up_pushfold_matches_exact_solver`.
- Validate poker maths against published numbers, not intuition; add the reference to a test.
- `data/preflop_equity.bin` is embedded with `include_bytes!`. Regenerate it with the `gen_equity` example only if the format or evaluator changes.

## UI conventions

- Design tokens live at the top of `web/src/styles.css`; action colours in `web/src/model.ts` (fold blue, call green, raises in escalating reds, all-in purple; brass is the UI accent).
- Typeface: Archivo variable, using its width axis (wide for titles, condensed for grid labels and dense numbers).
- Copy: plain, sentence case, says what happens. No all-caps labels.
- Check UI changes with screenshots (headless Chrome via Playwright is available in the cloud workspace) at desktop and 390px mobile widths.
