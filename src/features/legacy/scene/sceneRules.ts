// The rules of the scene page that need no drawing: which objects are listed and drawn, what a click selects, what a
// drag of a handle asks of the studio, and what the boxes of numbers ask. Words and numbers only: no React, no
// three.js, and nothing here changes a scene. Every change is a step the studio makes (scene_doc.rs).

import type { Handle, M34, Tool } from "../edit3d/gizmo.ts";
import { typed } from "../edit3d/ops.ts";
import type { MeshDocView } from "../../../lib/legacy/meshDocApi.ts";
import type { Axes, Change, LinkFile, Place, Pose, Prim, SceneKept, SceneLinked, SceneObject, SceneOp, SceneRef, SceneView, V3 } from "../../../lib/legacy/sceneApi.ts";

export type Asked = { op: SceneOp } | { why: string };
export type Shape = Prim["shape"];

export const byId = (objects: SceneObject[]): Map<number, SceneObject> => new Map(objects.map((o) => [o.id, o]));

/** `ids` and every object that hangs on one of them, however deep. */
export function withUnder(objects: SceneObject[], ids: Iterable<number>): Set<number> {
  const out = new Set(ids);
  // The list is in tree order: whatever hangs on an object comes after it.
  for (const o of objects) if (o.parent !== null && out.has(o.parent)) out.add(o.id);
  return out;
}

/** The objects drawn: not hidden, hanging on none that is hidden, and with `only` given, one of those or under one. */
export function drawnIds(objects: SceneObject[], only: number[] | null): Set<number> {
  const hidden = withUnder(objects, objects.filter((o) => o.hidden).map((o) => o.id));
  const kept = only ? withUnder(objects, only) : null;
  return new Set(objects.filter((o) => !hidden.has(o.id) && (!kept || kept.has(o.id))).map((o) => o.id));
}

/** The objects the outliner lists for what was typed into its search box: those whose name holds it, and what they
 *  hang on, so each is seen where it is. All of them for an empty box. */
export function listed(objects: SceneObject[], search: string): { rows: SceneObject[]; found: Set<number> | null } {
  const asked = search.trim().toLowerCase();
  if (!asked) return { rows: objects, found: null };
  const all = byId(objects);
  const found = new Set(objects.filter((o) => o.name.toLowerCase().includes(asked)).map((o) => o.id));
  const shown = new Set(found);
  for (const id of found) for (let up = all.get(id)?.parent ?? null; up !== null && !shown.has(up); up = all.get(up)?.parent ?? null) shown.add(up);
  return { rows: objects.filter((o) => shown.has(o.id)), found };
}

/** What is selected after a click on `id`: alone, added (Shift) or switched (Ctrl). The last one is the active one. */
export function picked(selection: number[], id: number, how: "only" | "add" | "switch"): number[] {
  if (how === "only") return [id];
  const without = selection.filter((s) => s !== id);
  return how === "switch" && without.length !== selection.length ? without : [...without, id];
}

/** What is still selected of `selection` in a scene that changed. */
export const stillThere = (selection: number[], objects: SceneObject[]): number[] => {
  const all = byId(objects);
  return selection.filter((id) => all.has(id));
};

/** Whether a mesh read from the studio is drawn: an object still shows it, as it was read (`revision`). One read before
 *  the mesh changed is not drawn: the mesh as it is now was asked for when it changed. */
export const meshWanted = (objects: SceneObject[], mesh: number, revision: number): boolean => objects.find((o) => o.mesh === mesh)?.stamp === revision;

/** What a picture of the scene is read by: the file it names and its size. Another file under its name is read again. */
export const refKey = (ref: SceneRef): string => `${ref.path}|${ref.size}`;
/** Whether a picture read from the file `key` is still what the scene names as `id`. */
export const pictureWanted = (refs: SceneRef[], id: number, key: string): boolean => refs.some((r) => r.id === id && refKey(r) === key);

