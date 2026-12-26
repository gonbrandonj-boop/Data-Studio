// What the old server's database has for the row an old client's form shows, as the open table's marks read it
// (legacy/DbMarks): asked once per row and edit of the table, then every typed value is compared here, with no wait for the database.
import { useEffect, useMemo, useState } from "react";
import type { Step } from "../../lib/api";
import { dbApi, type Held } from "../../lib/legacy/dbApi";
import { useDbChoice } from "../../lib/legacy/dbChoice";
import { keyOf, readField, readPlace, type Field, type Get } from "./form.ts";
import { besideOf, type Beside } from "./dbRow.ts";

/** `row`: the row shown, null while it loads. `levels`: the row is a skill, whose levels are the database's rows.
 *  `revision`: of the table's edits. The answer gives a field's value there, undefined when it was not compared, or is
 *  asked for again: what was read before an edit may be another row's. */
export function useDbRow(tableId: number, on: boolean, list: Step[], row: number | null, levels: boolean, revision: number): (f: Field, get: Get) => Beside | undefined {
  const marked = useDbChoice((s) => s.marked);
  const asked = useMemo(() => ({}), [tableId, on, list, row, levels, marked, revision]); // eslint-disable-line react-hooks/exhaustive-deps -- one for each question
  const [answer, setAnswer] = useState<{ asked: object; held: ReadonlyMap<string, Held[]> } | null>(null);
  useEffect(() => {
    if (!on || row === null) return;
    let live = true;
    const rows = levels ? dbApi.values(tableId, [...list, row, "levels"], null) : dbApi.values(tableId, list, row);
    rows.then(
      (read) => live && setAnswer({ asked, held: new Map(read.map((r, i) => [keyOf(levels ? ["levels", i] : []), r])) }),
      () => undefined, // not compared: the table's own line says why
    );
    return () => void (live = false);
  }, [asked]); // eslint-disable-line react-hooks/exhaustive-deps -- it changes with each of them
  const held = answer?.asked === asked ? answer.held : null;
  return (f, get) => {
    if (!held) return undefined;
    const p = f.at.find((x) => readPlace(x, get) !== undefined);
    if (!p) return undefined;
    const prefix = Array.isArray(p) && levels ? p.slice(0, 2) : [];
    const there = held.get(keyOf(prefix));
    if (!f.over) return there && besideOf(there, Array.isArray(p) ? p.slice(prefix.length) : p, readPlace(p, get)!);
    // A number shown on another (an item's highest attack) is the two the database holds, added as the form adds its
    // own: compared with what is shown, and offered whole. Nothing is said where either cannot be read as a number.
    const q = f.over.at.find((x) => readPlace(x, get) !== undefined);
    const own = there && besideOf(there, Array.isArray(p) ? p.slice(prefix.length) : p, "");
    const under = there && q && besideOf(there, Array.isArray(q) ? q.slice(prefix.length) : q, "");
    if (!own || !under || own.low || under.low || !/^\d+$/.test(own.text) || !/^\d+$/.test(under.text)) return undefined;
    const sum = String(Number(own.text) + Number(under.text));
    return { agrees: sum === readField(f, get), text: sum, low: false };
  };
}
