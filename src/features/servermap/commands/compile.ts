// A command made into what the map's tools would write, through their own rules (serverRows.ts, clientRows.ts, the
// terrain brush, the walls brush, the atmosphere's edits, the stamps' rows), against the map as it is now: the server's
// parts and the client's edit of one undo step each, a walls stroke or a note; and the marks that draw its result as a
// pending change. Nothing here writes: the terrain brush runs on copies of the ground. A command the tools would refuse is
// refused with their words, and cannot be approved. Pure.

import type { ServerMapView, Step } from "../../../lib/api.ts";
import type { MapDraft, MapOp } from "../../../lib/legacy/mapEditApi.ts";
import type { GroundOp, GroundSpot } from "../../../lib/legacy/groundApi.ts";
import type { Stamp } from "../../../lib/legacy/stampsApi.ts";
import { objectBox, objectFileRow, type MapSel, type WorldDoc } from "../../world/mapModel.ts";
import { movedList, moveInTurn, OTHER_READING } from "../../legacy/move3d.ts";
import { layersOf, resized, type Floor, type Kind } from "../shapes.ts";
import { npcTurned } from "../steps.ts";
import { CELL } from "../place.ts";
import { clientPick, npcHalves, serverPick, spotOf, unpaired, withHalves, type Picked, type Spot } from "../tools/picked.ts";
import { copiedRows, countOf, movedRows, newArea, removedRows, type RowsEdit, type Seen } from "../tools/serverRows.ts";
import { BOX_LISTS, copiedMany, movedMany, removedMany, resizedBox, unmoved } from "../tools/clientRows.ts";
import { dab, joined, paintDab, paintOp, strokeOp, type Box as GroundBox, type Field } from "../terrain/brush.ts";
import { randomOf, scatter } from "../terrain/scatter.ts";
import { brushLine, cellAt, strokeOf, type Cell } from "../walls/cells.ts";
import { fogWhy, setOp } from "../atmosphere/atmosphere.ts";
import { boxAdded } from "../library/added.ts";
import { anchorOf, clientEdits, landed, landedServer, serverParts, unpairedStamp } from "../stamps/stampRows.ts";
import { clientCounts } from "../stamps/clientValues.ts";
import type { Box, Command, Thing } from "./registry.ts";
import { shown } from "../../../lib/keyBindings.ts";

/** The map as the tools see it now. `doc`: the client's map with the tab's edits; `file`: as read; `revision`: the
 *  table's that `view` shows; `found`: whether a server row has a value at a path, null while that is looked up. */
export interface Ctx {
  view: ServerMapView;
  revision: number;
  found: (list: string, row: number, path: readonly Step[]) => boolean | null;
  floor: Floor;
  doc: WorldDoc | null;
  file: WorldDoc | null;
  read: string;
  draft: MapDraft;
  terrain: Field | null;
  walls: Uint8Array | null;
  stamps: Stamp[];
}

export type Effect =
  | { kind: "rows"; parts: RowsEdit[]; next: ((d: MapDraft) => MapDraft) | null; seen: Seen }
  | { kind: "walls"; wall: number[]; open: number[] }
  | { kind: "note"; x: number; z: number; text: string };
/** What is drawn of a command's result, in the game's x and z: lines along the ground and rings on it. */
export interface Marks { lines: [number, number][][]; rings: { x: number; z: number; r: number }[] }
export type Compiled = { ok: true; effect: Effect; marks: Marks; about: string } | { ok: false; why: string; marks: Marks };

const KINDS: readonly Kind[] = ["monster_areas", "npcs", "portals", "respawn_areas", "ladders", "named_areas"];
const NO_MARKS: Marks = { lines: [], rings: [] };
/** The most places of a rule drawn as rings. */
const MOST_RINGS = 300;

