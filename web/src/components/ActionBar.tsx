import type { HandClassInfo, NodeView } from '../types';
import { actionFrequencies, fmtPct } from '../model';

interface Props {
  players: string[];
  node: NodeView;
  classes: HandClassInfo[];
  colors: string[];
  /** Show the equilibrium next to the adjusted strategy. */
  compare: boolean;
  onNavigate: (id: number) => void;
}

/** The acting player's options at this node: overall frequency and a way in. */
export function ActionBar({ players, node, classes, colors, compare, onNavigate }: Props) {
  const freqs = actionFrequencies(node, classes);
  const gto = compare && node.gto_strategy ? actionFrequencies(node, classes, node.gto_strategy) : null;
  const p = node.player ?? 0;
  const combos = node.range_combos[p];
  const all = node.street === 'preflop' && combos > 1325.5;
  return (
    <div className="actions">
      <div className="actions__mix" aria-hidden="true">
        {freqs.map((f, a) => (f > 0.001 ? <span key={a} style={{ flexGrow: f, background: colors[a] }} /> : null))}
      </div>
      <div className="actions__list">
        {node.actions.map((act, a) => (
          <button key={a} type="button" className="action" onClick={() => onNavigate(act.child)}>
            <span className="action__swatch" style={{ background: colors[a] }} />
            <span className="action__label">
              {act.label}
              {act.pot_frac !== null && act.kind !== 'all_in' && <span className="action__size"> · {Math.round(act.pot_frac * 100)}% pot</span>}
            </span>
            <span className="action__freq">{fmtPct(freqs[a])}</span>
            <span className="action__combos">
              {gto ? `GTO ${fmtPct(gto[a])}` : `${(freqs[a] * combos).toFixed(1)} combos`}
            </span>
          </button>
        ))}
      </div>
      <p className="actions__note">
        {all
          ? `${players[p]} still has every hand. Cell height shows how much of each hand is in the range.`
          : `${players[p]} is here with ${combos.toFixed(1)} combos. Cell height shows how much of each hand is in the range.`}
      </p>
    </div>
  );
}
