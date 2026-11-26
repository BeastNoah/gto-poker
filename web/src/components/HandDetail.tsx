import type { NodeInfo, StaticData } from '../types';
import { H, equityVsRange, fmtPct, fmtSigned, mainOpponent } from '../model';

interface Props {
  data: StaticData;
  node: NodeInfo;
  names: string[];
  cls: number | null;
  colors: string[];
  pinned: boolean;
}

/** Everything about one starting hand at the current decision. */
export function HandDetail({ data, node, names, cls, colors, pinned }: Props) {
  if (cls === null || node.player === null) {
    return (
      <aside className="detail detail--empty">
        <p>Point at a hand to see its frequencies, EV per action and equity against the player you're up against. Click to keep it here.</p>
      </aside>
    );
  }
  const info = data.classes[cls];
  const p = node.player;
  const opp = mainOpponent(node);
  const eq = equityVsRange(data, node, cls, opp);

  return (
    <aside className="detail" aria-live="polite">
      <header className="detail__head">
        <span className="detail__hand">{info.label}</span>
        <span className="detail__meta">
          {info.combos} combos{pinned ? ', pinned' : ''}
        </span>
      </header>

      <dl className="detail__stats">
        <div>
          <dt>In {names[p]}'s range</dt>
          <dd>{fmtPct(node.reach[p][cls])}</dd>
        </div>
        <div>
          <dt>EV here</dt>
          <dd>{fmtSigned(node.ev[cls])} bb</dd>
        </div>
        <div>
          <dt>All-in equity vs {names[opp]}</dt>
          <dd>{eq === null ? '–' : fmtPct(eq)}</dd>
        </div>
      </dl>

      <table className="detail__table">
        <thead>
          <tr>
            <th scope="col">Action</th>
            <th scope="col">Freq</th>
            <th scope="col">EV (bb)</th>
          </tr>
        </thead>
        <tbody>
          {node.actions.map((a, k) => {
            const f = node.strategy[k * H + cls];
            return (
              <tr key={k} className={f < 0.001 ? 'is-unused' : ''}>
                <th scope="row">
                  <span className="action__swatch" style={{ background: colors[k] }} />
                  {a.label}
                </th>
                <td>
                  <span className="bar">
                    <span style={{ width: `${f * 100}%`, background: colors[k] }} />
                  </span>
                  {fmtPct(f, 0)}
                </td>
                <td>{fmtSigned(node.action_ev[k]?.[cls] ?? 0)}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <p className="detail__note">
        EV is the hand's net result from the deal in big blinds, if everyone follows the solution from here. Equity is against {names[opp]}'s range at this point.
      </p>
    </aside>
  );
}