const refused = (why: string, marks = NO_MARKS): Compiled => ({ ok: false, why, marks });
const words = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
const ground = (c: Ctx, x: number, z: number) => c.floor.floor(x, z, Infinity) ?? 0;
const boxLine = (b: Box): [number, number][] => [[b.x0, b.z0], [b.x1, b.z0], [b.x1, b.z1], [b.x0, b.z1], [b.x0, b.z0]];
const withOps = (read: string, ops: MapOp[]) => (d: MapDraft): MapDraft => {
  if (d.base && d.base !== read) throw new Error(OTHER_READING);
  return { ...d, base: d.base ?? read, ops: [...d.ops, ...ops] };
};

/** The client's edit tried on the tab's edits as they are: why it is refused, else null. */
function clientWhy(c: Ctx, next: ((d: MapDraft) => MapDraft) | null): string | null {
  if (!next) return null;
  try {
    next(c.draft);
    return null;
  } catch (e) {
    return e instanceof Error ? e.message : String(e);
  }
}

/** A command's things as the tools' picks, each found on the map: or why one is not. */
function picksOf(c: Ctx, things: readonly Thing[]): { picks: Picked[]; spots: Spot[] } | string {
  const layers = layersOf(c.view, new Set(KINDS)), picks: Picked[] = [], spots: Spot[] = [];
  for (const t of things) {
    if (t.half === "server" && !KINDS.includes(t.list as Kind)) return `"${t.list}" is not a list of the server's map: ${KINDS.join(", ")}`;
    if (t.half === "client" && !c.doc) return "The client's map of this server map is not open";
    const p = t.half === "server" ? serverPick(t.list as Kind, t.row) : clientPick({ layer: t.list, row: t.row });
    const at = spotOf(p, layers, c.doc);
    if (!at) return `${t.half} ${t.list} ${t.row} is not on the map`;
    picks.push(p);
    spots.push(at);
  }
  return { picks, spots };
}
const serverOf = (picks: readonly Picked[]) => picks.flatMap((p) => (p.half === "server" ? [{ list: p.list, row: p.row }] : []));
const clientOf = (picks: readonly Picked[]): MapSel[] => picks.flatMap((p) => (p.half === "client" ? [{ layer: p.layer, row: p.row }] : []));
const ringsAt = (spots: readonly Spot[], dx = 0, dz = 0) => spots.map((s) => ({ x: s.x + dx, z: s.z + dz, r: 1.5 }));

/** Both halves of a gesture as one effect, the client's tried first. */
function rows(c: Ctx, parts: RowsEdit[] | string, next: ((d: MapDraft) => MapDraft) | null, marks: Marks, about: string): Compiled {
  if (typeof parts === "string") return refused(parts, marks);
  const why = clientWhy(c, next);
  if (why) return refused(why, marks);
  if (!parts.length && (!next || next(c.draft).ops.length === c.draft.ops.length)) return refused("It changes nothing", marks);
  return { ok: true, effect: { kind: "rows", parts, next, seen: { revision: c.revision, read: c.read } }, marks, about };
}

// ---- rows of both halves ----

function move(c: Ctx, things: Thing[], dx: number, dz: number, copy: boolean): Compiled {
  const got = picksOf(c, things);
  if (typeof got === "string") return refused(got);
  const all = copy && c.doc ? withHalves(got.picks, c.view, c.doc) : got.picks;
  const marks: Marks = { lines: got.spots.map((s) => [[s.x, s.z], [s.x + dx, s.z + dz]]), rings: ringsAt(got.spots, dx, dz) };
  const sels = clientOf(all);
  if (sels.length && !c.file) return refused("The client's map of this server map is not open", marks);
  if (!copy) {
    const stuck = sels.map((s) => unmoved(s.layer)).find((w) => w);
    if (stuck) return refused(stuck, marks);
    const next = sels.length ? movedMany(c.file!, c.read, sels, { x: dx, y: 0, z: dz }) : null;
    return rows(c, movedRows(c.view, serverOf(all), dx, dz, c.floor), next, marks, `${words(all.length, "thing")} moved`);
  }
  const why = c.doc && unpaired(all, c.view, c.doc);
  if (why) return refused(why, marks);
  const next = sels.length && c.doc ? copiedMany(c.file!, c.read, c.doc, sels, { x: dx, y: 0, z: dz }, c.floor.floor) : null;
  return rows(c, copiedRows(c.view, serverOf(all), dx, dz, c.floor), next, marks, `${words(all.length, "thing")} added`);
}

