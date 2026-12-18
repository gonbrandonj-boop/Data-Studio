// A copy of a stamp that stays linked to it: the rows it made, each with the values it was put down with (its base).
// What differs from the base now is the copy's own change. When the stamp gets a new version, each value the copy has
// not changed takes the new version's; one it changed keeps the copy's. The rule (LINK_RULE) is shown in the panel. Pure.

import type { MapOp } from "../../../lib/legacy/mapEditApi.ts";
import type { Kind } from "../shapes.ts";
import type { RowsEdit } from "../tools/serverRows.ts";
import { layerOf, setOp, type ClientRow, type Rec, type ServerRow } from "./stampRows.ts";

export const LINK_RULE =
  "A linked copy may change any value of its rows: a place, a height, a monster, a level. Those values stay its own, listed under it. " +
  "Every value it has not changed follows the stamp when the stamp is saved again. Rows are not added to or taken out of a copy: " +
  "a copy whose rows were taken out, or whose stamp now has other rows, points or monsters, is cut from the stamp and stays as it is.";

/** The rows a copy made, each with its base values and `seen`: the row as the copy last knew it (its list or layer
 *  and file, and every value, as it was put down, followed or saved to its stamp), to find it again by. A copy kept
 *  before `seen` was added is found by its base. */
export interface CopyRows {
  server: (ServerRow & { row: number; seen?: Rec })[];
  client: (ClientRow & { row: number; seen?: Rec })[];
}

/** A copy's rows as they are now; null where a row is not there any more. */
export interface NowRows { server: (ServerRow | null)[]; client: (ClientRow | null)[] }

export interface OwnChange { what: string; key: string; base: string; now: string }

/** Whether two cells hold the same value: numbers to a ten-thousandth of their size. */
export function same(a: string | undefined, b: string | undefined): boolean {
  if (a === b) return true;
  const x = Number(a), y = Number(b);
  return a !== undefined && b !== undefined && a.trim() !== "" && b.trim() !== "" && Number.isFinite(x) && Number.isFinite(y) && Math.abs(x - y) <= 1e-4 * Math.max(1, Math.abs(x));
}

const NAMES: Record<string, string> = { monster_areas: "Monster area", npcs: "NPC", portals: "Portal", respawn_areas: "Respawn area", ladders: "Ladder", named_areas: "Named area" };
const CLIENT: Record<string, string> = { place: "Model", objects: "Object", effects: "Effect", sounds: "Sound", portals: "Client portal", npcs: "Client NPC" };

const diff = (what: string, base: Rec, now: Rec): OwnChange[] =>
  Object.keys(base).filter((k) => !same(base[k], now[k])).map((key) => ({ what, key, base: base[key]!, now: now[key] ?? "" }));

/** A row as a copy knows it: its values, and under "@" keys what it is (list, layer, file), which must stay the same. */
export const serverSeen = (r: ServerRow): Rec => ({ ...r.fields, "@list": r.list });
export const clientSeen = (r: ClientRow): Rec => ({ ...r.values, "@layer": layerOf(r), "@name": r.name });

/** How much of `seen` row `r` still is (0 to 1); -1 when it is another kind of row or names another file. */
export function likeness(seen: Rec, r: Rec): number {
  const keys = Object.keys(seen);
  if (keys.some((k) => k.startsWith("@") && seen[k] !== r[k])) return -1;
  const values = keys.filter((k) => !k.startsWith("@"));
  return values.length ? values.filter((k) => same(seen[k], r[k])).length / values.length : 1;
}

/** More than this much of a row must be as the copy knew it for the copy to keep it. shortcut: a row the copy changed in
 *  half or more of its values since it was last followed is taken for another; a stored row identity would be exact. */
const LEAST_LIKENESS = 0.5;

/** Which row of `rows` (the list as it is now) is the one the copy knew as `seen` at `at`: the likest that no other row
 *  of the copy holds (`taken`), the nearest to `at` of equals, `at` itself first; null when none is like enough. */
