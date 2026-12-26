// What is added to a scene and what the active object is: its place, pivot and origin in numbers, the mesh it
// shows and who shares it, the picture it wears, and the steps that copy, group, join and remove. What is typed
// is the tab's to keep; a button builds the step (sceneRules.ts) and asks the studio for it.

import type { Dispatch, ReactNode, SetStateAction } from "react";
import type { Axes, SceneObject, SceneOp, SceneRef } from "../../../lib/legacy/sceneApi";
import { shown, useModelKeys } from "../../../lib/modelKeys";
import { Button, cx } from "../../../components/ui/primitives";
import { BOX, Chip } from "../edit3d/EditorAside";
import { budget } from "../edit3d/ops";
import { CURVE_START } from "./stackRules";
import { PRIM_BOXES, PRIM_START, numbersMade, numberTexts, placeAsked, pointAsked, primAsked, typeNumbers, type Asked, type NumberGroup, type PrimTexts, type Shape, type TypedNumbers } from "./sceneRules";

export const HEAD = "mb-1.5 text-xs font-semibold text-text-0";
export const SECTION = "border-b border-line px-3 py-2.5";
const AXES = ["X", "Y", "Z"] as const;
const SHAPES: { shape: Shape; label: string }[] = [{ shape: "box", label: "Box" }, { shape: "plane", label: "Plane" }, { shape: "cylinder", label: "Cylinder" }, { shape: "sphere", label: "Sphere" }];

export function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section aria-label={title} className={SECTION}>
      <h3 className={HEAD}>{title}</h3>
      {children}
    </section>
  );
}

/** A row of boxes, one a number. */
export function Boxes({ label, names, texts, set }: { label: string; names: readonly string[]; texts: string[]; set: (next: string[]) => void }) {
  return (
    <div role="group" aria-label={label} className={cx("grid gap-1.5", names.length === 1 ? "grid-cols-1" : names.length === 2 ? "grid-cols-2" : "grid-cols-3")}>
      {names.map((name, i) => (
        <input key={name} aria-label={`${label} ${name}`} title={name} placeholder={name} inputMode="decimal" className={BOX} value={texts[i] ?? ""} onChange={(e) => set(names.map((_, j) => (j === i ? e.target.value : (texts[j] ?? ""))))} />
      ))}
    </div>
  );
}

interface Props {
  objects: SceneObject[];
  refs: SceneRef[];
  selection: number[];
  axes: Axes;
  setAxes: (axes: Axes) => void;
  busy: boolean;
  /** Makes what was asked for a step, or says why it cannot be asked; whether it was made. */
  ask: (asked: Asked) => Promise<boolean>;
  editMesh: (object: number) => void;
  /** What is typed over the active object's numbers and not made a step yet. The tab keeps it. */
  typed: TypedNumbers | null;
  setTyped: Dispatch<SetStateAction<TypedNumbers | null>>;
  /** The active object's modifiers and curve (StackPanel.tsx), shown under what is selected. */
  stack: ReactNode;
}

/** The shape to add as its boxes have it, and whether it hangs on the active object. The tab keeps it. */
export interface Adding { texts: PrimTexts; under: boolean }
export const ADD_START: Adding = { texts: PRIM_START.box, under: false };

