// A scene being built, in a tab of its own: a model's source project of several objects (scene_doc.rs). It belongs
// to no client and needs no project of the studio. The objects are listed at the left, drawn in the middle and set
// in numbers at the right; an object's mesh is edited in the editing view of points, edges and faces, laid over
// this page. Every change is one step of the scene, made by the studio; this page keeps what is selected and how
// the view is drawn, and nothing else.

import { useCallback, useEffect, useMemo, useRef, useState, type Dispatch, type SetStateAction } from "react";
import { createPortal } from "react-dom";
import { Keyboard, Redo2, Save, Undo2 } from "lucide-react";
import { api, errorMessage } from "../../../lib/api";
import { sceneApi, type Axes, type BuiltSaid, type Change, type SceneOp, type SceneStepped, type SceneView } from "../../../lib/legacy/sceneApi";
import { OPEN_WINDOW, controlKeeps, keyboardAt, sceneAction, shown, useKeyboardBack, useModelKeys } from "../../../lib/modelKeys";
import { changeHeld, held, heldOnce, whileMade } from "../../../lib/held";
import { ASKS, useSaver } from "../../../lib/savers";
import { useHeld } from "../../../lib/useKept";
import { useApp } from "../../../stores/app";
import { IconButton, cx } from "../../../components/ui/primitives";
import { useFront } from "../../../components/paneFocus";
import { ViewPng } from "../ViewPng";
import { TYPING, keyAct } from "../meshDoc";
import { BOX, Chip } from "../edit3d/EditorAside";
import type { Steps, Tool } from "../edit3d/gizmo";
import { MeshEditor, type MeshSource } from "../edit3d/MeshEditor";
import { typed } from "../edit3d/ops";
import type { Picture, ViewName } from "../edit3d/scene";
import type { SourceMesh } from "../edit3d/wire";
import { noteScene, noteTyped } from "./actions";
import { KeysDialog } from "./KeysDialog";
import { ADD_START, AddPanel, ObjectPanel, Section, type Adding } from "./ObjectPanel";
import { Outliner } from "./Outliner";
import { NO_NAMES, ScenePanel, saveScene, type TypedNames } from "./ScenePanel";
import { SceneViewport, type SceneViewportHandle } from "./SceneViewport";
import { drawnIds, meshViewOf, placedWords, selectionWords, stillThere, typedNotMade, type Asked, type TypedNumbers } from "./sceneRules";
import { StackPanel, type Looked } from "./StackPanel";
import { builtOf, curveStill, readBuilt, stackStill, type TypedCurve, type TypedStack } from "./stackRules";
import type { StageLook } from "./stage";

const TOOLS: { tool: Tool; label: string }[] = [{ tool: "select", label: "Select" }, { tool: "move", label: "Move" }, { tool: "turn", label: "Turn" }, { tool: "scale", label: "Scale" }];
const SIDES: ViewName[] = ["front", "back", "left", "right", "top", "bottom"];
/** The steps after which what the step made is what is selected. */
const SELECTS_WHAT_IT_MADE = new Set<SceneOp["op"]>(["addPrimitive", "addGroup", "curveAdd", "duplicate", "group", "merge", "split"]);
/** How long the boxes of a modifier rest before what they hold is built to be looked at, in milliseconds. */
const LOOK_AFTER = 140;
/** Said of a change that was asked for while another was being made. */
const NOT_YET = "Another change was still being made, so this one was not. Ask for it again.";
/** The mesh files of the game a scene takes in. */
const MESH_FILES = ["3do", "3dc"];

const stepOf = (text: string): number | null => {
  const n = typed(text, 0);
  return n !== null && n > 0 ? n : null;
};

/** The changes of a scene, one after another: whether one is being made, the last one asked for, and the scene as the
 *  studio last answered it, also before the page is drawn with it. Held with the tab, so that one shown again while a
 *  change is still being made waits for it like the one that asked. */
interface Turn { working: { current: boolean }; line: { current: Promise<unknown> }; latest: { current: SceneView | null } }
const turnOf = (tabKey: string): Turn => heldOnce(`${tabKey}:turn`, () => ({ working: { current: false }, line: { current: Promise.resolve() }, latest: { current: null } }));

