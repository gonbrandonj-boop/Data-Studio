// "Scale several columns" on the monsters' table, the part only the server has: EXP, gold and drop rates of the rows
// the scale takes, read from the old server's database, shown before and after, and kept as Quick edit keeps typed
// values (review/serverDrafts.ts). Review changes sends them; nothing is sent from here. The rules are serverScale.ts.
import { useEffect, useMemo, useRef, useState } from "react";
import { errorMessage } from "../../lib/api";
import { dbApi } from "../../lib/legacy/dbApi";
import { useDbChoice } from "../../lib/legacy/dbChoice";
import { useSetups } from "../../lib/legacy/setupApi";
import { markWaiting } from "../../components/QuickServer";
import { Button } from "../../components/ui/primitives";
import { chosenConnection, databaseName } from "../legacy/dbPairs";
import { useServerDrafts, withDraft, type ServerDraft } from "../review/serverDrafts";
import { RATES, scaled, serverLine, serverNumbers, serverWhy, type ServerChange, type ServerScale } from "./serverScale";
import type { Rounding } from "./scale";

/** The changes shown of a read. */
const SHOWN = 8;

/** `monsters`: how many were read; `again`: the changes of values that were changed here before and wait. */
interface Read { choice: string; monsters: number; drafts: ServerDraft[]; changes: ServerChange[]; rounded: number; left: number; again: number }

