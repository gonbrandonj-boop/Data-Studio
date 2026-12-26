// The state of the editing view's mesh tools (tools.ts): which one is taken up and what its boxes hold, the cut a
// knife is drawing, how a move takes its surroundings along, what the mesh was checked for, and what the last edit
// said. An edit that is taken up is shown before it is made: the studio is asked what it would make
// (mesh_doc_edit.rs `would_edit`), and what would be new is drawn over the mesh. Applying it makes one step.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { errorMessage } from "../../../lib/api";
import type { Then } from "./EditorAside";
import type { M34 } from "./gizmo";
import { knifeWords } from "./knife";
import type { Asked, Falloff, KnifeAt, MeshOp } from "./ops";
import { newEdges, readLooked, type Report, type Said } from "./seen";
import type { Mode, Selection } from "./select";
import { TOOLS, knifeAsked, softened, startOf, startRadius, toolAsked, toolOf, type Soft, type ToolId, type Value } from "./tools";
import type { SourceMesh } from "./wire";

/** How long the boxes and the selection rest before the studio is asked what the edit would make. */
export const LOOK_AFTER_MS = 140;

export type Taken = ToolId | "knife";
export interface SoftNow extends Soft { on: boolean }
export interface DragStep { m: M34; how: "move" | "turn" | "scale"; points: number[] }

/** What is known of the edit that is taken up. `lines`: what it would add or move, to draw. `why`: why it cannot be
 *  asked or made. `waiting`: the studio has not answered for what is asked now. */
export interface Looked { lines: Float32Array | null; said: Said | null; why: string | null; waiting: boolean }
const NOT_LOOKED: Looked = { lines: null, said: null, why: null, waiting: false };

export interface Checked { report: Report | null; failure: string | null; busy: boolean; open: boolean }

interface Needs {
  mesh: SourceMesh | null;
  mode: Mode;
  selection: Selection;
  /** A step is being made. */
  busy: boolean;
  /** Makes `op` one step; `then`: what is selected once it is made. Answers whether it was made. */
  make: (op: MeshOp, then?: Then) => Promise<boolean>;
  /** Asks the studio what `op` would make of the mesh with the ids number `ids`, with nothing made. */
  seen: (ids: number, op: MeshOp) => Promise<ArrayBuffer>;
  check: () => Promise<Report>;
  setMode: (mode: Mode) => void;
}

