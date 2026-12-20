// The stamps of a map's 3D page: what is chosen saved as a stamp of both halves (or as a new version of one), a stamp
// put down on the ground, the copies of this map that stay linked to their stamp, and a .glb or .obj made into a model of the
// client's change list. Every write goes through the map's tools (useMapTools' `write`): one undo step of each half.

import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage, type ServerMapView } from "../../../lib/api";
import { importedWords, pickAndImport } from "./importModel";
import type { MapDraft, MapOp } from "../../../lib/legacy/mapEditApi";
import type { MapRef } from "../../../lib/legacy/worldApi";
import { STAMPS_CHANGED, stampsApi, stampsChanged, type LinkedCopy, type Stamp } from "../../../lib/legacy/stampsApi";
import type { WorldDoc } from "../../world/mapModel";
import type { Layer } from "../shapes";
import { boundsOf, spotOf, withHalves, type Picked } from "../tools/picked";
import { countOf, type RowsEdit } from "../tools/serverRows";
import { clientCounts, clientRow, notStamped } from "./clientValues";
import { joinedFrom } from "../tools/clientRows";
import { brokenLink, clientSeen, copyPicks, followedBy, ownChanges, relocated, serverSeen, type CopyRows, type NowRows, type Reader } from "./linkedRows";
import { listRecs, serverRow, serverRows } from "./stampRead";
import { shown } from "../../../lib/keyBindings";
import { KINDS } from "../library/library";
import { kindFiles } from "../library/kindFiles";
import { checked, checkedWords, groupsOf, needsOf, needsWords, type Group, type Thing } from "./prefab";
import { clientEdits, landed, landedServer, layerOf, relative, serverParts, unlanded, unpairedStamp, type Body, type ClientRow, type Floor, type ServerRow, type Spot } from "./stampRows";

export interface StampArgs {
  map: MapRef;
  view: ServerMapView | null;
  layers: Layer[];
  floor: Floor | null;
  doc: WorldDoc | null;
  /** The SHA-256 of the client's map as read. */
  read: string;
  picks: Picked[];
  choose: (p: Picked[]) => void;
  ready: () => boolean;
  write: (parts: RowsEdit[], next: ((d: MapDraft) => MapDraft) | null, about: string) => Promise<boolean>;
  say: (words: string) => void;
  announce: (words: string) => void;
}

const SERVER_KINDS = ["monster_areas", "npcs", "portals", "respawn_areas", "ladders", "named_areas"] as const;
const newest = (s: Stamp) => s.versions[s.versions.length - 1]?.rows ?? null;
type Plan = { cut: LinkedCopy } | { parts: RowsEdit[]; ops: MapOp[]; copy: LinkedCopy };
const words = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** The pick (0 to 1) that chooses monster `id` again from `rows`, else one at random. */
const sameMonster = (rows: readonly { mob_id?: string }[] | undefined, id: string | undefined) => {
  const at = rows?.findIndex((r) => r.mob_id === id) ?? -1;
  return () => (at >= 0 && rows ? (at + 0.5) / rows.length : Math.random());
};

