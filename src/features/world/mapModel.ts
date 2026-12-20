// The map inspector's reading of a map: a tolerant typed reader over `MapView.value` (the backend's JSON),
// the map layers drawn from it, the schema path of every object, and the terrain
// helpers (height under a point, background images).
//
// Nothing is computed that the client does not compute. Schema paths are the table editor's (snake_case field
// names and indices), the same paths `MapIssue.path` carries.

import type { MapKind, MapView, PlacementListInfo } from "../../lib/api";
import type { MapImage, MapShape } from "../../components/WorldMap2D";
import { f32 } from "../servermap/place.ts";

// ---- tolerant readers ----------------------------------------------------------------------------------------------

export interface V3 {
  x: number;
  y: number;
  z: number;
}

interface Placement {
  position: V3;
  forward: V3;
  up: V3;
}

type Obj = Record<string, unknown>;

function obj(v: unknown): Obj {
  return v !== null && typeof v === "object" && !Array.isArray(v) ? (v as Obj) : {};
}

function arr(v: unknown): unknown[] {
  return Array.isArray(v) ? v : [];
}

/** A number; a float JSON cannot hold arrives as "f32 " and its bits, and in older JSON as null (NaN). */
export function num(v: unknown): number {
  if (typeof v === "number") return v;
  if (typeof v === "string" && v.startsWith("f32 ")) return f32(v);
  if (typeof v === "string" && v.trim() !== "") {
    const n = Number(v);
    return Number.isNaN(n) && !/nan/i.test(v) ? NaN : n;
  }
  return NaN;
}

function hex(bytes: number[]): string {
  return "#" + bytes.map((b) => (b & 255).toString(16).padStart(2, "0")).join("");
}

/** Byte text as the backend shows it (code-page text, or `#` + hex); a raw byte array is shown the same way. */
export function text(v: unknown): string {
  if (typeof v === "string") return v;
  if (Array.isArray(v) && v.every((b) => typeof b === "number")) {
    const bytes = v as number[];
    return bytes.every((b) => b >= 32 && b < 127) ? String.fromCharCode(...bytes) : hex(bytes);
  }
  const o = obj(v);
  if ("bytes" in o) return text(o.bytes);
  return "";
}

/** Raw bytes of a byte vector: a number array, or `#` + hex text. Other text is not decodable here (null). */
export function bytesOf(v: unknown): number[] | null {
  if (Array.isArray(v)) return v.map((b) => num(b));
  if (typeof v === "string" && v.startsWith("#") && /^#([0-9a-fA-F]{2})*$/.test(v)) {
    const out: number[] = [];
    for (let i = 1; i < v.length; i += 2) out.push(parseInt(v.slice(i, i + 2), 16));
    return out;
  }
  return null;
}

function v3(v: unknown): V3 {
  const o = obj(v);
  return { x: num(o.x), y: num(o.y), z: num(o.z) };
}

function placement(v: unknown): Placement {
  const o = obj(v);
  return { position: v3(o.position), forward: v3(o.forward), up: v3(o.up) };
}

export function finite3(p: V3): boolean {
  return Number.isFinite(p.x) && Number.isFinite(p.y) && Number.isFinite(p.z);
}

/** The file row of shown object `shown` (rows the client passes over are not shown). */
export function objectFileRow(doc: Pick<WorldDoc, "skippedObjects">, shown: number): number {
  let row = shown;
  for (const s of doc.skippedObjects ?? []) if (s <= row) row++;
  return row;
}

/** The shown object of file row `row`; null when the client passes that row over. */
export function objectShownRow(doc: Pick<WorldDoc, "skippedObjects">, row: number): number | null {
  const skipped = doc.skippedObjects ?? [];
  return skipped.includes(row) ? null : row - skipped.filter((s) => s < row).length;
}

/** `doc` after file row `row` of its objects is taken out: the passed-over rows after it move up one. */
export function withoutObjectRow<T extends Pick<WorldDoc, "objects" | "skippedObjects">>(doc: T, row: number): T {
  const shown = objectShownRow(doc, row), skipped = doc.skippedObjects ?? [];
  return {
    ...doc,
    objects: shown === null ? doc.objects : doc.objects.filter((_, i) => i !== shown),
    ...(skipped.length ? { skippedObjects: skipped.filter((s) => s !== row).map((s) => (s > row ? s - 1 : s)) } : {}),
  };
}

// ---- typed documents -----------------------------------------------------------------------------------------------

export interface WorldDoc {
  kind: "world";
  field: boolean;
  extent: number;
  layers: { texture: string; tileSize: number; associatedReference: string }[];
  water: string;
  layout: string;
  placements: { names: string[]; rows: { index: number; placement: Placement }[] }[];
  maniAssets: string[];
  maniRows: { building: number; animation: number; placement: Placement }[];
  effectFile: string;
  effects: { position: V3; forward: V3; up: V3; sequence: number }[];
  objects: { model: string; placement: Placement }[];
  /** The objects list's file rows the client passes over (a model number outside its names), ascending: `objects`
   *  holds the others, so a shown object and its file row differ by those before it (`objectFileRow`). */
  skippedObjects?: number[];
  musicAssets: string[];
  musicZones: { minimum: V3; maximum: V3; angle: number; asset: number; originalValue: number }[];
  soundAssets: string[];
  soundZones: { minimum: V3; maximum: V3; sounds: number[] }[];
  sounds: { asset: number; center: V3; radius: number }[];
  /** `levels`: an old client's portals only, the lowest and the highest. */
  portals: { minimum: V3; maximum: V3; radius: number; destinationMap: number; faction: number; levels?: [number, number]; destination: V3 }[];
  namedBoxes: { minimum: V3; maximum: V3; angle: number; name: string; type: number }[];
  /** `angle` and `patrol`: the row's bytes 20 to 23 and its patrol points as stored; no reader of the game was found for them. */
  npcs: { type: number; id: number; position: V3; angle: number; patrol: V3[] }[];
  skyClouds: string[];
  colors: V3[];
  fogStart: number;
  fogEnd: number;
}