/** `useHeld` for the scene's tab: still there when the tab is shown again, let go when it is closed. A step that is
 *  made after another tab was put in front changes what is held, so the tab does not come back with what was typed for
 *  it and used; and a tab that is back before the step was made takes what is held once it was. */
function useSceneHeld<T>(tabKey: string, part: string, initial: T): [T, Dispatch<SetStateAction<T>>] {
  const key = `${tabKey}:${part}`;
  const [value, setValue] = useHeld(key, initial);
  const shown = useRef(true);
  useEffect(() => {
    shown.current = true;
    void turnOf(tabKey).line.current.then(() => shown.current && held.has(key) && setValue(held.get(key) as T));
    return () => void (shown.current = false);
  }, [tabKey, key, setValue]);
  const set = useCallback((next: SetStateAction<T>) => (shown.current ? setValue(next) : changeHeld(key, next)), [key, setValue]);
  return [value, set];
}

export default function SceneTab({ tabKey, docId }: { tabKey: string; docId: number }) {
  const [view, setView] = useState<SceneView | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [{ working, line, latest }] = useState(() => turnOf(tabKey));
  const [busy, setBusy] = useState(working.current);
  useKeyboardBack(busy);
  const [said,setSaid] = useState<string | null>(null);
  // What is selected is held with what is typed: numbers typed over an object show while it is the active one.
  const [selection, setSelection] = useSceneHeld<number[]>(tabKey, "selection", []);
  const [tool, setTool] = useState<Tool>("select");
  // Which axes a drag goes along, and the steps it snaps to, are settings somebody made: they are still there when
  // the tab is shown again, like what is typed.
  const [axes, setAxes] = useSceneHeld<Axes>(tabKey, "axes", "world");
  const [look, setLook] = useState<StageLook>({ wire: true, grid: true, textured: true, flat: false });
  const [snap, setSnap] = useSceneHeld(tabKey, "snap", { move: "", turn: "", scale: "" });
  const [only, setOnly] = useState<number[] | null>(null);
  // The object whose name is being typed, and the names that were typed and refused: a box that was left open with
  // a name that was not given is open with that name when the tab is back.
  const [renaming, setRenaming] = useSceneHeld<number | null>(tabKey, "renaming", null);
  const [notGiven] = useState(() => heldOnce(`${tabKey}:notGiven`, () => new Map<number, string>()));
  const [side, setSide] = useState<"object" | "scene">("object");
  const [editing, setEditing] = useState<number | null>(null);
  const [editPicture, setEditPicture] = useState<Picture | null>(null);
  const [dragging, setDragging] = useState<string | null>(null);
  const [choosingKeys, setChoosingKeys] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const viewport = useRef<SceneViewportHandle | null>(null);
  const takePng = useCallback((side: number, margin: number) => viewport.current?.cut(side, margin) ?? null, []);
  // What is typed at the right and not made yet: here, so that it is still there when the panel shows its other side,
  // and held, so that it is when this tab is shown again.
  const [numbers, setNumbers] = useSceneHeld<TypedNumbers | null>(tabKey, "numbers", null);
  const [adding, setAdding] = useSceneHeld<Adding>(tabKey, "adding", ADD_START);
  const [names, setNames] = useSceneHeld<TypedNames>(tabKey, "names", NO_NAMES);
  // What is typed over a modifier's numbers or a curve's and not made a step yet.
  const [typedStack, setTypedStack] = useSceneHeld<TypedStack | null>(tabKey, "stack", null);
  const [typedCurve, setTypedCurve] = useSceneHeld<TypedCurve | null>(tabKey, "curve", null);
  // What the studio said of each object as its modifiers build it for the view, and the one object that is drawn as
  // a step on its modifiers would build it, with no step made.
  const [builtSaid, setBuiltSaid] = useState<ReadonlyMap<number, BuiltSaid>>(new Map());
  const [looked, setLooked] = useState<(Looked & { mesh: SourceMesh | null }) | null>(null);
  const looking = useRef({ token: 0, timer: null as number | null });
  const front = useFront();
  const bound = useModelKeys();
  const toast = useApp((s) => s.toast);
  // Whether this tab is on the screen. A change asked for here can be refused after another tab was put in front:
  // the reason is then said where it is seen, and not into a page that is not drawn.
  const here = useRef(true);
  useEffect(() => {
    here.current = true;
    return () => void (here.current = false);
  }, []);
  const tell = useCallback(
    (why: string) => (here.current ? setSaid(why) : void toast("error", `${latest.current?.title ?? "The scene"}: ${why}`, true)),
    [latest, toast],
  );

  /** Shows the scene as the studio answered it. It is noted also when this tab went off the screen meanwhile. */
  const took = useCallback((next: SceneView) => {
    // Steps that could not be written to disk are in the studio's memory only: said once when it starts, wherever
    // the user is looking, and from then on beside the scene's name. Nothing here says they can be brought back.
    if (next.unkept && next.unkept !== latest.current?.unkept) toast("warn", `${next.title}: ${next.unkept}`, true);
    latest.current = next;
    noteScene(next);
    setView(next);
    setSelection((s) => stillThere(s, next.objects));
    setOnly((o) => (o ? stillThere(o, next.objects) : o));
    // What was typed for an object that is no longer in the scene (an undo took it) goes with it: it is never put
    // on another object.
    setNumbers((typed) => (typed && !next.objects.some((o) => o.id === typed.object) ? null : typed));
    setTypedStack((typed) => stackStill(next.objects, typed));
    setTypedCurve((typed) => curveStill(next.objects, typed));
    for (const id of [...notGiven.keys()]) if (!next.objects.some((o) => o.id === id)) notGiven.delete(id);
  }, [latest, setSelection, setNumbers, setTypedStack, setTypedCurve, notGiven, toast]);

  /** Draws an object as the step `op` on its modifiers or its curve would build it, with no step made; null: draws
   *  every object as it is. What is typed fast is asked for once it rests, and an answer to what was typed before is
   *  thrown away. What was shown stays until the next answer, so the view does not blink between two numbers. */
  const lookAt = useCallback((op: SceneOp | null) => {
    const l = looking.current;
    const token = ++l.token;
    if (l.timer !== null) window.clearTimeout(l.timer);
    l.timer = null;
    const object = op && "object" in op && typeof op.object === "number" ? op.object : null;
    if (!op || object === null) return setLooked(null);
    setLooked((was) => ({ object, op, said: null, why: null, mesh: was?.object === object ? was.mesh : null }));
    l.timer = window.setTimeout(() => {
      l.timer = null;
      sceneApi.builtSeen(docId, op, latest.current?.revision).then(
        (buf) => {
          if (l.token !== token) return;
          try {
            const read = readBuilt(buf);
            setLooked({ object, op, said: read.said, why: null, mesh: read.mesh });
          } catch (e) {
            setLooked({ object, op, said: null, why: errorMessage(e), mesh: null });
          }
        },
        (e) => l.token === token && setLooked({ object, op, said: null, why: errorMessage(e), mesh: null }),
      );
    }, LOOK_AFTER);
  }, [docId, latest]);
  useEffect(() => () => void (looking.current.timer !== null && window.clearTimeout(looking.current.timer)), []);
  const onBuilt = useCallback((object: number, said: BuiltSaid) => setBuiltSaid((was) => new Map(was).set(object, said)), []);
  useEffect(() => {
    let gone = false;
    // An answer older than what a change made since is not shown.
    const newest = (v: SceneView) => (latest.current && latest.current.revision > v.revision ? latest.current : v);
    sceneApi.view(docId).then((v) => !gone && took(newest(v)), (e) => !gone && setFailure(errorMessage(e)));
    // A change asked for before this tab was put away and shown again: once it is made the page shows it.
    void line.current.then(() => {
      if (gone) return;
      setBusy(working.current);
      if (latest.current) took(latest.current);
    });
    return () => void (gone = true);
  }, [docId, took, latest, line, working]);

  /** Makes a change, one at a time, and says whether it was made; not made, `say` gets the reason. `name`: a new name.
   *  It waits for the change being made, and holds no button back: the click that ends its typing is made after it. */
  const inTurn = useCallback((what: () => Promise<unknown>, say: (why: string) => void, name = false): Promise<boolean> => {
    if (!name) {
      if (working.current) return (say(NOT_YET), Promise.resolve(false));
      working.current = true;
      setBusy(true);
    }
    setSaid(null);
    const made = line.current.then(async () => {
      try {
        await what();
        return true;
      } catch (e) {
        say(errorMessage(e));
        return false;
      } finally {
        if (!name) {
          working.current = false;
          setBusy(false);
        }
      }
    });
    line.current = made;
    // The studio's closing waits for it: a name given by leaving its box is a step before the window asks.
    return whileMade(made);
  }, [line, working]);
  const run = useCallback((what: () => Promise<SceneView>, name = false) => inTurn(async () => took(await what()), tell, name), [inTurn, took, tell]);
  const now = useRef({ selection });
  now.current = { selection };
  /** Makes `op` the scene's next step. */
  const step = useCallback(
    (op: SceneOp, then?: (made: SceneStepped) => void): Promise<boolean> =>
      run(async () => {
        const made = await sceneApi.step(docId, op, latest.current?.revision);
        if (SELECTS_WHAT_IT_MADE.has(op.op) && made.objects.length) setSelection(made.objects);
        then?.(made);
        return made.view;
      }, op.op === "rename"),
    [docId, latest, run, setSelection],
  );
  const ask =(asked: Asked): Promise<boolean> => ("why" in asked ? (setSaid(asked.why), Promise.resolve(false)) : step(asked.op));
  // Save all, and Save in this tab. Where to save a scene without a project file is asked in its own tab only.
  useSaver(view && !busy ? tabKey : null, async (say) => {
    if (!latest.current?.changed) return true;
    if (!latest.current.file) return (say("warn", `The scene has no project file yet. ${ASKS}`), false);
    return inTurn(async () => took(await sceneApi.save(docId)), (why) => say("error", why, "message"));
  });
  const undo = () => void run(() => sceneApi.undo(docId));
  const redo = () => void run(() => sceneApi.redo(docId));
  const addFile = async () => {
    const file = await api.pickFile("Add a mesh file of the game to the scene", MESH_FILES, "Game meshes").catch((e: unknown) => (setSaid(errorMessage(e)), null));
    if (!file) return;
    void run(async () => {
      const made = await sceneApi.addFile(docId, file);
      setSelection(made.objects);
      return made.view;
    });
  };

  const objects = view?.objects ?? [];
  // What is typed here and not made a step is something a closing would lose: the tab says so, as it does of steps
  // that are in no project file, so that the tab's closing and the window's ask first.
  const typedWords = view ? typedNotMade(view.objects, numbers, names, notGiven, typedStack, typedCurve) : null;
  const changedNow = view?.changed ?? false;
  useEffect(() => {
    if (view) noteTyped(tabKey, changedNow, typedWords);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tabKey, !!view, changedNow, typedWords]);
  const drawn = useMemo(() => drawnIds(objects, only), [objects, only]);
  const steps: Steps = useMemo(() => ({ move: stepOf(snap.move), turnDegrees: stepOf(snap.turn), scale: stepOf(snap.scale) }), [snap]);
  const active = objects.find((o) => o.id === selection[selection.length - 1]) ?? null;
  // Numbers typed over one object are not kept for later once another is the active one.
  const activeId = active?.id;
  useEffect(() => {
    if (activeId !== undefined) setNumbers((typed) => (typed && typed.object !== activeId ? null : typed));
  }, [activeId, setNumbers]);
  // A look is of one object as the scene was: a step made, or another object made the active one, ends it.
  const revisionNow = view?.revision;
  useEffect(() => lookAt(null), [revisionNow, activeId, lookAt]);
  const lookedMesh = useMemo(() => (looked?.mesh ? { object: looked.object, mesh: looked.mesh } : null), [looked]);
  const edited = objects.find((o) => o.id === editing && o.mesh !== null) ?? null;
  // An object whose mesh is being edited went with an undo: the editing view goes with it.
  useEffect(() => {
    if (editing !== null && !edited) setEditing(null);
  }, [editing, edited]);

  // The picture the edited object wears, for the editing view and its UVs.
  const editedPicture = edited?.picture ?? null;
  useEffect(() => {
    let gone = false;
    setEditPicture(null);
    if (editedPicture !== null) sceneApi.refPicture(docId, editedPicture).then((t) => !gone && setEditPicture({ width: t.width, height: t.height, rgba: t.rgba }), () => undefined);
    return () => void (gone = true);
  }, [docId, editedPicture]);

  // Whether something of a modifier or a curve is typed or looked at and not made: Escape gives that back first.
  const pending = typedStack !== null || typedCurve !== null || looked !== null;
  const keys = useRef({ step, undo, redo, selection, objects, active, busy, editing, only, view, bound, axes, pending });
  keys.current = { step, undo, redo, selection, objects, active, busy, editing, only, view, bound, axes, pending };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const at = e.target instanceof Element ? e.target : null;
      const inside = e.target === document.body || (!!at && !!root.current?.contains(at));
      const k = keys.current;
      // The editing view of a mesh has its own keys, and so has any window over the page.
      if (!front() || !inside || e.defaultPrevented || k.editing !== null || !k.view || document.querySelector(OPEN_WINDOW)) return;
      const typing = !!at?.closest(TYPING) || at instanceof HTMLSelectElement;
      const taken = () => (e.preventDefault(), e.stopImmediatePropagation());
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "s") {
        taken();
        if (!k.busy) void saveScene(k.view, run, setSaid, false);
        return;
      }
      const history = keyAct(e, typing);
      if (history) {
        taken();
        if (!k.busy) k[history]();
        return;
      }
      if (typing || controlKeeps(e, keyboardAt(at, document.body))) return;
      const action = sceneAction(e, k.bound);
      const [sel, act] = [k.selection, k.active];
      const toTool = TOOLS.find((t) => t.tool === action);
      if (toTool) setTool(toTool.tool);
      else if (action === "frame") viewport.current?.frame(sel.length ? sel : null);
      else if (action === "axes") setAxes(k.axes === "world" ? "local" : "world");
      else if (action === "isolate") setOnly(k.only !== null ? null : sel.length ? sel : null);
      else if (action === "letGo") {
        // A press held in the view takes Escape itself: it drops its drag.
        if (root.current?.querySelector("[data-pressed]")) return;
        // What is typed over a modifier or a curve and only looked at goes first, wherever the keyboard is: the
        // selection stays, so the boxes are still there with what the scene has.
        if (k.pending) {
          setTypedStack(null);
          setTypedCurve(null);
          lookAt(null);
        } else setSelection([]);
      } else if (!sel.length || !act) return;
      else if (action === "rename") setRenaming(act.id);
      else if (action === "editMesh") {
        if (act.mesh !== null && !act.locked) setEditing(act.id);
        else setSaid(act.curve ? `${act.name} is a curve: turn it into a mesh first, under Modifiers.` : act.mesh === null ? `${act.name} has no mesh to edit.` : `${act.name} is locked: unlock it first.`);
      } else if (k.busy) return;
      else if (action === "remove") void k.step({ op: "remove", objects: sel });
      else if (action === "duplicate") void k.step({ op: "duplicate", objects: sel, linked: false });
      else if (action === "duplicateLinked") void k.step({ op: "duplicate", objects: sel, linked: true });
      else if (action === "hide") void k.step({ op: "hide", objects: sel, hidden: !act.hidden });
      else if (action === "group") void k.step({ op: "group", objects: sel, name: "Group" });
      else if (action === "parent") {
        if (sel.length < 2) setSaid("Select what to hang first, and last the object to hang it on.");
        else void k.step({ op: "reparent", objects: sel.slice(0, -1), parent: act.id, keep: true });
      } else return;
      taken();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => root.current?.querySelector<HTMLElement>("[data-scene-viewport]")?.focus(), [!!view]);

  if (failure) return <div role="alert" className="p-6 text-sm text-err">{failure}</div>;
  if (!view) return <div role="status" className="p-6 text-sm text-text-2">Opening the scene…</div>;

  const source: MeshSource | undefined = edited
    ? {
        mesh: () => sceneApi.mesh(docId, edited.mesh!),
        edit: async (_ids, op) => {
          const made = await sceneApi.step(docId, { op: "mesh", object: edited.id, step: { step: "edit", op } }, latest.current?.revision);
          took(made.view);
          const after = made.view.objects.find((o) => o.id === edited.id) ?? edited;
          return { doc: meshViewOf(made.view, after), points: made.points, faces: made.faces, notes: made.notes, review: made.review };
        },
        editSeen: (_ids, op) => sceneApi.editSeen(docId, edited.id, op, latest.current?.revision),
        check: () => sceneApi.meshCheck(docId, edited.mesh!),
        picture: editPicture,
        placed: placedWords(edited),
        actions: [
          {
            label: "Split off",
            title: "Makes the selected faces an object of their own, where they stand. The rest stays this object.",
            run: (faces) => {
              if (!faces.length) return void toast("warn", "Select the faces to split off first.");
              void step({ op: "split", object: edited.id, faces }).then((ok) => ok && setEditing(null));
            },
          },
        ],
      }
    : undefined;
  /** A change the editing view makes: one at a time, and a refusal is said over the editing view. */
  const changeMesh = (what: () => Promise<unknown>): Promise<boolean> => inTurn(what, (why) => toast("error", why, "message"));

  const status = dragging ?? said ?? view.notes[0] ?? selectionWords(objects, selection);
  return (
    <div ref={root} data-scene-tab={docId} data-revision={view.revision} data-tool={tool} data-axes={axes} data-isolated={only ? only.join(",") : undefined} className="flex h-full min-h-0 flex-col bg-bg-0 text-xs text-text-1">
      <div className="flex min-h-10 flex-wrap items-center gap-2 border-b border-line bg-bg-1 px-3 py-1.5">
        <span className="mr-1 min-w-0 truncate font-semibold text-text-0" title={view.file ?? view.title}>{view.title}{view.changed ? " (unsaved)" : ""}</span>
        {view.unkept && <span role="alert" data-scene-unkept className="shrink-0 rounded border border-warn/50 px-1.5 py-0.5 text-2xs font-medium text-warn" title={view.unkept}>Not kept on disk</span>}
        <div role="group" aria-label="Tool" className="flex items-center gap-1">
          {TOOLS.map((t) => (
            <Chip key={t.tool} on={tool === t.tool} title={`${t.label} (${shown(bound[t.tool])})`} onClick={() => setTool(t.tool)}>{t.label}</Chip>
          ))}
        </div>
        <div role="group" aria-label="History" className="flex items-center gap-0.5">
          <IconButton icon={Undo2} label="Undo the last step (Ctrl+Z)" disabled={busy || view.done === 0} onClick={undo} />
          <IconButton icon={Redo2} label="Make the undone step again (Ctrl+Y)" disabled={busy || view.done >= view.steps.length} onClick={redo} />
          <IconButton icon={Save} label={view.file ? "Save the project (Ctrl+S)" : "Save the project as a file… (Ctrl+S)"} disabled={busy || (!view.changed && !!view.file)} onClick={() => void saveScene(view, run, setSaid, false)} />
        </div>
        <span role="status" data-scene-status className={cx("min-w-0 flex-1 truncate tabular", said && !dragging ? "text-warn" : "text-text-2")} title={status}>{status}</span>
        <ViewPng title={view.title} take={takePng} />
        <IconButton icon={Keyboard} label="Keys of the model editor" onClick={() => setChoosingKeys(true)} />
      </div>
      <div className="flex min-h-0 flex-1">
        <aside aria-label="Outliner" className="flex w-64 shrink-0 flex-col border-r border-line bg-bg-1">
          <Outliner objects={objects} collections={view.collections} selection={selection} onSelect={setSelection} only={only} setOnly={setOnly} renaming={renaming} setRenaming={setRenaming} notGiven={notGiven} busy={busy} ask={step} say={setSaid} />
        </aside>
        <div className="relative min-h-0 min-w-0 flex-1">
          <SceneViewport docId={docId} objects={objects} refs={view.refs} drawn={drawn} selection={selection} tool={tool} axes={axes} look={look} steps={steps} busy={busy} onSelect={setSelection} onChange={(change: Change) => step({ op: "transform", objects: now.current.selection, change, axes })} onDragging={setDragging} onFailure={setSaid} onBuilt={onBuilt} looked={lookedMesh} handle={viewport} label={`3D view of the scene ${view.title}`} />
          <div className="pointer-events-none absolute bottom-2 left-3 right-3 text-2xs text-text-3">Click selects, Shift adds, Ctrl switches. Middle button or Alt+drag turns the view, right button moves it, the wheel zooms. Esc drops a drag.</div>
        </div>
        <aside aria-label="Tools" className="flex w-72 shrink-0 flex-col overflow-y-auto border-l border-line bg-bg-1">
          <div role="tablist" aria-label="What the panel shows" className="flex border-b border-line">
            {(["object", "scene"] as const).map((s) => (
              <button key={s} type="button" role="tab" aria-selected={side === s} onClick={() => setSide(s)} className={cx("h-8 flex-1 text-xs", side === s ? "border-b-2 border-gold text-text-0" : "text-text-2 hover:text-text-0")}>
                {s === "object" ? "Object" : "Scene"}
              </button>
            ))}
          </div>
          {side === "object" ? (
            <>
              <AddPanel selection={selection} busy={busy} ask={ask} addFile={() => void addFile()} adding={adding} setAdding={setAdding} />
              <ObjectPanel objects={objects} refs={view.refs} selection={selection} axes={axes} setAxes={setAxes} busy={busy} ask={ask} editMesh={setEditing} typed={numbers} setTyped={setNumbers} stack={active && <StackPanel objects={objects} o={active} busy={busy} ask={ask} built={builtOf(active, builtSaid)} typed={typedStack} setTyped={setTypedStack} typedCurve={typedCurve} setTypedCurve={setTypedCurve} look={lookAt} looked={looked?.object === active.id ? looked : null} />} />
              <Section title="View">
                <div className="grid grid-cols-2 gap-x-2 gap-y-1">
                  {([["wire", "Edges"], ["grid", "Grid"], ["textured", "Pictures"], ["flat", "Parallel lines"]] as const).map(([key, label]) => (
                    <label key={key} className="flex items-center gap-1.5">
                      <input type="checkbox" checked={look[key]} onChange={(e) => setLook({ ...look, [key]: e.target.checked })} />
                      {label}
                    </label>
                  ))}
                </div>
                <div role="group" aria-label="Look from" className="mt-1.5 flex flex-wrap gap-1">
                  {SIDES.map((s) => (
                    <Chip key={s} on={false} onClick={() => viewport.current?.lookFrom(s)}>{s}</Chip>
                  ))}
                  <Chip on={false} title={`Look at what is selected, or at everything (${shown(bound.frame)})`} onClick={() => viewport.current?.frame(selection.length ? selection : null)}>Frame</Chip>
                </div>
                <p className="mt-2 mb-1 text-2xs text-text-2">A drag snaps to steps of (empty: none; Ctrl held: 0.1, 15° and 0.1)</p>
                <div className="grid grid-cols-3 gap-1.5">
                  {(["move", "turn", "scale"] as const).map((k) => (
                    <input key={k} aria-label={`Snap of ${k}`} placeholder={k === "turn" ? "turn °" : k} inputMode="decimal" className={BOX} value={snap[k]} onChange={(e) => setSnap({ ...snap, [k]: e.target.value })} />
                  ))}
                </div>
              </Section>
            </>
          ) : (
            <ScenePanel view={view} selection={selection} onSelect={setSelection} busy={busy} run={run} ask={step} say={setSaid} names={names} setNames={setNames} />
          )}
        </aside>
      </div>
      {edited && source && (
        <MeshEditor view={meshViewOf(view, edited)} busy={busy} change={changeMesh} undo={undo} redo={redo} onClose={() => setEditing(null)} root={root} modelId={0} texture={null} holder={tabKey} source={source} />
      )}
      {choosingKeys && createPortal(<KeysDialog onClose={() => setChoosingKeys(false)} />, document.body)}
      <span hidden data-active={active?.id ?? ""} />
    </div>
  );
}
