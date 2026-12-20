// The slope view (slope.ts): the ground coloured by how steep it is, red from an angle the user sets, with how much of
// the field is that steep and its steepest places to fly to.
import { useMemo } from "react";
import { formatCount } from "../../../lib/format";
import { useKept } from "../../../lib/useKept";
import { drawSheet } from "../walls/overlay";
import { SLOPE_FROM, slopeFacts, slopePixels, slopesOf } from "./slope";
import { flyTo, useDrawn, type ProofProps } from "./shared";

export default function SlopePanel(p: ProofProps) {
  const [kept, setFrom] = useKept<number>("server-maps:slope-from", SLOPE_FROM);
  const from = Number.isFinite(kept) ? Math.min(89, Math.max(1, kept)) : SLOPE_FROM;
  const { floor, view, doc } = p;
  // The ground is read again when the client's map changes under the window (a terrain edit, an undo).
  const slopes = useMemo(() => (floor?.field ? slopesOf(view.size, (x, z) => floor.floor(x, z, Infinity)) : null), [floor, view.size, doc]);
  const facts = useMemo(() => (slopes ? slopeFacts(slopes, from) : null), [slopes, from]);
  useDrawn(p.handle, useMemo(() => (floor && slopes ? () => drawSheet(view.size, slopes.cells, slopePixels(slopes, from), floor) : null), [floor, slopes, from, view.size]));
  if (!floor) return <p role="status" className="text-2xs text-text-2">Drawn once the ground is read.</p>;
  if (!slopes || !facts) return <p role="status" className="text-2xs text-text-2">This map has no field ground: a dungeon's floors, slopes and walls are drawn by World, Dungeon floors, Collision picture.</p>;
  const share = facts.ground ? (facts.steep / facts.ground) * 100 : 0;
  return (
    <div className="flex flex-col gap-1.5">
      <label className="flex flex-wrap items-center gap-1.5">
        Red from
        <input type="number" min={1} max={89} step={1} value={from} aria-label="Red from this many degrees" onChange={(e) => setFrom(Math.min(89, Math.max(1, Number(e.target.value) || SLOPE_FROM)))} className="h-6 w-14 rounded-sm border border-line bg-bg-1 px-1 tabular" />
        degrees from level
      </label>
      <div aria-label="Legend" className="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-2xs">
        <span><span className="mr-1 inline-block size-2.5 rounded-xs bg-[rgb(250,220,60)] align-middle" />from {formatCount(Math.round(from / 2))}°</span>
        <span><span className="mr-1 inline-block size-2.5 rounded-xs bg-[rgb(250,110,60)] align-middle" />towards {formatCount(from)}°</span>
        <span><span className="mr-1 inline-block size-2.5 rounded-xs bg-[rgb(235,40,40)] align-middle" />{formatCount(from)}° and steeper</span>
      </div>
      <p className="text-2xs" role="status">
        {facts.steep ? `${share < 0.1 ? "Less than 0.1" : share.toFixed(1)}% of the ground is ${formatCount(from)}° or steeper; the steepest is ${facts.most.toFixed(1)}°.` : `Nothing is ${formatCount(from)}° or steeper; the steepest is ${Math.max(0, facts.most).toFixed(1)}°.`}
      </p>
      <p className="text-2xs text-text-2">
        The angle is yours: the studio does not know the steepest ground the game lets a character walk. A texel is {slopes.step.toFixed(slopes.step % 1 ? 1 : 0)} x {slopes.step.toFixed(slopes.step % 1 ? 1 : 0)} of the game's units and shows the steepest ground in it.
      </p>
      {facts.steepest.length > 0 && (
        <ul aria-label="The steepest places" className="max-h-36 overflow-y-auto">
          {facts.steepest.map((s) => (
            <li key={`${s.x},${s.z}`}>
              <button type="button" className="w-full rounded-sm px-1 text-left hover:bg-bg-3" onClick={() => flyTo(p, s.x, s.z, 24)}>
                {s.degrees.toFixed(1)}° at {formatCount(Math.round(s.x))}, {formatCount(Math.round(s.z))}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