interface ZoneDoc {
  kind: "tacticsZones";
  zones: { type: number; restricted: number; flag: number; corners: V3[]; low: number; high: number; map: number }[];
}

export interface ManiDoc {
  kind: "maniMotion";
  interval: number;
  swing: number;
  swingAxis: V3;
  swingLimit: number;
  swingStep: number;
  unused11c: number;
  swingPause: number;
  orbit: number;
  orbitAxis: V3;
  orbitStep: number;
  orbitRadius: number;
  spin: number;
  spinAxis: V3;
  spinStep: number;
  move: number;
  movePause: number;
  moveDirection: V3;
  moveSpeed: number;
  moveAcceleration: number;
  moveDistance: number;
}

export interface WaterDoc {
  kind: "waterLayout";
  tile: number;
  color: number;
  interval: number;
  textures: string[];
}

interface EnvRecord {
  startMinute: number;
  endMinute: number;
  /** The nine colour bytes (three RGB colours), null when the backend sent text that cannot be read as bytes. */
  colors: number[] | null;
  skyNames: string[];
  lighting: number[];
  weather: boolean;
  transitionMilliseconds: number;
}

export interface EnvDoc {
  kind: "environmentPhases";
  records: EnvRecord[];
}

export type MapDoc = WorldDoc | ZoneDoc | ManiDoc | WaterDoc | EnvDoc;

/** The value of one kind, unwrapping serde's `{kind, value}` form when the backend sends it. */
function unwrap(kind: MapKind, value: unknown): Obj {
  const o = obj(value);
  if (o.kind === kind && "value" in o && Object.keys(o).length === 2) return obj(o.value);
  return o;
}

export function readMapValue(kind: MapKind, value: unknown): MapDoc | null {
  if (value === null || value === undefined) return null;
  const o = unwrap(kind, value);
  switch (kind) {
    case "world":
      return {
        kind,
        field: o.field === true,
        extent: num(o.extent) || 0,
        layers: arr(o.layers).map((l) => {
          const x = obj(l);
          return { texture: text(x.texture), tileSize: num(x.tileSize), associatedReference: text(x.associatedReference) };
        }),
        water: text(o.water),
        layout: text(o.layout),
        placements: arr(o.placements).map((p) => {
          const x = obj(p);
          return {
            names: arr(x.names).map(text),
            rows: arr(x.rows).map((r) => {
              const y = obj(r);
              return { index: num(y.index), placement: placement(y.placement) };
            }),
          };
        }),
        maniAssets: arr(o.maniAssets).map(text),
        maniRows: arr(o.maniRows).map((r) => {
          const y = obj(r);
          return { building: num(y.building), animation: num(y.animation), placement: placement(y.placement) };
        }),
        effectFile: text(o.effectFile),
        effects: arr(o.effects).map((r) => {
          const y = obj(r);
          return { position: v3(y.position), forward: v3(y.forward), up: v3(y.up), sequence: num(y.sequence) };
        }),
        objects: arr(o.objects).map((r) => {
          const y = obj(r);
          return { model: text(y.model), placement: placement(y.placement) };
        }),
        skippedObjects: arr(o.skippedObjects).map(num).filter((r) => Number.isInteger(r) && r >= 0).sort((a, b) => a - b),
        musicAssets: arr(o.musicAssets).map(text),
        musicZones: arr(o.musicZones).map((r) => {
          const y = obj(r);
          return { minimum: v3(y.minimum), maximum: v3(y.maximum), angle: num(y.angle), asset: num(y.asset), originalValue: num(y.originalValue) };
        }),
        soundAssets: arr(o.soundAssets).map(text),
        soundZones: arr(o.soundZones).map((r) => {
          const y = obj(r);
          return { minimum: v3(y.minimum), maximum: v3(y.maximum), sounds: arr(y.sounds).map(num) };
        }),
        sounds: arr(o.sounds).map((r) => {
          const y = obj(r);
          return { asset: num(y.asset), center: v3(y.center), radius: num(y.radius) };
        }),
        portals: arr(o.portals).map((r) => {
          const y = obj(r);
          return {
            minimum: v3(y.minimum),
            maximum: v3(y.maximum),
            radius: num(y.radius),
            destinationMap: num(y.destinationMap),
            faction: num(y.faction),
            destination: v3(y.destination),
            ...(y.minLevel === undefined ? {} : { levels: [num(y.minLevel), num(y.maxLevel)] as [number, number] }),
          };
        }),
        namedBoxes: arr(o.namedBoxes).map((r) => {
          const y = obj(r);
          return { minimum: v3(y.minimum), maximum: v3(y.maximum), angle: num(y.angle), name: text(y.name), type: num(y.type) };
        }),
        npcs: arr(o.npcs).map((r) => {
          const y = obj(r);
          return { type: num(y.type), id: num(y.id), position: v3(y.position), angle: num(y.angle), patrol: arr(y.patrol).map(v3) };
        }),
        skyClouds: arr(o.skyClouds).map(text),
        colors: arr(o.colors).map(v3),
        fogStart: num(o.fogStart),
        fogEnd: num(o.fogEnd),
      };
    case "tacticsZones":
      return {
        kind,
        zones: arr(o.zones).map((r) => {
          const y = obj(r);
          return {
            type: num(y.type),
            restricted: num(y.restricted),
            flag: num(y.flag),
            corners: arr(y.corners).map(v3),
            low: num(y.low),
            high: num(y.high),
            map: num(y.map),
          };
        }),
      };
    case "maniMotion":
      return {
        kind,
        interval: num(o.interval),
        swing: num(o.swing),
        swingAxis: v3(o.swingAxis),
        swingLimit: num(o.swingLimit),
        swingStep: num(o.swingStep),
        unused11c: num(o.unused11c ?? o.unused_11c),
        swingPause: num(o.swingPause),
        orbit: num(o.orbit),
        orbitAxis: v3(o.orbitAxis),
        orbitStep: num(o.orbitStep),
        orbitRadius: num(o.orbitRadius),
        spin: num(o.spin),
        spinAxis: v3(o.spinAxis),
        spinStep: num(o.spinStep),
        move: num(o.move),
        movePause: num(o.movePause),
        moveDirection: v3(o.moveDirection),
        moveSpeed: num(o.moveSpeed),
        moveAcceleration: num(o.moveAcceleration),
        moveDistance: num(o.moveDistance),
      };
    case "waterLayout":
      return { kind, tile: num(o.tile), color: num(o.color), interval: num(o.interval), textures: arr(o.textures).map(text) };
    case "environmentPhases":
      return {
        kind,
        records: arr(o.records).map((r) => {
          const y = obj(r);
          return {
            startMinute: num(y.startMinute),
            endMinute: num(y.endMinute),
            colors: bytesOf(y.colors),
            skyNames: arr(y.skyNames).map(text),
            lighting: arr(y.lighting).map(num),
            weather: y.weather === true,
            transitionMilliseconds: num(y.transitionMilliseconds),
          };
        }),
      };
  }
}

