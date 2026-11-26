import { useEffect, useState } from 'react';
import type { PreflopConfig } from '../types';

interface Props {
  presets: PreflopConfig[];
  config: PreflopConfig;
  onChange: (c: PreflopConfig) => void;
  onPreset: (id: string) => void;
}

function parseList(s: string): number[] | null {
  const t = s.trim();
  if (!t) return [];
  const parts = t.split(/[\s,;]+/).map(Number);
  return parts.every((x) => Number.isFinite(x) && x > 0) ? parts : null;
}

function ListField({ label, hint, value, onCommit }: { label: string; hint: string; value: number[]; onCommit: (v: number[]) => void }) {
  const [text, setText] = useState(value.join(', '));
  const [bad, setBad] = useState(false);
  useEffect(() => {
    setText(value.join(', '));
    setBad(false);
  }, [value]);
  const commit = () => {
    const v = parseList(text);
    if (v === null) {
      setBad(true);
      return;
    }
    setBad(false);
    onCommit(v);
  };
  return (
    <label className={`field${bad ? ' field--bad' : ''}`}>
      <span className="field__label">{label}</span>
      <input
        type="text"
        inputMode="decimal"
        value={text}
        placeholder="none"
        onChange={(e) => setText(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => e.key === 'Enter' && commit()}
        aria-invalid={bad}
      />
      <span className="field__hint">{bad ? 'Use positive numbers separated by commas.' : hint}</span>
    </label>
  );
}

function NumberField({ label, unit, value, min, max, step, onCommit }: { label: string; unit: string; value: number; min: number; max: number; step: number; onCommit: (v: number) => void }) {
  const [text, setText] = useState(String(value));
  useEffect(() => setText(String(value)), [value]);
  const commit = () => {
    const v = Number(text);
    if (Number.isFinite(v)) onCommit(Math.min(max, Math.max(min, v)));
    else setText(String(value));
  };
  return (
    <label className="field field--number">
      <span className="field__label">{label}</span>
      <span className="field__input">
        <input
          type="number"
          value={text}
          min={min}
          max={max}
          step={step}
          onChange={(e) => setText(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => e.key === 'Enter' && commit()}
        />
        <span className="field__unit">{unit}</span>
      </span>
    </label>
  );
}

function Slider({ label, value, min = 50, max = 130, onCommit }: { label: string; value: number; min?: number; max?: number; onCommit: (v: number) => void }) {
  return (
    <label className="field field--slider">
      <span className="field__label">
        {label}
        <output>{Math.round(value * 100)}%</output>
      </span>
      <input type="range" min={min} max={max} step={1} value={Math.round(value * 100)} onChange={(e) => onCommit(Number(e.target.value) / 100)} />
    </label>
  );
}

export function Settings({ presets, config, onChange, onPreset }: Props) {
  const set = <K extends keyof PreflopConfig>(k: K, v: PreflopConfig[K]) => onChange({ ...config, [k]: v, id: 'custom' });
  const [p0, p1] = config.players;
  const isPreset = presets.some((p) => p.id === config.id);

  return (
    <div className="settings">
      <label className="field">
        <span className="field__label">Spot</span>
        <select value={isPreset ? config.id : 'custom'} onChange={(e) => onPreset(e.target.value)}>
          {presets.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))}
          {!isPreset && <option value="custom">Custom</option>}
        </select>
        <span className="field__hint">{config.description || `${p0} acts first, ${p1} posts the big blind.`}</span>
      </label>

      <fieldset>
        <legend>Table</legend>
        <div className="settings__pair">
          <NumberField label="Stack" unit="bb" value={config.stack} min={2} max={500} step={1} onCommit={(v) => set('stack', v)} />
          <NumberField label="Dead money" unit="bb" value={config.dead_money} min={0} max={20} step={0.1} onCommit={(v) => set('dead_money', v)} />
        </div>
        <label className="toggle">
          <input type="checkbox" checked={config.first_in_position} onChange={(e) => set('first_in_position', e.target.checked)} />
          <span>{p0} is in position after the flop</span>
        </label>
      </fieldset>

      <fieldset>
        <legend>Bet sizes</legend>
        <label className="toggle">
          <input type="checkbox" checked={config.allow_limp} onChange={(e) => set('allow_limp', e.target.checked)} />
          <span>{p0} may limp</span>
        </label>
        <ListField label={`${p0} raise to`} hint="Big blinds, e.g. 2.5" value={config.open_sizes} onCommit={(v) => set('open_sizes', v)} />
        {config.allow_limp && (
          <ListField label={`${p1} raise vs limp to`} hint="Big blinds" value={config.limp_raise_sizes} onCommit={(v) => set('limp_raise_sizes', v)} />
        )}
        <ListField label="3-bet size" hint="Multiple of the raise faced" value={config.threebet_sizes} onCommit={(v) => set('threebet_sizes', v)} />
        <ListField label="4-bet size" hint="Multiple of the 3-bet" value={config.fourbet_sizes} onCommit={(v) => set('fourbet_sizes', v)} />
        <ListField label="5-bet size" hint="Empty means all-in only" value={config.fivebet_sizes} onCommit={(v) => set('fivebet_sizes', v)} />
        <label className="toggle">
          <input type="checkbox" checked={config.allow_allin} onChange={(e) => set('allow_allin', e.target.checked)} />
          <span>All-in is always an option</span>
        </label>
        <Slider label="Raises become all-in above" value={config.allin_threshold} min={10} max={100} onCommit={(v) => set('allin_threshold', v)} />
        <p className="settings__explain">Share of the stack. A raise that would commit more than this is made all-in instead.</p>
      </fieldset>

      <fieldset>
        <legend>After the flop</legend>
        <p className="settings__explain">
          Called pots that aren't all-in are settled by how much of its equity each player realizes. Only the ratio between the two matters.
        </p>
        <Slider label="In position realizes" value={config.realization_ip} onCommit={(v) => set('realization_ip', v)} />
        <Slider label="Out of position realizes" value={config.realization_oop} onCommit={(v) => set('realization_oop', v)} />
      </fieldset>
    </div>
  );
}
