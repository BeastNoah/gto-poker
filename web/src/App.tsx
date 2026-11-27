import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type {
  EngineKind,
  NodeView,
  PostflopConfig,
  Progress,
  RangeCheck,
  Spot,
  SpotInfo,
  StaticData,
  Tendency,
  WorkerIn,
  WorkerOut,
} from './types';
import { actionColors, defaultTendencies, describeTerminal, fmtBB, fmtPct, hasProfiles, H } from './model';
import { Grid, type GridMode } from './components/Grid';
import { ActionBar } from './components/ActionBar';
import { Breadcrumbs } from './components/Breadcrumbs';
import { HandDetail } from './components/HandDetail';
import { Settings } from './components/Settings';
import { MultiwaySettings } from './components/MultiwaySettings';
import { PostflopSettings } from './components/PostflopSettings';
import { Players } from './components/Players';
import { Convergence } from './components/Convergence';
import { Card, DealPicker } from './components/Cards';

type Mode = 'preflop' | 'postflop';

/** When to stop, per engine: exploitability (% of pot) or strategy movement (%). */
const TARGETS: Record<EngineKind, { pct: number; maxIterations: number; maxMs: number }> = {
  preflop: { pct: 0.01, maxIterations: 20_000, maxMs: 60_000 },
  multiway: { pct: 0.4, maxIterations: 3_000_000, maxMs: 120_000 },
  postflop: { pct: 0.3, maxIterations: 1000, maxMs: 900_000 },
};
const MAX_MB = 1800;

// One solver worker for the page's lifetime.
const worker = new Worker(new URL('./solver.worker.ts', import.meta.url), { type: 'module' });

type Status =
  | { kind: 'loading' }
  | { kind: 'solving' }
  | { kind: 'adjusting' }
  | { kind: 'done'; reason: string }
  | { kind: 'error'; message: string };

/** Range text from per-class weights, e.g. a preflop solution's range at a node. */
function rangeText(weights: number[], labels: string[]): string {
  return weights
    .map((w, i) => (w < 0.005 ? '' : w > 0.995 ? labels[i] : `${labels[i]}:${w.toFixed(2)}`))
    .filter(Boolean)
    .join(',');
}