/** New objects: a shape with its sizes, an object that only holds others, or one of the game's mesh files. */
export function AddPanel({ selection, busy, ask, addFile, adding, setAdding }: Pick<Props, "selection" | "busy" | "ask"> & { addFile: () => void; adding: Adding; setAdding: (next: Adding) => void }) {
  const { texts, under } = adding;
  const setTexts = (next: PrimTexts) => setAdding({ ...adding, texts: next });
  const boxes = PRIM_BOXES[texts.shape];
  const active = selection[selection.length - 1] ?? null;
  const parent = under ? active : null;
  return (
    <Section title="Add">
      <div role="group" aria-label="Shape" className="mb-1.5 flex flex-wrap gap-1">
        {SHAPES.map((s) => (
          <Chip key={s.shape} on={texts.shape === s.shape} onClick={() => setTexts(PRIM_START[s.shape])}>{s.label}</Chip>
        ))}
      </div>
      <Boxes label="Size" names={boxes.size} texts={texts.size} set={(size) => setTexts({ ...texts, size })} />
      {boxes.counts.length > 0 && (
        <div className="mt-1.5">
          <Boxes label="Count" names={boxes.counts} texts={texts.counts} set={(counts) => setTexts({ ...texts, counts })} />
        </div>
      )}
      {texts.shape === "cylinder" && (
        <label className="mt-1.5 flex items-center gap-1.5">
          <input type="checkbox" checked={texts.ends} onChange={(e) => setTexts({ ...texts, ends: e.target.checked })} />
          Closed at both ends
        </label>
      )}
      <label className="mt-1.5 flex items-center gap-1.5" title="On: the new object hangs on the active one and moves with it. Off: it hangs on nothing.">
        <input type="checkbox" checked={under} disabled={active === null} onChange={(e) => setAdding({ ...adding, under: e.target.checked })} />
        Hang it on the active object
      </label>
      <div className="mt-2 flex flex-wrap justify-end gap-1.5">
        <Button type="button" tone="ghost" disabled={busy} onClick={addFile} title="One of the game's own mesh files from the disk: an item mesh (.3DO) or a character mesh (.3DC). The scene keeps a copy; the file is not changed.">Mesh file…</Button>
        <Button type="button" tone="ghost" disabled={busy} onClick={() => void ask({ op: { op: "curveAdd", curve: CURVE_START, name: null, parent } })} title="A line through points with a tube round it. It stays a curve, set in numbers, until it is turned into a mesh.">Curve</Button>
        <Button type="button" tone="ghost" disabled={busy} onClick={() => void ask({ op: { op: "addGroup", name: "Group", parent } })} title="An object without a mesh, to hang others on">Empty</Button>
        <Button type="button" tone="primary" disabled={busy} onClick={() => void ask(primAsked(texts, parent))}>Add the {texts.shape}</Button>
      </div>
    </Section>
  );
}

