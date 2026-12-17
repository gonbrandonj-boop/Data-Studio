// The old server's tables, read only: an open connection's tables a page at a time, found by
// one column's value (a monster's drops in MobItems by its MobID, a grade's items in Items by Grade);
// the Writing switch of the connection, never kept; and a table as a `.sql` script in either dialect.
// Loads in its own chunk, under the client's Databases root. On Mobs and MobItems, a monster opens in its own
// editor (MobEditor, lazy), its values and drops saved as a client table's are; on Skills, a skill level's damage and heal (SkillEditor, lazy).
// "Save the database…": all of it as a file (DbDump, lazy).
import { lazy, Suspense, useEffect, useState, type FormEvent } from "react";
import { ChevronLeft, ChevronRight, Download, Save, Search } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { dbApi, type DbPage } from "../../lib/legacy/dbApi";
import { useSetups, type Engine } from "../../lib/legacy/setupApi";
import { useApp } from "../../stores/app";
import { Button, IconButton, TextInput, WithReason, cx } from "../../components/ui/primitives";
import { connectionText } from "./setup";
import { DIALECT_LABEL, DIALECTS, openConnections, PAGE, pageText, scriptName } from "./dbPairs";
import { skillKey } from "./dbEdits";
import { WritingSwitch } from "./useDbWindow";

const MobEditor = lazy(() => import("./MobEditor"));
const SkillEditor = lazy(() => import("./SkillEditor"));
const DbDump = lazy(() => import("./DbDump"));

