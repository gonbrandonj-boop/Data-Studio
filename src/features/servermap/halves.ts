// Both halves of a portal or an NPC: the server map's row and the client's world\<n>.wld row the game takes for one
// thing (studio-art world_facts.rs, measured on real maps). Portals pair by row: the client sends the server its portal's
// row. NPCs pair by type and id: the only one of its kind on each side, else the one within NPC_NEAR of the server's
// first point. Pairs are found once, on the halves as the page first had them; a half moved since then is offered to its
// other half by the same step. Pure, so the UI tests read it.

import type { ServerMapView } from "../../lib/api.ts";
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
    const near = at ? theirs.filter((c) => { const p = clientAt(doc, "npcs", c); return !!p && flat(p, at) <= NPC_NEAR; }) : [];
    const client = theirs.length === 1 && ours.length === 1 ? theirs[0] : near.length === 1 ? near[0] : undefined;
    if (client !== undefined) add("npcs", s, client);
  });
  return out;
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
