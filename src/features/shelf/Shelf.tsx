// The Shelf (Direction D v31's dock tab): the items of the client in front as pictures under the page, found by
// name or number and by kind. A press on one selects that row in the client's item table and brings the table to
// the front. It reads the table and writes nothing.
import { useEffect, useMemo, useState } from "react";
import { Search } from "lucide-react";
import { api, errorMessage, type GridView, type RowView } from "../../lib/api";
import { focusOn } from "../../lib/recordRules";
import { useApp } from "../../stores/app";
import { useHeld } from "../../lib/useKept";
import { Button, cx } from "../../components/ui/primitives";
import { RailMark } from "../../components/frame/RailMark";
import { clientName, railGo, useActiveClient } from "../../components/frame/railGo";
import { goodsFilter, goodsKinds, NO_FIND, withKind } from "../record/goods";
import { IconSprite, useClientIcons } from "../table/IconSprite";
import { countSaid, emptySaid, itemTableOf, MOST, PAGE, type OpenTable } from "./rules";

const LIST = ["items"];

export default function Shelf() {
  const client = useActiveClient();
  const name = useApp((s) => clientName(s, client));
  const tabs = useApp((s) => s.tabs);
  const tables = useApp((s) => s.tables);
  const open = useMemo(
    () => tabs.flatMap((t): OpenTable[] => { const info = t.kind === "table" && t.tableId !== undefined ? tables[t.tableId] : undefined; return info ? [{ key: t.key, tableId: info.tableId, archiveId: info.archiveId, title: info.title, file: Boolean(info.file) }] : []; }),
    [tabs, tables],
  );
  const table = itemTableOf(open, client);
  const tableId = table?.tableId ?? null;
  const revision = useApp((s) => (tableId === null ? 0 : (s.tables[tableId]?.state.revision ?? 0)));
  useClientIcons(table ? client : null);

  const [words, setWords] = useHeld("shelf:words", "");
  const [kind, setKind] = useHeld("shelf:kind", "all");
  const kinds = useMemo(() => goodsKinds(), []);
  const filter = useMemo(() => {
    const at = kinds.find((k) => k.id === kind);
    return goodsFilter(at ? withKind({ ...NO_FIND, words }, at) : { ...NO_FIND, words });
  }, [kinds, kind, words]);

  // What was read, with the table it was read from: rows of another table are never drawn under this one's name.
  const [read, setGot] = useState<{ tableId: number; head: GridView; rows: RowView[]; matched: number; read: number } | null>(null);
  const got = read && read.tableId === tableId ? read : null;
  const [problem, setProblem] = useState<string | null>(null);
  const [more, setMore] = useState(0);
  useEffect(() => setMore(0), [tableId, filter]);
  useEffect(() => {
    if (tableId === null) return void setGot(null);
    let live = true;
    const timer = setTimeout(() => {
      // The "???" rows a client's table holds are not items to show, unless the words ask for them.
      api.tableView(tableId, LIST, 0, PAGE * (more + 1), filter, []).then(
        (head) => live && (setProblem(null), setGot({ tableId, head, rows: words.includes("?") ? head.rows : head.rows.filter((r) => !r.namePlaceholder), matched: head.matched, read: head.rows.length })),
        (e: unknown) => live && (setGot(null), setProblem(errorMessage(e))),
      );
    }, 140);
    return () => (live = false, clearTimeout(timer));
  }, [tableId, filter, more, revision]);

  const [pressed, setLast] = useState<{ tableId: number; index: number } | null>(null);
  const last = pressed && pressed.tableId === tableId ? pressed.index : null;
  const show = (row: RowView) => {
    if (!table || !got) return;
    const focus = focusOn(LIST[0]!, got.head, row);
    if (!focus) return;
    setLast({ tableId: table.tableId, index: row.index });
    const s = useApp.getState();
    s.activate(table.key);
    s.focusTable(table.tableId, focus);
  };

  if (!table) {
    return (
      <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-3 px-6 text-center text-sm text-text-2">
        <p>{emptySaid(client, name)}</p>
        {client !== null && <Button onClick={() => void railGo("items")}>Open its items</Button>}
      </div>
    );
  }
  const total = filter ? (got?.matched ?? 0) : (got?.head.count ?? 0);
  const left = got ? total - got.read : 0;
  return (
    <>
      <header className="session-controls">
        <span aria-hidden className="flex h-4 w-4 items-center justify-center text-gold [&>svg]:h-4 [&>svg]:w-4"><RailMark page="shelf" /></span>
        <h2>Shelf</h2>
        <span className="truncate text-2xs text-text-2">Items of {name ?? "this client"}</span>
        <span role="status" className="mr-auto text-2xs text-text-2 tabular">{got ? countSaid(got.rows.length, total, left > 0) : "Reading…"}</span>
        <label className="flex h-7 w-[min(23vw,260px)] items-center gap-2 rounded-sm border border-line-strong bg-bg-1 px-2 focus-within:border-gold">
          <Search size={14} className="text-text-3" />
          <input type="search" aria-label="Find equipment by its name or number" placeholder="Find equipment" value={words} onChange={(e) => setWords(e.target.value)} className="min-w-0 flex-1 text-xs outline-none" />
        </label>
        <select className="h-7 max-w-[190px] rounded-sm border border-line-strong bg-bg-2 px-2 text-xs" aria-label="Which kind of item" value={kinds.some((k) => k.id === kind) ? kind : "all"} onChange={(e) => setKind(e.target.value)}>
          {kinds.filter((k) => k.group === "").map((k) => <option key={k.id} value={k.id}>{k.id === "all" ? "All equipment" : k.name}</option>)}
          {[...new Set(kinds.map((k) => k.group).filter(Boolean))].map((g) => (
            <optgroup key={g} label={g}>{kinds.filter((k) => k.group === g).map((k) => <option key={k.id} value={k.id}>{k.name}</option>)}</optgroup>
          ))}
        </select>
      </header>
      <div className="min-h-0 flex-1 overflow-auto px-3 py-2">
        {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        {got && got.rows.length === 0 && !problem && left <= 0 && <p className="flex h-full items-center justify-center text-sm text-text-2">{filter ? "No item has that name, number or kind." : "This table has no items."}</p>}
        {got && got.rows.length === 0 && !problem && left > 0 && <p className="pb-2 text-sm text-text-2">None of the first {got.read.toLocaleString("en-US")} rows is a named item.</p>}
        <ul aria-label={`Items of ${name ?? "this client"}`} className="grid grid-cols-[repeat(auto-fill,minmax(92px,1fr))] gap-1.5">
          {got?.rows.map((r) => {
            const said = r.name?.trim() || r.label;
            return (
              <li key={r.index}>
                <button type="button" data-shelf={r.index} aria-current={last === r.index ? "true" : undefined} title={`${said}: select it in ${table.title}`} onClick={() => show(r)}
                  className={cx("flex h-[78px] w-full flex-col items-center justify-center gap-1.5 rounded-md border px-1.5 text-center", last === r.index ? "border-[var(--home-tint-edge)] bg-bg-4" : "border-transparent bg-bg-1 hover:border-line-strong hover:bg-bg-2")}>
                  <span aria-hidden className="flex h-10 w-10 shrink-0 items-center justify-center rounded-md bg-bg-2 shadow-[inset_0_0_0_1px_var(--color-line-strong)]">
                    {r.icon ? <IconSprite cell={r.icon} size={32} label="" from={table.archiveId} quiet showInitial /> : <span className="text-base font-semibold text-text-2">{said.match(/^./u)?.[0]}</span>}
                  </span>
                  <span className="w-full truncate text-2xs text-text-1">{said}</span>
                </button>
              </li>
            );
          })}
          {got && left > 0 && got.read < MOST && (
            <li><button type="button" className="flex h-[78px] w-full items-center justify-center rounded-md border border-dashed border-line-strong px-2 text-2xs text-text-1 hover:bg-bg-2 hover:text-text-0" onClick={() => setMore((n) => n + 1)}>Show more</button></li>
          )}
        </ul>
        {got && left > 0 && got.read >= MOST && <p className="pt-2 text-2xs text-text-2">The Shelf holds {MOST.toLocaleString("en-US")} rows at most: type a name or choose a kind for the rest.</p>}
      </div>
    </>
  );
}
