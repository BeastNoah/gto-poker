import type { HandClassInfo, NodeInfo } from '../types';
import { actionFrequencies, fmtPct, rangeCombos } from '../model';

interface Props {
  node: NodeInfo;
  names: string[];
  classes: HandClassInfo[];
  colors: string[];
  onNavigate: (id: number) => void;
}

/** The acting player's options at this node: overall frequency and a way in. */
export function ActionBar({ node, names, classes, colors, onNavigate }: Props) {
  const freqs = actionFrequencies(node, classes);
  const p = node.player ?? 0;
  const combos = rangeCombos(node.reach[p], classes);
  return (
    <div className="actions">
      <div className="actions__mix" aria-hidden="true">
        {freqs.map((f, a) => (f > 0.001 ? <span key={a} style={{ flexGrow: f, background: colors[a] }} /> : null))}
      </div>
      <div className="actions__list">
        {node.actions.map((act, a) => (
          <button key={a} type="button" className="action" onClick={() => onNavigate(act.child)}>
            <span className="action__swatch" style={{ background: colors[a] }} />
            <span className="action__label">{act.label}</span>
            <span className="action__freq">{fmtPct(freqs[a])}</span>
            <span className="action__combos">{(freqs[a] * combos).toFixed(1)} combos</span>
          </button>
        ))}
      </div>
      <p className="actions__note">
        {combos > 1325.5
          ? `${names[p]} still has every hand. Cell height shows how much of each hand is in the range.`
          : `${names[p]} is here with ${combos.toFixed(1)} of 1326 combos (${fmtPct(combos / 1326)} of hands). Cell height shows how much of each hand is in the range.`}
      </p>
    </div>
  );
}