// ---- The outliner by keyboard --------------------------------------------------------------------------------------

/** The one row Tab goes to: the row that has the keyboard, else the active object's, else the first. */
export function stopOf(rows: number[], at: number | null, active: number | undefined): number | null {
  if (at !== null && rows.includes(at)) return at;
  return active !== undefined && rows.includes(active) ? active : (rows[0] ?? null);
}

/** The row the arrow key goes to from `at`: the one above or below, and at an end that end. Null: not such a key. */
export function rowStep(rows: number[], at: number, key: string): number | null {
  const by = key === "ArrowDown" ? 1 : key === "ArrowUp" ? -1 : 0;
  const from = rows.indexOf(at);
  if (!by || from < 0) return null;
  return rows[Math.min(rows.length - 1, Math.max(0, from + by))]!;
}

/** How a click or a key press selects, by what is held with it: Shift adds, Ctrl switches. */
export const howPicked = (e: { shiftKey: boolean; ctrlKey: boolean; metaKey: boolean }): "only" | "add" | "switch" => (e.shiftKey ? "add" : e.ctrlKey || e.metaKey ? "switch" : "only");

/** Why `ids` cannot hang on `parent`, said before the studio is asked; null where they can. */
export function cannotHang(objects: SceneObject[], ids: number[], parent: number | null): string | null {
  if (!ids.length) return "Select what to move first.";
  if (parent === null) return null;
  if (ids.includes(parent)) return "An object cannot hang on itself.";
  if (withUnder(objects, ids).has(parent)) return "That one hangs on what is being moved: the two would hang on each other.";
  return null;
}

/** The selected objects in words. */
export function selectionWords(objects: SceneObject[], selection: number[]): string {
  if (!selection.length) return objects.length ? "Nothing selected" : "An empty scene";
  const all = byId(objects);
  const active = all.get(selection[selection.length - 1]!);
  return selection.length === 1 ? (active?.name ?? "") : `${selection.length} objects, ${active?.name ?? ""} last`;
}

// ---- Places -------------------------------------------------------------------------------------------------------

/** A turn by `degrees` about X, then Y, then Z, as the studio holds one: (x, y, z, w) of length 1
 *  (studio-art scene/place.rs `turned_by`, with which this agrees number for number). */
export function turnOf(degrees: V3): [number, number, number, number] {
  type Q = [number, number, number, number];
  const about = (axis: 0 | 1 | 2): Q => {
    const half = (degrees[axis] * Math.PI) / 360;
    const q: Q = [0, 0, 0, Math.cos(half)];
    q[axis] = Math.sin(half);
    return q;
  };
  const then = ([x1, y1, z1, w1]: Q, [x2, y2, z2, w2]: Q): Q => [w2 * x1 + x2 * w1 + y2 * z1 - z2 * y1, w2 * y1 + y2 * w1 + z2 * x1 - x2 * z1, w2 * z1 + z2 * w1 + x2 * y1 - y2 * x1, w2 * w1 - x2 * x1 - y2 * y1 - z2 * z1];
  return then(then(about(0), about(1)), about(2));
}

export const through = (m: Pose, p: V3): V3 => [0, 1, 2].map((k) => m[k]![0] * p[0] + m[k]![1] * p[1] + m[k]![2] * p[2] + m[k]![3]) as V3;
const column = (m: Pose, k: number): V3 => [m[0]![k]!, m[1]![k]!, m[2]![k]!];
const lengthOf = (v: V3) => Math.hypot(v[0], v[1], v[2]);

/** Where the object's pivot stands in the scene. */
export const pivotOf = (o: SceneObject): V3 => through(o.world, o.place.pivot);

/** The frame the handles of `o` are drawn and dragged in: at its pivot, along the scene's axes (world) or along its
 *  own as they stand in the scene (local). Sixteen numbers, a column after another, as a drawing takes a matrix. */
