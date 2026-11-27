//! Terminal payoffs with exact card removal between all players.
//!
//! Every function here returns, for each of the hero's hands `h`, a sum over the
//! opponents' hands weighted by their reach and restricted to hand combinations
//! that share no card (with each other and with `h`). Hands that conflict with the
//! board have zero reach, so the board needs no special care.
//!
//! * Two players: the usual O(n) sweep over hands sorted by strength, with per-card
//!   sums to remove hands that share a card with the hero.
//! * Three players: the number of opponent pairs `(a, b)` with `a`, `b`, `h` all
//!   disjoint is, by inclusion–exclusion,
//!   `R1(h)·R2(h) − Σ_c C1(h, c)·C2(h, c) + D(h)`:
//!   all pairs avoiding `h`, minus pairs sharing a card `c` (`C·(h, c)` = weight of
//!   the opponent's hands holding `c` and avoiding `h`), plus pairs that are the
//!   same combo (counted twice in the middle term). Selections like "weaker than
//!   `h`" are prefixes of the strength order, so a single sweep keeps them up to date.

use poker_core::combo::{self, NUM_COMBOS};
use poker_core::eval::evaluate;

/// One player's range on the starting board.
pub struct Hands {
    /// Global combo index of each local hand.
    pub combos: Vec<u16>,
    pub cards: Vec<(u8, u8)>,
    /// Starting weight of each hand.
    pub init: Vec<f32>,
    /// Global combo → local hand, or -1.
    pub local: Vec<i32>,
    /// Local hands holding each card.
    pub by_card: Vec<Vec<u16>>,
}

impl Hands {
    pub fn new(weights: &[f32], board_mask: u64) -> Self {
        let mut combos = Vec::new();
        let mut cards = Vec::new();
        let mut init = Vec::new();
        let mut local = vec![-1i32; NUM_COMBOS];
        let mut by_card = vec![Vec::new(); 52];
        for (g, &w) in weights.iter().enumerate() {
            if w <= 0.0 || combo::mask(g) & board_mask != 0 {
                continue;
            }
            let (a, b) = combo::cards(g);
            let i = combos.len();
            local[g] = i as i32;
            by_card[a as usize].push(i as u16);
            by_card[b as usize].push(i as u16);
            combos.push(g as u16);
            cards.push((a, b));
            init.push(w);
        }
        Self {
            combos,
            cards,
            init,
            local,
            by_card,
        }
    }

    pub fn len(&self) -> usize {
        self.combos.len()
    }

    pub fn is_empty(&self) -> bool {
        self.combos.is_empty()
    }
}

/// Hand strengths on one five-card board.
pub struct BoardEval {
    /// Per player, per local hand; 0 when the hand uses a board card.
    pub strength: Vec<Vec<u32>>,
    /// Per player, local hands sorted from weakest to strongest (conflicts left out).
    pub order: Vec<Vec<u16>>,
    /// All players' hands in one strength order: `(strength, player, local)`.
    pub merged: Vec<(u32, u8, u16)>,
}

impl BoardEval {
    pub fn new(board: &[u8; 5], hands: &[Hands]) -> Self {
        let mask = board.iter().fold(0u64, |m, &c| m | (1u64 << c));
        let mut seven = [0u8; 7];
        seven[2..].copy_from_slice(board);
        let mut strength = Vec::with_capacity(hands.len());
        let mut order = Vec::with_capacity(hands.len());
        let mut merged = Vec::new();
        for (p, h) in hands.iter().enumerate() {
            let mut s = vec![0u32; h.len()];
            let mut o = Vec::with_capacity(h.len());
            for (i, &(a, b)) in h.cards.iter().enumerate() {
                if (1u64 << a | 1u64 << b) & mask != 0 {
                    continue;
                }
                seven[0] = a;
                seven[1] = b;
                s[i] = evaluate(&seven) + 1;
                o.push(i as u16);
                merged.push((s[i], p as u8, i as u16));
            }
            o.sort_by_key(|&i| s[i as usize]);
            strength.push(s);
            order.push(o);
        }
        merged.sort_by_key(|e| e.0);
        if hands.len() < 3 {
            merged = Vec::new();
        }
        Self {
            strength,
            order,
            merged,
        }
    }
}

// ---------------------------------------------------------------------------
// Two players
// ---------------------------------------------------------------------------

/// Per-card sums of a reach vector, plus the total.
fn card_sums(h: &Hands, r: &[f32]) -> ([f64; 52], f64) {
    let mut c = [0f64; 52];
    let mut t = 0f64;
    for (i, &(a, b)) in h.cards.iter().enumerate() {
        let w = r[i] as f64;
        if w == 0.0 {
            continue;
        }
        c[a as usize] += w;
        c[b as usize] += w;
        t += w;
    }
    (c, t)
}

