import { useEffect, useState } from 'react';
import type { TableConfig } from '../types';

interface Props {
  config: TableConfig;
  names: string[];
  onChange: (c: TableConfig) => void;
  onReset: () => void;
}

function NumberField({
  label,
  unit,
  hint,
  value,
  min,
  max,
  step,
  onCommit,
}: {
  label: string;
  unit: string;
  hint?: string;
  value: number;
  min: number;
  max: number;
  step: number;
  onCommit: (v: number) => void;
}) {
  const [text, setText] = useState(String(value));
  useEffect(() => setText(String(value)), [value]);
  const commit = () => {
    const v = Number(text);
    if (Number.isFinite(v) && text.trim() !== '') onCommit(Math.min(max, Math.max(min, v)));
    else setText(String(value));
  };
  return (
    <label className="field field--number">
      <span className="field__label">{label}</span>
      <span className="field__input">
        <input
          type="number"
          inputMode="decimal"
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
      {hint && <span className="field__hint">{hint}</span>}
    </label>
  );
}

function Slider({ label, value, min, max, onCommit }: { label: string; value: number; min: number; max: number; onCommit: (v: number) => void }) {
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

const LEVELS = ['the open', '3-bets', '4-bets', '5-bets', '6-bets'];

/** Bet-size menu. Defaults come from the stack depth; any change re-solves. */
export function Settings({ config, names, onChange, onReset }: Props) {
  const set = <K extends keyof TableConfig>(k: K, v: TableConfig[K]) => onChange({ ...config, [k]: v });
  const sb = names[config.seats === 2 ? 0 : config.seats - 2];
  const bb = names[config.seats - 1];
  const full = config.seats > 2;

  return (
    <details className="settings">
      <summary>Bet sizes and model</summary>
      <div className="settings__body">
        <fieldset>
          <legend>Opens</legend>
          <div className="settings__pair">
            <NumberField label="Raise first in to" unit="bb" value={config.open_size} min={1.1} max={config.stack} step={0.1} onCommit={(v) => set('open_size', v)} />
            {full && (
              <NumberField label={`${sb} raises to`} unit="bb" value={config.sb_open_size} min={1.1} max={config.stack} step={0.1} onCommit={(v) => set('sb_open_size', v)} />
            )}
          </div>
          <label className="toggle">
            <input type="checkbox" checked={config.sb_limp} onChange={(e) => set('sb_limp', e.target.checked)} />
            <span>{sb} may limp when folded to</span>
          </label>
          {config.sb_limp && (
            <NumberField label={`${bb} raises a limp to`} unit="bb" value={config.iso_size} min={1.1} max={config.stack} step={0.1} onCommit={(v) => set('iso_size', v)} />
          )}
        </fieldset>

        <fieldset>
          <legend>Re-raises</legend>
          <p className="settings__explain">Multiples of the bet faced. 0 means all-in only.</p>
          <div className="settings__pair">
            <NumberField label="3-bet in position" unit="×" value={config.threebet_ip} min={0} max={10} step={0.25} onCommit={(v) => set('threebet_ip', v)} />
            <NumberField label="3-bet out of position" unit="×" value={config.threebet_oop} min={0} max={10} step={0.25} onCommit={(v) => set('threebet_oop', v)} />
            <NumberField label="4-bet" unit="×" value={config.fourbet} min={0} max={6} step={0.1} onCommit={(v) => set('fourbet', v)} />
            <NumberField label="5-bet" unit="×" value={config.fivebet} min={0} max={6} step={0.1} onCommit={(v) => set('fivebet', v)} />
          </div>
          {full && (
            <NumberField
              label="Squeeze adds per caller"
              unit="×"
              value={config.squeeze_extra}
              min={0}
              max={4}
              step={0.25}
              onCommit={(v) => set('squeeze_extra', v)}
            />
          )}
          <label className="field">
            <span className="field__label">All-in is also offered from</span>
            <select value={config.allin_from_level} onChange={(e) => set('allin_from_level', Number(e.target.value))}>
              {LEVELS.map((l, k) => (
                <option key={k} value={k}>
                  {l} on
                </option>
              ))}
            </select>
          </label>
          <Slider label="Raises become all-in above" value={config.allin_threshold} min={10} max={100} onCommit={(v) => set('allin_threshold', v)} />
        </fieldset>

        <fieldset>
          <legend>After the flop</legend>
          <p className="settings__explain">
            Called pots that aren't all-in are settled by how much of its equity each player realizes. Low stack-to-pot ratios move both toward 100%.
          </p>
          <Slider label="In position realizes" value={config.realization_ip} min={50} max={130} onCommit={(v) => set('realization_ip', v)} />
          <Slider label="Out of position realizes" value={config.realization_oop} min={50} max={130} onCommit={(v) => set('realization_oop', v)} />
          <NumberField label="Ante per player" unit="bb" value={config.ante} min={0} max={5} step={0.05} onCommit={(v) => set('ante', v)} />
        </fieldset>

        <button type="button" className="btn" onClick={onReset}>
          Reset sizes for {config.stack}bb
        </button>
      </div>
    </details>
  );
}
