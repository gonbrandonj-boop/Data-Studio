// Quick edit's record, the part only the server has: a monster's EXP, gold and drop places, which the client's file has
// no place for. Read from the old server's database when one is connected; what is typed is kept as a draft
// (features/review/serverDrafts.ts) and sent by Review changes alone, in the same save as the record's other changes.
import { useEffect, useState } from "react";
import { errorMessage } from "../lib/api";
import { dbApi, type Monster } from "../lib/legacy/dbApi";
import { useDbChoice } from "../lib/legacy/dbChoice";
import { useSetups } from "../lib/legacy/setupApi";
import { chosenConnection, databaseName } from "../features/legacy/dbPairs";
import type { TypedDrop } from "../features/legacy/dbEdits";
import { draftEdits, serverColumns, useServerDrafts, waitingWords, withDraft, type ServerDraft } from "../features/review/serverDrafts";
import { useApp } from "../stores/app";
import { cx } from "./ui/primitives";

const BOX = "h-7 min-w-0 rounded-sm border bg-bg-2 px-2 font-mono text-text-0 focus:outline-none";
const edge = (changed: boolean): string => (changed ? "border-gold/70" : "border-line-strong focus:border-gold/70");

/** Marks the client's tab while values typed for its server's database wait, so closing it, or the studio, asks. */
export function markWaiting(archiveId: number): void {
  const s = useApp.getState();
  const key = s.tabs.find((t) => t.kind === "archive" && t.archiveId === archiveId)?.key ?? `server-drafts:${archiveId}`;
  s.setPending(key, waitingWords(useServerDrafts.getState().drafts[archiveId]));
}

/** Keeps `d` as the client's draft of its monster, or drops it when it changes nothing. */
function keep(archiveId: number, d: ServerDraft): void {
  useServerDrafts.setState((s) => ({ drafts: withDraft(s.drafts, archiveId, d) }));
  markWaiting(archiveId);
}

/** `row`: the monster's row in the client's table `tableId`; `query`: Quick edit's field search. */
export default function QuickServer({ archiveId, tableId, row, name, query }: { archiveId: number; tableId: number; row: number; name: string; query: string }) {
  const setup = useSetups((s) => s[archiveId]);
  const chosen = chosenConnection(setup, useDbChoice((s) => s.pick[archiveId]));
  const index = chosen?.index ?? -1;
  const saved = useDbChoice((s) => s.saved);
  const [read, setRead] = useState<{ row: number; monster: Monster; paired: string[]; at: number } | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const draft = useServerDrafts((s) => (read ? s.drafts[archiveId]?.[read.monster.mob] : undefined));

  useEffect(() => {
    if (index < 0) return;
    let live = true;
    setProblem(null);
    (async () => {
      const mob = await dbApi.mobOf(tableId, index, row);
      const [monster, beside] = await Promise.all([dbApi.monster(archiveId, index, mob), dbApi.beside(tableId, index, [row])]);
      if (live) setRead({ row, monster, paired: beside.columns, at: Date.now() });
    })().catch((e: unknown) => live && (setRead(null), setProblem(errorMessage(e))));
    return () => void (live = false);
  }, [archiveId, tableId, row, index, saved]);

  if (index < 0) return <p className="px-2.5 py-1 text-2xs text-text-3">EXP, gold and drops are only in the server's database: connect it (Databases, in the client's list) to change them here.</p>;
  if (problem) return <p className="px-2.5 py-1 text-2xs break-words text-warn">The server's values were not read: {problem}</p>;
  if (!read || read.row !== row) return <p className="px-2.5 py-1 text-2xs text-text-2">Reading the server's values…</p>;

  const now: ServerDraft = draft ?? { mob: read.monster.mob, name, monster: read.monster, typed: {}, drops: {} };
  const columns = serverColumns(read.monster, read.paired, query);
  const q = query.trim().toLowerCase();
  const places = !q || "drop places".includes(q) || q.startsWith("drop") ? read.monster.drops : [];
  const type = (column: string, value: string) => keep(archiveId, { ...now, monster: read.monster, readAt: read.at, typed: { ...now.typed, [column]: value } });
  const drop = (place: number, part: "grade" | "rate", value: string, held: { grade: string | null; rate: string | null }) => {
    const typed = now.drops[place];
    const was: TypedDrop = typed && typed !== "clear" ? typed : { grade: held.grade ?? "", rate: held.rate ?? "" };
    keep(archiveId, { ...now, monster: read.monster, readAt: read.at, drops: { ...now.drops, [place]: { ...(was as { grade: string; rate: string }), [part]: value } } });
  };
  const waiting = draftEdits(now).length;
  return (
    <section aria-label="Only on the server" className="mt-1 border-t border-line pt-1">
      <p className="px-2.5 py-0.5 text-2xs text-text-2">
        Only on the server · {databaseName(chosen!.connection.database)} · MobID {read.monster.mob}
        {waiting > 0 && <span className="text-gold"> · {waiting} waiting for Review changes</span>}
      </p>
      {columns.map((c) => {
        const text = now.typed[c.name] ?? c.value;
        return (
          <label key={c.name} className="flex items-center gap-x-2 rounded-sm px-2.5 py-0.5 text-xs hover:bg-bg-2">
            <span className="w-36 shrink-0 truncate text-text-1">{c.name}</span>
            <input aria-label={`Server ${c.name}`} value={text} spellCheck={false} onChange={(e) => type(c.name, e.target.value)} className={cx(BOX, "flex-1", edge(text !== c.value))} />
          </label>
        );
      })}
      {places.map((p) => {
        const typed = now.drops[p.place];
        const shown = typed && typed !== "clear" ? typed : { grade: p.grade ?? "", rate: p.rate ?? "" };
        const changed = shown.grade !== (p.grade ?? "") || shown.rate !== (p.rate ?? "");
        return (
          <div key={p.place} className="flex items-center gap-x-2 rounded-sm px-2.5 py-0.5 text-xs hover:bg-bg-2">
            <span className="w-36 shrink-0 truncate text-text-1">Drop place {p.place}</span>
            <input aria-label={`Drop place ${p.place} grade`} title="Grade: the items of this grade drop" placeholder="grade" value={shown.grade} spellCheck={false} onChange={(e) => drop(p.place, "grade", e.target.value, p)} className={cx(BOX, "w-0 flex-1", edge(changed))} />
            <input aria-label={`Drop place ${p.place} rate`} title="Rate" placeholder="rate" value={shown.rate} spellCheck={false} onChange={(e) => drop(p.place, "rate", e.target.value, p)} className={cx(BOX, "w-0 flex-1", edge(changed))} />
          </div>
        );
      })}
    </section>
  );
}