/// Weight of the opponent's hands that don't conflict with each hero hand.
pub fn hu_total(hero: &Hands, opp: &Hands, r: &[f32], out: &mut [f64]) {
    let (c, t) = card_sums(opp, r);
    for (i, &(a, b)) in hero.cards.iter().enumerate() {
        let same = opp.local[hero.combos[i] as usize];
        let s = if same >= 0 { r[same as usize] as f64 } else { 0.0 };
        out[i] = t - c[a as usize] - c[b as usize] + s;
    }
}

/// Hero's pot share at showdown in weight units: wins + half the ties.
/// `total` must come from [`hu_total`].
#[allow(clippy::too_many_arguments)]
pub fn hu_share(hero: &Hands, opp: &Hands, r: &[f32], be: &BoardEval, hp: usize, op: usize, total: &[f64], out: &mut [f64]) {
    let sh = &be.strength[hp];
    let so = &be.strength[op];
    let oo = &be.order[op];
    let ho = &be.order[hp];
    out.iter_mut().for_each(|x| *x = 0.0);

    let mut cs = [0f64; 52];
    let mut sum = 0f64;
    let mut j = 0;
    // Ascending: weight of strictly weaker opponent hands.
    for &i in ho {
        let i = i as usize;
        while j < oo.len() && so[oo[j] as usize] < sh[i] {
            let k = oo[j] as usize;
            let w = r[k] as f64;
            let (a, b) = opp.cards[k];
            cs[a as usize] += w;
            cs[b as usize] += w;
            sum += w;
            j += 1;
        }
        let (a, b) = hero.cards[i];
        out[i] = sum - cs[a as usize] - cs[b as usize];
    }
    // Descending: strictly stronger, then ties are what's left.
    let mut cs = [0f64; 52];
    let mut sum = 0f64;
    let mut j = oo.len();
    for &i in ho.iter().rev() {
        let i = i as usize;
        while j > 0 && so[oo[j - 1] as usize] > sh[i] {
            let k = oo[j - 1] as usize;
            let w = r[k] as f64;
            let (a, b) = opp.cards[k];
            cs[a as usize] += w;
            cs[b as usize] += w;
            sum += w;
            j -= 1;
        }
        let (a, b) = hero.cards[i];
        let lose = sum - cs[a as usize] - cs[b as usize];
        let win = out[i];
        let tie = (total[i] - win - lose).max(0.0);
        out[i] = win + 0.5 * tie;
    }
}

/// Fused two-player terminal: writes `u · weight(h)` for a fold (`board = None`)
/// or `pot · share(h) − c · weight(h)` for a showdown, in one pass over each range.
/// `same[i]` is the opponent's local index of hero hand `i`'s combo, or -1.
#[allow(clippy::too_many_arguments)]
pub fn hu_terminal(
    hero: &Hands,
    opp: &Hands,
    same: &[i32],
    r: &[f32],
    board: Option<(&BoardEval, usize, usize)>,
    pot: f64,
    c: f64,
    fold_u: f64,
    out: &mut [f32],
) {
    let (cs, t) = card_sums(opp, r);
    let same_w = |i: usize| {
        let s = same[i];
        if s >= 0 {
            r[s as usize] as f64
        } else {
            0.0
        }
    };
    let Some((be, hp, op)) = board else {
        for (i, &(a, b)) in hero.cards.iter().enumerate() {
            out[i] = (fold_u * (t - cs[a as usize] - cs[b as usize] + same_w(i))) as f32;
        }
        return;
    };
    let sh = &be.strength[hp];
    let so = &be.strength[op];
    let oo = &be.order[op];
    out.iter_mut().for_each(|x| *x = 0.0);
    let (mut lt, mut le) = ([0f64; 52], [0f64; 52]);
    let (mut lt_t, mut le_t) = (0f64, 0f64);
    let (mut j_lt, mut j_le) = (0usize, 0usize);
    for &i in &be.order[hp] {
        let i = i as usize;
        let s = sh[i];
        while j_le < oo.len() && so[oo[j_le] as usize] <= s {
            let k = oo[j_le] as usize;
            let w = r[k] as f64;
            let (a, b) = opp.cards[k];
            le[a as usize] += w;
            le[b as usize] += w;
            le_t += w;
            j_le += 1;
        }
        while j_lt < oo.len() && so[oo[j_lt] as usize] < s {
            let k = oo[j_lt] as usize;
            let w = r[k] as f64;
            let (a, b) = opp.cards[k];
            lt[a as usize] += w;
            lt[b as usize] += w;
            lt_t += w;
            j_lt += 1;
        }
        let (a, b) = (hero.cards[i].0 as usize, hero.cards[i].1 as usize);
        let sw = same_w(i);
        let win = lt_t - lt[a] - lt[b];
        let at_most = le_t - le[a] - le[b] + sw;
        let total = t - cs[a] - cs[b] + sw;
        out[i] = (pot * (win + 0.5 * (at_most - win)) - c * total) as f32;
    }
}