/** The active object in numbers, and what is done with what is selected. */
export function ObjectPanel({ objects, refs, selection, axes, setAxes, busy, ask, editMesh, typed, setTyped, stack }: Props) {
  const o = objects.find((x) => x.id === selection[selection.length - 1]) ?? null;
  const bound = useModelKeys();

  if (!o) {
    return (
      <Section title="Selected">
        <p className="text-text-2">Nothing is selected. Click an object in the view or in the list at the left.</p>
      </Section>
    );
  }
  const many = selection.length > 1;
  const size = o.mesh === null ? null : budget(o.vertices, o.triangles);
  const meshes = selection.filter((s) => objects.find((x) => x.id === s)?.mesh !== null && objects.find((x) => x.id === s)?.mesh !== undefined);
  const op = (made: SceneOp) => void ask({ op: made });
  // The boxes show the object as the scene has it, whenever that changes, except those typed in: they keep what was
  // typed until it is made, or another object is the active one.
  const texts = numberTexts(o, typed);
  const type = (group: NumberGroup) => (next: string[]) => setTyped((t) => typeNumbers(o, t, group, next));
  const make = (asked: Asked, groups: NumberGroup[]) => void ask(asked).then((ok) => ok && setTyped((t) => numbersMade(t, typed, groups)));
  return (
    <>
      <Section title={many ? `Selected: ${selection.length} objects` : "Selected"}>
        <p className="truncate font-semibold text-text-0" title={o.name}>{o.name}</p>
        <p className="mt-0.5 text-text-2">
          {o.curve ? `A curve of ${o.curve.points.length} points: a line with a tube round it, set in numbers below.` : o.mesh === null ? "It has no mesh: it holds other objects." : `${o.from}. ${size?.words}.`}
          {o.locked ? " Locked." : ""}
        </p>
        {o.linked.length > 0 && (
          <div className="mt-1.5 flex items-center justify-between gap-2 rounded-sm border border-line-strong bg-bg-2 px-2 py-1.5">
            <span className="text-text-1">Shares its mesh with {o.linked.length} other object{o.linked.length === 1 ? "" : "s"}. An edit of the mesh shows in all of them.</span>
            <Button type="button" disabled={busy} onClick={() => op({ op: "independent", objects: selection })} title="Gives each selected object a mesh of its own: an edit of it no longer shows in the others">Make independent</Button>
          </div>
        )}
        <div className="mt-2 flex flex-wrap gap-1.5">
          <Button type="button" tone="primary" disabled={busy || o.mesh === null || o.locked} onClick={() => editMesh(o.id)} title={o.curve ? "It is a curve: turn it into a mesh first, under Modifiers" : o.mesh === null ? "It has no mesh to edit" : o.locked ? "It is locked: unlock it first" : `Edit the points, edges and faces of its mesh (${shown(bound.editMesh)})`}>Edit mesh</Button>
          <Button type="button" disabled={busy} onClick={() => op({ op: "duplicate", objects: selection, linked: false })} title={`A copy with a mesh of its own (${shown(bound.duplicate)})`}>Duplicate</Button>
          <Button type="button" disabled={busy} onClick={() => op({ op: "duplicate", objects: selection, linked: true })} title={`A copy that shows the same mesh: an edit of the mesh shows in both (${shown(bound.duplicateLinked)})`}>Linked copy</Button>
          <Button type="button" disabled={busy} onClick={() => op({ op: "group", objects: selection, name: "Group" })} title={`Hangs what is selected on a new object without a mesh (${shown(bound.group)})`}>Group</Button>
          <Button type="button" disabled={busy || meshes.length < 2} onClick={() => op({ op: "merge", objects: meshes })} title={meshes.length < 2 ? "Select two or more objects with a mesh" : "Joins the selected meshes into the active object's, each where it stands. The others go."}>Join</Button>
          <Button type="button" tone="danger" disabled={busy} onClick={() => op({ op: "remove", objects: selection })} title={`Removes what is selected, with what hangs on it (${shown(bound.remove)}). Undo brings it back.`}>Remove</Button>
        </div>
      </Section>
      {stack}
      <Section title="Place">
        <div role="group" aria-label="Axes" className="mb-1.5 flex items-center gap-1">
          <span className="mr-1 text-text-2">Handles along</span>
          <Chip on={axes === "world"} title={`The scene's axes (${shown(bound.axes)} switches)`} onClick={() => setAxes("world")}>the scene's axes</Chip>
          <Chip on={axes === "local"} title={`The object's own axes, as it is turned (${shown(bound.axes)} switches)`} onClick={() => setAxes("local")}>its own</Chip>
        </div>
        <p className="mb-1 text-2xs text-text-2">Position, on what it hangs on</p>
        <Boxes label="Position" names={AXES} texts={texts.moved} set={type("moved")} />
        <p className="mt-1.5 mb-1 text-2xs text-text-2">Turn, in degrees about X, then Y, then Z</p>
        <Boxes label="Turn" names={AXES} texts={texts.degrees} set={type("degrees")} />
        <p className="mt-1.5 mb-1 text-2xs text-text-2">Scale</p>
        <Boxes label="Scale" names={AXES} texts={texts.scaled} set={type("scaled")} />
        <div className="mt-2 flex justify-end">
          <Button type="button" disabled={busy || o.locked} onClick={() => make(placeAsked(o, texts), ["moved", "degrees", "scaled"])} title={o.locked ? "It is locked: unlock it first" : "Puts the object exactly where the boxes say, as one step"}>Set the place</Button>
        </div>
      </Section>
      <Section title="Pivot and origin">
        <p className="mb-1 text-2xs text-text-2">Pivot: the point it turns and scales about, in its own numbers</p>
        <Boxes label="Pivot" names={AXES} texts={texts.pivot} set={type("pivot")} />
        <div className="mt-1.5 flex justify-end">
          <Button type="button" disabled={busy || o.locked} onClick={() => make(pointAsked(o, "pivot", texts.pivot), ["pivot"])} title="Moves the pivot. The object stays where it stands.">Set the pivot</Button>
        </div>
        <p className="mt-2 mb-1 text-2xs text-text-2">Origin: the point of its mesh that becomes the mesh's zero</p>
        <Boxes label="Origin" names={AXES} texts={texts.origin} set={type("origin")} />
        <div className="mt-1.5 flex justify-end">
          <Button type="button" disabled={busy || o.locked || o.mesh === null} onClick={() => make(pointAsked(o, "origin", texts.origin), ["origin"])} title="Moves the mesh's own zero to that point. Nothing moves in the scene: every object that shows the mesh stays where it stands.">Move the origin</Button>
        </div>
      </Section>
      <Section title="Picture">
        <select aria-label="The picture it is drawn with" className="h-7 w-full rounded-sm border border-line-strong bg-bg-2 px-1.5 text-xs text-text-0 outline-none focus:border-gold" disabled={busy || (o.mesh === null && !o.curve)} value={o.picture ?? ""} onChange={(e) => op({ op: "picture", objects: meshes.length ? meshes : [o.id], picture: e.target.value === "" ? null : Number(e.target.value) })}>
          <option value="">None</option>
          {refs.map((r) => (
            <option key={r.id} value={r.id}>{r.path}</option>
          ))}
        </select>
        {refs.length === 0 && <p className="mt-1 text-2xs text-text-2">The scene names no picture yet: add one under Scene, Pictures.</p>}
      </Section>
    </>
  );
}
