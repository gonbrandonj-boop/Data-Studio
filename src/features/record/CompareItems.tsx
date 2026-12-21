// Items of one table beside each other: one column an item, one row a field of their forms (compareRows.ts). Opened from
// the item grid's row menu, an item's record editor and a merchant's goods. Reads only: what is not saved yet counts, as
// the table holds it, and the record editor's own draft is laid over its row.
//
// The first item can also stand here as another open client holds it (compareSources.ts): that client's item table is
// opened as a document while this window holds it and given back after (heldDoc.ts), and read like the own one.
//
// Where the caller gives `take` (an item table that can be edited), a value that differs can be given to the first item:
// one change of the table, as the record editor's Apply makes it (compareRows.ts `takeValue`), undone like any other.
// The other items, the other client and every other value of the first item are never written.

import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import { ArrowLeftToLine, ChevronsLeft, Layers, Plus, SquarePen, X } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { api, errorMessage, type FieldEdit, type GridView, type RowView, type Step } from "../../lib/api";
import { isEpisode8 } from "../../lib/legacyTables";
import { useApp } from "../../stores/app";
import { Button, cx, IconButton, Switch } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { MOST_COMPARED, MOST_COMPARED_SAID } from "../table/menu.ts";
import { useAnnounce } from "../table/Announcer";
import { rowKey } from "../table/common";
import { IconSprite } from "../table/IconSprite";
import { ownOf, type OwnNames } from "../table/ownShown";
import { readOwn } from "../table/ownTypes";
import { readNames } from "../table/ownNames";
import { seenAt, type Seen } from "../table/seen";
import { typedSet } from "../table/useCellEdit";
import type { Run } from "../table/useChange";
import { cellAt, columnAt, isId, keyOf, typeAt, type Get } from "./form.ts";
import { asText, cellWords, compareRows, itemNumber, takeValue, type CompareCell, type Compared, type CompareRow } from "./compareRows.ts";
import { byTable, colId, colName, itemEntry, otherClients, type Col } from "./compareSources.ts";
import { heldDoc } from "./heldDoc.ts";
import { rowGroups } from "./FormFields";
import type { ItemsOf } from "./goods.ts";
import { NAME_COLORS } from "./item.ts";
import { ItemList } from "./ItemList";

const RECORD: Step[] = ["fixed_record"];
const BYTES = 200; // an item's record is 134 bytes
const NAMES_WIDTH = 200, ITEM_WIDTH = 176;
/** `count`, `seen`: the list as it was when the row was read, so that a value is never written into another row. */
interface Read { key: number; index: number; row: RowView; number: string; item: Compared; count: number; seen: Seen }
interface Loaded extends Read { id: string; col: Col }
type Held = ReturnType<typeof heldDoc>;

/** The items with these keys, wherever their rows are now; one that is gone is left out. */
async function readAll(table: ItemsOf, own: OwnNames, list: Step[], keys: number[], draft?: { key: number; edits: FieldEdit[] }): Promise<Read[]> {
  if (keys.length === 0) return [];
  const page = () => api.tableView(table.tableId, list, 0, 500, `key@${keys.join("|")}`, []);
  let head = await page();
  // A table no tab shows (another client's, a merchant's items) has not read its client's names yet: a number with no
  // name beside the same number named would read as a difference.
  if (head.namesLate && (await readNames(table.tableId))) head = await page();
  const rows = keys.flatMap((key) => head.rows.find((r) => rowKey(head, r) === key) ?? []);
  return Promise.all(rows.map((row) => read(table, own, head, list, row, draft?.key === rowKey(head, row) ? draft.edits : [])));
}

