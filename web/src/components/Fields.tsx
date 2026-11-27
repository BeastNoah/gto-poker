import { useEffect, useState } from 'react';

function parseList(s: string): number[] | null {
  const t = s.trim();
  if (!t) return [];
  const parts = t.split(/[\s,;]+/).map(Number);
  return parts.every((x) => Number.isFinite(x) && x > 0) ? parts : null;
}

/** Comma-separated numbers. `scale` converts between shown and stored values (e.g. % ↔ fraction). */
export function ListField({ label, hint, value, scale = 1, onCommit }: { label: string; hint: string; value: number[]; scale?: number; onCommit: (v: number[]) => void }) {
  const show = (v: number[]) => v.map((x) => +(x * scale).toFixed(4)).join(', ');
  const [text, setText] = useState(show(value));
  const [bad, setBad] = useState(false);
  useEffect(() => {
    setText(show(value));
    setBad(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [value]);
  const commit = () => {
    const v = parseList(text);
    if (v === null) {
      setBad(true);
      return;
    }
    setBad(false);
    onCommit(v.map((x) => x / scale));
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

export function NumberField({ label, unit, value, min, max, step, onCommit }: { label: string; unit: string; value: number; min: number; max: number; step: number; onCommit: (v: number) => void }) {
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

export function Slider({ label, value, min = 50, max = 130, onCommit }: { label: string; value: number; min?: number; max?: number; onCommit: (v: number) => void }) {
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

export function Toggle({ label, checked, onChange }: { label: string; checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <label className="toggle">
      <input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} />
      <span>{label}</span>
    </label>
  );
}