export default function ScaleServer({ archiveId, tableId, percent, rounding, rows, range, rowsWhy, toast, onReview }: {
  archiveId: number;
  tableId: number;
  /** As the backend takes it; null: none typed yet. */
  percent: string | null;
  rounding: Rounding;
  /** The rows the scale takes now (the selection, in the range), read when asked. */
  rows: () => Promise<number[]>;
  /** The range typed, as text: what was read is of the rows of one range. */
  range: string;
  /** Why no row can be named (the range typed is none); null: they can. */
  rowsWhy: string | null;
  toast: (tone: "ok" | "info" | "warn" | "error", text: string) => void;
  /** Opens Review changes of this table. */
  onReview: () => void;
}) {
  const chosen = chosenConnection(useSetups((s) => s[archiveId]), useDbChoice((s) => s.pick[archiveId]));
  const index = chosen?.index ?? -1;
  const [offered, setOffered] = useState<string[] | null>(null);
  const [ticked, setTicked] = useState<ReadonlySet<string>>(new Set());
  const [busy, setBusy] = useState<string | null>(null);
  /** `of`: the choice whose read failed; without one it is the columns' and stays. */
  const [problem, setProblem] = useState<{ text: string; of?: string } | null>(null);
  const [read, setRead] = useState<Read | null>(null);
  const [kept, setKept] = useState<string | null>(null);
  const live = useRef(true);
  useEffect(() => () => void (live.current = false), []);

  // The server's own number columns, from the first row the scale takes.
  useEffect(() => {
    if (index < 0) return;
    let on = true;
    (async () => {
      const first = (await rows())[0];
      if (first === undefined) return;
      const mob = await dbApi.mobOf(tableId, index, first);
      const [monster, beside] = await Promise.all([dbApi.monster(archiveId, index, mob), dbApi.beside(tableId, index, [first])]);
      if (on) setOffered(serverNumbers(monster, beside.columns));
    })().catch((e: unknown) => on && setProblem({ text: errorMessage(e) }));
    return () => void (on = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per connection: the columns are the table's, not a row's
  }, [archiveId, tableId, index]);

  const scale: ServerScale | null = useMemo(
    () => (percent ? { columns: [...ticked].filter((c) => c !== RATES), rates: ticked.has(RATES), percent, rounding } : null),
    [percent, rounding, ticked],
  );
  const choice = scale ? JSON.stringify([scale, range]) : "";
  const shown = read?.choice === choice ? read : null;
  const failed = problem && (problem.of === undefined || problem.of === choice) ? problem.text : null;

  if (index < 0) return <p className="border-t border-line pt-2 text-text-2">EXP, gold and drop rates are only in the server's database: connect it (Databases, in the client's list) to scale them with these rows.</p>;

  const ask = async () => {
    if (!scale) return;
    setBusy("Reading the rows…");
    setProblem(null);
    setKept(null);
    try {
      const at = await rows();
      const why = serverWhy(at.length, true, ticked.size);
      if (why) throw new Error(why);
      const waiting = useServerDrafts.getState().drafts[archiveId] ?? {};
      const next: Read = { choice, monsters: at.length, drafts: [], changes: [], rounded: 0, left: 0, again: 0 };
      const seen = new Set<number>();
      for (const [i, row] of at.entries()) {
        if (!live.current) return;
        setBusy(`Reading monster ${i + 1} of ${at.length} from the database…`);
        const mob = await dbApi.mobOf(tableId, index, row);
        if (seen.has(mob)) throw new Error(`Two of these rows are monster ${mob} in the database: nothing was kept.`);
        seen.add(mob);
        const monster = await dbApi.monster(archiveId, index, mob);
        const before = waiting[mob];
        const name = before?.name ?? monster.values[monster.columns.findIndex((c) => c.name.toLowerCase() === "mobname")] ?? "";
        const got = scaled({ mob, name, monster, typed: before?.typed ?? {}, drops: before?.drops ?? {} }, scale);
        next.again += got.changes.filter((c) => before && (c.what in before.typed || Object.keys(before.drops).some((p) => c.what.startsWith(`Drop place ${p} `)))).length;
        if (got.changes.length) next.drafts.push(got.draft);
        next.changes.push(...got.changes);
        next.rounded += got.rounded;
        next.left += got.left;
      }
      if (live.current) setRead(next);
    } catch (e) {
      if (live.current) setProblem({ text: errorMessage(e), of: choice });
    } finally {
      if (live.current) setBusy(null);
    }
  };

  const keep = () => {
    if (!shown?.drafts.length) return;
    useServerDrafts.setState((s) => ({ drafts: shown.drafts.reduce((all, d) => withDraft(all, archiveId, d), s.drafts) }));
    markWaiting(archiveId);
    const said = `${shown.changes.length.toLocaleString("en-US")} ${shown.changes.length === 1 ? "value" : "values"} of ${shown.drafts.length.toLocaleString("en-US")} ${shown.drafts.length === 1 ? "monster" : "monsters"} wait in Review changes. Nothing was sent to the database.`;
    toast("ok", said);
    setKept(said);
    // What was read is used up: kept once more, it would scale the kept values again.
    setRead(null);
  };

  const why = !percent ? "Type a percent first." : (rowsWhy ?? (ticked.size === 0 ? "Tick EXP, another of the server's columns, or the drop rates." : null));
  const boxes = [...(offered ?? []), RATES];
  return (
    <div className="flex flex-col gap-1.5 border-t border-line pt-2">
      <div className="flex items-baseline gap-2">
        <span className="font-medium text-text-1">Only on the server</span>
        <span className="min-w-0 truncate text-text-2">{chosen ? databaseName(chosen.connection.database) : ""} · the same rows, percent and rounding</span>
      </div>
      <div className="grid max-h-24 grid-cols-3 gap-x-3 overflow-y-auto rounded-sm border border-line p-1.5" role="group" aria-label="The server's values to scale">
        {boxes.map((c) => (
          <label key={c} className="flex min-w-0 items-center gap-1.5 py-0.5">
            <input type="checkbox" checked={ticked.has(c)} onChange={(e) => setTicked((t) => new Set(e.target.checked ? [...t, c] : [...t].filter((x) => x !== c)))} />
            <span className="truncate text-text-0">{c === RATES ? "Drop rates (places in use)" : c}</span>
          </label>
        ))}
        {!offered && !failed && <p className="col-span-3 text-text-2">Reading the server's columns…</p>}
      </div>
      <p className="text-text-2">A rate is scaled as the database keeps it; the studio does not know the largest rate your server takes, so read the values below before keeping them.</p>
      {failed && <p className="break-words text-err" role="alert">{failed}</p>}
      {busy && <p className="text-text-1" aria-live="polite">{busy}</p>}
      {shown && !busy && (
        <>
          <p className="text-text-1" aria-live="polite">{serverLine(shown.monsters, shown.changes.length, shown.rounded, shown.left)}</p>
          {shown.again > 0 && <p className="text-warn">{shown.again.toLocaleString("en-US")} of these {shown.again === 1 ? "was" : "were"} changed here before and not saved yet: this scales {shown.again === 1 ? "it" : "them"} once more.</p>}
          {shown.changes.length > 0 && (
            <div className="max-h-40 overflow-auto rounded-sm border border-line" tabIndex={0} role="region" aria-label="The first changes on the server">
              <table className="w-full font-mono">
                <thead>
                  <tr>{["Monster", "Value", "Now", "Scaled"].map((h) => <th key={h} className="px-2 py-1 text-left font-semibold text-text-1">{h}</th>)}</tr>
                </thead>
                <tbody>
                  {shown.changes.slice(0, SHOWN).map((c) => (
                    <tr key={`${c.mob} ${c.what}`}>
                      <td className="px-2 py-0.5 text-text-2">{c.mob} {c.name}</td>
                      <td className="px-2 py-0.5 text-text-2">{c.what}</td>
                      <td className="px-2 py-0.5 text-text-2">{c.was}</td>
                      <td className="px-2 py-0.5 text-text-0">{c.now}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
          {shown.changes.length > SHOWN && <p className="text-text-2">The first {SHOWN} of {shown.changes.length.toLocaleString("en-US")}; Review changes lists every one.</p>}
        </>
      )}
      {kept && !shown && <p className="text-ok" aria-live="polite">{kept}</p>}
      <div className="flex flex-wrap items-center justify-end gap-1.5">
        {why && <span className="mr-auto text-text-2">{why}</span>}
        {kept && !shown && <Button onClick={onReview}>Review changes</Button>}
        <Button disabled={!!busy || !!why} onClick={() => void ask()}>Read what would change</Button>
        <Button tone="primary" disabled={!!busy || !shown?.changes.length} onClick={keep}>{shown?.changes.length ? `Keep ${shown.changes.length.toLocaleString("en-US")} for Review changes` : "Keep for Review changes"}</Button>
      </div>
    </div>
  );
}