function turn(c: Ctx, things: Thing[], degrees: number): Compiled {
  const got = picksOf(c, things);
  if (typeof got === "string") return refused(got);
  const [p] = got.picks, rad = (degrees * Math.PI) / 180, marks: Marks = { lines: [], rings: ringsAt(got.spots) };
  if (!p) return refused("Name one thing to turn");
  if (p.half === "server") {
    const angle = p.list === "npcs" ? c.view.npcs[p.row]?.angle : undefined;
    if (angle === undefined || angle === null || !Number.isFinite(angle)) return refused("Only an NPC of the server's map turns, and its angle must be a number", marks);
    // shortcut: the server's angle turns as the Turn ring's does (useGizmo); not checked against the game's facing.
    const part: RowsEdit = { kind: "set", row: ["npcs", p.row], edits: [{ path: ["points", 0, "angle"], text: String(Math.fround(npcTurned(angle, rad, false))) }] };
    return rows(c, [part], null, marks, `NPC ${p.row} turned`);
  }
  if (!movedList(p.layer)?.turns) return refused("Only placements, effects and the mani of the client's map turn", marks);
  return rows(c, [], moveInTurn(c.file!, c.read, p, { dx: 0, dy: 0, dz: 0, turn: rad }), marks, `${p.layer} ${p.row} turned`);
}

function resize(c: Ctx, things: Thing[], box: Box): Compiled {
  const got = picksOf(c, things);
  if (typeof got === "string") return refused(got);
  const [p] = got.picks, marks: Marks = { lines: [boxLine(box)], rings: [] };
  if (!p) return refused("Name one area or box to resize");
  if (p.half === "server") {
    if (p.list !== "monster_areas" && p.list !== "respawn_areas" && p.list !== "named_areas") return refused("Only areas of the server's map are resized", marks);
    const low = resized(c.view, p, 0, box.x0, box.z0), high = resized(c.view, p, 2, box.x1, box.z1);
    const edits = [...(low?.edits ?? []), ...(high?.edits ?? []).filter((e) => !(low?.edits ?? []).some((l) => l.path.join() === e.path.join()))];
    return rows(c, edits.length ? [{ kind: "set", row: [p.list, p.row], edits }] : [], null, marks, `${p.list.replace("_", " ")} ${p.row} resized`);
  }
  const was = BOX_LISTS[p.layer] && c.doc ? objectBox(c.doc, p) : null;
  if (!was) return refused("Only portals, sound zones, music zones and named boxes of the client's map are resized", marks);
  if (was.angle) return refused(`A turned box is resized by hand on the map, with Size (${shown("size")})`, marks);
  const op = resizedBox(p.layer, p.row, was, { x: box.x0, z: box.z0 }, { x: box.x1, z: box.z1 });
  return rows(c, [], op && withOps(c.read, [op]), marks, `${p.layer} ${p.row} resized`);
}

