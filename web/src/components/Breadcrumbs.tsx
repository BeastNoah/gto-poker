import type { NodeInfo } from '../types';

interface Props {
  node: NodeInfo;
  names: string[];
  onNavigate: (id: number) => void;
}

/** The action line so far, without the folds (the table shows those).
 *  Each step opens the decision where that action was taken. */
export function Breadcrumbs({ node, names, onNavigate }: Props) {
  const steps = node.path.filter((s) => s.kind !== 'fold');
  return (
    <nav className="crumbs" aria-label="Action line">
      <ol>
        <li>
          <button type="button" className={node.id === 0 ? 'is-current' : ''} onClick={() => onNavigate(0)}>
            Start
          </button>
        </li>
        {steps.map((s, k) => (
          <li key={k}>
            <button type="button" onClick={() => onNavigate(s.node)}>
              <span className="crumbs__who">{names[s.seat]}</span> {s.label}
            </button>
          </li>
        ))}
        {node.player !== null && node.id !== 0 && (
          <li>
            <span className="crumbs__now">{names[node.player]} to act</span>
          </li>
        )}
      </ol>
    </nav>
  );
}
