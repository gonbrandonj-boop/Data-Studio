// The editing view of a model document: points, edges and faces selected in a 3D view and moved, turned, scaled,
// extruded, cut, deleted, welded and flipped; UVs moved in a UV view beside it; a character mesh's weights set; the
// picture it wears painted with a brush, on the model or in the UV view (a document of its own, paint_doc.rs).
// Every edit is one step of the document (mesh_doc_edit.rs), made in Rust and drawn from what it answers; the
// document's own panel (MeshEdit) keeps the steps, the change list and the files. It lies over its tab's pane, and
// that tab's keys are its own while it is open.

import { useCallback, useEffect, useMemo, useRef, useState, type RefObject } from "react";
import { createPortal } from "react-dom";
import { Keyboard, Redo2, Undo2, X } from "lucide-react";
import { api, errorMessage } from "../../../lib/api";
import { meshDocApi, type MeshDocView } from "../../../lib/legacy/meshDocApi";
import { OPEN_WINDOW, controlKeeps, keyboardAt, meshAction, shown, useModelKeys, type ModelAction } from "../../../lib/modelKeys";
import { Button, IconButton, cx } from "../../../components/ui/primitives";
import { useFront } from "../../../components/paneFocus";
import { TYPING, canRedo, canUndo, keyAct } from "../meshDoc";
import { KeysDialog } from "../scene/KeysDialog";
import { EditViewport, type ViewportHandle } from "./EditViewport";
import { Chip, EditorAside, type Snap, type Then } from "./EditorAside";
import type { M34, Steps, Tool } from "./gizmo";
import { faceOp, typed, type Asked, type MeshOp } from "./ops";
import type { Brush } from "./paint";
import { PaintAside } from "./PaintAside";
import type { Look, Picture } from "./scene";
import type { Report } from "./seen";
import { ToolsPanel } from "./ToolsPanel";
import { useMeshTools } from "./useMeshTools";
import { NOTHING, everything, facesOf, kept, words, type Mode, type Selection } from "./select";
import { heatOf } from "./skin";
import { usePaint } from "./usePaint";
import { UvPane } from "./UvPane";
import { asPairs, cornerIndex, type M23 } from "./uv";
import { drawnOf, readMesh, type SourceMesh } from "./wire";

const MODES: { mode: Mode; label: string; action: ModelAction }[] = [
  { mode: "point", label: "Points", action: "points" },
  { mode: "edge", label: "Edges", action: "edges" },
  { mode: "face", label: "Faces", action: "faces" },
];
const TOOLS: { tool: Tool; label: string; action: ModelAction }[] = [
  { tool: "select", label: "Select", action: "select" },
  { tool: "move", label: "Move", action: "move" },
  { tool: "turn", label: "Turn", action: "turn" },
  { tool: "scale", label: "Scale", action: "scale" },
];

/** A mesh that is no model document's own: an object's mesh in a scene. The editing view reads it and makes its
 *  steps through this, and the scene keeps the steps. */
export interface MeshSource {
  mesh: () => Promise<ArrayBuffer>;
  /** `notes` and `review`: what the edit says of its own result and what it did to seams, weights and frames. */
  edit: (ids: number, op: MeshOp) => Promise<{ doc: MeshDocView; points: number[]; faces: number[]; notes?: string[]; review?: string[] }>;
  /** What `op` would make, with nothing made (seen.ts `readLooked` reads it). */
  editSeen: (ids: number, op: MeshOp) => Promise<ArrayBuffer>;
  /** What the mesh is checked for, as it is. */
  check: () => Promise<Report>;
  /** The picture the mesh is drawn with; null: none. */
  picture: Picture | null;
  /** More that is done with the selected faces, as buttons beside Done. */
  actions?: { label: string; title: string; run: (faces: number[]) => void }[];
  /** Said beside the numbers when the mesh is drawn elsewhere turned, scaled or mirrored (an object of a scene):
   *  the editing view works in the mesh's own axes. */
  placed?: string | null;
}

interface Props {
  view: MeshDocView;
  /** A change of the document is being made. */
  busy: boolean;
  /** Makes a change of the document, one at a time, and says whether it was made; refused, the reason is a message. */
  change: (what: () => Promise<MeshDocView | null>) => Promise<boolean>;
  undo: () => void;
  redo: () => void;
  onClose: () => void;
  /** The tab's pane, which the editing view lies over. */
  root?: RefObject<HTMLElement | null>;
  /** The tab's own view of the model and which of its pictures this mesh is drawn with; null: none is known. */
  modelId: number;
  texture: number | null;
  /** The tab's own name: the picture's document is opened for it, and goes when the tab does. */
  holder: string;
  /** Given, the mesh is read and changed through it and not as the model document `view.docId`. Such a mesh's
   *  picture is not painted here: it is a file the scene only names. */
  source?: MeshSource;
}

