import { useCallback, useEffect, useRef, useState } from 'react';
import type { NodeInfo, Progress, StaticData, TableConfig, WorkerIn, WorkerOut } from './types';
import { actionColors, describeTerminal, fmtBB, fmtPct, lastAggressor, rangeCombos } from './model';
import { Grid } from './components/Grid';
import { ActionBar } from './components/ActionBar';
import { Breadcrumbs } from './components/Breadcrumbs';
import { HandDetail } from './components/HandDetail';
import { Settings } from './components/Settings';
import { Convergence } from './components/Convergence';
import { Table } from './components/Table';

// One solver worker for the page's lifetime.
const worker = new Worker(new URL('./solver.worker.ts', import.meta.url), { type: 'module' });

const TARGET_PCT = 0.1; // stop when exploitability ≤ 0.1% of the starting pot
const MAX_ITERATIONS = 3000;

type Status = { kind: 'loading' } | { kind: 'solving' } | { kind: 'done'; reason: string } | { kind: 'error'; message: string };
type View = 'strategy' | 'ev' | 'ranges';

const TABLE_LABELS: Record<number, string> = { 2: 'Heads-up', 6: '6-max', 8: '8-max' };

export default function App() {
  const [data, setData] = useState<StaticData | null>(null);
  const [seats, setSeats] = useState(6);
  const [stack, setStack] = useState(100);
  const [config, setConfig] = useState<TableConfig | null>(null);
  const [status, setStatus] = useState<Status>({ kind: 'loading' });
  const [history, setHistory] = useState<Progress[]>([]);
  const [decisions, setDecisions] = useState(0);
  const [node, setNode] = useState<NodeInfo | null>(null);
  const [hover, setHover] = useState<number | null>(null);
  const [pinned, setPinned] = useState<number | null>(null);
  const [view, setView] = useState<View>('strategy');
  const [rangeSeat, setRangeSeat] = useState<number | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const req = useRef(0);
  const latestNodeReq = useRef(0);
  const jumps = useRef(new Map<number, number>());
  const nodeIdRef = useRef(0);
  const focusSeat = useRef<number | null>(null);
  const lastRefresh = useRef(0);
  const started = useRef(false);
  const namesRef = useRef<string[]>([]);

  const post = useCallback((m: WorkerIn) => worker.postMessage(m), []);

  const requestNode = useCallback(
    (id: number) => {
      const r = ++req.current;
      latestNodeReq.current = r;
      lastRefresh.current = performance.now();
      post({ type: 'node', id, req: r });
    },
    [post],
  );

  const navigate = useCallback(
    (id: number) => {
      nodeIdRef.current = id;
      setNotice(null);
      requestNode(id);
    },
    [requestNode],
  );

  const jumpTo = useCallback(
    (from: number, seat: number) => {
      const r = ++req.current;
      jumps.current.set(r, seat);
      post({ type: 'jump', from, seat, req: r });
    },
    [post],
  );

  const solve = useCallback(
    (cfg: TableConfig) => {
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
          const { type: _t, ...rest } = m;
          setData(rest);
          const cfg = rest.defaults['6-100'];
          setConfig(cfg);
          solve(cfg);
          break;
        }
        case 'tree': {
          setDecisions(m.decisions);
          const seat = focusSeat.current;
          if (seat !== null && seat < m.seats) jumpTo(0, seat);
          else navigate(0);
          break;
        }
        case 'progress':
          setHistory((h) => [...h, m.progress]);
          if (performance.now() - lastRefresh.current > 900) requestNode(nodeIdRef.current);
          break;
        case 'done':
          setStatus({ kind: 'done', reason: m.reason });
          requestNode(nodeIdRef.current);
          break;
        case 'error':
          setStatus({ kind: 'error', message: m.message });
          break;
        case 'node':
          if (m.req === latestNodeReq.current) setNode(JSON.parse(m.json));
          break;
        case 'jump': {
          const seat = jumps.current.get(m.req);
          jumps.current.delete(m.req);
          if (m.id >= 0) navigate(m.id);
          else if (seat !== undefined) setNotice(`${namesRef.current[seat] ?? 'That seat'} has no decision on this line.`);
          break;
        }
      }
    };
    post({ type: 'init' });
    return () => {
      worker.onmessage = null;
    };
  }, [solve, post, navigate, requestNode, jumpTo]);

  // Re-solve shortly after the bet sizes change.
  const skipNext = useRef(true);
  useEffect(() => {
    if (!config) return;
    if (skipNext.current) {
      skipNext.current = false;
      return;
    }
    const t = setTimeout(() => solve(config), 400);
    return () => clearTimeout(t);
  }, [config, solve]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setPinned(null);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  if (!data || !config) {
    return (
      <div className="boot">
        <Chip />
        <p>Loading the solver…</p>
      </div>
    );
  }

  const names = data.names[seats];
  namesRef.current = names;
  const pickTable = (s: number, d: number) => {
    setSeats(s);
    setStack(d);
    setConfig(data.defaults[`${s}-${d}`]);
  };
  const last = history[history.length - 1];
  const selected = pinned ?? hover;
  const colors = node ? actionColors(node.actions) : [];
  const ready = node && node.contrib.length === seats;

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
        <div className="pickers">
          <div className="segmented" role="radiogroup" aria-label="Table size">
            {data.tableSizes.map((s) => (
              <button key={s} role="radio" aria-checked={seats === s} onClick={() => pickTable(s, stack)}>
                {TABLE_LABELS[s] ?? `${s}-max`}
              </button>
            ))}
          </div>
          <div className="segmented segmented--stacks" role="radiogroup" aria-label="Stack depth in big blinds">
            {data.stackDepths.map((d) => (
              <button key={d} role="radio" aria-checked={stack === d} onClick={() => pickTable(seats, d)}>
                {d}
              </button>
            ))}
            <span className="segmented__unit">bb</span>
          </div>
        </div>
        <SolveStatus status={status} last={last} onStop={() => post({ type: 'stop' })} onSolve={() => solve(config)} />
      </header>

      <div className="layout">
        <aside className="side">
          {ready ? (
            <Table
              node={node}
              names={names}
              stack={config.stack}
              classes={data.classes}
              onSeat={(s) => {
                focusSeat.current = s;
                setNotice(null);
                jumpTo(nodeIdRef.current, s);
              }}
            />
          ) : (
            <div className="table table--empty" />
          )}
          <p className="side__hint">{notice ?? 'Click a seat to see its decision. Players in between fold.'}</p>
          <Settings config={config} names={names} onChange={setConfig} onReset={() => setConfig(data.defaults[`${seats}-${stack}`])} />
          <section className="accuracy" aria-label="Accuracy">
            <h2>Accuracy</h2>
            <Convergence history={history} target={TARGET_PCT} />
            {last && (
              <dl className="accuracy__stats">
                <div>
                  <dt>Exploitability</dt>
                  <dd>{Number.isFinite(last.mbb) ? `${last.mbb.toFixed(2)} mbb/hand` : 'measuring…'}</dd>
                </div>
                <div>
                  <dt>Share of pot</dt>
                  <dd>{Number.isFinite(last.pct) ? `${last.pct.toFixed(3)}%` : '–'}</dd>
                </div>
                <div>
                  <dt>Iterations</dt>
                  <dd>{last.iteration.toLocaleString()}</dd>
                </div>
                <div>
                  <dt>Time</dt>
                  <dd>{(last.elapsedMs / 1000).toFixed(1)} s</dd>
                </div>
              </dl>
            )}
            <p className="settings__explain">
              {decisions.toLocaleString()} decision points. Solving stops at {TARGET_PCT}% of the pot: the average a player could
              gain by exploiting the others.
            </p>
          </section>
        </aside>

        <main className="main">
          {ready && node ? (
            node.player !== null ? (
              <Decision
                data={data}
                node={node}
                names={names}
                colors={colors}
                view={view}
                setView={setView}
                rangeSeat={rangeSeat}
                setRangeSeat={setRangeSeat}
                selected={selected}
                onHover={setHover}
                onSelect={(c) => setPinned((p) => (p === c ? null : c))}
                onNavigate={navigate}
              />
            ) : (
              <TerminalView data={data} node={node} names={names} onNavigate={navigate} />
            )
          ) : (
            <div className="placeholder">
              <p>Building the tree…</p>
            </div>
          )}
        </main>

        {ready && node && node.player !== null && (
          <HandDetail data={data} node={node} names={names} cls={selected} colors={colors} pinned={pinned !== null} />
        )}
      </div>
    </div>
  );
}

