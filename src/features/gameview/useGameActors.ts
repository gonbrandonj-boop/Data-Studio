// The monsters and NPCs the game view draws, from the rows the page holds. The switch
// "Monsters and NPCs" starts off and is kept while the studio runs; off sends an empty list. On, the nearest 1,024
// go once the view has settled for 300 ms after the tool's first frame, again when the rows change and when the camera's
// target moved a server cell; none during a draft, and none read before the last edit. Each list has a number and its
// own key table (actorPick.ts); the tool says when it installed one (`game-view-actors`). A click on one selects its row
// only when the picture is known to show the page's rows.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { errorMessage, type GameViewActorSource, type GameViewHit } from "../../lib/api";
import { useKept } from "../../lib/useKept";
import { useApp } from "../../stores/app";
import { useSetups } from "../../lib/legacy/setupApi";
import type { ActorRow, CATCHING_UP } from "./actorPick";
import { actorSource, actorWalls, moved, onActors, sendActors, SETTLE, type ActorRows } from "./actors";
import { barWords, heard, next, NONE, readKeyOf, refused, sender, wallsHeld, wallsKeyOf, wallsOf, type Said } from "./actorSend";
import type { GameView } from "./useGameView";

/** The switch "Monsters and NPCs": off at first, kept while the studio runs. */
export const useActorsSwitch = () => useKept<boolean>("game-view:actors", false);

/** `switched`: the switch (`useActorsSwitch`); `rows`: the page's server map, read at `rows.revision`; `revision`: the
 *  page's rows now; `busy`: a draft is open. `names`: an old client's monster names by mob id (its own reader), to compare
 *  with the templates the tool drew. Each turn is actorSend.ts's; here are the timers, the invokes and the state. */
export function useGameActors(gv: GameView, [on, setOn]: ReturnType<typeof useActorsSwitch>, rows: ActorRows | null, revision: number, busy: boolean, names?: ReadonlyMap<number, string> | null) {
  const [said, setSaid] = useState<Said>(NONE);
  const [placing, setPlacing] = useState(false);
  // Lists go to the start's tool once its picture is shown; its keys last as long as the start (Game off and on keeps them).
  const tool = gv.started, start = gv.look === "game" ? tool : null;
  const k = useRef(sender(null)), page = useRef(gv);
  Object.assign(k.current, { rows, revision, busy, on, names });
  page.current = gv;

  const go = useCallback(() => {
    const n = k.current, turn = next(n, start, page.current.aimAt() ?? [0, 0]);
    if (!turn || start === null) return;
    if (turn.restart) return page.current.again(); // every u32 key given: a new start gives them again
    if (turn.said) setSaid(turn.said);
    if (!turn.send) return;
    const { list, actors } = turn.send;
    setPlacing(n.lists.waiting);
    sendActors(start, list, actors).catch((e: unknown) => {
      const words = refused(n, list, errorMessage(e)); // an older tool: OLD_TOOL, the backend's words
      if (k.current !== n) return; // A new start's bar is its own
      setSaid(words);
      setPlacing(n.lists.waiting);
    });
  }, [start]);

  // A new start: its own keys and lists.
  useEffect(() => {
    k.current = Object.assign(sender(tool), { rows: k.current.rows, revision: k.current.revision, busy: k.current.busy, on: k.current.on, names: k.current.names });
    setSaid(NONE);
    setPlacing(false);
  }, [tool]);
  // The rows, the switch or the start changed: the list goes once settled.
  useEffect(() => {
    if (start === null) return;
    const t = setTimeout(go, SETTLE);
    return () => clearTimeout(t);
  }, [start, on, rows, revision, busy, go]);
  // The camera's target moved a server cell and has stood still since the last look: the nearest again.
  useEffect(() => {
    if (start === null || !on) return;
    let last: readonly [number, number] | null = null;
    const t = setInterval(() => {
      const at = page.current.aimAt();
      if (at && last && at[0] === last[0] && at[1] === last[1] && moved(k.current.at, at)) go();
      last = at;
    }, SETTLE);
    return () => clearInterval(t);
  }, [start, on, go]);
  useEffect(() => {
    const un = onActors((e) => {
      const n = k.current, h = heard(n, e);
      if (!h) return;
      setPlacing(n.lists.waiting);
      setSaid(h.said);
      if (h.resend) go();
    });
    return () => void un.then((off) => off(), () => undefined);
  }, [go]);

  /** The row the newest list drew under a hit, for its name; null when unknown. */
  const known = useCallback((hit: GameViewHit | null): ActorRow | null => (hit ? k.current.lists.known(hit.key, hit.actors, k.current.revision) : null), []);
  /** The row a click on `hit` selects, CATCHING_UP, or null for a hit that is no monster or NPC. */
  const pick = useCallback((hit: GameViewHit): ActorRow | typeof CATCHING_UP | null => k.current.lists.pick(hit, k.current.revision), []);
  return { on, setOn, words: barWords(said, placing, on), known, pick } as const;
}

/** The old-client page's rows, while Game and the switch are on (`on`): read again when an open table changes (its
 *  unsaved edits) or the client's server link does, each read counted (`revision`); the walls once per map and server half (`wallsKeyOf`), dropped when the switch goes off; the client's monster
 *  names for the looks; why none, in words. */
export function useActorSource(archiveId: number, entry: number, on: boolean) {
  const tables = useApp((s) => s.tablesRevision), server = useSetups((s) => s[archiveId]?.server?.path);
  const readKey = readKeyOf(archiveId, entry, on, tables, server);
  const [walls, setWalls] = useState<{ key: string; bits: Uint8Array } | null>(null);
  const [read, setRead] = useState<{ source: GameViewActorSource; revision: number; key: string } | null>(null);
  const [problem, setProblem] = useState<string | null>(null), [wallsWhy, setWallsWhy] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);
  const reads = useRef(0);
  useEffect(() => {
    setWalls((w) => wallsHeld(w, on ? null : "off"));
    if (!on) return setRead(null); // on again reads it again, with its walls
    let live = true;
    const revision = ++reads.current; // taken before the read
    setRevision(revision);
    actorSource(archiveId, entry).then(
      (source) => live && (setRead({ source, revision, key: wallsKeyOf(archiveId, entry, source, server) }), setProblem(null)),
      (e: unknown) => live && setProblem(errorMessage(e)),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [readKey]);
  const key = read?.key ?? null, bits = wallsOf(walls, key);
  useEffect(() => {
    if (!on || key === null || bits) return;
    let live = true;
    actorWalls(archiveId, entry).then((b) => live && (setWalls({ key, bits: new Uint8Array(b) }), setWallsWhy(null)), (e: unknown) => live && setWallsWhy(errorMessage(e)));
    return () => void (live = false);
  }, [archiveId, entry, on, key, bits]);
  const rows = useMemo<ActorRows | null>(() => {
    if (!read || !bits) return null;
    const { size, areas, npcs, hiddenShown } = read.source;
    return { revision: read.revision, size, walls: bits, areas, npcs, hiddenShown };
  }, [read, bits]);
  const names = useMemo(() => (read ? new Map(Object.entries(read.source.names).map(([id, name]) => [Number(id), name])) : null), [read]);
  const words = problem ? [problem] : [wallsWhy, read?.source.note ?? null];
  return { rows, revision, names, words: words.filter((w): w is string => !!w) } as const;
}
