// The small map in a corner of the 3D picture: the map's ground from above as the older map page draws it (north up),
// where the camera stands and what it looks at, and a press or a drag that takes the camera there.

import { useEffect, useLayoutEffect, useRef, type KeyboardEvent, type PointerEvent, type RefObject, type SyntheticEvent } from "react";
import type { MapTerrain } from "../../../lib/api";
import { terrainData, terrainImage } from "../../world/mapModel";
import type { ClientMap } from "../legacyGround";
import type { StageHandle } from "../MapStage";
import { CELL } from "../place.ts";
import { MINIMAP_SIZE, fitOf, stepped, toPixel, toWorld, wedgeOf } from "./minimapSpace.ts";

const TITLE = "Where the camera stands and what it looks at, north up. Press or drag to look at that place; the arrow keys move a step";
/** The mark on what the camera looks at, in CSS pixels. */
const MARK = 3.5;

/** The ground as the older page's 2D map shows it (shaded heights, a pixel a sample), on a canvas of its own: worked
 *  out once for a map and only scaled after. */
function groundPicture(t: MapTerrain): HTMLCanvasElement {
  const image = terrainImage(terrainData(t.side, t.extent, CELL, t.heights, t.materials), "relief"), canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [image.width, image.height];
  canvas.getContext("2d")?.putImageData(new ImageData(image.rgba as Uint8ClampedArray<ArrayBuffer>, image.width, image.height), 0, 0);
  return canvas;
}

/** Draws the map's square on `canvas`, as large as its pixels are now: its ground, or with none only its bounds. */
function paint(canvas: HTMLCanvasElement, side: number, picture: HTMLCanvasElement | null) {
  const g = canvas.getContext("2d"), f = fitOf(side, canvas.width, canvas.height);
  if (!g) return;
  g.clearRect(0, 0, canvas.width, canvas.height);
  if (!f) return;
  const across = f.side * f.scale;
  if (picture) {
    g.imageSmoothingQuality = "high";
    return g.drawImage(picture, f.left, f.top, across, across);
  }
  const line = Math.max(1, Math.round(canvas.width / MINIMAP_SIZE));
  [g.strokeStyle, g.lineWidth] = [getComputedStyle(canvas).color, line];
  g.strokeRect(f.left + line / 2, f.top + line / 2, across - line, across - line);
}

const stop = (x: SyntheticEvent) => x.stopPropagation();

/** `on`: the stage shows its map. `side`: the map's side in steps as the page knows it, for a map with no field of its
 *  own (a dungeon). It stands in the upper right of the box it is put in. */
