// The Details panel's card of many things chosen at once on a map's 3D page (tools/manyValues.ts decides what it
// says). A value all of them share is shown; one they differ in is "mixed". A number typed for x, y or z gives each
// its own place that number; one typed for the yaw, the pitch or the roll turns each client place that the client
// turns, where it stands; all of it is one Undo of each half. Where a value is not the one the client's file holds, a
// small arrow puts the saved one back for all. The folder is the editor's own (useOutline). Lazy: the page loads it
// when more than one thing is chosen.

import { memo } from "react";
import { X } from "lucide-react";
import { IconButton, KeyValue } from "../../components/ui/primitives";
import { formatCount } from "../../lib/format";
import { countRender } from "../../lib/devRenders";
import { fmt } from "../world/mapModel";
import { OwnFields, type OwnProps } from "./ClientCard";
import { TypedNumber } from "./TypedNumber";
import type { ManyField, ManyValues, Shared } from "./tools/manyValues";

const WORDS: Record<ManyField, string> = { x: "X", y: "Y", z: "Z", yaw: "Yaw °", pitch: "Pitch °", roll: "Roll °" };
const shown = (v: Shared<number>, digits?: number) => (v.is === "same" ? fmt(v.value, digits) : "");

function ManyCard({ of, values, set, reset, own, mixedFolder, onClose }: {
  /** A word for exactly these things: with others chosen, each field starts anew (nothing typed for these goes to those). */
  of: string;
  values: ManyValues;
  /** `field` of everything chosen set to the number typed. Whether it was written. */
  set: (field: ManyField, text: string) => Promise<boolean>;
  /** Puts the saved value of `field` back for all; null where none of them differs from its file. */
  reset: (field: ManyField) => (() => void) | null;
  own: OwnProps | null;
  mixedFolder: boolean;
  onClose: () => void;
}) {
  countRender("details");
  const { fields, name } = values, kinds = values.kinds.map(([k, n]) => `${formatCount(n)} ${k}`).join(", ");
  const rows: [string, string][] = [
    ["Placement type", values.kinds.length === 1 ? values.kinds[0]![0] : `mixed: ${kinds}`],
    ["Asset name", name.is === "same" ? name.value || "(no name)" : name.is === "mixed" ? `mixed: ${formatCount(name.different ?? 0)} different` : "none"],
  ];
  const turning = (["yaw", "pitch", "roll"] as const).filter((f) => fields[f].is !== "none"), turnBack = reset("yaw");
  return (
    <section aria-label={`${formatCount(values.count)} things chosen`} className="p-3" data-selectable>
      <header className="mb-2 flex items-center justify-between gap-2">
        <h3 className="truncate text-sm font-semibold text-text-0" title={kinds}>{formatCount(values.count)} things chosen</h3>
        <IconButton icon={X} label="Let them go" onClick={onClose} />
      </header>
      <KeyValue rows={rows} />
      <div className="mt-2 flex gap-1.5" role="group" aria-label="Type a position for all of them">
        {(["x", "y", "z"] as const).map((f) => (
          <TypedNumber key={`${of}:${f}`} label={WORDS[f]} value={shown(fields[f])} mixed={fields[f].is === "mixed"} keep={(text) => set(f, text)} reset={reset(f)} resetWords={`Put the saved ${WORDS[f]} of each back`} />
        ))}
      </div>
      {turning.length > 0 && (
        <div className="mt-1.5 flex gap-1.5" role="group" aria-label="Type a rotation for all that turn">
          {turning.map((f) => (
            <TypedNumber key={`${of}:${f}`} label={WORDS[f]} value={shown(fields[f], 2)} mixed={fields[f].is === "mixed"} keep={(text) => set(f, text)} reset={f === "yaw" ? turnBack : null} resetWords="Put the saved rotation of each back" />
          ))}
        </div>
      )}
      <p className="mt-2 text-2xs text-text-2">A number typed is given to every one of them: one Undo. A row of the server's map moves in whole steps over the ground and is not turned here.</p>
      {own && <OwnFields own={own} mixed={mixedFolder} many />}
    </section>
  );
}

export default memo(ManyCard);