// ---- numbers -------------------------------------------------------------------------------------------------------

export function fmt(n: number, digits = 2): string {
  if (Number.isNaN(n)) return "NaN";
  if (!Number.isFinite(n)) return n > 0 ? "inf" : "-inf";
  if (Number.isInteger(n)) return String(n);
  return String(Number(n.toFixed(digits)));
}

export function fmtV3(p: V3, digits = 2): string {
  return `${fmt(p.x, digits)}, ${fmt(p.y, digits)}, ${fmt(p.z, digits)}`;
}

/** `yaw_degrees`: atan2(forward.x, forward.z) in degrees, as `shaiya_world placements` prints it. */
export function yawDegrees(forward: V3): number {
  return Math.atan2(forward.x, forward.z) * 57.29578;
}

/** Minute of the day as hh:mm. */
export function clock(minute: number): string {
  if (!Number.isFinite(minute)) return "—";
  const m = Math.trunc(minute);
  return `${String(Math.floor(m / 60)).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
}

/** `ActiveEnvironmentRecord`: the first record whose inclusive window holds the
 * minute and whose weather flag matches; a start after the end wraps past midnight. */
export function activeRecord(records: EnvRecord[], minute: number, weather: boolean): number | null {
  if (minute < 0 || minute >= 1440) return null;
  for (let i = 0; i < records.length; i++) {
    const r = records[i]!;
    const inside = r.startMinute <= r.endMinute ? minute >= r.startMinute && minute <= r.endMinute : minute >= r.startMinute || minute <= r.endMinute;
    if (inside && r.weather === weather) return i;
  }
  return null;
}

// ---- selection and schema paths ------------------------------------------------------------------------------------

/** A selected object: a layer id (see `buildLayers`), "records" (ENVT), "terrainLayer" (map layers), "terrain" (a
 * height sample, row = sample index) or "root" (the whole document), and its row in the document list. */
export interface MapSel {
  layer: string;
  row: number;
}

// ---- layers --------------------------------------------------------------------------------------------------------

export interface LayerDef {
  id: string;
  label: string;
  group: string;
  color: string;
  shapes: MapShape[];
  /** Document row of each shape: shapes skip rows whose coordinates are not finite. */
  rows: number[];
  /** Rows in the document list (drawn or not). */
  total: number;
  pointSize?: number;
  /** What the client does with these rows, with its source. */
  note: string;
  defaultVisible: boolean;
}

const PLACEMENT_LABEL: Record<PlacementListInfo["kind"], string> = {
  building: "Buildings",
  shape: "Shapes",
  tree: "Trees",
  grass: "Grass",
  vaniType3: "VAni (type 3)",
  vaniType0: "VAni (type 0)",
  dungeon: "Dungeon parts",
};

const PLACEMENT_COLOR = ["#c6a15b", "#a78bfa", "#74b083", "#4f7d55", "#e07a5f", "#f2a65a", "#b8b2a6"];

/** The shape index of a document row in a layer (-1 when the row is not drawn). */
export function shapeIndex(layer: LayerDef, row: number): number {
  if (layer.rows[row] === row) return row;
  return layer.rows.indexOf(row);
}

function pointLayer<T>(
  base: Omit<LayerDef, "shapes" | "rows" | "total">,
  items: T[],
  at: (item: T) => V3,
  label: (item: T, row: number) => string,
): LayerDef {
  const shapes: MapShape[] = [];
  const rows: number[] = [];
  items.forEach((item, i) => {
    const p = at(item);
    if (!Number.isFinite(p.x) || !Number.isFinite(p.z)) return;
    shapes.push({ kind: "point", x: p.x, z: p.z, label: label(item, i) });
    rows.push(i);
  });
  return { ...base, shapes, rows, total: items.length };
}

function boxShape(min: V3, max: V3, angle: number, label: string): MapShape | null {
  if (![min.x, min.z, max.x, max.z].every(Number.isFinite)) return null;
  return { kind: "rect", minX: min.x, minZ: min.z, maxX: max.x, maxZ: max.z, angle: Number.isFinite(angle) ? angle : 0, label };
}

function nameAt(names: string[], index: number): string | null {
  return Number.isInteger(index) && index >= 0 && index < names.length ? names[index]! : null;
}

/** The layers that are boxes, not points: the 3D view draws their edges, and no click picks them. */
export const AREA_LAYERS = new Set(["portals", "labels", "boxes", "music", "soundZones"]);

/** The layers of a document, in drawing order (later layers draw on top). `zoneMap` filters ZONE rows by map. */
export function buildLayers(doc: MapDoc | null, lists: PlacementListInfo[], zoneMap: number | null): LayerDef[] {
  if (!doc) return [];
  if (doc.kind === "tacticsZones") {
    const shapes: MapShape[] = [];
    const rows: number[] = [];
    doc.zones.forEach((z, i) => {
      if (zoneMap !== null && z.map !== zoneMap) return;
      const pts = z.corners.filter((c) => Number.isFinite(c.x) && Number.isFinite(c.z)).map((c) => [c.x, c.z] as [number, number]);
      if (pts.length < 3) return;
      shapes.push({ kind: "poly", points: pts, label: `zone ${i} · map ${fmt(z.map)}${z.restricted === 1 ? " · restricted" : ""}` });
      rows.push(i);
    });
    return [
      {
        id: "zones",
        label: "Tactics zones",
        group: "Zones",
        color: "#d6a052",
        shapes,
        rows,
        total: zoneMap === null ? doc.zones.length : doc.zones.filter((z) => z.map === zoneMap).length,
        note:
          "The hit test is 2D in x/z: a point is inside when it is strictly on the same side of all four walls. A zone applies only on its map.",
        defaultVisible: true,
      },
    ];
  }
  if (doc.kind !== "world") return [];
  const out: LayerDef[] = [];
  doc.placements.forEach((list, k) => {
    const info = lists[k];
    const label = info ? PLACEMENT_LABEL[info.kind] : `List ${k}`;
    const note = info
      ? `${info.folder}: ${info.collides ? "collided in the world view" : "never collided"}` +
        (info.animated ? "; a .VANI name is an animated model in the world view" : "")
      : "";
    out.push(
      pointLayer(
        { id: `pl:${k}`, label, group: "Placements", color: PLACEMENT_COLOR[k] ?? "#b8b2a6", note, defaultVisible: info?.kind !== "grass", pointSize: 3 },
        list.rows,
        (r) => r.placement.position,
        (r) => nameAt(list.names, r.index) ?? `index ${fmt(r.index)} (outside the list's names)`,
      ),
    );
  });
  out.push(
    pointLayer(
      {
        id: "objects",
        label: "Objects (ladders)",
        group: "Scenery",
        color: "#facc15",
        note: "Entity\\Object models, drawn after a sphere cull and never collided.",
        defaultVisible: true,
        pointSize: 5,
      },
      doc.objects,
      (o) => o.placement.position,
      (o) => o.model || "(no model)",
    ),
  );
  out.push(
    pointLayer(
      {
        id: "mani",
        label: "MANI rows",
        group: "Scenery",
        color: "#fb923c",
        note: "Moving buildings: building indexes placement list 0's names, animation the MANI assets; an index out of range or a motion that did not load skips the row.",
        defaultVisible: true,
        pointSize: 5,
      },
      doc.maniRows,
      (m) => m.placement.position,
      (m) => `${nameAt(doc.placements[0]?.names ?? [], m.building) ?? `building ${fmt(m.building)}`} · ${nameAt(doc.maniAssets, m.animation) ?? `motion ${fmt(m.animation)}`}`,
    ),
  );
  out.push(
    pointLayer(
      {
        id: "effects",
        label: "Effects",
        group: "Scenery",
        color: "#f472b6",
        note: "A sequence of the map's EFT placed in the world; the sequence is not range-checked.",
        defaultVisible: false,
        pointSize: 2,
      },
      doc.effects,
      (e) => e.position,
      (e) => `sequence ${fmt(e.sequence)}`,
    ),
  );
  // Areas.
  const boxes = (id: string, label: string, group: string, color: string, note: string, items: { minimum: V3; maximum: V3; angle?: number }[], name: (i: number) => string, keep?: (i: number) => boolean): LayerDef => {
    const shapes: MapShape[] = [];
    const rows: number[] = [];
    items.forEach((b, i) => {
      if (keep && !keep(i)) return;
      const s = boxShape(b.minimum, b.maximum, b.angle ?? 0, name(i));
      if (!s) return;
      shapes.push(s);
      rows.push(i);
    });
    return { id, label, group, color, shapes, rows, total: keep ? items.filter((_, i) => keep(i)).length : items.length, note, defaultVisible: true };
  };
  out.push(
    boxes(
      "music",
      "Music zones",
      "Audio",
      "#c084fc",
      "A box rotated by angle (radians) about its minimum corner; asset indexes the music names or is 0xFFFFFFFF (no music).",
      doc.musicZones,
      (i) => {
        const z = doc.musicZones[i]!;
        return z.asset === 0xffffffff ? "no music" : (nameAt(doc.musicAssets, z.asset) ?? `music ${fmt(z.asset)}`);
      },
    ),
  );
  out.push(
    boxes(
      "soundZones",
      "Sound zones",
      "Audio",
      "#38bdf8",
      "An inclusive box; one of its sounds is picked at random, out-of-range indices play nothing.",
      doc.soundZones,
      (i) => `sound zone ${i}`,
    ),
  );
  {
    const shapes: MapShape[] = [];
    const rows: number[] = [];
    doc.sounds.forEach((s, i) => {
      if (!Number.isFinite(s.center.x) || !Number.isFinite(s.center.z) || !Number.isFinite(s.radius)) return;
      shapes.push({ kind: "circle", x: s.center.x, z: s.center.z, r: Math.abs(s.radius * 20), label: nameAt(doc.soundAssets, s.asset) ?? `sound ${fmt(s.asset)}` });
      rows.push(i);
    });
    out.push({
      id: "sounds",
      label: "Ambient sounds",
      group: "Audio",
      color: "#22d3ee",
      shapes,
      rows,
      total: doc.sounds.length,
      note: "Audible while radius × 20 exceeds the distance: the circle has radius × 20.",
      defaultVisible: true,
    });
  }
  out.push(
    boxes(
      "boxes",
      "Named boxes (type ≠ 0)",
      "Gameplay",
      "#9a958b",
      "The official Episode 8 game shows the entry picture named by a box of type 2 for 5 seconds when a player walks in. It does nothing with the other types.",
      doc.namedBoxes,
      (i) => doc.namedBoxes[i]!.name || `box ${i}`,
      (i) => doc.namedBoxes[i]!.type !== 0,
    ),
  );
  out.push(
    boxes(
      "labels",
      "Hover labels (type 0)",
      "Gameplay",
      "#e2bf76",
      "Type 0 named boxes are hover-picked within 200 units and renamed by label files; rotated by angle about the minimum corner.",
      doc.namedBoxes,
      (i) => doc.namedBoxes[i]!.name || `box ${i}`,
      (i) => doc.namedBoxes[i]!.type === 0,
    ),
  );
  out.push(
    boxes(
      "portals",
      "Portals",
      "Gameplay",
      "#e5534b",
      "A trigger box inclusive on every face; the row's position is the server's portal request index.",
      doc.portals,
      (i) => `#${i} → map ${fmt(doc.portals[i]!.destinationMap)}`,
    ),
  );
  out.push(
    pointLayer(
      {
        id: "npcs",
        label: "NPCs",
        group: "Gameplay",
        color: "#7aa2d6",
        note: "NPC rows feed the radar quest list.",
        defaultVisible: true,
        pointSize: 4,
      },
      doc.npcs,
      (n) => n.position,
      (n) => `NPC type ${fmt(n.type)} id ${fmt(n.id)}`,
    ),
  );
  return out;
}

