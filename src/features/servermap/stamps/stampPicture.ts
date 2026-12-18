// A stamp's picture: its rows seen from above, in the map's colours (drawShapes COLOURS), boxes as outlines and places as
// dots, north up. Drawn on a small canvas, kept with the stamp as a PNG.

import { COLOURS } from "../drawShapes";
import type { Kind } from "../shapes";
import type { Body, Rec } from "./stampRows";

/** The picture's side, in pixels. */
const SIDE = 96;
const PAD = 6;
const CLIENT = "#b9b3a6";

interface Mark { colour: string; box: [number, number, number, number] | null; at: [number, number] | null }

const n = (r: Rec, k: string) => Number(r[k]);

function markOf(r: Rec, colour: string): Mark | null {
  const box = (a: string, b: string, c: string, d: string): Mark["box"] => (Number.isFinite(n(r, a) + n(r, b) + n(r, c) + n(r, d)) ? [n(r, a), n(r, b), n(r, c), n(r, d)] : null);
  const b = box("x0", "z0", "x1", "z1") ?? box("minX", "minZ", "maxX", "maxZ");
  const at: Mark["at"] = Number.isFinite(n(r, "x") + n(r, "z")) ? [n(r, "x"), n(r, "z")] : null;
  return b || at ? { colour, box: b, at } : null;
}

/** What the picture draws: every row's box or place, in its colour. Pure. */
export function marksOf(body: Body): Mark[] {
  const server = body.server.flatMap((r) => [r.fields, ...(r.list === "respawn_areas" || r.list === "npcs" ? (r.nested?.rows ?? []) : [])].map((f) => markOf(f, COLOURS[r.list as Kind])));
  const client = body.client.map((r) => markOf(r.values, CLIENT));
  return [...client, ...server].filter((m): m is Mark => !!m);
}

/** The picture of `body` as a PNG data URL; null where the window cannot draw one. */
export function stampPicture(body: Body): string | null {
  const marks = marksOf(body);
  const xs = marks.flatMap((m) => (m.box ? [m.box[0], m.box[2]] : [m.at![0]])), zs = marks.flatMap((m) => (m.box ? [m.box[1], m.box[3]] : [m.at![1]]));
  if (!xs.length) return null;
  const low = [Math.min(...xs), Math.min(...zs)], size = Math.max(4, Math.max(...xs) - low[0]!, Math.max(...zs) - low[1]!);
  const scale = (SIDE - 2 * PAD) / size, px = (x: number) => PAD + (x - low[0]!) * scale, pz = (z: number) => SIDE - PAD - (z - low[1]!) * scale;
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = SIDE;
  const g = canvas.getContext("2d");
  if (!g) return null;
  g.fillStyle = "#14130f";
  g.fillRect(0, 0, SIDE, SIDE);
  g.lineWidth = 1.5;
  for (const m of marks) {
    g.strokeStyle = g.fillStyle = m.colour;
    if (m.box) g.strokeRect(px(m.box[0]), pz(m.box[3]), (m.box[2] - m.box[0]) * scale, (m.box[3] - m.box[1]) * scale);
    else if (m.at) g.fillRect(px(m.at[0]) - 2, pz(m.at[1]) - 2, 4, 4);
  }
  return canvas.toDataURL("image/png");
}