interface DecisionProps {
  data: StaticData;
  node: NodeInfo;
  names: string[];
  colors: string[];
  view: View;
  setView: (v: View) => void;
  rangeSeat: number | null;
  setRangeSeat: (s: number) => void;
  selected: number | null;
  onHover: (c: number | null) => void;
  onSelect: (c: number) => void;
  onNavigate: (id: number) => void;
}

function Decision({ data, node, names, colors, view, setView, rangeSeat, setRangeSeat, selected, onHover, onSelect, onNavigate }: DecisionProps) {
  const p = node.player!;
  const agg = lastAggressor(node);
  const facing = agg !== null && agg !== p ? node.path.filter((s) => s.seat === agg).pop() : undefined;
  const others = names.map((_, s) => s).filter((s) => s !== p && !node.folded[s]);
  const shown = rangeSeat !== null && others.includes(rangeSeat) ? rangeSeat : others.includes(agg ?? -1) ? agg! : others[0];

  return (
    <>
      <Breadcrumbs node={node} names={names} onNavigate={onNavigate} />
      <div className="spot">
        <div>
          <h2 className="spot__title">{names[p]} to act</h2>
          <p className="spot__sub">{situation(node, names, agg, facing?.label)}</p>
        </div>
        <div className="tabs" role="tablist" aria-label="Grid view">
          <button role="tab" aria-selected={view === 'strategy'} onClick={() => setView('strategy')}>
            Strategy
          </button>
          <button role="tab" aria-selected={view === 'ev'} onClick={() => setView('ev')}>
            Hand EV
          </button>
          <button role="tab" aria-selected={view === 'ranges'} onClick={() => setView('ranges')}>
            Ranges
          </button>
        </div>
      </div>
      {view === 'ranges' ? (
        <div className="ranges">
          <div className="chips" role="radiogroup" aria-label="Whose range">
            {others.map((s) => (
              <button key={s} role="radio" aria-checked={s === shown} onClick={() => setRangeSeat(s)}>
                {names[s]} <span>{fmtPct(rangeCombos(node.reach[s], data.classes) / 1326, 0)}</span>
              </button>
            ))}
          </div>
          <p className="actions__note">
            {names[shown]}'s range at this point: {rangeCombos(node.reach[shown], data.classes).toFixed(1)} combos. Brighter cells are
            hands played more often.
          </p>
          <div className="board">
            <Grid classes={data.classes} mode="range" reach={node.reach[shown]} selected={selected} onHover={onHover} onSelect={onSelect} />
          </div>
        </div>
      ) : (
        <>
          <ActionBar node={node} names={names} classes={data.classes} colors={colors} onNavigate={onNavigate} />
          <div className="board">
            <Grid
              classes={data.classes}
              mode={view}
              reach={node.reach[p]}
              strategy={node.strategy}
              colors={colors}
              ev={node.ev}
              selected={selected}
              onHover={onHover}
              onSelect={onSelect}
            />
          </div>
        </>
      )}
    </>
  );
}