export function frameOf(o: SceneObject, axes: Axes): number[] {
  const at = pivotOf(o);
  const side = (k: number): V3 => {
    if (axes === "world") return [k === 0 ? 1 : 0, k === 1 ? 1 : 0, k === 2 ? 1 : 0];
    const c = column(o.world, k);
    const l = lengthOf(c);
    // An axis is drawn the way the object's own points along it go, whichever way its scale is signed.
    const sign = o.place.scaled[k]! < 0 ? -1 : 1;
    return l > 1e-12 ? [(c[0] * sign) / l, (c[1] * sign) / l, (c[2] * sign) / l] : [k === 0 ? 1 : 0, k === 1 ? 1 : 0, k === 2 ? 1 : 0];
  };
  const [x, y, z] = [side(0), side(1), side(2)];
  return [x[0], x[1], x[2], 0, y[0], y[1], y[2], 0, z[0], z[1], z[2], 0, at[0], at[1], at[2], 1];
}

const round = (n: number, places = 6) => Number(n.toFixed(places));

/** What a drag of `handle` asks of the studio. `m`: what the handles' own numbers gave (gizmo.ts `dragged`), in the
 *  frame of [`frameOf`]: about its origin, along its axes. Null where the drag changes nothing. */
export function changeOf(tool: Tool, handle: Handle, m: M34, o: SceneObject, axes: Axes): Change | null {
  if (tool === "move") {
    const by: V3 = [m[0][3], m[1][3], m[2][3]];
    if (axes === "local") {
      // The studio moves it along its own axes by the numbers of what it hangs on: a pixel's drag is that much there.
      for (const k of [0, 1, 2]) {
        const l = lengthOf(column(o.world, k));
        by[k] = l > 1e-12 ? (by[k]! * Math.abs(o.place.scaled[k]!)) / l : 0;
      }
    }
    const rounded = by.map((v) => round(v)) as V3;
    return rounded.some((v) => v !== 0) ? { how: "move", by: rounded } : null;
  }
  if (tool === "turn" && handle !== "all") {
    const [u, v] = [(handle + 1) % 3, (handle + 2) % 3];
    const degrees = round((Math.atan2(m[v]![u]!, m[u]![u]!) * 180) / Math.PI, 4);
    if (degrees === 0) return null;
    const about: V3 = [0, 0, 0];
    about[handle] = degrees;
    return { how: "turn", degrees: about };
  }
  if (tool === "scale") {
    const by: V3 = [round(m[0][0]), round(m[1][1]), round(m[2][2])];
    return by.some((v) => v !== 1) ? { how: "scale", by } : null;
  }
  return null;
}

// ---- Boxes of numbers ---------------------------------------------------------------------------------------------

const three = (texts: string[], none: V3, what: string): V3 | string => {
  const out = texts.slice(0, 3).map((t, k) => typed(t, none[k]!));
  return out.some((v) => v === null) ? `${what} is three numbers: one of these is none.` : (out as V3);
};

export interface PlaceTexts { moved: string[]; degrees: string[]; scaled: string[] }
export const placeTexts = (o: SceneObject): PlaceTexts => ({ moved: o.place.moved.map(String), degrees: o.degrees.map(String), scaled: o.place.scaled.map(String) });

/** The boxes of an object's numbers, three a group. */
export interface NumberTexts extends PlaceTexts { pivot: string[]; origin: string[] }
export type NumberGroup = keyof NumberTexts;
/** What is typed over the numbers of one object and not made a step yet: a text for each box typed in, null for one
 *  that was not. */
export interface TypedNumbers { object: number; boxes: Partial<Record<NumberGroup, (string | null)[]>> }

const ownTexts = (o: SceneObject): NumberTexts => ({ ...placeTexts(o), pivot: o.place.pivot.map(String), origin: ["", "", ""] });

