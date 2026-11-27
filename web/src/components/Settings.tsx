import type { PreflopConfig } from '../types';
import { ListField, NumberField, Slider, Toggle } from './Fields';

interface Props {
  config: PreflopConfig;
  onChange: (c: PreflopConfig) => void;
}

/** Two-player preflop settings. */
export function Settings({ config, onChange }: Props) {
  const set = <K extends keyof PreflopConfig>(k: K, v: PreflopConfig[K]) => onChange({ ...config, [k]: v, id: 'custom' });
  const [p0, p1] = config.players;
  return (
    <div className="settings">
      <fieldset>
        <legend>Table</legend>
        <div className="settings__pair">
          <NumberField label="Stack" unit="bb" value={config.stack} min={2} max={500} step={1} onCommit={(v) => set('stack', v)} />
          <NumberField label="Dead money" unit="bb" value={config.dead_money} min={0} max={20} step={0.1} onCommit={(v) => set('dead_money', v)} />
        </div>
        <Toggle label={`${p0} is in position after the flop`} checked={config.first_in_position} onChange={(v) => set('first_in_position', v)} />
      </fieldset>

      <fieldset>
        <legend>Bet sizes</legend>
        <Toggle label={`${p0} may limp`} checked={config.allow_limp} onChange={(v) => set('allow_limp', v)} />
        <ListField label={`${p0} raise to`} hint="Big blinds, e.g. 2.5" value={config.open_sizes} onCommit={(v) => set('open_sizes', v)} />
        {config.allow_limp && (
          <ListField label={`${p1} raise vs limp to`} hint="Big blinds" value={config.limp_raise_sizes} onCommit={(v) => set('limp_raise_sizes', v)} />
        )}
        <ListField label="3-bet size" hint="Multiple of the raise faced" value={config.threebet_sizes} onCommit={(v) => set('threebet_sizes', v)} />
        <ListField label="4-bet size" hint="Multiple of the 3-bet" value={config.fourbet_sizes} onCommit={(v) => set('fourbet_sizes', v)} />
        <ListField label="5-bet size" hint="Empty means all-in only" value={config.fivebet_sizes} onCommit={(v) => set('fivebet_sizes', v)} />
        <Toggle label="All-in is always an option" checked={config.allow_allin} onChange={(v) => set('allow_allin', v)} />
        <Slider label="Raises become all-in above" value={config.allin_threshold} min={10} max={100} onCommit={(v) => set('allin_threshold', v)} />
        <p className="settings__explain">Share of the stack. A raise that would commit more than this is made all-in instead.</p>
      </fieldset>

      <fieldset>
        <legend>After the flop</legend>
        <p className="settings__explain">
          Called pots that aren't all-in are settled by how much of its equity each player realizes. Only the ratio between the two matters.
        </p>
        <Slider label="In position realizes" value={config.realization_ip} onCommit={(v) => set('realization_ip', v)} />
        <Slider label="Out of position realizes" value={config.realization_oop} onCommit={(v) => set('realization_oop', v)} />
      </fieldset>
    </div>
  );
}
