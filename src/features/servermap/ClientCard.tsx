// The card of the client place chosen on a server map's page: its kind, its row, its name and its values. A place that
// moves here has its position and its yaw as numbers to type: each kept value is one move or turn, one Undo, worked out
// on the row when its turn comes after the edits before it. A place the client turns has its pitch and its roll too,
// and, when the client can make no rotation of its stored forward and up, the words why and a Repair button (one edit,
// undone like any other; nothing is repaired unasked). Dragging and the keys are the handles'. Lazy: the page loads it
// with the first place chosen.

import { lazy, memo, Suspense, useState } from "react";
import { LocateFixed, RotateCcw, Wrench, X } from "lucide-react";
import { Button, cx, IconButton, KeyValue, TextInput } from "../../components/ui/primitives";
import { typedChange, type Change, type Place, type TypedField } from "../legacy/move3d";
import { countRender } from "../../lib/devRenders";
import { TypedNumber as Typed } from "./TypedNumber";
import { changeBack, differs, type ManyField } from "./tools/manyValues";
import { fmt, yawDegrees } from "../world/mapModel";
import { angleSpin, basisWhy, eulerOf, repaired, type Facing } from "../legacy/turn3d";
import type { ClientCardData } from "./clientKinds";
import { PlaceInspect, type PlaceInspectProps } from "./InspectSections";
import type { PlacedEffectProps } from "./effects/PlacedEffect";

const PlacedEffect = lazy(() => import("./effects/PlacedEffect"));

/** The editor's own name and folder of the place (useOutline): kept in the studio's folder, not in the game's files. */
export interface OwnProps {
  /** What it is the label and the folder of: another thing chosen starts its label's field anew. */
  of: string;
  ready: boolean;
  label: string;
  folder: number | null;
  folders: readonly { id: number; name: string }[];
  /** null when it was kept, else why not. */
  setLabel: (text: string) => string | null;
  setFolder: (id: number | null) => void;
}

/** The label the editor gave the place: Enter or leaving the field keeps it, Escape does not; a refused one stays, with why. */
function OwnLabel({ own }: { own: OwnProps }) {
  const [text, setText] = useState<string | null>(null), [why, setWhy] = useState<string | null>(null);
  const done = () => {
    if (text === null) return;
    const refused = text.trim() === own.label ? null : own.setLabel(text);
    setWhy(refused);
    if (!refused) setText(null);
  };
  return (
    <TextInput
      aria-label="Your label for it" placeholder="none" disabled={!own.ready} value={text ?? own.label} aria-invalid={!!why} title={why ?? "Your own name for this place, shown in the list. Kept by the editor: the game's files are not changed"}
      className={cx("h-6! min-w-0 flex-1 px-1! text-xs!", why && "border-err! focus:border-err!")}
      onChange={(e) => (setText(e.target.value), setWhy(null))} onBlur={done}
      onKeyDown={(e) => {
        if (e.key === "Enter") done();
        else if (e.key === "Escape") (setText(null), setWhy(null));
        else return;
        e.preventDefault();
        e.stopPropagation();
      }}
    />
  );
}

/** The editor's own label and folder of what is chosen, one or many (`mixed`: they are in different folders). */
export function OwnFields({ own, mixed = false, many = false }: { own: OwnProps; mixed?: boolean; many?: boolean }) {
  return (
    <div className="mt-2 flex flex-col gap-1 border-t border-line pt-2" role="group" aria-label="The editor's own">
      {!many && (
        <label className="flex items-center gap-2 text-2xs text-text-2">
          <span className="w-12 shrink-0">Label</span>
          <OwnLabel key={own.of} own={own} />
        </label>
      )}
      <label className="flex items-center gap-2 text-2xs text-text-2">
        <span className="w-12 shrink-0">Folder</span>
        <select
          aria-label="Its folder in the list" disabled={!own.ready} value={mixed ? "mixed" : (own.folder ?? "")}
          onChange={(e) => e.target.value !== "mixed" && own.setFolder(e.target.value === "" ? null : Number(e.target.value))}
          title="A folder of the list of everything placed. Kept by the editor: the game's files are not changed"
          className="h-6 min-w-0 flex-1 rounded-sm border border-line-strong bg-bg-2 px-1 text-xs text-text-0 focus:border-gold/70 focus:outline-none"
        >
          {mixed && <option value="mixed">mixed</option>}
          <option value="">none</option>
          {own.folders.map((f) => <option key={f.id} value={f.id}>{f.name}</option>)}
        </select>
      </label>
      {own.ready && own.folders.length === 0 && <p className="text-2xs text-text-3">No folders yet: the list of everything placed makes one (the folder button).</p>}
    </div>
  );
}