/** A step's size typed into a box: above 0, or none. */
const stepOf = (text: string): number | null => {
  const n = typed(text, 0);
  return n !== null && n > 0 ? n : null;
};

export function MeshEditor({ view, busy, change, undo: undoMesh, redo: redoMesh, onClose, root, modelId, texture, holder, source }: Props) {
  const from = useRef(source);
  from.current = source;
  const [mesh, setMesh] = useState<SourceMesh | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [mode, setMode] = useState<Mode>("face");
  const [tool, setTool] = useState<Tool>("select");
  const [selection, setSelection] = useState<Selection>(NOTHING);
  const [look, setLook] = useState<Look>({ solid: true, wire: true, grid: true, textured: true, flat: false, bounds: false, normals: false, normalLength: 1, backs: false });
  const [seenOnly, setSeenOnly] = useState(true);
  /** A drag on nothing draws an outline round what to select, and not a box. */
  const [lasso, setLasso] = useState(false);
  const [snap, setSnap] = useState<Snap>({ move: "", turn: "", scale: "", uv: "", to: "off", grid: "0.1" });
  const [dragging, setDragging] = useState<string | null>(null);
  const [said, setSaid] = useState<string | null>(null);
  const [uvs, setUvs] = useState(false);
  const [sticky, setSticky] = useState(true);
  /** The one UV corner chosen in the UV view, as the document names it: `[face id, place in the face]`. */
  const [uvCorner, setUvCorner] = useState<[number, number] | null>(null);
  const [heatBone, setHeatBone] = useState<number | null>(null);
  const [filePicture, setPicture] = useState<Picture | null>(null);
  const [painting, setPainting] = useState(false);
  const [brush, setBrush] = useState<Brush>({ size: 12, hardness: 0.8, strength: 1, colour: [255, 255, 255, 255] });
  const paint = usePaint(painting, modelId, texture, holder, brush, (colour) => setBrush((b) => ({ ...b, colour })));
  // A picture being painted is drawn as its document has it; the file's own otherwise.
  const picture = paint.canvas ?? (source ? source.picture : filePicture);
  // While the brush is taken up, the history keys and buttons are the picture's.
  const [undo, redo] = painting ? [paint.undo, paint.redo] : [undoMesh, redoMesh];
  const viewport = useRef<ViewportHandle | null>(null);
  const front = useFront();
  const bound = useModelKeys();
  const [choosingKeys, setChoosingKeys] = useState(false);
  /** What the last edit said and did, and the revision it left the document at. */
  const [last, setLast] = useState<{ revision: number; notes: string[]; review: string[] } | null>(null);

  // The mesh is read again whenever the document shows something else. What is selected stays selected by id,
  // unless the ids started anew (a mesh from a model file, the document started over).
  const after = useRef<ReturnType<Then>>(null);
  useEffect(() => {
    let gone = false;
    (from.current ? from.current.mesh() : meshDocApi.mesh(view.docId))
      .then((buf) => {
        if (gone) return;
        const next = readMesh(buf);
        setFailure(null);
        setMesh((was) => {
          const made = after.current;
          after.current = null;
          setSelection((s) => {
            if (was && was.ids !== next.ids) return NOTHING;
            if (made) return kept(made.mode === "point" ? { ...NOTHING, points: made.points } : { ...NOTHING, faces: made.faces }, next);
            return kept(s, next);
          });
          return next;
        });
      })
      .catch((e) => !gone && setFailure(errorMessage(e)));
    return () => void (gone = true);
  }, [view.docId, view.revision]);
  const drawn = useMemo(() => (mesh ? drawnOf(mesh) : null), [mesh]);

  // The picture the tab's own view draws this mesh with: drawn on it here too, and behind its UVs.
  useEffect(() => {
    let gone = false;
    setPicture(null);
    if (texture !== null) void api.modelTexture(modelId, texture).then((t) => !gone && setPicture({ width: t.width, height: t.height, rgba: t.rgba }), () => undefined);
    return () => void (gone = true);
  }, [modelId, texture]);

  const steps: Steps = useMemo(() => ({ move: stepOf(snap.move), turnDegrees: stepOf(snap.turn), scale: stepOf(snap.scale) }), [snap]);
  const heat = useMemo(() => (mesh && heatBone !== null && mesh.kind === "character" ? heatOf(mesh, heatBone) : null), [mesh, heatBone]);
  // The UV view shows faces: with points or edges selected, the faces they make up.
  const uvSelection = useMemo(() => (!mesh || mode === "face" ? selection : { ...NOTHING, faces: facesOf(selection, mode, mesh) }), [mesh, mode, selection]);
  // A corner is chosen only while its face is selected and in the mesh.
  const corner = uvs && mesh && uvCorner && uvSelection.faces.includes(uvCorner[0]) && cornerIndex(mesh, uvCorner) !== null ? uvCorner : null;

  /** Makes `op` a step. `then`: what is selected once it is made, from what the step answers. */
  const make = useCallback(
    (op: MeshOp, then?: Then): Promise<boolean> => {
      if (!mesh) return Promise.resolve(false);
      const ids = mesh.ids;
      setSaid(null);
      return change(async () => {
        const made = await (from.current ? from.current.edit(ids, op) : meshDocApi.edit(view.docId, ids, op));
        after.current = then?.(made) ?? null;
        setLast({ revision: made.doc.revision, notes: made.notes ?? [], review: made.review ?? [] });
        return made.doc;
      });
    },
    [mesh, change, view.docId],
  );
  const tools = useMeshTools({
    mesh, mode, selection, busy, make, setMode,
    seen: (ids, op) => (from.current ? from.current.editSeen(ids, op) : meshDocApi.editSeen(view.docId, ids, op)),
    check: () => (from.current ? from.current.check() : meshDocApi.check(view.docId)),
  });
  /** Makes what a button asked for, or says why it cannot be asked. A move, turn or scale takes its surroundings
   *  along while soft editing is on. */
  const ask = (asked: Asked, then?: Then) => {
    const now = "op" in asked && asked.op.op === "transform" ? tools.soften(asked.op) : asked;
    if ("why" in now) return setSaid(now.why);
    void make(now.op, then);
  };
  const transform = (m: M34, how: "move" | "turn" | "scale", points: number[]) => {
    const now = tools.soften({ op: "transform", points, m, how });
    if ("why" in now) return (setSaid(now.why), Promise.resolve(false));
    return make(now.op);
  };
  const moveUvs = (m: M23, corners: number[]) => (mesh ? make({ op: "uv", corners: asPairs(mesh, corners), m }) : Promise.resolve(false));
  const select = (next: Selection | ((was: Selection) => Selection)) => {
    setSelection(next);
    setSaid(null);
  };

  // The tab's keys while the editing view is open (lib/modelKeys.ts). A text box keeps its own, a control
  // keeps Tab, Enter and Space, and any window over the page keeps them all.
  const keys = useRef({ ask, undo, redo, mesh, mode, selection, bound, choosingKeys, tools, painting, busy: painting ? paint.busy : busy });
  keys.current = { ask, undo, redo, mesh, mode, selection, bound, choosingKeys, tools, painting, busy: painting ? paint.busy : busy };
  const layer = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const at = e.target instanceof Element ? e.target : null;
      const inside = e.target === document.body || (!!at && !!layer.current?.contains(at));
      if (!front() || !inside || e.defaultPrevented || document.querySelector(OPEN_WINDOW)) return;
      const typing = !!at?.closest(TYPING) || at instanceof HTMLSelectElement;
      const k = keys.current;
      if (k.choosingKeys) return;
      const history = keyAct(e, typing);
      if (history) {
        e.preventDefault();
        e.stopImmediatePropagation();
        if (!k.busy) k[history]();
        return;
      }
      if (typing || controlKeeps(e, keyboardAt(at, document.body))) return;
      const action = meshAction(e, k.bound);
      const [toMode, toTool] = [MODES.find((m) => m.action === action), TOOLS.find((t) => t.action === action)];
      if (toMode) setMode(toMode.mode);
      else if (toTool) setTool(toTool.tool);
      else if (action === "selectAll" && k.mesh) setSelection(everything(k.mode, k.mesh));
      else if (action === "frame") viewport.current?.frame();
      else if (action === "uvs") setUvs((on) => !on);
      else if (action === "paint") (k.tools.take(null), setPainting((on) => !on && !from.current));
      else if (action === "lasso") setLasso((on) => !on);
      else if (action === "remove" &&!k.busy && k.mesh) k.ask(faceOp(k.selection, k.mode, k.mesh, "delete"));
      else if (action === "knife" || action === "inset" || action === "bevel" || action === "loopCut") {
        // The brush and a mesh tool are not in the hand together.
        if (k.painting || !k.mesh) return;
        k.tools.take(k.tools.taken === action ? null : action);
      } else if (action === "soft") k.tools.setSoft({ ...k.tools.soft, on: !k.tools.soft.on });
      else if (action === "apply") {
        // With no edit taken up, Enter is whatever it is elsewhere.
        if (!k.tools.enter()) return;
      } else if (action === "takeBack") {
        if (!k.tools.back()) return;
      } else if (action === "letGo") {
        // A press held in a view takes Escape itself: it drops its drag or takes its stroke back.
        if (layer.current?.querySelector("[data-pressed]")) return;
        // One thing at a time: the cut being drawn, then the tool taken up, then what is selected.
        if (!k.tools.escape()) setSelection(NOTHING);
      } else return;
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // It lies over its tab's pane, which is made the place it is laid out in for as long as it is open.
  const [over, setOver] = useState<HTMLElement | null>(null);
  useEffect(() => {
    const pane = root?.current ?? null;
    if (!pane) return setOver(document.body);
    const was = pane.style.position;
    pane.style.position = "relative";
    setOver(pane);
    return () => void (pane.style.position = was);
  }, [root]);
  const read = !!mesh;
  useEffect(() => layer.current?.querySelector<HTMLElement>("[data-edit-viewport]")?.focus(), [over, read]);

  const name = view.title.split(/[\\/]/).pop();
  const body = (
    <div ref={layer} role="region" aria-label={`Edit the points and faces of ${view.title}`} data-mesh-editor={view.docId} className={cx("z-20 flex flex-col bg-bg-0 text-xs text-text-1", over === document.body ? "fixed inset-0" : "absolute inset-0")}>
      <div className="flex min-h-10 flex-wrap items-center gap-2 border-b border-line bg-bg-1 px-3 py-1.5">
        <span className="mr-1 min-w-0 truncate font-semibold text-text-0" title={view.title}>{name}</span>
        <div role="group" aria-label="What is selected" className="flex items-center gap-1">
          {MODES.map((m) => (
            <Chip key={m.mode} on={mode === m.mode} title={`Select ${m.label.toLowerCase()} (${shown(bound[m.action])})`} onClick={() => (setMode(m.mode), setSaid(null))}>{m.label}</Chip>
          ))}
        </div>
        <div role="group" aria-label="What a drag selects with" className="flex items-center gap-1">
          <Chip on={!lasso} title={`A drag on nothing selects what lies wholly in a box (${shown(bound.lasso)} switches)`} onClick={() => setLasso(false)}>Box</Chip>
          <Chip on={lasso} title={`A drag on nothing draws an outline, and selects what lies wholly inside it (${shown(bound.lasso)} switches)`} onClick={() => setLasso(true)}>Lasso</Chip>
        </div>
        <div role="group" aria-label="Tool" className="flex items-center gap-1">
          {TOOLS.map((t) => (
            <Chip key={t.tool} on={tool === t.tool} title={`${t.label} (${shown(bound[t.action])})`} onClick={() => setTool(t.tool)}>{t.label}</Chip>
          ))}
        </div>
        <Chip on={uvs} title={`Shows where each face takes its picture from, beside the 3D view (${shown(bound.uvs)})`} onClick={() => setUvs(!uvs)}>UVs</Chip>
        {!source && <Chip on={painting} title={`A brush on the picture this mesh wears: drag on the model, or on the picture in the UV view (${shown(bound.paint)})`} onClick={() => (tools.take(null), setPainting(!painting))}>Paint</Chip>}
        <div role="group" aria-label="History" className="flex items-center gap-0.5">
          {painting ? (
            <>
              <IconButton icon={Undo2} label="Undo the last stroke (Ctrl+Z)" disabled={paint.busy || !paint.doc || paint.doc.done === 0} onClick={undo} />
              <IconButton icon={Redo2} label="Make the undone stroke again (Ctrl+Y)" disabled={paint.busy || !paint.doc || paint.doc.done >= paint.doc.steps} onClick={redo} />
            </>
          ) : (
            <>
              <IconButton icon={Undo2} label="Undo the last step (Ctrl+Z)" disabled={busy || !canUndo(view)} onClick={undo} />
              <IconButton icon={Redo2} label="Make the undone step again (Ctrl+Y)" disabled={busy || !canRedo(view)} onClick={redo} />
            </>
          )}
        </div>
        <span role="status" className="min-w-0 flex-1 truncate text-text-2 tabular">{dragging ?? (mesh ? words(selection, mode) : "")}</span>
        {mesh &&
          source?.actions?.map((a) => (
            <Button key={a.label} type="button" disabled={busy} title={a.title} onClick={() => a.run(facesOf(selection, mode, mesh))}>{a.label}</Button>
          ))}
        <IconButton icon={Keyboard} label="Keys of the model editor" onClick={() => setChoosingKeys(true)} />
        <Button type="button" icon={X} onClick={onClose} title="Back to the model's page: its steps stay in the document">Done</Button>
      </div>
      <div className="flex min-h-0 flex-1">
        <div className="relative min-h-0 min-w-0 flex-1">
          {mesh && drawn ? (
            <EditViewport mesh={mesh} drawn={drawn} mode={mode} tool={painting || tools.knife ? "select" : tool} selection={selection} look={look} steps={steps} snapTo={snap.to} grid={stepOf(snap.grid)} lasso={lasso} seenOnly={seenOnly} picture={picture} pictureAt={paint.at} paint={paint.painter} heat={heat} busy={busy} onSelect={select} onTransform={transform} onDragging={setDragging} would={painting ? null : tools.looked.lines} knife={painting ? null : tools.knife} onKnife={tools.onKnife} onDragStep={tools.setDrag} handle={viewport} label={`3D view of ${view.title}`} />
          ) : (
            <div role="status" className="p-4 text-text-2">{failure ?? "Reading the mesh…"}</div>
          )}
          <div className="pointer-events-none absolute bottom-2 left-3 right-3 text-2xs text-text-3">{painting ? "Drag paints on the model's picture. Middle button or Alt+drag turns the view, right button moves it, the wheel zooms. Esc takes a stroke back while it is drawn." : tools.knife ? "The knife: click the places the cut passes, on points and edges; Ctrl+click takes the middle of an edge. Enter cuts, Backspace takes the last place back, Esc drops the cut, then the knife. Middle button or Alt+drag turns the view, right button moves it, the wheel zooms." : `Click selects, Shift adds, Ctrl switches; drag ${lasso ? "an outline round" : "a box over"} several. Alt+click on an edge selects its loop, Ctrl+Alt+click its ring. Middle button or Alt+drag turns the view, right button moves it, the wheel zooms. Esc drops a drag.`}</div>
        </div>
        {uvs && mesh && (
          <div className="relative min-h-0 min-w-0 flex-1 border-l border-line">
            <UvPane mesh={mesh} selection={uvSelection} picture={picture} pictureAt={paint.at} paint={paint.painter} sticky={sticky} step={stepOf(snap.uv)} busy={busy} onSelect={(next) => (setMode("face"), select(next))} onMove={moveUvs} corner={corner} onCorner={setUvCorner} onDragging={setDragging} label={`UVs of ${view.title}`} />
          </div>
        )}
        <EditorAside top={painting ? <PaintAside paint={paint} brush={brush} setBrush={setBrush} /> : null} more={painting ? null : <ToolsPanel t={tools} mesh={mesh} idle={!busy && !!mesh} bound={bound} last={last && last.revision === view.revision ? last : null} pick={(to, next) => (setMode(to), select(next))} />} view={view} mesh={mesh} mode={mode} selection={selection} setSelection={select} setMode={setMode} setTool={setTool} idle={!busy && !!mesh} ask={ask} look={look} setLook={setLook} seenOnly={seenOnly} setSeenOnly={setSeenOnly} snap={snap} setSnap={setSnap} uvs={uvs} uvCorner={corner} setUvCorner={setUvCorner} sticky={sticky} setSticky={setSticky} hasPicture={!!picture} heatBone={heatBone} setHeatBone={setHeatBone} said={said} failure={failure} placed={source?.placed ?? null} frame={() => viewport.current?.frame()} lookFrom={(side) => viewport.current?.lookFrom(side)} />
      </div>
    </div>
  );
  return (
    <>
      {over && createPortal(body, over)}
      {choosingKeys && createPortal(<KeysDialog onClose={() => setChoosingKeys(false)} />, document.body)}
    </>
  );
}