export function Minimap({ handle, map, side, on }: { handle: RefObject<StageHandle | null>; map: ClientMap | null; side: number; on: boolean }) {
  const ground = useRef<HTMLCanvasElement>(null), cone = useRef<SVGPolygonElement>(null), way = useRef<SVGLineElement>(null), dot = useRef<SVGCircleElement>(null);
  // shortcut: the picture is of the heights when the map was shown, so ground the terrain tools change since is not
  // drawn again here; give this a count of those changes to draw by when that shows.
  const terrain = map?.terrain && map.terrain.side > 1 ? map.terrain : null;
  const span = map?.extent || side, shown = on && fitOf(span, MINIMAP_SIZE, MINIMAP_SIZE) !== null;

  useEffect(() => {
    const canvas = ground.current;
    if (!shown || !canvas) return;
    const picture = terrain && groundPicture(terrain);
    // In the screen's own pixels, and again when the window goes to a sharper screen.
    const size = new ResizeObserver(([e]) => {
      const exact = e?.devicePixelContentBoxSize?.[0], sharp = window.devicePixelRatio || 1;
      [canvas.width, canvas.height] = exact ? [exact.inlineSize, exact.blockSize] : [Math.round(MINIMAP_SIZE * sharp), Math.round(MINIMAP_SIZE * sharp)];
      paint(canvas, span, picture);
    });
    size.observe(canvas, { box: "device-pixel-content-box" });
    return () => size.disconnect();
  }, [shown, terrain, span]);

  // The camera's mark follows every picture through the stage, not through React. Before the first paint, so the mark
  // is never seen where it is not.
  useLayoutEffect(() => {
    const stage = handle.current, f = fitOf(span, MINIMAP_SIZE, MINIMAP_SIZE);
    if (!shown || !stage || !f) return;
    let was = [NaN, NaN, NaN, NaN, NaN];
    const show = () => {
      const at = stage.lookedAt(), eye = stage.camera.position, spread = Math.tan((stage.camera.fov * Math.PI) / 360) * stage.camera.aspect;
      // A camera that stands still moves no mark: no list and no text is made for a picture of it.
      if (at.x === was[0] && at.z === was[1] && eye.x === was[2] && eye.z === was[3] && spread === was[4]) return;
      const to = toPixel(f, at.x, at.z), from = toPixel(f, eye.x, -eye.z); // three.js's z is minus the game's
      if (![...to, ...from].every(Number.isFinite)) return;
      was = [at.x, at.z, eye.x, eye.z, spread];
      cone.current?.setAttribute("points", wedgeOf(from, to, spread).map((p) => p.join(",")).join(" "));
      // The line from the camera to the mark: a view as wide as it is long does not say which corner the camera is.
      for (const [name, n] of [["x1", from[0]], ["y1", from[1]], ["x2", to[0]], ["y2", to[1]]] as const) way.current?.setAttribute(name, String(n));
      dot.current?.setAttribute("cx", String(to[0]));
      dot.current?.setAttribute("cy", String(to[1]));
    };
    show();
    return stage.watch(show);
  }, [handle, shown, span, map]);

  if (!shown) return null;
  const go = (x: PointerEvent<HTMLDivElement>) => {
    const box = x.currentTarget.getBoundingClientRect(), f = fitOf(span, box.width, box.height);
    if (f) handle.current?.moveOver(...toWorld(f, x.clientX - box.left, x.clientY - box.top));
  };
  const onDown = (x: PointerEvent<HTMLDivElement>) => {
    x.stopPropagation();
    if (x.button !== 0) return;
    x.currentTarget.setPointerCapture(x.pointerId); // let go by the browser when the button is
    go(x);
  };
  const onKey = (x: KeyboardEvent<HTMLDivElement>) => {
    const stage = handle.current, to = stage && stepped(span, stage.lookedAt(), x.key);
    if (!stage || !to) return;
    x.preventDefault();
    x.stopPropagation();
    stage.moveOver(...to);
  };
  return (
    // The presses land on this box, never on a canvas: the page and its tools take a press on any canvas for one on
    // the map (`x.target instanceof HTMLCanvasElement`), before this box could stop it.
    <div
      role="application" aria-label="Minimap" tabIndex={0} title={TITLE}
      onPointerDown={onDown} onPointerMove={(x) => x.currentTarget.hasPointerCapture(x.pointerId) && go(x)} onClick={stop} onWheel={stop} onKeyDown={onKey}
      // A press does not take the focus from the map: the fly keys go on. Tab still comes here.
      onMouseDown={(x) => x.preventDefault()}
      className="pointer-events-auto absolute top-3 right-3 z-10 cursor-crosshair touch-none overflow-hidden rounded-sm bg-bg-0 shadow-xl ring-1 ring-line-strong select-none"
      style={{ width: MINIMAP_SIZE, height: MINIMAP_SIZE }}
    >
      <canvas ref={ground} aria-hidden className="pointer-events-none absolute inset-0 size-full text-line-strong" />
      {!terrain && <span className="pointer-events-none absolute inset-x-0 bottom-1 text-center text-2xs text-text-2">no ground picture</span>}
      <svg aria-hidden viewBox={`0 0 ${MINIMAP_SIZE} ${MINIMAP_SIZE}`} className="pointer-events-none absolute inset-0 size-full text-gold">
        <polygon ref={cone} fill="currentColor" fillOpacity={0.25} stroke="currentColor" strokeOpacity={0.6} strokeWidth={1} strokeLinejoin="round" />
        <line ref={way} stroke="currentColor" strokeWidth={1.5} strokeLinecap="round" />
        <circle ref={dot} r={MARK} fill="currentColor" stroke="#000" strokeOpacity={0.7} strokeWidth={1} />
      </svg>
    </div>
  );
}
