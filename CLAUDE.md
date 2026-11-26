# GTO Poker: notes for Claude

A GTO poker solver: Rust engine (native + WebAssembly) and a React web UI. Preflop works; postflop is next (docs/ROADMAP.md). The owner wants it to solve preflop and postflop spots, run efficiently, and look good.

## Commands

- Rust tests: `cargo test --release` (debug builds are slow for the evaluator tests). Exhaustive checks: `cargo test --release -p poker-core -- --include-ignored`.
- CLI: `cargo run --release -p gto-cli -- solve hu-100 5000` prints convergence and the SB opening grids.
- Web: `cd web && npm run wasm && npm run dev`. Re-run `npm run wasm` after any Rust change the UI depends on; `web/src/wasm/` is generated and gitignored.
- Type-check and build the UI: `cd web && npx tsc -p . && npx vite build`.

## Architecture

- `crates/poker-core`: card = `rank * 4 + suit` (rank 0 = 2 … 12 = A; suits c, d, h, s). `eval::evaluate` handles 5–7 cards, higher is better. Hand classes use grid order: id = row * 13 + col, row/col 0 = ace; diagonal pairs, upper-right suited, lower-left offsuit.
- `crates/preflop`: `PreflopConfig` (serde, all amounts in bb; player 0 acts first preflop) → `Tree::build` → `PreflopSolver` (DCFR, alternating updates) → `Snapshot` (JSON the UI reads).
- Terminal values are 169×169 matrices pre-multiplied by `pair_weights` (non-overlapping combo-pair counts). That is what makes card removal exact; keep any new payoff in that form.
- The game is constant-sum: the two players' values always add up to `dead_money`. Exploitability = (BR0 + BR1 − dead) / 2.
- `crates/solver-wasm` wraps the solver for `web/src/solver.worker.ts`, which streams progress and snapshots to `App.tsx`.

## Invariants to keep

- Every solver change keeps `pushfold_10bb_converges_to_known_equilibrium` passing (SB shoves ≈ 58% at 10bb) and exploitability falling in `hu100_exploitability_falls`.
- Validate poker maths against published numbers, not intuition; add the reference to a test.
- `data/preflop_equity.bin` is embedded with `include_bytes!`. Regenerate it with the `gen_equity` example only if the format or evaluator changes.

## UI conventions

- Design tokens live at the top of `web/src/styles.css`; action colours in `web/src/model.ts` (fold blue, call green, raises in escalating reds, all-in purple; brass is the UI accent).
- Typeface: Archivo variable, using its width axis (wide for titles, condensed for grid labels and dense numbers).
- Copy: plain, sentence case, says what happens. No all-caps labels.
- Check UI changes with screenshots (headless Chrome via Playwright is available in the cloud workspace) at desktop and 390px mobile widths.
