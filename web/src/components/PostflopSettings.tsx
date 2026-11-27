import { useEffect, useState } from 'react';
import type { PostflopConfig, Presets, RangeCheck } from '../types';
import { ListField, NumberField, Slider, Toggle } from './Fields';
import { BoardPicker } from './Cards';

interface Props {
  config: PostflopConfig;
  presets: Presets;
  onChange: (c: PostflopConfig) => void;
  checkRange: (text: string) => Promise<RangeCheck>;
}

const STREETS = ['Flop', 'Turn', 'River'];

/** A 13×13 miniature of a range. */
function RangePreview({ classes }: { classes: number[] }) {
  return (
    <div className="minigrid" aria-hidden="true">
      {classes.map((w, i) => (
        <span key={i} style={{ opacity: w > 0 ? 0.2 + 0.8 * w : 1, background: w > 0 ? 'var(--brass)' : undefined }} />
      ))}
    </div>
  );
}

function RangeField({ name, value, onCommit, checkRange }: { name: string; value: string; onCommit: (v: string) => void; checkRange: Props['checkRange'] }) {
  const [text, setText] = useState(value);
  const [check, setCheck] = useState<RangeCheck | null>(null);
  useEffect(() => setText(value), [value]);
  useEffect(() => {
    let live = true;
    const t = setTimeout(() => checkRange(text).then((r) => live && setCheck(r)), 150);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [text, checkRange]);
  const commit = () => {
    if (check?.ok && text !== value) onCommit(text);
  };
  return (
    <label className={`field range${check && !check.ok ? ' field--bad' : ''}`}>
      <span className="field__label">
        {name}'s range
        <output>{check?.ok ? `${check.combos?.toFixed(0)} combos` : ''}</output>
      </span>
      <div className="range__body">
        <textarea value={text} rows={3} spellCheck={false} onChange={(e) => setText(e.target.value)} onBlur={commit} />
        {check?.ok && check.classes && <RangePreview classes={check.classes} />}
      </div>
      <span className="field__hint">{check && !check.ok ? check.error : 'Like AA,AKs,KQo:0.5,TT-77,A5s+'}</span>
    </label>
  );
}

/** Settings for a postflop spot. */
export function PostflopSettings({ config, presets, onChange, checkRange }: Props) {
  const set = <K extends keyof PostflopConfig>(k: K, v: PostflopConfig[K]) => onChange({ ...config, [k]: v, id: 'custom' });
  const setStreet = (k: 'bet_sizes' | 'raise_sizes', street: number, v: number[]) => {
    const next = [...config[k]] as PostflopConfig['bet_sizes'];
    next[street] = v;
    set(k, next);
  };
  const setPlayers = (n: number) => {
    if (n === config.players.length) return;
    const like = presets.postflop.find((p) => p.players.length === n);
    if (!like) return;
    onChange({ ...config, id: 'custom', players: like.players, ranges: like.ranges, pot: like.pot });
  };
  const firstStreet = Math.max(0, (config.board.replace(/\s+/g, '').length >> 1) - 3);
  return (
    <div className="settings">
      <fieldset>
        <legend>Board</legend>
        <BoardPicker board={config.board} onChange={(b) => set('board', b)} />
      </fieldset>

      <fieldset>
        <legend>Players</legend>
        <div className="tabs tabs--full" role="tablist" aria-label="Number of players">
          {[2, 3].map((n) => (
            <button key={n} role="tab" aria-selected={config.players.length === n} onClick={() => setPlayers(n)}>
              {n === 2 ? 'Heads-up' : 'Three-way'}
            </button>
          ))}
        </div>
        <p className="settings__explain">
          {config.players.join(', ')} act in that order on every street; {config.players[config.players.length - 1]} is last, in position.
        </p>
        {config.players.map((name, p) => (
          <RangeField
            key={`${p}-${name}`}
            name={name}
            value={config.ranges[p]}
            checkRange={checkRange}
            onCommit={(v) => set('ranges', config.ranges.map((r, i) => (i === p ? v : r)))}
          />
        ))}
        <div className="settings__pair">
          <NumberField label="Pot" unit="bb" value={config.pot} min={0.5} max={2000} step={0.5} onCommit={(v) => set('pot', v)} />
          <NumberField label="Stack behind" unit="bb" value={config.stack} min={0} max={2000} step={1} onCommit={(v) => set('stack', v)} />
        </div>
      </fieldset>

      <fieldset>
        <legend>Bet sizes</legend>
        <p className="settings__explain">Percent of the pot. Raises are a percent of the pot after calling. Each extra size multiplies the tree.</p>
        {STREETS.map((s, k) =>
          k < firstStreet ? null : (
            <div key={s} className="settings__pair">
              <ListField label={`${s} bets`} hint="% of pot" scale={100} value={config.bet_sizes[k]} onCommit={(v) => setStreet('bet_sizes', k, v)} />
              <ListField label={`${s} raises`} hint="% of pot" scale={100} value={config.raise_sizes[k]} onCommit={(v) => setStreet('raise_sizes', k, v)} />
            </div>
          ),
        )}
        <NumberField label="Raises per street" unit="" value={config.max_raises} min={0} max={4} step={1} onCommit={(v) => set('max_raises', Math.round(v))} />
        <Toggle label="All-in is always an option" checked={config.allow_allin} onChange={(v) => set('allow_allin', v)} />
        <Slider label="Bets become all-in above" value={config.allin_threshold} min={10} max={100} onCommit={(v) => set('allin_threshold', v)} />
      </fieldset>
    </div>
  );
}
