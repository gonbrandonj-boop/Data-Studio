// Heat maps on the ground (heat.ts): monsters, their level, exp and drops an hour, with a legend; exp and drops can be
// narrowed to the monsters near a player's level, a band the user sets.
import { useMemo, useState } from "react";
import { formatCount } from "../../../lib/format";
import { useKept } from "../../../lib/useKept";
import { cx } from "../../../components/ui/primitives";
import { drawSheet } from "../walls/overlay";
import { HEAT_WORDS, heatNumber, heatPixels, ramp, type HeatKind } from "./heat";
import { useDrawn, type ProofProps } from "./shared";

const KINDS: HeatKind[] = ["density", "level", "exp", "drops"];
const rgb = (t: number) => `rgb(${ramp(t).join(",")})`;

export default function HeatPanel(p: ProofProps) {
  const [kind, setKind] = useKept<HeatKind>("server-maps:heat", "density");
  const [banded, setBanded] = useState(false);
  const [level, setLevel] = useState(30), [within, setWithin] = useState(5);
  const band = useMemo(() => (banded && (kind === "exp" || kind === "drops") ? { level, within } : null), [banded, kind, level, within]);
  const { floor, view, values } = p;
  const heat = useMemo(() => heatPixels(kind, view.size, view.areas, values, band), [kind, view, values, band]);
  useDrawn(p.handle, useMemo(() => (floor ? () => drawSheet(view.size, heat.cells, heat.pixels, floor) : null), [floor, heat, view.size]));
  const words = HEAT_WORDS[kind], needsTables = kind !== "density" && !values;
  return (
    <div className="flex flex-col gap-1.5">
      <div role="radiogroup" aria-label="Heat of" className="flex flex-wrap gap-1">
        {KINDS.map((k) => (
          <button key={k} type="button" role="radio" aria-checked={kind === k} onClick={() => setKind(k)} className={cx("h-7 rounded-sm px-2 hover:bg-bg-3", kind === k && "bg-gold/15 text-text-0")}>
            {HEAT_WORDS[k].name}
          </button>
        ))}
      </div>
      {(kind === "exp" || kind === "drops") && (
        <div className="flex flex-wrap items-center gap-2 text-2xs">
          <label className="flex items-center gap-1">
            <input type="checkbox" checked={banded} onChange={(e) => setBanded(e.target.checked)} />
            Only monsters near player level
          </label>
          <input type="number" min={1} max={999} value={level} disabled={!banded} onChange={(e) => setLevel(Math.max(1, Number(e.target.value) || 1))} aria-label="Player level" className="h-6 w-14 rounded-sm border border-line bg-bg-1 px-1 tabular" />
          give or take
          <input type="number" min={0} max={99} value={within} disabled={!banded} onChange={(e) => setWithin(Math.max(0, Number(e.target.value) || 0))} aria-label="Levels either side" className="h-6 w-12 rounded-sm border border-line bg-bg-1 px-1 tabular" />
          levels
        </div>
      )}
      <div aria-label="Legend" className="flex flex-col gap-0.5">
        <div className="h-2.5 w-full rounded-xs" style={{ background: `linear-gradient(to right, ${rgb(0)}, ${rgb(1 / 3)}, ${rgb(2 / 3)}, ${rgb(1)})` }} />
        <div className="flex justify-between text-2xs tabular">
          <span>{heatNumber(heat.low)}</span>
          <span className="text-text-2">{words.unit}</span>
          <span>{heatNumber(heat.high)}</span>
        </div>
        <p className="flex items-center gap-1 text-2xs text-text-2">
          <span className="inline-block size-2.5 rounded-xs bg-[rgb(150,150,150)]" /> Unknown: {formatCount(heat.unknown)} of {formatCount(heat.areas)} areas
        </p>
      </div>
      <p className="text-2xs text-text-2">{words.how}</p>
      {needsTables && <p role="note" className="text-2xs text-warn">The values are not read yet, or no table gives them: every area is unknown.</p>}
      {!floor && <p role="status" className="text-2xs text-text-2">Drawn once the ground is read.</p>}
    </div>
  );
}
