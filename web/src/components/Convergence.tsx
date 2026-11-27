import type { Progress } from '../types';

interface Props {
  history: Progress[];
  target: number;
}

/** Exploitability or strategy movement (% , log scale) against iterations. */
export function Convergence({ history, target }: Props) {
  const W = 240;
  const Hh = 64;
  if (history.length < 2) return <div className="conv conv--empty" style={{ height: Hh }} />;
  const first = history[0].iteration;
  const maxIt = Math.max(history[history.length - 1].iteration - first, 1);
  const ys = history.map((h) => Math.log10(Math.max(h.pct, 1e-5)));
  const top = Math.max(...ys, Math.log10(target) + 0.5);
  const bottom = Math.min(...ys, Math.log10(target)) - 0.2;
  const x = (it: number) => ((it - first) / maxIt) * W;
  const y = (v: number) => ((top - v) / (top - bottom)) * Hh;
  const d = history.map((h, k) => `${k ? 'L' : 'M'}${x(h.iteration).toFixed(1)},${y(ys[k]).toFixed(1)}`).join('');
  const ty = y(Math.log10(target));
  return (
    <svg className="conv" viewBox={`0 0 ${W} ${Hh}`} preserveAspectRatio="none" role="img" aria-label="Convergence over iterations">
      <line x1="0" x2={W} y1={ty} y2={ty} className="conv__target" />
      <path d={d} className="conv__line" />
    </svg>
  );
}
