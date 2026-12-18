// Both halves on a server map's page: a portal or NPC moved on one side is offered to its other half, by the same step
// (halves.ts). The server half is moved as a drag moves it (whole steps, on the floor); the client half as the 3D view
// moves it, an edit of the tab's client half.

import { useEffect, useMemo, useState } from "react";
import type { ServerMapView } from "../../lib/api";
import type { WorldDoc } from "../world/mapModel";
import { boxShift, moveInTurn } from "../legacy/move3d";
import type { MapDraft } from "../../lib/legacy/mapEditApi";
import type { ClientMap } from "./legacyGround";
import { moved, type Change } from "./shapes";
import { offerOf, pairsOf, type Pair, type PairKind } from "./halves";

const NAMES: Record<PairKind, string> = { portals: "portal", npcs: "NPC" };

interface Props {
  view: ServerMapView | null;
  map: ClientMap | null;
  /** The client's file as read, and with the tab's edits drawn over it. */
  file: WorldDoc | null;
  doc: WorldDoc | null;
  read: string;
  /** The row selected on each side. */
  server: { list: string; row: number } | null;
  client: { layer: string; row: number } | null;
  /** Writes a change of the server row `row` of `list`. */
  writeServer: (spot: { list: "portals" | "npcs"; row: number }, change: Change) => Promise<boolean>;
  editClient: (next: (d: MapDraft) => MapDraft, about: string) => Promise<unknown>;
}

export function useBothHalves({ view, map, file, doc, read, server, client, writeServer, editClient }: Props) {
  // Found once, on the halves as the page first had them both.
  const [pairs, setPairs] = useState<Pair[] | null>(null);
  useEffect(() => {
    if (!pairs && view && file) setPairs(pairsOf(view, file));
  }, [pairs, view, file]);

  const offer = useMemo(() => {
    const found = pairs;
    if (!found || !view || !doc) return null;
    const kindOf = (k: string): PairKind | null => (k === "portals" || k === "npcs" ? k : null);
    const s = server && kindOf(server.list), c = client && kindOf(client.layer);
    const o = s ? offerOf(found, view, doc, "server", s, server.row) : c ? offerOf(found, view, doc, "client", c, client.row) : null;
    if (!o) return null;
    const toClient = !!s;
    const kind = NAMES[o.pair.kind], row = toClient ? o.pair.client : o.pair.server;
    return { ...o, toClient, words: `Its other half, ${kind} ${row} of the ${toClient ? "client's" : "server's"} map, did not move with it.` };
  }, [pairs, view, doc, server, client]);

  /** Moves the other half by the offer's step. */
  const apply = async (): Promise<unknown> => {
    if (!offer || !view || !file) return;
    const { pair, by } = offer;
    if (offer.toClient) {
      const next = pair.kind === "npcs" ? moveInTurn(file, read, { layer: "npcs", row: pair.client }, { dx: by.x, dy: by.y, dz: by.z, turn: 0 }) : boxShift(file, read, pair.client, by);
      return editClient(next, "Its other half was not moved: ");
    }
    if (!map) return;
    const change = moved(view, { list: pair.kind, row: pair.server }, by.x, by.z, map);
    return change && writeServer({ list: pair.kind, row: pair.server }, change);
  };
  return { offer, apply };
}
