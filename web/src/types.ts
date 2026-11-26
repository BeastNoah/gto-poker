export type ActionKind = 'fold' | 'check' | 'call' | 'raise' | 'all_in';

/** Mirrors `preflop::TableConfig`. All amounts in big blinds. */
export interface TableConfig {
  seats: number;
  stack: number;
  small_blind: number;
  big_blind: number;
  ante: number;
  open_size: number;
  sb_open_size: number;
  sb_limp: boolean;
  iso_size: number;
  threebet_ip: number;
  threebet_oop: number;
  squeeze_extra: number;
  fourbet: number;
  fivebet: number;
  allin_from_level: number;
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

export interface Step {
  seat: number;
  label: string;
  kind: ActionKind;
  node: number;
}

/** Mirrors `preflop::NodeInfo`. */
export interface NodeInfo {
  id: number;
  player: number | null;
  terminal: 'uncontested' | 'showdown' | 'flop' | null;
  winner: number | null;
  in_pot: number[];
  contrib: number[];
  folded: boolean[];
  pot: number;
  to_call: number;
  actions: ActionView[];
  strategy: number[];
  reach: number[][];
  combos: number[];
  ev: number[];
  action_ev: number[][];
  path: Step[];
}

export interface Exploitability {
  mbb_per_hand: number;
  pct_pot: number;
  gains: number[];
  values: number[];
}

export interface HandClassInfo {
  label: string;
  combos: number;
  shape: 'pair' | 'suited' | 'offsuit';
}

export interface StaticData {
  classes: HandClassInfo[];
  equity: Float32Array;
  weights: Float32Array;
  tableSizes: number[];
  stackDepths: number[];
  defaults: Record<string, TableConfig>;
  names: Record<string, string[]>;
}

export interface Progress {
  iteration: number;
  mbb: number;
  pct: number;
  elapsedMs: number;
}

export type WorkerIn =
  | { type: 'init' }
  | { type: 'solve'; config: TableConfig; maxIterations: number; targetPct: number }
  | { type: 'stop' }
  | { type: 'node'; id: number; req: number }
  | { type: 'jump'; from: number; seat: number; req: number };

export type WorkerOut =
  | ({ type: 'ready' } & StaticData)
  | { type: 'tree'; decisions: number; seats: number }
  | { type: 'progress'; progress: Progress }
  | { type: 'done'; reason: 'converged' | 'max_iterations' | 'stopped' }
  | { type: 'error'; message: string }
  | { type: 'node'; req: number; json: string }
  | { type: 'jump'; req: number; id: number };
