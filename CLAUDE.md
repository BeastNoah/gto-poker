# GTO Poker: notes for Claude

A GTO poker solver: Rust engine (native + WebAssembly) and a React web UI. Full-table preflop works (heads-up, 6-max, 8-max; 10–500bb); postflop is next (docs/ROADMAP.md). The owner wants it to solve preflop and postflop spots, run efficiently, and look good.

## Commands

- Rust tests: `cargo test --release` (debug builds are slow for the evaluator tests). Exhaustive checks: `cargo test --release -p poker-core -- --include-ignored`.
- CLI: `cargo run --release -p gto-cli -- solve 6 100 400` prints convergence, per-seat gains and first-in ranges. `-- tree` prints tree sizes.
- Timing: `cargo run --release -p preflop --example bench -- <seats> <stack> <iters>`.
- Web: `cd web && npm run wasm && npm run dev`. Re-run `npm run wasm` after any Rust change the UI depends on; `web/src/wasm/` is generated and gitignored. `.cargo/config.toml` turns on WebAssembly SIMD and a 4 MB stack.
- Type-check and build the UI: `cd web && npx tsc -p . && npx vite build`.

## Architecture

- `crates/poker-core`: card = `rank * 4 + suit` (rank 0 = 2 … 12 = A; suits c, d, h, s). `eval::evaluate` handles 5–7 cards, higher is better. Hand classes use grid order: id = row * 13 + col, row/col 0 = ace; diagonal pairs, upper-right suited, lower-left offsuit.
- `crates/preflop`:
  - `config.rs`: `TableConfig` (serde, amounts in bb). Seats are in preflop order: seat 0 acts first, the last seat is the BB; heads-up seat 0 is SB/BTN. `TableConfig::for_depth(seats, stack)` holds the default sizes per depth.
  - `tree.rs`: full-table tree. Rules: only SB limps; a call is allowed only while fewer than two players are in at the current bet (so every flop is heads-up); facing a 3-bet+ only involved players may call; from the 5-bet on only involved players make sized raises. Terminals: `Uncontested`, `Showdown` (all-in), `Flop` (realization index).
  - `solver.rs`: N-player DCFR. Reach is a 169-vector per seat, modified in place and restored. Pot terminals use 169×169 matrices pre-multiplied by `pair_weights / 1225` (exact card removal between the two players); folded players enter as range masses. `EXPLORE` (0.002) floors opponents' action probabilities during training; `SKIP_BELOW` drops exploration noise from terminal products. `folded_value` short-cuts subtrees after the traverser folded.
  - `query.rs`: `node_info` (actions, actor strategy, every seat's reach, actor EV per class and per action, path) and `jump_to_seat` (fold forward to a seat's decision, else back to its last one).
- `crates/solver-wasm`: `TableSession` for `web/src/solver.worker.ts`, which streams progress and answers node/jump requests between solve chunks.
- Web: `App.tsx` (state, worker protocol), `components/Table.tsx` (clickable seats), `Grid`, `ActionBar`, `Breadcrumbs`, `HandDetail`, `Settings`, `Convergence`.

## Invariants to keep

- `pushfold_10bb_converges_to_known_equilibrium` (SB shoves ≈ 58% at 10bb), `heads_up_100bb_exploitability_falls` and `six_max_converges_and_opens_tighter_early` (UTG 13–22%, BTN 38–55%) keep passing.
- Exploitability must keep falling with iterations. If it plateaus while strategies stop changing, training and evaluation disagree: look for lines that stopped being explored.
- Validate poker maths against published numbers, not intuition; add the reference to a test.
- `data/preflop_equity.bin` is embedded with `include_bytes!`. Regenerate it with the `gen_equity` example only if the format or evaluator changes.

## UI conventions

- Design tokens live at the top of `web/src/styles.css`; action colours in `web/src/model.ts` (fold blue, call green, raises in escalating reds, all-in purple; brass is the UI accent).
- Typeface: Archivo variable, using its width axis (wide for titles, condensed for grid labels and dense numbers).
- Copy: plain, sentence case, says what happens. No all-caps labels, no middle-dot meta strings.
- Check UI changes with screenshots (headless Chrome via Playwright is available in the cloud workspace) at desktop and 390px mobile widths, including 8-max where the table is most crowded.
