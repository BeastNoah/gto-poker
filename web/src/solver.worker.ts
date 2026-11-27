/// <reference lib="webworker" />
// Runs the Rust solvers (compiled to WebAssembly) off the main thread.

import init, { Session, preset_configs, hand_classes, equity_table, pair_weights, parse_range } from './wasm/solver.js';
import type { DoneReason, EngineKind, Phase, Progress, Tendency, WorkerIn, WorkerOut } from './types';

const post = (msg: WorkerOut) => (self as unknown as DedicatedWorkerGlobalScope).postMessage(msg);
const ready = init();
const tick = () => new Promise<void>((r) => setTimeout(r, 0));

type SolveJob = Extract<WorkerIn, { type: 'solve' }>;
type ProfilesJob = Extract<WorkerIn, { type: 'profiles' }>;

let session: Session | null = null;
let kind: EngineKind = 'preflop';
let job: SolveJob | null = null;
let running = false;
let phase: Phase = 'solve';
let stopRequested = false;
let pendingSolve: SolveJob | null = null;
let pendingProfiles: ProfilesJob | null = null;
let currentNode = 0;
let nodeRequested = false;
let hero = 0;

/** Expensive per-node detail (EVs, equities) only when it's cheap or we're idle. */
function sendNode(detail: boolean) {
  if (!session) return;
  nodeRequested = false;
  post({ type: 'node', json: session.node(currentNode, detail), detail });
}

/** Multiway measures strategy movement over a fixed number of iterations. */
const MOVEMENT_WINDOW = 50_000;

async function loop(target: number, maxIterations: number, maxMs: number) {
  if (!session) return;
  running = true;
  stopRequested = false;
  const s = session;
  const start = performance.now();
  const startIter = s.iteration();
  let chunk = kind === 'multiway' ? 2000 : kind === 'preflop' ? 10 : 1;
  let lastProgress = -Infinity;
  let progressCost = 0;
  let lastNode = performance.now();
  let nextWindow = startIter + MOVEMENT_WINDOW;
  let reason: DoneReason = 'max_iterations';

  const report = (): Progress => {
    const t = performance.now();
    const p = JSON.parse(s.progress());
    progressCost = performance.now() - t;
    lastProgress = performance.now();
    const progress: Progress = {
      phase,
      iteration: s.iteration(),
      metric: p.metric,
      mbb: p.mbb,
      pct: p.pct,
      elapsedMs: performance.now() - start,
      values: p.values,
      exploit: p.exploit,
    };
    post({ type: 'progress', progress });
    return progress;
  };

  try {
    while (s.iteration() - startIter < maxIterations && performance.now() - start < maxMs) {
      const t0 = performance.now();
      const left = maxIterations - (s.iteration() - startIter);
      s.run(Math.max(1, Math.min(chunk, left)));
      const dt = performance.now() - t0;
      // Aim for ~70 ms of work between checks on messages.
      chunk = Math.max(1, Math.min(kind === 'multiway' ? 20_000 : 2000, Math.round((chunk * 70) / Math.max(dt, 1))));

      const now = performance.now();
      const due =
        kind === 'multiway' ? s.iteration() >= nextWindow : now - lastProgress >= Math.max(250, progressCost * 4);
      if (due) {
        nextWindow = s.iteration() + MOVEMENT_WINDOW;
        const p = report();
        const enough = kind !== 'multiway' || s.iteration() - startIter >= 4 * MOVEMENT_WINDOW;
        if (p.pct <= target && enough) {
          reason = 'converged';
          break;
        }
      }
      if (nodeRequested || now - lastNode > 800) {
        sendNode(kind === 'preflop');
        lastNode = performance.now();
      }
      await tick();
      if (stopRequested) {
        reason = 'stopped';
        break;
      }
      if (pendingSolve || (pendingProfiles && phase === 'adjust')) {
        reason = 'stopped';
        break;
      }
    }
    report();
    if (phase === 'adjust' && kind === 'multiway') {
      // The sampled engine estimates the hero's gain on shared deals.
      const v = JSON.parse(s.compare_values(hero, 6000));
      post({
        type: 'progress',
        progress: {
          phase,
          iteration: s.iteration(),
          metric: 'movement',
          mbb: 0,
          pct: 0,
          elapsedMs: performance.now() - start,
          values: null,
          exploit: { hero, iterations: s.iteration() - startIter, gto_value: v.gto_value, value: v.value },
        },
      });
    }
    sendNode(true);
    post({ type: 'done', phase, reason });
  } catch (e) {
    post({ type: 'error', message: e instanceof Error ? e.message : String(e) });
  } finally {
    running = false;
  }
}

async function solve(j: SolveJob) {
  session?.free();
  session = null;
  job = j;
  kind = j.spot.kind;
  phase = 'solve';
  currentNode = 0;
  try {
    session = new Session(kind, JSON.stringify(j.spot.config), j.maxMb);
  } catch (e) {
    post({ type: 'error', message: e instanceof Error ? e.message : String(e) });
    return;
  }
  post({ type: 'info', info: JSON.parse(session.info()) });
  sendNode(kind === 'preflop');
  await loop(j.targetPct, j.maxIterations, j.maxMs);
}

async function adjust(p: ProfilesJob) {
  if (!session || !job) return;
  const anyProfile = p.tendencies?.some((t, i) => i !== p.hero && t.profile !== 'balanced' && t.intensity > 0);
  if (!p.tendencies || !anyProfile) {
    session.clear_profiles();
    phase = 'solve';
    sendNode(true);
    post({ type: 'done', phase: 'adjust', reason: 'converged' });
    return;
  }
  hero = p.hero;
  phase = 'adjust';
  session.apply_profiles(p.hero, JSON.stringify(p.tendencies as Tendency[]));
  const iterations = kind === 'multiway' ? 600_000 : kind === 'preflop' ? 3000 : Math.max(60, Math.min(job.maxIterations, 400));
  await loop(job.targetPct, iterations, job.maxMs);
}

async function drain() {
  while (!running && (pendingSolve || pendingProfiles)) {
    if (pendingSolve) {
      const j = pendingSolve;
      pendingSolve = null;
      await solve(j);
    } else if (pendingProfiles) {
      const p = pendingProfiles;
      pendingProfiles = null;
      await adjust(p);
    }
  }
}

self.onmessage = async (ev: MessageEvent<WorkerIn>) => {
  await ready;
  const msg = ev.data;
  switch (msg.type) {
    case 'init':
      post({
        type: 'ready',
        presets: JSON.parse(preset_configs()),
        classes: JSON.parse(hand_classes()),
        equity: equity_table(),
        weights: pair_weights(),
      });
      break;
    case 'stop':
      stopRequested = true;
      break;
    case 'node':
      currentNode = msg.id;
      if (running) nodeRequested = true;
      else sendNode(true);
      break;
    case 'range':
      post({ type: 'range', id: msg.id, result: JSON.parse(parse_range(msg.text)) });
      break;
    case 'solve':
      pendingSolve = msg;
      pendingProfiles = null;
      await drain();
      break;
    case 'profiles':
      pendingProfiles = msg;
      await drain();
      break;
  }
};
