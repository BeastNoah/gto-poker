export type ActionKind = 'fold' | 'check' | 'call' | 'bet' | 'raise' | 'all_in' | 'deal';

/** Which solver handles a spot. */
export type EngineKind = 'preflop' | 'multiway' | 'postflop';

/** Two-player preflop (exact). */
export interface PreflopConfig {
  id: string;
  name: string;
  description: string;
  players: [string, string];
  stack: number;
  blinds: [number, number];
  dead_money: number;
  first_in_position: boolean;
  allow_limp: boolean;
  open_sizes: number[];
  limp_raise_sizes: number[];
  threebet_sizes: number[];
  fourbet_sizes: number[];
  fivebet_sizes: number[];
  allow_allin: boolean;
  allin_threshold: number;
  realization_ip: number;
  realization_oop: number;
}

/** Preflop for two to six players (sampled). */
export interface MultiwayConfig {
  id: string;
  name: string;
  description: string;
  players: string[];
  posts: number[];
  dead_money: number;
  stack: number;
  postflop_order: number[];
  open_sizes: number[];
  threebet_sizes: number[];
  fourbet_sizes: number[];
  per_caller: number;
  max_raises: number;
  allow_limp: boolean;
  cold_call_3bets: boolean;
  allow_allin: boolean;
  allin_threshold: number;
  realization_ip: number;
  realization_oop: number;
}

/** Flop, turn or river for two or three players. */
export interface PostflopConfig {
  id: string;
  name: string;
  description: string;
  players: string[];
  ranges: string[];
  board: string;
  pot: number;
  stack: number;
  bet_sizes: [number[], number[], number[]];
  raise_sizes: [number[], number[], number[]];
  max_raises: number;
  allow_allin: boolean;
  allin_threshold: number;
}

/** A spot to solve: an engine and its config. */
export type Spot =
  | { kind: 'preflop'; config: PreflopConfig }
  | { kind: 'multiway'; config: MultiwayConfig }
  | { kind: 'postflop'; config: PostflopConfig };

export interface Presets {
  preflop: PreflopConfig[];
  multiway: MultiwayConfig[];
  postflop: PostflopConfig[];
}

export type ProfileId = 'balanced' | 'calling_station' | 'nit' | 'maniac' | 'polarized' | 'honest';

export interface Tendency {
  profile: ProfileId;
  intensity: number;
}

export interface ActionView {
  label: string;
  kind: ActionKind;
  amount: number;
  child: number;
  pot_frac: number | null;
}

export interface PathStep {
  node: number;
  action: number;
  label: string;
  player: number | null;
}

export interface HandView {
  label: string;
  class: number;
  reach: number;
  strategy: number[];
  ev: number | null;
  action_ev: number[] | null;
  equity: number | null;
}

export interface NodeView {
  id: number;
  kind: 'decision' | 'chance' | 'fold' | 'showdown' | 'flop';
  player: number | null;
  street: 'preflop' | 'flop' | 'turn' | 'river';
  board: string[];
  active: boolean[];
  contrib: number[];
  pot: number;
  to_call: number;
  stack_left: number[];
  path: PathStep[];
  actions: ActionView[];
  strategy: number[];
  gto_strategy: number[] | null;
  reach: number[][];
  range_combos: number[];
  ev: number[][] | null;
  action_ev: number[] | null;
  equity: number[] | null;
  hands: HandView[] | null;
}

export interface SpotInfo {
  kind: EngineKind;
  players: string[];
  nodes: number;
  decisions: number;
  memory_mb: number;
  start_pot: number;
  stack: number;
  ip_player: number;
  exact: boolean;
  hands?: number[];
  board?: string;
}

export interface HandClassInfo {
  label: string;
  combos: number;
  shape: 'pair' | 'suited' | 'offsuit';
}

export interface StaticData {
  presets: Presets;
  classes: HandClassInfo[];
  equity: Float32Array;
  weights: Float32Array;
}

export type Phase = 'solve' | 'adjust';

export interface ExploitProgress {
  hero: number;
  iterations: number;
  gto_value?: number;
  value?: number;
}

export interface Progress {
  phase: Phase;
  iteration: number;
  metric: 'exploitability' | 'movement';
  /** Exploitability in mbb/hand (exact engines). */
  mbb: number;
  /** Exploitability as % of the pot, or strategy movement in % (sampled engine). */
  pct: number;
  elapsedMs: number;
  values: number[] | null;
  exploit: ExploitProgress | null;
}

export type DoneReason = 'converged' | 'max_iterations' | 'stopped';

export type WorkerIn =
  | { type: 'init' }
  | { type: 'solve'; spot: Spot; targetPct: number; maxIterations: number; maxMs: number; maxMb: number }
  | { type: 'stop' }
  | { type: 'node'; id: number }
  | { type: 'profiles'; hero: number; tendencies: Tendency[] | null }
  | { type: 'range'; id: number; text: string };

export interface RangeCheck {
  ok: boolean;
  combos?: number;
  classes?: number[];
  error?: string;
}

export type WorkerOut =
  | { type: 'ready'; presets: Presets; classes: HandClassInfo[]; equity: Float32Array; weights: Float32Array }
  | { type: 'info'; info: SpotInfo }
  | { type: 'progress'; progress: Progress }
  | { type: 'node'; json: string; detail: boolean }
  | { type: 'done'; phase: Phase; reason: DoneReason }
  | { type: 'error'; message: string }
  | { type: 'range'; id: number; result: RangeCheck };
