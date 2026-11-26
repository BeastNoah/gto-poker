# Roadmap

The goal: a solver that handles preflop and postflop spots, runs fast, and is pleasant to study with.

## Done: preflop, version 1

- Heads-up preflop trees with configurable sizes, limps, all-in rules and dead money.
- Discounted CFR over 169 hand classes with exact card removal; exact best-response exploitability.
- Equity-realization model for pots that see a flop.
- Web UI: presets, settings, live convergence, tree navigation, strategy grid, EV heat map, hand detail.

## Next: preflop, version 2

- Save and load solutions; export ranges as text (e.g. `AA,AKs,KQo:0.5`) for other tools.
- Hand-specific equity realization (suited and connected hands realize more), later fed by postflop solves.
- Rake (percentage and cap) in called pots.
- More than one size per level in the UI presets; compare two solutions side by side.
- 6-max as a real multi-player game instead of two-player subgames. This needs multiway equity and a different solver (CFR for more than two players has no equilibrium guarantee, so this is a research decision to make first).

## Then: postflop solver

- Flop, turn and river trees over all 1,326 combos, with bet sizes as % of pot, raises, donks and all-in thresholds.
- Suit isomorphism on the flop and turn to cut the tree size.
- Same DCFR engine with SIMD and multithreading: rayon natively, Web Workers + SharedArrayBuffer in the browser.
- Compressed storage (16-bit regrets and strategies) so 100bb single-raised-pot flops fit in browser memory.
- UI: board picker, ranges taken straight from a preflop solution, strategy / EV / equity views per hand and per combo, and aggregate reports across many flops.

## Joining the two

- Replace the equity-realization model at preflop terminals with values from postflop solves (or a learned approximation of them), making preflop solutions consistent with postflop play.

## Performance

- WebAssembly SIMD (`-C target-feature=+simd128`) for the 169×169 matrix products.
- Desktop build (for example Tauri) for postflop trees that are too large for a browser tab.
