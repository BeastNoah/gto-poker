import type { NodeView } from '../types';
import { CardText } from './Cards';

interface Props {
  players: string[];
  node: NodeView;
  onNavigate: (id: number) => void;
}

/** The action line so far, read left to right. Dealt cards show as cards. */
export function Breadcrumbs({ players, node, onNavigate }: Props) {
  // Each step leads to the next step's node; the last one leads here.
  const targets = node.path.map((_, k) => (k + 1 < node.path.length ? node.path[k + 1].node : node.id));
  return (
    <nav className="crumbs" aria-label="Action line">
      <ol>
        <li>
          <button type="button" className={node.path.length === 0 ? 'is-current' : ''} onClick={() => onNavigate(0)}>
            Start
          </button>
        </li>
        {node.path.map((step, k) => (
          <li key={k}>
            <button
              type="button"
              className={`${targets[k] === node.id ? 'is-current' : ''}${step.player === null ? ' crumbs__card' : ''}`}
              onClick={() => onNavigate(targets[k])}
            >
              {step.player !== null ? (
                <>
                  <span className="crumbs__who">{players[step.player]}</span> {step.label}
                </>
              ) : (
                <CardText cards={step.label} />
              )}
            </button>
          </li>
        ))}
      </ol>
    </nav>
  );
}
