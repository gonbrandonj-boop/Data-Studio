// The map tab's History, Versions, Problems and Notes (worldApi): four buttons on the 3D page, each opening its dialog,
// and the notes drawn as pins on the map. Loaded with the 3D page; each dialog loads when it opens.

import { lazy, Suspense, useEffect, useState, type RefObject } from "react";
import * as THREE from "three";
import { AlertTriangle, History, Layers, StickyNote } from "lucide-react";
import { errorMessage } from "../../lib/api";
import { keepChanges } from "../../lib/legacy/editApi";
import type { MapDraft } from "../../lib/legacy/mapEditApi";
import { worldApi, type BroughtBack, type MapRef, type Note, type Problem } from "../../lib/legacy/worldApi";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { useShared } from "../workspace/shared";
import type { MapSel } from "../world/mapModel";
import type { StageHandle } from "./MapStage";
import { clientLayer } from "./worldWords";

const HistoryDialog = lazy(() => import("./HistoryDialog"));
const VersionsDialog = lazy(() => import("./VersionsDialog"));
const ProblemsDialog = lazy(() => import("./ProblemsDialog"));
const NotesDialog = lazy(() => import("./NotesDialog"));

type Open = "history" | "versions" | "problems" | "notes" | null;
/** How tall a note's pin stands, in steps. */
const PIN = 6;
/** How much is looked at around a note. */
const AROUND = 24;

export interface WorldToolsProps {
  map: MapRef;
  handle: RefObject<StageHandle | null>;
  /** The ground under a place, for the pins. */
  floor?: (x: number, z: number, below: number) => number | null;
  /** The tab's edits of the client's map. */
  draft: MapDraft | null;
  /** The place selected on the map, where a new note is pinned first. */
  here: () => { x: number; z: number } | null;
  showServer: (list: string, row: number) => void;
  showClient: (s: MapSel) => void;
  /** The type of each of the client's named boxes. */
  namedTypes: number[];
  /** The key the workspace's menus open a dialog by ("history", "versions", "problems" or "notes"): the buttons are then not drawn. */
  tool?: string;
}

/** The notes as pins: a line up from the ground, gold while open. In the scene, z is the map's -z. */
function drawPins(notes: Note[], floor: WorldToolsProps["floor"]) {
  const group = new THREE.Group();
  for (const n of notes) {
    const y = floor?.(n.x, n.z, Infinity) ?? 0;
    const g = new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(n.x, y, -n.z), new THREE.Vector3(n.x, y + PIN, -n.z)]);
    const colour = n.done ? 0x8a8a8a : 0xe2bf76;
    group.add(new THREE.Line(g, new THREE.LineBasicMaterial({ color: colour, depthTest: false })));
    const top = new THREE.Points(new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(n.x, y + PIN, -n.z)]), new THREE.PointsMaterial({ color: colour, size: 9, sizeAttenuation: false, depthTest: false }));
    group.add(top);
  }
  group.traverse((o) => void (o.renderOrder = 12));
  const dispose = () =>
    group.traverse((o) => {
      if (o instanceof THREE.Line || o instanceof THREE.Points) (o.geometry.dispose(), (o.material as THREE.Material).dispose());
    });
  return { group, dispose };
}

export default function WorldTools(p: WorldToolsProps) {
  const { map, handle, floor } = p;
  const [open, setOpen] = useShared<Open>(p.tool, null);
  const [notes, setNotes] = useState<Note[]>([]);
  const toast = useApp((s) => s.toast);
  const { tableId, archiveId, entry } = map;
  useEffect(() => {
    let live = true;
    worldApi.notes({ tableId, archiveId, entry }).then((n) => live && setNotes(n), (e: unknown) => live && toast("warn", `The map's notes cannot be read: ${errorMessage(e)}`));
    return () => void (live = false);
  }, [tableId, archiveId, entry, toast]);
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !notes.length) return;
    const drawn = drawPins(notes, floor);
    stage.scene.add(drawn.group);
    stage.draw();
    return () => (stage.scene.remove(drawn.group), drawn.dispose(), stage.draw());
  }, [handle, notes, floor]);

  const clientHeld = !!p.draft?.ops.length;
  const back = (r: BroughtBack) => {
    if (r.table) useApp.getState().setTableState(tableId, r.table);
    if (r.changes) keepChanges(r.changes);
    toast(r.partial ? "warn" : "ok", r.message);
  };
  const go = (problem: Problem) => {
    if (problem.half === "server") return p.showServer(problem.list, problem.row);
    const layer = clientLayer(problem, p.namedTypes);
    if (layer) p.showClient({ layer, row: problem.row });
  };
  const look = (n: Note) => handle.current?.goTo(n.x, floor?.(n.x, n.z, Infinity) ?? 0, n.z, AROUND);
  const close = () => setOpen(null);
  const button = (to: Exclude<Open, null>, name: string, icon: typeof History, title: string) => (
    <Button key={to} icon={icon} onClick={() => setOpen(to)} title={title}>
      {name}
    </Button>
  );
  const dialogs = (
    <Suspense fallback={null}>
      {open === "history" && <HistoryDialog map={map} clientHeld={clientHeld} onBack={back} onClose={close} />}
      {open === "versions" && <VersionsDialog map={map} clientHeld={clientHeld} onBack={back} onClose={close} />}
      {open === "problems" && <ProblemsDialog map={map} draft={p.draft} onGo={go} onClose={close} />}
      {open === "notes" && <NotesDialog map={map} notes={notes} onNotes={setNotes} here={p.here} onLook={look} onClose={close} />}
    </Suspense>
  );
  // Opened by the workspace's menus, it is the dialogs alone; the pins are drawn above either way.
  if (p.tool) return dialogs;
  return (
    <div role="group" aria-label="The map's history and notes" className="flex flex-wrap items-center gap-1 rounded-md border border-line bg-bg-0/90 p-1">
      {button("history", "History", History, "What each Save changed in the server map and the client's map, and taking one back")}
      {button("versions", "Versions", Layers, "The saved copies of the map: compare one with now, or bring it back")}
      {button("problems", "Problems", AlertTriangle, "Checks of both halves of the map")}
      {button("notes", notes.length ? `Notes (${notes.filter((n) => !n.done).length})` : "Notes", StickyNote, "Short notes pinned to places on the map")}
      {dialogs}
    </div>
  );
}
