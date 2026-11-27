import { memo } from 'react';
import type { HandClassInfo, NodeView } from '../types';
import { H, aggression, changeColor, evColor, fmtSigned } from '../model';

export type GridMode = 'strategy' | 'ev' | 'change' | 'range';

interface Props {
  node: NodeView;
  player: number;
  classes: HandClassInfo[];
  colors: string[];
  mode: GridMode;
  /** Strategy to draw (defaults to the node's). */
  strategy?: number[];
  selected: number | null;
  compact?: boolean;
  onHover?: (cls: number | null) => void;
  onSelect?: (cls: number) => void;
}

/** The 13×13 hand grid. In strategy mode each cell is a stacked bar of action
 *  frequencies whose height is how much of that hand is still in the range. */
function GridImpl({ node, player, classes, colors, mode, strategy, selected, compact, onHover, onSelect }: Props) {
  const reach = node.reach[player];
  const ev = node.ev?.[player] ?? null;
  const strat = strategy ?? node.strategy;
  const gto = node.gto_strategy;
  let evScale = 0.5;
  if (mode === 'ev' && ev) {
    for (let i = 0; i < H; i++) if (reach[i] > 0.001) evScale = Math.max(evScale, Math.abs(ev[i]));
  }
  const na = node.actions.length;

  return (
    <div className={`grid${compact ? ' grid--compact' : ''}`} role="grid" aria-label="Starting hands" onMouseLeave={() => onHover?.(null)}>
      {classes.map((c, i) => {
        const r = reach[i];
        const out = r < 0.0005;
        const style: React.CSSProperties = {};
        let body: React.ReactNode = null;
        let value: string | null = null;
        if (mode === 'strategy' && node.player !== null && !out) {
          body = (
            <span className="cell__fill" style={{ height: `${Math.max(r, 0.04) * 100}%` }}>
              {Array.from({ length: na }, (_, a) => {
                const f = strat[a * H + i];
                return f > 0.002 ? <span key={a} style={{ flexGrow: f, background: colors[a] }} /> : null;
              })}
            </span>
          );
        } else if (mode === 'ev' && ev && !out) {
          style.background = evColor(ev[i], evScale);
          value = fmtSigned(ev[i], 1);
        } else if (mode === 'change' && gto && !out) {
          const d = aggression(node.actions, strat, i) - aggression(node.actions, gto, i);
          style.background = changeColor(d);
          let moved = 0;
          for (let a = 0; a < na; a++) moved += Math.abs(strat[a * H + i] - gto[a * H + i]);
          if (moved / 2 >= 0.05) value = `${d >= 0 ? '+' : '−'}${Math.round((moved / 2) * 100)}`;
        } else if (mode === 'range' && !out) {
          body = <span className="cell__range" style={{ opacity: 0.15 + 0.85 * r }} />;
        }
        return (
          <button
            key={i}
            type="button"
            role="gridcell"
            className={`cell cell--${c.shape}${out ? ' cell--out' : ''}${selected === i ? ' cell--selected' : ''}`}
            style={style}
            onMouseEnter={() => onHover?.(i)}
            onFocus={() => onHover?.(i)}
            onClick={() => onSelect?.(i)}
            aria-label={`${c.label}${out ? ', not in range' : ''}`}
            tabIndex={onSelect ? 0 : -1}
          >
            {body}
            <span className="cell__label">{c.label}</span>
            {value && !compact && <span className="cell__value">{value}</span>}
          </button>
        );
      })}
    </div>
  );
}

export const Grid = memo(GridImpl);
