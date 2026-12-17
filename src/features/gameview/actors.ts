// The monsters and NPCs the game view draws, built from the server map the page holds. The
// studio keeps who each one is (its identity); the tool sees a u32 key, given once per start and never reused. Only the
// 1,024 nearest the camera's target go (the game draws no more at once), chosen again each 40 steps. Lazy:
// loaded with the game view, so its invokes stay out of the startup chunk.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { GameViewActorSource, GameViewPicked, MapBox, NpcRecord } from "../../lib/api.ts";
import { formatCount } from "../../lib/format.ts";
import { standing, type AreaRow } from "../servermap/shapes.ts";

/** The most monsters and NPCs the game draws at once. */
export const MOST = 1024;
/** One server cell: the list is chosen again once the camera's target moves this far. */
export const CELL = 40;
/** The list goes this long after the view settles. */
export const SETTLE = 300;
/** The largest u32 key; past it the page starts the tool again. */
const LAST_KEY = 0xffffffff;

/** What the tool is sent for one monster or NPC (`protocol.rs` `Actor`). */
export type Actor =
  | { key: number; kind: "npc"; type: number; id: number; x: number; y: number; z: number; heading: number }
  | { key: number; kind: "monster"; id: number; x: number; z: number; facing: number };
type Unkeyed = Actor extends infer A ? (A extends Actor ? Omit<A, "key"> : never) : never;

/** The server map a page holds, read at table revision `revision` (taken before the read). */
export interface ActorRows {
  revision: number;
  size: number;
  walls: Uint8Array;
  areas: { box: MapBox; count?: number; monsters: [count: number, id: number][] }[];
  npcs: { x: number | null; y: number | null; z: number | null; angle: number | null; kind: number; id: number; record?: NpcRecord }[];
  hiddenShown?: string;
}

/** One monster or NPC the rows give: who it is, its list and row (`k`: its number in its area), and what the tool gets. */
export interface Candidate { identity: string; list: "npcs" | "monster_areas"; row: number; k: number; actor: Unkeyed }

/** Whether the server places no NPC for `record`, what its NPC table holds for the row (`server_maps/hidden.rs`):
 *  byte 0 is 1, and byte +0x124 is 7 or 8; a record no longer than 0x124 bytes reads there the next record's byte 0, and
 *  the last has none. No record (no table read): shown. */
export function hiddenByServer(record: NpcRecord | null | undefined): boolean {
  if (!record || record[0] !== 1) return false;
  const kind = record[1] ?? record[2] ?? 0;
  return kind === 7 || kind === 8;
}

/** Degrees in a radian as the server holds it (a float widened). */
const DEGREES = 57.295780181884766;
/** An NPC's heading as the server sends it: the file's radians as `-a * DEGREES` in a float, plus 360 once when negative; `(uint16_t)Trunc(angle)`
 *  (NaN and the out of range give INT_MIN); the client then takes it modulo 360. 6.4 rad gives 10, not 354. */
export function heading(angle: number | null): number {
  let a = Math.fround(-Math.fround(angle ?? NaN) * DEGREES);
  if (a < 0) a = Math.fround(a + 360);
  const whole = a >= -2147483648 && a < 2147483648 ? Math.trunc(a) : -2147483648;
  return (whole & 0xffff) % 360;
}

/** A monster's facing for the tool: degrees, 0 toward +z and 90 toward +x, from the studio's own (radians, along (sin, cos)). */
export const facing = (angle: number): number => (angle * 180) / Math.PI;

const bits = new DataView(new ArrayBuffer(4));
/** A number held as its float's 8 hex digits, so no two values read alike; "-" for none. */
function hex(n: number | null | undefined): string {
  if (n === null || n === undefined) return "-";
  bits.setFloat32(0, n);
  return bits.getUint32(0).toString(16).padStart(8, "0");
}

/** Who NPC row `row` is: its row and everything it holds. */
function npcIdentity(rows: ActorRows, row: number): string | null {
  const n = rows.npcs[row];
  if (!n) return null;
  return `npc ${row} ${n.kind} ${n.id} ${[n.x, n.y, n.z, n.angle].map(hex).join(" ")}`;
}