/** What the boxes show: what was typed over this object's numbers, and the object as the scene has it in the rest. */
export function numberTexts(o: SceneObject, typed: TypedNumbers | null): NumberTexts {
  const own = ownTexts(o);
  if (typed?.object !== o.id) return own;
  for (const group of Object.keys(own) as NumberGroup[]) own[group] = own[group].map((text, k) => typed.boxes[group]?.[k] ?? text);
  return own;
}

/** `typed` with a group's boxes now holding `next`. A box that holds the object's own number again is not typed in. */
export function typeNumbers(o: SceneObject, typed: TypedNumbers | null, group: NumberGroup, next: string[]): TypedNumbers {
  const boxes = typed?.object === o.id ? typed.boxes : {};
  const [own, shown] = [ownTexts(o)[group], numberTexts(o, typed)[group]];
  return { object: o.id, boxes: { ...boxes, [group]: next.map((text, k) => (text === own[k] ? null : text !== shown[k] ? text : (boxes[group]?.[k] ?? null))) } };
}

/** `typed` once the step made of `sent` is made: the boxes of `groups` show the object again, except one that was typed
 *  in since. */
export function numbersMade(typed: TypedNumbers | null, sent: TypedNumbers | null, groups: NumberGroup[]): TypedNumbers | null {
  if (!typed || !sent || typed.object !== sent.object) return typed;
  const boxes = { ...typed.boxes };
  for (const group of groups) boxes[group] = boxes[group]?.map((text, k) => (text === (sent.boxes[group]?.[k] ?? null) ? null : text));
  return { object: typed.object, boxes };
}

/** What was typed in a scene's tab and not made a step, in words; null when there is nothing. A tab that closes takes
 *  it along, so its closing asks first, and so does the window's. `names`: the names typed at the right for a
 *  checkpoint and a collection; `notGiven`: the names typed for objects that the studio refused. */
export function typedNotMade(objects: SceneObject[], numbers: TypedNumbers | null, names: { checkpoint: string; collection: string } | null, notGiven: ReadonlyMap<number, string> | null, stack: { object: number } | null = null, curve: { object: number } | null = null): string | null {
  const of = (id: number) => {
    const o = objects.find((x) => x.id === id);
    return o ? `"${o.name}"` : "an object";
  };
  const parts: string[] = [];
  if (numbers && Object.values(numbers.boxes).some((group) => group?.some((text) => text !== null))) parts.push(`numbers typed for ${of(numbers.object)}`);
  // What is typed over a modifier or a curve is held only while it differs from what the scene has (stackRules.ts).
  if (stack) parts.push(`numbers typed for a modifier of ${of(stack.object)}`);
  if (curve) parts.push(`numbers typed for the curve ${of(curve.object)}`);
  for (const [id, name] of notGiven ?? []) parts.push(`the name "${name}" typed for ${of(id)}`);
  if (names?.checkpoint.trim()) parts.push(`the checkpoint name "${names.checkpoint.trim()}"`);
  if (names?.collection.trim()) parts.push(`the collection name "${names.collection.trim()}"`);
  return parts.length ? parts.join(", ") : null;
}

/** [`typedNotMade`] of the scene's tab `key`, from what the tab holds while the studio runs (`held`, lib/held.ts:
 *  SceneTab.tsx keeps what is typed there, on screen or not). */
export function typedHeld(held: ReadonlyMap<string, unknown>, key: string, objects: SceneObject[]): string | null {
  const part = <T>(name: string) => (held.get(`${key}:${name}`) as T | undefined) ?? null;
  return typedNotMade(objects, part<TypedNumbers>("numbers"), part<{ checkpoint: string; collection: string }>("names"), part<Map<number, string>>("notGiven"), part<{ object: number }>("stack"), part<{ object: number }>("curve"));
}

/** Everything typed in the scene's tab `key` as one text: the values themselves, not the words [`typedHeld`] has
 *  for them, which are the same for "5" and for "1234" in one box. Two marks are equal when nothing was typed between. */
