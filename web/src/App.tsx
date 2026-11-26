import { useCallback, useEffect, useRef, useState } from 'react';
import type { PreflopConfig, Progress, Snapshot, StaticData, WorkerIn, WorkerOut } from './types';
import { actionColors, describeTerminal, fmtBB, rangeCombos, fmtPct } from './model';
import { Grid, type GridMode } from './components/Grid';
import { ActionBar } from './components/ActionBar';
import { Breadcrumbs } from './components/Breadcrumbs';
import { HandDetail } from './components/HandDetail';
import { Settings } from './components/Settings';
import { Convergence } from './components/Convergence';

const TARGET_PCT = 0.01; // stop when exploitability ≤ 0.01% of the starting pot
const MAX_ITERATIONS = 20000;

// One solver worker for the page's lifetime.
const worker = new Worker(new URL('./solver.worker.ts', import.meta.url), { type: 'module' });

type Status = { kind: 'loading' } | { kind: 'solving' } | { kind: 'done'; reason: string } | { kind: 'error'; message: string };

export default function App() {
  const [data, setData] = useState<StaticData | null>(null);
  const [config, setConfig] = useState<PreflopConfig | null>(null);
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [status, setStatus] = useState<Status>({ kind: 'loading' });
  const [history, setHistory] = useState<Progress[]>([]);
  const [nodeId, setNodeId] = useState(0);
  const [hover, setHover] = useState<number | null>(null);
  const [pinned, setPinned] = useState<number | null>(null);
  const [mode, setMode] = useState<GridMode>('strategy');
  const lineRef = useRef<string>('');

  const post = useCallback((m: WorkerIn) => worker.postMessage(m), []);
  const started = useRef(false);

  const solve = useCallback(
    (cfg: PreflopConfig) => {
      setHistory([]);
      setStatus({ kind: 'solving' });
      post({ type: 'solve', config: cfg, maxIterations: MAX_ITERATIONS, targetPct: TARGET_PCT });
    },
    [post],
  );

  useEffect(() => {
    worker.onmessage = (ev: MessageEvent<WorkerOut>) => {
      const m = ev.data;
      switch (m.type) {
        case 'ready': {
          if (started.current) break;
          started.current = true;
          setData({ presets: m.presets, classes: m.classes, equity: m.equity, weights: m.weights });
          const first = m.presets[0];
          setConfig(first);
          solve(first);
          break;
        }
        case 'progress':
          setHistory((h) => [...h, m.progress]);
          break;
        case 'snapshot': {
          const s: Snapshot = JSON.parse(m.json);
          setSnap(s);
          // Stay on the same spot when the tree still contains it.
          setNodeId((cur) => {
            const keep = s.nodes[cur] && s.nodes[cur].line === lineRef.current;
            if (keep) return cur;
            const found = s.nodes.findIndex((n) => n.line === lineRef.current);
            return found >= 0 ? found : 0;
          });
          break;
        }
        case 'done':
          setStatus({ kind: 'done', reason: m.reason });
          break;
        case 'error':
          setStatus({ kind: 'error', message: m.message });
          break;
      }
    };
    post({ type: 'init' });
    return () => {
      worker.onmessage = null;
    };
  }, [solve, post]);

  // Re-solve shortly after the settings change.
  const firstConfig = useRef(true);
  useEffect(() => {
    if (!config) return;
    if (firstConfig.current) {
      firstConfig.current = false;
      return;
    }
    const t = setTimeout(() => solve(config), 350);
    return () => clearTimeout(t);
  }, [config, solve]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setPinned(null);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const navigate = useCallback(
    (id: number) => {
      if (!snap) return;
      lineRef.current = snap.nodes[id]?.line ?? '';
      setNodeId(id);
    },
    [snap],
  );

  if (!data || !config) {
    return (
      <div className="boot">
        <Chip />
        <p>Loading the solver…</p>
      </div>
    );
  }

  const node = snap?.nodes[nodeId] ?? null;
  const colors = node ? actionColors(node.actions) : [];
  const last = history[history.length - 1];
  const selected = pinned ?? hover;

  return (
    <div className="app">
      <header className="top">
        <div className="brand">
          <Chip />
          <div>
            <h1>GTO Poker</h1>
            <p>Preflop solver</p>
          </div>
        </div>
        <SolveStatus status={status} last={last} onStop={() => post({ type: 'stop' })} onSolve={() => solve(config)} />
      </header>

      <div className="layout">
        <aside className="side">
          <Settings
            presets={data.presets}
            config={config}
            onChange={setConfig}
            onPreset={(id) => {
              const p = data.presets.find((x) => x.id === id);
              if (p) {
                lineRef.current = '';
                setNodeId(0);
                setConfig(p);
              }
            }}
          />
          <section className="accuracy" aria-label="Accuracy">
            <h2>Accuracy</h2>
            <Convergence history={history} target={TARGET_PCT} />
            {last && (
              <dl className="accuracy__stats">
                <div>
                  <dt>Exploitability</dt>
                  <dd>{last.mbb.toFixed(2)} mbb/hand</dd>
                </div>
                <div>
                  <dt>Share of pot</dt>
                  <dd>{last.pct.toFixed(4)}%</dd>
                </div>
                <div>
                  <dt>Iterations</dt>
                  <dd>{last.iteration.toLocaleString()}</dd>
                </div>
                <div>
                  <dt>Time</dt>
                  <dd>{(last.elapsedMs / 1000).toFixed(2)} s</dd>
                </div>
              </dl>
            )}
            <p className="settings__explain">
              Solving stops at {TARGET_PCT}% of the pot: the most a perfect opponent could win from these strategies.
            </p>
          </section>
        </aside>

        <main className="main">
          {snap && node ? (
            <>
              <Breadcrumbs snap={snap} current={nodeId} onNavigate={navigate} />
              {node.player !== null ? (
                <>
                  <div className="spot">
                    <div>
                      <h2 className="spot__title">{snap.players[node.player]} to act</h2>
                      <p className="spot__sub">
                        Pot {fmtBB(node.pot)}bb
                        {(() => {
                          const p = node.player!;
                          const toCall = Math.max(...node.contrib) - node.contrib[p];
                          return toCall > 0 ? `, ${fmtBB(toCall)}bb to call` : ', no bet to call';
                        })()}
                        . Effective stack {fmtBB(snap.stack)}bb.
                      </p>
                    </div>
                    <div className="tabs" role="tablist" aria-label="Grid view">
                      <button role="tab" aria-selected={mode === 'strategy'} onClick={() => setMode('strategy')}>
                        Strategy
                      </button>
                      <button role="tab" aria-selected={mode === 'ev'} onClick={() => setMode('ev')}>
                        Hand EV
                      </button>
                    </div>
                  </div>
                  <ActionBar snap={snap} node={node} classes={data.classes} colors={colors} onNavigate={navigate} />
                  <div className="board">
                    <Grid
                      node={node}
                      player={node.player}
                      classes={data.classes}
                      colors={colors}
                      mode={mode}
                      selected={selected}
                      onHover={setHover}
                      onSelect={(c) => setPinned((p) => (p === c ? null : c))}
                    />
                  </div>
                </>
              ) : (
                <TerminalView snap={snap} data={data} nodeId={nodeId} />
              )}
            </>
          ) : (
            <div className="placeholder">
              <p>Solving the first spot…</p>
            </div>
          )}
        </main>

        {snap && node && node.player !== null && (
          <HandDetail data={data} snap={snap} node={node} cls={selected} colors={colors} pinned={pinned !== null} />
        )}
      </div>
    </div>
  );
}

function TerminalView({ snap, data, nodeId }: { snap: Snapshot; data: StaticData; nodeId: number }) {
  const node = snap.nodes[nodeId];
  const { title, detail } = describeTerminal(snap, node);
  return (
    <section className="terminal">
      <h2 className="spot__title">{title}</h2>
      <p className="spot__sub">{detail}</p>
      <div className="terminal__ranges">
        {[0, 1].map((p) => {
          const combos = rangeCombos(node, p, data.classes);
          return (
            <figure key={p}>
              <figcaption>
                <strong>{snap.players[p]}</strong> reaches here with {combos.toFixed(1)} combos ({fmtPct(combos / 1326)} of hands)
              </figcaption>
              <Grid node={node} player={p} classes={data.classes} colors={[]} mode="range" selected={null} compact />
            </figure>
          );
        })}
      </div>
    </section>
  );
}

function SolveStatus({ status, last, onStop, onSolve }: { status: Status; last?: Progress; onStop: () => void; onSolve: () => void }) {
  let text = '';
  if (status.kind === 'loading') text = 'Loading…';
  else if (status.kind === 'solving') text = last ? `Solving, iteration ${last.iteration.toLocaleString()}` : 'Solving…';
  else if (status.kind === 'error') text = status.message;
  else if (status.reason === 'converged') text = `Solved in ${((last?.elapsedMs ?? 0) / 1000).toFixed(1)} s`;
  else if (status.reason === 'stopped') text = 'Stopped early. Results are approximate.';
  else text = 'Reached the iteration limit.';
  return (
    <div className={`status status--${status.kind}`} role="status">
      <span className="status__dot" aria-hidden="true" />
      <span>{text}</span>
      {status.kind === 'solving' ? (
        <button type="button" className="btn" onClick={onStop}>
          Stop
        </button>
      ) : (
        <button type="button" className="btn btn--primary" onClick={onSolve}>
          Solve again
        </button>
      )}
    </div>
  );
}

function Chip() {
  return (
    <svg className="chip" viewBox="0 0 32 32" aria-hidden="true">
      <circle cx="16" cy="16" r="15" fill="#7a4bb8" />
      <circle cx="16" cy="16" r="10.5" fill="none" stroke="#d4a84b" strokeWidth="3" strokeDasharray="4.2 3.05" />
      <circle cx="16" cy="16" r="6.5" fill="#5d3592" />
    </svg>
  );
}