/** One sentence on what the actor faces. */
function situation(node: NodeInfo, names: string[], agg: number | null, facingLabel?: string): string {
  const p = node.player!;
  const pot = `Pot ${fmtBB(node.pot)}bb`;
  const canCall = node.actions.some((a) => a.kind === 'call');
  const toCall = canCall && node.to_call > 0 ? `, ${fmtBB(node.to_call)}bb to call` : '';
  if (agg !== null && agg !== p && facingLabel) {
    const callers = node.path.filter((s) => s.kind === 'call' && s.seat !== p).map((s) => names[s.seat]);
    const also = callers.length ? ` and ${callers.join(' and ')}'s call` : '';
    return `Facing ${names[agg]}'s ${facingLabel.toLowerCase()}${also}. ${pot}${toCall}.`;
  }
  if (node.path.length === 0) return `First to act. ${pot}.`;
  if (node.actions.some((a) => a.kind === 'check')) return `${names[node.path[node.path.length - 1].seat]} limped. ${pot}.`;
  const sb = node.contrib.length === 2 ? 0 : node.contrib.length - 2;
  return `Folded to ${names[p]}. ${pot}${p === sb && canCall ? `, ${fmtBB(node.to_call)}bb to complete` : ''}.`;
}

function TerminalView({ data, node, names, onNavigate }: { data: StaticData; node: NodeInfo; names: string[]; onNavigate: (id: number) => void }) {
  const { title, detail } = describeTerminal(names, node);
  return (
    <section className="terminal">
      <Breadcrumbs node={node} names={names} onNavigate={onNavigate} />
      <h2 className="spot__title">{title}</h2>
      <p className="spot__sub">{detail}</p>
      {node.terminal !== 'uncontested' && (
        <div className="terminal__ranges">
          {node.in_pot.map((s) => {
            const combos = rangeCombos(node.reach[s], data.classes);
            return (
              <figure key={s}>
                <figcaption>
                  <strong>{names[s]}</strong> gets here with {combos.toFixed(1)} combos ({fmtPct(combos / 1326)} of hands)
                </figcaption>
                <Grid classes={data.classes} mode="range" reach={node.reach[s]} selected={null} compact />
              </figure>
            );
          })}
        </div>
      )}
    </section>
  );
}

function SolveStatus({ status, last, onStop, onSolve }: { status: Status; last?: Progress; onStop: () => void; onSolve: () => void }) {
  let text = '';
  if (status.kind === 'loading') text = 'Loading…';
  else if (status.kind === 'solving') text = last ? `Solving, iteration ${last.iteration.toLocaleString()}` : 'Building the tree…';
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
