export type ActionKind = 'fold' | 'check' | 'call' | 'raise' | 'all_in';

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

export interface ActionView {
  label: string;
  kind: ActionKind;
  amount: number;
  child: number;
}

export interface NodeView {
  id: number;
  parent: number | null;
  parent_action: number | null;
  player: number | null;
  terminal: 'fold' | 'showdown' | 'flop' | null;
  folder: number | null;
  contrib: [number, number];
  pot: number;
  line: string;
  actions: ActionView[];
  strategy: number[];
  reach: [number[], number[]];
  ev: [number[], number[]];
}

export interface Snapshot {
  iteration: number;
  exploitability: { mbb_per_hand: number; pct_pot: number; best_response: [number, number] };
  game_value: [number, number];
  players: [string, string];
  ip_player: number;
  stack: number;
  nodes: NodeView[];
}

export interface HandClassInfo {
  label: string;
  combos: number;
  shape: 'pair' | 'suited' | 'offsuit';
}

export interface StaticData {
  presets: PreflopConfig[];
  classes: HandClassInfo[];
  equity: Float32Array;
  weights: Float32Array;
}

export interface Progress {
  iteration: number;
  mbb: number;
  pct: number;
  elapsedMs: number;
}

export type WorkerIn =
  | { type: 'init' }
  | { type: 'solve'; config: PreflopConfig; maxIterations: number; targetPct: number }
  | { type: 'stop' };

export type WorkerOut =
  | { type: 'ready'; presets: PreflopConfig[]; classes: HandClassInfo[]; equity: Float32Array; weights: Float32Array }
  | { type: 'progress'; progress: Progress }
  | { type: 'snapshot'; json: string; final: boolean }
  | { type: 'done'; reason: 'converged' | 'max_iterations' | 'stopped' }
  | { type: 'error'; message: string };
