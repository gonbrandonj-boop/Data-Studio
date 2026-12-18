// The terrain tools on a field's 3D view (the map tab's and the .wld page's): a stroke of a brush shapes or paints the
// ground drawn at once and is kept as one edit of the client's map when it ends (Undo takes it back); roads and rivers are lines drawn point by point and
// kept as their own layer; a rule fills a painted area with places of one model. The ground drawn is the client's with
// every ground edit of the tab, as the Rust side applies them (groundApi.edited), so it never differs from what Save
// writes. The left button belongs to the tool while one is chosen; the camera keeps the right and middle buttons.

import { useCallback, useEffect, useMemo, useRef, useState, type RefObject } from "react";
import * as THREE from "three";
import { errorMessage } from "../../../lib/api";
import { groundApi, isGround, latestLayers, type GroundOp, type GroundSpot, type LineOp, type RuleOp } from "../../../lib/legacy/groundApi";
import type { MapDraft } from "../../../lib/legacy/mapEditApi";
import { useKept } from "../../../lib/useKept";
import { useApp } from "../../../stores/app";
import type { GameStage } from "../../gameview/useGameView";
import { CELL } from "../place.ts";
import { dab, joined, paintDab, paintOp, ramp, strokeOp, type Box, type Field, type Tool } from "./brush";
import { takeGround, type GroundView } from "./live";
import { areaPoints, COLOURS, overlay, pathPoints, ringPoints, spotPoints } from "./overlay";
import { scatter } from "./scatter";

/** How near, in game units, a click must come to a line's point or a rule's place to take it. */
const NEAR = 3;

export interface TerrainSettings {
  size: number;
  strength: number;
  slot: number;
  follow: boolean;
  width: number;
  depth: number;
  lineSlot: number | null;
  list: string;
  model: string;
  density: number;
  spacing: number;
}
const FIRST: TerrainSettings = { size: 8, strength: 0.5, slot: 0, follow: true, width: 6, depth: 0, lineSlot: null, list: "place2", model: "", density: 4, spacing: 4 };

/** The painted areas of the rules, by map (and the file as read) and rule: kept while the studio runs, so a rule can be run again. */
const areas = new Map<string, Uint8Array>();

export interface TerrainProps {
  /** The ground drawn, which the tools change in place. */
  ground: GroundView | null;
  handle: RefObject<GameStage | null>;
  canvas: () => HTMLCanvasElement | null | undefined;
  archiveId: number;
  entry: number;
  /** The SHA-256 of the client's file as read. */
  read: string;
  draft: MapDraft | null;
  /** Applies one more change of the tab's edit list (useMove3D's `edit`). */
  edit: (next: (d: MapDraft) => MapDraft, about: string) => Promise<unknown>;
  deselect: () => void;
}

/** Where the pointer's ray meets the ground, in the game's space; null when it does not. */
function groundHit(camera: THREE.Camera, canvas: HTMLCanvasElement, at: { clientX: number; clientY: number }, floor: (x: number, z: number) => number | null) {
  const box = canvas.getBoundingClientRect(), caster = new THREE.Raycaster();
  camera.updateMatrixWorld();
  caster.setFromCamera(new THREE.Vector2(((at.clientX - box.left) / box.width) * 2 - 1, 1 - ((at.clientY - box.top) / box.height) * 2), camera);
  const o = caster.ray.origin, d = caster.ray.direction;
  const above = (t: number) => {
    const y = floor(o.x + d.x * t, -(o.z + d.z * t));
    return y === null ? null : o.y + d.y * t - y;
  };
  // Steps grow with the distance and the height above the ground (a few hundred floor reads at most), then halved back.
  let was = 0;
  for (let t = 0; t < 40000; ) {
    const h = above(t);
    if (h !== null && h <= 0) {
      let [lo, hi] = [was, t];
      for (let i = 0; i < 20; i++) [lo, hi] = (above((lo + hi) / 2) ?? 1) > 0 ? [(lo + hi) / 2, hi] : [lo, (lo + hi) / 2];
      return { x: o.x + d.x * hi, z: -(o.z + d.z * hi), y: o.y + d.y * hi };
    }
    if (h !== null) was = t;
    t += Math.max(2, t / 50, (h ?? 0) * 0.4);
  }
  return null;
}

