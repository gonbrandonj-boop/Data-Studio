// Both halves of a portal or an NPC: the server map's row and the client's world\<n>.wld row the game takes for one
// thing (studio-art world_facts.rs, measured on real maps). Portals pair by row: the client sends the server its portal's
// row. NPCs pair by type and id: the only one of its kind on each side, else the one within NPC_NEAR of the server's
// first point; of several that near (a copy stands two steps beside what it was copied from), the nearest, when it is
// nearer than the next by more than SAME. Pairs are found once, on the halves as the page first had them; a half moved since then is offered to its
// other half by the same step. Pure, so the UI tests read it.

import type { ServerMapView } from "../../lib/api.ts";
import type { MapOp, ServerNpc } from "../../lib/legacy/mapEditApi.ts";
import type { WorldDoc } from "../world/mapModel.ts";

export interface Pos { x: number; y: number; z: number }
export type PairKind = "portals" | "npcs";
/** One thing's two rows, and where each was when the pair was found. */
export interface Pair { kind: PairKind; server: number; client: number; server0: Pos; client0: Pos }

/** The NPC distance of world_facts.rs. */
const NPC_NEAR = 2;
/** Less than this apart counts as the same place: the server keeps whole steps. */
const SAME = 0.5;

const finite = (p: Pos | null): p is Pos => !!p && Number.isFinite(p.x) && Number.isFinite(p.y) && Number.isFinite(p.z);
const flat = (a: Pos, b: Pos) => Math.hypot(a.x - b.x, a.z - b.z);
const minus = (a: Pos, b: Pos): Pos => ({ x: a.x - b.x, y: a.y - b.y, z: a.z - b.z });

/** Where a server row stands: a portal's point, an NPC's first point; null without numbers. */
export function serverAt(view: ServerMapView, kind: PairKind, row: number): Pos | null {
  const m = kind === "portals" ? view.portals[row] : view.npcs[row];
  const p = m && m.x !== null && m.y !== null && m.z !== null ? { x: m.x, y: m.y, z: m.z } : null;
  return finite(p) ? p : null;
}

/** Where a client row stands: a portal box's middle, an NPC's place; null without one. */
export function clientAt(doc: WorldDoc, kind: PairKind, row: number): Pos | null {
  if (kind === "npcs") {
    const p = doc.npcs[row]?.position ?? null;
    return finite(p) ? p : null;
  }
  const b = doc.portals[row];
  const p = b ? { x: (b.minimum.x + b.maximum.x) / 2, y: b.minimum.y, z: (b.minimum.z + b.maximum.z) / 2 } : null;
  return finite(p) ? p : null;
}

/** The pairs of the server map `view` and the client's file `doc`. */
export function pairsOf(view: ServerMapView, doc: WorldDoc): Pair[] {
  const out: Pair[] = [];
  const add = (kind: PairKind, server: number, client: number) => {
    const s = serverAt(view, kind, server), c = clientAt(doc, kind, client);
    if (s && c) out.push({ kind, server, client, server0: s, client0: c });
  };
  for (let i = 0; i < Math.min(view.portals.length, doc.portals.length); i++) add("portals", i, i);
  const sameKind = <T,>(rows: readonly T[], is: (r: T) => boolean) => rows.flatMap((r, i) => (is(r) ? [i] : []));
  view.npcs.forEach((n, s) => {
    const theirs = sameKind(doc.npcs, (c) => c.type === n.kind && c.id === n.id);
    const ours = sameKind(view.npcs, (o) => o.kind === n.kind && o.id === n.id);
    const at = serverAt(view, "npcs", s);
    const far = (c: number) => { const p = clientAt(doc, "npcs", c); return p && at ? flat(p, at) : Infinity; };
    // A client row is this one's only when no other server NPC of the kind stands nearer to it (of two as near, the
    // first): two server rows never take the same client row, so a copy with no client row of its own has none.
    const mine = (c: number) => {
      const p = clientAt(doc, "npcs", c);
      if (!p) return false;
      const away = (o: number) => { const q = serverAt(view, "npcs", o); return q ? flat(p, q) : Infinity; };
      return ours.every((o) => o === s || away(o) > away(s) || (away(o) === away(s) && o > s));
    };
    const near = theirs.filter((c) => far(c) <= NPC_NEAR && mine(c)).sort((a, b) => far(a) - far(b));
    const nearest = near.length === 1 || (near.length > 1 && far(near[1]!) - far(near[0]!) > SAME) ? near[0] : undefined;
    const client = theirs.length === 1 && ours.length === 1 ? theirs[0] : nearest;
    if (client !== undefined) add("npcs", s, client);
  });
  return out;
}

