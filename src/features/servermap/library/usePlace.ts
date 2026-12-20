// The Place panel's hands on the 3D view: an item chosen and then a click on the ground places it there (Shift keeps it
// chosen for more), and an item dragged from the panel and let go over the view places it where it lands. Each place
// is one edit of the tab's client map (Undo takes it back), and the new row is selected, so the handles move it at once.
// The left button is the panel's only while an item is chosen; the camera keeps the others.

import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import * as THREE from "three";
import { ndcAt } from "../splitViews.ts";
import type { MapDraft, MapOp } from "../../../lib/legacy/mapEditApi";
import type { MapSel, WorldDoc } from "../../world/mapModel";
import type { GameStage } from "../../gameview/useGameView";
import { groundUnder, type Ground } from "../tools/groundHit";
import { placedAt, withOp, type Item, type Kind, type Spot } from "./library";
import { favoriteKey } from "../../workspace/favorites";
import { usedNow } from "../../workspace/recents";
import { useGhost } from "./useGhost";

/** What a drag from the panel carries; its item is kept here, as a drop's data cannot be read before it lands. */
export const DRAG_TYPE = "application/x-studio-library";
let dragged: { kind: Kind; item: Item } | null = null;
export const startDrag = (kind: Kind, item: Item) => void (dragged = { kind, item });
export const endDrag = () => void (dragged = null);
/** What is dragged from a panel now. */
export const draggedNow = () => dragged;
/** The panel whose item is chosen. The docked panels each have their hands on the same view: one item is chosen at a
 *  time, whichever panel chose it, so a click on the ground places one thing. */
let chosenIn: ((none: null) => void) | null = null;

export interface PlaceArgs {
  /** The client whose files are placed: the ghost of what would be placed reads its model. */
  archiveId: number;
  handle: RefObject<GameStage | null>;
  canvas: () => HTMLCanvasElement | null | undefined;
  /** The ground or floor under (x, z), below `below`; null where there is none. In the client's space. */
  floor: ((x: number, z: number, below: number) => number | null) | null;
  /** A dungeon's floors, tried against the pointer's ray themselves (tools/groundHit.ts); without, `floor` is. */
  rayFloor?: Ground["rayFloor"];
  /** The file with the tab's edits drawn over it. */
  doc: WorldDoc | null;
  /** The SHA-256 of the file as read. */
  read: string;
  edit: (next: (d: MapDraft) => MapDraft, about: string) => Promise<unknown>;
  select: (s: MapSel) => void;
  say: (words: string) => void;
  /** With a server map linked: places an object (a ladder) with its server ladder, as one undo step of both halves
   *  (tools/ladders.ts); whether it was placed. Without, the client's object is placed alone. */
  ladder?: (op: MapOp, label: string) => Promise<boolean>;
}

/** Where the pointer at (`clientX`, `clientY`) meets the ground, in the client's space (the scene's z is negated). */
function spotAt(camera: THREE.Camera, canvas: HTMLCanvasElement, at: { clientX: number; clientY: number }, ground: Ground): Spot | null {
  const ndc = ndcAt(canvas, at), caster = new THREE.Raycaster();
  if (!ndc) return null; // on a look-only view
  camera.updateMatrixWorld();
  caster.setFromCamera(new THREE.Vector2(...ndc), camera);
  const { origin: o, direction: d } = caster.ray;
  return groundUnder({ ray: { from: [o.x, o.y, -o.z], way: [d.x, d.y, -d.z] }, pixel: 0 }, ground);
}