function remove(c: Ctx, things: Thing[]): Compiled {
  const got = picksOf(c, things);
  if (typeof got === "string") return refused(got);
  const all = c.doc ? withHalves(got.picks, c.view, c.doc) : got.picks, marks: Marks = { lines: got.spots.flatMap((s) => [[[s.x - 2, s.z - 2], [s.x + 2, s.z + 2]], [[s.x - 2, s.z + 2], [s.x + 2, s.z - 2]]] as [number, number][][]), rings: [] };
  let next: ((d: MapDraft) => MapDraft) | null = null;
  try {
    next = clientOf(all).length && c.doc ? removedMany(c.doc, c.read, clientOf(all), npcHalves(all, c.view, c.doc)) : null;
  } catch (e) {
    return refused(e instanceof Error ? e.message : String(e), marks);
  }
  return rows(c, removedRows(c.view, serverOf(all)), next, marks, `${words(all.length, "thing")} deleted`);
}

function addArea(c: Ctx, list: "monster_areas" | "respawn_areas", box: Box, like: number | undefined): Compiled {
  const marks: Marks = { lines: [boxLine(box)], rings: [] }, last = countOf(c.view, list) - 1;
  if (box.x1 > c.view.size || box.z1 > c.view.size) return refused(`The box must lie on the map: 0 to ${c.view.size}`, marks);
  if (like !== undefined && like > last) return refused(`The ${list.replace("_", " ")} have no row ${like}`, marks);
  const r = (v: number) => Math.round(v), b = { x0: r(box.x0), z0: r(box.z0), x1: r(box.x1), z1: r(box.z1) };
  const part = newArea(c.view, list, b, like ?? (list === "respawn_areas" && last >= 0 ? last : null), c.floor);
  return rows(c, typeof part === "string" ? part : [part], null, marks, `A new ${list === "monster_areas" ? "monster" : "respawn"} area added`);
}

function addPlace(c: Ctx, list: string, model: string, x: number, z: number): Compiled {
  const marks: Marks = { lines: [], rings: [{ x, z, r: 2 }] }, k = Number(list.slice(5)), names = c.doc?.placements[k]?.names;
  if (!c.doc || !names) return refused(c.doc ? `The client's map has no placement list ${k}` : "The client's map of this server map is not open", marks);
  // shortcut: only a model the list already places, so no file the client lacks is named; the Place panel adds others.
  if (!names.includes(model)) return refused(`Placement list ${k} places no "${model}" yet: put the first one down with the Place panel`, marks);
  const place = [x, ground(c, x, z), z, 0, 0, 1, 0, 1, 0].map(Math.fround);
  return rows(c, [], withOps(c.read, [{ op: "add", list, name: model, like: null, place }]), marks, `${model} placed at ${x}, ${z}`);
}

/** A sound zone (`names`: its sounds) or a named box (`names`: its one name) of the client's over `box`, from the ground
 *  at its middle, as the tool row draws one. */
function addBox(c: Ctx, list: "soundZones" | "areas", box: Box, names: string[], kind: number | undefined): Compiled {
  const marks: Marks = { lines: [boxLine(box)], rings: [] };
  if (!c.doc) return refused("The client's map of this server map is not open", marks);
  if (box.x1 > c.view.size || box.z1 > c.view.size) return refused(`The box must lie on the map: 0 to ${c.view.size}`, marks);
  const op = boxAdded(list, box, ground(c, (box.x0 + box.x1) / 2, (box.z0 + box.z1) / 2), names, kind);
  if (typeof op === "string") return refused(op, marks);
  return rows(c, [], withOps(c.read, [op]), marks, list === "areas" ? `A new named box "${names[0]}" added` : `A new sound zone of ${names.join(", ")} added`);
}

