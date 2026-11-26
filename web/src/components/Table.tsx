import type { HandClassInfo, NodeInfo } from '../types';
import { fmtBB, kindColor, lastActions, lastKinds, rangeCombos } from '../model';

interface Props {
  node: NodeInfo;
  names: string[];
  stack: number;
  classes: HandClassInfo[];
  onSeat: (seat: number) => void;
}

/** Seat angle in screen degrees (0° = right, clockwise). Preflop order runs
 *  clockwise from the bottom left; the big blind sits at the bottom. */
function seatAngle(seat: number, n: number): number {
  return 90 + ((seat + 1) * 360) / n;
}

function at(angle: number, rx: number, ry: number) {
  const a = (angle * Math.PI) / 180;
  return { left: `${50 + rx * Math.cos(a)}%`, top: `${50 + ry * Math.sin(a)}%` };
}

/** The table: click a seat to see that player's decision on the current line. */
export function Table({ node, names, stack, classes, onSeat }: Props) {
  const n = names.length;
  const acted = lastActions(node);
  const kinds = lastKinds(node);
  const button = n === 2 ? 0 : n - 3;
  return (
    <div className={`table table--${n}`} role="group" aria-label="Table: choose a seat">
      <div className="table__felt">
        <span className="table__pot">
          Pot <strong>{fmtBB(node.pot)}bb</strong>
        </span>
      </div>
      {names.map((name, s) => {
        const angle = seatAngle(s, n);
        const folded = node.folded[s];
        const acting = node.player === s;
        const inPot = node.in_pot.includes(s) && node.terminal !== null;
        const left = stack - node.contrib[s];
        const share = rangeCombos(node.reach[s], classes) / 1326;
        const status = acting ? 'To act' : folded ? 'Fold' : acted[s] ?? (node.terminal ? '' : 'Waiting');
        const statusColor = !acting && !folded && kinds[s] ? kindColor(kinds[s]!) : undefined;
        return (
          <div key={s}>
            <button
              type="button"
              className={`seat${acting ? ' seat--acting' : ''}${folded ? ' seat--folded' : ''}${inPot ? ' seat--inpot' : ''}`}
              style={at(angle, 38, n > 6 ? 43 : 41)}
              onClick={() => onSeat(s)}
              aria-label={`${name}: ${status || 'in the hand'}. Show ${name}'s decision`}
              aria-current={acting ? 'step' : undefined}
            >
              <span className="seat__name">{name}</span>
              <span className="seat__status" style={{ color: statusColor }}>
                {status}
              </span>
              <span className="seat__meta">{fmtBB(left)}bb</span>
              {!folded && share < 0.995 && (
                <span className="seat__range">{(share * 100).toFixed(share < 0.1 ? 1 : 0)}% of hands</span>
              )}
            </button>
            {node.contrib[s] > 0 && !folded && (
              <span className="bet" style={at(angle, n > 6 ? 21 : 18, n > 6 ? 19 : 15)}>
                {fmtBB(node.contrib[s])}
              </span>
            )}
            {s === button && (
              <span className="dealer" style={at(angle - 360 / n / 2.2, 26, 25)} aria-hidden="true">
                D
              </span>
            )}
          </div>
        );
      })}
    </div>
  );
}