/** Who the `k`-th monster of area row `row` is: its area's row and corners, its mob id and `k`. */
function monsterIdentity(rows: ActorRows, row: number, k: number): string | null {
  const a = rows.areas[row];
  if (!a) return null;
  const corners = [a.box.x0, a.box.y0, a.box.z0, a.box.x1, a.box.y1, a.box.z1].map(hex).join(" ");
  return `monster ${row} ${corners} ${mobOf(a.monsters, k) ?? "-"} ${k}`;
}

/** The mob id of an area's `k`-th monster: its entries' counts in order, as `standing` deals them. */
function mobOf(monsters: ActorRows["areas"][number]["monsters"], k: number): number | null {
  let left = k;
  for (const [count, id] of monsters) {
    if (left < count) return id;
    left -= count;
  }
  return monsters.at(-1)?.[1] ?? null;
}

const fits = (n: number, most: number) => Number.isInteger(n) && n >= 0 && n <= most;
const inside = (rows: ActorRows, x: number, z: number) => x >= 0 && z >= 0 && x < rows.size && z < rows.size;

/** Every monster and NPC the rows give, as the server would place them: an NPC at its first point, none
 *  without one, outside the map or hidden by the server's table (`hidden`); a type, id or mob id past the protocol's u8 or
 *  u16 skipped in words, never cut. `noMonsters`: NPCs only (an old client whose monster table reads differently). */
export function candidates(rows: ActorRows, noMonsters = false): { all: Candidate[]; skipped: string[]; hidden: number } {
  const all: Candidate[] = [], skipped: string[] = [];
  let hidden = 0;
  rows.npcs.forEach((n, row) => {
    const { x, y, z } = n;
    if (x === null || y === null || z === null || !inside(rows, x, z)) return;
    if (!fits(n.kind, 0xff) || !fits(n.id, 0xffff)) return void skipped.push(`NPC row ${row}: type ${n.kind}, id ${n.id} do not fit the game's numbers`);
    if (hiddenByServer(n.record)) return void hidden++;
    all.push({ identity: npcIdentity(rows, row)!, list: "npcs", row, k: 0, actor: { kind: "npc", type: n.kind, id: n.id, x, y, z, heading: heading(n.angle) } });
  });
  if (noMonsters) return { all, skipped, hidden };
  const areas: AreaRow[] = rows.areas.map((a) => ({ box: a.box, count: a.count ?? a.monsters.reduce((sum, m) => sum + m[0], 0), monsters: a.monsters }));
  for (const s of standing(areas, { size: rows.size, bits: rows.walls }).all) {
    const id = rows.areas[s.area]!.monsters[s.entry]?.[1];
    if (id === undefined) continue;
    if (!fits(id, 0xffff)) {
      if (s.k === 0) skipped.push(`Monster area row ${s.area}: mob ${id} does not fit the game's numbers`);
      continue;
    }
    all.push({ identity: monsterIdentity(rows, s.area, s.k)!, list: "monster_areas", row: s.area, k: s.k, actor: { kind: "monster", id, x: s.x, z: s.z, facing: facing(s.angle) } });
  }
  return { all, skipped, hidden };
}

/** The `most` nearest the camera's target `at` (x, z). */
export function nearest(all: readonly Candidate[], at: readonly [number, number], most = MOST): Candidate[] {
  if (all.length <= most) return [...all];
  const far = (c: Candidate) => (c.actor.x - at[0]) ** 2 + (c.actor.z - at[1]) ** 2;
  return all.map((c) => [far(c), c] as const).sort((a, b) => a[0] - b[0]).slice(0, most).map(([, c]) => c);
}

/** Whether rows read at `rows.revision` may go now: none during a draft (`busy`: a drag, or a value typed and not written
 *  yet), and none read before the page's last edit (`revision`, taken before the read: a moved list is dropped). */
