// The walls of a server map on its 3D page: drawn on the ground with the players' walls of a linked server, painted
// with a brush (one stroke one undo step of the table, kept with it until its Save), "Can they get there?" between two
// clicked cells, the pockets of ground the map's main ground does not join, and the row values drawn on the map.
import { useEffect, useMemo, useRef, useState, type RefObject } from "react";
import * as THREE from "three";
import { ndcAt } from "../splitViews.ts";
import { errorMessage, type MapBox, type ServerMapView } from "../../../lib/api";
import { formatCount } from "../../../lib/format";
import { useKept } from "../../../lib/useKept";
import { useApp } from "../../../stores/app";
import { Button, cx } from "../../../components/ui/primitives";
import { MapSwitch } from "../../gameview/MapSwitch";
import type { StageHandle } from "../MapStage";
import { Float } from "../../workspace/Floating";
import { useShared } from "../../workspace/shared";
import { onLevel, type Floor } from "../shapes";
import { applied, brushLine, cellAt, MOST_RADIUS, strokeOf, type Cell } from "./cells.ts";
import { drawCircles, drawLabels, drawReach, drawWalls, type WallSheet } from "./overlay.ts";
import { chaseOf, levelSpan, portalWords } from "./values.ts";
import { wallsApi, type Pockets, type Reach, type RowValues } from "./wallsApi.ts";

type Mode = "look" | "wall" | "open" | "reach";
/** How far a ray is followed to the ground. */
const FAR = 20_000;
/** Pockets listed in the panel. */
const LISTED = 60;

interface Props {
  tableId: number;
  view: ServerMapView;
  map: Floor | null;
  walls: Uint8Array | null;
  setWalls: (walls: Uint8Array) => void;
  handle: RefObject<StageHandle | null>;
  box: RefObject<HTMLDivElement | null>;
  values: RowValues | null;
  valuesProblem: string | null;
  /** The key the workspace's menus open it by: the block is then a floating window, shown only while it is open. */
  tool?: string;
}

/** Where the pointer meets the ground (a field's, else the dungeon's level `ground`), in the game's x and z. */
function groundAt(handle: StageHandle, map: Floor, e: PointerEvent | MouseEvent, ground: number): [number, number] | null {
  const canvas = e.target;
  if (!(canvas instanceof HTMLCanvasElement)) return null;
  const ndc = ndcAt(canvas, e), caster = new THREE.Raycaster();
  if (!ndc) return null; // on a look-only view
  handle.camera.updateMatrixWorld();
  caster.setFromCamera(new THREE.Vector2(...ndc), handle.camera);
  const { origin: o, direction: d } = caster.ray, ray = { from: [o.x, o.y, -o.z] as const, way: [d.x, d.y, -d.z] as const };
  if (!map.field) return onLevel(ray, ground);
  // Down the ray until it is under the ground, then halved back to it.
  let before = 0;
  for (let t = 0; t < FAR; ) {
    const at = (s: number) => map.floor(ray.from[0] + ray.way[0] * s, ray.from[2] + ray.way[2] * s, Infinity);
    const floor = at(t), over = floor === null ? null : ray.from[1] + ray.way[1] * t - floor;
    if (over !== null && over <= 0) {
      for (let i = 0; i < 14; i++) {
        const half = (before + t) / 2, f = at(half);
        if (f !== null && ray.from[1] + ray.way[1] * half - f <= 0) t = half;
        else before = half;
      }
      return [ray.from[0] + ray.way[0] * t, ray.from[2] + ray.way[2] * t];
    }
    before = t;
    t += over === null ? 8 : Math.max(1, over * 0.4);
  }
  return null;
}

