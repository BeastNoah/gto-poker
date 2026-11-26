/// <reference lib="webworker" />
// Runs the Rust solver (compiled to WebAssembly) off the main thread.

import init, {
  TableSession,
  default_config,
  options,
  position_names,
  hand_classes,
  equity_table,
  pair_weights,
} from './wasm/solver.js';
import type { TableConfig, WorkerIn, WorkerOut } from './types';

const post = (msg: WorkerOut) => (self as unknown as DedicatedWorkerGlobalScope).postMessage(msg);
const ready = init();
const tick = () => new Promise<void>((r) => setTimeout(r, 0));

/** The newest session answers node queries; older solve loops notice and exit. */
let session: TableSession | null = null;
let token = 0;
let stopRequested = false;

function sendStatic() {
  const opts = JSON.parse(options()) as { table_sizes: number[]; stack_depths: number[] };
  const defaults: Record<string, TableConfig> = {};
  const names: Record<string, string[]> = {};
  for (const seats of opts.table_sizes) {
    names[seats] = JSON.parse(position_names(seats));
    for (const stack of opts.stack_depths) defaults[`${seats}-${stack}`] = JSON.parse(default_config(seats, stack));
  }
  post({
    type: 'ready',
    classes: JSON.parse(hand_classes()),
    equity: equity_table(),
    weights: pair_weights(),
    tableSizes: opts.table_sizes,
    stackDepths: opts.stack_depths,
    defaults,
    names,
  });
}

async function solve(job: Extract<WorkerIn, { type: 'solve' }>) {
  const mine = ++token;
  stopRequested = false;
  let s: TableSession;
  try {
    s = new TableSession(JSON.stringify(job.config));
  } catch (e) {
    post({ type: 'error', message: e instanceof Error ? e.message : String(e) });
    return;
  }
  const previous = session;
  session = s;
  previous?.free();
  post({ type: 'tree', decisions: s.num_decisions(), seats: job.config.seats });

  const start = performance.now();
  const startPot = job.config.small_blind + job.config.big_blind + job.config.ante * job.config.seats;
  let chunk = 2;
  let mbb = Infinity;
  let pct = Infinity;
  let lastCheck = -Infinity;
  let checkCost = 0;
  let reason: 'converged' | 'max_iterations' | 'stopped' = 'max_iterations';

  while (s.iteration() < job.maxIterations) {
    const t0 = performance.now();
    s.run(Math.min(chunk, job.maxIterations - s.iteration()));
    const dt = performance.now() - t0;
    // Aim for ~120 ms of solving between progress updates.
    chunk = Math.max(1, Math.min(500, Math.round((chunk * 120) / Math.max(dt, 1))));

    // Measuring exploitability costs about two iterations; keep it under ~20% of the time.
    const now = performance.now();
    if (now - lastCheck > Math.max(600, checkCost * 5)) {
      const c0 = performance.now();
      const e = JSON.parse(s.exploitability());
      checkCost = performance.now() - c0;
      lastCheck = performance.now();
      mbb = e.mbb_per_hand;
      pct = (mbb / 1000 / startPot) * 100;
    }
    post({ type: 'progress', progress: { iteration: s.iteration(), mbb, pct, elapsedMs: performance.now() - start } });
    if (pct <= job.targetPct) {
      reason = 'converged';
      break;
    }
    await tick();
    if (mine !== token) return; // a newer solve took over
    if (stopRequested) {
      reason = 'stopped';
      break;
    }
  }
  if (mine === token) {
    const e = JSON.parse(s.exploitability());
    post({
      type: 'progress',
      progress: { iteration: s.iteration(), mbb: e.mbb_per_hand, pct: (e.mbb_per_hand / 1000 / startPot) * 100, elapsedMs: performance.now() - start },
    });
    post({ type: 'done', reason });
  }
}

self.onmessage = async (ev: MessageEvent<WorkerIn>) => {
  await ready;
  const msg = ev.data;
  try {
    switch (msg.type) {
      case 'init':
        sendStatic();
        break;
      case 'solve':
        void solve(msg);
        break;
      case 'stop':
        stopRequested = true;
        break;
      case 'node':
        if (session) post({ type: 'node', req: msg.req, json: session.node(msg.id) });
        break;
      case 'jump':
        if (session) post({ type: 'jump', req: msg.req, id: session.jump(msg.from, msg.seat) });
        break;
    }
  } catch (e) {
    post({ type: 'error', message: e instanceof Error ? e.message : String(e) });
  }
};