/** The stroke under way. */
type Stroke =
  | { kind: "sculpt"; before: Float32Array; box: Box | null; level: number; last: [number, number]; ramp: [number, number, number] | null }
  | { kind: "paint"; before: Uint8Array; box: Box | null; last: [number, number] }
  | { kind: "area"; area: Uint8Array; before: Uint8Array; erase: boolean; last: [number, number] }
  | { kind: "point"; line: LineOp; at: number }
  | { kind: "spot"; rule: RuleOp; at: number };

export function useTerrain(p: TerrainProps) {
  const { ground: view, handle } = p;
  const [tool, setTool] = useState<Tool | null>(null);
  const [s, setSettings] = useKept<TerrainSettings>("server-maps:terrain", FIRST);
  const set = useCallback((part: Partial<TerrainSettings>) => setSettings((was) => ({ ...was, ...part })), [setSettings]);
  const [drawing, setDrawing] = useState<[number, number][]>([]);
  const [chosenLine, chooseLine] = useState<string | null>(null);
  const [chosenRule, chooseRule] = useState<string | null>(null);
  const [hover, setHover] = useState<{ x: number; z: number } | null>(null);
  const [areaShown, setAreaShown] = useState(0); // drawn again when a painted area changes
  const [problem, setProblem] = useState<string | null>(null);
  const toast = useApp((x) => x.toast);
  const ops = useMemo(() => p.draft?.ops ?? [], [p.draft]);
  const { lines, rules } = useMemo(() => latestLayers(ops), [ops]);
  // The file as read is in the key too: an archive id taken again by another client never shows this map's areas.
  const areaKey = (rule: string) => `${p.archiveId}:${p.entry}:${p.read}:${rule}`;

  // ---- the ground drawn with the tab's ground edits ----
  const ground = ops.filter(isGround);
  const [asked, setAsked] = useState(0);
  const groundKey = `${p.draft?.base ?? ""}|${ground.length}|${ops.lastIndexOf(ground[ground.length - 1]!)}|${asked}`;
  const shown = useRef<{ view: GroundView | null; edited: boolean }>({ view: null, edited: false });
  useEffect(() => {
    if (!view) return;
    if (shown.current.view !== view) shown.current = { view, edited: false };
    // A stroke refused still drew itself: once any was made, the ground is always read again.
    if (!ground.length && !shown.current.edited && !asked) return;
    let live = true;
    const d = p.draft;
    groundApi.edited(p.archiveId, p.entry, d?.base ?? p.read, d?.ops ?? []).then(
      (t) => {
        if (!live || !t || !takeGround(view, t)) return;
        shown.current.edited = ground.length > 0;
        setProblem(null);
        handle.current?.draw();
      },
      (e: unknown) => live && setProblem(`The ground with this tab's edits cannot be drawn: ${errorMessage(e)}`),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [view, groundKey]);

  const commit = useCallback(
    (op: GroundOp | null, about: string) => {
      if (!op) return void setAsked((n) => n + 1); // drawn again from the edits
      void p.edit((d) => ({ ...d, ops: [...d.ops, op] }), about).finally(() => setAsked((n) => n + 1));
    },
    [p],
  );

  /** Lays line `name` again with `points` (none takes it away) and the line settings. */
  const layLine = (name: string, points: [number, number][], like?: LineOp) =>
    commit({ op: "line", line: name, points, width: like?.width ?? s.width, depth: like?.depth ?? s.depth, slot: like ? like.slot : s.lineSlot, follow: like?.follow ?? s.follow }, `The line ${name} was not kept: `);
  const finishLine = () => {
    if (drawing.length < 2) return toast("warn", "A road or river needs two points at least: click the ground where it runs.");
    let n = lines.length + 1;
    while (ops.some((o) => o.op === "line" && o.line === `line ${n}`)) n++;
    layLine(`line ${n}`, drawing);
    setDrawing([]);
    chooseLine(`line ${n}`);
  };
  /** Runs rule `name` (a new one: null) over its painted area, keeping its places made by hand. */
  const fill = (name: string | null, seed = Math.floor(Math.random() * 2 ** 31)) => {
    const was = name ? rules.find((r) => r.rule === name) : undefined;
    const rule = name ?? (() => {
      let n = rules.length + 1;
      while (ops.some((o) => o.op === "scatter" && o.rule === `rule ${n}`)) n++;
      return `rule ${n}`;
    })();
    const t = view?.terrain, area = areas.get(areaKey(name ?? ""));
    if (!t || !area) return toast("warn", "Paint the rule's area on the ground first, with the Scatter tool.");
    const model = was?.name ?? s.model;
    if (!model) return toast("warn", "Choose the model the rule places.");
    const kept = (was?.places ?? []).filter((x) => x.hand);
    const places = scatter({ area, side: t.side, density: s.density, spacing: s.spacing, seed }, kept);
    // A new rule takes the area painted with no rule chosen; the next one is painted afresh.
    areas.set(areaKey(rule), area);
    if (!name) areas.delete(areaKey(""));
    commit({ op: "scatter", rule, list: was?.list ?? s.list, name: model, places }, `The rule ${rule} was not run: `);
    chooseRule(rule);
  };

  // ---- the pointer ----
  const stroke = useRef<Stroke | null>(null);
  const now = useRef({ tool, s, drawing, lines, rules, chosenLine, chosenRule, view, layLine, commit });
  now.current = { tool, s, drawing, lines, rules, chosenLine, chosenRule, view, layLine, commit };
  const frame = useRef(0);
  const redraw = useCallback(
    (box: Box | null) => {
      cancelAnimationFrame(frame.current);
      frame.current = requestAnimationFrame(() => {
        now.current.view?.redraw(box);
        handle.current?.draw();
      });
    },
    [handle],
  );
  useEffect(() => () => cancelAnimationFrame(frame.current), []);

  useEffect(() => {
    const canvas = p.canvas(), host = canvas?.parentElement;
    if (!canvas || !host || !tool || !view) return;
    const t = view.terrain, field: Field = t, floor = view.floor;
    const hitOf = (e: PointerEvent | MouseEvent) => {
      const camera = handle.current?.camera;
      return camera ? groundHit(camera, canvas, e, floor) : null;
    };
    const stop = (e: Event) => (e.stopPropagation(), e.preventDefault());
    let held = -1; // the pointer the stroke holds
    const near = <T,>(items: T[], at: (i: T) => [number, number], x: number, z: number) => {
      const k = items.findIndex((i) => Math.hypot(at(i)[0] - x, at(i)[1] - z) <= Math.max(NEAR, now.current.s.size / 4));
      return k < 0 ? null : k;
    };
    /** Dabs from the last point to (x, z), a quarter of the brush apart. */
    const along = (last: [number, number], x: number, z: number, each: (x: number, z: number) => Box | null) => {
      const n = Math.max(1, Math.ceil(Math.hypot(x - last[0], z - last[1]) / Math.max(CELL, now.current.s.size / 4)));
      let box: Box | null = null;
      for (let i = 1; i <= n; i++) box = joined(box, each(last[0] + ((x - last[0]) * i) / n, last[1] + ((z - last[1]) * i) / n));
      return box;
    };
    const down = (e: PointerEvent) => {
      if (e.button !== 0) return;
      const hit = hitOf(e), c = now.current;
      if (!hit || !c.tool) return;
      stop(e);
      canvas.setPointerCapture((held = e.pointerId));
      const brush = { size: c.s.size, strength: c.s.strength };
      if (c.tool === "road") {
        const line = c.lines.find((l) => l.line === c.chosenLine), k = line && !c.drawing.length ? near(line.points, (q) => q, hit.x, hit.z) : null;
        if (line && k !== null) return void (stroke.current = { kind: "point", line, at: k });
        return void setDrawing((d) => [...d, [Math.fround(hit.x), Math.fround(hit.z)]]);
      }
      if (c.tool === "scatter") {
        const rule = c.rules.find((r) => r.rule === c.chosenRule), k = rule ? near(rule.places, (q) => [q.x, q.z], hit.x, hit.z) : null;
        if (rule && k !== null) return void (stroke.current = { kind: "spot", rule, at: k });
        if (rule && (e.ctrlKey || e.metaKey)) {
          const spot: GroundSpot = { x: Math.fround(hit.x), z: Math.fround(hit.z), lift: 0, turn: 0, hand: true };
          return c.commit({ ...rule, places: [...rule.places, spot] }, "The place was not added: ");
        }
        const key = areaKey(c.chosenRule ?? ""), area = areas.get(key) ?? new Uint8Array(t.side * t.side);
        areas.set(key, area);
        stroke.current = { kind: "area", area, before: area.slice(), erase: e.shiftKey, last: [hit.x, hit.z] };
        paintDab({ ...field, materials: area }, hit.x, hit.z, brush.size, e.shiftKey ? 0 : 1);
        return setAreaShown((n) => n + 1);
      }
      if (c.tool === "paint") {
        stroke.current = { kind: "paint", before: t.materials.slice(), box: paintDab(field, hit.x, hit.z, brush.size, c.s.slot), last: [hit.x, hit.z] };
        return redraw(stroke.current.box);
      }
      const st: Stroke = { kind: "sculpt", before: t.heights.slice(), box: null, level: hit.y, last: [hit.x, hit.z], ramp: c.tool === "ramp" ? [hit.x, hit.y, hit.z] : null };
      if (c.tool !== "ramp") st.box = dab(field, c.tool, hit.x, hit.z, brush, hit.y);
      stroke.current = st;
      redraw(st.box);
    };
    const move = (e: PointerEvent) => {
      const hit = hitOf(e), st = stroke.current, c = now.current;
      setHover(hit ? { x: hit.x, z: hit.z } : null);
      if (!st || !hit || !c.tool) return;
      stop(e);
      const brush = { size: c.s.size, strength: c.s.strength };
      if (st.kind === "sculpt" && c.tool !== "ramp" && c.tool !== "paint" && c.tool !== "road" && c.tool !== "scatter") {
        const tool = c.tool;
        st.box = joined(st.box, along(st.last, hit.x, hit.z, (x, z) => dab(field, tool, x, z, brush, st.level)));
        st.last = [hit.x, hit.z];
        redraw(st.box);
      } else if (st.kind === "paint") {
        st.box = joined(st.box, along(st.last, hit.x, hit.z, (x, z) => paintDab(field, x, z, brush.size, c.s.slot)));
        st.last = [hit.x, hit.z];
        redraw(st.box);
      } else if (st.kind === "area") {
        along(st.last, hit.x, hit.z, (x, z) => paintDab({ ...field, materials: st.area }, x, z, brush.size, st.erase ? 0 : 1));
        st.last = [hit.x, hit.z];
        setAreaShown((n) => n + 1);
      } else if (st.kind === "point") {
        const points = st.line.points.map((q, i): [number, number] => (i === st.at ? [Math.fround(hit.x), Math.fround(hit.z)] : q));
        st.line = { ...st.line, points };
        setAreaShown((n) => n + 1);
      } else if (st.kind === "spot") {
        const places = st.rule.places.map((q, i) => (i === st.at ? { ...q, x: Math.fround(hit.x), z: Math.fround(hit.z), hand: true } : q));
        st.rule = { ...st.rule, places };
        setAreaShown((n) => n + 1);
      }
    };
    /** Ends the stroke: kept, or (`keep` false: cancelled, lost or Escape) undone with nothing written. */
    const end = (e: PointerEvent | null, keep: boolean) => {
      const st = stroke.current, c = now.current;
      if (!st) return;
      if (e) stop(e);
      stroke.current = null;
      if (canvas.hasPointerCapture(held)) canvas.releasePointerCapture(held);
      if (!keep) {
        if (st.kind === "sculpt") (t.heights.set(st.before), st.box && redraw(st.box));
        else if (st.kind === "paint") (t.materials.set(st.before), st.box && redraw(st.box));
        else if (st.kind === "area") st.area.set(st.before);
        return setAreaShown((n) => n + 1);
      }
      if (st.kind === "sculpt") {
        const hit = e && hitOf(e);
        if (st.ramp && hit) st.box = ramp(field, st.ramp, [hit.x, hit.y, hit.z], { size: c.s.size, strength: c.s.strength });
        redraw(st.box);
        c.commit(st.box && strokeOp(field, st.before, st.box, c.s.follow), "The stroke was not kept: ");
      } else if (st.kind === "paint") c.commit(st.box && paintOp(field, st.before, st.box), "The paint was not kept: ");
      else if (st.kind === "point") c.layLine(st.line.line, st.line.points, st.line);
      else if (st.kind === "spot") c.commit(st.rule, "The place was not moved: ");
    };
    const up = (e: PointerEvent) => end(e, true);
    const cancel = (e: PointerEvent) => end(e, false);
    const escape = (e: KeyboardEvent) => e.key === "Escape" && stroke.current && (e.preventDefault(), end(null, false));
    const blur = () => end(null, false);
    const swallow = (e: MouseEvent) => e.button === 0 && stop(e);
    const leave = () => setHover(null);
    host.addEventListener("pointerdown", down, true);
    host.addEventListener("pointermove", move, true);
    host.addEventListener("pointerup", up, true);
    host.addEventListener("pointercancel", cancel, true);
    host.addEventListener("lostpointercapture", cancel, true);
    window.addEventListener("keydown", escape, true);
    window.addEventListener("blur", blur);
    host.addEventListener("click", swallow, true);
    host.addEventListener("dblclick", swallow, true);
    host.addEventListener("pointerleave", leave);
    return () => {
      host.removeEventListener("pointerdown", down, true);
      host.removeEventListener("pointermove", move, true);
      host.removeEventListener("pointerup", up, true);
      host.removeEventListener("pointercancel", cancel, true);
      host.removeEventListener("lostpointercapture", cancel, true);
      window.removeEventListener("keydown", escape, true);
      window.removeEventListener("blur", blur);
      // A stroke cut off by a new tool is drawn again from the edits.
      if (stroke.current) (stroke.current = null, setAsked((n) => n + 1));
      host.removeEventListener("click", swallow, true);
      host.removeEventListener("dblclick", swallow, true);
      host.removeEventListener("pointerleave", leave);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tool, view, handle, redraw]);

  // ---- what is drawn over the map ----
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !view) return;
    const o = overlay(), floor = view.floor, st = stroke.current;
    if (tool && hover && tool !== "road") o.line(ringPoints(floor, hover.x, hover.z, s.size), COLOURS.brush, true);
    for (const l of lines) {
      const shownLine = st?.kind === "point" && st.line.line === l.line ? st.line : l;
      const { path, ends } = pathPoints(floor, shownLine.points);
      o.line(path, l.line === chosenLine ? COLOURS.chosen : COLOURS.line);
      if (tool === "road" && l.line === chosenLine) o.dots(ends, COLOURS.chosen, 9);
    }
    if (drawing.length) {
      const { path, ends } = pathPoints(floor, hover ? [...drawing, [hover.x, hover.z]] : drawing);
      o.line(path, COLOURS.chosen);
      o.dots(ends, COLOURS.chosen, 9);
    }
    if (tool === "scatter") {
      const area = areas.get(areaKey(chosenRule ?? ""));
      if (area) o.dots(areaPoints(floor, area, view.terrain.side), COLOURS.line, 3);
      for (const r of rules) {
        const shownRule = st?.kind === "spot" && st.rule.rule === r.rule ? st.rule : r;
        const [made, hand] = spotPoints(floor, shownRule.places);
        o.dots(made, COLOURS.rule, r.rule === chosenRule ? 7 : 4);
        o.dots(hand, COLOURS.hand, r.rule === chosenRule ? 8 : 5);
      }
    }
    stage.scene.add(o.group);
    stage.draw();
    return () => (stage.scene.remove(o.group), o.clear(), stage.draw());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [handle, view, tool, hover, s.size, lines, rules, drawing, chosenLine, chosenRule, areaShown]);

  const choose = (to: Tool | null) => {
    if (to) p.deselect();
    setDrawing((d) => (d.length ? [] : d));
    setTool(to);
  };
  const t = view?.terrain;
  const under = hover && t ? t.materials[Math.round(hover.z / CELL) * t.side + Math.round(hover.x / CELL)] : undefined;
  return {
    tool, choose, s, set, problem, lines, rules, drawing, chosenLine, chooseLine, chosenRule, chooseRule, under,
    finishLine, dropDrawing: () => setDrawing([]), layLine, fill,
    /** Whether a rule has a painted area kept, so it can be run again. */
    painted: (rule: string | null) => areas.has(areaKey(rule ?? "")),
    clearArea: (rule: string | null) => (areas.delete(areaKey(rule ?? "")), setAreaShown((n) => n + 1)),
    takeRule: (r: RuleOp) => commit({ ...r, places: r.places.filter((x) => x.hand) }, `The rule ${r.rule} was not taken away: `),
  };
}