/** Bounds of every shape (null when nothing is drawable). */
function shapeBounds(layers: LayerDef[]): { minX: number; minZ: number; maxX: number; maxZ: number } | null {
  let minX = Infinity;
  let minZ = Infinity;
  let maxX = -Infinity;
  let maxZ = -Infinity;
  const add = (x: number, z: number) => {
    if (x < minX) minX = x;
    if (x > maxX) maxX = x;
    if (z < minZ) minZ = z;
    if (z > maxZ) maxZ = z;
  };
  for (const l of layers)
    for (const s of l.shapes) {
      if (s.kind === "point") add(s.x, s.z);
      else if (s.kind === "circle") {
        add(s.x - s.r, s.z - s.r);
        add(s.x + s.r, s.z + s.r);
      } else if (s.kind === "rect") {
        add(s.minX, s.minZ);
        add(s.maxX, s.maxZ);
      } else s.points.forEach(([x, z]) => add(x, z));
    }
  return Number.isFinite(minX) ? { minX, minZ, maxX, maxZ } : null;
}

/** The area the map shows: a field's square as the backend gives it; otherwise the backend's placement extent (a
 * dungeon) or the drawn shapes' (zones), padded so a lone point or a flat row of points is visible. */
export function mapBounds(view: MapView, layers: LayerDef[]): { minX: number; minZ: number; maxX: number; maxZ: number } | null {
  if (view.bounds && view.kind !== "tacticsZones" && view.terrain) return view.bounds;
  const b = (view.kind !== "tacticsZones" ? view.bounds : null) ?? shapeBounds(layers) ?? view.bounds;
  if (!b) return null;
  const pad = Math.max((b.maxX - b.minX) * 0.04, (b.maxZ - b.minZ) * 0.04, 16);
  return { minX: b.minX - pad, minZ: b.minZ - pad, maxX: b.maxX + pad, maxZ: b.maxZ + pad };
}

