# Roadmap

The goal: a solver that handles preflop and postflop spots, runs fast, and is pleasant to study with.

## Done

**Preflop, version 1.** Heads-up spots, Discounted CFR over 169 classes, equity-realization model, strategy grid UI.

**Preflop, version 2 (full table).**
- Heads-up, 6-max and 8-max tables; 10 to 500bb with bet sizes that adapt to depth.
- Every seat solved together: opens, flats, 3-bets, squeezes, 4-bets, 5-bets, SB limps.
- Clickable table to pick a seat; action line navigation; ranges of every player at any point.
- Exploration floor in training so no line gets stuck with a frozen, non-credible response.

## Next: preflop, version 3

- **Multiway pots.** Today every pot that sees a flop is heads-up, so a player behind can't overcall (and the big blind can't call an open that was already called). Allowing 3-way pots needs three-handed equity inside the solver; options are a precomputed 169³ equity table with sparse evaluation, or Monte Carlo CFR for those terminals.
- Save and load solutions, and export ranges as text (e.g. `AA,AKs,KQo:0.5`).
- Two sizes per level (e.g. 2.2 and 3bb opens), rake, straddles.
- Card removal against folded players (it slightly shifts opening ranges late in position).
- Faster big trees: run players' traversals in parallel (rayon natively, several Web Workers in the browser).

## Then: postflop solver

- Flop, turn and river trees over all 1,326 combos, with bet sizes as % of pot, raises, donks and all-in thresholds.
- Suit isomorphism on the flop and turn to cut the tree size.
- Same DCFR engine with SIMD and multithreading.
- Compressed storage (16-bit regrets and strategies) so 100bb single-raised-pot flops fit in browser memory.
- UI: board picker, ranges taken straight from a preflop solution, strategy / EV / equity per hand and combo, aggregate reports across flops.

## Joining the two

- Replace the equity-realization model at preflop terminals with values from postflop solves (or a learned approximation), so preflop and postflop play are consistent.
