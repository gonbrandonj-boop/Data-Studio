// The editing view's tools beside the 3D view: what is selected, moves by numbers, the steps a drag snaps to, the
// shape tools, the UV tools while the UV view is open, a character mesh's bones and weights, how the view is drawn,
// and what the game's file holds. What is typed here stays here; a button builds the edit (ops.ts) and asks for it.

import { useMemo, useState, type ReactNode } from "react";
import type { MeshDocView } from "../../../lib/legacy/meshDocApi";
import { Button, cx } from "../../../components/ui/primitives";
import { AXIS_NAME, type SnapTo, type Tool } from "./gizmo";
import { budget, cut, extrude, faceOp, typed, typedTransform, uvAsked, weld, type Asked } from "./ops";
import type { Look, ViewName } from "./scene";
import { NOTHING, everything, grown, islands, linked, oneWords, pick, pickedOf, pointsOf, shrunk, sizeWords, walked, walkedFrom, type Mode, type Selection } from "./select";
import { bonesOffered, bonesUsed,normalizeAsked, skinOf, sumsOf, sumsWords, weightsAsked } from "./skin";
import { outside } from "./uv";
import { UvCorner } from "./UvCorner";
import type { SourceMesh } from "./wire";

const SIDES: ViewName[] = ["front", "back", "left", "right", "top", "bottom"];
const HEAD = "mb-1.5 text-xs font-semibold text-text-0";
const SECTION = "border-b border-line px-3 py-2.5";
export const BOX = "h-7 w-full min-w-0 rounded-sm border border-line-strong bg-bg-2 px-1.5 text-right font-mono text-xs text-text-0 outline-none focus:border-gold";
const CHECK = "flex items-center gap-1.5";

export function Chip({ on, children, ...rest }: { on: boolean; children: ReactNode } & React.ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button type="button" aria-pressed={on} className={cx("h-7 rounded-sm border px-2 text-xs disabled:opacity-50", on ? "border-gold bg-gold/15 text-text-0" : "border-line-strong bg-bg-2 text-text-1 hover:bg-bg-3")} {...rest}>
      {children}
    </button>
  );
}

/** What is selected once a step is made, from what the step answers. */
export type Then = (made: { points: number[]; faces: number[] }) => { mode: Mode; points: number[]; faces: number[] } | null;
export interface Snap { move: string; turn: string; scale: string; uv: string; to: SnapTo; grid: string }

const SNAPS: { to: SnapTo; label: string; title: string }[] = [
  { to: "off", label: "Off", title: "A move goes as far as it is dragged, or by the steps above" },
  { to: "grid", label: "Grid", title: "Brings the selection to the nearest multiple of the grid size" },
  { to: "points", label: "Points", title: "Brings the selection to the point under the pointer" },
  { to: "edges", label: "Edges", title: "Brings the selection to the nearest place on the edge under the pointer" },
  { to: "faces", label: "Faces", title: "Brings the selection to where the pointer is on a face" },
];

export interface AsideProps {
  /** What is shown above the mesh's own tools: the brush, while painting. */
  top?: ReactNode;
  /** The mesh tools, the knife, soft editing and the check (ToolsPanel.tsx): shown below the shape tools. */
  more?: ReactNode;
  view: MeshDocView;
  mesh: SourceMesh | null;
  mode: Mode;
  selection: Selection;
  setSelection: (next: Selection | ((was: Selection) => Selection)) => void;
  setMode: (mode: Mode) => void;
  setTool: (tool: Tool) => void;
  /** No change is being made and the mesh is read. */
  idle: boolean;
  /** Makes what was asked for a step, or says why it cannot be asked. */
  ask: (asked: Asked, then?: Then) => void;
  look: Look;
  setLook: (look: Look) => void;
  seenOnly: boolean;
  setSeenOnly: (on: boolean) => void;
  snap: Snap;
  setSnap: (snap: Snap) => void;
  /** The UV view is open. */
  uvs: boolean;
  /** The one corner chosen in the UV view; null: none. */
  uvCorner: [number, number] | null;
  setUvCorner: (corner: [number, number] | null) => void;
  sticky: boolean;
  setSticky: (on: boolean) => void;
  hasPicture: boolean;
  /** The bone whose weights are drawn as colours; null: none. */
  heatBone: number | null;
  setHeatBone: (bone: number | null) => void;
  said: string | null;
  failure: string | null;
  /** Why the axes here are not the ones the mesh is seen in elsewhere, when they are not (MeshSource.placed). */
  placed?: string | null;
  frame: () => void;
  lookFrom: (side: ViewName) => void;
}