const SELECT = "h-8 max-w-full rounded-sm border border-line-strong bg-bg-1 px-2 text-xs text-text-0";
export default function DbTables({ archiveId }: { archiveId: number }) {
  const open = openConnections(useSetups((s) => s[archiveId]));
  const [index, setIndex] = useState(open[0]?.index ?? -1);
  const connection = open.find((c) => c.index === index)?.connection;
  const [tables, setTables] = useState<string[]>([]);
  const [table, setTable] = useState("");
  const [filter, setFilter] = useState({ column: "", value: "" });
  const [asked, setAsked] = useState<{ column: string; value: string } | null>(null);
  const [offset, setOffset] = useState(0);
  const [page, setPage] = useState<DbPage | null>(null);
  const [dialect, setDialect] = useState<Engine>(connection?.engine ?? "sqlServer");
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [mob, setMob] = useState("");
  const [editing, setEditing] = useState<{ mob: number; index: number } | null>(null);
  const [skill, setSkill] = useState({ id: "", level: "100" });
  const [skillEditing, setSkillEditing] = useState<{ skill: number; level: number; index: number } | null>(null);
  const [dumping, setDumping] = useState<number | null>(null);
  const toast = useApp((s) => s.toast);

  useEffect(() => {
    if (!open.some((c) => c.index === index)) setIndex(open[0]?.index ?? -1);
  }, [open, index]);
  useEffect(() => {
    if (!connection) return;
    setProblem(null);
    dbApi.tables(archiveId, index).then(
      (t) => (setTables(t), setTable((was) => (t.includes(was) ? was : (t.find((n) => n.toLowerCase() === "items") ?? t[0] ?? "")))),
      (e) => setProblem(errorMessage(e)),
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once per connection opened
  }, [archiveId, index, connection?.state === "offline"]);
  useEffect(() => {
    if (!connection || !table) return;
    let live = true;
    setBusy(true);
    dbApi.browse(archiveId, index, table, asked, offset, PAGE).then(
      (p) => live && (setPage(p), setProblem(null)),
      (e) => live && setProblem(errorMessage(e)),
    ).finally(() => live && setBusy(false));
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- a page per table, filter and place
  }, [archiveId, index, table, asked, offset]);

  // Their own connection can close under them, by a save that failed: they stay, with what was typed.
  const editors = (
    <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading the editor" />}>
      {editing && <MobEditor archiveId={archiveId} index={editing.index} mob={editing.mob} onClose={() => setEditing(null)} />}
      {skillEditing && <SkillEditor archiveId={archiveId} {...skillEditing} onClose={() => setSkillEditing(null)} />}
      {dumping !== null && <DbDump archiveId={archiveId} index={dumping} onClose={() => setDumping(null)} />}
    </Suspense>
  );
  if (!connection) return <>{editors}</>; // in the same place as below: elsewhere React would start them anew
  const editSkill = (e: FormEvent) => {
    e.preventDefault();
    const of = skillKey(skill.id, skill.level);
    setSkillEditing(of && { ...of, index });
  };
  const find = (e: FormEvent) => {
    e.preventDefault();
    setOffset(0);
    setAsked(filter.column && filter.value.trim() ? { column: filter.column, value: filter.value.trim() } : null);
  };
  const exportTable = async () => {
    const path = await api.saveFile(`Save ${table} as a script`, scriptName(table, dialect), ["sql"], "SQL script");
    if (!path) return;
    try {
      const rows = await dbApi.export(archiveId, index, table, dialect, path);
      toast("ok", `${rows.toLocaleString("en-US")} rows of ${table} are in ${path}, as ${DIALECT_LABEL[dialect]} INSERTs`);
    } catch (e) {
      toast("error", `The script was not written: ${errorMessage(e)}`, "message");
    }
  };

  return (
    <>
      {editors}
      <section aria-label="Browse the database" className="flex min-h-0 flex-col overflow-hidden rounded-md border border-line">
        <div className="studio-toolstrip flex flex-wrap items-center gap-2 border-b border-line px-3 py-2.5">
          <select aria-label="Connection" className={cx(SELECT, "min-w-0 max-w-[340px]")} value={index} onChange={(e) => (setIndex(Number(e.target.value)), setOffset(0), setAsked(null))}>
            {open.map((c) => <option key={c.index} value={c.index}>{connectionText(c.connection)}</option>)}
          </select>
          <WritingSwitch archiveId={archiveId} index={index} connection={connection} />
          <Button icon={Save} onClick={() => setDumping(index)}>Save the database…</Button>
          <select aria-label="Table" className={SELECT} value={table} onChange={(e) => (setTable(e.target.value), setOffset(0), setAsked(null), setFilter({ column: "", value: "" }))}>
            {tables.map((t) => <option key={t}>{t}</option>)}
          </select>
          <div className="ml-auto flex items-center gap-2">
            <select aria-label="Script dialect" className={SELECT} value={dialect} onChange={(e) => setDialect(e.target.value as Engine)}>
              {DIALECTS.map((d) => <option key={d} value={d}>{DIALECT_LABEL[d]}</option>)}
            </select>
            <WithReason reason={table ? null : "Choose a table first"}>
              <Button icon={Download} onClick={() => void exportTable()} disabled={!table}>Export .sql…</Button>
            </WithReason>
          </div>
        </div>
        <form className="flex flex-wrap items-center gap-2 border-b border-line px-3 py-2" onSubmit={find}>
          <select aria-label="Find by column" className={SELECT} value={filter.column} onChange={(e) => setFilter((f) => ({ ...f, column: e.target.value }))}>
            <option value="">Every row</option>
            {page?.columns.map((c) => <option key={c.name}>{c.name}</option>)}
          </select>
          <TextInput aria-label="Value" className="w-40" value={filter.value} placeholder="= value" onChange={(e) => setFilter((f) => ({ ...f, value: e.target.value }))} />
          <Button type="submit" icon={Search}>Find</Button>
          <span className="text-2xs text-text-3">A monster's drops: MobItems, MobID. A grade's items: Items, Grade.</span>
        </form>
        {/^(mobs|mobitems)$/i.test(table) && (
          <form className="flex flex-wrap items-center gap-2 border-b border-line px-3 py-2" onSubmit={(e) => (e.preventDefault(), /^\d+$/.test(mob.trim()) && setEditing({ mob: Number(mob.trim()), index }))}>
            <TextInput aria-label="MobID" className="w-28" value={mob} placeholder="MobID" onChange={(e) => setMob(e.target.value)} />
            <Button type="submit" disabled={!/^\d+$/.test(mob.trim())}>Edit the monster…</Button>
            <span className="text-2xs text-text-3">Its values and its drop places, saved with Writing on, each save shown and asked first.</span>
          </form>
        )}
        {/^skills$/i.test(table) && (
          <form className="flex flex-wrap items-center gap-2 border-b border-line px-3 py-2" onSubmit={editSkill}>
            <TextInput aria-label="SkillID" className="w-28" value={skill.id} placeholder="SkillID" onChange={(e) => setSkill((s) => ({ ...s, id: e.target.value }))} />
            <TextInput aria-label="SkillLevel" className="w-28" value={skill.level} placeholder="SkillLevel" onChange={(e) => setSkill((s) => ({ ...s, level: e.target.value }))} />
            <Button type="submit" disabled={!skillKey(skill.id, skill.level)}>Edit damage and heal…</Button>
            <span className="text-2xs text-text-3">Level 100 is a monster's or NPC's skill. Saved with Writing on, each save shown and asked first.</span>
          </form>
        )}
        {problem && <p role="alert" className="p-3 text-xs break-words text-err">{problem}</p>}
        {page && (
          <>
            <div className="flex items-center gap-1 border-b border-line px-2 py-1 text-xs text-text-1 tabular" aria-live="polite">
              <IconButton icon={ChevronLeft} label="Previous rows" disabled={busy || offset === 0} onClick={() => setOffset(Math.max(0, offset - PAGE))} />
              <IconButton icon={ChevronRight} label="Next rows" disabled={busy || offset + PAGE >= page.total} onClick={() => setOffset(offset + PAGE)} />
              {pageText(page)} <span className="ml-auto mr-1 font-medium text-text-2">Read only</span>
            </div>
            <div className="max-h-[55vh] overflow-auto">
              <table className="min-w-full border-collapse text-xs" data-selectable>
                <thead className="sticky top-0 z-10 bg-bg-1 text-left text-text-1">
                  <tr>{page.columns.map((c) => <th key={c.name} title={`${c.kind}${c.identity ? ", numbered by the database" : ""}`} className="px-3 py-2 font-medium whitespace-nowrap">{c.name}</th>)}</tr>
                </thead>
                <tbody>
                  {page.rows.map((r, i) => (
                    <tr key={i} className="border-t border-line font-mono text-2xs text-text-0 hover:bg-bg-3">
                      {r.map((v, j) => <td key={j} className={cx("max-w-[220px] truncate px-3 py-2 whitespace-nowrap", v === null && "text-text-3 italic")} title={v ?? "NULL"}>{v ?? "NULL"}</td>)}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </>
        )}
      </section>
    </>
  );
}