export function typedMark(held: ReadonlyMap<string, unknown>, key: string): string {
  const plain = (_: string, v: unknown) => (v instanceof Map ? [...v] : v instanceof Set ? [...v] : v);
  return JSON.stringify(["numbers", "names", "notGiven", "stack", "curve"].map((name) => held.get(`${key}:${name}`) ?? null), plain);
}

/** Whether a scene holds typed text that a question about giving its work up did not cover. `then`: its
 *  [`typedMark`] when the question was put (none for a scene that was not there); `now`: what is typed at the
 *  close, in words, and `mark`: its mark then. Text typed while a project opened was dropped with the tab, and
 *  nothing was said. */
export function typedSince(then: string | undefined, now: string | null, mark: string): boolean {
  return now !== null && mark !== then;
}

/** The place the boxes ask for. A turn that was not retyped stays the turn the object has, to the last digit. */
export function placeAsked(o: SceneObject, texts: PlaceTexts): Asked {
  const moved = three(texts.moved, o.place.moved, "A position");
  if (typeof moved === "string") return { why: moved };
  const degrees = three(texts.degrees, o.degrees, "A turn");
  if (typeof degrees === "string") return { why: degrees };
  const scaled = three(texts.scaled, o.place.scaled, "A scale");
  if (typeof scaled === "string") return { why: scaled };
  if (scaled.includes(0)) return { why: "A scale of 0 would press the object flat." };
  const sameTurn = degrees.every((d, k) => d === o.degrees[k]);
  const place: Place = { moved, turned: sameTurn ? o.place.turned : turnOf(degrees), scaled, pivot: o.place.pivot };
  const same = sameTurn && moved.every((v, k) => v === o.place.moved[k]) && scaled.every((v, k) => v === o.place.scaled[k]);
  return same ? { why: "These are the numbers it has." } : { op: { op: "place", object: o.id, place } };
}

/** The pivot (the point it turns and scales about) or the origin (where its mesh's own zero lies) the boxes ask for,
 *  in the object's own numbers. */
export function pointAsked(o: SceneObject, what: "pivot" | "origin", texts: string[]): Asked {
  const to = three(texts, what === "pivot" ? o.place.pivot : [0, 0, 0], what === "pivot" ? "A pivot" : "An origin");
  if (typeof to === "string") return { why: to };
  if (what === "pivot") return to.every((v, k) => v === o.place.pivot[k]) ? { why: "That is where its pivot is." } : { op: { op: "pivot", object: o.id, pivot: to } };
  if (o.mesh === null) return { why: "It has no mesh: only a mesh has an origin to move." };
  return to.every((v) => v === 0) ? { why: "That is where its origin is." } : { op: { op: "origin", object: o.id, to } };
}

export interface PrimTexts { shape: Shape; size: string[]; counts: string[]; ends: boolean }
export const PRIM_START: Record<Shape, PrimTexts> = {
  box: { shape: "box", size: ["1", "1", "1"], counts: [], ends: true },
  plane: { shape: "plane", size: ["1", "1"], counts: ["1", "1"], ends: true },
  cylinder: { shape: "cylinder", size: ["0.5", "1"], counts: ["16"], ends: true },
  sphere: { shape: "sphere", size: ["0.5"], counts: ["16", "8"], ends: true },
};
/** What each box of a shape is. */
export const PRIM_BOXES: Record<Shape, { size: string[]; counts: string[] }> = {
  box: { size: ["Width (X)", "Height (Y)", "Depth (Z)"], counts: [] },
  plane: { size: ["Width (X)", "Depth (Z)"], counts: ["Squares across", "Squares deep"] },
  cylinder: { size: ["Radius", "Height"], counts: ["Sides"] },
  sphere: { size: ["Radius"], counts: ["Around", "Rings"] },
};

/** The shape the boxes ask for. Sizes are numbers above 0 and counts whole numbers; the studio checks their limits
 *  and says them. */
