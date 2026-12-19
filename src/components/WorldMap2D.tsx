// A top-down 2D map of a world: a background image (heights or surface ids) and overlay layers (points, boxes,
// polygons, circles) in client x/z, with pan, zoom, keyboard control, a coordinate readout and click selection. With
// `onMove`, a press on the selected shape drags it instead of the view (a box, polygon or ring only by its edge, its
// corners or the handle at its middle: mapGrab.ts): its outline follows, and the step goes to `onMove` once the button is
// let go (a lost pointer drops it). With `onSize`, the gold dots at a selected box's corners (`grips`) and, for a ring
// that `grips` says is sized, its line size it: `onSize` hears the pointer's place while it is dragged and once it is let
// go (null: dropped, nothing kept); its middle still moves it.
//
// Orientation follows the client's minimap: client +x to the right, client +z up (WorldMapImagePoint,
// Image y = (size - z) / size).

import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { GRAB, grabsOutline, grabsRing, middleOf } from "./mapGrab";

export type MapShape =
  | { kind: "point"; x: number; z: number; label?: string }
  | { kind: "rect"; minX: number; minZ: number; maxX: number; maxZ: number; label?: string; angle?: number }
  | { kind: "poly"; points: [number, number][]; label?: string }
  | { kind: "circle"; x: number; z: number; r: number; label?: string };

export interface MapLayer {
  id: string;
  color: string;
  shapes: MapShape[];
  visible: boolean;
  /** Point size in screen pixels. */
  pointSize?: number;
  /** false: drawn but never hit by a click or the hover (a marker that must not hide the objects under it). */
  pickable?: boolean;
}

export interface MapBounds {
  minX: number;
  minZ: number;
  maxX: number;
  maxZ: number;
}

export interface MapImage {
  width: number;
  height: number;
  /** Row 0 is the image's top (client max z). */
  rgba: Uint8ClampedArray;
}

export interface MapSelection {
  layer: string;
  index: number;
}

export interface MapHover {
  x: number;
  z: number;
  /** The shape under the pointer, as a click would select it. */
  hit: MapSelection | null;
}

/** Rotates (x, z) about the box minimum by `angle` radians the way the client rotates named boxes and music zones
 * (x' = x cos + z sin + min.x, z' = z cos - x sin + min.z). */
export function rotatedCorners(s: { minX: number; minZ: number; maxX: number; maxZ: number; angle?: number }): [number, number][] {
  const w = s.maxX - s.minX;
  const d = s.maxZ - s.minZ;
  const a = s.angle ?? 0;
  const c = Math.cos(a);
  const n = Math.sin(a);
  const local: [number, number][] = [
    [0, 0],
    [w, 0],
    [w, d],
    [0, d],
  ];
  return local.map(([x, z]) => [x * c + z * n + s.minX, z * c - x * n + s.minZ]);
}

function polyArea(pts: [number, number][]): number {
  let a = 0;
  for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) a += (pts[j]![0] + pts[i]![0]) * (pts[j]![1] - pts[i]![1]);
  return Math.abs(a / 2);
}

function inside(pts: [number, number][], x: number, z: number): boolean {
  let hit = false;
  for (let a = 0, b = pts.length - 1; a < pts.length; b = a++) {
    const [ax, az] = pts[a]!;
    const [bx, bz] = pts[b]!;
    if (az > z !== bz > z && x < ((bx - ax) * (z - az)) / (bz - az) + ax) hit = !hit;
  }
  return hit;
}

/** `s` moved by (dx, dz). */
function shiftedShape(s: MapShape, dx: number, dz: number): MapShape {
  if (s.kind === "rect") return { ...s, minX: s.minX + dx, maxX: s.maxX + dx, minZ: s.minZ + dz, maxZ: s.maxZ + dz };
  if (s.kind === "poly") return { ...s, points: s.points.map(([x, z]) => [x + dx, z + dz] as [number, number]) };
  return { ...s, x: s.x + dx, z: s.z + dz };
}

interface View {
  /** World units per screen pixel. */
  scale: number;
  cx: number;
  cz: number;
}

