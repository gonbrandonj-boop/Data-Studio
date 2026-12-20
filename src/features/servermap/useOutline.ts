// The editor's own record of a map's list of placed things, held for the page: its folders, each thing's folder and
// label, how the list is grouped and which of its groups are closed (outline.ts has the rules). It is read once for a
// map from the studio's own folder (worldApi.outline) and kept there again a moment after each change, one keep at a
// time; nothing of it is written into the client's or the server's files. A record that could not be read is not
// written over: the list then says why and changes nothing. Each kept thing follows its row as rows are added, taken
// out and moved (`matched`), and the record is kept anew when one did.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { errorMessage } from "../../lib/api";
import { worldApi, type MapRef, type Outline } from "../../lib/legacy/worldApi";
import { useApp } from "../../stores/app";
import { cleanLabel, folderAdded, folderName, folderNamed, folderRemoved, folderSet, layersOf, layerWords, matched, NO_STEPS, notSaid, said, stepMade, stepTaken, type Folder, type Kept, type Layers, type OutlineSteps } from "./outline";
import { groupBy, thingKey, type GroupBy, type PlaceKind } from "./placeLines";

/** How long after a change the record is kept, in milliseconds: typing a label is one keep, not one for each letter. */
const KEEP_AFTER = 600;
const NOTHING: Outline = { folders: [], things: [], group: "", closed: [] };
const NO_KEPT: ReadonlyMap<string, Kept> = new Map();

export interface OutlineState {
  /** The record is read and can be changed; `problem` says why not. */
  ready: boolean;
  problem: string | null;
  folders: readonly Folder[];
  /** Each kept thing by its key on the page (placeLines `thingKey`). */
  by: ReadonlyMap<string, Kept>;
  /** The kept things that are no row of the map now. */
  lost: number;
  group: GroupBy;
  closed: ReadonlySet<string>;
  setGroup: (by: GroupBy) => void;
  /** A group closed when it is open, opened when it is closed. */
  toggle: (key: string) => void;
  /** These groups opened, or every group (`all`) closed or opened. */
  open: (keys: readonly string[]) => void;
  closeAll: (keys: readonly string[]) => void;
  /** null when it was done, else why not. */
  addFolder: (name: string) => string | null;
  nameFolder: (id: number, name: string) => string | null;
  removeFolder: (id: number) => void;
  /** Folder `id` as a layer: hidden or shown, locked or unlocked. Kept with the map. */
  setFolder: (id: number, say: { hidden?: boolean; locked?: boolean }) => void;
  /** The things the folders hide and lock, by their keys on the page. */
  layers: Layers;
  /** These things put in folder `id` (null: in none). */
  putIn: (things: readonly { kind: PlaceKind; i: number }[], id: number | null) => void;
  label: (thing: { kind: PlaceKind; i: number }, text: string) => string | null;
  forgetLost: () => void;
  /** The changes of folders, of what is in them and of labels made since the map was shown, the oldest first, and
   *  the ones Undo took back (outline.ts `OutlineSteps`). How the list is grouped and which groups are closed are
   *  not steps. */
  steps: OutlineSteps;
  /** The last of them taken back, and the last one taken back made again; nothing when there is none. */
  undo: () => void;
  redo: () => void;
}