export function primAsked(texts: PrimTexts, parent: number | null): Asked {
  const boxes = PRIM_BOXES[texts.shape];
  const size: number[] = [];
  for (const [k, label] of boxes.size.entries()) {
    const v = typed(texts.size[k] ?? "", NaN);
    if (v === null || !(v > 0)) return { why: `${label} is a number above 0.` };
    size.push(v);
  }
  const counts: number[] = [];
  for (const [k, label] of boxes.counts.entries()) {
    const v = typed(texts.counts[k] ?? "", NaN);
    if (v === null || !Number.isInteger(v) || v < 1) return { why: `${label} is a whole number, 1 or more.` };
    counts.push(v);
  }
  const prim: Prim =
    texts.shape === "box"
      ? { shape: "box", size: [size[0]!, size[1]!, size[2]!] }
      : texts.shape === "plane"
        ? { shape: "plane", size: [size[0]!, size[1]!], squares: [counts[0]!, counts[1]!] }
        : texts.shape === "cylinder"
          ? { shape: "cylinder", radius: size[0]!, height: size[1]!, sides: counts[0]!, ends: texts.ends }
          : { shape: "sphere", radius: size[0]!, around: counts[0]!, rings: counts[1]! };
  return { op: { op: "addPrimitive", prim, name: null, parent } };
}

/** A name as it is asked for: trimmed, and something. */
export function nameAsked(text: string): string | null {
  const name = text.trim();
  return name ? name : null;
}

/** What to do with a name typed for an object named `now`. `giving`: the name it is being given, which it has soon:
 *  the name it still shows is then a change like any other, and that one again is not. */
export function nameStep(text: string, now: string, giving: string | undefined): "none" | "same" | "wait" | "give" {
  const next = nameAsked(text);
  if (next === null) return "none";
  if (giving !== undefined) return next === giving ? "wait" : "give";
  return next === now ? "same" : "give";
}

// ---- An object's mesh in the editing view, and scenes left unsaved ----------------------------------------------

/** What the scene does to an object's mesh besides moving it, in words; null when it only moves it. The editing view
 *  of points and faces works in the mesh's own axes: its numbers, its grid and its snaps are those, whatever the
 *  scene's local or world setting, and an object that stands turned, scaled or mirrored is told so there. */
export function placedWords(o: SceneObject): string | null {
  const m = o.world;
  const col = (k: 0 | 1 | 2): V3 => [m[0][k], m[1][k], m[2][k]];
  const [a, b, c] = [col(0), col(1), col(2)];
  const det = a[0] * (b[1] * c[2] - b[2] * c[1]) - b[0] * (a[1] * c[2] - a[2] * c[1]) + c[0] * (a[1] * b[2] - a[2] * b[1]);
  const how: string[] = [];
  // A half turn about an axis leaves no number beside the diagonal: two of the diagonal's are below 0 then.
  const turned = [m[0][1], m[0][2], m[1][0], m[1][2], m[2][0], m[2][1]].some((x) => Math.abs(x) > 1e-6) || [m[0][0], m[1][1], m[2][2]].filter((x) => x < 0).length >= 2;
  if (turned) how.push("turned");
  if ([a, b, c].some((v) => Math.abs(Math.hypot(v[0], v[1], v[2]) - 1) > 1e-6)) how.push("scaled");
  if (det < 0) how.push("mirrored");
  if (!how.length) return null;
  const list = how.length === 1 ? how[0] : `${how.slice(0, -1).join(", ")} and ${how[how.length - 1]}`;
  return `"${o.name}" stands ${list} in the scene. The numbers, the grid and the snaps here are the mesh's own axes, as it is before the scene places it.`;
}

/** An object's mesh as the editing view of points, edges and faces takes a model document (edit3d/MeshEditor.tsx):
 *  it reads the mesh again when `revision` moves, which is whenever that mesh changes and at no other step. */