function ClientCard({ card, place, saved, whyNotSaved, asset, own, onMove, onLook, onClose, inspect, effect }: {
  card: ClientCardData;
  /** The place as it is now, when its numbers can be typed; null for one that does not move here. */
  place: Place | null;
  /** The place as the file holds it, as it was read: what a field's small arrow puts back. null where that is not
   *  known by the row's number (`whyNotSaved`), or the place does not move here. */
  saved: Place | null;
  whyNotSaved: string | null;
  /** Its file in the client: its path, the number it is named by, whether the client has it (inspect.ts `assetLines`). */
  asset: { lines: [string, string][]; lacks: boolean } | null;
  own: OwnProps | null;
  onMove: (change: (was: Place) => Change | null) => Promise<boolean>;
  onLook: () => void;
  onClose: () => void;
  /** What its Materials and References are read from (InspectSections); null without the client's file. */
  inspect?: PlaceInspectProps | null;
  /** What a placed effect plays, and the sequence picked for it (effects/PlacedEffect); null for any other place. */
  effect?: PlacedEffectProps | null;
}) {
  const title = `${card.kind}, row ${card.row}`;
  // The fields say the position and the yaw of a place that is typed (mapModel `placementValues`, and an NPC's row).
  const values = place ? card.values.filter(([label]) => label !== "Position" && label !== "Yaw") : card.values;
  countRender("details");
  // The file's path and its number are said with its lines: not twice.
  const said = new Set(asset?.lines.length ? ["Name index", "Folder"] : []);
  const rows: [string, string][] = [["Placement type", card.kind], ["Row", String(card.row)], ["Asset name", card.name], ...(asset?.lines ?? []), ...values.filter(([label]) => !said.has(label))];
  /** A field put back to what the file holds: one edit. */
  const back = (field: ManyField) => (differs(place, field, saved) ? () => void onMove((was) => {
    const c = changeBack({ spot: was.position, place: was, name: "", kind: "" }, field, saved);
    return c.dx || c.dy || c.dz || c.facing ? c : null;
  }) : null);
  const turnedBack = back("yaw");
  const keep = (field: TypedField) => (text: string) => onMove((was) => typedChange(was, field, text));
  // Pitch (its nose up) and roll (about its own forward), in degrees, of a place whose rotation the client can make.
  const facing = place?.forward && place.up ? (place as Place & Facing) : null, angles = facing && eulerOf(facing), broken = facing && basisWhy(facing);
  const still = { dx: 0, dy: 0, dz: 0, turn: 0 };
  const keepAngle = (which: "pitch" | "roll") => (text: string) =>
    onMove((was) => {
      const to = text.trim() === "" ? NaN : Number(text), now = was.forward && was.up ? eulerOf(was as Facing) : null;
      const spin = now && Number.isFinite(to) ? angleSpin(was as Facing, which, to - now[which]) : null;
      return spin?.angle ? { ...still, spin } : null;
    });
  const repair = () => void onMove((was) => (was.forward && was.up && basisWhy(was as Facing) ? { ...still, facing: repaired(was as Facing) } : null));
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
          {(["x", "y", "z"] as const).map((k) => <Typed key={of + k} label={k.toUpperCase()} value={fmt(place.position[k])} keep={keep(k)} reset={back(k)} />)}
          {place.forward && <Typed key={of + "yaw"} label="Yaw °" value={fmt(yawDegrees(place.forward), 2)} keep={keep("yaw")} />}
        </div>
      )}
      {angles && (
        <div className="mt-1.5 flex gap-1.5" role="group" aria-label="Type its pitch and roll">
          <Typed key={of + "pitch"} label="Pitch °" value={fmt(angles.pitch, 2)} keep={keepAngle("pitch")} />
          <Typed key={of + "roll"} label="Roll °" value={fmt(angles.roll, 2)} keep={keepAngle("roll")} />
        </div>
      )}
      {turnedBack && (
        <Button className="mt-1.5" icon={RotateCcw} onClick={turnedBack} title="Writes the forward and the up the file holds for this row again: one edit, undone like any other">Put the saved rotation back</Button>
      )}
      {place && whyNotSaved && <p className="mt-1.5 text-2xs text-text-3" role="note">{whyNotSaved}</p>}
      {asset?.lacks && <p className="mt-1.5 rounded-sm border border-warn/50 bg-warn/10 p-2 text-2xs text-text-0" role="note">Its file is not in the client: the game has nothing to draw or play for this row. The row is kept as it is.</p>}
      {broken && (
        <div className="mt-2 rounded-sm border border-warn/50 bg-warn/10 p-2" role="group" aria-label="Its rotation">
          <p className="text-2xs text-text-0">The client can make no rotation of this row: {broken}. It is kept as it is until you repair it.</p>
          <Button className="mt-1.5" icon={Wrench} onClick={repair} title="Writes a forward and an up the client can use: the forward it has when that has a direction (else along z), and up straight up. One edit: Undo puts the stored values back">Repair rotation</Button>
        </div>
      )}
      <div className="mt-2 flex items-center justify-between gap-2">
        <p className="text-2xs text-text-2">Drag the handles or use the arrows (Shift: 10). End puts it on the ground; Ctrl snaps.</p>
        <Button icon={LocateFixed} onClick={onLook}>Look at it</Button>
      </div>
      {effect && (
        <Suspense fallback={null}>
          <PlacedEffect key={effect.row} {...effect} />
        </Suspense>
      )}
      {own && <OwnFields own={own} />}
      {inspect && <PlaceInspect {...inspect} />}
    </section>
  );
}

export default memo(ClientCard);
