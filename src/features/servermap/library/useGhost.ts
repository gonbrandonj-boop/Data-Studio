// The ghost placement preview's hands on the 3D view: while an item is chosen in a panel, or dragged from one over
// the view, what it would place is drawn see-through under the pointer, where a click or a drop would put it
// (ghost.ts). It is taken out of the picture when the item is let go of, placed or dropped. Nothing is written.

import { useEffect, useRef, type RefObject } from "react";
import * as THREE from "three";
import { modelsApi } from "../../../lib/legacy/modelsApi";
import type { GameStage } from "../../gameview/useGameView";
import { owner, partsOf, skins } from "../clientScene";
import { ghostly, marker, standAt } from "./ghost";
import type { Item, Kind, Spot } from "./library";

export interface Ghosted { kind: Kind; item: Item }
type At = { clientX: number; clientY: number };

export interface GhostArgs {
  archiveId: number;
  handle: RefObject<GameStage | null>;
  canvas: () => HTMLCanvasElement | null | undefined;
  /** Where the pointer meets the ground, in the client's space; null where it does not (usePlace's `spotAt`). */
  spot: (at: At) => Spot | null;
  /** What is chosen in this panel to be placed by a click; null: nothing. */
  armed: Ghosted | null;
  /** What is dragged from a panel now; null: nothing. */
  dragged: () => Ghosted | null;
  /** True for a drag that carries a library item. */
  carries: (e: DragEvent) => boolean;
}

/** What `what` would place, as the ghost draws it: a model's own parts, or a marker for what has none. */
async function ghostOf(archiveId: number, what: Ghosted): Promise<{ ghost: THREE.Object3D; free: () => void }> {
  const { own, free } = owner(), ghost = new THREE.Group();
  ghost.visible = false;
  if (what.kind.source === "models" && what.item.entry !== null) {
    try {
      const opened = await modelsApi.open(archiveId, what.item.entry);
      // `partsOf` closes the model it read.
      for (const part of await partsOf(opened.info, skins(own, () => undefined), own)) ghost.add(new THREE.Mesh(part.geometry, own(ghostly(part.material))));
    } catch {
      // A file that does not open is placed by its name all the same: its ghost is the marker.
    }
  }
  if (ghost.children.length === 0) ghost.add(marker(own));
  return { ghost, free };
}

/** The panel whose drag ghost is in the view: the docked panels each listen on the same view, and one draws it. */
let dragOwner: symbol | null = null;

export function useGhost(p: GhostArgs) {
  const now = useRef(p);
  now.current = p;
  const me = useRef(Symbol("ghost"));
  /** `asked`: the reading the ghost shown, or awaited, came from; a reading that is not the last one asked is freed. */
  const state = useRef<{ key: string | null; asked: symbol | null; ghost: THREE.Object3D | null; free: (() => void) | null; scene: THREE.Scene | null; at: At | null }>({ key: null, asked: null, ghost: null, free: null, scene: null, at: null });

  const stand = () => {
    const s = state.current, stage = now.current.handle.current;
    if (!s.ghost || !stage) return;
    standAt(s.ghost, s.at ? now.current.spot(s.at) : null);
    stage.draw();
  };
  const gone = () => {
    const s = state.current, stage = now.current.handle.current;
    if (s.ghost && s.scene) s.scene.remove(s.ghost);
    s.free?.();
    state.current = { key: null, asked: null, ghost: null, free: null, scene: null, at: null };
    stage?.draw();
  };
  /** Shows the ghost of `what` at the pointer; a ghost of another item is taken out first. */
  const shown = (what: Ghosted, at: At | null) => {
    const key = `${what.kind.id}\n${what.item.name}`, s = state.current;
    if (s.key === key) return void ((s.at = at), stand());
    gone();
    const asked = Symbol(key);
    state.current = { key, asked, ghost: null, free: null, scene: null, at };
    void ghostOf(now.current.archiveId, what).then(({ ghost, free }) => {
      const stage = now.current.handle.current;
      // Let go of, or another item chosen (or this one let go of and chosen again), while it was read: it is freed
      // and never shown. Only the reading asked for last is ever in the picture.
      if (state.current.asked !== asked || !stage) return free();
      stage.scene.add(ghost);
      Object.assign(state.current, { ghost, free, scene: stage.scene });
      stand();
    });
  };
  const moved = (at: At | null) => void ((state.current.at = at), stand());

  // An item chosen: its ghost follows the pointer over the view.
  useEffect(() => {
    const host = p.canvas()?.parentElement, armed = p.armed;
    if (!armed || !host) return;
    shown(armed, null);
    const move = (e: PointerEvent) => moved(e);
    const leave = () => moved(null);
    host.addEventListener("pointermove", move);
    host.addEventListener("pointerleave", leave);
    return () => {
      host.removeEventListener("pointermove", move);
      host.removeEventListener("pointerleave", leave);
      gone();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [p.armed?.kind.id, p.armed?.item.name, p.canvas()]);

  // An item dragged from a panel: its ghost follows the drag over the view, until it is dropped or leaves.
  useEffect(() => {
    const host = p.canvas()?.parentElement, mine = me.current;
    if (!host) return;
    const end = () => {
      if (dragOwner !== mine) return;
      dragOwner = null;
      // A chosen item's ghost is the pointer's again after a drag.
      if (now.current.armed) shown(now.current.armed, null);
      else gone();
    };
    const over = (e: DragEvent) => {
      const what = now.current.dragged();
      if (!what || !now.current.carries(e) || (dragOwner !== null && dragOwner !== mine)) return;
      dragOwner = mine;
      shown(what, e);
    };
    const leave = (e: DragEvent) => (e.relatedTarget instanceof Node && host.contains(e.relatedTarget)) || (dragOwner === mine && moved(null));
    // A drag whose item left the list while it was dragged never says it ended: the pointer moving free again, or
    // Escape, ends its ghost as well.
    const free = (e: PointerEvent) => e.buttons === 0 && end();
    const key = (e: KeyboardEvent) => e.key === "Escape" && end();
    host.addEventListener("dragover", over);
    host.addEventListener("dragleave", leave);
    host.addEventListener("drop", end);
    window.addEventListener("dragend", end);
    window.addEventListener("pointermove", free);
    window.addEventListener("keydown", key);
    return () => {
      host.removeEventListener("dragover", over);
      host.removeEventListener("dragleave", leave);
      host.removeEventListener("drop", end);
      window.removeEventListener("dragend", end);
      window.removeEventListener("pointermove", free);
      window.removeEventListener("keydown", key);
      if (dragOwner === mine) ((dragOwner = null), gone());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [p.canvas()]);
}
