// The floors of a dungeon map's 3D view (useDungeonFloors.ts): which triangles of its .DG are floor, its storeys (one
// shown alone, the camera taken to one), the ceilings left out, the collision's picture, the floors over and under the
// selected place with a button that puts it on the one meant, and the dungeon's small map, drawn by the backend from
// the floors and saved as a picture. Nothing here writes the .DG: putting a place on a floor is an edit of the map's
// .wld, as any move of it is.

import { useEffect, useMemo, useRef, useState, type PointerEvent, type RefObject } from "react";
import { api, errorMessage } from "../../../lib/api";
import { formatCount } from "../../../lib/format";
import { floorsApi, type FloorMinimap, type FloorSource } from "../../../lib/legacy/floorsApi.ts";
import { useApp } from "../../../stores/app";
import { Button, cx, Switch } from "../../../components/ui/primitives";
import type { StageHandle } from "../MapStage";
import { Float } from "../../workspace/Floating";
import { useShared } from "../../workspace/shared";
import { bandOf, floorsHere, KIND_COLOURS, levelName, nextLevel, OVERHANG_DEGREES, CEILING, FLAT, SLOPE, WALL } from "./floors.ts";
import type { DungeonFloorsState, KindsShown } from "./useDungeonFloors";

/** The small map's side as read for the panel, as shown, and as saved. */
const READ_SIDE = 256, SHOWN_SIDE = 232, SAVED_SIDE = 1024;
const LEGEND: [number, string][] = [[FLAT, "level floor"], [SLOPE, "slope or stair"], [WALL, "wall"], [CEILING, "ceiling"]];
const css = (k: number) => `rgb(${KIND_COLOURS[k]!.map((c) => Math.round(c * 255)).join(" ")})`;
const SOURCES: Record<FloorSource, string> = { collision: "the collision", drawn: "what is drawn", both: "the collision, and what is drawn in the nodes without any" };

export interface FloorsPanelProps {
  archiveId: number;
  floors: DungeonFloorsState;
  handle: RefObject<StageHandle | null>;
  /** Where the selected place of the client's map is, when it moves here; null with none. */
  at: { x: number; y: number; z: number } | null;
  /** Puts the selected place at height `y`, as one edit of the map's .wld. */
  put: (y: number) => void;
  /** Why the selected place cannot be put on a floor; null when it can. */
  whyNot: string | null;
  /** The key the workspace's menus open it by. */
  tool?: string;
}

/** The dungeon's small map for the band shown, with the place the camera looks at marked; a press goes there. */
function SmallMap({ archiveId, f, handle, band }: { archiveId: number; f: DungeonFloorsState; handle: RefObject<StageHandle | null>; band: readonly [number, number] }) {
  const canvas = useRef<HTMLCanvasElement>(null), dot = useRef<SVGCircleElement>(null);
  const [map, setMap] = useState<FloorMinimap | null>(null), [problem, setProblem] = useState<string | null>(null);
  const { entry, asked } = f, [from, to] = band;
  useEffect(() => {
    if (entry === null) return void setMap(null);
    let live = true;
    floorsApi.minimap(archiveId, entry, asked, from, to, READ_SIDE).then(
      (m) => live && (setMap(m), setProblem(null)),
      (e: unknown) => live && (setMap(null), setProblem(`The small map could not be drawn: ${errorMessage(e)}`)),
    );
    return () => void (live = false);
  }, [archiveId, entry, asked, from, to, f.floors]);
  useEffect(() => {
    const c = canvas.current, ctx = c?.getContext("2d");
    if (!c || !ctx || !map) return;
    [c.width, c.height] = [map.side, map.side];
    ctx.putImageData(new ImageData(map.rgba as Uint8ClampedArray<ArrayBuffer>, map.side, map.side), 0, 0);
  }, [map]);
  // The camera's mark follows every picture through the stage.
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !map) return;
    const show = () => {
      const at = stage.lookedAt(), x = ((at.x - map.x) / map.size) * SHOWN_SIDE, y = (1 - (at.z - map.z) / map.size) * SHOWN_SIDE;
      dot.current?.setAttribute("cx", String(x));
      dot.current?.setAttribute("cy", String(y));
      dot.current?.setAttribute("visibility", x >= 0 && y >= 0 && x <= SHOWN_SIDE && y <= SHOWN_SIDE ? "visible" : "hidden");
    };
    show();
    return stage.watch(show);
  }, [handle, map]);
  const go = (x: PointerEvent<HTMLDivElement>) => {
    if (!map || x.button !== 0) return;
    const box = x.currentTarget.getBoundingClientRect();
    handle.current?.moveOver(map.x + ((x.clientX - box.left) / box.width) * map.size, map.z + (1 - (x.clientY - box.top) / box.height) * map.size);
  };
  return (
    <div className="flex flex-col gap-1">
      <div role="img" aria-label={`Small map of the floors between the heights ${from.toFixed(1)} and ${to.toFixed(1)}; a press looks there`} onPointerDown={go} className="relative cursor-crosshair rounded-xs border border-line bg-bg-0" style={{ width: SHOWN_SIDE, height: SHOWN_SIDE }}>
        <canvas ref={canvas} className="h-full w-full" style={{ imageRendering: "pixelated" }} />
        <svg className="pointer-events-none absolute inset-0 h-full w-full">
          <circle ref={dot} r={4} fill="none" stroke="#ffd166" strokeWidth={2} visibility="hidden" />
        </svg>
      </div>
      {problem && <p role="note" className="text-2xs text-warn">{problem}</p>}
      {map && <p className="text-2xs text-text-2">North (+z) is up. It shows {map.size.toFixed(0)} steps a side, from x {map.x.toFixed(0)} and z {map.z.toFixed(0)}; the ring is where the camera looks.</p>}
    </div>
  );
}