export const mayGo = (rows: ActorRows, revision: number, busy: boolean): boolean => !busy && rows.revision === revision;

/** Whether the camera's target moved a server cell since the list was chosen there (none chosen: yes). */
export const moved = (from: readonly [number, number] | null, to: readonly [number, number]): boolean =>
  !from || Math.hypot(to[0] - from[0], to[1] - from[1]) >= CELL;

/** The keys of one start: an identity keeps its key across lists, and a key is never given twice. */
export class Keys {
  private given = new Map<string, number>();
  private last: number;
  constructor(last = 0) {
    this.last = last;
  }
  /** The identity's key; null once every u32 is given (the page starts the tool again then). */
  key(identity: string): number | null {
    const kept = this.given.get(identity);
    if (kept !== undefined) return kept;
    if (this.last >= LAST_KEY) return null;
    this.given.set(identity, ++this.last);
    return this.last;
  }
}

/** The list the tool is sent, and the key-to-candidate table the page keeps for it; null when the keys ran out. */
export function keyed(chosen: readonly Candidate[], keys: Keys): { actors: Actor[]; table: Map<number, Candidate> } | null {
  const actors: Actor[] = [], table = new Map<number, Candidate>();
  for (const c of chosen) {
    const key = keys.key(c.identity);
    if (key === null) return null;
    actors.push({ key, ...c.actor } as Actor);
    table.set(key, c);
  }
  return { actors, table };
}

/** The words while a list is installed. */
export const PLACING = "Placing monsters and NPCs…";
/** An old client whose monster table the game's loader reads otherwise than the studio. */
export const LOOKS_DIFFER = "This client's monster table reads differently in the game's loader, so its monsters are not shown.";

/** What the bar says of the drawn list: how many of how many, and why some are not. */
export function countWords(c: { drawn: number; skipped: number; sent: number; total: number; why: readonly string[] }): string {
  const of = c.total > c.sent ? `${formatCount(c.drawn)} of ${formatCount(c.total)} drawn, the nearest to where you look (the game draws at most ${formatCount(MOST)} at once)` : `${formatCount(c.drawn)} drawn`;
  const not = c.skipped > 0 ? `; ${formatCount(c.skipped)} not drawn${c.why.length ? `: ${c.why.join("; ")}` : ""}` : "";
  return `Monsters and NPCs: ${of}${not}.`;
}

/** A monster template as the tool read it (`protocol.rs` `Looks`). */
interface Looks { id: number; name: string }
/** Whether a template the tool drew is named otherwise (or not at all) by the studio's own reader of the client (`names`,
 *  by mob id). Levels are not compared: the studio's reader has none. A reader that named nothing (its table unread)
 *  compares nothing: no monster is hidden for it. */
export const looksDiffer = (looks: readonly Looks[], names: ReadonlyMap<number, string>): boolean =>
  names.size > 0 && looks.some((l) => names.get(l.id)?.trim() !== l.name.trim());

/** `game-view-actors`: list `list` of start `start` is installed (`actors.rs` `ActorsInstalled`). */
export interface ActorsInstalled { start: number; list: number; drawn: number; skipped: number; why: string[]; looks: Looks[] }

export const sendActors = (start: number, list: number, actors: Actor[]) => invoke<void>("game_view_actors", { start, list, actors });
export const onActors = (cb: (e: ActorsInstalled) => void): Promise<UnlistenFn> => listen<ActorsInstalled>("game-view-actors", (e) => cb(e.payload));
/** The pick with the tool's note (why no monster or NPC can be picked there). */
export const pickNoted = (x: number, y: number) => invoke<GameViewPicked>("game_view_pick", { x, y, notes: true });
/** The old-client page's server map and its walls, a bit for each cell (once per map and source). */
export const actorSource = (archiveId: number, entry: number) => invoke<GameViewActorSource>("game_view_actor_source", { archiveId, entry });
export const actorWalls = (archiveId: number, entry: number) => invoke<ArrayBuffer>("game_view_actor_walls", { archiveId, entry });
