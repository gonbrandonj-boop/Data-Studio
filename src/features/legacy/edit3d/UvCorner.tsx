// One corner of a face in the UV view, chosen by a click on it: its UV shown and set by numbers. It moves alone or
// with the corners that share its point and UV, as "Keep joined" says; no point of the model moves either way.

import { useEffect, useState } from "react";
import { Button } from "../../../components/ui/primitives";
import { uvCornerAsked, type Asked } from "./ops";
import { cornerIndex, matesOf } from "./uv";
import type { SourceMesh } from "./wire";

const BOX = "h-7 w-full min-w-0 rounded-sm border border-line bg-bg-1 px-1.5 text-xs text-text-0";

/** A UV number as it is shown: short, and still the number the file holds. */
const shown = (n: number) => String(Number(n.toFixed(6)));

export function UvCorner({ mesh, corner, sticky, idle, ask, clear }: { mesh: SourceMesh; corner: [number, number]; sticky: boolean; idle: boolean; ask: (asked: Asked) => void; clear: () => void }) {
  const at = cornerIndex(mesh, corner);
  const [u, v] = at === null ? [NaN, NaN] : [mesh.cornerUv[at * 2]!, mesh.cornerUv[at * 2 + 1]!];
  const [typed, setTyped] = useState<[string, string]>(["", ""]);
  // Another corner, or this one moved: the boxes show what it has now.
  useEffect(() => setTyped(["", ""]), [corner[0], corner[1], u, v]);
  if (at === null) return null;
  const mates = matesOf(mesh, at).length;
  const joined = !mates
    ? "No other corner shares its point and UV."
    : sticky
      ? `${mates} other ${mates === 1 ? "corner shares" : "corners share"} its point and UV and ${mates === 1 ? "goes" : "go"} with it: the picture stays whole there.`
      : `${mates} other ${mates === 1 ? "corner shares" : "corners share"} its point and UV and ${mates === 1 ? "stays" : "stay"} where ${mates === 1 ? "it is" : "they are"}: the picture is cut there. The model's shape does not change.`;
  return (
    <form role="group" aria-label="The chosen UV corner" className="mt-1.5 rounded-sm border border-line-strong bg-bg-2 px-2 py-1.5" onSubmit={(e) => (e.preventDefault(), ask(uvCornerAsked(mesh, corner, typed, sticky)))}>
      <div className="flex items-center justify-between gap-2">
        <span role="status" className="text-text-1">Corner {corner[1] + 1} of face {corner[0]}: U {shown(u)}, V {shown(v)}</span>
        <Button type="button" tone="ghost" onClick={clear} title="Back to moving whole faces">Let go</Button>
      </div>
      <div className="mt-1 grid grid-cols-[1fr_1fr_auto] items-center gap-1.5">
        <input aria-label="Corner U" placeholder={`U ${shown(u)}`} inputMode="decimal" className={BOX} value={typed[0]} onChange={(e) => setTyped([e.target.value, typed[1]])} />
        <input aria-label="Corner V" placeholder={`V ${shown(v)}`} inputMode="decimal" className={BOX} value={typed[1]} onChange={(e) => setTyped([typed[0], e.target.value])} />
        <Button type="submit" disabled={!idle} title="Gives the corner exactly this UV; an empty box keeps that number">Set</Button>
      </div>
      <p className="mt-1 text-2xs text-text-3">{joined} Drag the corner in the UV view to move it by hand.</p>
    </form>
  );
}
