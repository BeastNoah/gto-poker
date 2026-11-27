# Roadmap

The goal: a solver that handles preflop and postflop spots, runs fast, and is pleasant to study with.

## Done

### Preflop, version 1

- Heads-up preflop trees with configurable sizes, limps, all-in rules and dead money.
- Discounted CFR over 169 hand classes with exact card removal; exact best-response exploitability.
- Equity-realization model for pots that see a flop.

### Multiway preflop

- N-player preflop trees (two to six seats) with open, 3-bet and 4-bet sizes, squeeze sizing per caller, raise caps, optional limps and cold-called 3-bets.
- Monte Carlo CFR with external sampling, vectorized over the traverser's 169 classes; one deal (and one board evaluation) serves every player. Linear equity-realization model for multiway flops.
- Checked against the exact heads-up push/fold equilibrium.

### Postflop, version 1

- Flop, turn and river trees for two or three players: bet sizes as % of pot per street, raises as % of the pot after calling, raise caps, all-in threshold; chance nodes for every turn and river card.
- Discounted CFR over concrete combos; O(n) two-player showdowns and an exact three-player showdown via inclusion–exclusion over shared cards (both checked against brute force).
- Best-response exploitability (three players: average best-response gain), memory guard on tree size, rayon over chance nodes natively, wasm SIMD in the browser.
- UI: board picker, ranges as text with a live preview, card picker at chance nodes, per-combo detail, "Play this flop" from a preflop result.

### Player profiles

- Balanced, calling station, nit, maniac, polarized and honest, each with an intensity. Profiles transform the equilibrium by where each hand ranks in the range, the continuing range and the betting range.
- Every solver locks the profiled players and re-solves the hero (warm-started), showing the adjusted strategy, the equilibrium, a change heat map and the EV gained.

## Next: speed and memory

- Multithreading in the browser (wasm threads + SharedArrayBuffer, which needs cross-origin isolation headers). Flop solves are about 2.5 s per iteration single-threaded in WebAssembly; four threads would make them practical.
- Suit isomorphism on the flop and turn (two-tone and monotone boards shrink the turn by a quarter to a half).
- Compressed storage (16-bit regrets and strategy sums) so wide-range 100bb flops fit in a browser tab; the default flop preset needs about 660 MB today.
- A faster three-way showdown: the current exact evaluation is O(52·n) per terminal, which makes three-way turns about a second per iteration in the browser.

## Next: study features

- Save and load solutions; export ranges as text for other tools.
- Aggregate reports across many flops.
- Custom node locking: set one opponent node by hand instead of through a profile.
- Profiles that differ by street (for example a player who calls the flop too much but folds the river too often), and fitting a profile to observed frequencies.
- Rake (percentage and cap) in called pots.

## Joining preflop and postflop

- Replace the equity-realization model at preflop terminals with values from postflop solves (or a learned approximation of them), making preflop solutions consistent with postflop play.

## Desktop

- A desktop build (for example Tauri) for postflop trees that are too large for a browser tab, using native threads.
