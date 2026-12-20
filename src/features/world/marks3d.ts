// The marks of a map's places in client space, as the map inspector's 3D view draws them; the server map's page draws
// its client's places with them too.

import { rotatedCorners } from "../../components/WorldMap2D";
import type { TerrainLines, TerrainMarkers } from "../../components/TerrainViewport";
import { AREA_LAYERS, finite3, objectBox, objectPoint, type LayerDef, type MapSel, type TerrainData, type V3, type WorldDoc } from "./mapModel";

function hexColor(c: string): number {
  return parseInt(c.replace("#", ""), 16) || 0xffffff;
}

/** The 12 edges of a box rotated about its minimum corner in x/z (y from minimum to maximum). */
function pushBox(out: number[], min: V3, max: V3, angle: number) {
  if (![min.x, min.y, min.z, max.x, max.y, max.z].every(Number.isFinite)) return;
  const corners = rotatedCorners({ minX: min.x, minZ: min.z, maxX: max.x, maxZ: max.z, angle: Number.isFinite(angle) ? angle : 0 });
  for (let i = 0; i < 4; i++) {
    const [ax, az] = corners[i]!;
    const [bx, bz] = corners[(i + 1) % 4]!;
    out.push(ax, min.y, az, bx, min.y, bz, ax, max.y, az, bx, max.y, bz, ax, min.y, az, ax, max.y, az);
  }
}

/** An ambient sound's reach as a sphere: three rings, flat, along x and along z. */
function pushSphere(out: number[], c: V3, r: number) {
  if (!finite3(c) || !Number.isFinite(r)) return;
  const n = 48;
  for (let i = 0; i < n; i++) {
    const [a, b] = [(i / n) * Math.PI * 2, ((i + 1) / n) * Math.PI * 2];
    const [ca, sa, cb, sb] = [Math.cos(a) * r, Math.sin(a) * r, Math.cos(b) * r, Math.sin(b) * r];
    out.push(c.x + ca, c.y, c.z + sa, c.x + cb, c.y, c.z + sb);
    out.push(c.x + ca, c.y + sa, c.z, c.x + cb, c.y + sb, c.z);
    out.push(c.x, c.y + sa, c.z + ca, c.x, c.y + sb, c.z + cb);
  }
}

/** The layers' places as dots in client space, and the selected one (and a selected terrain point) in white. `skip`: a
 *  place left out of its layer's dots (one that is drawn apart while it is dragged). */
export function markersOf(doc: WorldDoc, shownLayers: readonly LayerDef[], selection: MapSel | null, terrain: TerrainData | null, skip: MapSel | null = null): TerrainMarkers[] {
  const out: TerrainMarkers[] = [];
  for (const l of shownLayers) {
    if (AREA_LAYERS.has(l.id)) continue;
    const pts: number[] = [], not = skip?.layer === l.id ? skip.row : -1;
    for (const row of l.rows) {
      if (row === not) continue;
      const p = objectPoint(doc, { layer: l.id, row });
      if (p && finite3(p)) pts.push(p.x, p.y, p.z);
    }
    if (pts.length) out.push({ positions: new Float32Array(pts), color: hexColor(l.color), size: Math.max(3, (l.pointSize ?? 3) + 1) });
  }
  if (selection) {
    const p = objectPoint(doc, selection);
    if (p && finite3(p)) out.push({ positions: new Float32Array([p.x, p.y, p.z]), color: 0xffffff, size: 11 });
    if (selection.layer === "terrain" && terrain) {
      const c = selection.row % terrain.side;
      const r = Math.floor(selection.row / terrain.side);
      const y = terrain.heights[selection.row];
      if (y !== undefined) out.push({ positions: new Float32Array([c * terrain.cell, y, r * terrain.cell]), color: 0xffffff, size: 9 });
    }
  }
  return out;
}

/** The areas' boxes and the sounds' spheres (heard within radius x 20) of the layers in client space, and the selected
 *  one's in white. `skip`: a place left out of its layer's (as `markersOf`). */
export function linesOf(doc: WorldDoc, shownLayers: readonly LayerDef[], selection: MapSel | null, skip: MapSel | null = null): TerrainLines[] {
  const out: TerrainLines[] = [];
  for (const l of shownLayers) {
    const segs: number[] = [], not = skip?.layer === l.id ? skip.row : -1;
    if (AREA_LAYERS.has(l.id)) {
      for (const row of l.rows) {
        const b = row === not ? null : objectBox(doc, { layer: l.id, row });
        if (b) pushBox(segs, b.minimum, b.maximum, b.angle);
      }
    } else if (l.id === "sounds") {
      for (const row of l.rows) {
        const s = row === not ? undefined : doc.sounds[row];
        if (s) pushSphere(segs, s.center, Math.abs(s.radius * 20));
      }
    }
    if (segs.length) out.push({ positions: new Float32Array(segs), color: hexColor(l.color) });
  }
  if (selection) {
    const segs: number[] = [];
    const b = objectBox(doc, selection);
    if (b) pushBox(segs, b.minimum, b.maximum, b.angle);
    if (selection.layer === "sounds") {
      const s = doc.sounds[selection.row];
      if (s) pushSphere(segs, s.center, Math.abs(s.radius * 20));
    }
    if (segs.length) out.push({ positions: new Float32Array(segs), color: 0xffffff });
  }
  return out;
}