export const WorldMap2D = memo(function WorldMap2D({
  bounds,
  image,
  imageBounds,
  layers,
  selected,
  onSelect,
  onHover,
  onMove,
  onKey,
  grips,
  onSize,
  grid,
  fitKey,
  label = "Map",
}: {
  bounds: MapBounds;
  image?: MapImage | null;
  /** The area the image covers (default: `bounds`). */
  imageBounds?: MapBounds | null;
  layers: MapLayer[];
  selected?: MapSelection | null;
  onSelect?: (s: MapSelection | null, at: { x: number; z: number; shift: boolean }) => void;
  onHover?: (h: MapHover | null) => void;
  /** The selected shape dragged by (dx, dz) world units; `snap`: Ctrl was held. Without it a press always pans. */
  onMove?: (dx: number, dz: number, snap: boolean) => void;
  /** A key, before the view's own: true when it was taken. */
  onKey?: (e: React.KeyboardEvent<HTMLDivElement>) => boolean;
  /** The selected shape's size handles: its corners (x, z) and whether its ring's line sizes it. */
  grips?: { corners: [number, number][]; ring: boolean } | null;
  /** A size handle (a corner's index in `grips`, or the ring) dragged to (x, z); `done` once let go, `to` null when dropped. */
  onSize?: (grip: number | "ring", to: { x: number; z: number } | null, done: boolean) => void;
  /** Grid spacing in world units (0 or absent: none). */
  grid?: number;
  /** The view is fitted to `bounds` when this changes (and on first layout); otherwise pan and zoom are kept. */
  fitKey?: string;
  /** Centres the view on (x, z) once per key, zooming in to at most `scale` world units per pixel. */
  label?: string;
}) {
  const host = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [view, setView] = useState<View | null>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  const drag = useRef<{ x: number; y: number; cx: number; cz: number; moved: boolean; shape?: boolean; size?: number | "ring" } | null>(null);
  const [dragging, setDragging] = useState(false);
  const movable = !!onMove;
  // The selected shape's step while it is dragged.
  const [shift, setShift] = useState<{ dx: number; dz: number } | null>(null);

  const fit = useCallback(() => {
    if (size.w === 0 || size.h === 0) return;
    const w = Math.max(bounds.maxX - bounds.minX, 1);
    const d = Math.max(bounds.maxZ - bounds.minZ, 1);
    setView({ scale: Math.max(w / size.w, d / size.h) * 1.04, cx: (bounds.minX + bounds.maxX) / 2, cz: (bounds.minZ + bounds.maxZ) / 2 });
  }, [bounds.minX, bounds.minZ, bounds.maxX, bounds.maxZ, size.w, size.h]);

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    setSize({ w: el.clientWidth, h: el.clientHeight });
    return () => ro.disconnect();
  }, []);

  // Fit on first layout and when the fit key (or, without one, the bounds) changes; a resize keeps the view.
  const fitted = useRef<string | null>(null);
  const boundsKey = `${bounds.minX},${bounds.minZ},${bounds.maxX},${bounds.maxZ}`;
  useEffect(() => {
    if (size.w === 0 || size.h === 0) return;
    const key = fitKey ?? boundsKey;
    if (fitted.current === key) return;
    fitted.current = key;
    fit();
  }, [size.w, size.h, fitKey, boundsKey, fit]);

  const bitmap = useMemo(() => {
    if (!image || image.width === 0 || image.height === 0) return null;
    const c = document.createElement("canvas");
    c.width = image.width;
    c.height = image.height;
    const g = c.getContext("2d");
    if (!g) return null;
    g.putImageData(new ImageData(image.rgba as Uint8ClampedArray<ArrayBuffer>, image.width, image.height), 0, 0);
    return c;
  }, [image]);

  const toScreen = useCallback(
    (x: number, z: number): [number, number] => {
      if (!view) return [0, 0];
      return [(x - view.cx) / view.scale + size.w / 2, -(z - view.cz) / view.scale + size.h / 2];
    },
    [view, size],
  );
  const toWorld = useCallback(
    (sx: number, sy: number): [number, number] => {
      if (!view) return [0, 0];
      return [(sx - size.w / 2) * view.scale + view.cx, -(sy - size.h / 2) * view.scale + view.cz];
    },
    [view, size],
  );

  // Canvas backing size.
  useEffect(() => {
    const cv = canvas.current;
    if (!cv || size.w === 0) return;
    const dpr = window.devicePixelRatio || 1;
    cv.width = Math.round(size.w * dpr);
    cv.height = Math.round(size.h * dpr);
    cv.style.width = `${size.w}px`;
    cv.style.height = `${size.h}px`;
  }, [size]);

  // Draw, coalesced to one frame.
  useEffect(() => {
    const cv = canvas.current;
    if (!cv || !view || size.w === 0) return;
    const frame = requestAnimationFrame(() => {
      const g = cv.getContext("2d");
      if (!g) return;
      const dpr = window.devicePixelRatio || 1;
      g.setTransform(dpr, 0, 0, dpr, 0, 0);
      g.fillStyle = "#0c0c0f";
      g.fillRect(0, 0, size.w, size.h);
      const ib = imageBounds ?? bounds;
      if (bitmap) {
        const [ix0, iy0] = toScreen(ib.minX, ib.maxZ);
        const [ix1, iy1] = toScreen(ib.maxX, ib.minZ);
        g.imageSmoothingEnabled = (ib.maxX - ib.minX) / bitmap.width > view.scale;
        g.drawImage(bitmap, ix0, iy0, ix1 - ix0, iy1 - iy0);
      }
      const [x0, y0] = toScreen(bounds.minX, bounds.maxZ);
      const [x1, y1] = toScreen(bounds.maxX, bounds.minZ);
      // The visible world rectangle, for culling.
      const [vx0, vz1] = toWorld(-20, -20);
      const [vx1, vz0] = toWorld(size.w + 20, size.h + 20);
      if (grid && grid > 0 && grid / view.scale >= 12) {
        g.strokeStyle = "rgba(255,255,255,0.07)";
        g.lineWidth = 1;
        g.beginPath();
        for (let x = Math.ceil(bounds.minX / grid) * grid; x <= bounds.maxX; x += grid) {
          const [sx] = toScreen(x, 0);
          g.moveTo(Math.round(sx) + 0.5, y0);
          g.lineTo(Math.round(sx) + 0.5, y1);
        }
        for (let z = Math.ceil(bounds.minZ / grid) * grid; z <= bounds.maxZ; z += grid) {
          const [, sy] = toScreen(0, z);
          g.moveTo(x0, Math.round(sy) + 0.5);
          g.lineTo(x1, Math.round(sy) + 0.5);
        }
        g.stroke();
      }
      g.strokeStyle = "#3a3a42";
      g.lineWidth = 1;
      g.strokeRect(x0, y0, x1 - x0, y1 - y0);
      g.font = "12px 'IBM Plex Sans', system-ui, sans-serif";
      const labels: [string, number, number][] = [];
      for (const layer of layers) {
        if (!layer.visible) continue;
        const points = new Path2D();
        const areas = new Path2D();
        const rings = new Path2D();
        let anyPoint = false;
        let anyArea = false;
        let anyRing = false;
        const r = layer.pointSize ?? 3;
        let onScreen = 0;
        const areaLabels: [string, number, number][] = [];
        for (const s of layer.shapes) {
          switch (s.kind) {
            case "point": {
              if (s.x < vx0 || s.x > vx1 || s.z < vz0 || s.z > vz1) break;
              const [px, py] = toScreen(s.x, s.z);
              points.rect(px - r / 2, py - r / 2, r, r);
              anyPoint = true;
              break;
            }
            case "rect": {
              const pts = rotatedCorners(s);
              if (pts.every(([x]) => x < vx0) || pts.every(([x]) => x > vx1) || pts.every(([, z]) => z < vz0) || pts.every(([, z]) => z > vz1)) break;
              pts.forEach(([x, z], k) => {
                const [px, py] = toScreen(x, z);
                if (k === 0) areas.moveTo(px, py);
                else areas.lineTo(px, py);
              });
              areas.closePath();
              anyArea = true;
              onScreen++;
              if (s.label) {
                const [lx, ly] = toScreen(pts[3]![0], pts[3]![1]);
                areaLabels.push([s.label, lx, ly]);
              }
              break;
            }
            case "poly": {
              if (s.points.length < 2) break;
              s.points.forEach(([x, z], k) => {
                const [px, py] = toScreen(x, z);
                if (k === 0) areas.moveTo(px, py);
                else areas.lineTo(px, py);
              });
              areas.closePath();
              anyArea = true;
              onScreen++;
              if (s.label) {
                const [lx, ly] = toScreen(s.points[0]![0], s.points[0]![1]);
                areaLabels.push([s.label, lx, ly]);
              }
              break;
            }
            case "circle": {
              if (s.x + s.r < vx0 || s.x - s.r > vx1 || s.z + s.r < vz0 || s.z - s.r > vz1) break;
              const [px, py] = toScreen(s.x, s.z);
              const rr = Math.max(s.r / view.scale, 1.5);
              rings.moveTo(px + rr, py);
              rings.arc(px, py, rr, 0, Math.PI * 2);
              points.rect(px - 1.5, py - 1.5, 3, 3);
              anyRing = true;
              anyPoint = true;
              break;
            }
          }
        }
        g.fillStyle = layer.color;
        g.strokeStyle = layer.color;
        g.lineWidth = 1;
        if (anyArea) {
          g.globalAlpha = 0.12;
          g.fill(areas);
          g.globalAlpha = 0.9;
          g.stroke(areas);
          g.globalAlpha = 1;
        }
        if (anyRing) {
          g.globalAlpha = 0.45;
          g.stroke(rings);
          g.globalAlpha = 1;
        }
        if (anyPoint) g.fill(points);
        // Area labels once zoomed in enough to read them.
        if (onScreen <= 300 && view.scale < 2.5) labels.push(...areaLabels);
      }
      g.fillStyle = "rgba(233,228,216,0.85)";
      for (const [t, lx, ly] of labels) g.fillText(t, lx + 3, ly - 3);
      // The selection on top, with its label.
      if (selected) {
        const layer = layers.find((l) => l.id === selected.layer && l.visible);
        const was = layer?.shapes[selected.index], s = was && shift ? shiftedShape(was, shift.dx, shift.dz) : was;
        if (layer && s) {
          g.strokeStyle = "#ffffff";
          g.fillStyle = "#ffffff";
          g.lineWidth = 2;
          let lx = 0;
          let ly = 0;
          if (s.kind === "point") {
            const [px, py] = toScreen(s.x, s.z);
            const r = (layer.pointSize ?? 3) + 8;
            g.strokeRect(px - r / 2, py - r / 2, r, r);
            [lx, ly] = [px + r / 2, py - r / 2];
          } else if (s.kind === "circle") {
            const [px, py] = toScreen(s.x, s.z);
            g.beginPath();
            g.arc(px, py, Math.max(s.r / view.scale, 4), 0, Math.PI * 2);
            g.stroke();
            if (movable) g.fillRect(px - GRAB / 2, py - GRAB / 2, GRAB, GRAB);
            [lx, ly] = [px, py];
          } else {
            const pts = (s.kind === "rect" ? rotatedCorners(s) : s.points).map(([x, z]) => toScreen(x, z));
            g.beginPath();
            pts.forEach(([px, py], k) => (k === 0 ? g.moveTo(px, py) : g.lineTo(px, py)));
            g.closePath();
            g.globalAlpha = 0.18;
            g.fill();
            g.globalAlpha = 1;
            g.stroke();
            // The handle it is dragged by, besides its edge and corners.
            const [mx, my] = middleOf(pts);
            if (movable) g.fillRect(mx - GRAB / 2, my - GRAB / 2, GRAB, GRAB);
            [lx, ly] = pts[pts.length - 1] ?? [0, 0];
          }
          // The size handles, in the studio's gold.
          if (onSize && grips?.corners.length) {
            g.fillStyle = "#d8b45a";
            for (const [x, z] of grips.corners) {
              const [px, py] = toScreen(x, z);
              g.fillRect(px - GRAB / 2, py - GRAB / 2, GRAB, GRAB);
            }
            g.fillStyle = "#ffffff";
          }
          if (s.label) {
            g.font = "600 12px 'IBM Plex Sans', system-ui, sans-serif";
            const w = g.measureText(s.label).width;
            g.fillStyle = "rgba(9,9,11,0.85)";
            g.fillRect(lx + 2, ly - 17, w + 8, 16);
            g.fillStyle = "#ffffff";
            g.fillText(s.label, lx + 6, ly - 5);
          }
        }
      }
    });
    return () => cancelAnimationFrame(frame);
  }, [view, size, layers, selected, shift, bounds, imageBounds, bitmap, grid, toScreen, toWorld, movable, grips, onSize]);

  /** The shape under a screen point: points first (top layer first), then areas, smallest first. */
  const hit = useCallback(
    (sx: number, sy: number): MapSelection | null => {
      if (!view) return null;
      for (let li = layers.length - 1; li >= 0; li--) {
        const layer = layers[li]!;
        if (!layer.visible || layer.pickable === false) continue;
        const tol = Math.max(6, (layer.pointSize ?? 3) / 2 + 3);
        let best = -1;
        let bestD = Infinity;
        layer.shapes.forEach((s, i) => {
          if (s.kind !== "point" && s.kind !== "circle") return;
          const [px, py] = toScreen(s.x, s.z);
          const d = Math.hypot(px - sx, py - sy);
          if (d <= tol && d < bestD) {
            best = i;
            bestD = d;
          }
        });
        if (best >= 0) return { layer: layer.id, index: best };
      }
      const [wx, wz] = toWorld(sx, sy);
      let found: MapSelection | null = null;
      let area = Infinity;
      for (const layer of layers) {
        if (!layer.visible || layer.pickable === false) continue;
        layer.shapes.forEach((s, i) => {
          let a = Infinity;
          if (s.kind === "circle") {
            if (Math.hypot(s.x - wx, s.z - wz) <= s.r) a = Math.PI * s.r * s.r;
          } else if (s.kind === "rect" || s.kind === "poly") {
            const pts = s.kind === "rect" ? rotatedCorners(s) : s.points;
            if (inside(pts, wx, wz)) a = polyArea(pts);
          }
          if (a < area) {
            area = a;
            found = { layer: layer.id, index: i };
          }
        });
      }
      return found;
    },
    [layers, view, toScreen, toWorld],
  );

  /** Whether a press at the screen point holds the selected shape (a press there drags it): a point near it; a box,
   *  polygon or ring only by its edge, corners or middle handle, so a large one does not stand in the way. */
  const onSelected = (sx: number, sy: number): boolean => {
    const layer = selected && layers.find((l) => l.id === selected.layer && l.visible), s = layer && selected && layer.shapes[selected.index];
    if (!view || !layer || !s) return false;
    if (s.kind === "point" || s.kind === "circle") {
      const [px, py] = toScreen(s.x, s.z), near = Math.max(6, (layer.pointSize ?? 3) / 2 + 3);
      return s.kind === "point" ? Math.hypot(px - sx, py - sy) <= near : grabsRing(px, py, Math.max(s.r / view.scale, 4), sx, sy);
    }
    return grabsOutline((s.kind === "rect" ? rotatedCorners(s) : s.points).map(([x, z]) => toScreen(x, z)), sx, sy);
  };

  /** The size handle under a screen point: a corner's dot, or the selected ring's line (not its middle, which moves it). */
  const gripAt = (sx: number, sy: number): number | "ring" | null => {
    if (!view || !onSize || !grips) return null;
    const corner = grips.corners.findIndex(([x, z]) => {
      const [px, py] = toScreen(x, z);
      return Math.hypot(px - sx, py - sy) <= GRAB;
    });
    if (corner >= 0) return corner;
    const layer = grips.ring && selected && layers.find((l) => l.id === selected.layer && l.visible), s = layer && selected && layer.shapes[selected.index];
    if (!s || s.kind !== "circle") return null;
    const [px, py] = toScreen(s.x, s.z), d = Math.hypot(px - sx, py - sy);
    return d > GRAB && Math.abs(d - Math.max(s.r / view.scale, 4)) <= GRAB ? "ring" : null;
  };
  const dropSize = () => {
    const d = drag.current;
    if (d?.size !== undefined) onSize?.(d.size, null, true);
  };

  const pending = useRef<{ x: number; y: number } | null>(null);
  const hoverFrame = useRef(0);
  useEffect(() => () => cancelAnimationFrame(hoverFrame.current), []);
  const hoverAt = (x: number, y: number) => {
    pending.current = { x, y };
    if (hoverFrame.current || !onHover) return;
    hoverFrame.current = requestAnimationFrame(() => {
      hoverFrame.current = 0;
      const p = pending.current;
      if (!p || !onHover) return;
      const [wx, wz] = toWorld(p.x, p.y);
      onHover({ x: wx, z: wz, hit: drag.current?.moved ? null : hit(p.x, p.y) });
    });
  };

  const zoomBy = (k: number, sx = size.w / 2, sy = size.h / 2) => {
    if (!view) return;
    const [wx, wz] = toWorld(sx, sy);
    const scale = Math.min(Math.max(view.scale * k, 0.005), 1000);
    // Keep the point under the pointer still.
    setView({ scale, cx: wx - (wx - view.cx) * (scale / view.scale), cz: wz - (wz - view.cz) * (scale / view.scale) });
  };

  return (
    <div
      ref={host}
      tabIndex={0}
      role="application"
      aria-label={`${label}: drag to pan${onMove ? ", drag the selected place, or a box by its edge or middle, to move it" : ""}, wheel or + and - to zoom, arrow keys to move, 0 to fit, Escape to clear the selection`}
      className={`relative h-full min-h-0 w-full overflow-hidden select-none focus-visible:outline-1 focus-visible:outline-gold ${dragging ? "cursor-grabbing" : "cursor-crosshair"}`}
      onWheel={(e) => {
        const r = (e.currentTarget as HTMLDivElement).getBoundingClientRect();
        zoomBy(Math.exp(e.deltaY * 0.0015), e.clientX - r.left, e.clientY - r.top);
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape" && (drag.current?.shape || drag.current?.size !== undefined)) {
          // Escape drops a drag of the shape or of a size handle: nothing is written.
          e.preventDefault();
          dropSize();
          drag.current = null;
          setDragging(false);
          return setShift(null);
        }
        if (!view || onKey?.(e)) return;
        const step = Math.min(size.w, size.h) * 0.15 * view.scale;
        const moves: Record<string, [number, number]> = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, step], ArrowDown: [0, -step] };
        const m = moves[e.key];
        if (m) {
          e.preventDefault();
          setView({ ...view, cx: view.cx + m[0], cz: view.cz + m[1] });
        } else if (e.key === "+" || e.key === "=") {
          e.preventDefault();
          zoomBy(1 / 1.25);
        } else if (e.key === "-" || e.key === "_") {
          e.preventDefault();
          zoomBy(1.25);
        } else if (e.key === "0" || e.key === "Home") {
          e.preventDefault();
          fit();
        } else if (e.key === "Escape" && selected) {
          e.preventDefault();
          onSelect?.(null, { x: view.cx, z: view.cz, shift: false });
        }
      }}
      onPointerDown={(e) => {
        if (!view || e.button !== 0) return;
        (e.currentTarget as HTMLDivElement).setPointerCapture(e.pointerId);
        const r = (e.currentTarget as HTMLDivElement).getBoundingClientRect();
        const grip = gripAt(e.clientX - r.left, e.clientY - r.top);
        drag.current = { x: e.clientX, y: e.clientY, cx: view.cx, cz: view.cz, moved: false, ...(grip !== null ? { size: grip } : { shape: !!onMove && onSelected(e.clientX - r.left, e.clientY - r.top) }) };
      }}
      onPointerMove={(e) => {
        const r = (e.currentTarget as HTMLDivElement).getBoundingClientRect();
        const d = drag.current;
        if (d && view) {
          const dx = e.clientX - d.x;
          const dy = e.clientY - d.y;
          if (!d.moved && Math.abs(dx) + Math.abs(dy) > 3) {
            d.moved = true;
            setDragging(true);
          }
          if (d.moved && d.size !== undefined) {
            const [x, z] = toWorld(e.clientX - r.left, e.clientY - r.top);
            onSize?.(d.size, { x, z }, false);
          } else if (d.moved && d.shape) setShift({ dx: dx * view.scale, dz: -dy * view.scale });
          else if (d.moved) setView({ ...view, cx: d.cx - dx * view.scale, cz: d.cz + dy * view.scale });
        }
        hoverAt(e.clientX - r.left, e.clientY - r.top);
      }}
      onPointerUp={(e) => {
        const d = drag.current;
        drag.current = null;
        setDragging(false);
        setShift(null);
        if (d?.size !== undefined) {
          const r = (e.currentTarget as HTMLDivElement).getBoundingClientRect(), [x, z] = toWorld(e.clientX - r.left, e.clientY - r.top);
          return onSize?.(d.size, d.moved ? { x, z } : null, true);
        }
        if (d?.moved && d.shape && view) onMove?.((e.clientX - d.x) * view.scale, -(e.clientY - d.y) * view.scale, e.ctrlKey || e.metaKey);
        if (d && !d.moved && onSelect) {
          const r = (e.currentTarget as HTMLDivElement).getBoundingClientRect();
          const [x, z] = toWorld(e.clientX - r.left, e.clientY - r.top);
          onSelect(hit(e.clientX - r.left, e.clientY - r.top), { x, z, shift: e.shiftKey });
        }
      }}
      onLostPointerCapture={() => {
        // Ended by the button (pointerup ran first) or lost: a drag of the shape or a size handle writes nothing then.
        dropSize();
        drag.current = null;
        setDragging(false);
        setShift(null);
      }}
      onPointerLeave={() => {
        pending.current = null;
        onHover?.(null);
      }}
      onDoubleClick={fit}
    >
      <canvas ref={canvas} className="block" />
    </div>
  );
});