export function EditorAside(p: AsideProps) {
  const { view, mesh, mode, selection, idle, ask, look } = p;
  const [boxes, setBoxes] = useState({ move: ["", "", ""], turn: "", axis: 1 as 0 | 1 | 2, scale: ["", "", ""], extrude: "0.1", cut: "0.5", centre: true, origin: false });
  const [uv, setUv] = useState({ move: ["", ""], scale: ["", ""], turn: "" });
  const [skin, setSkin] = useState({ bones: ["", "", ""], weights: ["", "", ""], even: true });
  const follows = useMemo(() => (mesh?.kind === "character" ? skinOf(mesh, pointsOf(selection, mode, mesh)) : null), [mesh, selection, mode]);
  const sums = useMemo(() => (mesh?.kind === "character" ? sumsOf(mesh, pointsOf(selection, mode, mesh)) : null), [mesh, selection, mode]);
  const used = useMemo(() => (mesh?.kind === "character" ? bonesUsed(mesh) : []), [mesh]);
  // Said once a selection, not once a pointer move: a drag draws this panel again and again.
  const said = useMemo(() => (mesh ? { box: sizeWords(mesh, pointsOf(selection, mode, mesh)), one: oneWords(selection, mode, mesh) } : null), [mesh, selection, mode]);
  const uvOut = useMemo(() => (mesh && p.uvs ? outside(mesh) : null), [mesh, p.uvs]);

  const row = (label: string, names: readonly string[], texts: string[], set: (next: string[]) => void, none: string) => (
    <div role="group" aria-label={label} className={cx("grid gap-1.5", names.length === 2 ? "grid-cols-2" : "grid-cols-3")}>
      {names.map((axis, i) => (
        <input key={axis} aria-label={`${label} ${axis}`} placeholder={`${axis} ${none}`} inputMode="decimal" className={BOX} value={texts[i]} onChange={(e) => set(texts.map((t, j) => (j === i ? e.target.value : t)))} />
      ))}
    </div>
  );
  const typedMove = (how: "move" | "turn" | "scale") => mesh && ask(typedTransform(selection, mode, mesh, how, how === "move" ? boxes.move : how === "scale" ? boxes.scale : [boxes.turn], boxes.axis, boxes.origin));
  const face = (what: "delete" | "flip" | "smooth" | "flat") => mesh && ask(faceOp(selection, mode, mesh, what));
  const uvs = (how: "move" | "scale" | "turn" | "flipU" | "flipV") => mesh && ask(uvAsked(selection, mode, mesh, how, how === "move" ? uv.move : how === "scale" ? uv.scale : [uv.turn], p.sticky));
  const [normalText, setNormalText] = useState(String(look.normalLength));
  const walk = (what: "loop" | "ring") => {
    if (!mesh) return;
    const from = walkedFrom(selection, mode, mesh);
    const got = pickedOf(walked(from, what, mode, mesh), mode);
    if (got.length) return p.setSelection((s) => pick(s, mode, got, "add"));
    ask({ why: mode === "face" ? (from.length ? "The selected faces lie in no strip of faces with four corners." : "Select two faces side by side first.") : mode === "edge" ? "Select an edge first." : "Select the two points of an edge first." });
  };
  const size = budget(view.vertices, view.triangles);
  const fixed = (w: number) => String(Number(w.toFixed(4)));

  return (
    <aside aria-label="Tools" className="flex w-72 shrink-0 flex-col overflow-y-auto border-l border-line bg-bg-1">
      {p.top}
      <section aria-label="Selected" className={SECTION}>
        <h3 className={HEAD}>Selected</h3>
        <div className="flex flex-wrap gap-1.5">
          <Button type="button" tone="ghost" disabled={!mesh} onClick={() => mesh && p.setSelection(everything(mode, mesh))} title="Everything of this kind (Ctrl+A)">All</Button>
          <Button type="button" tone="ghost" disabled={!mesh} onClick={() => p.setSelection(NOTHING)} title="Nothing (Esc)">None</Button>
          <Button type="button" tone="ghost" disabled={!mesh} onClick={() => mesh && p.setSelection((s) => pick(everything(mode, mesh), mode, mode === "point" ? s.points : mode === "face" ? s.faces : s.edges, "toggle"))} title="What is not selected now">Invert</Button>
          <Button type="button" tone="ghost" disabled={!mesh} onClick={p.frame} title="Looks at what is selected, or at the whole mesh (F)">Frame</Button>
          <Button type="button" tone="ghost" disabled={!mesh} onClick={() => mesh && p.setSelection((s) => grown(s, mode, mesh))} title="One ring more: what touches the selection is selected too">More</Button>
          <Button type="button" tone="ghost" disabled={!mesh} onClick={() => mesh && p.setSelection((s) => shrunk(s, mode, mesh))} title="One ring less: what touches something not selected goes">Less</Button>
          <Button type="button" tone="ghost" disabled={!mesh} onClick={() => mesh && p.setSelection((s) => linked(s, mode, mesh))} title="The whole of each piece the selection touches">Linked</Button>
          <Button type="button" tone="ghost" disabled={!mesh} onClick={() => walk("loop")} title={mode === "face" ? "The strip of four-cornered faces that two selected faces side by side lie in (Alt+click on the edge between them)" : "The edges that go on end to end from each selected one, across points where four edges meet, or along a border (Alt+click on an edge)"}>Loop</Button>
          <Button type="button" tone="ghost" disabled={!mesh || mode === "face"} onClick={() => walk("ring")} title={mode === "face" ? "For faces, Loop selects the same strip" : "The edges side by side with each selected one, across faces of four corners (Ctrl+Alt+click on an edge)"}>Ring</Button>
        </div>
        {said && <p role="status" aria-label="Size of what is selected" className="mt-1.5 text-2xs text-text-2 tabular">{said.box}</p>}
        {said?.one && <p role="status" aria-label="The one selected" className="mt-1 text-2xs text-text-2 tabular">{said.one}</p>}
        <label className={cx(CHECK, "mt-2")}><input type="checkbox" checked={p.seenOnly} onChange={(e) => p.setSeenOnly(e.target.checked)} />Only what is seen: nothing behind a face or turned away</label>
      </section>
      <section aria-label="Move, turn and scale by numbers" className={SECTION}>
        <h3 className={HEAD}>By numbers</h3>
        <form className="flex flex-col gap-1" onSubmit={(e) => (e.preventDefault(), typedMove("move"))}>
          {row("Move by", AXIS_NAME, boxes.move, (move) => setBoxes({ ...boxes, move }), "0")}
          <Button type="submit" disabled={!idle}>Move</Button>
        </form>
        <form className="mt-2 grid grid-cols-[auto_1fr_auto] items-center gap-1.5" onSubmit={(e) => (e.preventDefault(), typedMove("turn"))}>
          <select aria-label="Turn about" className={cx(BOX, "w-12 text-left")} value={boxes.axis} onChange={(e) => setBoxes({ ...boxes, axis: Number(e.target.value) as 0 | 1 | 2 })}>
            {AXIS_NAME.map((a, i) => (
              <option key={a} value={i}>{a}</option>
            ))}
          </select>
          <input aria-label="Turn by degrees" placeholder="degrees" inputMode="decimal" className={BOX} value={boxes.turn} onChange={(e) => setBoxes({ ...boxes, turn: e.target.value })} />
          <Button type="submit" disabled={!idle}>Turn</Button>
        </form>
        <form className="mt-2 flex flex-col gap-1" onSubmit={(e) => (e.preventDefault(), typedMove("scale"))}>
          {row("Scale by", AXIS_NAME, boxes.scale, (scale) => setBoxes({ ...boxes, scale }), "1")}
          <Button type="submit" disabled={!idle}>Scale</Button>
        </form>
        <label className={cx(CHECK, "mt-1.5")}><input type="checkbox" checked={boxes.origin} onChange={(e) => setBoxes({ ...boxes, origin: e.target.checked })} />Typed turns and scales go about the file's origin</label>
        <p className="mt-1.5 text-2xs text-text-3">The file's own axes. A turn and a scale go about the middle of what is selected, unless the origin is ticked.</p>
        {p.placed && <p data-placed className="mt-1 text-2xs text-warn">{p.placed}</p>}
      </section>
      <section aria-label="Steps a drag snaps to" className={SECTION}>
        <h3 className={HEAD}>Snap a drag to</h3>
        <div className="grid grid-cols-4 gap-1.5">
          <input aria-label="Move step" placeholder="move" inputMode="decimal" className={BOX} value={p.snap.move} onChange={(e) => p.setSnap({ ...p.snap, move: e.target.value })} />
          <input aria-label="Turn step in degrees" placeholder="deg" inputMode="decimal" className={BOX} value={p.snap.turn} onChange={(e) => p.setSnap({ ...p.snap, turn: e.target.value })} />
          <input aria-label="Scale step" placeholder="scale" inputMode="decimal" className={BOX} value={p.snap.scale} onChange={(e) => p.setSnap({ ...p.snap, scale: e.target.value })} />
          <input aria-label="UV step" placeholder="UV" inputMode="decimal" className={BOX} value={p.snap.uv} onChange={(e) => p.setSnap({ ...p.snap, uv: e.target.value })} />
        </div>
        <p className="mt-1.5 text-2xs text-text-3">Empty: no step. Holding Ctrl while dragging snaps to these, or to 0.1, 15°, 0.1 and 1/16 of the picture.</p>
        <div role="group" aria-label="Snap to" className="mt-2 flex flex-wrap items-center gap-1.5">
          <span className="text-text-2">Snap to</span>
          {SNAPS.map((s) => (
            <Chip key={s.to} on={p.snap.to === s.to} title={s.title} onClick={() => p.setSnap({ ...p.snap, to: s.to })}>{s.label}</Chip>
          ))}
        </div>
        {p.snap.to === "grid" && (
          <label className="mt-1.5 grid grid-cols-[1fr_4.5rem] items-center gap-1.5">
            Grid size
            <input aria-label="Grid size" inputMode="decimal" className={BOX} value={p.snap.grid} onChange={(e) => p.setSnap({ ...p.snap, grid: e.target.value })} />
          </label>
        )}
        {p.snap.to === "grid" && !((typed(p.snap.grid, 0) ?? 0) > 0) && <p role="status" className="mt-1 text-2xs text-warn">Type a grid size above 0. Until then a move does not snap to the grid.</p>}
        {p.snap.to !== "off" && <p className="mt-1.5 text-2xs text-text-3">Moves only, along the handle dragged. The first selected point is brought there, or the middle of the selected edges or faces.{p.snap.to === "grid" ? "" : " With nothing under the pointer to snap to, the move is as dragged."}</p>}
      </section>
      <section aria-label="Faces, edges and points" className={SECTION}>
        <h3 className={HEAD}>Shape</h3>
        <div className="grid grid-cols-[1fr_4.5rem] items-center gap-1.5">
          <Button type="button" disabled={!idle} onClick={() => mesh && ask(extrude(selection, mode, mesh, boxes.extrude), (made) => (p.setMode("face"), p.setTool("move"), { mode: "face", points: [], faces: made.faces }))} title="Lifts the selected faces the way they look, with new faces around them; then drag them further">Extrude faces by</Button>
          <input aria-label="Extrude distance" inputMode="decimal" className={BOX} value={boxes.extrude} onChange={(e) => setBoxes({ ...boxes, extrude: e.target.value })} />
          <Button type="button" disabled={!idle} onClick={() => mesh && ask(cut(selection, mode, mesh, boxes.cut), (made) => (p.setMode("point"), { mode: "point", points: made.points, faces: [] }))} title="Cuts each selected edge in two, and the faces beside it with it">Cut edges at</Button>
          <input aria-label="Where an edge is cut, 0 to 1" inputMode="decimal" className={BOX} value={boxes.cut} onChange={(e) => setBoxes({ ...boxes, cut: e.target.value })} />
        </div>
        <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
          <Button type="button" disabled={!idle} onClick={() => mesh && ask(weld(selection, mode, mesh, boxes.centre), (made) => (p.setMode("point"), { mode: "point", points: made.points, faces: [] }))} title="Makes the selected points one point">Weld points</Button>
          <label className={CHECK}><input type="checkbox" checked={boxes.centre} onChange={(e) => setBoxes({ ...boxes, centre: e.target.checked })} />at their middle</label>
        </div>
        <div className="mt-1.5 flex flex-wrap gap-1.5">
          <Button type="button" disabled={!idle} onClick={() => face("flip")} title="Turns the selected faces to look the other way">Flip faces</Button>
          <Button type="button" disabled={!idle} onClick={() => face("smooth")} title="Normals shared where the selected faces meet">Smooth</Button>
          <Button type="button" disabled={!idle} onClick={() => face("flat")} title="Each selected face its own normal">Flat</Button>
          <Button type="button" tone="danger" disabled={!idle} onClick={() => face("delete")} title="Deletes the selected faces, and the points only they used (Delete)">Delete faces</Button>
        </div>
      </section>
      {p.more}
      {p.uvs && (
        <section aria-label="UVs of the selected faces" className={SECTION}>
          <h3 className={HEAD}>UVs</h3>
          <Button type="button" tone="ghost" className="mb-1.5" disabled={!mesh || mode !== "face"} onClick={() => mesh && p.setSelection((s) => islands(s, mode, mesh))} title={mode === "face" ? "Every face joined to the selected ones in the picture: up to the edges the picture is cut along" : "In face mode (key 3)"}>Select the whole island</Button>
          <form className="grid grid-cols-[1fr_auto] items-center gap-1.5" onSubmit={(e) => (e.preventDefault(), uvs("move"))}>
            {row("Move UVs by", ["U", "V"], uv.move, (move) => setUv({ ...uv, move }), "0")}
            <Button type="submit" disabled={!idle}>Move</Button>
          </form>
          <form className="mt-1.5 grid grid-cols-[1fr_auto] items-center gap-1.5" onSubmit={(e) => (e.preventDefault(), uvs("scale"))}>
            {row("Scale UVs by", ["U", "V"], uv.scale, (scale) => setUv({ ...uv, scale }), "1")}
            <Button type="submit" disabled={!idle}>Scale</Button>
          </form>
          <form className="mt-1.5 grid grid-cols-[1fr_auto] items-center gap-1.5" onSubmit={(e) => (e.preventDefault(), uvs("turn"))}>
            <input aria-label="Turn UVs by degrees" placeholder="degrees, clockwise" inputMode="decimal" className={BOX} value={uv.turn} onChange={(e) => setUv({ ...uv, turn: e.target.value })} />
            <Button type="submit" disabled={!idle}>Turn</Button>
          </form>
          <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
            <Button type="button" disabled={!idle} onClick={() => uvs("flipU")} title="Mirrors the selected UVs left to right, about their middle">Flip U</Button>
            <Button type="button" disabled={!idle} onClick={() => uvs("flipV")} title="Mirrors the selected UVs top to bottom, about their middle">Flip V</Button>
          </div>
          <label className={cx(CHECK, "mt-1.5")}><input type="checkbox" checked={p.sticky} onChange={(e) => p.setSticky(e.target.checked)} />Keep joined: corners of other faces at the same point and UV go with them</label>
          {mesh && p.uvCorner && <UvCorner mesh={mesh} corner={p.uvCorner} sticky={p.sticky} idle={idle} ask={ask} clear={() => p.setUvCorner(null)} />}
          <p className="mt-1.5 text-2xs text-text-3">U runs to the right and V down, as the client samples the picture. A scale, a turn and a flip go about the middle of the selected UVs.{p.hasPicture ? "" : " No picture is known for this mesh here: the UVs are drawn on an empty square."}</p>
          {uvOut && <p className="mt-1 text-2xs text-text-2">{uvOut}</p>}
        </section>
      )}
      {mesh?.kind === "character" && (
        <section aria-label="Bones and weights" className={SECTION}>
          <h3 className={HEAD}>Bones and weights</h3>
          <p role="status" className="text-text-2">
            {!follows
              ? "Select points to see which bones they follow."
              : follows.same
                ? `${follows.points === 1 ? "This point follows" : `These ${follows.points} points follow`} ${[0, 1, 2].filter((k) => follows.weights[k]! > 0).map((k) => `bone ${follows.bones[k]} by ${fixed(follows.weights[k]!)}`).join(", ") || "no bone"}.`
                : `These ${follows.points} points follow different bones or weights.`}
          </p>
          <form className="mt-1.5 flex flex-col gap-1.5" onSubmit={(e) => (e.preventDefault(), mesh && ask(weightsAsked(selection, mode, mesh, skin.bones, skin.weights, skin.even)))}>
            {row("Bone", ["1", "2", "3"], skin.bones, (bones) => setSkin({ ...skin, bones }), "bone")}
            {row("Weight", ["1", "2", "3"], skin.weights, (weights) => setSkin({ ...skin, weights }), "weight")}
            <label className={CHECK}><input type="checkbox" checked={skin.even} onChange={(e) => setSkin({ ...skin, even: e.target.checked })} />Make them add up to 1</label>
            <div className="flex flex-wrap justify-end gap-1.5">
              <Button type="button" tone="ghost" disabled={!follows} onClick={() => follows && setSkin({ ...skin, bones: follows.bones.map(String), weights: follows.weights.map(fixed) })} title="Fills the boxes with what the first selected point follows">Take from selection</Button>
              <Button type="submit" disabled={!idle}>Set weights</Button>
            </div>
          </form>
          <div role="group" aria-label="Weights that add up to 1" className="mt-2 rounded-sm border border-line bg-bg-2 px-2 py-1.5">
            <p role="status" className="text-text-2">{sums ? sumsWords(sums) : "Select points to see what their weights add up to."}</p>
            <div className="mt-1 flex justify-end">
              <Button type="button" disabled={!idle || !sums} onClick={() => mesh && ask(normalizeAsked(selection, mode, mesh))} title="Scales each selected point's own weights so they add up to 1. Every point keeps its bones and the ratio between its weights; no bone is added or dropped.">Make them add up to 1</Button>
            </div>
            <p className="mt-1 text-2xs text-text-3">The client does not make weights add up to 1 itself. Each point keeps its bones and the ratio between its weights. A file that stores one weight a vertex becomes one that stores three if a point then follows three bones: the change list says so.</p>
          </div>
          <label className="mt-2 flex items-center gap-1.5">
            Show weights of
            <select aria-label="Show the weights of a bone as colours" className={cx(BOX, "w-auto flex-1 text-left")} value={p.heatBone ?? ""} onChange={(e) => p.setHeatBone(e.target.value === "" ? null : Number(e.target.value))}>
              <option value="">no bone</option>
              {bonesOffered(used, p.heatBone).map((b) => (
                <option key={b.bone} value={b.bone}>bone {b.bone} ({b.points} {b.points === 1 ? "point" : "points"})</option>
              ))}
            </select>
          </label>
          <p className="mt-1.5 text-2xs text-text-3">{mesh.bones} bones, numbered from 0 as the file numbers them. A bone given no weight is not followed. Colours run from dark blue (not followed) to red (followed wholly).</p>
        </section>
      )}
      <section aria-label="View" className={SECTION}>
        <h3 className={HEAD}>View</h3>
        <div className="flex flex-wrap gap-1.5">
          {(["solid", "wire", "grid", "textured", "flat", "bounds"] as const).map((k) => (
            <Chip key={k} on={look[k]} disabled={k === "textured" && !p.hasPicture} onClick={() => p.setLook({ ...look, [k]: !look[k] })} title={k === "bounds" ? "The box around what is selected, or around the whole mesh" : k === "flat" ? "Parallel lines stay parallel, as in a drawing" : k === "textured" ? (p.hasPicture ? "The mesh's picture drawn on it" : "No picture is known for this mesh here") : undefined}>
              {k === "flat" ? "Parallel" : k === "textured" ? "Picture" : k[0]!.toUpperCase() + k.slice(1)}
            </Chip>
          ))}
          <Chip on={look.normals} onClick={() => p.setLook({ ...look, normals: !look.normals })} title="A short line from each face corner along its normal, which says how the light falls on it">Show normals</Chip>
          <Chip on={look.backs} onClick={() => p.setLook({ ...look, backs: !look.backs })} title="Draws the back of every face in pink, so that a face turned inside out stands out. The back is told by the order the face's corners go round in, not by its normals.">Show back faces</Chip>
        </div>
        {look.normals && (
          <label className="mt-1.5 grid grid-cols-[1fr_4.5rem] items-center gap-1.5">
            Length of the normals, times
            <input aria-label="Length of the normals" inputMode="decimal" className={BOX} value={normalText} onChange={(e) => {
              setNormalText(e.target.value);
              const long = typed(e.target.value, 1);
              if (long !== null && long > 0) p.setLook({ ...look, normalLength: long });
            }} />
          </label>
        )}
        <div role="group" aria-label="Look from" className="mt-1.5 flex flex-wrap gap-1.5">
          {SIDES.map((side) => (
            <Button key={side} type="button" tone="ghost" onClick={() => p.lookFrom(side)}>{side[0]!.toUpperCase() + side.slice(1)}</Button>
          ))}
        </div>
      </section>
      <section aria-label="What the game's file holds" className="px-3 py-2.5">
        <h3 className={HEAD}>This mesh</h3>
        <p className={size.over ? "text-err" : "text-text-2"}>{size.words}.{view.kind === "character" ? ` ${view.bones} bones.` : view.frames ? ` ${view.frames} vertex ${view.frames === 1 ? "frame" : "frames"}, which every edit keeps in step.` : ""}</p>
        <p className="mt-1 text-text-2">{view.done === 0 ? "No step in effect." : `${view.done} of ${view.steps.length} steps in effect${view.changed ? ", not in the client's change list yet" : ""}.`}</p>
        <div role="status" className="mt-1 flex flex-col gap-0.5">
          {p.said && <span className="text-warn">{p.said}</span>}
          {p.failure && mesh && <span className="text-err">{p.failure}</span>}
          {view.unkept && <span className="text-warn">{view.unkept}</span>}
          {view.notes.map((n) => (
            <span key={n} className="text-text-2">{n}</span>
          ))}
        </div>
      </section>
    </aside>
  );
}