export function useMeshTools(n: Needs) {
  const { mesh, mode, selection, busy, make } = n;
  const [taken, setTaken] = useState<Taken | null>(null);
  const [values, setValues] = useState<Partial<Record<ToolId, Record<string, Value>>>>({});
  const [path, setPath] = useState<KnifeAt[]>([]);
  const [soft, setSoft] = useState<SoftNow>({ on: false, radius: "", falloff: "smooth" as Falloff, joined: false });
  const [drag, setDrag] = useState<DragStep | null>(null);
  const [looked, setLooked] = useState<Looked>(NOT_LOOKED);
  const [told, setTold] = useState<string | null>(null);
  const [checked, setChecked] = useState<Checked>({ report: null, failure: null, busy: false, open: false });
  const needs = useRef(n);
  needs.current = n;

  const boxes = taken && taken !== "knife" ? (values[taken] ?? startOf(toolOf(taken))) : null;
  /** The edit taken up, as it would be asked now; null: none is taken up, or the knife has too few places yet. */
  const asked: Asked | null = useMemo(() => {
    if (!mesh || !taken) return null;
    if (taken === "knife") return path.length >= 2 ? knifeAsked(path) : null;
    return toolAsked(taken, values[taken] ?? startOf(toolOf(taken)), selection, mode, mesh);
  }, [mesh, taken, values, path, selection, mode]);
  /** A handle dragged with soft editing on: what the drag would do so far. */
  const dragged: Asked | null = useMemo(() => (drag && soft.on ? softened({ op: "transform", points: drag.points, m: drag.m, how: drag.how }, soft) : null), [drag, soft]);
  const shown = dragged ?? asked;

  // The studio is asked once what is shown has rested a moment; an answer to what is no longer shown is dropped.
  useEffect(() => {
    if (!mesh || !shown) return setLooked(NOT_LOOKED);
    if ("why" in shown) return setLooked({ ...NOT_LOOKED, why: shown.why });
    let gone = false;
    setLooked((was) => ({ ...was, why: null, waiting: true }));
    const timer = setTimeout(() => {
      needs.current
        .seen(mesh.ids, shown.op)
        .then((buf) => {
          if (gone) return;
          const got = readLooked(buf, mesh.revision, mesh.ids);
          setLooked({ lines: newEdges(mesh, got.mesh), said: got.said, why: null, waiting: false });
        })
        .catch((e) => !gone && setLooked({ ...NOT_LOOKED, why: errorMessage(e) }));
    }, LOOK_AFTER_MS);
    return () => {
      gone = true;
      clearTimeout(timer);
    };
  }, [mesh, shown]);

  // A cut is drawn on the mesh as it is: another step, or an undo, and its places mean nothing.
  useEffect(() => setPath([]), [mesh]);
  useEffect(() => setTold(null), [mesh, taken, selection, mode]);

  const take = useCallback((next: Taken | null) => {
    setTaken(next);
    setPath([]);
    const spec = next && next !== "knife" ? toolOf(next) : null;
    // A tool that works on one kind of thing brings its mode with it.
    if (spec?.id === "face") needs.current.setMode("point");
    else if (spec?.id === "mirror") needs.current.setMode("face");
    else if (spec && ["bevel", "bridge", "fill", "hard", "softEdge"].includes(spec.id) && needs.current.mode === "face") needs.current.setMode("edge");
  }, []);
  const setBox = useCallback((id: ToolId, key: string, value: Value) => setValues((was) => ({ ...was, [id]: { ...(was[id] ?? startOf(toolOf(id))), [key]: value } })), []);

  /** Makes the edit taken up one step. */
  const apply = useCallback(() => {
    if (!taken || !asked || busy) return;
    if ("why" in asked) return setTold(asked.why);
    const shows = taken === "knife" ? "point" : toolOf(taken).shows;
    const then: Then = (made) => {
      if (shows === "face" && made.faces.length) return (needs.current.setMode("face"), { mode: "face", points: [], faces: made.faces });
      if (shows === "point" && made.points.length) return (needs.current.setMode("point"), { mode: "point", points: made.points, faces: [] });
      return null;
    };
    void make(asked.op, then).then((ok) => {
      if (!ok) return;
      // The knife stays in the hand for the next cut; another tool is put down, so that Enter does not make it twice.
      if (taken === "knife") setPath([]);
      else setTaken(null);
    });
  }, [taken, asked, busy, make]);

  /** A click of the knife. */
  const onKnife = useCallback((place: KnifeAt | null) => {
    if (!place) return setTold("Nothing of the mesh is under the pointer: click a point or an edge.");
    setTold(null);
    setPath((was) => {
      const next = [...was, place];
      const cut = next.length >= 2 ? knifeAsked(next) : null;
      if (cut && "why" in cut) {
        setTold(cut.why);
        return was;
      }
      return next;
    });
  }, []);

  /** Escape: drops what is being done, one thing at a time. False: nothing was. */
  const escape = useCallback((): boolean => {
    if (taken === "knife" && path.length) return (setPath([]), true);
    if (taken) return (setTaken(null), true);
    return false;
  }, [taken, path]);
  /** Enter: makes the edit taken up. False: none is. */
  const enter = useCallback((): boolean => {
    if (!taken) return false;
    apply();
    return true;
  }, [taken, apply]);
  /** Backspace: takes the knife's last place back. False: there is none. */
  const back = useCallback((): boolean => {
    if (taken !== "knife" || !path.length) return false;
    setPath((was) => was.slice(0, -1));
    return true;
  }, [taken, path]);

  // A drag is followed only while it takes its surroundings along: nothing else is asked of the studio for it.
  const softOn = useRef(false);
  softOn.current = soft.on;
  const dragStep = useCallback((step: DragStep | null) => {
    if (softOn.current || !step) setDrag(step);
  }, []);

  const turnSoft = useCallback((next: SoftNow) => setSoft(next.on && !next.radius.trim() && needs.current.mesh ? { ...next, radius: startRadius(needs.current.mesh) } : next), []);
  /** A move, turn or scale as it is made now: with its surroundings when soft editing is on. */
  const soften = useCallback((op: Extract<MeshOp, { op: "transform" }>): Asked => softened(op, soft.on ? soft : null), [soft]);

  // The check is of the mesh as it is: once asked for, it is made again whenever the mesh changes.
  const runCheck = useCallback(() => {
    setChecked((was) => ({ ...was, open: true, busy: true, failure: null }));
    needs.current.check().then(
      (report) => setChecked({ report, failure: null, busy: false, open: true }),
      (e) => setChecked({ report: null, failure: errorMessage(e), busy: false, open: true }),
    );
  }, []);
  const open = checked.open;
  const first = useRef(true);
  useEffect(() => {
    if (first.current) return void (first.current = false);
    if (open && mesh) runCheck();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mesh]);
  const closeCheck = useCallback(() => setChecked({ report: null, failure: null, busy: false, open: false }), []);

  return {
    taken, take, boxes, setBox, asked, looked: shown ? looked : NOT_LOOKED, told, apply,
    knife: taken === "knife" ? path : null, knifeSays: taken === "knife" ? knifeWords(path) : null, onKnife, back,
    soft, setSoft: turnSoft, soften, setDrag: dragStep,
    checked, runCheck, closeCheck,
    escape, enter,
    tools: TOOLS,
  };
}
export type MeshTools = ReturnType<typeof useMeshTools>;
