// The 3D view of a scene: every object where it stands, a click selects one, and the handles of the tool in hand
// move, turn and scale what is selected. A drag is shown as the studio says the step would leave the scene
// (scene_would_stand), so what is seen before the button is let go is what the step makes; the step itself is made
// once, when the button is let go, and Escape drops the drag with nothing made.

import { useEffect, useImperativeHandle, useMemo, useRef, useState, type RefObject } from "react";
import { errorMessage } from "../../../lib/api";
import { sceneApi, type Axes, type Change, type SceneObject, type SceneRef } from "../../../lib/legacy/sceneApi";
import { dragged, hitHandle, isIdentity, type Drag, type Steps, type Tool } from "../edit3d/gizmo";
import type { Picture, ViewName } from "../edit3d/scene";
import { drawnOf, readMesh } from "../edit3d/wire";
import type { BuiltSaid } from "../../../lib/legacy/sceneApi";
import type { SourceMesh } from "../edit3d/wire";
import { changeOf, frameOf, howPicked, meshWanted, picked, pictureWanted, refKey } from "./sceneRules";
import { builtObject, builtWanted, drawnMesh, readBuilt } from "./stackRules";
import { SceneStage, type StageLook, type StageObject } from "./stage";

/** The name the stage draws what is only looked at under: no mesh of a scene and no built object has it. */
const LOOK_MESH = -2_000_000_000;
/** How near a handle the pointer takes it, in pixels. */
const REACH = 9;
/** How far the pointer goes before a press is no click. */
const DRAG_FROM = 4;
/** The steps a drag snaps to while Ctrl is held and none is set. */
const CTRL_STEPS: Steps = { move: 0.1, turnDegrees: 15, scale: 0.1 };

export interface SceneViewportHandle {
  frame: (ids: number[] | null) => void;
  lookFrom: (side: ViewName) => void;
  /** The view as a square picture, clear where nothing is drawn; null where it cannot be read. */
  picture: (side: number) => Uint8ClampedArray | null;
  /** The same cut to what is drawn, with `margin` of the side left clear around it; null where nothing is drawn. */
  cut: (side: number, margin: number) => Uint8ClampedArray | null;
  held: () => { geometries: number; textures: number } | null;
}

interface Props {
  docId: number;
  objects: SceneObject[];
  refs: SceneRef[];
  /** The objects drawn (sceneRules.ts `drawnIds`). */
  drawn: Set<number>;
  selection: number[];
  tool: Tool;
  axes: Axes;
  look: StageLook;
  steps: Steps;
  busy: boolean;
  onSelect: (next: number[]) => void;
  /** Makes the change a drag asked for a step of what is selected; whether it was made. */
  onChange: (change: Change) => Promise<boolean>;
  /** What a drag is doing, in words, or why the studio would refuse it; null when none is held. */
  onDragging: (words: string | null) => void;
  onFailure: (why: string) => void;
  /** What the studio said of an object as its modifiers build it, when it was built for the view. */
  onBuilt: (object: number, said: BuiltSaid) => void;
  /** An object drawn as a step on its modifiers would build it, with no step made; null: every object as it is. */
  looked: { object: number; mesh: SourceMesh } | null;
  handle: RefObject<SceneViewportHandle | null>;
  label: string;
}

