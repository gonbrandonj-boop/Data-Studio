// The load overlay (load.ts): monsters, placed models or effects per cell, or the triangles its placed models cost to
// draw; the busiest 5% of the map's cells in red, and the busiest listed to fly to.
import { useMemo, useState } from "react";
import { formatCount } from "../../../lib/format";
import { useKept } from "../../../lib/useKept";
import { cx } from "../../../components/ui/primitives";
import { drawSheet } from "../walls/overlay";
import { heatNumber } from "./heat";
import { BUSIEST, clientPoints, costOf, LOAD_NAMES, loadOf, loadPixels, type Cost, type LoadKind } from "./load";
import { flyTo, useDrawn, type ProofProps } from "./shared";

const KINDS: LoadKind[] = ["monsters", "models", "effects", "cost"];

export default function LoadPanel(p: ProofProps) {
  const [kind, setKind] = useKept<LoadKind>("server-maps:load", "monsters");
  const { floor, view, doc, placed } = p;
  // The models are read behind the map: what is drawn now is counted when the map changes, and when asked again.
  const [again, setAgain] = useState(0);
  const load = useMemo(
    () => (kind === "monsters" ? loadOf(view.size, [], view.areas) : kind === "cost" ? costOf(view.size, placed?.() ?? []) : loadOf(view.size, clientPoints(doc, kind))),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [kind, view, doc, placed, again],
  );
  const cost = kind === "cost" ? (load as Cost) : null;
  useDrawn(p.handle, useMemo(() => (floor ? () => drawSheet(view.size, load.cells, loadPixels(load), floor) : null), [floor, load, view.size]));
  const side = Math.round(load.step), none = !Number.isFinite(load.limit);
  return (
    <div className="flex flex-col gap-1.5">
      <div role="radiogroup" aria-label="Load of" className="flex flex-wrap gap-1">
        {KINDS.map((k) => (
          <button key={k} type="button" role="radio" aria-checked={kind === k} disabled={k !== "monsters" && !doc} title={k !== "monsters" && !doc ? "The client's map is not open" : k === "cost" ? "The triangles of the placed models a cell draws" : undefined} onClick={() => setKind(k)} className={cx("h-7 rounded-sm px-2 hover:bg-bg-3 disabled:opacity-40", kind === k && "bg-gold/15 text-text-0")}>
            {LOAD_NAMES[k]}
          </button>
        ))}
      </div>
      <p className="text-2xs" role="status">
        {none ? (cost ? "No placed model is drawn yet." : `No ${LOAD_NAMES[kind].toLowerCase()} stand on this map.`) : (
          <>
            <span className="mr-1 inline-block size-2.5 rounded-xs bg-[rgb(235,40,40)] align-middle" />
            The busiest {BUSIEST * 100}% of the cells that hold any: {cost ? `${formatCount(Math.round(load.limit))} triangles` : heatNumber(load.limit)} or more in {side} x {side} steps.
          </>
        )}
      </p>
      {cost ? (
        <>
          <p className="text-2xs" role="note">
            Counted: {formatCount(cost.triangles)} triangles of the {formatCount(cost.rows)} placed rows drawn now, of {formatCount(cost.files)} different files. A file is one batch for the graphics card however many rows place it.
          </p>
          <p className="text-2xs text-text-2">
            It is what the picture draws, not a frame time measured: the ground, water, effects and monsters are not counted, nor a model that is hidden or not read yet. The limit comes from this map's own cells, not from the game's engine.
          </p>
          <button type="button" className="self-start rounded-sm border border-line px-2 py-0.5 hover:bg-bg-3" onClick={() => setAgain((n) => n + 1)} title="Count what the picture draws now: models go on being read after the map opens">
            Count again
          </button>
        </>
      ) : (
        <p className="text-2xs text-text-2">The limit comes from this map's own cells, not from the game's engine. Ground triangles are not counted: a field's ground is the same grid in every cell.</p>
      )}
      {load.busiest.length > 0 && (
        <ul aria-label="The busiest cells" className="max-h-36 overflow-y-auto">
          {load.busiest.map((b) => (
            <li key={`${b.x},${b.z}`}>
              <button type="button" className="w-full rounded-sm px-1 text-left hover:bg-bg-3" onClick={() => flyTo(p, b.x, b.z, side * 2)}>
                {cost ? `${formatCount(Math.round(b.count))} triangles, ${formatCount(b.rows ?? 0)} rows of ${formatCount(b.files ?? 0)} files` : heatNumber(b.count)} at {formatCount(Math.round(b.x))}, {formatCount(Math.round(b.z))}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