const PLACED = ["x", "y", "z", "forwardX", "forwardY", "forwardZ", "upX", "upY", "upZ"], BOXED = ["minX", "minY", "minZ", "maxX", "maxY", "maxZ"];
/** The client's lists `set` edits: their rows in the page's map, and their columns (world_write layout.rs). */
const CLIENT_SET: Record<string, { rows: (d: WorldDoc) => number; columns: readonly string[] }> = {
  mani: { rows: (d) => d.maniRows.length, columns: ["building", "animation", ...PLACED] },
  effects: { rows: (d) => d.effects.length, columns: [...PLACED, "sequence"] },
  objects: { rows: (d) => d.objects.length, columns: ["file", ...PLACED] },
  music: { rows: (d) => d.musicZones.length, columns: [...BOXED, "angle", "file", "value"] },
  soundZones: { rows: (d) => d.soundZones.length, columns: BOXED },
  sounds: { rows: (d) => d.sounds.length, columns: ["file", "x", "y", "z", "radius"] },
  portals: { rows: (d) => d.portals.length, columns: [...BOXED, "radius", "faction", "minLevel", "maxLevel", "map", "toX", "toY", "toZ"] },
  namedBoxes: { rows: (d) => d.namedBoxes.length, columns: [...BOXED, "angle", "name", "type"] },
  npcs: { rows: (d) => d.npcs.length, columns: ["type", "id", "x", "y", "z"] },
};
for (let k = 0; k < 7; k++) CLIENT_SET[`place${k}`] = { rows: (d) => d.placements[k]?.rows.length ?? 0, columns: ["file", ...PLACED] };
/** A client list as --map-read names it (`pl:2`, `boxes`), or as the edits do (`place2`, `namedBoxes`). */
const clientList = (list: string) => (/^pl:[0-6]$/.test(list) ? `place${list.slice(3)}` : list === "boxes" ? "namedBoxes" : list);

const NO_KEYS: ReadonlySet<string> = new Set(["__proto__", "constructor", "prototype"]);
/** A server value's path, parts split by dots (`points.0.angle`): a part is letters, digits and _, a row a number. */
export function serverPath(field: string): Step[] | string {
  const parts = field.split(".");
  const bad = parts.find((s) => !/^[A-Za-z0-9_]+$/.test(s) || NO_KEYS.has(s));
  if (bad !== undefined) return `"${field}" is not a path: parts of letters, digits and _ split by dots, and no "${bad || "empty part"}"`;
  return parts.map((s) => (/^\d+$/.test(s) ? Number(s) : s));
}

function setValue(c: Ctx, half: string, list: string, row: number, field: string, value: string): Compiled {
  const about = (name: string) => `${name} ${row}: ${field} set to ${JSON.stringify(value)}`;
  if (half === "client") {
    if (!c.doc) return refused("The client's map of this server map is not open");
    const key = clientList(list), lane = Object.hasOwn(CLIENT_SET, key) ? CLIENT_SET[key] : undefined;
    if (!lane) return refused(`"${list}" is not a list the client's set edits: ${Object.keys(CLIENT_SET).join(", ")}`);
    if (row >= lane.rows(c.doc)) return refused(`The client's ${key} have no row ${row}`);
    if (!lane.columns.includes(field)) return refused(`The client's ${key} have no column "${field}": ${lane.columns.join(", ")}`);
    // An object's edit names its file row: the rows the client passes over are not shown.
    const fileRow = key === "objects" ? objectFileRow(c.doc, row) : row;
    return rows(c, [], withOps(c.read, [{ op: "set", list: key, row: fileRow, column: field, value }]), NO_MARKS, about(key));
  }
  if (!KINDS.includes(list as Kind)) return refused(`"${list}" is not a list of the server's map: ${KINDS.join(", ")}`);
  if (row >= countOf(c.view, list as Kind)) return refused(`The ${list.replace("_", " ")} have no row ${row}`);
  const path = serverPath(field);
  if (typeof path === "string") return refused(path);
  const found = c.found(list, row, path);
  if (found === null) return refused(`The value ${field} of ${list} ${row} is being looked up`);
  if (!found) return refused(`The ${list.replace("_", " ")} row ${row} has no value ${field}`);
  const at = spotOf(serverPick(list as Kind, row), layersOf(c.view, new Set(KINDS)), null);
  return rows(c, [{ kind: "set", row: [list, row], edits: [{ path, text: value }] }], null, { lines: [], rings: at ? ringsAt([at]) : [] }, about(list.replace("_", " ")));
}