export function usePlace(p: PlaceArgs) {
  const [armed, choose] = useState<{ kind: Kind; item: Item } | null>(null);
  const arm = useCallback((next: { kind: Kind; item: Item } | null) => {
    if (next && chosenIn !== choose) (chosenIn?.(null), (chosenIn = choose));
    choose(next);
  }, []);
  const now = useRef(p);
  now.current = p;

  const place = useCallback(async (kind: Kind, item: Item, at: { clientX: number; clientY: number }) => {
    const { handle, canvas, floor, rayFloor, doc, read, edit, select, say, ladder } = now.current;
    const camera = handle.current?.eye ?? handle.current?.camera, c = canvas(); // the .wld page's view has one camera only
    if (!camera || !c || !doc) return false;
    if (!floor) return say("This view has no ground to place on: open the map from its map tab, or a field's .wld."), false;
    const spot = spotAt(camera, c, at, { floor, rayFloor });
    if (!spot) return say("Nothing is placed there: the pointer is not over the ground."), false;
    const { op, sel } = placedAt(doc, kind, item, spot);
    if (kind.list === "objects" && ladder) {
      if (!(await ladder(op, item.label))) return false;
    } else {
      await edit(withOp(read, op), `${item.label} was not placed: `);
      if (kind.list === "objects") say(`${item.label} is placed on the client's map only: no server map is linked here, so no server ladder row is added for it`);
    }
    select(sel);
    // What was placed is first among the ones placed last, in every panel.
    usedNow(favoriteKey(kind.id, item.name));
    return true;
  }, []);

  // While an item is chosen, the left button places it.
  useEffect(() => {
    const canvas = p.canvas(), host = canvas?.parentElement;
    if (!armed || !canvas || !host) return;
    const stop = (e: Event) => (e.stopPropagation(), e.preventDefault());
    // The view's own panels and buttons keep their clicks; the picture (the studio's canvas or the game's) places.
    const onPanel = (e: Event) => e.target instanceof Element && !!e.target.closest("button, input, select, a, [role=group]");
    const down = (e: PointerEvent) => {
      if (e.button !== 0 || onPanel(e)) return;
      stop(e);
      void place(armed.kind, armed.item, e).then((ok) => ok && !e.shiftKey && arm(null));
    };
    const swallow = (e: MouseEvent) => e.button === 0 && !onPanel(e) && stop(e);
    const key = (e: KeyboardEvent) => e.key === "Escape" && arm(null);
    host.addEventListener("pointerdown", down, true);
    host.addEventListener("click", swallow, true);
    host.addEventListener("dblclick", swallow, true);
    window.addEventListener("keydown", key);
    host.style.cursor = "copy";
    return () => {
      host.removeEventListener("pointerdown", down, true);
      host.removeEventListener("click", swallow, true);
      host.removeEventListener("dblclick", swallow, true);
      window.removeEventListener("keydown", key);
      host.style.cursor = "";
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [armed, place]);

  // A drag from the panel lands on the view.
  useEffect(() => {
    const canvas = p.canvas(), host = canvas?.parentElement;
    if (!canvas || !host) return;
    const over = (e: DragEvent) => {
      if (!e.dataTransfer?.types.includes(DRAG_TYPE)) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = "copy";
    };
    const drop = (e: DragEvent) => {
      const what = dragged;
      if (!what || !e.dataTransfer?.types.includes(DRAG_TYPE)) return;
      e.preventDefault();
      dragged = null;
      void place(what.kind, what.item, e);
    };
    host.addEventListener("dragover", over);
    host.addEventListener("drop", drop);
    return () => (host.removeEventListener("dragover", over), host.removeEventListener("drop", drop));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [place, p.doc !== null]);

  // What a click or a drop would place is drawn see-through where it would stand (useGhost.ts).
  useGhost({
    archiveId: p.archiveId, handle: p.handle, canvas: p.canvas, armed, dragged: draggedNow,
    carries: (e) => !!e.dataTransfer?.types.includes(DRAG_TYPE),
    spot: (at) => {
      const { handle, canvas, floor, rayFloor } = now.current, camera = handle.current?.eye ?? handle.current?.camera, c = canvas();
      return camera && c && floor ? spotAt(camera, c, at, { floor, rayFloor }) : null;
    },
  });

  return { armed, arm };
}