// ---- object positions in 3D ----------------------------------------------------------------------------------------

/** The client-space point of a point-like object (null for areas). */
export function objectPoint(doc: WorldDoc, sel: MapSel): V3 | null {
  const r = sel.row;
  if (sel.layer.startsWith("pl:")) return doc.placements[Number(sel.layer.slice(3))]?.rows[r]?.placement.position ?? null;
  switch (sel.layer) {
    case "npcs":
      return doc.npcs[r]?.position ?? null;
    case "effects":
      return doc.effects[r]?.position ?? null;
    case "mani":
      return doc.maniRows[r]?.placement.position ?? null;
    case "objects":
      return doc.objects[r]?.placement.position ?? null;
    case "sounds":
      return doc.sounds[r]?.center ?? null;
    default:
      return null;
  }
}

/** The client-space box of an area object (angle rotates about the minimum corner), null for points. */
export function objectBox(doc: WorldDoc, sel: MapSel): { minimum: V3; maximum: V3; angle: number } | null {
  const r = sel.row;
  switch (sel.layer) {
    case "portals": {
      const p = doc.portals[r];
      return p ? { minimum: p.minimum, maximum: p.maximum, angle: 0 } : null;
    }
    case "labels":
    case "boxes": {
      const b = doc.namedBoxes[r];
      return b ? { minimum: b.minimum, maximum: b.maximum, angle: b.angle } : null;
    }
    case "music": {
      const m = doc.musicZones[r];
      return m ? { minimum: m.minimum, maximum: m.maximum, angle: m.angle } : null;
    }
    case "soundZones": {
      const s = doc.soundZones[r];
      return s ? { minimum: s.minimum, maximum: s.maximum, angle: 0 } : null;
    }
    default:
      return null;
  }
}

