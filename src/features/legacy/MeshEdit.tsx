// The edit panel of an item or character mesh's document (mesh_doc.rs), the same in the file's own tab and in a table row's model
// tab: what is typed is shown on the model at once as a preview, "Make it a step" makes it one, and the steps are
// undone, made again, added to the client's change list or saved as a new file. The document is the file's, not the
// panel's: every view of the file shows it, and it is still there when its tab comes back to the front. Points, edges
// and faces are edited in the view it opens over the tab (edit3d/MeshEditor), which makes its steps through this panel.

import { Suspense, lazy, useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { Redo2, Shapes, Undo2 } from "lucide-react";
import { api, errorMessage, isCommandError } from "../../lib/api";
import { held } from "../../lib/held";
import { keepChanges } from "../../lib/legacy/editApi";
import { MODEL_ENDINGS, meshDocApi, type MeshDocFile, type MeshDocView } from "../../lib/legacy/meshDocApi";
import { noteTyped, pendingOf, TYPED } from "../../lib/legacy/meshDocHeld";
import { useSaver, type Saver } from "../../lib/savers";
import { useHeld } from "../../lib/useKept";
import { useApp } from "../../stores/app";
import { meshEditKey } from "../../stores/assetDocs";
import { Button, IconButton } from "../../components/ui/primitives";
import { useFront } from "../../components/paneFocus";
import { seenOf } from "./OwnFormat";
import { NO_RESHAPE, TYPING, canRedo, canUndo, drawsAnew, history, keyAct, nothingTyped, partLine, previewLine, previewOf, stateLine } from "./meshDoc";
import { noted, settle, watchMeshDocs } from "./meshDocWatch";
import { MeshKept } from "./MeshKept";
import type { ReshapeTexts } from "./mlxRules";
import { ListUnchecked } from "./ListUnchecked";

// Drawn in an inspector's column (a file's page, a row's model): a line to each group, a named box to each axis.
const ROW = "grid grid-cols-[64px_repeat(3,minmax(0,1fr))] items-center gap-1.5";
const BOX = "flex h-7 min-w-0 items-center rounded-sm border border-line-strong bg-bg-2 pl-1 focus-within:border-gold";
const FIELD = "h-full w-full min-w-0 bg-transparent px-1 text-right font-mono text-xs text-text-0 outline-none";
const CHECK = "flex h-7 items-center gap-1.5 text-text-1";
/** The editing view brings three.js's controls and its own tools: read when it is first opened. */
const MeshEditor = lazy(() => import("./edit3d/MeshEditor").then((m) => ({ default: m.MeshEditor })));
/** How long after the last key a typed edit is shown on the model. */
const PREVIEW_AFTER_MS = 140;

/** The panels on screen, by where their boxes are kept: boxes emptied by an answer that came after its panel went
 *  are emptied in the panel that took its place too. */
const emptied = new Map<string, Set<() => void>>();

/** `holder`: the tab, which holds the document until it closes; `modelId`: the view that draws it; `shown`: draws the
 *  view anew, called whenever the document shows something else than the view drew; `root`: the view's pane, whose
 *  keys (Ctrl+Z, Ctrl+Y) are the document's. */
/** `heading`: the panel names itself, where nothing above it does (a file's page). `texture`: which of the view's
 *  pictures this mesh is drawn with, for the editing view. */
export function MeshEdit({ archiveId, file, holder, modelId, shown, root, heading, texture = null }: { archiveId: number; file: MeshDocFile; holder: string; modelId: number; shown: () => void; root?: RefObject<HTMLElement | null>; heading?: boolean; texture?: number | null }) {
  const of = "entry" in file ? `entry ${file.entry}` : file.path.toLowerCase();
  const boxesKey = meshEditKey(holder, `${archiveId}:${of}`);
  const [view, setView] = useState<MeshDocView | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [edit, setEdit] = useHeld<ReshapeTexts>(boxesKey, NO_RESHAPE);
  const [busy, setBusy] = useState(false);
  const [opened, setOpened] = useState(0); // moves when the document has to be opened again
  const [editing, setEditing] = useState(false); // the editing view lies over the tab
  const toast = useApp((s) => s.toast);
  const front = useFront();
  const typed = previewOf(edit);
  const nothing = nothingTyped(edit);
  const docId = view?.docId;

  useEffect(watchMeshDocs, []);
  const live = useRef(true);
  useEffect(() => {
    live.current = true;
    return () => void (live.current = false);
  }, []);

  // One change of the document at a time, in the order asked. What it answers is noted whether or not this panel
  // is still on screen: the tab says what closing it would lose either way.
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const reopened = useRef(0); // how often the document was opened again since a change last went through
  const run = useCallback((change: () => Promise<MeshDocView | null>): Promise<MeshDocView | null> => {
    const done = queue.current.then(change).then((next) => {
      if (!next) return next;
      noted(next);
      reopened.current = 0;
      if (live.current) {
        setView(next);
        setFailure(null);
      }
      return next;
    });
    queue.current = done.catch(() => undefined);
    return done;
  }, []);
  /** A change nobody clicked for (opening, a preview, another view's change): a failure is said in the panel. A
   *  document that is gone (its tab showed the file anew) is opened again. */
  const quietly = useCallback(
    (change: () => Promise<MeshDocView | null>, again = true) =>
      run(change).catch((e) => {
        if (!live.current) return;
        if (again && isCommandError(e) && e.code === "not_found" && reopened.current++ < 1) return setOpened((n) => n + 1);
        setFailure(errorMessage(e));
      }),
    [run],
  );

  useEffect(() => {
    setView(null);
    void quietly(async () => {
      const doc = await meshDocApi.open(archiveId, file, holder);
      if (useApp.getState().tabs.some((t) => t.key === holder)) return doc;
      // The tab closed while its document opened: nobody else lets it go, and it is noted nowhere.
      void meshDocApi.release(holder).catch(() => undefined);
      return null;
    }, false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [archiveId, of, holder, opened]);

  // Another view changed the document, or the change list changed under it: this one shows it too.
  const seen = useRef<MeshDocView | null>(null);
  seen.current = view;
  useEffect(() => {
    const heard = meshDocApi.onChanged((e) => {
      const v = seen.current;
      if (v && e.docId === v.docId && (e.revision !== v.revision || e.changed !== v.changed || e.stale !== v.stale || e.unchecked !== v.unchecked || e.holders.length !== v.views)) void quietly(() => meshDocApi.view(e.docId));
    });
    return () => void heard.then((off) => off());
  }, [quietly]);

  // The view draws the document when it shows something else than the view last drew: a tab that comes back to
  // the front draws nothing anew when its document shows what it showed.
  const revision = view?.revision;
  useEffect(() => {
    if (docId !== undefined && revision !== undefined && drawsAnew(modelId, docId, revision)) shown();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [modelId, docId, revision]);

  // An edit that is typed and not made is something closing the tab would lose.
  useEffect(() => {
    noteTyped(holder, boxesKey, !nothing);
    settle(holder);
  }, [holder, boxesKey, nothing]);
  useEffect(() => {
    const mine = () => setEdit(NO_RESHAPE);
    const all = emptied.get(boxesKey) ?? new Set();
    emptied.set(boxesKey, all.add(mine));
    return () => void (all.delete(mine), all.size || emptied.delete(boxesKey));
  }, [boxesKey, setEdit]);
  /** Empties the boxes. `made`: only while they still hold these texts, so what was typed since stays. */
  const empty = (made?: string) => {
    if (made !== undefined && JSON.stringify(held.get(boxesKey) ?? NO_RESHAPE) !== made) return;
    held.set(boxesKey, NO_RESHAPE);
    noteTyped(holder, boxesKey, false);
    settle(holder);
    emptied.get(boxesKey)?.forEach((panel) => panel());
  };

  // What is typed is shown a moment after the last key; a box that holds no number changes nothing shown. Empty
  // boxes take away only a preview this panel asked for: another view's stays.
  // That it asked is kept with the boxes: the panel that takes this one's place takes its preview away too.
  const asked = JSON.stringify("edit" in typed ? typed.edit : undefined);
  const previewedKey = `${boxesKey}:previewed`;
  const waiting = useRef(0);
  useEffect(() => {
    if (docId === undefined || !("edit" in typed)) return;
    const wanted = typed.edit;
    if (!wanted && !held.get(previewedKey)) return;
    waiting.current = window.setTimeout(() => {
      held.set(previewedKey, !!wanted);
      void quietly(() => meshDocApi.preview(docId, wanted));
    }, PREVIEW_AFTER_MS);
    return () => window.clearTimeout(waiting.current);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [docId, asked]);

  const busyNow = useRef(false);
  /** A change the user clicked for: one at a time, a failure is a message. Whether it was made. */
  const act = async (what: () => Promise<MeshDocView | null>): Promise<boolean> => {
    if (busyNow.current) return false;
    busyNow.current = true;
    setBusy(true);
    try {
      await run(what);
      return true;
    } catch (e) {
      toast("error", errorMessage(e), "message");
      if (live.current && isCommandError(e) && e.code === "not_found") setOpened((n) => n + 1);
      return false;
    } finally {
      busyNow.current = false;
      if (live.current) setBusy(false);
    }
  };
  const undo = () => docId !== undefined && canUndo(view) && void act(() => meshDocApi.undo(docId));
  const redo = () => docId !== undefined && canRedo(view) && void act(() => meshDocApi.redo(docId));
  const make = () => {
    if (docId === undefined || !("edit" in typed) || !typed.edit) return;
    const [step, made] = [typed.edit, JSON.stringify(edit)];
    window.clearTimeout(waiting.current); // the step is what was typed: it is not shown once more on top of itself
    void act(async () => {
      const next = await meshDocApi.apply(docId, step);
      empty(made);
      return next;
    });
  };
  /** Puts the document into the client's change list; the other tabs on the file are told, as for any Replace. */
  const staged = async (id: number): Promise<MeshDocView | null> => {
    const client = seenOf(archiveId);
    if (client === null) throw new Error("Only an old client's model goes into a change list.");
    const answer = await meshDocApi.stage(id, client);
    keepChanges(answer.client, holder);
    return answer.doc;
  };
  const stage = () => {
    if (docId === undefined) return;
    void act(async () => {
      const doc = await staged(docId);
      toast("ok", "Added to the client's change list: saving the list puts it into data.saf.");
      return doc;
    });
  };
  const saveAs = async () => {
    if (!view) return;
    const name = view.title.split(/[\\/]/).pop() ?? view.title;
    try {
      const target = await api.saveFile("Save the model as a new file", name.replace(/(\.[^.]*)?$/, "_edited$1"), [name.split(".").pop() ?? ""], "Mesh");
      if (!target) return;
      const notes = await meshDocApi.saveAs(view.docId, target);
      toast("ok", `Saved as ${target}. ${notes.join(" ")}`);
    } catch (e) {
      toast("error", errorMessage(e), "message");
    }
  };
  /** The mesh of a model file as the document's next step: nothing goes into the change list, and Undo takes it back. */
  const replaceFrom = async () => {
    if (!view) return;
    const id = view.docId;
    let source: string | null;
    try {
      source = await api.pickFile("Take the mesh from a model file", MODEL_ENDINGS, "GLB, glTF, FBX or OBJ model");
    } catch (e) {
      return toast("error", errorMessage(e), "message");
    }
    if (!source) return;
    const from = source;
    window.clearTimeout(waiting.current); // what is typed was a preview of the mesh before: it is not shown on the new one
    void act(() => meshDocApi.replaceFrom(id, from));
  };
  const startOver = () => {
    if (!view) return;
    const made = JSON.stringify(edit);
    const again = () =>
      void act(async () => {
        const next = await meshDocApi.startOver(view.docId);
        empty(made); // only once it started over (refused, what is typed stays), and not what was typed since
        return next;
      });
    if (!view.changed && nothing) return again();
    useApp.getState().askConfirm({
      title: "Start the model over?",
      text: `${view.title}: its steps that are not in the client's change list go, with what is typed here, and the model is shown as the change list has it. This cannot be undone.`,
      yes: "Start over",
      onYes: again,
    });
  };

  // Save all, and Save in this tab: the document goes into the change list. Never asked: what cannot go says why.
  const saver: Saver = async (say) => {
    if (!view) return false;
    if (!nothing) return (say("warn", `${view.title}: an edit is typed and not made a step. Make it a step or clear it.`), false);
    if (view.changed) {
      if (view.stale) return (say("warn", `${view.title}: ${stateLine(view)}`), false);
      try {
        await run(() => staged(view.docId));
      } catch (e) {
        return (say("error", errorMessage(e), "message"), false);
      }
    }
    const left = pendingOf(holder);
    if (left === TYPED) return (say("warn", "Another model file of this tab has an edit typed and not made a step: choose it in the inspector, then make it a step or clear it."), false);
    if (left) return (say("warn", "Another model file of this tab has steps that are not in the change list: choose it in the inspector and add it."), false);
    return true;
  };
  useSaver(view && !busy ? holder : null, saver);

  // Ctrl+Z and Ctrl+Y in the view or the panel are the document's; in a text box they are the box's own.
  const panel = useRef<HTMLDivElement | null>(null);
  const keys = useRef({ undo, redo });
  keys.current = { undo, redo };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const at = e.target instanceof Element ? e.target : null;
      const inside = e.target === document.body || (!!at && (!!panel.current?.contains(at) || !!root?.current?.contains(at)));
      const what = front() && inside ? keyAct(e, !!at?.closest(TYPING)) : null;
      if (!what) return;
      e.preventDefault();
      if (!busyNow.current) keys.current[what]();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /** The boxes of one group of the edit: `axes` names each, `none` is what an empty box means. */
  const boxes = (label: string, key: "turned" | "moved" | "uvScaled" | "uvMoved", axes: string[], none: string) => (
    <div role="group" aria-label={label} className={ROW}>
      <span className="text-text-1">{label}</span>
      {axes.map((axis, i) => (
        <label key={axis} className={BOX}>
          <span aria-hidden className="w-3 shrink-0 text-center font-mono text-2xs text-text-3">{axis}</span>
          <input aria-label={`${label} ${axis}`} placeholder={none} title={`${label} ${axis}: empty is ${none}`} className={FIELD} inputMode="decimal" value={edit[key][i]} onChange={(e) => setEdit({ ...edit, [key]: edit[key].map((v, j) => (j === i ? e.target.value : v)) })} />
        </label>
      ))}
    </div>
  );

  if (!view) return <div className="mt-1.5 text-xs text-text-2" role="status">{failure ?? "Reading the model's document…"}</div>;
  const steps = history(view);
  const why = "why" in typed ? typed.why : null;
  // A character mesh's points belong to bones: it is edited point by point, never turned or moved whole here, and
  // no other model's mesh takes its place (mesh_doc.rs `whole_mesh_steps`).
  const item = view.kind === "item";
  return (
    <div ref={panel} role="group" aria-label={`Edit ${view.title}`} data-mesh-edit={view.docId} className="mt-1.5 flex flex-col gap-2 text-xs text-text-2">
      {heading && <h3 className="text-xs font-semibold text-text-0">Edit this model</h3>}
      {editing && (
        <Suspense fallback={null}>
          <MeshEditor view={view} busy={busy} change={act} undo={undo} redo={redo} onClose={() => setEditing(false)} root={root} modelId={modelId} texture={texture} holder={holder} />
        </Suspense>
      )}
      <Button type="button" icon={Shapes} disabled={!!view.preview} onClick={() => setEditing(true)} title={view.preview ? "A preview is shown: make it a step or clear it first" : "Opens the editing view over this tab: select points, edges and faces; move, turn, scale, extrude, cut, weld, flip and delete them. Each edit is a step here"}>
        Edit points and faces…
      </Button>
      {item && <form className="flex flex-col gap-1.5" onSubmit={(e) => { e.preventDefault(); make(); }}>
        {boxes("Turn°", "turned", ["X", "Y", "Z"], "0")}
        {boxes("Move", "moved", ["X", "Y", "Z"], "0")}
        {boxes("UV scale", "uvScaled", ["U", "V"], "1")}
        {boxes("UV move", "uvMoved", ["U", "V"], "0")}
        <div role="group" aria-label="Flip" className={ROW}>
          <span className="text-text-1">Flip</span>
          <label className={CHECK}><input type="checkbox" checked={edit.flipU} onChange={(e) => setEdit({ ...edit, flipU: e.target.checked })} />Flip U</label>
          <label className={CHECK}><input type="checkbox" checked={edit.flipV} onChange={(e) => setEdit({ ...edit, flipV: e.target.checked })} />Flip V</label>
        </div>
        {/* What is typed is a preview: these two keep it as a step, or empty the boxes. */}
        <div className="mt-0.5 flex items-center justify-end gap-2">
          <Button type="button" tone="ghost" disabled={nothing && !view.preview} onClick={() => { empty(); if (view.preview) void quietly(() => meshDocApi.preview(view.docId, null)); }} title="Empties the boxes: the model is shown with its steps alone">
            Clear
          </Button>
          <Button type="submit" disabled={busy || nothing || !!why} title={why && !nothing ? why : "Makes what is shown a step of the model's document. Turns go about the file's X, then Y, then Z; the move comes after"}>
            Make it a step
          </Button>
        </div>
      </form>}
      {/* The steps: back and forward, all away; then where the model with its steps goes. */}
      <div className="flex items-center gap-1 border-t border-line pt-2">
        <IconButton icon={Undo2} label="Undo the last step (Ctrl+Z)" disabled={busy || !canUndo(view)} onClick={undo} />
        <IconButton icon={Redo2} label="Make the undone step again (Ctrl+Y)" disabled={busy || !canRedo(view)} onClick={redo} />
        <span className="min-w-0 flex-1 truncate pl-1 text-text-1 tabular">{view.done === 0 ? "No step in effect" : `${view.done} of ${view.steps.length} ${view.steps.length === 1 ? "step" : "steps"} in effect`}</span>
        <Button type="button" tone="ghost" disabled={busy || (!view.steps.length && !view.stale)} onClick={startOver} title="Takes every step away and shows the file as the client's change list has it">
          Start over
        </Button>
      </div>
      <div className="flex flex-wrap items-center justify-end gap-2">
        {item && <Button type="button" disabled={busy || view.done >= view.mostSteps} onClick={() => void replaceFrom()} title="The mesh of a .glb, .gltf, .fbx or .obj as this model's next step, shown here first. An .fbx is read in a separate, locked-down helper. Nothing goes into the client's change list until you add it; Undo gives the mesh before back. Its picture is not taken">
          Take the mesh from a model file…
        </Button>}
        <Button type="button" disabled={busy} onClick={() => void saveAs()} title="A new file with the steps in effect and no preview; the client's file stays as it is">
          Save as…
        </Button>
        <Button type="button" disabled={busy || !view.changed || view.stale || !!view.unchecked} onClick={stage} title={view.unchecked ? "The change list was not read: Look again first" : view.stale ? "The change list has another file here than the one these steps were made on" : "One replacement of the file in the client's change list, with the steps in effect and no preview"}>
          Add to change list
        </Button>
      </div>
      <ListUnchecked why={view.unchecked} archiveId={view.archiveId} busy={busy} />
      <MeshKept view={view} busy={busy} act={act} />
      {view.views > 1 && <span>{view.views} views show this model: each shows every step.</span>}
      <div role="status" className="flex flex-col gap-0.5">
        {why && !nothing && <span className="text-warn">{why}: the model shows what it showed.</span>}
        {failure && <span className="text-err">{failure}</span>}
        {previewLine(view) && <span className="text-text-1">{previewLine(view)}</span>}
        <span>{stateLine(view)}</span>
        {view.notes.map((n) => (
          <span key={n}>{n}</span>
        ))}
      </div>
      {steps.length > 0 && (
        <ol aria-label="Steps" className="flex max-h-28 flex-col gap-0.5 overflow-auto">
          {steps.map((s, i) => (
            <li key={i} className={s.made ? "text-text-1" : "text-text-3 line-through"} title={s.made ? "In effect" : "Undone: Ctrl+Y makes it again"}>
              {i + 1}. {s.words}
            </li>
          ))}
        </ol>
      )}
      <div className="text-text-3">{partLine(view)}</div>
    </div>
  );
}