/** One item, with `edits` laid over it. */
async function read({ tableId, archiveId }: ItemsOf, own: OwnNames, head: GridView, list: Step[], row: RowView, edits: FieldEdit[]): Promise<Read> {
  const at = [...list, row.step];
  const views = new Map<string, GridView>();
  if (head.columns.some((c) => c.key === RECORD[0])) views.set(keyOf(RECORD), await api.tableView(tableId, [...at, ...RECORD], 0, BYTES, "", []));
  // What the row would be: its name, icon and the names of what it points at.
  const now = edits.length ? (await api.tableDraft(tableId, at, edits)).row : row;
  const draft = new Map(edits.map((e) => [keyOf(e.path), e.text]));
  const get: Get = Object.assign((path: Step[]) => draft.get(keyOf(path)) ?? cellAt(head.columns, row.cells, views, path)?.text, { episode8: isEpisode8(useApp.getState(), { archiveId }) });
  const fixed = (path: Step[]) => {
    const at = columnAt(head, views, path);
    return !at || isId(at.column) || !at.column.editable;
  };
  const item: Compared = { groups: rowGroups(head, get), get, nameOf: (path) => cellAt(head.columns, now.cells, views, path)?.label, typeOf: (path) => typeAt(head, views, path), fixed };
  return { key: rowKey(head, row), index: row.index, row: now, number: itemNumber(Number(get(["key"]) ?? 0), own), item, count: head.count, seen: seenAt(head) };
}

const nameOf = (l: Loaded) => l.row.name || l.row.label;
/** An item of another client is named with its client. */
const said = (l: Loaded) => colName(l.col, nameOf(l));