export default function FloorsPanel({ archiveId, floors: f, handle, at, put, whyNot, tool }: FloorsPanelProps) {
  const toast = useApp((s) => s.toast);
  const [open] = useShared(tool, false);
  const [from, setFrom] = useState(""), [to, setTo] = useState(""), [saving, setSaving] = useState(false);
  // The storey the camera was last sent to, and the height it was left at: where it is until it is moved.
  const sent = useRef<{ level: number; y: number } | null>(null);
  const data = f.floors, levels = data?.levels ?? [], { shown, set } = f;
  // Every height of the dungeon: what the small map shows while no storey is shown alone.
  const whole = useMemo((): readonly [number, number] | null => (data?.bounds ? [data.bounds[0][1] - 1, data.bounds[1][1] + 1] : null), [data]);
  const here = useMemo(() => (at && f.index ? floorsHere(f.index.at(at.x, at.z), at.y, levels) : []), [at, f.index, levels]);
  if (!open) return null;

  const alone = (level: number | null) => {
    const l = level === null ? null : levels[level];
    set({ level, band: l ? [l.from, l.to] : null });
  };
  const typed = bandOf(from, to);
  /** The camera goes to storey `i` where it is. A storey shown alone: that one is shown instead, and the camera keeps
   *  its height over the floor. Every floor shown: it stays under the storey above, inside the one it goes to. */
  const go = (i: number) => {
    const l = levels[i], above = levels[i + 1], stage = handle.current;
    if (!l || !stage) return;
    stage.toHeight(l.floor, shown.band || !above ? undefined : l.to);
    sent.current = { level: i, y: stage.camera.position.y };
    if (shown.level !== null) alone(i);
  };
  const camera = (up: boolean) => {
    const stage = handle.current;
    // The storey it is at: the one shown alone, else the one it was sent to and has not left, else the one it looks at.
    const stays = stage && sent.current && sent.current.y === stage.camera.position.y ? sent.current.level : null;
    const at = levels[shown.level ?? stays ?? -1];
    const next = stage ? nextLevel(levels, at?.floor ?? stage.heightNow(), up) : null;
    if (next !== null) go(next);
    else toast("info", levels.length ? `There is no floor ${up ? "above" : "below"} the one the camera is at.` : "This dungeon has no level floor to go to.");
  };
  const save = async () => {
    const band = shown.band ?? whole;
    if (f.entry === null || !band) return;
    let path: string | null = null;
    setSaving(true);
    try {
      const name = `${f.dg.replace(/^.*\\/, "").replace(/\.dg$/i, "")}${shown.level === null ? "" : `_floor${shown.level + 1}`}_map.png`;
      path = await api.saveFile("Save the small map", name, ["png"], "PNG picture");
      if (!path) return; // cancelled: nothing is written
      const bytes = await floorsApi.minimapSave(archiveId, f.entry, f.asked, band[0], band[1], SAVED_SIDE, path);
      toast("ok", `The small map is saved: ${path} (${SAVED_SIDE} by ${SAVED_SIDE} pixels, ${bytes.toLocaleString()} bytes).`);
    } catch (e) {
      toast("error", `The small map was not saved${path ? ` to ${path}` : ""}: ${errorMessage(e)}`, "message");
    } finally {
      setSaving(false);
    }
  };
  const c = data?.counts;
  return (
    <Float tool={tool} title="Dungeon floors">
      <div className="flex w-64 flex-col gap-2 p-2 text-xs">
        <p role="status" className="text-2xs text-text-2">
          {f.reading && !data ? "Reading the dungeon's floors…" : null}
          {data && c
            ? `The floors are read from ${SOURCES[data.source]}: ${formatCount(data.kinds.length)} triangles, ${formatCount(f.index?.count ?? 0)} of them can be stood on (facing up, no steeper than 60 degrees). ` +
              `${formatCount(c.nodesWithCollision)} of ${formatCount(c.nodes)} nodes have collision` +
              (data.source === "collision" ? "." : `; drawn triangles whose winding their normals do not bear out are never floors (${formatCount(c.drawnUnverified)} here).`)
            : null}
        </p>
        {f.problem && <p role="note" className="text-2xs text-warn">{f.problem}</p>}
        <label className="flex items-center gap-2">
          <span className="shrink-0">Floors from</span>
          <select aria-label="Floors read from" value={f.asked ?? ""} onChange={(e) => f.ask(e.target.value === "" ? null : (e.target.value as FloorSource))} className="h-6 min-w-0 flex-1 rounded-sm border border-line bg-bg-0 px-1 text-xs">
            <option value="">The collision, else what is drawn</option>
            <option value="collision">The collision ({formatCount(c?.collisionWalkable ?? 0)} floor triangles)</option>
            <option value="drawn">What is drawn ({formatCount(c ? c.drawn - c.drawnUnverified : 0)} triangles)</option>
            <option value="both">The collision, and what is drawn in the {formatCount(c ? c.nodes - c.nodesWithCollision : 0)} nodes without any</option>
          </select>
        </label>

        <div role="group" aria-label="Storeys" className="flex flex-col gap-1 rounded-xs border border-line p-1.5">
          <span className="font-medium text-text-0">Storeys</span>
          <ul role="radiogroup" aria-label="Storey shown" className="flex flex-col gap-0.5">
            <li>
              <button type="button" role="radio" aria-checked={shown.band === null} onClick={() => alone(null)} className={cx("w-full rounded-xs px-1 py-0.5 text-left hover:bg-bg-3", shown.band === null && "bg-gold/20")}>
                All floors
              </button>
            </li>
            {levels.map((l, i) => (
              <li key={i} className="flex items-center gap-1">
                <button type="button" role="radio" aria-checked={shown.level === i} title={`Shows only the heights ${l.from.toFixed(1)} to ${l.to.toFixed(1)}: ${formatCount(Math.round(l.area))} square steps of floor. The pointer then finds only this storey's floors`} onClick={() => alone(i)} className={cx("min-w-0 flex-1 truncate rounded-xs px-1 py-0.5 text-left hover:bg-bg-3", shown.level === i && "bg-gold/20")}>
                  {levelName(levels, i)}
                </button>
                <Button aria-label={`Look at ${levelName(levels, i)}`} title="Takes the camera to this floor, where it is: under the floor above while every floor is shown; with a storey shown alone, this one is shown instead" onClick={() => go(i)}>Go</Button>
              </li>
            ))}
          </ul>
          {data && levels.length === 0 && <p className="text-2xs text-text-2">No level floor was found, so no storey is told apart. A band of heights can still be shown alone.</p>}
          <div className="flex flex-wrap items-center gap-1">
            <label className="flex items-center gap-1">
              From
              <input aria-label="Band from height" inputMode="decimal" value={from} onChange={(e) => setFrom(e.target.value)} className="h-6 w-14 rounded-sm border border-line bg-bg-0 px-1 text-xs tabular" />
            </label>
            <label className="flex items-center gap-1">
              to
              <input aria-label="Band to height" inputMode="decimal" value={to} onChange={(e) => setTo(e.target.value)} className="h-6 w-14 rounded-sm border border-line bg-bg-0 px-1 text-xs tabular" />
            </label>
            <Button disabled={!typed} title={typed ? "Shows only what lies between the two heights" : "Two heights, the first below the second"} onClick={() => typed && set({ level: null, band: typed })}>Show this band</Button>
          </div>
          {shown.band && (
            <p role="status" className="text-2xs text-text-2">
              Only the heights {shown.band[0].toFixed(1)} to {shown.band[1].toFixed(1)} are drawn in the studio&rsquo;s picture, and found by the pointer. The game&rsquo;s own picture shows every floor.
            </p>
          )}
          <div className="flex flex-wrap gap-1">
            <Button title="Takes the camera to the storey above the one it is at" onClick={() => camera(true)}>Camera up a floor</Button>
            <Button title="Takes the camera to the storey below the one it is at" onClick={() => camera(false)}>Camera down a floor</Button>
          </div>
        </div>

        <div role="group" aria-label="What is drawn" className="flex flex-col gap-1 rounded-xs border border-line p-1.5">
          <Switch on={shown.ceilings} onChange={(ceilings) => set({ ceilings })} title={`Leaves out every drawn triangle of the dungeon that faces down, leaning over by more than ${OVERHANG_DEGREES} degrees (ceilings, a dome's sides, arches), so its rooms are seen from above. Upright walls stay`}>Hide the ceilings</Switch>
          <label className="flex items-center gap-2">
            <span className="shrink-0">Collision</span>
            <select aria-label="Collision picture" value={shown.kinds} onChange={(e) => set({ kinds: e.target.value as KindsShown })} className="h-6 min-w-0 flex-1 rounded-sm border border-line bg-bg-0 px-1 text-xs">
              <option value="off">Not drawn</option>
              <option value="floors">The floors that can be stood on</option>
              <option value="all">Every triangle</option>
            </select>
          </label>
          {shown.kinds !== "off" && (
            <Switch on={shown.through} onChange={(through) => set({ through })} title="Draws the collision over everything, so what lies under a drawn floor or inside a wall is seen too. Off: what is drawn hides it, as it would any thing">Seen through what is drawn</Switch>
          )}
          {shown.kinds !== "off" && (
            <ul aria-label="Colours of the collision picture" className="flex flex-wrap gap-x-2 gap-y-0.5 text-2xs text-text-2">
              {LEGEND.filter(([k]) => shown.kinds === "all" || k === FLAT || k === SLOPE).map(([k, name]) => (
                <li key={k} className="flex items-center gap-1">
                  <span aria-hidden className="inline-block h-2 w-2 rounded-xs" style={{ background: css(k) }} />
                  {name}
                </li>
              ))}
            </ul>
          )}
        </div>

        <div role="group" aria-label="Floors at the selection" className="flex flex-col gap-1 rounded-xs border border-line p-1.5">
          <span className="font-medium text-text-0">Floors at the selection</span>
          {!at && <p className="text-2xs text-text-2">Select a placed thing of the client&rsquo;s map to see the floors over and under it, and put it on the one meant.</p>}
          {at && here.length === 0 && <p className="text-2xs text-text-2">No floor lies over or under it at x {at.x.toFixed(1)}, z {at.z.toFixed(1)}.</p>}
          {at && here.length > 0 && (
            <ul aria-label="Floors over and under the selection" className="flex flex-col gap-0.5">
              {here.map((h) => (
                <li key={h.height} className="flex items-center gap-1">
                  <span className={cx("min-w-0 flex-1 truncate", h.where === "on" && "text-gold")}>
                    {h.where === "above" ? "Above" : h.where === "below" ? "Below" : "On it"}: height {h.height.toFixed(2)}
                    {h.where === "on" ? "" : ` (${Math.abs(h.height - at.y).toFixed(2)} ${h.where === "above" ? "up" : "down"})`}
                    {h.level === null ? "" : `, floor ${h.level + 1}`}
                  </span>
                  {h.where !== "on" && (
                    <Button disabled={whyNot !== null} aria-label={`Put it on the floor at height ${h.height.toFixed(2)}`} title={whyNot ?? "Moves the selected place straight up or down onto this floor, as one edit of the map's file"} onClick={() => put(h.height)}>
                      Put here
                    </Button>
                  )}
                </li>
              ))}
            </ul>
          )}
        </div>

        <div role="group" aria-label="Small map" className="flex flex-col gap-1 rounded-xs border border-line p-1.5">
          <span className="font-medium text-text-0">Small map{shown.band ? (shown.level === null ? " of the band" : ` of ${levelName(levels, shown.level)}`) : " of every floor"}</span>
          {(shown.band ?? whole) && data ? <SmallMap archiveId={archiveId} f={f} handle={handle} band={(shown.band ?? whole)!} /> : <p className="text-2xs text-text-2">There are no floors to draw.</p>}
          <Button disabled={saving || f.entry === null || !(shown.band ?? whole)} title={`The same picture at ${SAVED_SIDE} by ${SAVED_SIDE} pixels, as a PNG: level floors grey (the higher the lighter), slopes amber, the rest clear`} onClick={() => void save()}>
            {saving ? "Saving…" : "Save the small map…"}
          </Button>
        </div>
      </div>
    </Float>
  );
}