export function SceneViewport(p: Props) {
  const host = useRef<HTMLDivElement>(null);
  const stage = useRef<SceneStage | null>(null);
  const [made, setMade] = useState(0); // one more whenever the stage is made anew (the graphics card gave the drawing back)
  const now = useRef(p);
  now.current = p;

  const active = useMemo(() => {
    const id = p.selection[p.selection.length - 1];
    return p.objects.find((o) => o.id === id && p.drawn.has(o.id)) ?? null;
  }, [p.objects, p.selection, p.drawn]);
  const frame = useMemo(() => (active && p.tool !== "select" ? frameOf(active, p.axes) : null), [active, p.tool, p.axes]);
  const live = useRef({ active, frame });
  live.current = { active, frame };

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const s = new SceneStage(el, () => setMade((n) => n + 1));
    stage.current = s;
    const sized = new ResizeObserver(() => s.resize());
    sized.observe(el);
    return () => {
      sized.disconnect();
      s.dispose();
      stage.current = null;
    };
  }, [made]);

  const staged = useMemo(
    (): StageObject[] =>
      p.objects.map((o) => ({ id: o.id, world: o.world, ...(o.id === p.looked?.object ? { mesh: LOOK_MESH, stamp: 0 } : drawnMesh(o)), picture: o.picture, shown: p.drawn.has(o.id), locked: o.locked, mark: !p.selection.includes(o.id) ? 0 : o.id === active?.id ? 2 : 1 })),
    [p.objects, p.drawn, p.selection, active, p.looked?.object],
  );
  // What is only looked at is drawn under a name of its own, so that the object as it is is still there when the
  // look ends.
  const lookedMesh = p.looked?.mesh ?? null;
  useEffect(() => {
    if (lookedMesh) stage.current?.setMesh(LOOK_MESH, 0, lookedMesh, drawnOf(lookedMesh));
  }, [lookedMesh, made]);
  // The object that is looked at keeps what it shows as it is: that is drawn again the moment the look ends.
  const lookedOwn = p.looked ? (p.objects.find((o) => o.id === p.looked?.object) ?? null) : null;
  const keptMesh = lookedOwn ? drawnMesh(lookedOwn).mesh : null;
  useEffect(() => stage.current?.setObjects(staged, keptMesh === null ? [] : [keptMesh]), [staged, keptMesh, made]);
  useEffect(() => stage.current?.setLook(p.look), [p.look, made]);
  useEffect(() => stage.current?.setHandles(p.tool, frame), [p.tool, frame, made]);

  // Each mesh is asked for once as it is now; objects that show one mesh are drawn with one answer. The scene may
  // change while it is read: the answer is drawn if an object still shows the mesh as it was read, and thrown away if
  // none does, if the mesh changed again (it was then asked for anew), or if the view closed.
  const asked = useRef(new Set<string>());
  useEffect(() => void asked.current.clear(), [made, p.docId]);
  useEffect(() => {
    const s = stage.current;
    if (!s) return;
    const docId = p.docId;
    const here = () => stage.current === s && now.current.docId === docId;
    const wanted = new Map<number, number>();
    for (const o of p.objects) {
      const d = drawnMesh(o);
      if (d.mesh !== null) wanted.set(d.mesh, d.stamp);
    }
    for (const [mesh, stamp] of wanted) {
      const key = `${mesh}:${stamp}`;
      if (s.hasMesh(mesh, stamp) || asked.current.has(key)) continue;
      asked.current.add(key);
      if (mesh < 0) {
        // An object that is built: asked for as its modifiers build it. An answer for what the scene builds no
        // longer is thrown away, and so is a refusal of it: what it builds now was asked for when that changed.
        const object = builtObject(mesh);
        sceneApi
          .built(docId, object)
          .then((buf) => {
            const read = readBuilt(buf);
            if (!here() || !builtWanted(now.current.objects, object, read.said.stamp)) return;
            s.setMesh(mesh, read.said.stamp, read.mesh, drawnOf(read.mesh));
            now.current.onBuilt(object, read.said);
          })
          .catch((e) => here() && builtWanted(now.current.objects, object, stamp) && now.current.onFailure(errorMessage(e)))
          .finally(() => asked.current.delete(key));
        continue;
      }
      sceneApi
        .mesh(docId, mesh)
        .then((buf) => {
          const read = readMesh(buf);
          // The wire's first number is the stamp the mesh was read at.
          if (here() && meshWanted(now.current.objects, mesh, read.revision)) s.setMesh(mesh, read.revision, read, drawnOf(read));
        })
        .catch((e) => here() && meshWanted(now.current.objects, mesh, stamp) && now.current.onFailure(errorMessage(e)))
        .finally(() => asked.current.delete(key));
    }
  }, [p.objects, p.docId, made]);

  // The pictures the objects are drawn with: each read once from where the scene names it. One found again at
  // another place is read again. One the scene still names when it is read is used, whatever else changed meanwhile;
  // one it names no more is dropped, and read again should the scene name it again.
  const pictured = useRef(new Map<number, string>());
  useEffect(() => void pictured.current.clear(), [made, p.docId]);
  useEffect(() => {
    const s = stage.current;
    if (!s) return;
    const docId = p.docId;
    const used = new Set(p.objects.flatMap((o) => (o.picture === null ? [] : [o.picture])));
    for (const ref of p.refs) {
      const key = refKey(ref);
      if (!used.has(ref.id) || pictured.current.get(ref.id) === key) continue;
      pictured.current.set(ref.id, key);
      const answered = (picture: Picture | null) => {
        if (stage.current !== s || now.current.docId !== docId || pictured.current.get(ref.id) !== key) return;
        if (pictureWanted(now.current.refs, ref.id, key)) s.setPicture(ref.id, picture);
        else pictured.current.delete(ref.id);
      };
      sceneApi.refPicture(docId, ref.id).then(
        (t) => answered({ width: t.width, height: t.height, rgba: t.rgba }),
        // A picture that is missing or does not read is drawn as none; the Pictures list says what is wrong with it.
        () => answered(null),
      );
    }
  }, [p.objects, p.refs, p.docId, made]);

  useImperativeHandle(p.handle, () => ({
    frame: (ids) => stage.current?.frame(ids),
    lookFrom: (side) => stage.current?.lookFrom(side),
    picture: (side) => stage.current?.picture(side) ?? null,
    cut: (side, margin) => stage.current?.cut(side, margin) ?? null,
    held: () => stage.current?.held() ?? null,
  }));

  // The pointer. One press is a handle dragged or a click.
  useEffect(() => {
    const el = host.current;
    if (!el) return;
    let press: { x: number; y: number; id: number; how: "only" | "add" | "switch"; drag: Drag | null; frame: number[] | null; change: Change | null; moved: boolean } | null = null;
    // One question of the studio at a time: the newest one waits for the one in flight.
    let asking = false;
    let next: Change | null = null;
    const ask = (change: Change) => {
      next = change;
      if (asking) return;
      asking = true;
      void (async () => {
        while (next) {
          const [change, held] = [next, press];
          next = null;
          const { docId, selection, axes } = now.current;
          try {
            const stands = await sceneApi.wouldStand(docId, { op: "transform", objects: selection, change, axes });
            if (press && press === held) stage.current?.preview(stands);
          } catch (e) {
            // The step would be refused: the drag shows nothing and says why.
            if (press && press === held) {
              stage.current?.preview(null);
              now.current.onDragging(errorMessage(e));
            }
          }
        }
        asking = false;
      })();
    };
    const at = (e: PointerEvent): [number, number] => {
      const r = el.getBoundingClientRect();
      return [e.clientX - r.left, e.clientY - r.top];
    };
    const end = () => {
      press = null;
      next = null;
      delete el.dataset.pressed;
      stage.current?.setHot(null);
      now.current.onDragging(null);
    };
    const cancel = () => {
      if (!press) return;
      stage.current?.preview(null);
      try {
        el.releasePointerCapture(press.id);
      } catch {
        // The capture is already gone with the pointer.
      }
      end();
    };
    const down = (e: PointerEvent) => {
      const s = stage.current;
      // Alt and the left button turn the view: the stage's own controls take the press.
      s?.turnsWithLeft(e.button === 0 && e.altKey);
      if (!s || e.button !== 0 || e.altKey || now.current.busy || press) return;
      const [x, y] = at(e);
      const { tool } = now.current;
      const { frame } = live.current;
      let drag: Drag | null = null;
      if (frame && tool !== "select") {
        const size = s.handleSize(frame);
        const handle = hitHandle(s.view(frame), tool, [0, 0, 0], size, x, y, REACH);
        if (handle !== null) drag = { tool, handle, pivot: [0, 0, 0], size, x, y };
      }
      press = { x, y, id: e.pointerId, how: howPicked(e), drag, frame, change: null, moved: false };
      // Escape is this press's while it is held, and not the page's (SceneTab reads the mark).
      el.dataset.pressed = "";
      el.setPointerCapture(e.pointerId);
      e.preventDefault();
    };
    const move = (e: PointerEvent) => {
      const s = stage.current;
      if (!s) return;
      const [x, y] = at(e);
      if (!press) {
        const [frame, tool] = [live.current.frame, now.current.tool];
        return s.setHot(frame && tool !== "select" && !e.altKey ? hitHandle(s.view(frame), tool, [0, 0, 0], s.handleSize(frame), x, y, REACH) : null);
      }
      if (e.pointerId !== press.id) return;
      if (Math.hypot(x - press.x, y - press.y) >= DRAG_FROM) press.moved = true;
      const o = live.current.active;
      if (!press.drag || !press.frame || !o) return;
      const set = now.current.steps;
      const made = dragged(s.view(press.frame), press.drag, x, y, e.ctrlKey ? { move: set.move ?? CTRL_STEPS.move, turnDegrees: set.turnDegrees ?? CTRL_STEPS.turnDegrees, scale: set.scale ?? CTRL_STEPS.scale } : set);
      if (!made) return;
      press.change = isIdentity(made.m) ? null : changeOf(press.drag.tool, press.drag.handle, made.m, o, now.current.axes);
      now.current.onDragging(made.words);
      if (press.change) ask(press.change);
      else s.preview(null);
    };
    const up = (e: PointerEvent) => {
      const s = stage.current;
      if (!press || !s || e.pointerId !== press.id) return;
      const [x, y] = at(e);
      const was = press;
      end();
      if (was.drag) {
        if (!was.change) return s.preview(null);
        // What the drag showed stays until the step answers: made, the scene is drawn as the step left it.
        void now.current.onChange(was.change).then(() => stage.current?.preview(null));
        return;
      }
      if (was.moved) return;
      const hit = s.pick(x, y);
      const { selection, onSelect } = now.current;
      // A click on nothing selects nothing, unless it adds to or switches what is selected.
      if (hit === null) return was.how === "only" ? onSelect([]) : undefined;
      onSelect(picked(selection, hit, was.how));
    };
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || !press) return;
      e.preventDefault();
      e.stopPropagation();
      cancel();
    };
    el.addEventListener("pointerdown", down, true);
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", cancel);
    window.addEventListener("keydown", key, true);
    return () => {
      el.removeEventListener("pointerdown", down, true);
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", cancel);
      window.removeEventListener("keydown", key, true);
    };
  }, []);

  return <div ref={host} role="application" aria-label={p.label} tabIndex={0} data-scene-viewport className="relative h-full min-h-0 w-full touch-none overflow-hidden outline-none" onContextMenu={(e) => e.preventDefault()} />;
}
