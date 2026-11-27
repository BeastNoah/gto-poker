import type { ProfileId, Tendency } from '../types';
import { PROFILES, fmtSigned, profileInfo } from '../model';

interface Props {
  players: string[];
  hero: number;
  tendencies: Tendency[];
  onHero: (p: number) => void;
  onChange: (t: Tendency[]) => void;
  /** Hero's value with the equilibrium and with the adjusted strategy, when known. */
  gain: { gto: number; adjusted: number } | null;
  adjusting: boolean;
}

/** Who you are, and how each opponent plays. The solver adjusts your strategy. */
export function Players({ players, hero, tendencies: given, onHero, onChange, gain, adjusting }: Props) {
  // The list can lag a render behind the players; fill the gaps with balanced seats.
  const tendencies: Tendency[] = players.map((_, p) => given[p] ?? { profile: 'balanced', intensity: 0.7 });
  const set = (p: number, patch: Partial<Tendency>) => onChange(tendencies.map((t, i) => (i === p ? { ...t, ...patch } : t)));
  const anyProfile = tendencies.some((t, i) => i !== hero && t.profile !== 'balanced');
  return (
    <section className="players" aria-label="Players">
      <h2>Players</h2>
      <label className="field">
        <span className="field__label">You play</span>
        <select value={hero} onChange={(e) => onHero(Number(e.target.value))}>
          {players.map((name, p) => (
            <option key={p} value={p}>
              {name}
            </option>
          ))}
        </select>
      </label>
      <ul className="players__list">
        {players.map((name, p) =>
          p === hero ? null : (
            <li key={p} className={`seat${tendencies[p].profile !== 'balanced' ? ' seat--profiled' : ''}`}>
              <div className="seat__row">
                <span className="seat__name">{name}</span>
                <select
                  aria-label={`How ${name} plays`}
                  value={tendencies[p].profile ?? 'balanced'}
                  onChange={(e) => set(p, { profile: e.target.value as ProfileId })}
                >
                  {PROFILES.map((pr) => (
                    <option key={pr.id} value={pr.id}>
                      {pr.label}
                    </option>
                  ))}
                </select>
              </div>
              {tendencies[p].profile !== 'balanced' && (
                <>
                  <p className="seat__blurb">{profileInfo(tendencies[p].profile).blurb}</p>
                  <label className="field field--slider">
                    <span className="field__label">
                      How strongly
                      <output>{Math.round(tendencies[p].intensity * 100)}%</output>
                    </span>
                    <input
                      type="range"
                      min={10}
                      max={100}
                      step={5}
                      value={Math.round(tendencies[p].intensity * 100)}
                      onChange={(e) => set(p, { intensity: Number(e.target.value) / 100 })}
                    />
                  </label>
                </>
              )}
            </li>
          ),
        )}
      </ul>
      {anyProfile ? (
        <div className="players__result" role="status">
          {adjusting && <p>Adjusting your strategy to these players…</p>}
          {gain && (
            <dl className="accuracy__stats">
              <div>
                <dt>Your EV with GTO</dt>
                <dd>{fmtSigned(gain.gto, 3)} bb</dd>
              </div>
              <div>
                <dt>Adjusted</dt>
                <dd className={gain.adjusted >= gain.gto ? 'is-gain' : ''}>{fmtSigned(gain.adjusted, 3)} bb</dd>
              </div>
            </dl>
          )}
          <p className="settings__explain">
            Opponents are locked to their profile. Your strategy is re-solved as the best response, so it shows how to exploit them, and how far it strays from GTO.
          </p>
        </div>
      ) : (
        <p className="settings__explain">Give an opponent a profile and your strategy adjusts to it. With everyone balanced you see the equilibrium.</p>
      )}
    </section>
  );
}