export function located(seen: Rec, at: number, rows: readonly (Rec | null)[], taken: ReadonlySet<number>): number | null {
  let best = -1, bestAt = -1;
  rows.forEach((r, i) => {
    if (!r || taken.has(i)) return;
    const l = likeness(seen, r);
    if (l > best || (l === best && Math.abs(i - at) < Math.abs(bestAt - at))) [best, bestAt] = [l, i];
  });
  return best > LEAST_LIKENESS ? bestAt : null;
}

/** How the rows of a map are read to find a copy's rows again. The lists are read only for a row that is not as the
 *  copy left it. */
export interface Reader {
  /** Every row of server list `list`, its values only, by row. */
  serverList: (list: Kind) => Promise<(Rec | null)[]>;
  serverRow: (list: Kind, row: number) => Promise<ServerRow | null>;
  /** Every row of the client's layer `layer` (as `layerOf`). */
  clientList: (layer: string) => (ClientRow | null)[];
}

/** The copy's rows where they are now: a row not as the copy left it (rows taken out before it moved it up, or another
 *  row moved in) is looked for in its list and the copy re-pointed at it. Why the copy is cut when one is not found. */
export async function relocated(base: CopyRows, now: NowRows, read: Reader): Promise<{ base: CopyRows; now: NowRows; moved: boolean } | string> {
  const out = { server: [...base.server], client: [...base.client] }, at = { server: [...now.server], client: [...now.client] };
  const taken = new Map<string, Set<number>>(), takenOf = (k: string) => taken.get(k) ?? taken.set(k, new Set()).get(k)!;
  const seenS = base.server.map((b) => b.seen ?? serverSeen(b)), seenC = base.client.map((b) => b.seen ?? clientSeen(b));
  const stayS = base.server.map((_, i) => !!now.server[i] && likeness(seenS[i]!, serverSeen(now.server[i]!)) === 1);
  const stayC = base.client.map((_, i) => !!now.client[i] && likeness(seenC[i]!, clientSeen(now.client[i]!)) === 1);
  base.server.forEach((b, i) => stayS[i] && takenOf(b.list).add(b.row));
  base.client.forEach((b, i) => stayC[i] && takenOf(layerOf(b)).add(b.row));
  let moved = false;
  const lists = new Map<Kind, (Rec | null)[]>();
  for (const [i, b] of base.server.entries()) {
    if (stayS[i]) continue;
    const list = lists.get(b.list) ?? (await read.serverList(b.list));
    lists.set(b.list, list);
    const row = located(seenS[i]!, b.row, list.map((r) => r && { ...r, "@list": b.list }), takenOf(b.list));
    const found = row === null ? null : row === b.row ? now.server[i] ?? null : await read.serverRow(b.list, row);
    if (row === null || !found) return `${NAMES[b.list]} ${b.row} is not there any more`;
    takenOf(b.list).add(row);
    if (row !== b.row) [out.server[i], at.server[i], moved] = [{ ...b, row }, found, true];
  }
  for (const [i, b] of base.client.entries()) {
    if (stayC[i]) continue;
    const list = read.clientList(layerOf(b));
    const row = located(seenC[i]!, b.row, list.map((r) => r && clientSeen(r)), takenOf(layerOf(b)));
    if (row === null || !list[row]) return `${CLIENT[b.layer]} ${b.row} of the client's map is not there any more, or names another file`;
    takenOf(layerOf(b)).add(row);
    if (row !== b.row) [out.client[i], at.client[i], moved] = [{ ...b, row }, list[row]!, true];
  }
  return { base: out, now: at, moved };
}

/** Why a copy is cut from its stamp as it is now, or null: a row is gone, or is not of its kind any more. */
export function brokenLink(base: CopyRows, now: NowRows): string | null {
  for (const [i, b] of base.server.entries()) {
    const n = now.server[i];
    if (!n || n.list !== b.list) return `${NAMES[b.list]} ${b.row} is not there any more`;
    if ((n.nested?.rows.length ?? 0) !== (b.nested?.rows.length ?? 0)) return `${NAMES[b.list]} ${b.row} has other ${b.nested?.key ?? "rows"} than it was put down with`;
  }
  for (const [i, b] of base.client.entries()) {
    const n = now.client[i];
    if (!n || n.layer !== b.layer || n.name !== b.name) return `${CLIENT[b.layer]} ${b.row} of the client's map is not there any more, or names another file`;
  }
  return null;
}

