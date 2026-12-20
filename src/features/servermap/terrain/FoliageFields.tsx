// The foliage tool's own settings in the Terrain panel: the group of models a new rule places with their weights, the
// seed, the ground a rule leaves out, what it keeps clear of, and whether a drag paints the area or erases places.
// The rules themselves are in scatter.ts.
import { Plus, X } from "lucide-react";
import type { PlacementListInfo } from "../../../lib/api";
import { Button, Switch } from "../../../components/ui/primitives";
import type { WorldDoc } from "../../world/mapModel";
import { MOST_MODELS, type TerrainSettings } from "./useTerrain";

const KINDS: Record<PlacementListInfo["kind"], string> = { building: "Buildings", shape: "Shapes", tree: "Trees", grass: "Grass", vaniType3: "Moving models", vaniType0: "Moving models", dungeon: "Dungeon" };
const FIELD = "h-6 rounded-xs border border-line bg-bg-2 px-1";
const NUMBER = `${FIELD} w-16 font-mono tabular`;

function Num({ label, value, min, max, step, onChange }: { label: string; value: number; min?: number; max?: number; step: number; onChange: (v: number) => void }) {
  return <input type="number" aria-label={label} title={label} value={value} min={min} max={max} step={step} onChange={(e) => Number.isFinite(e.target.valueAsNumber) && onChange(e.target.valueAsNumber)} className={NUMBER} />;
}

/** The group of models a new rule places, each with its placement list and weight: the Foliage tool's and the Road
 *  tool's models along a line. `inTurn`: the weights only say which are taken (above 0). */
export function GroupFields({ s, set, doc, lists, chosen, inTurn = false }: { s: TerrainSettings; set: (part: Partial<TerrainSettings>) => void; doc: Pick<WorldDoc, "placements">; lists: PlacementListInfo[]; chosen: boolean; inTurn?: boolean }) {
  const options = doc.placements.map((_, k) => {
    const kind = lists.find((l) => l.index === k)?.kind;
    return kind === "dungeon" ? null : <option key={k} value={`place${k}`}>{kind ? KINDS[kind] : "List"} ({k + 1})</option>;
  });
  const setOne = (k: number, part: Partial<TerrainSettings["group"][number]>) => set({ group: s.group.map((g, i) => (i === k ? { ...g, ...part } : g)) });
  const sum = s.weight + s.group.filter((g) => g.model.trim() !== "").reduce((n, g) => n + Math.max(0, g.weight), 0);
  const share = (w: number) => (sum > 0 ? `${Math.round((Math.max(0, w) / sum) * 100)}%` : "0%");
  return (
      <section aria-label="The group of models a new rule places" className="flex flex-col gap-1">
        {s.group.length > 0 && (
          <label className="flex items-center gap-2 text-xs text-text-1">
            <span className="flex-1">Weight of the model above</span>
            <Num label="Weight of the first model" value={s.weight} min={0} max={1000} step={1} onChange={(weight) => set({ weight })} />
            <span className="w-10 font-mono text-2xs text-text-2">{share(s.weight)}</span>
          </label>
        )}
        {s.group.map((g, k) => {
          const names = doc.placements[Number(g.list.slice(5))]?.names ?? [];
          return (
            <div key={k} className="flex flex-wrap items-center gap-1">
              <select aria-label={`Placement list of model ${k + 2}`} value={g.list} onChange={(e) => setOne(k, { list: e.target.value, model: "" })} className={FIELD}>{options}</select>
              <input list={`foliage-models-${k}`} aria-label={`Model ${k + 2} of the group`} placeholder="Model file" value={g.model} onChange={(e) => setOne(k, { model: e.target.value })} className={`${FIELD} min-w-0 flex-1`} />
              <datalist id={`foliage-models-${k}`}>{names.map((m) => <option key={m} value={m} />)}</datalist>
              <Num label={`Weight of model ${k + 2}`} value={g.weight} min={0} max={1000} step={1} onChange={(weight) => setOne(k, { weight })} />
              <span className="w-10 font-mono text-2xs text-text-2">{g.model.trim() ? share(g.weight) : ""}</span>
              <Button tone="ghost" icon={X} aria-label={`Take model ${k + 2} out of the group`} title="Take it out of the group" onClick={() => set({ group: s.group.filter((_, i) => i !== k) })} />
            </div>
          );
        })}
        <div className="flex flex-wrap items-center gap-2">
          <Button tone="ghost" icon={Plus} disabled={s.group.length >= MOST_MODELS - 1} onClick={() => set({ group: [...s.group, { list: s.list, model: "", weight: 1 }] })} title="A new rule then places several models, each as often as its weight says">
            Add a model to the group
          </Button>
          {s.group.length > 0 && <span className="text-2xs text-text-2">{inTurn ? "The models are taken one after the other; one of weight 0 is left out." : "A model is taken as often as its weight is of the sum."}</span>}
        </div>
        {chosen && <p className="text-2xs text-text-2">A rule made again keeps its own models and the weights it was made with: the group here is for a new rule.</p>}
      </section>
  );
}