// ---- object descriptions -------------------------------------------------------------------------------------------

interface Described {
  title: string;
  subtitle: string;
  values: [string, string][];
}

const deg = (rad: number) => (Number.isFinite(rad) ? `${fmt(rad, 4)} rad (${fmt((rad * 180) / Math.PI, 1)}°)` : fmt(rad));

function placementValues(p: Placement): [string, string][] {
  return [
    ["Position", fmtV3(p.position)],
    ["Forward", fmtV3(p.forward, 3)],
    ["Up", fmtV3(p.up, 3)],
    ["Yaw", `${fmt(yawDegrees(p.forward), 2)}°`],
  ];
}

/** What the inspector shows about a selected object, read from the decoded value. */
export function describe(doc: MapDoc, sel: MapSel, lists: PlacementListInfo[]): Described | null {
  const r = sel.row;
  if (doc.kind === "tacticsZones") {
    const z = doc.zones[r];
    if (!z || sel.layer !== "zones") return null;
    return {
      title: `Tactics zone ${r}`,
      subtitle: `map ${fmt(z.map)}`,
      values: [
        ["Type", fmt(z.type)],
        ["Restricted", z.restricted === 1 ? "1 (attacks refused, and skills unless TypeEffect is 2, 4 or 6)" : fmt(z.restricted)],
        ["Flag", fmt(z.flag)],
        ["Map", fmt(z.map)],
        ["Low / high", `${fmt(z.low)} / ${fmt(z.high)}`],
        ...z.corners.map((c, i): [string, string] => [`Corner ${i}`, fmtV3(c)]),
      ],
    };
  }
  if (doc.kind === "environmentPhases") {
    const rec = doc.records[r];
    if (!rec || sel.layer !== "records") return null;
    return {
      title: `Phase ${r}`,
      subtitle: `${clock(rec.startMinute)} – ${clock(rec.endMinute)}${rec.weather ? " · weather" : " · clear"}`,
      values: [
        ["Start / end", `${fmt(rec.startMinute)} / ${fmt(rec.endMinute)} (minutes, end inclusive)`],
        ["Weather", rec.weather ? "yes" : "no"],
        ["Transition", `${fmt(rec.transitionMilliseconds)} ms`],
      ],
    };
  }
  if (doc.kind !== "world") return null;
  if (sel.layer.startsWith("pl:")) {
    const k = Number(sel.layer.slice(3));
    const list = doc.placements[k];
    const row = list?.rows[r];
    if (!list || !row) return null;
    const info = lists[k];
    return {
      title: nameAt(list.names, row.index) ?? `Index ${fmt(row.index)} (outside the names)`,
      subtitle: `${info ? PLACEMENT_LABEL[info.kind] : `List ${k}`} · row ${r}`,
      values: [["Name index", fmt(row.index)], ...(info ? ([["Folder", info.folder]] as [string, string][]) : []), ...placementValues(row.placement)],
    };
  }
  switch (sel.layer) {
    case "npcs": {
      const n = doc.npcs[r];
      return n
        ? { title: `NPC type ${fmt(n.type)} id ${fmt(n.id)}`, subtitle: `NPC row ${r}`, values: [["Type", fmt(n.type)], ["Id", fmt(n.id)], ["Position", fmtV3(n.position)], ["Bytes 20 to 23 (facing, as the studio writes it)", fmt(n.angle)], ["Patrol points", n.patrol.length ? n.patrol.map(fmtV3).join("; ") : "(none)"]] }
        : null;
    }
    case "portals": {
      const p = doc.portals[r];
      return p
        ? {
            title: `Portal ${r} → map ${fmt(p.destinationMap)}`,
            subtitle: `portal request index ${r}`,
            values: [
              ["Minimum", fmtV3(p.minimum)],
              ["Maximum", fmtV3(p.maximum)],
              ["Destination map", fmt(p.destinationMap)],
              ["Destination", fmtV3(p.destination)],
              // An old game turns the portal's effect by it (ps0032 0x5A25C0); the box is not turned (0x5A1B60).
              p.levels ? ["Turn of its effect", deg(p.radius)] : ["Radius", fmt(p.radius)],
              ["Faction", fmt(p.faction)],
              ...(p.levels ? ([["Levels", `${fmt(p.levels[0])} to ${fmt(p.levels[1])}`]] as [string, string][]) : []),
            ],
          }
        : null;
    }
    case "labels":
    case "boxes": {
      const b = doc.namedBoxes[r];
      return b
        ? {
            title: b.name || `Named box ${r}`,
            subtitle: `named box ${r} · type ${fmt(b.type)}${b.type === 0 ? " (hover label)" : ""}`,
            values: [
              ["Name", b.name],
              ["Type", fmt(b.type)],
              ["Minimum", fmtV3(b.minimum)],
              ["Maximum", fmtV3(b.maximum)],
              ["Angle", deg(b.angle)],
            ],
          }
        : null;
    }
    case "music": {
      const m = doc.musicZones[r];
      return m
        ? {
            title: m.asset === 0xffffffff ? "No music" : (nameAt(doc.musicAssets, m.asset) ?? `Music ${fmt(m.asset)} (outside the names)`),
            subtitle: `music zone ${r}`,
            values: [
              ["Asset", m.asset === 0xffffffff ? "0xFFFFFFFF (no music)" : fmt(m.asset)],
              ["Minimum", fmtV3(m.minimum)],
              ["Maximum", fmtV3(m.maximum)],
              ["Angle", deg(m.angle)],
              ["Original value", fmt(m.originalValue)],
            ],
          }
        : null;
    }
    case "soundZones": {
      const s = doc.soundZones[r];
      return s
        ? {
            title: `Sound zone ${r}`,
            subtitle: `${s.sounds.length} sound${s.sounds.length === 1 ? "" : "s"}`,
            values: [
              ["Minimum", fmtV3(s.minimum)],
              ["Maximum", fmtV3(s.maximum)],
              ["Sounds", s.sounds.map((i) => nameAt(doc.soundAssets, i) ?? `${fmt(i)} (plays nothing)`).join(", ") || "—"],
            ],
          }
        : null;
    }
    case "sounds": {
      const s = doc.sounds[r];
      return s
        ? {
            title: nameAt(doc.soundAssets, s.asset) ?? `Sound ${fmt(s.asset)}`,
            subtitle: `ambient sound ${r}`,
            values: [
              ["Asset", fmt(s.asset)],
              ["Centre", fmtV3(s.center)],
              ["Radius", fmt(s.radius)],
              ["Audible within", `${fmt(s.radius * 20)} (radius × 20)`],
            ],
          }
        : null;
    }
    case "effects": {
      const e = doc.effects[r];
      return e
        ? {
            title: `Effect sequence ${fmt(e.sequence)}`,
            subtitle: `effect row ${r}${doc.effectFile ? ` · ${doc.effectFile}` : ""}`,
            values: [["Sequence", fmt(e.sequence)], ["Position", fmtV3(e.position)], ["Forward", fmtV3(e.forward, 3)], ["Up", fmtV3(e.up, 3)]],
          }
        : null;
    }
    case "mani": {
      const m = doc.maniRows[r];
      return m
        ? {
            title: nameAt(doc.placements[0]?.names ?? [], m.building) ?? `Building ${fmt(m.building)} (outside list 0's names)`,
            subtitle: `MANI row ${r} · ${nameAt(doc.maniAssets, m.animation) ?? `motion ${fmt(m.animation)} (outside the MANI assets)`}`,
            values: [["Building", fmt(m.building)], ["Animation", fmt(m.animation)], ...placementValues(m.placement)],
          }
        : null;
    }
    case "objects": {
      const o = doc.objects[r];
      return o ? { title: o.model || "(no model)", subtitle: `object ${r}`, values: [["Model", o.model], ...placementValues(o.placement)] } : null;
    }
    case "terrainLayer": {
      const l = doc.layers[r];
      return l
        ? {
            title: l.texture || "(empty slot)",
            subtitle: `terrain layer slot ${r}`,
            values: [
              ["Texture", l.texture || "(empty)"],
              ["Tile size", fmt(l.tileSize, 4)],
              ["Footstep reference", l.associatedReference || "(empty)"],
              ["Draws", r < 8 && l.texture !== "" ? "yes (slot < 8 with a texture)" : "no"],
            ],
          }
        : null;
    }
  }
  return null;
}

