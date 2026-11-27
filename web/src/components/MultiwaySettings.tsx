import type { MultiwayConfig } from '../types';
import { ListField, NumberField, Slider, Toggle } from './Fields';

interface Props {
  config: MultiwayConfig;
  onChange: (c: MultiwayConfig) => void;
}

/** Settings for preflop with three or more players. */
export function MultiwaySettings({ config, onChange }: Props) {
  const set = <K extends keyof MultiwayConfig>(k: K, v: MultiwayConfig[K]) => onChange({ ...config, [k]: v, id: 'custom' });
  return (
    <div className="settings">
      <fieldset>
        <legend>Table</legend>
        <p className="settings__explain">
          {config.players.join(', ')} act in that order. Everyone has the same stack.
        </p>
        <div className="settings__pair">
          <NumberField label="Stack" unit="bb" value={config.stack} min={2} max={500} step={1} onCommit={(v) => set('stack', v)} />
          <NumberField label="Antes" unit="bb" value={config.dead_money} min={0} max={20} step={0.1} onCommit={(v) => set('dead_money', v)} />
        </div>
      </fieldset>

      <fieldset>
        <legend>Bet sizes</legend>
        <ListField label="Open raise to" hint="Big blinds, e.g. 2.5" value={config.open_sizes} onCommit={(v) => set('open_sizes', v)} />
        <ListField label="3-bet size" hint="Multiple of the raise faced" value={config.threebet_sizes} onCommit={(v) => set('threebet_sizes', v)} />
        <ListField label="4-bet size" hint="Multiple of the 3-bet; empty means all-in" value={config.fourbet_sizes} onCommit={(v) => set('fourbet_sizes', v)} />
        <NumberField label="Extra per caller" unit="×" value={config.per_caller} min={0} max={3} step={0.5} onCommit={(v) => set('per_caller', v)} />
        <p className="settings__explain">Raises get bigger by this many times the bet for each player who already called (squeezes, isolation raises).</p>
        <NumberField label="Raises allowed" unit="" value={config.max_raises} min={1} max={5} step={1} onCommit={(v) => set('max_raises', Math.round(v))} />
        <p className="settings__explain">The last raise allowed is all-in. Fewer raises means a smaller tree that solves faster.</p>
        <Toggle label="Players may limp" checked={config.allow_limp} onChange={(v) => set('allow_limp', v)} />
        <Toggle label="Players may cold-call 3-bets" checked={config.cold_call_3bets} onChange={(v) => set('cold_call_3bets', v)} />
        <Toggle label="All-in is always an option" checked={config.allow_allin} onChange={(v) => set('allow_allin', v)} />
        <Slider label="Raises become all-in above" value={config.allin_threshold} min={10} max={100} onCommit={(v) => set('allin_threshold', v)} />
      </fieldset>

      <fieldset>
        <legend>After the flop</legend>
        <p className="settings__explain">
          Called pots keep a share of each player's equity: the player last to act realizes the first number, everyone else the second, and what they give up goes to the player in position.
        </p>
        <Slider label="In position realizes" value={config.realization_ip} onCommit={(v) => set('realization_ip', v)} />
        <Slider label="Out of position realizes" value={config.realization_oop} onCommit={(v) => set('realization_oop', v)} />
      </fieldset>
    </div>
  );
}