export function FoliageFields({ s, set, doc, lists, chosen }: { s: TerrainSettings; set: (part: Partial<TerrainSettings>) => void; doc: Pick<WorldDoc, "placements">; lists: PlacementListInfo[]; chosen: boolean }) {
  return (
    <>
      <GroupFields s={s} set={set} doc={doc} lists={lists} chosen={chosen} />
      <label className="flex flex-wrap items-center gap-2 text-xs text-text-1">
        <span className="w-16 shrink-0">Seed</span>
        <input type="number" aria-label="Seed" value={s.ruleSeed} min={0} max={2147483647} step={1} onChange={(e) => Number.isInteger(e.target.valueAsNumber) && e.target.valueAsNumber >= 0 && set({ ruleSeed: e.target.valueAsNumber })} className={`${FIELD} w-28 font-mono tabular`} />
        <Button tone="ghost" onClick={() => set({ ruleSeed: Math.floor(Math.random() * 2 ** 31) })} title="Another seed: other places from the same area and settings">New seed</Button>
        <span className="text-2xs text-text-2">The same seed, area and settings give the same places.</span>
      </label>
      <div className="flex flex-wrap items-center gap-2 text-xs text-text-1">
        <Switch on={s.ruleSlope} onChange={(ruleSlope) => set({ ruleSlope })} title="No place on ground steeper than this">Slope up to</Switch>
        <Num label="The steepest slope a place stands on, in degrees" value={s.ruleSteepest} min={0} max={89} step={1} onChange={(ruleSteepest) => set({ ruleSteepest })} />
        <span className="text-text-2">°</span>
      </div>
      <div className="flex flex-wrap items-center gap-2 text-xs text-text-1">
        <Switch on={s.ruleHeight} onChange={(ruleHeight) => set({ ruleHeight })} title="No place on ground lower or higher than these (the game's y)">Height from</Switch>
        <Num label="The lowest ground a place stands on" value={s.ruleLow} min={-200} max={1110} step={1} onChange={(ruleLow) => set({ ruleLow })} />
        <span className="text-text-2">to</span>
        <Num label="The highest ground a place stands on" value={s.ruleHigh} min={-200} max={1110} step={1} onChange={(ruleHigh) => set({ ruleHigh })} />
      </div>
      <div className="flex flex-wrap items-center gap-2 text-xs text-text-1">
        <Switch on={s.keepClear} onChange={(keepClear) => set({ keepClear })} title="No place inside the box of a model the picture draws (seen from above, as a circle), nor nearer to it than this. Grass is not in the way.">Keep clear of what stands there by</Switch>
        <Num label="How far a place keeps from what stands on the map" value={s.clearBy} min={0} max={100} step={0.5} onChange={(clearBy) => set({ clearBy })} />
      </div>
      <div role="radiogroup" aria-label="What a drag does" className="flex flex-wrap items-center gap-1 text-xs">
        <span className="w-16 shrink-0 text-text-1">A drag</span>
        {([["area", "Paints the area", "Paints the area a rule fills; Shift takes area away"], ["erase", "Erases places", "Takes the places under the brush away: the chosen rule's, or every rule's when none is chosen. One stroke is one edit"]] as const).map(([value, label, title]) => (
          <button key={value} type="button" role="radio" aria-checked={s.scatterAs === value} title={title} onClick={() => set({ scatterAs: value })} className={`rounded-xs px-1.5 py-0.5 ${s.scatterAs === value ? "bg-bg-3 text-gold" : "text-text-1 hover:bg-bg-3"}`}>
            {label}
          </button>
        ))}
      </div>
    </>
  );
}