export default function App() {
  const [data, setData] = useState<StaticData | null>(null);
  const [mode, setMode] = useState<Mode>('preflop');
  const [preSpot, setPreSpot] = useState<Spot | null>(null);
  const [postConfig, setPostConfig] = useState<PostflopConfig | null>(null);
  const [info, setInfo] = useState<SpotInfo | null>(null);
  const [node, setNode] = useState<NodeView | null>(null);
  const [status, setStatus] = useState<Status>({ kind: 'loading' });
  const [history, setHistory] = useState<Progress[]>([]);
  const [adjustHistory, setAdjustHistory] = useState<Progress[]>([]);
  const [gain, setGain] = useState<{ gto: number; adjusted: number } | null>(null);
  const [hero, setHero] = useState(0);
  const [tendencies, setTendencies] = useState<Tendency[]>([]);
  const [hover, setHover] = useState<number | null>(null);
  const [pinned, setPinned] = useState<number | null>(null);
  const [gridMode, setGridMode] = useState<GridMode>('strategy');
  const [showGto, setShowGto] = useState(false);
  const [solveDone, setSolveDone] = useState(false);

  const post = useCallback((m: WorkerIn) => worker.postMessage(m), []);
  const spot: Spot | null = mode === 'preflop' ? preSpot : postConfig ? { kind: 'postflop', config: postConfig } : null;
  const spotRef = useRef<Spot | null>(null);
  spotRef.current = spot;
  const profileRef = useRef({ hero, tendencies });
  profileRef.current = { hero, tendencies };

  const solve = useCallback(
    (s: Spot) => {
      const t = TARGETS[s.kind];
      setHistory([]);
      setAdjustHistory([]);
      setGain(null);
      setSolveDone(false);
      setStatus({ kind: 'solving' });
      post({ type: 'solve', spot: s, targetPct: t.pct, maxIterations: t.maxIterations, maxMs: t.maxMs, maxMb: MAX_MB });
    },
    [post],
  );

  // Range checks go through the worker, which holds the parser.
  const rangeWaiters = useRef(new Map<number, (r: RangeCheck) => void>());
  const rangeId = useRef(0);
  const checkRange = useCallback(
    (text: string) =>
      new Promise<RangeCheck>((resolve) => {
        const id = ++rangeId.current;
        rangeWaiters.current.set(id, resolve);
        post({ type: 'range', id, text });
      }),
    [post],
  );

  useEffect(() => {
    worker.onmessage = (ev: MessageEvent<WorkerOut>) => {
      const m = ev.data;
      switch (m.type) {
        case 'ready': {
          setData({ presets: m.presets, classes: m.classes, equity: m.equity, weights: m.weights });
          setPreSpot((cur) => cur ?? { kind: 'preflop', config: m.presets.preflop[0] });
          setPostConfig((cur) => cur ?? m.presets.postflop[0]);
          break;
        }
        case 'info':
          setInfo(m.info);
          break;
        case 'progress': {
          const p = m.progress;
          if (p.phase === 'adjust') {
            setAdjustHistory((h) => [...h, p]);
            if (p.exploit && p.exploit.gto_value !== undefined && p.exploit.value !== undefined) {
              setGain({ gto: p.exploit.gto_value, adjusted: p.exploit.value });
            }
          } else {
            setHistory((h) => [...h, p]);
          }
          break;
        }
        case 'node':
          setNode(JSON.parse(m.json));
          break;
        case 'done': {
          if (m.phase === 'solve') {
            setSolveDone(true);
            const { hero: h, tendencies: t } = profileRef.current;
            if (hasProfiles(t, h)) {
              setStatus({ kind: 'adjusting' });
              post({ type: 'profiles', hero: h, tendencies: t });
            } else {
              setStatus({ kind: 'done', reason: m.reason });
            }
          } else {
            setStatus({ kind: 'done', reason: m.reason === 'stopped' ? 'stopped' : 'adjusted' });
          }
          break;
        }
        case 'error':
          setStatus({ kind: 'error', message: m.message });
          break;
        case 'range': {
          const f = rangeWaiters.current.get(m.id);
          rangeWaiters.current.delete(m.id);
          f?.(m.result);
          break;
        }
      }
    };
    post({ type: 'init' });
    return () => {
      worker.onmessage = null;
    };
  }, [post]);

  // Re-solve shortly after the spot changes.
  const spotKey = spot ? JSON.stringify(spot) : '';
  useEffect(() => {
    if (!spotRef.current) return;
    const s = spotRef.current;
    const t = setTimeout(() => solve(s), 350);
    return () => clearTimeout(t);
  }, [spotKey, solve]);

  // A new player list resets who you are and the profiles.
  const players = useMemo(() => info?.players ?? [], [info]);
  const playersKey = players.join('|');
  useEffect(() => {
    setHero(Math.max(0, players.length - 1));
    setTendencies(defaultTendencies(players.length));
    setPinned(null);
  }, [playersKey, players.length]);

  // Profile changes after the equilibrium is known re-run the adjustment.
  const profileKey = JSON.stringify({ hero, tendencies });
  const firstProfile = useRef(true);
  useEffect(() => {
    if (firstProfile.current) {
      firstProfile.current = false;
      return;
    }
    if (!solveDone) return;
    const t = setTimeout(() => {
      setAdjustHistory([]);
      setGain(null);
      if (hasProfiles(tendencies, hero)) setStatus({ kind: 'adjusting' });
      post({ type: 'profiles', hero, tendencies });
    }, 300);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [profileKey]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setPinned(null);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const navigate = useCallback((id: number) => post({ type: 'node', id }), [post]);

  const switchMode = (m: Mode) => {
    if (m === mode) return;
    setNode(null);
    setInfo(null);
    setMode(m);
  };

  const playFlop = () => {
    if (!node || !info || !data || !postConfig) return;
    const order: number[] =
      preSpot?.kind === 'multiway'
        ? preSpot.config.postflop_order
        : [1 - info.ip_player, info.ip_player];
    const live = order.filter((p) => node.active[p]);
    if (live.length > 3) return;
    const labels = data.classes.map((c) => c.label);
    const maxContrib = Math.max(...node.contrib);
    // Bet sizes from the flop preset: a compact tree that fits in a browser tab.
    const sizes = data.presets.postflop.find((p) => p.id === 'srp-flop') ?? postConfig;
    setPostConfig({
      ...postConfig,
      bet_sizes: sizes.bet_sizes,
      raise_sizes: sizes.raise_sizes,
      max_raises: sizes.max_raises,
      allow_allin: sizes.allow_allin,
      id: 'custom',
      name: 'From preflop',
      description: '',
      players: live.map((p) => info.players[p]),
      ranges: live.map((p) => rangeText(node.reach[p], labels)),
      pot: +node.pot.toFixed(2),
      stack: +(info.stack - maxContrib).toFixed(2),
      board: postConfig.board.slice(0, 6),
    });
    setNode(null);
    setInfo(null);
    setMode('postflop');
  };

  if (!data || !spot) {
    return (
      <div className="boot">
        <Chip />
        <p>Loading the solver…</p>
      </div>
    );
  }

  const exploit = !!node?.gto_strategy;
  const drawn = exploit && showGto && node?.gto_strategy ? node.gto_strategy : node?.strategy;
  const colors = node ? actionColors(node.actions) : [];
  const selected = pinned ?? hover;
  const activeHistory = status.kind === 'adjusting' || adjustHistory.length > 0 ? adjustHistory : history;
  const last = activeHistory[activeHistory.length - 1];
  const target = TARGETS[spot.kind].pct;
  const viewNode = node && drawn ? { ...node, strategy: drawn } : node;
  const tabs: { id: GridMode; label: string }[] = [
    { id: 'strategy', label: 'Strategy' },
    { id: 'ev', label: 'Hand EV' },
    ...(exploit ? [{ id: 'change' as GridMode, label: 'Change vs GTO' }] : []),
  ];
  const mode2 = gridMode === 'change' && !exploit ? 'strategy' : gridMode;

  return (
    <div className="app">
      <header className="top">
        <div className="brand">
          <Chip />
          <div>
            <h1>GTO Poker</h1>
            <p>Preflop and postflop solver</p>
          </div>
        </div>
        <div className="tabs tabs--mode" role="tablist" aria-label="Street">
          <button role="tab" aria-selected={mode === 'preflop'} onClick={() => switchMode('preflop')}>
            Preflop
          </button>
          <button role="tab" aria-selected={mode === 'postflop'} onClick={() => switchMode('postflop')}>
            Postflop
          </button>
        </div>
        <SolveStatus status={status} last={last} onStop={() => post({ type: 'stop' })} onSolve={() => solve(spot)} />
      </header>

      <div className="layout">
        <aside className="side">
          <SpotPicker mode={mode} data={data} spot={spot} onPreflop={setPreSpot} onPostflop={setPostConfig} />
          {players.length > 1 && (
            <Players
              players={players}
              hero={hero}
              tendencies={tendencies}
              onHero={setHero}
              onChange={setTendencies}
              gain={hasProfiles(tendencies, hero) ? gain : null}
              adjusting={status.kind === 'adjusting'}
            />
          )}
          {spot.kind === 'preflop' && <Settings config={spot.config} onChange={(c) => setPreSpot({ kind: 'preflop', config: c })} />}
          {spot.kind === 'multiway' && <MultiwaySettings config={spot.config} onChange={(c) => setPreSpot({ kind: 'multiway', config: c })} />}
          {spot.kind === 'postflop' && (
            <PostflopSettings config={spot.config} presets={data.presets} onChange={setPostConfig} checkRange={checkRange} />
          )}
          <Accuracy info={info} history={activeHistory} last={last} target={target} adjusting={adjustHistory.length > 0} />
        </aside>

        <main className="main">
          {viewNode && info ? (
            <>
              {viewNode.board.length > 0 && (
                <div className="boardline" aria-label="Board">
                  {viewNode.board.map((c) => (
                    <Card key={c} card={c} size="lg" />
                  ))}
                  <span className="boardline__pot">Pot {fmtBB(viewNode.pot)}bb</span>
                </div>
              )}
              <Breadcrumbs players={players} node={viewNode} onNavigate={navigate} />
              {viewNode.kind === 'decision' && viewNode.player !== null ? (
                <>
                  <div className="spot">
                    <div>
                      <h2 className="spot__title">
                        {players[viewNode.player]} to act
                        {viewNode.player === hero && exploit && <span className="spot__tag">You</span>}
                      </h2>
                      <p className="spot__sub">
                        Pot {fmtBB(viewNode.pot)}bb
                        {viewNode.to_call > 0 ? `, ${fmtBB(viewNode.to_call)}bb to call` : ', no bet to call'}. {fmtBB(viewNode.stack_left[viewNode.player])}bb behind.
                        {players.length > 2 && ` ${viewNode.active.filter(Boolean).length} players in the hand.`}
                      </p>
                    </div>
                    <div className="spot__controls">
                      {exploit && (
                        <div className="tabs" role="tablist" aria-label="Which strategy">
                          <button role="tab" aria-selected={!showGto} onClick={() => setShowGto(false)}>
                            {viewNode.player === hero ? 'Adjusted' : 'Profile'}
                          </button>
                          <button role="tab" aria-selected={showGto} onClick={() => setShowGto(true)}>
                            GTO
                          </button>
                        </div>
                      )}
                      <div className="tabs" role="tablist" aria-label="Grid view">
                        {tabs.map((t) => (
                          <button key={t.id} role="tab" aria-selected={mode2 === t.id} onClick={() => setGridMode(t.id)}>
                            {t.label}
                          </button>
                        ))}
                      </div>
                    </div>
                  </div>
                  <ActionBar players={players} node={viewNode} classes={data.classes} colors={colors} compare={exploit && !showGto} onNavigate={navigate} />
                  <div className="board">
                    <Grid
                      node={viewNode}
                      player={viewNode.player}
                      classes={data.classes}
                      colors={colors}
                      mode={mode2}
                      strategy={viewNode.strategy}
                      selected={selected}
                      onHover={setHover}
                      onSelect={(c) => setPinned((p) => (p === c ? null : c))}
                    />
                  </div>
                  {mode2 === 'change' && (
                    <p className="actions__note">
                      Red: more aggressive than GTO, blue: more passive. The number is how much of the hand's strategy moved, in percentage points.
                    </p>
                  )}
                </>
              ) : viewNode.kind === 'chance' ? (
                <section className="terminal">
                  <h2 className="spot__title">Deal the {viewNode.board.length === 3 ? 'turn' : 'river'}</h2>
                  <p className="spot__sub">Pick a card to see how the hand plays on.</p>
                  <DealPicker
                    street={viewNode.board.length === 3 ? 'turn' : 'river'}
                    cards={viewNode.actions.map((a) => ({ card: a.label, child: a.child }))}
                    onPick={navigate}
                  />
                </section>
              ) : (
                <TerminalView players={players} node={viewNode} data={data} info={info} onPlayFlop={mode === 'preflop' ? playFlop : null} />
              )}
            </>
          ) : (
            <div className="placeholder">
              <p>{status.kind === 'error' ? status.message : 'Building the game tree…'}</p>
            </div>
          )}
        </main>

        {viewNode && viewNode.kind === 'decision' && (
          <HandDetail
            players={players}
            classes={data.classes}
            node={viewNode}
            cls={selected}
            colors={colors}
            pinned={pinned !== null}
            compare={exploit}
          />
        )}
      </div>
    </div>
  );
}

function SpotPicker({
  mode,
  data,
  spot,
  onPreflop,
  onPostflop,
}: {
  mode: Mode;
  data: StaticData;
  spot: Spot;
  onPreflop: (s: Spot) => void;
  onPostflop: (c: PostflopConfig) => void;
}) {
  const { preflop, multiway, postflop } = data.presets;
  const id = spot.config.id;
  const known = mode === 'preflop' ? [...preflop, ...multiway].some((p) => p.id === id) : postflop.some((p) => p.id === id);
  const pick = (value: string) => {
    if (mode === 'postflop') {
      const p = postflop.find((x) => x.id === value);
      if (p) onPostflop(p);
      return;
    }
    const hu = preflop.find((x) => x.id === value);
    if (hu) return onPreflop({ kind: 'preflop', config: hu });
    const mw = multiway.find((x) => x.id === value);
    if (mw) onPreflop({ kind: 'multiway', config: mw });
  };
  return (
    <label className="field">
      <span className="field__label">Spot</span>
      <select value={known ? id : 'custom'} onChange={(e) => pick(e.target.value)}>
        {mode === 'preflop' ? (
          <>
            <optgroup label="Two players, exact">
              {preflop.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </optgroup>
            <optgroup label="Three or more players, sampled">
              {multiway.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </optgroup>
          </>
        ) : (
          postflop.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))
        )}
        {!known && <option value="custom">{spot.config.name === 'From preflop' ? 'From preflop' : 'Custom'}</option>}
      </select>
      <span className="field__hint">{spot.config.description || `${spot.config.players.join(', ')}.`}</span>
    </label>
  );
}

function Accuracy({ info, history, last, target, adjusting }: { info: SpotInfo | null; history: Progress[]; last?: Progress; target: number; adjusting: boolean }) {
  const movement = last?.metric === 'movement';
  return (
    <section className="accuracy" aria-label="Accuracy">
      <h2>{adjusting ? 'Adjusting' : 'Accuracy'}</h2>
      <Convergence history={history.filter((h) => h.pct > 0)} target={target} />
      {last && (
        <dl className="accuracy__stats">
          <div>
            <dt>{movement ? 'Strategy movement' : adjusting ? 'Left on the table' : 'Exploitability'}</dt>
            <dd>{movement ? `${last.pct.toFixed(2)}%` : `${last.mbb.toFixed(2)} mbb/hand`}</dd>
          </div>
          <div>
            <dt>{movement ? 'Per' : 'Share of pot'}</dt>
            <dd>{movement ? '50k deals' : `${last.pct.toFixed(3)}%`}</dd>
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
      {info && (
        <p className="settings__explain">
          {info.decisions.toLocaleString()} decision points
          {info.memory_mb >= 1 ? `, ${info.memory_mb.toFixed(0)} MB` : ''}.{' '}
          {info.exact
            ? adjusting
              ? 'Stops when you are within ' + target + '% of the pot of the best possible response to these opponents.'
              : `Stops at ${target}% of the pot: the most a perfect opponent could win from these strategies.`
            : info.kind === 'multiway'
              ? 'Sampled solver: stops when the strategy settles. Three or more players have no exact equilibrium to measure against.'
              : 'Three players: the number is the average gain any one player could still find.'}
        </p>
      )}
    </section>
  );
}

function TerminalView({
  players,
  node,
  data,
  info,
  onPlayFlop,
}: {
  players: string[];
  node: NodeView;
  data: StaticData;
  info: SpotInfo;
  onPlayFlop: (() => void) | null;
}) {
  const { title, detail } = describeTerminal(players, node, info.ip_player);
  const live = players.map((_, p) => p).filter((p) => node.active[p]);
  const shown = node.kind === 'fold' && node.street === 'preflop' ? players.map((_, p) => p) : live;
  return (
    <section className="terminal">
      <h2 className="spot__title">{title}</h2>
      <p className="spot__sub">{detail}</p>
      {node.kind === 'flop' && onPlayFlop && (
        <p>
          <button type="button" className="btn btn--primary" onClick={onPlayFlop} disabled={live.length > 3}>
            Play this flop
          </button>
          {live.length > 3 && <span className="field__hint"> The postflop solver takes up to three players.</span>}
        </p>
      )}
      <div className={`terminal__ranges terminal__ranges--${Math.min(shown.length, 3)}`}>
        {shown.map((p) => (
          <figure key={p}>
            <figcaption>
              <strong>{players[p]}</strong> {node.active[p] ? 'reaches here with' : 'folded'} {node.range_combos[p].toFixed(1)} combos
              {node.street === 'preflop' ? ` (${fmtPct(node.range_combos[p] / 1326)} of hands)` : ''}
            </figcaption>
            <Grid node={node} player={p} classes={data.classes} colors={[]} mode="range" selected={null} compact />
          </figure>
        ))}
      </div>
      {node.ev && (
        <p className="spot__sub">
          Average result:{' '}
          {live
            .map((p) => {
              let num = 0;
              let den = 0;
              for (let i = 0; i < H; i++) {
                const w = node.reach[p][i] * data.classes[i].combos;
                num += w * node.ev![p][i];
                den += w;
              }
              return `${players[p]} ${den > 0 ? (num / den >= 0 ? '+' : '') + (num / den).toFixed(2) : '0'}bb`;
            })
            .join(', ')}
          .
        </p>
      )}
    </section>
  );
}

function SolveStatus({ status, last, onStop, onSolve }: { status: Status; last?: Progress; onStop: () => void; onSolve: () => void }) {
  let text = '';
  if (status.kind === 'loading') text = 'Loading…';
  else if (status.kind === 'solving') text = last ? `Solving, iteration ${last.iteration.toLocaleString()}` : 'Solving…';
  else if (status.kind === 'adjusting') text = 'Adjusting to the players you set…';
  else if (status.kind === 'error') text = status.message;
  else if (status.reason === 'converged') text = `Solved in ${((last?.elapsedMs ?? 0) / 1000).toFixed(1)} s`;
  else if (status.reason === 'adjusted') text = 'Adjusted to the players you set.';
  else if (status.reason === 'stopped') text = 'Stopped early. Results are approximate.';
  else text = 'Reached the time or iteration limit.';
  const busy = status.kind === 'solving' || status.kind === 'adjusting';
  return (
    <div className={`status status--${busy ? 'solving' : status.kind}`} role="status">
      <span className="status__dot" aria-hidden="true" />
      <span className="status__text">{text}</span>
      {busy ? (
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