// ---- terrain -------------------------------------------------------------------------------------------------------

/** Where a field's height grid stands: none (a dungeon, another kind, or a grid the backend reports incomplete),
 * loading (map_terrain in flight), ready, or failed (map_terrain errored or arrived malformed). */
export type TerrainState = "none" | "loading" | "ready" | "failed";

export interface TerrainData {
  side: number;
  extent: number;
  /** World units between samples. */
  cell: number;
  /** Client y of every sample, row-major, rows along +z. */
  heights: Float32Array;
  materials: Uint8Array;
  minY: number;
  maxY: number;
}

export function terrainData(side: number, extent: number, cell: number, heights: Float32Array, materials: Uint8Array): TerrainData {
  let minY = Infinity;
  let maxY = -Infinity;
  for (let i = 0; i < heights.length; i++) {
    const h = heights[i]!;
    if (h < minY) minY = h;
    if (h > maxY) maxY = h;
  }
  if (!Number.isFinite(minY)) {
    minY = 0;
    maxY = 0;
  }
  return { side, extent, cell, heights, materials, minY, maxY };
}

/** The nearest sample to client (x, z), or null off the grid. */
export function sampleAt(t: TerrainData, x: number, z: number): { column: number; row: number; index: number } | null {
  const column = Math.round(x / t.cell);
  const row = Math.round(z / t.cell);
  if (!(column >= 0 && row >= 0 && column < t.side && row < t.side)) return null;
  return { column, row, index: row * t.side + column };
}

/** The ground height at client (x, z) on the client's triangles: per cell (a, c, b) and (b, c, d) with a = (column,
 * row), b = a + 1 column, c = a + 1 row. Null off the grid. */