// ---- the ground ----

/** The brush along `points`, a quarter of its size apart, as useTerrain's stroke dabs. */
function along(points: readonly [number, number][], size: number, each: (x: number, z: number) => GroundBox | null): GroundBox | null {
  let box = each(points[0]![0], points[0]![1]);
  for (let i = 1; i < points.length; i++) {
    const [ax, az] = points[i - 1]!, [bx, bz] = points[i]!, n = Math.max(1, Math.ceil(Math.hypot(bx - ax, bz - az) / Math.max(CELL, size / 4)));
    for (let k = 1; k <= n; k++) box = joined(box, each(ax + ((bx - ax) * k) / n, az + ((bz - az) * k) / n));
  }
  return box;
}

function brushMarks(points: [number, number][], size: number): Marks {
  return { lines: points.length > 1 ? [points] : [], rings: [points[0]!, points[points.length - 1]!].map(([x, z]) => ({ x, z, r: size })) };
}

function groundEdit(c: Ctx, op: GroundOp | null, marks: Marks, about: string): Compiled {
  return op ? rows(c, [], withOps(c.read, [op]), marks, about) : refused("It changes nothing", marks);
}

function stroke(c: Ctx, tool: "raise" | "lower" | "smooth" | "flatten", points: [number, number][], size: number, strength: number, follow: boolean): Compiled {
  const t = c.terrain, marks = brushMarks(points, size);
  if (!t) return refused("This map has no field of heights to shape", marks);
  const f: Field = { side: t.side, heights: t.heights.slice(), materials: t.materials }, level = ground(c, points[0]![0], points[0]![1]);
  const box = along(points, size, (x, z) => dab(f, tool, x, z, { size, strength }, level));
  return groundEdit(c, box && strokeOp(f, t.heights, box, follow), marks, `The ground ${tool === "smooth" ? "smoothed" : tool === "flatten" ? "flattened" : tool === "raise" ? "raised" : "lowered"}`);
}

function paint(c: Ctx, points: [number, number][], size: number, slot: number): Compiled {
  const t = c.terrain, marks = brushMarks(points, size);
  if (!t) return refused("This map has no field of slots to paint", marks);
  const f: Field = { side: t.side, heights: t.heights, materials: t.materials.slice() };
  const box = along(points, size, (x, z) => paintDab(f, x, z, size, slot));
  return groundEdit(c, box && paintOp(f, t.materials, box), marks, `Slot ${slot} painted`);
}

function road(c: Ctx, a: Record<string, unknown>): Compiled {
  const points = (a.points as [number, number][]).map(([x, z]): [number, number] => [Math.fround(x), Math.fround(z)]), marks: Marks = { lines: [points], rings: [] };
  if (!c.terrain) return refused("This map has no field of heights for a road", marks);
  const op: GroundOp = { op: "line", line: a.line as string, points, width: a.width as number, depth: a.depth as number, slot: (a.slot as number | undefined) ?? null, follow: (a.follow as boolean | undefined) ?? true };
  return groundEdit(c, op, marks, `The line ${op.line} laid`);
}

function rule(c: Ctx, a: Record<string, unknown>): Compiled {
  const t = c.terrain, box = a.box as Box, name = a.rule as string, list = a.list as string, model = a.model as string;
  if (!t) return refused("This map has no field to scatter on", { lines: [boxLine(box)], rings: [] });
  const area = new Uint8Array(t.side * t.side);
  for (let r = Math.max(0, Math.ceil(box.z0 / CELL)); r <= Math.min(t.side - 1, Math.floor(box.z1 / CELL)); r++)
    for (let col = Math.max(0, Math.ceil(box.x0 / CELL)); col <= Math.min(t.side - 1, Math.floor(box.x1 / CELL)); col++) area[r * t.side + col] = 1;
  const was = [...c.draft.ops].reverse().find((o): o is Extract<GroundOp, { op: "scatter" }> => o.op === "scatter" && o.rule === name);
  const places: GroundSpot[] = scatter({ area, side: t.side, density: a.density as number, spacing: a.spacing as number, seed: a.seed as number }, (was?.places ?? []).filter((p) => p.hand));
  const marks: Marks = { lines: [boxLine(box)], rings: places.slice(0, MOST_RINGS).map((p) => ({ x: p.x, z: p.z, r: 0.8 })) };
  if (!places.length) return refused("The rule makes no place in that box", marks);
  return groundEdit(c, { op: "scatter", rule: name, list, name: model, places }, marks, `The rule ${name} run: ${words(places.length, "place")} of ${model}`);
}

