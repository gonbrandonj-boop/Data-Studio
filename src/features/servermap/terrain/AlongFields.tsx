// The Road tool's "Models along the line": the kind (a fence, a wall, a bridge, a row of decorations: each a set of
// settings to begin with), the step, the side, how each piece is turned, a level deck. The rules are in along.ts.
import { Switch } from "../../../components/ui/primitives";
import { ALONG_KINDS, LEAST_STEP, type AlongKind, type Facing, type Side } from "./along";
import type { TerrainSettings } from "./useTerrain";

const FIELD = "h-6 rounded-xs border border-line bg-bg-2 px-1";
const NUMBER = `${FIELD} w-16 font-mono tabular`;
const SIDES: readonly (readonly [Side, string])[] = [["middle", "On the line"], ["left", "Left of it"], ["right", "Right of it"], ["both", "Both sides"]];
const FACINGS: readonly (readonly [Facing, string])[] = [["along", "Along the line"], ["across", "Across it"], ["random", "At random"]];

function Num({ label, value, min, max, step, onChange, unit }: { label: string; value: number; min: number; max: number; step: number; onChange: (v: number) => void; unit?: string }) {
  return (
    <label className="flex items-center gap-1 text-xs text-text-1">
      <span>{label}</span>
      <input type="number" aria-label={label} value={value} min={min} max={max} step={step} onChange={(e) => Number.isFinite(e.target.valueAsNumber) && onChange(Math.min(max, Math.max(min, e.target.valueAsNumber)))} className={NUMBER} />
      {unit && <span className="text-text-2">{unit}</span>}
    </label>
  );
}

export function AlongFields({ s, set }: { s: TerrainSettings; set: (part: Partial<TerrainSettings>) => void }) {
  /** A kind's button sets what such a thing begins with; every setting can be changed after. */
  const kind = (k: AlongKind) => {
    const { step, side, offset, facing, level, jitter, ends } = ALONG_KINDS[k];
    set({ alongKind: k, alongStep: step, alongSide: side, alongOffset: offset, alongFacing: facing, alongLevel: level, alongJitter: jitter, alongEnds: ends });
  };
  return (
    <>
      <div role="radiogroup" aria-label="Kind of models along the line" className="flex flex-wrap items-center gap-1 text-xs">
        {(Object.keys(ALONG_KINDS) as AlongKind[]).map((k) => (
          <button key={k} type="button" role="radio" aria-checked={s.alongKind === k} onClick={() => kind(k)} title="Sets the step, the side, the turn and the deck such a thing begins with, and names the rule" className={`rounded-xs px-1.5 py-0.5 ${s.alongKind === k ? "bg-bg-3 text-gold" : "text-text-1 hover:bg-bg-3"}`}>
            {ALONG_KINDS[k].label}
          </button>
        ))}
      </div>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <Num label="Step" value={s.alongStep} min={LEAST_STEP} max={500} step={0.25} onChange={(alongStep) => set({ alongStep })} unit="units from one to the next" />
        <label className="flex items-center gap-1 text-xs text-text-1">
          <span>Side</span>
          <select aria-label="Side of the line" value={s.alongSide} onChange={(e) => set({ alongSide: e.target.value as Side })} className={FIELD}>{SIDES.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
        </label>
        {s.alongSide !== "middle" && <Num label="Beside it by" value={s.alongOffset} min={0} max={500} step={0.5} onChange={(alongOffset) => set({ alongOffset })} />}
      </div>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <label className="flex items-center gap-1 text-xs text-text-1">
          <span>Turned</span>
          <select aria-label="How each is turned" value={s.alongFacing} onChange={(e) => set({ alongFacing: e.target.value as Facing })} className={FIELD}>{FACINGS.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
        </label>
        <Num label="and by" value={s.alongTurn} min={-180} max={180} step={15} onChange={(alongTurn) => set({ alongTurn })} unit="degrees more" />
      </div>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-text-1">
        <Switch on={s.alongLevel} onChange={(alongLevel) => set({ alongLevel })} title="A bridge's deck: the pieces stand on a straight line from the ground's height at the line's first point to its last, not on the ground between">Level deck from end to end</Switch>
        <Num label="Above it by" value={s.alongLift} min={-200} max={200} step={0.25} onChange={(alongLift) => set({ alongLift })} />
      </div>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-text-1">
        <Num label="Moved at random by up to" value={s.alongJitter} min={0} max={50} step={0.25} onChange={(alongJitter) => set({ alongJitter })} />
        <Num label="Seed" value={s.ruleSeed} min={0} max={2147483647} step={1} onChange={(v) => set({ ruleSeed: Math.floor(v) })} />
        <Switch on={s.alongEnds} onChange={(alongEnds) => set({ alongEnds })} title="A piece at the line's very end too, when the last step falls short of it">One at the end</Switch>
        <Switch on={s.alongInTurn} onChange={(alongInTurn) => set({ alongInTurn })} title="A group's models one after the other (post, panel, post, panel) instead of by their weights">Group in turn</Switch>
      </div>
    </>
  );
}