export function heightAt(t: TerrainData, x: number, z: number): number | null {
  const fx0 = x / t.cell;
  const fz0 = z / t.cell;
  const last = t.side - 1;
  if (!(fx0 >= 0 && fz0 >= 0 && fx0 <= last && fz0 <= last) || t.side < 2) return null;
  const c = Math.min(Math.floor(fx0), last - 1);
  const r = Math.min(Math.floor(fz0), last - 1);
  const fx = fx0 - c;
  const fz = fz0 - r;
  const h = t.heights;
  const a = h[r * t.side + c]!;
  const b = h[r * t.side + c + 1]!;
  const cc = h[(r + 1) * t.side + c]!;
  const d = h[(r + 1) * t.side + c + 1]!;
  if (fx + fz <= 1) return a + fx * (b - a) + fz * (cc - a);
  return d + (1 - fx) * (cc - d) + (1 - fz) * (b - d);
}

/** Height colours shared by the 2D relief and the 3D terrain: low ground green-brown, high ground pale stone. */
function rampColor(t: number, out: number[]): void {
  const lo = [0.23, 0.29, 0.18];
  const mid = [0.45, 0.4, 0.3];
  const hi = [0.86, 0.84, 0.8];
  const k = t < 0.5 ? t * 2 : (t - 0.5) * 2;
  const [a, b] = t < 0.5 ? [lo, mid] : [mid, hi];
  for (let i = 0; i < 3; i++) out[i] = a[i]! + (b[i]! - a[i]!) * k;
}

/** Colours of material slots 0..7 (the slots the original renderer draws). */
const SLOT_COLORS: [number, number, number][] = [
  [196, 160, 92],
  [104, 160, 86],
  [150, 150, 140],
  [128, 106, 176],
  [70, 150, 170],
  [190, 98, 72],
  [214, 186, 70],
  [86, 124, 190],
];
/** A material of 8..254: never sets a layer block bit. */
const NOT_DRAWN_COLOR: [number, number, number] = [217, 70, 239];
/** 255: the original unassigned marker. */
const UNASSIGNED_COLOR: [number, number, number] = [26, 26, 30];

export function slotColor(slot: number): [number, number, number] {
  return slot < 8 ? SLOT_COLORS[slot]! : slot === 255 ? UNASSIGNED_COLOR : NOT_DRAWN_COLOR;
}

export type Background = "relief" | "materials" | "none";

/** The 2D background: one pixel per sample, row 0 = the top of the image = the last terrain row (client max z). */
export function terrainImage(t: TerrainData, mode: Exclude<Background, "none">): MapImage {
  const { side, heights, materials, cell } = t;
  const rgba = new Uint8ClampedArray(side * side * 4);
  const span = t.maxY - t.minY || 1;
  // Light from the image's upper left (client -x, +z), 45° up; slopes exaggerated 2x for legibility.
  const lx = -0.5;
  const ly = 0.7071;
  const lz = 0.5;
  // Height colours and slot colours as lookup tables (a 1025 × 1025 field is a million samples).
  const ramp = new Float32Array(256 * 3);
  const tmp = [0, 0, 0];
  for (let k = 0; k < 256; k++) {
    rampColor(k / 255, tmp);
    ramp[k * 3] = tmp[0]!;
    ramp[k * 3 + 1] = tmp[1]!;
    ramp[k * 3 + 2] = tmp[2]!;
  }
  const slots = new Uint8Array(256 * 3);
  for (let k = 0; k < 256; k++) slots.set(slotColor(k), k * 3);
  const relief = mode === "relief";
  for (let r = 0; r < side; r++) {
    const up = Math.min(r + 1, side - 1) * side;
    const down = Math.max(r - 1, 0) * side;
    const row = r * side;
    const py = side - 1 - r;
    for (let c = 0; c < side; c++) {
      const i = row + c;
      const dx = (heights[row + Math.min(c + 1, side - 1)]! - heights[row + Math.max(c - 1, 0)]!) / cell;
      const dz = (heights[up + c]! - heights[down + c]!) / cell;
      const nx = -dx;
      const nz = -dz;
      const shade = Math.max(0, (nx * lx + ly + nz * lz) / Math.sqrt(nx * nx + 1 + nz * nz));
      const o = (py * side + c) * 4;
      if (relief) {
        const q = Math.min(255, Math.max(0, Math.round(((heights[i]! - t.minY) / span) * 255))) * 3;
        const k = (0.35 + 0.75 * shade) * 255;
        rgba[o] = ramp[q]! * k;
        rgba[o + 1] = ramp[q + 1]! * k;
        rgba[o + 2] = ramp[q + 2]! * k;
      } else {
        const q = materials[i]! * 3;
        const k = 0.55 + 0.55 * shade;
        rgba[o] = slots[q]! * k;
        rgba[o + 1] = slots[q + 1]! * k;
        rgba[o + 2] = slots[q + 2]! * k;
      }
      rgba[o + 3] = 255;
    }
  }
  return { width: side, height: side, rgba };
}

/** Per-sample RGB (0..255) of the material slots, for the 3D terrain. */
export function materialColors(t: TerrainData): Uint8Array {
  const out = new Uint8Array(t.side * t.side * 3);
  const slots = new Uint8Array(256 * 3);
  for (let k = 0; k < 256; k++) slots.set(slotColor(k), k * 3);
  for (let i = 0; i < t.materials.length; i++) {
    const q = t.materials[i]! * 3;
    out[i * 3] = slots[q]!;
    out[i * 3 + 1] = slots[q + 1]!;
    out[i * 3 + 2] = slots[q + 2]!;
  }
  return out;
}
