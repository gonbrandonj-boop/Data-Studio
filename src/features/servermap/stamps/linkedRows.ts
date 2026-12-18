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

/** The rows a copy made, each with its base values. */
export interface CopyRows {
  server: (ServerRow & { row: number })[];
  client: (ClientRow & { row: number })[];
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
  const parts: RowsEdit[] = [], ops: MapOp[] = [];
  for (const [i, b] of base.server.entries()) {
    const n = now.server[i]!, x = next.server[i]!;
    if (x.list !== b.list || (x.nested?.rows.length ?? 0) !== (b.nested?.rows.length ?? 0)) return "The stamp now has other rows, points or monsters than this copy";
    const own = followed(b.fields, n.fields, x.fields);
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
    const op = setOp(list, b.row, followed(b.values, n.values, x.values));
    if (op) ops.push(op);
  }
  return {
    parts,
    ops,
    base: { server: next.server.map((x, i) => ({ ...x, row: base.server[i]!.row })), client: next.client.map((x, i) => ({ ...x, row: base.client[i]!.row })) },
  };
}

/** The map's selection of a copy's rows. */
export const copyPicks = (base: CopyRows) => [
  ...base.server.map((r) => ({ half: "server" as const, list: r.list, row: r.row })),
  ...base.client.map((r) => ({ half: "client" as const, layer: layerOf(r), row: r.row })),
];
