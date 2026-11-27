import type { HandClassInfo, NodeView } from '../types';
import { H, fmtPct, fmtSigned } from '../model';
import { CardText } from './Cards';

interface Props {
  players: string[];
  classes: HandClassInfo[];
  node: NodeView;
  cls: number | null;
  colors: string[];
  pinned: boolean;
  /** Profiles are applied: show the equilibrium next to the adjusted strategy. */
  compare: boolean;
}

/** Everything about one starting hand at the current spot. */
export function HandDetail({ players, classes, node, cls, colors, pinned, compare }: Props) {
  if (cls === null) {
    return (
      <aside className="detail detail--empty">
        <p>Point at a hand to see its frequencies, EV per action and equity. Click to keep it here.</p>
      </aside>
    );
  }
  const info = classes[cls];
  const p = node.player ?? 0;
  const others = players.filter((_, q) => q !== p && node.active[q]);
  const reach = node.reach[p][cls];
  const ev = node.ev?.[p][cls];
  const eq = node.equity?.[cls];
  const gto = compare ? node.gto_strategy : null;
  const combos = node.hands?.filter((h) => h.class === cls) ?? [];
  const na = node.actions.length;

  return (
    <aside className="detail" aria-live="polite">
      <header className="detail__head">
        <span className={`detail__hand detail__hand--${info.shape}`}>{info.label}</span>
        <span className="detail__meta">
          {info.combos} combos{pinned ? ', pinned' : ''}
        </span>
      </header>

      <dl className="detail__stats">
        <div>
          <dt>In {players[p]}'s range</dt>
          <dd>{fmtPct(reach)}</dd>
        </div>
        <div>
          <dt>EV here</dt>
          <dd>{ev === undefined ? '…' : `${fmtSigned(ev)} bb`}</dd>
        </div>
        <div>
          <dt>{node.street === 'preflop' ? 'All-in equity' : 'Equity'} vs {others.join(' and ') || 'nobody'}</dt>
          <dd>{eq === undefined ? '…' : fmtPct(eq)}</dd>
        </div>
      </dl>

      <table className="detail__table">
        <thead>
          <tr>
            <th scope="col">Action</th>
            <th scope="col">{gto ? 'Adjusted' : 'Freq'}</th>
            {gto && <th scope="col">GTO</th>}
            <th scope="col">EV (bb)</th>
          </tr>
        </thead>
        <tbody>
          {node.actions.map((a, k) => {
            const f = node.strategy[k * H + cls];
            const g = gto ? gto[k * H + cls] : null;
            const aev = node.action_ev?.[k * H + cls];
            return (
              <tr key={k} className={f < 0.001 && (g ?? 0) < 0.001 ? 'is-unused' : ''}>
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
                {g !== null && <td className="detail__gto">{fmtPct(g, 0)}</td>}
                <td>{aev === undefined ? '…' : fmtSigned(aev)}</td>
              </tr>
            );
          })}
        </tbody>
      </table>

      {combos.length > 0 && (
        <section className="combos" aria-label={`${info.label} combos`}>
          <h3>Each combo</h3>
          <ul>
            {combos.map((h) => (
              <li key={h.label}>
                <CardText cards={h.label} />
                <span className="combos__mix" aria-label={node.actions.map((a, k) => `${a.label} ${fmtPct(h.strategy[k], 0)}`).join(', ')}>
                  {Array.from({ length: na }, (_, k) =>
                    h.strategy[k] > 0.002 ? <span key={k} style={{ flexGrow: h.strategy[k], background: colors[k] }} /> : null,
                  )}
                </span>
                <span className="combos__num">{h.equity === null ? '' : fmtPct(h.equity, 0)}</span>
                <span className="combos__num">{h.ev === null ? '' : fmtSigned(h.ev, 1)}</span>
              </li>
            ))}
          </ul>
          <p className="detail__note">Bar: action mix. Then equity and EV in bb.</p>
        </section>
      )}

      <p className="detail__note">
        {gto
          ? 'Adjusted is your best response to the profiles you set; GTO is the equilibrium. EV is against the profiled opponents.'
          : 'EV is the hand’s net result in big blinds from the start of the spot, assuming everyone follows the solution from here.'}
      </p>
    </aside>
  );
}