// ---- walls, atmosphere, stamps, notes ----

function walls(c: Ctx, points: [number, number][], radius: number, wall: boolean): Compiled {
  const size = c.view.size, marks = brushMarks(points, Math.max(1, radius));
  if (!c.walls) return refused("The walls of this map are not read yet", marks);
  const cells: Cell[] = [];
  for (const [x, z] of points) {
    const at = cellAt(size, x, z);
    if (!at) return refused(`${x}, ${z} is off the map: 0 to ${size}`, marks);
    cells.push(at);
  }
  const all = new Set(cells.length === 1 ? brushLine(size, cells[0]!, cells[0]!, radius) : cells.slice(1).flatMap((to, i) => brushLine(size, cells[i]!, to, radius)));
  const s = strokeOf(c.walls, all, wall);
  if (!s) return refused("It changes nothing", marks);
  return { ok: true, effect: { kind: "walls", wall: wall ? s.cells : [], open: wall ? [] : s.cells }, marks, about: `${words(s.cells.length, "cell")} ${wall ? "walled" : "opened"}` };
}

function atmosphere(c: Ctx, list: string, row: number, column: string, value: number): Compiled {
  const d = c.doc;
  if (!d) return refused("The client's map of this server map is not open");
  const zone = list === "music" ? d.musicZones[row] : list === "soundZones" ? d.soundZones[row] : null, sound = list === "sounds" ? d.sounds[row] : null;
  const marks: Marks = zone ? { lines: [boxLine({ x0: zone.minimum.x, z0: zone.minimum.z, x1: zone.maximum.x, z1: zone.maximum.z })], rings: [] } : sound ? { lines: [], rings: [{ x: sound.center.x, z: sound.center.z, r: Math.max(1, sound.radius) }] } : NO_MARKS;
  if (list === "fog") {
    if (row !== 0 || (column !== "start" && column !== "end")) return refused("The fog has one row, 0, with start and end");
    const why = fogWhy(column === "start" ? value : d.fogStart, column === "end" ? value : d.fogEnd);
    if (why) return refused(why);
  } else if (!zone && !sound) return refused(`The client's map has no ${list} row ${row}`);
  if (list === "sounds" && column !== "file" && column !== "radius") return refused("A sound has a file and a radius", marks);
  if (list !== "fog" && list !== "sounds" && (column === "start" || column === "end" || column === "radius")) return refused(`A ${list === "music" ? "music zone" : "sound zone"} has a file, corners and an angle`, marks);
  return rows(c, [], withOps(c.read, [setOp(list, row, column, value)]), marks, `${list} ${row}: ${column} set`);
}