export function useStamps(a: StampArgs) {
  const latest = useRef(a);
  latest.current = a;
  const [stamps, setStamps] = useState<Stamp[]>([]);
  const [copies, setCopies] = useState<LinkedCopy[]>([]);
  const { tableId, archiveId, entry } = a.map;

  const reload = useCallback(async () => {
    const m = { tableId, archiveId, entry };
    try {
      const [s, c] = await Promise.all([stampsApi.list(m), stampsApi.linked(m)]);
      setStamps(s);
      setCopies(c);
      return { stamps: s, copies: c };
    } catch (e) {
      latest.current.say(`The stamps cannot be read: ${errorMessage(e)}`);
      return null;
    }
  }, [tableId, archiveId, entry]);

  // ---- the rows of a map, now ----
  const nowOf = async (rows: CopyRows): Promise<NowRows> => {
    const l = latest.current;
    const server = await serverRows(l.map.tableId, rows.server);
    const client = rows.client.map((r) => (l.doc ? clientRow(l.doc, layerOf(r), r.row) : null));
    return { server, client };
  };

  /** A copy's rows found where they are now (re-pointed when rows before them were taken out), or why it is cut. */
  const locate = async (rows: CopyRows) => {
    const l = latest.current, doc = l.doc, counts = doc ? clientCounts(doc) : {};
    const read: Reader = {
      serverList: (list) => listRecs(l.map.tableId, list),
      serverRow: (list, row) => serverRow(l.map.tableId, list, row),
      clientList: (layer) => (doc ? Array.from({ length: counts[layer] ?? 0 }, (_, i) => clientRow(doc, layer, i)) : []),
    };
    return relocated(rows, await nowOf(rows), read);
  };

  // ---- saving ----
  /** What is chosen, with the other halves of its portals, NPCs and ladders, as a stamp's rows. */
  const bodyOfPicks = async (): Promise<Body | string> => {
    const l = latest.current;
    if (!l.view || l.picks.length === 0) return `Choose what goes in the stamp first: click things, or mark a box with Select (${shown("select")})`;
    const all = l.doc ? withHalves(l.picks, l.view, l.doc) : l.picks;
    const middle = boundsOf(all.map((p) => spotOf(p, l.layers, l.doc)));
    if (!middle) return "What is chosen has no place on the map";
    const at: Spot = { x: middle.x, y: l.floor?.(middle.x, middle.z, Infinity) ?? middle.y, z: middle.z };
    const order = (p: Picked) => (p.half === "server" ? `${p.list}:${String(p.row).padStart(9, "0")}` : `${p.layer}:${String(p.row).padStart(9, "0")}`);
    const sorted = [...all].sort((x, y) => order(x).localeCompare(order(y)));
    const left = [...new Set(sorted.flatMap((p) => (p.half === "client" ? [notStamped(p.layer)] : [])).filter((w): w is string => !!w))];
    const read = await serverRows(l.map.tableId, sorted.flatMap((p) => (p.half === "server" ? [{ list: p.list, row: p.row }] : [])));
    const server: ServerRow[] = read.flatMap((r) => (r ? [{ ...r, fields: relative(r.fields, at, l.floor), nested: r.nested && { key: r.nested.key, rows: r.nested.rows.map((n) => relative(n, at, l.floor)) } }] : []));
    const client: ClientRow[] = sorted.flatMap((p) => {
      const r = p.half === "client" && l.doc && !notStamped(p.layer) ? clientRow(l.doc, p.layer, p.row) : null;
      return r ? [{ ...r, values: relative(r.values, at, l.floor) }] : [];
    });
    if (left.length) l.say(`Not kept in the stamp: ${left.join("; ")}`);
    return server.length + client.length ? { server, client } : "Nothing chosen can be kept in a stamp";
  };

  /** A new stamp of what is chosen, or with `id` a new version of that stamp. `kind`: what it is; null leaves a
   *  stamp's kind as it is. */
  const save = async (name: string, id: number | null, marked: (b: Body) => Body, picture: (b: Body) => string | null, kind: string | null = null) => {
    const l = latest.current;
    try {
      const read = await bodyOfPicks();
      if (typeof read === "string") return void l.say(read);
      const body = marked(read);
      const saved = await stampsApi.save(l.map, id, name, picture(body), body, kind), now = latest.current.map;
      // (Another map opened meanwhile has its own list: this answer is the earlier map's.)
      if (now.tableId === l.map.tableId && now.archiveId === l.map.archiveId && now.entry === l.map.entry) setStamps(saved);
      l.announce(id === null ? `Stamp "${name.trim()}" saved: ${words(body.server.length + body.client.length, "row")}` : `Stamp "${name.trim()}" saved again: its linked copies follow it`);
      stampsChanged();
    } catch (e) {
      l.say(errorMessage(e));
    }
  };

  // ---- putting down ----
  /** `body` put down with its middle at `at`, turned `turn` quarter turns; with `link`, kept as a copy of stamp `link`. */
  const drop = async (body: Body, at: Spot, turn: number, link: Stamp | null, about: string) => {
    const l = latest.current;
    if (!l.view || !l.ready()) return;
    const counts = Object.fromEntries(SERVER_KINDS.map((k) => [k, countOf(l.view!, k)])) as Record<(typeof SERVER_KINDS)[number], number>;
    const why = unpairedStamp(body, { portals: l.view.portals.length, ladders: l.view.ladders.length }, l.doc && { portals: l.doc.portals.length, objects: l.doc.objects.length });
    if (why) return void l.say(why);
    const server = body.server.map((r) => landedServer(r, at, turn, l.floor, Math.random));
    const client = body.client.map((r) => ({ ...r, values: landed(r.values, at, turn, l.floor) }));
    const parts = serverParts(server, counts, l.view.editable);
    if (typeof parts === "string") return void l.say(parts);
    const c = client.length && l.doc ? clientEdits(client, clientCounts(l.doc), l.read) : null;
    if (!(await l.write(parts.parts, c?.next ?? null, about))) return;
    l.choose([...parts.placed.map((p) => ({ half: "server" as const, ...p })), ...(c?.placed ?? []).map((p) => ({ half: "client" as const, ...p }))]);
    if (!link) return;
    const rows: CopyRows = {
      server: server.map((r, i) => ({ ...r, row: parts.placed[i]!.row, seen: serverSeen(r) })),
      client: client.map((r, i) => ({ ...r, row: c!.placed[i]!.row, seen: clientSeen(r) })),
    };
    try {
      setCopies(await stampsApi.linkedPut(l.map, { id: 0, stamp: link.id, version: link.version, at: [at.x, at.y, at.z], turn, rows }));
    } catch (e) {
      l.say(`The copy is on the map, but not linked: ${errorMessage(e)}`);
    }
  };

  // ---- linked copies ----
  const put = async (copy: LinkedCopy) => setCopies(await stampsApi.linkedPut(latest.current.map, copy));

  /** The copy's own changes, or why it is cut. */
  const changesOf = async (copy: LinkedCopy) => {
    const found = await locate(copy.rows);
    if (typeof found === "string") return { broken: found, changes: [] };
    return { broken: brokenLink(found.base, found.now), changes: ownChanges(found.base, found.now) };
  };

  /** What brings `copy` up to the newest version of `stamp`: its parts and edits and its new record; or why it is cut. */
  const planOf = async (copy: LinkedCopy, stamp: Stamp): Promise<Plan | null> => {
    const l = latest.current, body = newest(stamp);
    if (!body) return null;
    const found = await locate(copy.rows), at: Spot = { x: copy.at[0], y: copy.at[1], z: copy.at[2] };
    if (typeof found === "string") return { cut: { ...copy, cut: found } };
    const next = {
      server: body.server.map((r, i) => landedServer(r, at, copy.turn, l.floor, sameMonster(r.nested?.rows, copy.rows.server[i]?.nested?.rows[0]?.mob_id))),
      client: body.client.map((r) => ({ ...r, values: landed(r.values, at, copy.turn, l.floor) })),
    };
    const plan = followedBy(found.base, found.now, next);
    return typeof plan === "string" ? { cut: { ...copy, rows: found.base, cut: plan } } : { parts: plan.parts, ops: plan.ops, copy: { ...copy, version: stamp.version, rows: plan.base } };
  };

  /** Every copy of `all` behind its stamp brought up to it, as one undo step of each half; one whose rows are not the
   *  stamp's any more is cut. */
  const followAll = async (all = copies, known = stamps) => {
    const l = latest.current, stampOf = (c: LinkedCopy) => known.find((s) => s.id === c.stamp);
    const due = all.filter((c) => !c.cut && (stampOf(c)?.version ?? 0) > c.version);
    if (!due.length || !l.ready()) return;
    try {
      const plans = await Promise.all(due.map((c) => planOf(c, stampOf(c)!)));
      const cuts = plans.flatMap((p) => (p && "cut" in p ? [p.cut] : []));
      for (const c of cuts) await put(c);
      const cut = cuts.length;
      if (cut) l.say(`${words(cut, "linked copy")} cut from their stamp: their rows are not the stamp's any more`);
      const going = plans.flatMap((p) => (p && "copy" in p ? [p] : []));
      if (!going.length) return;
      const ops = going.flatMap((p) => p.ops), read = l.read;
      const edits = ops.length ? (d: MapDraft) => joinedFrom({ ...d, base: d.base ?? read, ops: [...d.ops, ...ops] }, d.ops.length) : null;
      if (!(await l.write(going.flatMap((p) => p.parts), edits, `${words(going.length, "linked copy")} brought up to their stamp`))) return;
      for (const p of going) await put(p.copy);
    } catch (e) {
      l.say(errorMessage(e));
    }
  };

  /** The stamp of `copy` made like the copy as it is now: a new version that its other copies follow. */
  const toStamp = async (copy: LinkedCopy, stamp: Stamp) => {
    const l = latest.current;
    try {
      const found = await locate(copy.rows);
      if (typeof found === "string") await put({ ...copy, cut: found });
      const broken = typeof found === "string" ? found : brokenLink(found.base, found.now);
      if (broken || typeof found === "string") return void l.say(`The copy is cut from its stamp: ${broken}`);
      const now = found.now;
      const at: Spot = { x: copy.at[0], y: copy.at[1], z: copy.at[2] };
      const back = (r: Record<string, string>) => unlanded(r, at, copy.turn, l.floor);
      const body: Body = {
        server: now.server.map((r, i) => ({ ...r!, fields: back(r!.fields), nested: r!.nested && { key: r!.nested.key, rows: r!.nested.rows.map(back) }, anyMonster: newest(stamp)?.server[i]?.anyMonster })),
        client: now.client.map((r) => ({ ...r!, values: back(r!.values) })),
      };
      const saved = await stampsApi.save(l.map, stamp.id, stamp.name, stamp.picture, body);
      const version = saved.find((s) => s.id === stamp.id)?.version ?? stamp.version + 1;
      const rows: CopyRows = {
        server: now.server.map((r, i) => ({ ...r!, row: found.base.server[i]!.row, seen: serverSeen(r!) })),
        client: now.client.map((r, i) => ({ ...r!, row: found.base.client[i]!.row, seen: clientSeen(r!) })),
      };
      setStamps(saved);
      await put({ ...copy, version, rows });
      l.announce(`Stamp "${stamp.name}" is now like this copy: version ${version}`);
      stampsChanged();
    } catch (e) {
      l.say(errorMessage(e));
    }
  };

  /** Takes stamp `stamp` out of the client's stamps; its copies stay on the maps, following nothing. */
  const remove = async (stamp: Stamp) => {
    try {
      setStamps(await stampsApi.set(latest.current.map, stamp.id, null, true));
    } catch (e) {
      latest.current.say(errorMessage(e));
    }
  };

  const select = (copy: LinkedCopy) => latest.current.choose(copyPicks(copy.rows));
  const unlink = async (copy: LinkedCopy) => setCopies(await stampsApi.linkedRemove(latest.current.map, copy.id));

  // ---- a stamp changed anywhere: this map's copies follow it ----
  const followRef = useRef(followAll);
  followRef.current = followAll;
  useEffect(() => {
    void reload();
    const changed = () => void reload().then((r) => r && followRef.current(r.copies, r.stamps));
    window.addEventListener(STAMPS_CHANGED, changed);
    return () => window.removeEventListener(STAMPS_CHANGED, changed);
  }, [reload]);

  // ---- a model ----
  /** A .glb or an .obj made into a model of placement list `list`; the one-row body that places it, or null. */
  const importModel = async (list: number): Promise<Body | null> => {
    const l = latest.current;
    try {
      const made = await pickAndImport(l.map, list);
      if (!made) return null;
      l.announce(importedWords(made));
      const values = { x: "0", y: "0", z: "0", forwardX: "0", forwardY: "0", forwardZ: "1", upX: "0", upY: "1", upZ: "0" };
      return { server: [], client: [{ layer: "place", list, name: made.name, values }] };
    } catch (e) {
      l.say(errorMessage(e));
      return null;
    }
  };

  // ---- prefabs: what a stamp needs of the client, and the groups standing together on this map ----
  /** What `stamp` needs and what of it this client lacks, in two lines. Each kind's files are read once (kindFiles). */
  const needs = async (stamp: Stamp): Promise<{ needs: string; check: string; missing: number }> => {
    const body = newest(stamp), n = needsOf(body ?? { server: [], client: [] }), has = new Map<string, Set<string>>();
    await Promise.all([...new Set(n.files.map((f) => f.kind))].map(async (id) => {
      const kind = KINDS.find((k) => k.id === id);
      const archive = latest.current.map.archiveId;
      const files = kind && archive !== null ? await kindFiles(archive, kind).catch(() => null) : null;
      if (files) has.set(id, new Set(files.map((f) => f.name.toLowerCase())));
    }));
    const c = checked(n, has);
    return { needs: needsWords(n), check: checkedWords(n, c), missing: c.missing.length };
  };
  /** The placements of this map standing together: buildings and shapes, or trees (`what`), within `reach` of each other. */
  const groups = (what: "built" | "trees", reach: number, least: number): Group[] => {
    const doc = latest.current.doc, kinds = what === "trees" ? ["trees"] : ["buildings", "shapes"];
    if (!doc) return [];
    const things: Thing[] = [];
    doc.placements.forEach((list, k) => {
      const kind = KINDS.find((x) => x.list === `place${k}`);
      if (kind && kinds.includes(kind.id)) list.rows.forEach((r, row) => things.push({ layer: kind.layer, row, x: r.placement.position.x, z: r.placement.position.z, kind: kind.id }));
    });
    return groupsOf(things, reach, least);
  };
  /** A group's rows chosen on the map, to be looked at and saved as a stamp. */
  const chooseGroup = (g: Group) => {
    const l = latest.current;
    l.choose(g.things.map((t): Picked => ({ half: "client", layer: t.layer, row: t.row })));
    l.announce(`${words(g.things.length, "row")} chosen: save them as a stamp`);
  };

  const behind = copies.filter((c) => !c.cut && (stamps.find((s) => s.id === c.stamp)?.version ?? 0) > c.version);
  return { stamps, copies, behind, reload, save, remove, drop, changesOf, followAll, toStamp, select, unlink, importModel, newest, needs, groups, chooseGroup };
}
