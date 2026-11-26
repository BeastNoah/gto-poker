import type { ActionView, HandClassInfo, NodeInfo, StaticData } from './types';

export const H = 169;

/** Action colours: poker-tool conventions (fold blue, call green, raises red),
 *  with all-in in the purple of the highest-value chip. */
const FOLD = '#4f7cc4';
const CALL = '#3f9e6e';
const RAISES = ['#e46a5c', '#c8443f', '#9f2d36', '#7c2230'];
const ALLIN = '#7a4bb8';

export function kindColor(kind: ActionView['kind']): string {
  switch (kind) {
    case 'fold':
      return FOLD;
    case 'check':
    case 'call':
      return CALL;
    case 'all_in':
      return ALLIN;
    default:
      return RAISES[0];
  }
}

export function actionColors(actions: ActionView[]): string[] {
  let r = 0;
  return actions.map((a) => (a.kind === 'raise' ? RAISES[Math.min(r++, RAISES.length - 1)] : kindColor(a.kind)));
}

/** Combos of a reach vector. */
export function rangeCombos(reach: number[], classes: HandClassInfo[]): number {
  let s = 0;
  for (let i = 0; i < H; i++) s += reach[i] * classes[i].combos;
  return s;
}

/** Combo-weighted frequency of each action over the actor's range. */
export function actionFrequencies(node: NodeInfo, classes: HandClassInfo[]): number[] {
  const p = node.player ?? 0;
  const out = node.actions.map(() => 0);
  let total = 0;
  for (let i = 0; i < H; i++) {
    const w = node.reach[p][i] * classes[i].combos;
    if (w === 0) continue;
    total += w;
    for (let a = 0; a < node.actions.length; a++) out[a] += w * node.strategy[a * H + i];
  }
  return total > 0 ? out.map((x) => x / total) : out;
}

/** All-in equity of class `cls` against `seat`'s range at `node`, blocker-aware. */
export function equityVsRange(data: StaticData, node: NodeInfo, cls: number, seat: number): number | null {
  const r = node.reach[seat];
  let num = 0;
  let den = 0;
  for (let j = 0; j < H; j++) {
    const w = data.weights[cls * H + j] * r[j];
    num += w * data.equity[cls * H + j];
    den += w;
  }
  return den > 0 ? num / den : null;
}

/** The player whose bet the actor faces (last raiser), if any. */
export function lastAggressor(node: NodeInfo): number | null {
  for (let k = node.path.length - 1; k >= 0; k--) {
    const s = node.path[k];
    if (s.kind === 'raise' || s.kind === 'all_in') return s.seat;
  }
  return null;
}

/** The opponent to compare a hand against: whoever bet, else the big blind. */
export function mainOpponent(node: NodeInfo): number {
  const p = node.player ?? 0;
  const agg = lastAggressor(node);
  if (agg !== null && agg !== p) return agg;
  const n = node.contrib.length;
  const bb = n - 1;
  return bb !== p ? bb : n - 2;
}

/** Last action label of every seat along the line, if it acted. */
export function lastActions(node: NodeInfo): (string | null)[] {
  const out: (string | null)[] = node.contrib.map(() => null);
  for (const s of node.path) out[s.seat] = s.label;
  return out;
}

export function lastKinds(node: NodeInfo): (ActionView['kind'] | null)[] {
  const out: (ActionView['kind'] | null)[] = node.contrib.map(() => null);
  for (const s of node.path) out[s.seat] = s.kind;
  return out;
}

export function fmtBB(x: number, digits = 2): string {
  const s = x.toFixed(digits);
  return s.includes('.') ? s.replace(/\.?0+$/, '') : s;
}

export function fmtPct(x: number, digits = 1): string {
  return `${(x * 100).toFixed(digits)}%`;
}

export function fmtSigned(x: number, digits = 2): string {
  const v = Math.abs(x) < 0.5 * 10 ** -digits ? 0 : x;
  return `${v > 0 ? '+' : v < 0 ? '−' : ''}${Math.abs(v).toFixed(digits)}`;
}

/** Diverging wine → slate → brass scale for EV heatmaps. */
export function evColor(ev: number, scale: number): string {
  const t = Math.max(-1, Math.min(1, ev / scale));
  const mid = [36, 46, 60];
  const neg = [122, 38, 58];
  const pos = [212, 168, 75];
  const end = t < 0 ? neg : pos;
  const k = Math.abs(t) ** 0.7;
  const c = mid.map((m, i) => Math.round(m + (end[i] - m) * k));
  return `rgb(${c[0]}, ${c[1]}, ${c[2]})`;
}

export function describeTerminal(names: string[], node: NodeInfo): { title: string; detail: string } {
  const pot = fmtBB(node.pot);
  switch (node.terminal) {
    case 'uncontested': {
      const w = names[node.winner ?? 0];
      return { title: `${w} wins the pot`, detail: `Everyone else folded. ${w} takes ${pot}bb.` };
    }
    case 'showdown': {
      const [a, b] = node.in_pot.map((s) => names[s]);
      return { title: 'All-in and called', detail: `${a} and ${b} are all-in for a ${pot}bb pot, settled by all-in equity.` };
    }
    default: {
      const [oop, ip] = node.in_pot.map((s) => names[s]);
      return {
        title: 'On to the flop',
        detail: `${oop} and ${ip} see a flop with ${pot}bb in the pot; ${ip} is in position. The pot is settled by the equity-realization model until postflop solving is added.`,
      };
    }
  }
}
