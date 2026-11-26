import type { Snapshot } from '../types';
import { pathTo } from '../model';

interface Props {
  snap: Snapshot;
  current: number;
  onNavigate: (id: number) => void;
}

/** The action line so far. Each step is a real sequence, so it reads left to right. */
export function Breadcrumbs({ snap, current, onNavigate }: Props) {
  const path = pathTo(snap, current);
  return (
    <nav className="crumbs" aria-label="Action line">
      <ol>
        <li>
          <button type="button" className={current === 0 ? 'is-current' : ''} onClick={() => onNavigate(0)}>
            Deal
          </button>
        </li>
        {path.map(({ node, action }, k) => {
          const n = snap.nodes[node];
          const child = n.actions[action].child;
          return (
            <li key={k}>
              <button
                type="button"
                className={child === current ? 'is-current' : ''}
                onClick={() => onNavigate(child)}
              >
                <span className="crumbs__who">{snap.players[n.player ?? 0]}</span> {n.actions[action].label}
              </button>
            </li>
          );
        })}
      </ol>
    </nav>
  );
}