function stamp(c: Ctx, name: string, x: number, z: number, turns: number): Compiled {
  const at = { x, y: ground(c, x, z), z }, marks: Marks = { lines: [], rings: [{ x, z, r: 6 }] };
  const found = c.stamps.filter((s) => s.name.trim() === name.trim()).sort((a, b) => b.id - a.id)[0], body = found?.versions.at(-1)?.rows;
  if (!found || !body) return refused(`The client has no stamp "${name}"`, marks);
  const why = unpairedStamp(body, { portals: c.view.portals.length, ladders: c.view.ladders.length }, c.doc && { portals: c.doc.portals.length, objects: c.doc.objects.length });
  if (why) return refused(why, marks);
  const pick = randomOf(Math.round(x * 8192 + z)), floor = c.floor.floor;
  const server = body.server.map((r) => landedServer(r, at, turns, floor, pick)), client = body.client.map((r) => ({ ...r, values: landed(r.values, at, turns, floor) }));
  for (const r of server) {
    const a = anchorOf(r.fields);
    if (a) marks.rings.push({ x: a.x, z: a.z, r: 1.5 });
  }
  const counts = Object.fromEntries(KINDS.map((k) => [k, countOf(c.view, k)])) as Record<Kind, number>, parts = serverParts(server, counts, c.view.editable);
  if (typeof parts === "string") return refused(parts, marks);
  if (client.length && !c.doc) return refused("The stamp holds rows of the client's map, which is not open", marks);
  const edits = client.length && c.doc ? clientEdits(client, clientCounts(c.doc), c.read) : null;
  return rows(c, parts.parts, edits?.next ?? null, marks, `Stamp "${found.name}" put down`);
}

/** `cmd` made into its effect against `c`. */
export function compile(c: Ctx, cmd: Command): Compiled {
  const a = cmd.args;
  const n = (k: string) => a[k] as number, s = (k: string) => a[k] as string, things = () => a.things as Thing[], pts = () => a.points as [number, number][];
  switch (cmd.name) {
    case "move": return move(c, things(), n("dx"), n("dz"), false);
    case "paste": return move(c, things(), n("dx"), n("dz"), true);
    case "turn": return turn(c, things(), n("degrees"));
    case "resize": return resize(c, things(), a.box as Box);
    case "remove": return remove(c, things());
    case "add_area": return addArea(c, s("list") as "monster_areas" | "respawn_areas", a.box as Box, a.like as number | undefined);
    case "add_place": return addPlace(c, s("list"), s("model"), n("x"), n("z"));
    case "add_sound_zone": return addBox(c, "soundZones", a.box as Box, ["sound", "sound2", "sound3", "sound4"].flatMap((k) => (typeof a[k] === "string" ? [a[k] as string] : [])), undefined);
    case "add_named_box": return addBox(c, "areas", a.box as Box, [s("name")], a.type as number | undefined);
    case "set": return setValue(c, s("half"), s("list"), n("row"), s("field"), s("value"));
    case "terrain_stroke": return stroke(c, s("tool") as "raise", pts(), n("size"), n("strength"), (a.follow as boolean | undefined) ?? true);
    case "paint_slot": return paint(c, pts(), n("size"), n("slot"));
    case "road_line": return road(c, a);
    case "scatter": return rule(c, a);
    case "wall_paint": return walls(c, pts(), n("radius"), a.wall as boolean);
    case "atmosphere_set": return atmosphere(c, s("list"), n("row"), s("column"), n("value"));
    case "stamp_drop": return stamp(c, s("stamp"), n("x"), n("z"), (a.turn as number | undefined) ?? 0);
    case "note_add": return { ok: true, effect: { kind: "note", x: n("x"), z: n("z"), text: s("text") }, marks: { lines: [], rings: [{ x: n("x"), z: n("z"), r: 2 }] }, about: `A note pinned at ${n("x")}, ${n("z")}: ${JSON.stringify(s("text"))}` };
    default: return refused(`The studio has no way to run "${cmd.name}"`);
  }
}

/** The commands the studio runs: every name of the catalogue must be here (the tests check it). */
export const RUNS: readonly string[] = ["move", "paste", "turn", "resize", "remove", "add_area", "add_place", "add_sound_zone", "add_named_box", "set", "terrain_stroke", "paint_slot", "road_line", "scatter", "wall_paint", "atmosphere_set", "stamp_drop", "note_add"];
