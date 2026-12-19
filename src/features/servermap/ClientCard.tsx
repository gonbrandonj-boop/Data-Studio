// The card of the client place chosen on a server map's page: its kind, its row, its name and its values. A place that
// moves here has its position and its yaw as numbers to type: each kept value is one move or turn, one Undo, worked out
// on the row when its turn comes after the edits before it. Dragging and the keys are the handles'. Lazy: the page
// loads it with the first place chosen.

import { useState } from "react";
import { LocateFixed, X } from "lucide-react";
import { Button, cx, IconButton, KeyValue, TextInput } from "../../components/ui/primitives";
import { typedChange, type Change, type Place, type TypedField } from "../legacy/move3d";
import { fmt, yawDegrees } from "../world/mapModel";
import type { ClientCardData } from "./clientKinds";
import { PlaceInspect, type PlaceInspectProps } from "./InspectSections";

const NOT_A_NUMBER = "Not a number: nothing was changed. Escape puts the value back";

/** One number of the place. Enter or leaving the field keeps what was typed; Escape does not. What is typed stays in
 *  the field until it is kept or Escape is pressed: a text that is no number the file can hold stays, marked, to be
 *  put right, and a value the map refused comes back to its field. */
function Typed({ label, value, keep }: { label: string; value: string; keep: (text: string) => Promise<boolean> }) {
  const [text, setText] = useState<string | null>(null);
  const bad = text !== null && (text.trim() === "" || !Number.isFinite(Math.fround(Number(text))));
  const done = () => {
    if (text === null || bad) return;
    // The number shown, typed again in any form, is no edit: the field shows a rounded value.
    if (Number(text) !== Number(value)) void keep(text).then((kept) => kept || setText((now) => now ?? text));
    setText(null);
  };
  return (
    <label className="flex min-w-0 flex-1 flex-col gap-0.5">
      <span className="text-2xs text-text-2">{label}</span>
      <TextInput
        className={cx("w-full min-w-0 px-1! font-mono text-xs!", bad && "border-err! focus:border-err!")}
        inputMode="decimal"
        value={text ?? value}
        aria-invalid={bad}
        title={bad ? NOT_A_NUMBER : undefined}
        onChange={(e) => setText(e.target.value)}
        onBlur={done}
        onKeyDown={(e) => {
          if (e.key === "Enter") done();
          else if (e.key === "Escape") setText(null);
          else return;
          e.preventDefault();
          e.stopPropagation();
        }}
      />
    </label>
  );
}

export default function ClientCard({ card, place, onMove, onLook, onClose, inspect }: {
  card: ClientCardData;
  /** The place as it is now, when its numbers can be typed; null for one that does not move here. */
  place: Place | null;
  onMove: (change: (was: Place) => Change | null) => Promise<boolean>;
  onLook: () => void;
  onClose: () => void;
  /** What its Materials and References are read from (InspectSections); null without the client's file. */
  inspect?: PlaceInspectProps | null;
}) {
  const title = `${card.kind}, row ${card.row}`;
  // The fields say the position and the yaw of a place that is typed (mapModel `placementValues`, and an NPC's row).
  const values = place ? card.values.filter(([label]) => label !== "Position" && label !== "Yaw") : card.values;
  const rows: [string, string][] = [["Kind", card.kind], ["Row", String(card.row)], ["Name", card.name], ...values];
  const keep = (field: TypedField) => (text: string) => onMove((was) => typedChange(was, field, text));
  // A field's typed text is its place's: another place chosen starts its fields anew.
  const of = `${card.kind}:${card.row}:`;
  return (
    <section aria-label={`Client's place: ${title}`} className="p-3" data-selectable>
      <header className="mb-2 flex items-center justify-between gap-2">
        <h3 className="truncate text-sm font-semibold text-text-0" title={`${title}: ${card.name}`}>{card.name}</h3>
        <IconButton icon={X} label="Close" onClick={onClose} />
      </header>
      <KeyValue rows={rows} />
      {place && (
        <div className="mt-2 flex gap-1.5" role="group" aria-label="Type its position and yaw">
          {(["x", "y", "z"] as const).map((k) => <Typed key={of + k} label={k.toUpperCase()} value={fmt(place.position[k])} keep={keep(k)} />)}
          {place.forward && <Typed key={of + "yaw"} label="Yaw °" value={fmt(yawDegrees(place.forward), 2)} keep={keep("yaw")} />}
        </div>
      )}
      <div className="mt-2 flex items-center justify-between gap-2">
        <p className="text-2xs text-text-2">Drag the handles or use the arrows (Shift: 10). End puts it on the ground; Ctrl snaps.</p>
        <Button icon={LocateFixed} onClick={onLook}>Look at it</Button>
      </div>
      {inspect && <PlaceInspect {...inspect} />}
    </section>
  );
}