export default function WallsTools({ tableId, view, map, walls, setWalls, handle, box, values, valuesProblem, tool }: Props) {
  const toast = useApp((s) => s.toast), editable = useApp((s) => !!s.tables[tableId]?.editable);
  const size = view.size;
  const [shown, setShown] = useKept("server-maps:walls", false);
  const [playersOn, setPlayersOn] = useKept("server-maps:player-walls", true);
  const [valuesOn, setValuesOn] = useKept("server-maps:row-values", false);
  const [players, setPlayers] = useState<Uint8Array | null>(null);
  const [mode, setMode] = useState<Mode>("look");
  const [open] = useShared(tool, false);
  // Its window closed, no brush holds the left button; what is switched on stays drawn.
  useEffect(() => void (tool && !open && setMode("look")), [tool, open]);
  const [radius, setRadius] = useState(2);
  const [busy, setBusyNow] = useState(false);
  // A stroke's call is on its way: a ref, so that a second stroke cannot start before the button's render.
  const working = useRef(false);
  const setBusy = (on: boolean) => ((working.current = on), setBusyNow(on));
  const [reach, setReach] = useState<{ from: Cell; to: Cell | null; answer: Reach | null } | null>(null);
  const [pockets, setPockets] = useState<Pockets | null>(null);
  const [strokes, setStrokes] = useState(0); // painted here; the table's Undo, Redo and Revert take them
  const sheet = useRef<WallSheet | null>(null);
  const bits = useRef(walls);
  bits.current = walls;
  // A dungeon's level: the server knows no heights, so its lines stand where its areas do.
  const ground = useMemo(() => {
    const ys = view.areas.flatMap((a) => (a.box.y0 !== null && Number.isFinite(a.box.y0) ? [a.box.y0] : [])).sort((a, b) => a - b);
    return ys[ys.length >> 1] ?? 0;
  }, [view.areas]);

  useEffect(() => {
    let live = true;
    wallsApi.playerWalls(tableId).then(
      (b) => live && setPlayers(new Uint8Array(b)),
      (x: unknown) => live && (setPlayers(null), toast("warn", `The players' walls cannot be read: ${errorMessage(x)}`)),
    );
    return () => void (live = false);
  }, [tableId, toast]);

  // ---- drawing ----
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !map || !walls || !shown) return;
    const drawn = drawWalls(size, walls, playersOn ? players : null, map);
    sheet.current = drawn;
    stage.scene.add(drawn.group);
    stage.draw();
    return () => ((sheet.current = null), drawn.dispose(), stage.draw());
  }, [handle, map, walls, players, playersOn, shown, size]);
  useEffect(() => {
    const stage = handle.current, answer = reach?.answer;
    if (!stage || !map || !reach?.to || !answer) return;
    const drawn = drawReach(reach.from, reach.to, answer.last, answer.path, map, ground);
    stage.scene.add(drawn.group);
    stage.draw();
    return () => (drawn.dispose(), stage.draw());
  }, [handle, map, reach, ground]);
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !map || !values || !valuesOn) return;
    // An area with a number that is none has no middle.
    const middle = (b: MapBox) => (b.x0 === null || b.x1 === null || b.z0 === null || b.z1 === null ? null : { x: (b.x0 + b.x1) / 2, z: (b.z0 + b.z1) / 2 });
    const circles = view.areas.flatMap((a) => {
      const radius = chaseOf(values, a.monsters), at = middle(a.box);
      return radius === null || !at ? [] : [{ ...at, radius }];
    });
    const labels = [
      ...view.areas.flatMap((a) => {
        const levels = levelSpan(values, a.monsters), at = middle(a.box);
        return at ? [{ ...at, colour: "#9ff0b8", text: `${levels === null ? "" : `Lv ${levels} `}x${a.count}` }] : [];
      }),
      ...values.portals.flatMap((p, i) => {
        const at = view.portals[i];
        return at && at.x !== null && at.z !== null ? [{ x: at.x, z: at.z, colour: "#a9cdff", text: portalWords(p).replace(/^levels /, "Lv ") }] : [];
      }),
    ];
    const rings = drawCircles(circles, map, "#ffcf5a", ground), named = drawLabels(labels, map, ground);
    stage.scene.add(rings.group, named.group);
    stage.draw();
    return () => (rings.dispose(), named.dispose(), stage.draw());
  }, [handle, map, values, valuesOn, view, ground]);

  // ---- the pointer: a stroke, or the two cells of a reach ----
  const send = async (cells: { wall: number[]; open: number[] }) => {
    const state = await wallsApi.paint(tableId, cells.wall, cells.open);
    useApp.getState().setTableState(tableId, state);
  };
  const stepRef = useRef({ mode, radius, map, shown, setBusy });
  stepRef.current = { mode, radius, map, shown, setBusy };
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    let held: { cells: Set<number>; last: Cell; wall: boolean } | null = null;
    const at = (e: PointerEvent | MouseEvent) => {
      const stage = handle.current, { map } = stepRef.current, p = stage && map ? groundAt(stage, map, e, ground) : null;
      return p && cellAt(size, p[0], p[1]);
    };
    const mine = (e: PointerEvent | MouseEvent) => stepRef.current.mode !== "look" && e.button === 0 && e.target instanceof HTMLCanvasElement;
    const down = (e: PointerEvent) => {
      if (!mine(e)) return;
      e.stopPropagation();
      e.preventDefault();
      const cell = at(e), { mode, radius } = stepRef.current;
      if (!cell) return;
      if (mode === "reach") {
        setReach((r) => (r && !r.to ? { ...r, to: cell } : { from: cell, to: null, answer: null }));
        return;
      }
      if (working.current) return;
      const wall = mode === "wall", cells = new Set(brushLine(size, cell, cell, radius));
      held = { cells, last: cell, wall };
      sheet.current?.mark([...cells], wall);
      handle.current?.draw();
      (e.target as Element).setPointerCapture?.(e.pointerId);
    };
    const move = (e: PointerEvent) => {
      if (!held) return;
      e.stopPropagation();
      const cell = at(e);
      if (!cell) return;
      const more = brushLine(size, held.last, cell, stepRef.current.radius).filter((c) => !held!.cells.has(c));
      more.forEach((c) => held!.cells.add(c));
      held.last = cell;
      sheet.current?.mark(more, held.wall);
      handle.current?.draw();
    };
    const up = (e: PointerEvent) => {
      if (!held) return;
      e.stopPropagation();
      const now = bits.current, stroke = now && strokeOf(now, held.cells, held.wall);
      held = null;
      if (!stroke) return;
      const setBusy = stepRef.current.setBusy;
      setBusy(true);
      send(stroke.wall ? { wall: stroke.cells, open: [] } : { wall: [], open: stroke.cells }).then(
        () => {
          if (now) setWalls(applied(now, stroke.cells, stroke.wall));
          setStrokes((n) => n + 1);
        },
        (x: unknown) => {
          toast("warn", `The walls were not painted: ${errorMessage(x)}`);
          if (now) setWalls(now.slice()); // the sheet is drawn again as the map holds it
        },
      ).finally(() => setBusy(false));
    };
    // A stroke the pointer or the window lost writes nothing; the sheet is drawn again as the map holds it.
    const lost = () => {
      if (!held) return;
      held = null;
      if (bits.current) setWalls(bits.current.slice());
    };
    // A click that painted or picked a cell selects nothing.
    const click = (e: MouseEvent) => mine(e) && e.stopPropagation();
    const options = { capture: true };
    el.addEventListener("pointerdown", down, options);
    el.addEventListener("pointermove", move, options);
    el.addEventListener("pointerup", up, options);
    el.addEventListener("click", click, options);
    el.addEventListener("pointercancel", lost, options);
    window.addEventListener("blur", lost);
    return () => {
      el.removeEventListener("pointercancel", lost, options);
      window.removeEventListener("blur", lost);
      el.removeEventListener("pointerdown", down, options);
      el.removeEventListener("pointermove", move, options);
      el.removeEventListener("pointerup", up, options);
      el.removeEventListener("click", click, options);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [box, handle, size, ground, tableId]);

  useEffect(() => {
    if (!reach?.to || reach.answer) return;
    let live = true;
    wallsApi.reach(tableId, reach.from, reach.to).then(
      (answer) => live && setReach((r) => (r && r.to ? { ...r, answer } : r)),
      (x: unknown) => live && (toast("warn", errorMessage(x)), setReach(null)),
    );
    return () => void (live = false);
  }, [reach, tableId, toast]);

  const findPockets = () => {
    setBusy(true);
    wallsApi.pockets(tableId).then(setPockets, (x: unknown) => toast("warn", errorMessage(x))).finally(() => setBusy(false));
  };
  const goTo = (low: Cell, high: Cell) => {
    const x = (low[0] + high[0] + 1) / 2, z = (low[1] + high[1] + 1) / 2;
    handle.current?.goTo(x, map?.floor(x, z, Infinity) ?? ground, z, Math.max(24, high[0] - low[0], high[1] - low[1]));
  };
  const answer = reach?.answer;
  const modes: [Mode, string, string][] = [
    ["look", "Look", "Clicks select as usual"],
    ["wall", "Wall", "Drag to make walls: one stroke is one undo step of the table"],
    ["open", "Open", "Drag to clear walls: one stroke is one undo step of the table"],
    ["reach", "Can they get there?", "Click two cells: a line of sight, a monster's chase and a walk"],
  ];

  if (tool && !open) return null;
  return (
    <Float tool={tool} title="Walls">
      <div role="group" aria-label="Walls" className={tool ? "flex max-w-xl flex-col gap-1.5 px-2 py-1.5 text-xs text-text-1" : "flex max-w-xl flex-col gap-1.5 rounded-md border border-line bg-bg-0/90 px-2 py-1.5 text-xs text-text-1"}>
        <div className="flex flex-wrap items-center gap-1">
          <MapSwitch on={shown} name="Walls" colour="#eb4034" title={shown ? "Hide the walls" : "Show the server's walls on the ground: red both, orange monsters only, blue players only"} turn={() => setShown(!shown)} />
          {players && players.length > 0 && <MapSwitch on={playersOn} name="Players' walls" colour="#4696ff" title="The players' walls of the linked server's PlayerWalls folder" turn={() => setPlayersOn(!playersOn)} />}
          <MapSwitch on={valuesOn} name="Row values" colour="#ffcf5a" title={values?.from.join("\n") ?? valuesProblem ?? "Reading the values"} turn={() => setValuesOn(!valuesOn)} />
        </div>
        <div className="flex flex-wrap items-center gap-1" role="radiogroup" aria-label="What a click does">
          {modes.map(([m, name, title]) => (
            <button
              key={m} type="button" role="radio" aria-checked={mode === m} title={title} disabled={(m === "wall" || m === "open") && (!editable || !walls)}
              onClick={() => (setMode(m), m === "reach" && setReach(null), (m === "wall" || m === "open") && setShown(true))}
              className={cx("h-7 rounded-sm px-2 hover:bg-bg-3 disabled:opacity-40", mode === m && "bg-gold/15 text-text-0")}
            >
              {name}
            </button>
          ))}
          {(mode === "wall" || mode === "open") && (
            <label className="flex items-center gap-1 text-2xs text-text-2">
              Brush
              <input type="range" min={0} max={MOST_RADIUS} value={radius} onChange={(e) => setRadius(Number(e.target.value))} aria-label="Brush radius in cells" />
              <span className="w-6 tabular">{radius}</span>
            </label>
          )}
        </div>
        {strokes > 0 && <p className="text-2xs text-text-2" role="status">{formatCount(strokes)} stroke{strokes === 1 ? "" : "s"} painted here: the table's Undo takes each back, and Save writes the walls with the map</p>}
        {mode === "reach" && (
          <p className="text-2xs" role="status">
            {!reach ? "Click where one stands." : !reach.to ? `From ${reach.from[0]}, ${reach.from[1]}: click where to.` : !answer ? "Working it out" : (
              <>
                {answer.sees ? "Sees it" : `Sight stops at ${answer.last[0]}, ${answer.last[1]}`}; {answer.chases ? "a monster there chases it" : "a monster there does not chase it"};{" "}
                {answer.path ? `a walk of ${formatCount(answer.path.length - 1)} steps` : "no walk joins them"}. No heights: a bridge reads as open or as a wall.
              </>
            )}
          </p>
        )}
        <div className="flex flex-wrap items-center gap-2">
          <Button disabled={busy || !walls} onClick={findPockets} title="Lists the open ground the map's main ground does not join">Find pockets</Button>
          {pockets && <span className="text-2xs text-text-2">{formatCount(pockets.pieces)} pieces of open ground; the main one has {formatCount(pockets.main)} cells; {formatCount(pockets.pockets.length)} cut off</span>}
        </div>
        {pockets && pockets.pockets.length > 0 && (
          <ul className="max-h-40 overflow-y-auto" aria-label="Cut-off pockets">
            {pockets.pockets.slice(0, LISTED).map((p) => (
              <li key={`${p.at[0]},${p.at[1]}`}>
                <button type="button" className="w-full rounded-sm px-1 text-left hover:bg-bg-3" onClick={() => goTo(p.low, p.high)}>
                  {formatCount(p.cells)} cells at {p.at[0]}, {p.at[1]}
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>
    </Float>
  );
}
