// What an old client's list does not hold of the monster a form shows, from one source (monster_ex/source.rs): an
// Episode 8 list's own file, an open database or a monsterEx.SData. Asked for that one monster while the form is open
// already; an answer about another monster is dropped.
import { useEffect, useMemo, useRef, useState } from "react";
import { errorMessage, type CellView, type Step, type TableState } from "../../lib/api";
import { pickConnection, useDbChoice } from "../../lib/legacy/dbChoice";
import { monsterExApi, type FromServer, type MonsterSource } from "../../lib/legacy/monsterExApi";
import { useSetups } from "../../lib/legacy/setupApi";
import { databaseName } from "../legacy/dbPairs.ts";
import { besideOf, type Beside } from "./dbRow.ts";
import { readPlace, type Field, type Get } from "./form.ts";
import { SERVER } from "./monsterGroups.ts";

/** The source chosen for a list of the disk, by its table: it has no client to keep it with. */
const ofDisk = new Map<number, MonsterSource>();

export interface Source {
  from: FromServer | null;
  /** Words for a value that is not there. */
  none: string;
  choose: (source: MonsterSource) => void;
  again: () => void;
  cell: (path: Step[]) => CellView | undefined;
  /** The client's own value beside the source's. */
  besideOf: (f: Field, get: Get) => Beside | undefined;
}

/** `state`: the table's: an edit may move the rows, and a save changes the list's own file with no new revision, so the
 *  monster is asked for again. Meanwhile the last answer about the same row and source stays. */
export function useMonsterSource(tableId: number, archiveId: number, row: number | null, ofTable: Source["besideOf"], state: Pick<TableState, "revision" | "unsaved" | "dirty">): Source | null {
  const saved = useDbChoice((s) => s.saved);
  const connections = useSetups((s) => s[archiveId]?.connections.map((c) => `${c.database} ${c.state}`).join());
  const [pick, setPick] = useState(() => ofDisk.get(tableId) ?? null);
  const chosen = useRef(false); // `pick` was chosen just now: the client keeps it
  const [times, setTimes] = useState(0);
  const about = useMemo(() => ({}), [tableId, row, pick]); // eslint-disable-line react-hooks/exhaustive-deps -- one for each monster and source
  const asked = useMemo(() => ({}), [about, times, saved, connections, state.revision, state.unsaved, state.dirty]); // eslint-disable-line react-hooks/exhaustive-deps -- one for each question
  const [answer, setAnswer] = useState<{ about: object; from: FromServer } | null>(null);
  useEffect(() => {
    if (row === null) return;
    let live = true;
    const failed = (e: unknown): FromServer => ({ sources: [], chosen: null, waits: null, mob: row, values: {}, held: [], named: null, row: null, entry: null, ep8: false, others: [], problem: errorMessage(e) });
    const keep = chosen.current;
    chosen.current = false;
    void monsterExApi.fromServer(tableId, row, pick, keep).catch(failed).then((from) => live && setAnswer({ about, from }));
    return () => void (live = false);
  }, [asked]); // eslint-disable-line react-hooks/exhaustive-deps -- it changes with each of them
  if (row === null) return null;
  const from = answer?.about === about ? answer.from : null;
  const source = from && from.chosen !== null ? from.sources[from.chosen] : undefined;
  return {
    from,
    none: !from ? "reading…" : from.problem ? "not read" : source ? "no value there" : "not in this client's file",
    choose: (to) => {
      if (!archiveId) ofDisk.set(tableId, to);
      if (to.kind === "database") pickConnection(archiveId, { ...to.connection, state: "readOnly" }); // the marks go by it too
      chosen.current = true;
      setPick(to);
    },
    again: () => setTimes((n) => n + 1),
    cell: ([first, key, ...more]) => {
      if (first !== SERVER || more.length) return undefined;
      return { text: from?.values[String(key)] ?? "", kind: "integer", absent: false, editable: false };
    },
    besideOf: (f, get) => {
      if (!source) return undefined;
      const place = f.at[0]!;
      const text = readPlace(place, get);
      const beside = text === undefined ? undefined : besideOf(from!.held, place, text);
      // What the list alone pairs (marks.rs) is the database's too.
      if (source.source.kind === "database") return beside ?? ofTable(f, get);
      return beside && { ...beside, where: databaseName(source.label) };
    },
  };
}
