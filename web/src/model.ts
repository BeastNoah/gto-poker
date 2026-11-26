import type { ActionView, HandClassInfo, NodeView, Snapshot, StaticData } from './types';

export const H = 169;
export const RANKS = 'AKQJT98765432';

/** Action colours: poker-tool conventions (fold blue, call green, raises red),
 *  with all-in in the purple of the highest-value chip. */
const FOLD = '#4f7cc4';
const CALL = '#3f9e6e';
const RAISES = ['#e46a5c', '#c8443f', '#9f2d36', '#7c2230'];
const ALLIN = '#7a4bb8';

export function actionColors(actions: ActionView[]): string[] {
  let r = 0;
  return actions.map((a) => {
    switch (a.kind) {
      case 'fold':
        return FOLD;
      case 'check':
      case 'call':
        return CALL;
      case 'all_in':
        return ALLIN;
      default:
        return RAISES[Math.min(r++, RAISES.length - 1)];
    }
  });
}

export function strategyOf(node: NodeView, cls: number): number[] {
  return node.actions.map((_, a) => node.strategy[a * H + cls]);
}

/** Combos of `player` in range at `node`. */
export function rangeCombos(node: NodeView, player: number, classes: HandClassInfo[]): number {
  let s = 0;
  for (let i = 0; i < H; i++) s += node.reach[player][i] * classes[i].combos;
  return s;
}

/** Combo-weighted frequency of each action over the actor's range. */
export function actionFrequencies(node: NodeView, classes: HandClassInfo[]): number[] {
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

/** All-in equity of class `cls` against `player`'s range at `node`, blocker-aware. */
export function equityVsRange(data: StaticData, node: NodeView, cls: number, opponent: number): number | null {
  const r = node.reach[opponent];
  let num = 0;
  let den = 0;
  for (let j = 0; j < H; j++) {
    const w = data.weights[cls * H + j] * r[j];
    num += w * data.equity[cls * H + j];
    den += w;
  }
  return den > 0 ? num / den : null;
}

/** Path of (node, action) pairs from the root to `id`. */
export function pathTo(snap: Snapshot, id: number): { node: number; action: number }[] {
  const out: { node: number; action: number }[] = [];
  let cur = snap.nodes[id];
  while (cur && cur.parent !== null && cur.parent_action !== null) {
    out.push({ node: cur.parent, action: cur.parent_action });
    cur = snap.nodes[cur.parent];
  }
  return out.reverse();
}

export function fmtBB(x: number, digits = 2): string {
  const s = x.toFixed(digits);
  return s.replace(/\.?0+$/, '') || '0';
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

export function describeTerminal(snap: Snapshot, node: NodeView): { title: string; detail: string } {
  const [p0, p1] = snap.players;
  const pot = fmtBB(node.pot);
  switch (node.terminal) {
    case 'fold': {
      const folder = snap.players[node.folder ?? 0];
      const winner = snap.players[1 - (node.folder ?? 0)];
      return { title: `${folder} folds`, detail: `${winner} wins the ${pot}bb pot.` };
    }
    case 'showdown':
      return {
        title: 'All-in and called',
        detail: `${pot}bb pot, settled by all-in equity over all five board cards.`,
      };
    default: {
      const ip = snap.players[snap.ip_player];
      return {
        title: 'On to the flop',
        detail: `${pot}bb pot (${p0} put in ${fmtBB(node.contrib[0])}bb, ${p1} ${fmtBB(node.contrib[1])}bb). ${ip} is in position. Settled by the equity-realization model until postflop solving is added.`,
      };
    }
  }
}
