// A copy pasted on another map: the rows of both halves as a stamp keeps them (stampRows.ts), each with the group of
// the thing it is a half of (a portal, NPC or ladder and its other half), and the checks of every row against the map
// it goes to: the files its client has (with the textures a model or effect draws with), the maps, monsters and NPCs
// that are there, and the map's size. A row refused
// takes its other half with it. Pure: the reading is useMapTools' and stampRead.ts.

import type { Pair } from "../halves.ts";
import type { Body, ClientRow, ServerRow } from "../stamps/stampRows.ts";
import type { Picked } from "./picked.ts";

/** A row with the group of its thing: both halves of a portal, NPC or ladder have the same one. */
export interface Grouped { group: string }
export interface CrossBody { server: (ServerRow & Grouped)[]; client: (ClientRow & Grouped)[] }

/** The thing a pick is a half of. Portals and ladders pair by their row (a ladder with the client's object of its
 *  row), NPCs as halves.ts pairs them; anything else is a group of its own. */
export function groupOf(p: Picked, npcs: readonly Pair[]): string {
  if (p.half === "server") {
    if (p.list === "portals" || p.list === "ladders") return `${p.list}:${p.row}`;
    const pair = p.list === "npcs" ? npcs.find((q) => q.kind === "npcs" && q.server === p.row) : undefined;
    return pair ? `npcs:${pair.server}` : `server:${p.list}:${p.row}`;
  }
  if (p.layer === "portals") return `portals:${p.row}`;
  if (p.layer === "objects") return `ladders:${p.row}`;
  const pair = p.layer === "npcs" ? npcs.find((q) => q.kind === "npcs" && q.client === p.row) : undefined;
  return pair ? `npcs:${pair.server}` : `client:${p.layer}:${p.row}`;
}

/** What the map a copy goes to has. A null part is not known there, and is not checked. */
export interface There {
  /** Its side, in steps. */
  size: number;
  /** The maps of its client and server, by number. */
  maps: ReadonlySet<number> | null;
  /** Monster ids and NPC keys (`type << 16 | id`) its game names. */
  monsters: ReadonlySet<number> | null;
  npcs: ReadonlySet<number> | null;
  /** The file names of its client by the list they go in (`place0`..`place6`, `objects`, `sounds`), lower case. */
  files: Readonly<Record<string, ReadonlySet<string> | null>>;
  /** How many effect sequences its effect file has. */
  sequences: number | null;
  /** The texture files its client lacks for a model (`textureKey`) or an effect sequence (`effect:<n>`); a key not
   *  there is not checked. */
  textures?: ReadonlyMap<string, readonly string[]>;
}

/** The key of a client row's model or effect in `There.textures`. */
export const textureKey = (r: Pick<ClientRow, "layer" | "list" | "name">): string =>
  r.layer === "effects" ? `effect:${Number(r.name)}` : `${r.layer === "place" ? `place${r.list}` : r.layer}:${r.name.toLowerCase()}`;

export const npcKey = (type: number, id: number) => ((type & 0xff) << 16) | (id & 0xffff);

const SERVER_NAMES: Record<string, string> = { monster_areas: "monster area", npcs: "NPC", portals: "portal", respawn_areas: "respawn area", ladders: "ladder", named_areas: "named area" };
const CLIENT_NAMES: Record<string, string> = { place: "placement", objects: "object", effects: "effect", sounds: "sound", portals: "portal", npcs: "NPC" };
/** The cells that hold a place on this map; a portal's `to_x`/`toX` is on the map it leads to. */
const ACROSS = ["x", "x0", "x1", "minX", "maxX"], DOWN = ["z", "z0", "z1", "minZ", "maxZ"];

const numberOf = (t: string | undefined) => (t === undefined || t.trim() === "" ? NaN : Number(t));
/** The monster ids and NPC keys a body names, to ask the map's game for. */
export function idsOf(body: CrossBody): { monsters: number[]; npcs: number[] } {
  const monsters = new Set<number>(), npcs = new Set<number>();
  for (const r of body.server) {
    if (r.list === "monster_areas") for (const m of r.nested?.rows ?? []) if (numberOf(m.mob_id) > 0) monsters.add(numberOf(m.mob_id));
    if (r.list === "npcs" && Number.isFinite(numberOf(r.fields.type)) && Number.isFinite(numberOf(r.fields.id))) npcs.add(npcKey(numberOf(r.fields.type), numberOf(r.fields.id)));
  }
  for (const r of body.client) if (r.layer === "npcs" && Number.isFinite(numberOf(r.values.type))) npcs.add(npcKey(numberOf(r.values.type), numberOf(r.values.id)));
  return { monsters: [...monsters], npcs: [...npcs] };
}

/** Why a value set of a row stands off a map of side `size`, or null. */
function offMap(values: readonly Record<string, string>[], size: number): string | null {
  for (const v of values)
    for (const [k, t] of Object.entries(v)) {
      const n = numberOf(t);
      if (!(ACROSS.includes(k) || DOWN.includes(k)) || !Number.isFinite(n)) continue;
      if (n < 0 || n > size) return `it would stand off the map (${k} ${Math.round(n)}, the map is ${size} wide)`;
    }
  return null;
}