const WHY_NOT = "The list's folders and labels are not read yet";
/** `steps`: the changes of folders and labels made since the map was shown, for Undo and Redo (outline.ts). */
interface Held { of: string; rec: Outline; stamp: number; read: object; steps: OutlineSteps }
const count = (n: number, one: string, many: string) => `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

export function useOutline(map: MapRef | null, kinds: readonly PlaceKind[]): OutlineState {
  const toast = useApp((s) => s.toast);
  const key = map ? `${map.tableId}:${map.archiveId}:${map.entry}` : null;
  /** The record of the map `of`; `stamp` counts its changes that are to be kept, since this reading of it (`read`). */
  const [held, setHeld] = useState<Held | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const mapNow = useRef(map);
  mapNow.current = map;

  useEffect(() => {
    setHeld(null);
    setProblem(null);
    const of = key, at = mapNow.current;
    if (!of || !at) return;
    let live = true;
    worldApi.outline(at).then(
      (rec) => live && setHeld({ of, rec, stamp: 0, read: {}, steps: NO_STEPS }),
      (e: unknown) => live && setProblem(`The list's folders and labels could not be read, so none are shown and none can be changed: ${errorMessage(e)}`),
    );
    return () => void (live = false);
  }, [key]);

  const rec = held && held.of === key ? held.rec : null;
  const found = useMemo(() => (rec ? matched(rec.things, kinds) : null), [rec, kinds]);
  // A kept thing whose row, name or place is another now is kept as it is now.
  useEffect(() => {
    if (found?.changed) setHeld((h) => (h && h.rec === rec ? { ...h, rec: { ...h.rec, things: found.kept }, stamp: h.stamp + 1 } : h));
  }, [found, rec]);

  // ---- keeping: a moment after the last change, one at a time, the newest record last ----
  const kept = useRef<{ read: object | null; stamp: number }>({ read: null, stamp: 0 }), busy = useRef(false), latest = useRef(held);
  latest.current = held;
  /** The stamp of `h` that is kept: of this reading of its map only, never another map's or an earlier reading's. */
  const keptOf = (h: Held) => (kept.current.read === h.read ? kept.current.stamp : 0);
  /** Every write waits for the one before it, whoever asked: never two at once, and the newest lands last. */
  const writes = useRef<Promise<unknown>>(Promise.resolve());
  const write = useCallback((at: MapRef, h: Held) => {
    const done = writes.current.then(() => worldApi.outlineSet(at, h.rec)).then(() => {
      if (kept.current.read !== h.read || kept.current.stamp < h.stamp) kept.current = { read: h.read, stamp: h.stamp };
    });
    writes.current = done.catch(() => undefined);
    return done;
  }, []);
  const keep = useCallback(async () => {
    if (busy.current) return;
    busy.current = true;
    try {
      for (;;) {
        const h = latest.current, at = mapNow.current;
        if (!h || !at || h.of !== `${at.tableId}:${at.archiveId}:${at.entry}` || h.stamp === keptOf(h)) break;
        await write(at, h);
      }
    } catch (e) {
      toast("warn", `The list's folders and labels were not kept: ${errorMessage(e)}`);
    } finally {
      busy.current = false;
    }
  }, [toast, write]);
  useEffect(() => {
    if (!held || held.stamp === keptOf(held)) return;
    const timer = window.setTimeout(() => void keep(), KEEP_AFTER);
    return () => window.clearTimeout(timer);
  }, [held, keep]);
  // Leaving the map or the page keeps what is not kept yet, at once: after any write that is under way.
  useEffect(() => {
    const at = map, of = key;
    return () => {
      const h = latest.current;
      if (at && h && h.of === of && h.stamp !== keptOf(h)) void write(at, h).catch((e: unknown) => useApp.getState().toast("warn", `The list's folders and labels were not kept: ${errorMessage(e)}`));
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  /** The record changed by `to`, when it is read. With `about` (the change in words) it is a step Undo takes back;
   *  how the list is grouped and which groups are closed are not steps. `merge`: see outline.ts `OutlineStep`. */
  const change = useCallback(
    (to: (rec: Outline) => Outline, about?: string | ((before: Outline) => string | null), merge?: string) =>
      setHeld((h) => {
        if (!h) return h;
        const rec = to(h.rec), words = typeof about === "function" ? about(h.rec) : about;
        const same = rec.folders === h.rec.folders && rec.things === h.rec.things;
        return { ...h, rec, stamp: h.stamp + 1, steps: words && !same ? stepMade(h.steps, h.rec, words, merge) : h.steps };
      }),
    [],
  );
  /** One step of the folders and labels taken back, or made again: the record is kept anew, like any change. */
  const step = useCallback(
    (verb: "Undo" | "Redo") =>
      setHeld((h) => {
        const taken = h ? stepTaken(h.steps, verb, h.rec) : null;
        return h && taken ? { ...h, rec: { ...h.rec, folders: [...taken.to.folders], things: [...taken.to.things] }, stamp: h.stamp + 1, steps: taken.steps } : h;
      }),
    [],
  );
  const state = useRef({ rec, found, kinds });
  state.current = { rec, found, kinds };

  const actions = useMemo(() => {
    const folders = (made: Folder[] | { why: string }, about: string): string | null => (Array.isArray(made) ? (change((r) => ({ ...r, folders: made }), about), null) : made.why);
    const nameOf = (t: { kind: PlaceKind; i: number }) => t.kind.names[t.i] || `${t.kind.name} row ${t.kind.rows[t.i] ?? t.i}`;
    const now = () => state.current;
    /** The record's things on their rows now: the page's own answer while the record is the one it was made of. */
    const fresh = (r: Outline) => (now().found && now().rec?.things === r.things ? now().found! : matched(r.things, now().kinds));
    return {
      setGroup: (by: GroupBy) => change((r) => ({ ...r, group: by })),
      toggle: (k: string) => change((r) => ({ ...r, closed: r.closed.includes(k) ? r.closed.filter((x) => x !== k) : [...r.closed, k] })),
      open: (keys: readonly string[]) => keys.some((k) => now().rec?.closed.includes(k)) && change((r) => ({ ...r, closed: r.closed.filter((x) => !keys.includes(x)) })),
      closeAll: (keys: readonly string[]) => change((r) => ({ ...r, closed: [...keys] })),
      addFolder: (name: string) => (now().rec ? folders(folderAdded(now().rec!.folders, name), `Folder "${name.trim()}" added`) : WHY_NOT),
      nameFolder: (id: number, name: string) => (now().rec ? folders(folderNamed(now().rec!.folders, id, name), `Folder "${folderName(now().rec!.folders, id)}" named "${name.trim()}"`) : WHY_NOT),
      setFolder: (id: number, say: { hidden?: boolean; locked?: boolean }) => change((r) => ({ ...r, folders: folderSet(r.folders, id, say) }), (r) => layerWords(r.folders, id, say)),
      removeFolder: (id: number) =>
        change(
          (r) => ({ ...r, ...(({ folders: f, kept: things }) => ({ folders: f, things }))(folderRemoved(r.folders, r.things, id)) }),
          (r) => `Folder "${folderName(r.folders, id)}" taken out`,
        ),
      putIn: (things: readonly { kind: PlaceKind; i: number }[], id: number | null) => {
        const why = id === null ? null : notSaid(now().rec?.things.length ?? 0, things);
        if (why) return void useApp.getState().toast("warn", `${why}. Nothing changed`);
        change(
          (r) => {
            const f = fresh(r);
            return { ...r, things: said(f.kept, f.by, things, { folder: id }) };
          },
          (r) => (id === null ? `${count(things.length, "thing", "things")} taken out of ${things.length === 1 ? "its folder" : "their folders"}` : `${count(things.length, "thing", "things")} put in folder "${folderName(r.folders, id)}"`),
        );
      },
      label: (thing: { kind: PlaceKind; i: number }, text: string) => {
        const clean = cleanLabel(text);
        if (!now().rec) return WHY_NOT;
        if (typeof clean !== "string") return clean.why;
        const why = clean === "" ? null : notSaid(now().rec!.things.length, [thing]);
        if (why) return why;
        change(
          (r) => {
            const f = fresh(r);
            return { ...r, things: said(f.kept, f.by, [thing], { label: clean }) };
          },
          clean ? `"${nameOf(thing)}" labelled "${clean}"` : `The label of "${nameOf(thing)}" taken away`,
          `label ${thingKey(thing.kind, thing.kind.rows[thing.i] ?? -1)}`,
        );
        return null;
      },
      forgetLost: () =>
        change(
          (r) => {
            const f = fresh(r);
            return { ...r, things: f.kept.filter((k) => !k.gone) };
          },
          (r) => `${count(fresh(r).lost, "thing that is no longer on the map", "things that are no longer on the map")} forgotten`,
        ),
      undo: () => step("Undo"),
      redo: () => step("Redo"),
    };
  }, [change, step]);

  const closed = useMemo(() => new Set(rec?.closed ?? []), [rec?.closed]);
  const folders = rec?.folders ?? NOTHING.folders, by = found?.by ?? NO_KEPT;
  const layers = useMemo(() => layersOf(folders, by), [folders, by]);
  const steps = held && held.of === key ? held.steps : NO_STEPS;
  return useMemo<OutlineState>(
    () => ({ ready: !!rec, problem, folders, by, lost: found?.lost ?? 0, group: groupBy(rec?.group ?? ""), closed, layers, steps, ...actions }),
    [rec, problem, folders, by, found, closed, layers, steps, actions],
  );
}
