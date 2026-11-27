import type { ActionView, HandClassInfo, NodeView, ProfileId, Tendency } from './types';

export const H = 169;
export const RANKS = 'AKQJT98765432';
export const SUITS = 'cdhs';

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
      case 'deal':
        return '#566275';
      default:
        return RAISES[Math.min(r++, RAISES.length - 1)];
    }
  });
}

export interface ProfileInfo {
  id: ProfileId;
  label: string;
  blurb: string;
}

export const PROFILES: ProfileInfo[] = [
  { id: 'balanced', label: 'Balanced', blurb: 'Plays the equilibrium. Nothing to exploit.' },
  { id: 'calling_station', label: 'Calling station', blurb: 'Calls far too much, rarely raises and hardly ever folds.' },
  { id: 'nit', label: 'Nit', blurb: 'Folds too often. Bets and raises only with strong hands.' },
  { id: 'maniac', label: 'Maniac', blurb: 'Bets, raises and bluffs far too often.' },
  { id: 'polarized', label: 'Polarized', blurb: 'Bets big with very strong hands and with air, checks or calls the middle.' },
  { id: 'honest', label: 'Honest', blurb: 'Hardly ever bluffs and gives up weak hands to bets.' },
];

export const profileInfo = (id: ProfileId) => PROFILES.find((p) => p.id === id) ?? PROFILES[0];

export function defaultTendencies(n: number): Tendency[] {
  return Array.from({ length: n }, () => ({ profile: 'balanced' as ProfileId, intensity: 0.7 }));
}

export function hasProfiles(t: Tendency[], hero: number): boolean {
  return t.some((x, i) => i !== hero && x.profile !== 'balanced' && x.intensity > 0);
}

export function strategyOf(strategy: number[], actions: number, cls: number): number[] {
  return Array.from({ length: actions }, (_, a) => strategy[a * H + cls]);
}

/** Combo-weighted frequency of each action over the actor's range. */
export function actionFrequencies(node: NodeView, classes: HandClassInfo[], strategy = node.strategy): number[] {
  const na = node.actions.length;
  const out = new Array(na).fill(0);
  let total = 0;
  if (node.hands && strategy === node.strategy) {
    for (const h of node.hands) {
      total += h.reach;
      for (let a = 0; a < na; a++) out[a] += h.reach * h.strategy[a];
    }
  } else {
    const p = node.player ?? 0;
    for (let i = 0; i < H; i++) {
      const w = node.reach[p][i] * classes[i].combos;
      if (w === 0) continue;
      total += w;
      for (let a = 0; a < na; a++) out[a] += w * strategy[a * H + i];
    }
  }
  return total > 0 ? out.map((x) => x / total) : out;
}

/** How aggressive a strategy is, 0 (always folds) upwards: fold 0, check/call 1, raises 2+. */
export function aggression(actions: ActionView[], strategy: number[], cls: number): number {
  let raise = 0;
  return actions.reduce((acc, a, k) => {
    const w = a.kind === 'fold' ? 0 : a.kind === 'check' || a.kind === 'call' ? 1 : 2 + raise++ * 0.5;
    return acc + w * strategy[k * H + cls];
  }, 0);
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

/** Diverging blue (more passive) → slate → red (more aggressive) for strategy changes. */
export function changeColor(delta: number): string {
  const t = Math.max(-1, Math.min(1, delta));
  const mid = [36, 46, 60];
  const end = t < 0 ? [79, 124, 196] : [228, 106, 92];
  const k = Math.abs(t) ** 0.6;
  const c = mid.map((m, i) => Math.round(m + (end[i] - m) * k));
  return `rgb(${c[0]}, ${c[1]}, ${c[2]})`;
}

export function describeTerminal(players: string[], node: NodeView, ipPlayer: number): { title: string; detail: string } {
  const pot = fmtBB(node.pot);
  const live = players.filter((_, p) => node.active[p]);
  const put = players.map((name, p) => `${name} ${fmtBB(node.contrib[p])}bb`).join(', ');
  switch (node.kind) {
    case 'fold':
      return { title: `${live[0]} wins`, detail: `Everyone else folded. ${live[0]} takes the ${pot}bb pot.` };
    case 'showdown':
      return node.street === 'preflop'
        ? { title: 'All-in and called', detail: `${pot}bb pot, settled by all-in equity over all five board cards.` }
        : { title: 'Showdown', detail: `${live.join(', ')} show down for a ${pot}bb pot.` };
    default:
      return {
        title: live.length > 2 ? `${live.length}-way to the flop` : 'On to the flop',
        detail: `${pot}bb pot (${put}). ${players[ipPlayer]} would be in position${
          node.active[ipPlayer] ? '' : ' but folded'
        }. The pot is shared by the equity-realization model; open it in the postflop solver to play it out.`,
      };
  }
}

/** A friendly name for each seat. */
export function seatName(players: string[], p: number | null): string {
  return p === null ? '' : players[p] ?? `Player ${p + 1}`;
}

export function cardColor(card: string): string {
  switch (card[1]) {
    case 'h':
      return '#e46a5c';
    case 'd':
      return '#5b8fd9';
    case 'c':
      return '#4fae7c';
    default:
      return '#c9d1dc';
  }
}

export function suitSymbol(s: string): string {
  return { c: '♣', d: '♦', h: '♥', s: '♠' }[s] ?? s;
}