// ---------------------------------------------------------------------------
// Three players
// ---------------------------------------------------------------------------

/// A selected set of one opponent's hands, in global combo space.
#[derive(Clone)]
struct Sel {
    w: Vec<f64>,
    c: [f64; 52],
    t: f64,
}

impl Sel {
    fn new() -> Self {
        Self {
            w: vec![0.0; NUM_COMBOS],
            c: [0.0; 52],
            t: 0.0,
        }
    }

    #[inline]
    fn add(&mut self, g: usize, cards: (u8, u8), x: f64) {
        self.w[g] += x;
        self.c[cards.0 as usize] += x;
        self.c[cards.1 as usize] += x;
        self.t += x;
    }
}

/// Weight of opponent pairs `(a ∈ A, b ∈ B)` disjoint from each other and from
/// hero hand `h`. `d` holds `r1·r2` for combos selected in both sets.
#[inline]
fn pair_weight(h: (u8, u8), gh: usize, a: &Sel, b: &Sel, d: &Sel) -> f64 {
    let (h1, h2) = (h.0 as usize, h.1 as usize);
    let pidx = combo::pair_index();
    let r1 = a.t - a.c[h1] - a.c[h2] + a.w[gh];
    let r2 = b.t - b.c[h1] - b.c[h2] + b.w[gh];
    let row1 = &pidx[h1];
    let row2 = &pidx[h2];
    let mut cross = 0f64;
    for c in 0..52 {
        if c == h1 || c == h2 {
            continue;
        }
        let (i1, i2) = (row1[c] as usize, row2[c] as usize);
        let x = a.c[c] - a.w[i1] - a.w[i2];
        let y = b.c[c] - b.w[i1] - b.w[i2];
        cross += x * y;
    }
    let dh = d.t - d.c[h1] - d.c[h2] + d.w[gh];
    r1 * r2 - cross + dh
}

fn full_sel(h: &Hands, r: &[f32]) -> Sel {
    let mut s = Sel::new();
    for (i, &w) in r.iter().enumerate() {
        if w != 0.0 {
            s.add(h.combos[i] as usize, h.cards[i], w as f64);
        }
    }
    s
}

fn product_sel(h1: &Hands, r1: &[f32], h2: &Hands, r2: &[f32]) -> Sel {
    let mut s = Sel::new();
    for (i, &w) in r1.iter().enumerate() {
        if w == 0.0 {
            continue;
        }
        let g = h1.combos[i] as usize;
        let j = h2.local[g];
        if j >= 0 && r2[j as usize] != 0.0 {
            s.add(g, h1.cards[i], w as f64 * r2[j as usize] as f64);
        }
    }
    s
}

/// Weight of opponent pairs that conflict with neither each other nor each hero hand.
pub fn three_total(hero: &Hands, o: [&Hands; 2], r: [&[f32]; 2], out: &mut [f64]) {
    let a = full_sel(o[0], r[0]);
    let b = full_sel(o[1], r[1]);
    let d = product_sel(o[0], r[0], o[1], r[1]);
    for i in 0..hero.len() {
        out[i] = pair_weight(hero.cards[i], hero.combos[i] as usize, &a, &b, &d);
    }
}