export default function CompareItems({ table, list, keys, draft, take, onTook, onOpen, openLabel = "Open in the record editor", onClose }: {
  table: ItemsOf;
  list: Step[];
  /** The items' keys. One alone starts with the search for others. */
  keys: number[];
  /** What is typed in the record editor and not applied yet, and its item. */
  draft?: { key: number; edits: FieldEdit[] };
  /** The table can be edited: its one change at a time. A value that differs can then be given to the first item. */
  take?: Run;
  /** A value was given to the first item: the record editor that opened this reads its row again. */
  onTook?: () => void;
  onOpen?: (index: number, key: number) => void;
  openLabel?: string;
  onClose: () => void;
}) {
  const [order, setOrder] = useState<Col[]>(() => keys.map((key) => ({ key })));
  const [loaded, setLoaded] = useState<ReadonlyMap<string, Loaded>>(new Map());
  const [error, setError] = useState<string | null>(null);
  const [gone, setGone] = useState<{ id: string; name: string }[]>([]); // not in its table now; one that comes back has its column again
  const [onlyDiffers, setOnlyDiffers] = useState(true);
  const [adding, setAdding] = useState(keys.length < 2);
  const [elsewhere, setElsewhere] = useState(false); // the list of the other open clients is shown
  const [fetching, setFetching] = useState(false);
  const archives = useApp((s) => s.archives);
  const others = useMemo(() => otherClients(archives, table.archiveId), [archives, table.archiveId]);
  // The other clients' item tables this window opened, by archive: given back when it closes.
  const held = useRef(new Map<number, Held>());
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    const docs = held.current;
    return () => {
      alive.current = false;
      docs.forEach((d) => d.giveBack());
    };
  }, []);
  const revision = useApp((s) => s.tablesRevision);
  const toast = useApp((s) => s.toast);
  const announce = useAnnounce();
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    box.current?.focus();
    return () => opener?.focus();
  }, []);
  useEffect(() => {
    let live = true;
    const tables = byTable(order, table).map(async ({ table: from, own: mine, cols }): Promise<Loaded[]> => {
      const all = await readAll(from, await readOwn(from.archiveId), list, cols.map((c) => c.key), mine ? draft : undefined);
      return all.flatMap((l) => {
        const col = cols.find((c) => c.key === l.key);
        return col ? [{ ...l, col, id: colId(col) }] : [];
      });
    });
    Promise.all(tables).then(
      (all) => {
        if (!live) return;
        const now = new Map(all.flat().map((l) => [l.id, l]));
        const name = (c: Col) => {
          const id = colId(c);
          return loaded.has(id) ? said(loaded.get(id)!) : (gone.find((g) => g.id === id)?.name ?? colName(c, itemNumber(c.key, ownOf(c.from?.table.archiveId ?? table.archiveId))));
        };
        setGone(order.filter((c) => !now.has(colId(c))).map((c) => ({ id: colId(c), name: name(c) })));
        setLoaded(now);
        setError(null);
      },
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the editor's draft cannot change under this window, and `loaded` and `gone` only name what is gone
  }, [table.tableId, order, revision]);

  const items = useMemo(() => order.flatMap((c) => loaded.get(colId(c)) ?? []), [order, loaded]);
  const all = useMemo(() => compareRows(items.map((l) => l.item)), [items]);
  const differ = all.filter((r) => r.differs).length;
  const shown = onlyDiffers && items.length > 1 ? all.filter((r) => r.differs) : all;
  const here = order.filter((c) => !gone.some((g) => g.id === colId(c)));
  const full = here.length >= MOST_COMPARED;
  const add = (key: number, name: string) => {
    if (here.some((c) => !c.from && c.key === key)) return announce(`${name} is already here`);
    if (full) return announce(MOST_COMPARED_SAID);
    setOrder([...here, { key }]); // what is gone is not waited for any more
    announce(`${name} added`);
  };
  /** The first item as the open client `archiveId` holds it: a column of its own, read from that client's item table. */
  const addFrom = async (archiveId: number, client: string) => {
    const first = items[0];
    if (!first || fetching) return;
    if (full) return announce(MOST_COMPARED_SAID);
    setFetching(true);
    try {
      const page = await api.archiveEntries(archiveId, { text: "Item.SData", offset: 0, limit: 200 });
      const found = itemEntry(page.rows);
      if ("why" in found) return toast("warn", `${client} is not compared: ${found.why}.`);
      const doc = held.current.get(archiveId) ?? heldDoc({
        open: (id, entry) => api.tableOpen(id, entry).then((i) => i.tableId),
        inUse: (id) => api.tableInfo(id).then((i) => i.state.dirty || !!useApp.getState().tables[id]),
        close: (id) => invoke("table_close", { tableId: id, ifSaved: true }),
      });
      held.current.set(archiveId, doc);
      const got = await doc.get(() => Promise.resolve({ archiveId, entry: found.entry }), () => alive.current);
      if (!got) return;
      const from = await api.tableInfo(got.tableId);
      const col: Col = { key: first.key, from: { table: from, client } };
      if (here.some((c) => colId(c) === colId(col))) return announce(`${first.number} of ${client} is already here`);
      const head = await api.tableView(from.tableId, list, 0, 1, `key@${first.key}`, []);
      if (!head.rows.some((r) => rowKey(head, r) === first.key)) return toast("warn", `${client} has no item of ${first.number}.`);
      setOrder([...here, col]);
      setElsewhere(false);
      setAdding(false); // the two are read side by side now: the search would leave them little room
      announce(`${nameOf(first)} of ${client} added`);
    } catch (e) {
      toast("error", `${client}: ${errorMessage(e)}`);
    } finally {
      setFetching(false);
    }
  };
  // Why no value can be given to the first item now, or null: it is this table's own, and the record editor holds
  // nothing typed for it that such a write would go under.
  const first = items[0];
  const noTake = !take || !first ? "none" : first.col.from ? `${said(first)} is another client's item: put an item of this table first` : draft?.key === first.key && draft.edits.length > 0 ? "Apply or discard what is typed in the record editor first" : null;
  const takeFrom = (r: CompareRow, i: number) => {
    const other = items[i];
    if (!take || !first || !other || noTake) return;
    const got = takeValue(items.map((l) => l.item), r.id, i);
    if ("why" in got) return toast("warn", `Nothing was changed: ${got.why}.`);
    const rowPath = [...list, first.row.step];
    const set = typedSet(table.tableId, { path: rowPath, rows: { list, count: first.count }, seen: first.seen }, got.label, undefined, (seen) => api.tableSetFields(table.tableId, rowPath, got.writes, seen));
    void take(set, `${got.label} of ${nameOf(first)} is now as ${said(other)} has it. Undo takes it back.`).then((done) => done && onTook?.());
  };
  const copy = () =>
    void navigator.clipboard.writeText(asText(items.map((l) => ({ name: said(l), number: l.number })), shown)).then(
      () => toast("ok", `Copied ${shown.length} rows`),
      (e: unknown) => toast("error", errorMessage(e)),
    );

  return (
    <Modal title="Compare items" onClose={onClose} width={Math.min(1240, window.innerWidth - 48)}>
      <div ref={box} tabIndex={-1} className="flex flex-col gap-3 outline-none">
        <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
          <Switch on={onlyDiffers} onChange={setOnlyDiffers}>Only differences</Switch>
          <p aria-live="polite" className="text-xs text-text-2">{items.length > 1 ? `${differ} of ${all.length} values differ` : "Add an item to compare with"}</p>
          <div className="ml-auto flex gap-2">
            <Button icon={Plus} aria-pressed={adding} disabled={full && !adding} title={full ? MOST_COMPARED_SAID : undefined} onClick={() => setAdding((on) => !on)}>{adding ? "Close the search" : "Add an item…"}</Button>
            <Button
              icon={Layers} aria-pressed={elsewhere} disabled={items.length === 0 || others.length === 0 || (full && !elsewhere)}
              title={others.length === 0 ? "Open another client first: its item of the same type and ID is then laid beside this one" : full ? MOST_COMPARED_SAID : "The first item here, as another open client holds it"}
              onClick={() => setElsewhere((on) => !on)}
            >
              Same item in another client…
            </Button>
            <Button disabled={shown.length === 0} title="Tab separated, for a spreadsheet: the rows shown here" onClick={copy}>Copy as text</Button>
          </div>
        </div>
        {gone.length > 0 && <p role="status" className="text-sm text-text-1">{gone.map((g) => g.name).join(", ")}: no longer in the table</p>}
        {error && <p role="alert" className="text-sm text-err">{error}</p>}
        {elsewhere && items[0] && (
          <section aria-label="The same item in another client" className="flex flex-wrap items-center gap-2 rounded-sm border border-line p-3">
            <p className="text-xs text-text-1">{nameOf(items[0])} ({items[0].number}) as it is in:</p>
            {others.map((o) => (
              <Button key={o.archiveId} disabled={fetching} onClick={() => void addFrom(o.archiveId, o.name)}>{o.name}</Button>
            ))}
          </section>
        )}
        {adding && (
          <section aria-label="Add an item" className="flex flex-col gap-2 rounded-sm border border-line p-3">
            <ItemList key={table.tableId} id="compare" label="Items to add" table={table} onAdd={(r) => add(r.key, r.name)} height="h-[min(300px,34vh)]" />
            <p className="text-2xs text-text-2">Double-click an item to add it, or choose it with the arrow keys and press Enter.</p>
          </section>
        )}
        {items.length > 0 && (
          <div role="region" aria-label="The items beside each other" tabIndex={0} className="max-h-[calc(85vh-150px)] overflow-auto rounded-sm border border-line outline-none focus-visible:border-gold">
            <table className="w-full table-fixed border-separate border-spacing-0 text-xs" style={{ minWidth: NAMES_WIDTH + items.length * ITEM_WIDTH }}>
              <thead>
                <tr>
                  <th scope="col" className="sticky top-0 left-0 z-[3] border-r border-b border-line bg-bg-1 px-2 py-2 text-left align-bottom font-normal text-text-2" style={{ width: NAMES_WIDTH }}>Value</th>
                  {items.map((l, i) => (
                    <th key={l.id} scope="col" className="sticky top-0 z-[2] border-b border-line bg-bg-1 px-2 py-2 text-left align-top font-normal">
                      <div className="flex items-start gap-2">
                        {/* The icon sheets shown are this table's client's: another client's item has no picture here. */}
                        {!l.col.from && l.row.icon && <IconSprite cell={l.row.icon} size={32} label="" />}
                        <div className="min-w-0 flex-1">
                          <div className="font-semibold wrap-anywhere text-text-0">{nameOf(l)}</div>
                          <div className="text-text-2">{l.number}</div>
                          {l.col.from && <div className="font-medium text-info">In {l.col.from.client}</div>}
                          {!l.col.from && draft?.key === l.key && draft.edits.length > 0 && <div className="text-gold-strong">With what is not applied yet</div>}
                        </div>
                      </div>
                      <div className="mt-1 flex items-center">
                        {i === 0 ? <span className="px-1 text-text-2">The others are compared with this one</span> : <IconButton icon={ChevronsLeft} label={`Put ${said(l)} first`} onClick={() => setOrder([l.col, ...order.filter((x) => colId(x) !== l.id)])} />}
                        <span className="ml-auto flex">
                          {onOpen && !l.col.from && <IconButton icon={SquarePen} label={`${openLabel}: ${nameOf(l)}`} onClick={() => onOpen(l.index, l.key)} />}
                          <IconButton icon={X} label={`Remove ${said(l)} from here`} disabled={items.length < 2} onClick={() => setOrder(order.filter((x) => colId(x) !== l.id))} />
                        </span>
                      </div>
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {shown.map((r, i) => (
                  <Fragment key={r.id}>
                    {shown[i - 1]?.group !== r.group && (
                      <tr><th scope="colgroup" colSpan={items.length + 1} className="border-b border-line bg-bg-1 p-0 text-left font-semibold text-text-0"><span className="sticky left-0 inline-block px-2 py-1.5">{r.group}</span></th></tr>
                    )}
                    <Row r={r} icons={items.map((l) => (l.col.from ? { ...l.row, icon: undefined } : l.row))} take={take && first ? { why: noTake, first: nameOf(first), run: (i) => takeFrom(r, i) } : undefined} />
                  </Fragment>
                ))}
              </tbody>
            </table>
            {shown.length === 0 && <p className="p-3 text-sm text-text-1">Every value is the same.</p>}
          </div>
        )}
      </div>
    </Modal>
  );
}

/** `take`: a value that differs can be given to the first item, named `first`; `why`: why not now. */
function Row({ r, icons, take }: { r: CompareRow; icons: RowView[]; take?: { why: string | null; first: string; run: (i: number) => void } }) {
  return (
    <tr>
      <th scope="row" title={r.hint} className="sticky left-0 z-[1] border-r border-b border-line bg-bg-0 px-2 py-1.5 text-left align-top font-normal text-text-1">
        <span className="flex gap-1.5">
          <span className="w-3 shrink-0 text-center font-semibold text-gold-strong" title={r.differs ? "The items differ" : undefined}>{r.differs && <><span aria-hidden>≠</span><span className="sr-only">Differs: </span></>}</span>
          <span>{r.label}{r.unit && <span className="text-text-2"> ({r.unit})</span>}</span>
        </span>
      </th>
      {r.cells.map((c, i) => {
        const other = r.differs && i > 0 && cellWords(c) !== cellWords(r.cells[0]!);
        return (
          <td key={i} data-selectable className={cx("border-b border-line px-2 py-1.5 align-top wrap-anywhere whitespace-pre-line", other ? "bg-gold/10 font-semibold text-text-0" : "text-text-1", !c && "text-text-3")}>
            <span className="flex items-start gap-1">
              <span className="min-w-0 flex-1"><Value c={c} control={r.control} row={icons[i]!} /></span>
              {take && other && c && r.cells[0] && (
                <IconButton icon={ArrowLeftToLine} className="-my-1 shrink-0" disabled={take.why !== null} label={take.why ?? `Give ${take.first} this ${r.label}: ${cellWords(c)}`} onClick={() => take.run(i)} />
              )}
            </span>
          </td>
        );
      })}
    </tr>
  );
}

function Value({ c, control, row }: { c: CompareCell | null; control: CompareRow["control"]; row: RowView }) {
  if (!c) return <><span aria-hidden>–</span><span className="sr-only">this kind of item has none</span></>;
  if (c.raw === "") return <span className="text-text-3">(empty)</span>;
  return (
    <span className="inline-flex flex-wrap items-center gap-x-2">
      {control === "icon" && row.icon && <IconSprite cell={row.icon} size={24} label="" />}
      {control === "color" && NAME_COLORS[Number(c.raw)] && <span aria-hidden className="h-3 w-3 rounded-full ring-1 ring-line-strong" style={{ background: NAME_COLORS[Number(c.raw)] }} />}
      <span className="tabular">{cellWords(c)}</span>
      {c.delta && <span className="font-normal text-text-2 tabular">{c.delta}</span>}
    </span>
  );
}