/** The server NPC `row` as a client NPC's edit names it (`MapOp` `removeRow`, `withServer`); null without a place. */
export function serverNpc(view: ServerMapView, row: number): ServerNpc | null {
  const n = view.npcs[row], at = serverAt(view, "npcs", row);
  return n && at ? { kind: n.kind, id: n.id, x: at.x, z: at.z } : null;
}

/** Why the client's edits `ops` are not saved yet; null when they can be. An NPC leaves the middle of the client's
 *  list only in a save that changes the server map's rows with it (the owner's rule, QUESTIONS.md 13): each such edit
 *  names the server's NPC that went in its step, and `view`, the server's map as it is saved, must no longer hold it
 *  (of two of a kind taken out at one place, neither). A server row put back since, by an Undo of its half alone,
 *  holds the save. The NPC is known again by its type, its id and its place: one put back and then moved away is
 *  another NPC to this check (ROADMAP.md, gap 100). */
export function serverStillHolds(ops: readonly MapOp[], view: ServerMapView): string | null {
  const left = view.npcs.map((_, row) => serverNpc(view, row));
  for (const op of ops) {
    if (op.op !== "removeRow" || !op.withServer) continue;
    const w = op.withServer;
    // An NPC of that type and id with no place cannot be told from the one that went: the save waits for it.
    const unplaced = view.npcs.findIndex((n, at) => n.kind === w.kind && n.id === w.id && !left[at]);
    if (unplaced >= 0)
      return `NPC ${op.row} of the client's map (type ${w.kind}, id ${w.id}) was taken out together with its row of the server's map, and the server's map holds an NPC of that type and id with no place, its row ${unplaced}: it cannot be told whether it is that one, so the client's map was not saved. Give that row a place or delete it on the server's map; then save`;
    const row = left.findIndex((n) => !!n && n.kind === w.kind && n.id === w.id && Math.abs(n.x - w.x) < SAME && Math.abs(n.z - w.z) < SAME);
    if (row < 0) continue;
    return `NPC ${op.row} of the client's map (type ${w.kind}, id ${w.id}) was taken out together with its row of the server's map, and the server's map still holds that NPC, as its row ${row}. An NPC leaves the middle of the client's list only with its server row, so the client's map was not saved. Undo until the NPC is back on both maps, or delete it on the server's map again; then save`;
  }
  return null;
}

/** What the other half of the row `row` (of `side`) needs to move by to keep the step its half made since the pair was
 *  found; null when it has none, or both moved alike. */
export function offerOf(pairs: readonly Pair[], view: ServerMapView, doc: WorldDoc, side: "server" | "client", kind: PairKind, row: number): { pair: Pair; by: Pos } | null {
  const pair = pairs.find((p) => p.kind === kind && p[side] === row);
  if (!pair) return null;
  const s = serverAt(view, kind, pair.server), c = clientAt(doc, kind, pair.client);
  if (!s || !c) return null;
  const moved = side === "server" ? minus(s, pair.server0) : minus(c, pair.client0);
  const other = side === "server" ? minus(c, pair.client0) : minus(s, pair.server0);
  const by = minus(moved, other);
  return Math.hypot(by.x, by.z) < SAME ? null : { pair, by };
}