/// Hero's pot share at a showdown, in weight units. `o` are the two opponents and
/// `folded[k]` says opponent `k` folded earlier (its hands still block cards).
#[allow(clippy::too_many_arguments)]
pub fn three_share(
    hero: &Hands,
    hp: usize,
    o: [&Hands; 2],
    op: [usize; 2],
    r: [&[f32]; 2],
    folded: [bool; 2],
    be: &BoardEval,
    out: &mut [f64],
) {
    out.iter_mut().for_each(|x| *x = 0.0);
    let mut lt = [Sel::new(), Sel::new()];
    let mut le = [Sel::new(), Sel::new()];
    for k in 0..2 {
        if folded[k] {
            lt[k] = full_sel(o[k], r[k]);
            le[k] = lt[k].clone();
        }
    }
    let mut prod_lt = Sel::new();
    let mut prod_le = Sel::new();
    let merged = &be.merged;

    // Add the group's opponent hands to a pair of selections.
    let add_group = |group: &[(u32, u8, u16)], sel: &mut [Sel; 2], prod: &mut Sel, eq: &mut [bool; 2]| {
        for &(_, p, i) in group {
            let p = p as usize;
            let Some(k) = op.iter().position(|&x| x == p) else { continue };
            if folded[k] {
                continue;
            }
            let i = i as usize;
            let w = r[k][i] as f64;
            if w == 0.0 {
                continue;
            }
            eq[k] = true;
            let g = o[k].combos[i] as usize;
            sel[k].add(g, o[k].cards[i], w);
            let other = 1 - k;
            let j = o[other].local[g];
            if j < 0 {
                continue;
            }
            let wo = r[other][j as usize] as f64;
            // Count each shared combo once: when it enters the later of the two sets.
            if (folded[other] || k == 0) && wo != 0.0 {
                prod.add(g, o[k].cards[i], w * wo);
            }
        }
    };

    let mut start = 0;
    while start < merged.len() {
        let s = merged[start].0;
        let mut end = start;
        while end < merged.len() && merged[end].0 == s {
            end += 1;
        }
        let group = &merged[start..end];
        let mut eq = [false; 2];
        add_group(group, &mut le, &mut prod_le, &mut eq);
        for &(_, p, i) in group {
            if p as usize != hp {
                continue;
            }
            let i = i as usize;
            let (h, gh) = (hero.cards[i], hero.combos[i] as usize);
            let x = pair_weight(h, gh, &lt[0], &lt[1], &prod_lt);
            out[i] = match folded {
                [false, false] => {
                    let z1 = if eq[0] { pair_weight(h, gh, &le[0], &lt[1], &prod_lt) } else { x };
                    let z2 = if eq[1] { pair_weight(h, gh, &lt[0], &le[1], &prod_lt) } else { x };
                    let y = if eq[0] || eq[1] { pair_weight(h, gh, &le[0], &le[1], &prod_le) } else { x };
                    x / 3.0 + z1 / 6.0 + z2 / 6.0 + y / 3.0
                }
                [true, false] => {
                    let z = if eq[1] { pair_weight(h, gh, &lt[0], &le[1], &prod_le) } else { x };
                    0.5 * (x + z)
                }
                [false, true] => {
                    let z = if eq[0] { pair_weight(h, gh, &le[0], &lt[1], &prod_le) } else { x };
                    0.5 * (x + z)
                }
                [true, true] => 0.0,
            };
        }
        let mut eq2 = [false; 2];
        add_group(group, &mut lt, &mut prod_lt, &mut eq2);
        start = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use poker_core::card::parse_many;
    use poker_core::rng::WyRand;

    fn random_range(rng: &mut WyRand, density: u32) -> Vec<f32> {
        (0..NUM_COMBOS)
            .map(|_| if rng.below(100) < density { 0.2 + rng.below(80) as f32 / 100.0 } else { 0.0 })
            .collect()
    }

    fn disjoint(a: (u8, u8), b: (u8, u8)) -> bool {
        a.0 != b.0 && a.0 != b.1 && a.1 != b.0 && a.1 != b.1
    }

    #[test]
    fn hu_matches_brute_force() {
        let board: [u8; 5] = parse_many("Kh7d2c9s9h").unwrap().try_into().unwrap();
        let mask = board.iter().fold(0u64, |m, &c| m | 1 << c);
        let mut rng = WyRand::new(3);
        let hands = [Hands::new(&random_range(&mut rng, 30), mask), Hands::new(&random_range(&mut rng, 30), mask)];
        let be = BoardEval::new(&board, &hands);
        let r: Vec<f32> = hands[1].init.iter().map(|&w| w * 0.7).collect();
        let mut total = vec![0f64; hands[0].len()];
        let mut share = vec![0f64; hands[0].len()];
        hu_total(&hands[0], &hands[1], &r, &mut total);
        hu_share(&hands[0], &hands[1], &r, &be, 0, 1, &total, &mut share);
        for i in 0..hands[0].len() {
            let (mut t, mut s) = (0f64, 0f64);
            for j in 0..hands[1].len() {
                if !disjoint(hands[0].cards[i], hands[1].cards[j]) {
                    continue;
                }
                t += r[j] as f64;
                let (a, b) = (be.strength[0][i], be.strength[1][j]);
                s += r[j] as f64 * if a > b { 1.0 } else if a == b { 0.5 } else { 0.0 };
            }
            assert!((t - total[i]).abs() < 1e-6, "total {i}");
            assert!((s - share[i]).abs() < 1e-6, "share {i}");
        }
    }

    #[test]
    fn fused_hu_matches_parts() {
        let board: [u8; 5] = parse_many("Kh7d2c9s9h").unwrap().try_into().unwrap();
        let mask = board.iter().fold(0u64, |m, &c| m | 1 << c);
        let mut rng = WyRand::new(9);
        let hands = [Hands::new(&random_range(&mut rng, 40), mask), Hands::new(&random_range(&mut rng, 40), mask)];
        let be = BoardEval::new(&board, &hands);
        let r = hands[1].init.clone();
        let same: Vec<i32> = hands[0].combos.iter().map(|&g| hands[1].local[g as usize]).collect();
        let n = hands[0].len();
        let (mut total, mut share) = (vec![0f64; n], vec![0f64; n]);
        hu_total(&hands[0], &hands[1], &r, &mut total);
        hu_share(&hands[0], &hands[1], &r, &be, 0, 1, &total, &mut share);
        let mut out = vec![0f32; n];
        hu_terminal(&hands[0], &hands[1], &same, &r, Some((&be, 0, 1)), 12.0, 3.0, 0.0, &mut out);
        for i in 0..n {
            let want = 12.0 * share[i] - 3.0 * total[i];
            assert!((out[i] as f64 - want).abs() < 1e-3 * want.abs().max(1.0), "{i}");
        }
        hu_terminal(&hands[0], &hands[1], &same, &r, None, 0.0, 0.0, -2.0, &mut out);
        for i in 0..n {
            assert!((out[i] as f64 + 2.0 * total[i]).abs() < 1e-3);
        }
    }

    fn brute3(hands: &[Hands; 3], be: &BoardEval, r: [&[f32]; 2], folded: [bool; 2], i: usize) -> (f64, f64) {
        let (mut t, mut s) = (0f64, 0f64);
        let h = hands[0].cards[i];
        let sh = be.strength[0][i];
        for a in 0..hands[1].len() {
            let ca = hands[1].cards[a];
            if !disjoint(h, ca) || r[0][a] == 0.0 {
                continue;
            }
            for b in 0..hands[2].len() {
                let cb = hands[2].cards[b];
                if !disjoint(h, cb) || !disjoint(ca, cb) {
                    continue;
                }
                let w = r[0][a] as f64 * r[1][b] as f64;
                t += w;
                let mut best = sh;
                let mut contenders = vec![sh];
                if !folded[0] {
                    contenders.push(be.strength[1][a]);
                }
                if !folded[1] {
                    contenders.push(be.strength[2][b]);
                }
                best = contenders.iter().copied().fold(best, u32::max);
                if sh == best {
                    let ties = contenders.iter().filter(|&&x| x == best).count();
                    s += w / ties as f64;
                }
            }
        }
        (t, s)
    }

    #[test]
    fn three_way_matches_brute_force() {
        // A paired board makes plenty of ties, which is where the bookkeeping is hardest.
        for (seed, board) in [(5u64, "Kh7d2c9s9h"), (11, "AsKsQsJsTs"), (17, "8c8d8h3s3d")] {
            let board: [u8; 5] = parse_many(board).unwrap().try_into().unwrap();
            let mask = board.iter().fold(0u64, |m, &c| m | 1 << c);
            let mut rng = WyRand::new(seed);
            let hands = [
                Hands::new(&random_range(&mut rng, 12), mask),
                Hands::new(&random_range(&mut rng, 12), mask),
                Hands::new(&random_range(&mut rng, 12), mask),
            ];
            let be = BoardEval::new(&board, &hands);
            let r1: Vec<f32> = hands[1].init.clone();
            let r2: Vec<f32> = hands[2].init.iter().map(|&w| w * 0.5).collect();
            let n = hands[0].len();
            let mut total = vec![0f64; n];
            three_total(&hands[0], [&hands[1], &hands[2]], [&r1, &r2], &mut total);
            for folded in [[false, false], [true, false], [false, true]] {
                let mut share = vec![0f64; n];
                three_share(&hands[0], 0, [&hands[1], &hands[2]], [1, 2], [&r1, &r2], folded, &be, &mut share);
                for i in 0..n {
                    let (t, s) = brute3(&hands, &be, [&r1, &r2], folded, i);
                    assert!((t - total[i]).abs() < 1e-6, "total {i}: {t} vs {}", total[i]);
                    assert!((s - share[i]).abs() < 1e-6, "share {i} {folded:?}: {s} vs {}", share[i]);
                }
            }
        }
    }
}
