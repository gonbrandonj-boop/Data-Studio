// Color, opacity, size and times of many emitters at once.

import { useState } from "react";
import { Button } from "../../components/ui/primitives";
import { alsoIn, changedAll, reachOf, type Change, type Scope, type Values } from "./edits.ts";
import { NumberBox } from "./Inputs";

const CHANGES: { change: Change; label: string; by: number; unit: string }[] = [
  { change: "hue", label: "Turn the colors by", by: 30, unit: "degrees" },
  { change: "opacity", label: "Opacity by a factor of", by: 0.5, unit: "" },
  { change: "size", label: "Sizes by a factor of", by: 1.5, unit: "" },
  { change: "time", label: "Times by a factor of", by: 2, unit: "" },
];
/** A time of 0 would put every key at one place; less than nothing is no factor. */
const works = (change: Change, by: number) => change === "hue" || (change === "time" ? by > 0 : by >= 0);

export function ChangeAll({ values, emitter, sequence, onChange }: { values: Values; emitter: number; sequence: number; onChange: (values: Values) => void }) {
  const [asked, setScope] = useState<Scope>("emitter");
  const scope = asked === "sequence" && sequence < 0 ? "all" : asked;
  const [by, setBy] = useState(() => Object.fromEntries(CHANGES.map((c) => [c.change, c.by])) as Record<Change, number>);
  const reach = reachOf(values, scope, emitter, sequence);
  const others = scope === "sequence" ? alsoIn(values, reach, sequence) : [];
  return (
    <section aria-label="Change all at once" className="flex flex-col gap-2 rounded-sm border border-line bg-bg-1 p-3">
      <div className="flex flex-wrap items-center gap-2 text-xs text-text-1">
        <h3 className="text-sm font-semibold text-text-0">Change all at once</h3>
        <select aria-label="What is changed" className="h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-xs text-text-0 focus:border-gold/70 focus:outline-none" value={scope} onChange={(e) => setScope(e.target.value as Scope)}>
          <option value="emitter">This emitter</option>
          {sequence >= 0 && <option value="sequence">This sequence</option>}
          <option value="all">The whole effect</option>
        </select>
        <span className="text-text-3">
          {reach.length} emitter{reach.length === 1 ? "" : "s"}
        </span>
      </div>
      <div className="grid grid-cols-[repeat(auto-fit,minmax(270px,1fr))] gap-x-6 gap-y-1.5">
        {CHANGES.map(({ change, label, unit }) => (
          <div key={change} className="flex items-center gap-2 text-xs text-text-1">
            <span className="flex-1">{label}</span>
            <NumberBox label={label} value={by[change]} className="w-16" onValue={(n) => setBy({ ...by, [change]: n })} />
            <span className="w-12 text-2xs text-text-3">{unit}</span>
            <Button disabled={!reach.length || !works(change, by[change])} aria-label={`${label} ${by[change]}: change`} onClick={() => onChange(changedAll(values, change, by[change], scope, emitter, sequence))}>
              Change
            </Button>
          </div>
        ))}
      </div>
      {others.length > 0 && <p className="text-2xs text-warn">Some of these emitters are also in sequence {others.join(", ")}: they change there too.</p>}
    </section>
  );
}