/** Why a server row (landed) cannot go on the map `there`, or null. */
export function serverWhy(r: ServerRow, there: There): string | null {
  const off = offMap([r.fields, ...(r.nested?.rows ?? [])], there.size);
  if (off) return off;
  if (r.list === "portals" && there.maps && !there.maps.has(numberOf(r.fields.map))) return `it leads to map ${r.fields.map ?? "?"}, which this client and its server do not have`;
  if (r.list === "npcs" && there.npcs && !there.npcs.has(npcKey(numberOf(r.fields.type), numberOf(r.fields.id)))) return `NPC ${r.fields.type ?? "?"}/${r.fields.id ?? "?"} is not in this game's NPC list`;
  if (r.list === "monster_areas" && there.monsters) {
    const gone = (r.nested?.rows ?? []).map((m) => numberOf(m.mob_id)).filter((id) => id > 0 && !there.monsters!.has(id));
    if (gone.length) return `monster ${gone.join(", ")} is not in this game's monster list`;
  }
  return null;
}

/** Why a client row (landed) cannot go on the map `there`, or null. */
export function clientWhy(r: ClientRow, there: There): string | null {
  const off = offMap([r.values], there.size);
  if (off) return off;
  const list = r.layer === "place" ? `place${r.list}` : r.layer, files = there.files[list];
  if (files && !files.has(r.name.toLowerCase())) return `this client has no ${r.layer === "sounds" ? "sound" : "model"} ${r.name}`;
  if (r.layer === "effects" && there.sequences !== null && !(numberOf(r.name) < there.sequences)) return `this map's effect file has no sequence ${r.name} (it has ${there.sequences})`;
  const lacking = there.textures?.get(textureKey(r));
  if (lacking?.length) return `this client has no ${lacking.length === 1 ? "texture" : "textures"} ${lacking.join(", ")} that it draws with`;
  if (r.layer === "portals" && there.maps && !there.maps.has(numberOf(r.values.map))) return `it leads to map ${r.values.map ?? "?"}, which this client and its server do not have`;
  if (r.layer === "npcs" && there.npcs && !there.npcs.has(npcKey(numberOf(r.values.type), numberOf(r.values.id)))) return `NPC ${r.values.type ?? "?"}/${r.values.id ?? "?"} is not in this game's NPC list`;
  return null;
}

/** The rows of `body` (landed) that go on the map `there`, and the words of each refused, with the other halves it
 *  takes. */
export function checked(body: CrossBody, there: There): { keep: CrossBody; refused: string[] } {
  const refused: string[] = [], out = new Set<string>();
  body.server.forEach((r) => {
    const why = serverWhy(r, there);
    if (why) (out.add(r.group), refused.push(`The ${SERVER_NAMES[r.list] ?? r.list} of the server: ${why}`));
  });
  body.client.forEach((r) => {
    const why = clientWhy(r, there);
    if (why) (out.add(r.group), refused.push(`The client's ${CLIENT_NAMES[r.layer] ?? r.layer}${r.name && r.layer !== "portals" && r.layer !== "npcs" ? ` ${r.name}` : ""}: ${why}`));
  });
  const halves = [...body.server.filter((r) => out.has(r.group) && !serverWhy(r, there)), ...body.client.filter((r) => out.has(r.group) && !clientWhy(r, there))].length;
  if (halves) refused.push(`${halves} other half${halves === 1 ? "" : "s"} of these go${halves === 1 ? "es" : ""} with them`);
  return { keep: { server: body.server.filter((r) => !out.has(r.group)), client: body.client.filter((r) => !out.has(r.group)) }, refused };
}

/** The models and effects of `body` (the rows kept) drawn with textures whose textures this map could not check: the
 *  lookup failed even when asked again. Each named once. */
export function texturesUnchecked(body: CrossBody, there: There): string[] {
  const drawn = body.client.filter((r) => r.layer === "place" || r.layer === "objects" || r.layer === "effects");
  const names = drawn.filter((r) => !there.textures?.has(textureKey(r))).map((r) => (r.layer === "effects" ? `effect ${r.name}` : r.name));
  return [...new Set(names)];
}

/** The question put to the user before `names` (from texturesUnchecked) are pasted unchecked, or null for none. */
export const uncheckedQuestion = (names: readonly string[]): string | null =>
  names.length
    ? `The textures of ${names.length === 1 ? "this" : "these"} could not be checked on this map, even when asked again:\n\n- ${names.join("\n- ")}\n\nThe client may lack textures they draw with. Paste anyway?`
    : null;

/** `ask` once more when it fails the first time. */
export const askedTwice = <T,>(ask: () => Promise<T>): Promise<T> => ask().catch(() => ask());

/** A body without its groups, as the stamp's rules take it. */
export const plain = (b: CrossBody): Body => ({ server: b.server.map(({ group: _, ...r }) => r), client: b.client.map(({ group: _, ...r }) => r) });

