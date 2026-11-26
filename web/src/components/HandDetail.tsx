import type { NodeView, Snapshot, StaticData } from '../types';
import { H, equityVsRange, fmtPct, fmtSigned } from '../model';

interface Props {
  data: StaticData;
  snap: Snapshot;
  node: NodeView;
  cls: number | null;
  colors: string[];
  pinned: boolean;
}

/** Everything about one starting hand at the current spot. */
export function HandDetail({ data, snap, node, cls, colors, pinned }: Props) {
  if (cls === null) {
    return (
      <aside className="detail detail--empty">
        <p>Point at a hand to see its frequencies, EV per action and equity against the other range. Click to keep it here.</p>
      </aside>
    );
  }
  const info = data.classes[cls];
  const p = node.player ?? 0;
  const o = 1 - p;
  const reach = node.reach[p][cls];
  const eq = equityVsRange(data, node, cls, o);
  const ev = node.ev[p][cls];
  const decision = node.player !== null;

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
          <dt>In {snap.players[p]}'s range</dt>
          <dd>{fmtPct(reach)}</dd>
        </div>
        <div>
          <dt>EV here</dt>
          <dd>{fmtSigned(ev)} bb</dd>
        </div>
        <div>
          <dt>All-in equity vs {snap.players[o]}</dt>
          <dd>{eq === null ? '–' : fmtPct(eq)}</dd>
        </div>
      </dl>

      {decision && (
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
              const childEv = snap.nodes[a.child].ev[p][cls];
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
                  <td>{fmtSigned(childEv)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      {decision && (
        <p className="detail__note">
          EV is the hand's net result from the deal, in big blinds, assuming both players follow the solution from here.
        </p>
      )}
    </aside>
  );
}