/** Every value of the copy that is not as it was put down. */
export function ownChanges(base: CopyRows, now: NowRows): OwnChange[] {
  const out: OwnChange[] = [];
  base.server.forEach((b, i) => {
    const n = now.server[i];
    if (!n) return;
    out.push(...diff(`${NAMES[b.list]} ${b.row}`, b.fields, n.fields));
    b.nested?.rows.forEach((r, k) => out.push(...diff(`${NAMES[b.list]} ${b.row}, ${b.nested!.key} ${k}`, r, n.nested?.rows[k] ?? {})));
  });
  base.client.forEach((b, i) => {
    const n = now.client[i];
    if (n) out.push(...diff(`${CLIENT[b.layer]} ${b.row}`, b.values, n.values));
  });
  return out;
}

/** The values of `next` for the keys the copy has kept as they were put down (`base` and `now` the same) and the new
 *  version changes; the copy's own values stay. */
function followed(base: Rec, now: Rec, next: Rec): Rec {
  return Object.fromEntries(Object.entries(next).filter(([k, v]) => same(base[k], now[k]) && !same(v, now[k])));
}

const fieldEdits = (r: Rec) => Object.entries(r).map(([key, text]) => ({ path: [key], text }));

/** What brings the copy up to a new version of its stamp (`next`: that version landed where the copy is): the server's
 *  set parts, the client's set edits, and the copy's new base. Refused in words, the copy then cut, when its rows are
 *  not those of the new version. */
export function followedBy(base: CopyRows, now: NowRows, next: { server: ServerRow[]; client: ClientRow[] }): { parts: RowsEdit[]; ops: MapOp[]; base: CopyRows } | string {
  const broken = brokenLink(base, now);
  if (broken) return broken;
  if (next.server.length !== base.server.length || next.client.length !== base.client.length) return "The stamp now has other rows than this copy";
  const parts: RowsEdit[] = [], ops: MapOp[] = [], seenS: Rec[] = [], seenC: Rec[] = [];
  for (const [i, b] of base.server.entries()) {
    const n = now.server[i]!, x = next.server[i]!;
    if (x.list !== b.list || (x.nested?.rows.length ?? 0) !== (b.nested?.rows.length ?? 0)) return "The stamp now has other rows, points or monsters than this copy";
    const own = followed(b.fields, n.fields, x.fields);
    seenS.push(serverSeen({ ...n, fields: { ...n.fields, ...own } }));
    if (Object.keys(own).length) parts.push({ kind: "set", row: [b.list as Kind, b.row], edits: fieldEdits(own) });
    x.nested?.rows.forEach((r, k) => {
      const set = followed(b.nested!.rows[k]!, n.nested!.rows[k]!, r);
      if (Object.keys(set).length) parts.push({ kind: "set", row: [b.list, b.row, x.nested!.key, k], edits: fieldEdits(set) });
    });
  }
  for (const [i, b] of base.client.entries()) {
    const n = now.client[i]!, x = next.client[i]!;
    if (x.layer !== b.layer || x.name !== b.name) return "The stamp now names other files than this copy";
    const list = b.layer === "place" ? `place${b.list}` : b.layer;
    const set = followed(b.values, n.values, x.values), op = setOp(list, b.row, set);
    seenC.push(clientSeen({ ...n, values: { ...n.values, ...set } }));
    if (op) ops.push(op);
  }
  return {
    parts,
    ops,
    base: {
      server: next.server.map((x, i) => ({ ...x, row: base.server[i]!.row, seen: seenS[i] })),
      client: next.client.map((x, i) => ({ ...x, row: base.client[i]!.row, seen: seenC[i] })),
    },
  };
}

/** The map's selection of a copy's rows. */
export const copyPicks = (base: CopyRows) => [
  ...base.server.map((r) => ({ half: "server" as const, list: r.list, row: r.row })),
  ...base.client.map((r) => ({ half: "client" as const, layer: layerOf(r), row: r.row })),
];
