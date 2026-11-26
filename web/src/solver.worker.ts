/// <reference lib="webworker" />
// Runs the Rust solver (compiled to WebAssembly) off the main thread.

import init, { PreflopSession, preset_configs, hand_classes, equity_table, pair_weights } from './wasm/solver.js';
import type { WorkerIn, WorkerOut } from './types';

const post = (msg: WorkerOut) => (self as unknown as DedicatedWorkerGlobalScope).postMessage(msg);

let stopRequested = false;
let running = false;
let pending: Extract<WorkerIn, { type: 'solve' }> | null = null;

const ready = init();

function sendStatic() {
  post({
    type: 'ready',
    presets: JSON.parse(preset_configs()),
    classes: JSON.parse(hand_classes()),
    equity: equity_table(),
    weights: pair_weights(),
  });
}

const tick = () => new Promise<void>((r) => setTimeout(r, 0));

async function solve(job: Extract<WorkerIn, { type: 'solve' }>) {
  running = true;
  stopRequested = false;
  let session: PreflopSession | null = null;
  try {
    session = new PreflopSession(JSON.stringify(job.config));
    const start = performance.now();
    let chunk = 10;
    let lastSnapshot = 0;
    let reason: 'converged' | 'max_iterations' | 'stopped' = 'max_iterations';
    while (session.iteration() < job.maxIterations) {
      const t0 = performance.now();
      session.run(Math.min(chunk, job.maxIterations - session.iteration()));
      // Aim for ~60 ms of work between progress updates.
      const dt = performance.now() - t0;
      chunk = Math.max(5, Math.min(2000, Math.round((chunk * 60) / Math.max(dt, 1))));

      const mbb = session.exploitability();
      const startPot = job.config.blinds[0] + job.config.blinds[1] + job.config.dead_money;
      const pct = mbb / 1000 / startPot * 100;
      post({ type: 'progress', progress: { iteration: session.iteration(), mbb, pct, elapsedMs: performance.now() - start } });

      if (pct <= job.targetPct) {
        reason = 'converged';
        break;
      }
      if (performance.now() - lastSnapshot > 450) {
        post({ type: 'snapshot', json: session.snapshot(), final: false });
        lastSnapshot = performance.now();
      }
      await tick();
      if (stopRequested) {
        reason = 'stopped';
        break;
      }
      if (pending) break;
    }
    post({ type: 'snapshot', json: session.snapshot(), final: true });
    post({ type: 'done', reason: pending ? 'stopped' : reason });
  } catch (e) {
    post({ type: 'error', message: e instanceof Error ? e.message : String(e) });
  } finally {
    session?.free();
    running = false;
  }
  if (pending) {
    const next = pending;
    pending = null;
    await solve(next);
  }
}

self.onmessage = async (ev: MessageEvent<WorkerIn>) => {
  await ready;
  const msg = ev.data;
  if (msg.type === 'init') {
    sendStatic();
  } else if (msg.type === 'stop') {
    stopRequested = true;
  } else if (msg.type === 'solve') {
    if (running) {
      pending = msg;
    } else {
      void solve(msg);
    }
  }
};