export function meshViewOf(view: SceneView, o: SceneObject): MeshDocView {
  return {
    docId: view.docId, archiveId: 0, entry: -1, title: o.name, kind: o.kind ?? "item", bones: o.bones, ids: 0, revision: o.stamp, vertices: o.vertices, triangles: o.triangles, frames: o.frames,
    steps: view.steps, done: view.done, preview: null, changed: false, stale: false, notes: view.notes, views: 1, holders: [], mostSteps: 0, kept: [], unkept: view.unkept, unchecked: null,
  };
}

/** A scene's unsaved steps that a studio left, in words: how they came to be left and when the scene was begun, how
 *  much they hold, what is wrong with the file, and why they cannot be opened when they cannot. */
export function keptSceneLine(k: SceneKept, now = new Date()): string {
  const name = k.title.trim() || "A scene";
  if (k.at === 0) return `Unsaved steps of a scene were not read.${k.why ? ` ${k.why}` : ""}`;
  const at = new Date(k.at);
  const day = at.toDateString() === now.toDateString() ? "today" : `on ${at.toLocaleDateString()}`;
  const when = `begun ${day} at ${at.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`;
  const holds = `${k.steps} step${k.steps === 1 ? "" : "s"}${k.done < k.steps ? `, ${k.done} in effect` : ""}, ${k.objects} object${k.objects === 1 ? "" : "s"}`;
  const lead =
    k.how === "closed"
      ? `The studio was closed with unsaved changes of "${name}" (${holds}; ${when}).`
      : k.how === "aside"
        ? `Unsaved changes of "${name}" were set aside when not all of them could be read (${holds} can be read; ${when}). They stay as they are until you discard them.`
        : `A studio that stopped left unsaved changes of "${name}" (${holds}; ${when}).`;
  const project = k.project ? ` It was last saved to ${k.project}.` : " It was never saved to a project file.";
  const damage = k.damage ? ` The kept file is not whole. ${k.damage}` : "";
  return `${lead}${project}${damage}${k.why ? ` They cannot be opened: ${k.why}` : ""}`;
}

/** A row a scene can be asked to be linked to: the one row selected last in an open table of an open client. */
export interface LinkRow { tableId: number; archiveId: number; list: unknown[]; row: number; words: string }

/** The rows on offer for a link, and how many are not offered because a table changed since they were selected (a
 *  row's number may be another row's by then). Which of them the studio finds a list record for is the studio's to
 *  say, when the link is looked at. */
export function linkRows(
  tables: Record<number, { archiveId: number; title: string } | undefined>,
  kept: Record<number, { list: unknown[]; index: number; name: string; revision: number } | undefined>,
  clients: Record<number, unknown>,
  revision: number,
): { rows: LinkRow[]; old: number } {
  const rows: LinkRow[] = [];
  let old = 0;
  for (const [id, table] of Object.entries(tables)) {
    const row = kept[Number(id)];
    if (!table || !row || !(table.archiveId in clients)) continue;
    if (row.revision !== revision) {
      old++;
      continue;
    }
    rows.push({ tableId: Number(id), archiveId: table.archiveId, list: row.list, row: row.index, words: `${table.title} · row ${row.index}${row.name ? `: ${row.name}` : ""}` });
  }
  return { rows: rows.sort((a, b) => a.tableId - b.tableId), old };
}

/** One file of a link, in words. */
export const linkFileWords = (f: LinkFile): string =>
  `${f.path}: ${f.added ? "added, the client has no file there" : "replaced"} (${f.what === "mesh" ? "the mesh" : "the picture"}, ${f.size.toLocaleString("en-US")} bytes)`;

/** Why the Link button is not to be pressed yet; null when it is. */
export function linkHeld(looked: SceneLinked | null, stale: boolean): string | null {
  if (!looked) return "Look at the link first";
  if (stale) return "The scene or the choice changed: look again first";
  if (looked.stops.length) return "Something stops the link: it is said above";
  if (!looked.files.length) return "The client has these files as the scene gives them";
  return null;
}
