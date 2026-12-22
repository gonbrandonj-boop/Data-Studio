// Rows of one table beside each other: one column a row, one row a field of their forms (compareRows.ts). Opened from a
// grid's row menu (items, monsters, skills and every other list of records), an item's record editor and a merchant's
// goods. Reads only: what is not saved yet counts, as the table holds it, and the record editor's own draft is laid over
// its row.
//
// An item is held by its key, any other row by its place in its list (compareKinds.ts): where rows were added or
// removed and a place may hold another row by then, its column is taken out and said, never shown as if it were the
// same row. A skill's values are those of one of its levels, chosen for all of them.
//
// The first row can also stand here as another open client holds it (compareSources.ts): that client's table of the
// same file is opened as a document while this window holds it and given back after (heldDoc.ts), and read like the own
// one. And as the old server's database has it (dbRow.ts `heldGet`): only the values the database keeps.
//
// Where the caller gives `take` (a table that can be edited), a value that differs can be given to the first row: one
// change of the table, as the record editor's Apply makes it (compareRows.ts `takeValue`), undone like any other.
// Several at once too: every value another row holds differently is shown first, ticked or not, and the ticked ones are
// one change (GiveMany.tsx, `takeMany`). The other rows, the other client, the database and every other value of the
// first row are never written.

import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import { ArrowLeftToLine, ChevronsLeft, Database, Layers, ListChecks, Plus, SquarePen, X } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { api, errorMessage, type FieldEdit, type GridView, type Identity, type RowView, type Step } from "../../lib/api";
import { dbApi } from "../../lib/legacy/dbApi";
import { useDbChoice } from "../../lib/legacy/dbChoice";
import { isEpisode8 } from "../../lib/legacyTables";
import { useApp } from "../../stores/app";
import { Button, cx, IconButton, Switch } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { PAIRED } from "../legacy/pairedTables";
import { MOST_COMPARED } from "../table/menu.ts";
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
import { subtitleOf } from "./forms.ts";
import { a, elsewhere, fileName, ITEMS, LEVELS, mayBeAnother, mostSaid, sameEntry, titleOf, type Kind } from "./compareKinds.ts";
import { asText, cellWords, compareRows, differsFromFirst, itemNumber, takeMany, takeValue, type CompareCell, type Compared, type CompareRow, type Given } from "./compareRows.ts";
import { byTable, colId, colName, itemEntry, otherClients, type Col } from "./compareSources.ts";
import { heldGet } from "./dbRow.ts";
import { GiveMany } from "./GiveMany";
import { heldDoc } from "./heldDoc.ts";
import { rowGroups } from "./FormFields";
import type { ItemsOf } from "./goods.ts";
import { NAME_COLORS } from "./item.ts";
import { ItemList } from "./ItemList";
import { RowList } from "./RowList";

const RECORD: Step[] = ["fixed_record"];
const BYTES = 200; // an item's record is 134 bytes
const NAMES_WIDTH = 200, ITEM_WIDTH = 176;
/** The table the rows are of; `schemaId`: whether the old server's database has a table beside it. */
type TableOf = ItemsOf & { schemaId?: string };
/** `key`: what its column holds on to (an item's key, another row's place). `at`: where its values are written (the
 *  row, or a skill's level). `count`, `seen`: that list as it was when the row was read, so that a value is never
 *  written into another row. `identity`, `shape`: of the list the row is in. `note`: what its column says under its
 *  name. */
interface Read {
  key: number; index: number; row: RowView; number: string; item: Compared; at: { list: Step[]; step: Step }; count: number; seen: Seen;
  identity: Identity | null; shape: number; levels?: number; note?: string;
}
interface Loaded extends Read { id: string; col: Col }
type Held = ReturnType<typeof heldDoc>;
const NOTHING: Pick<Compared, "groups" | "get" | "nameOf"> = { groups: [], get: () => undefined, nameOf: () => undefined };

/** The rows with these keys, wherever they are now; one that is gone is left out. */
async function readAll(table: ItemsOf, own: OwnNames, list: Step[], kind: Kind, level: number, keys: number[], draft?: { key: number; edits: FieldEdit[] }): Promise<Read[]> {
  if (keys.length === 0) return [];
  if (kind.by === "index") {
    const each = () => Promise.all(keys.map((place) => api.tableView(table.tableId, list, place, 1, "", [])));
    let views = await each();
    if (views.some((v) => v.namesLate) && (await readNames(table.tableId))) views = await each();
    return Promise.all(views.flatMap((head, i) => {
      const row = head.rows[0];
      return row && row.index === keys[i] ? [read(table, own, head, list, row, [], kind, level)] : [];
    }));
  }
  const page = () => api.tableView(table.tableId, list, 0, 500, `key@${keys.join("|")}`, []);
  let head = await page();
  // A table no tab shows (another client's, a merchant's items) has not read its client's names yet: a number with no
  // name beside the same number named would read as a difference.
  if (head.namesLate && (await readNames(table.tableId))) head = await page();
  const rows = keys.flatMap((key) => head.rows.find((r) => rowKey(head, r) === key) ?? []);
  return Promise.all(rows.map((row) => read(table, own, head, list, row, draft?.key === rowKey(head, row) ? draft.edits : [], kind, level)));
}

/** A row's form and values, with `edits` laid over it; `now`: the row as it would be. */
async function formOf({ tableId, archiveId }: ItemsOf, head: GridView, list: Step[], row: RowView, edits: FieldEdit[]): Promise<{ item: Compared; now: RowView }> {
  const at = [...list, row.step];
  const views = new Map<string, GridView>();
  if (head.columns.some((c) => c.key === RECORD[0])) views.set(keyOf(RECORD), await api.tableView(tableId, [...at, ...RECORD], 0, BYTES, "", []));
  // What the row would be: its name, icon and the names of what it points at.
  const now = edits.length ? (await api.tableDraft(tableId, at, edits)).row : row;
  const draft = new Map(edits.map((e) => [keyOf(e.path), e.text]));
  const get: Get = Object.assign((path: Step[]) => draft.get(keyOf(path)) ?? cellAt(head.columns, row.cells, views, path)?.text, { episode8: isEpisode8(useApp.getState(), { archiveId }) });
  const fixed = (path: Step[]) => {
    const at = columnAt(head, views, path);
    return !at || isId(at.column) || !at.column.editable || head.protectedFields.includes(String(path[0]));
  };
  return { item: { groups: rowGroups(head, get), get, nameOf: (path) => cellAt(head.columns, now.cells, views, path)?.label, typeOf: (path) => typeAt(head, views, path), fixed }, now };
}

/** One row. A skill is read as its level at the place `level`. */
async function read(table: ItemsOf, own: OwnNames, head: GridView, list: Step[], row: RowView, edits: FieldEdit[], kind: Kind, level: number): Promise<Read> {
  const base = { key: kind.by === "key" ? rowKey(head, row) : row.index, index: row.index, identity: head.identity, shape: head.shape };
  if (kind.levels) {
    const inner = [...list, row.step, ...LEVELS];
    const levels = await api.tableView(table.tableId, inner, level, 1, "", []);
    const one = levels.rows[0];
    const whole = { ...base, row, at: { list: inner, step: level }, count: levels.count, seen: seenAt(levels), levels: levels.count };
    // Which skill it is, as its own row says it ("Skill 2").
    const skill = subtitleOf(head.typeName, (path) => cellAt(head.columns, row.cells, new Map(), path)?.text) || `Row ${row.index}`;
    if (!one || one.index !== level) return { ...whole, number: skill, item: NOTHING, note: `It has no level at place ${level + 1}` };
    const { item } = await formOf(table, levels, inner, one, []);
    return { ...whole, at: { list: inner, step: one.step }, number: `${skill}, level ${item.get(["level"]) ?? level + 1}`, item };
  }
  const { item, now } = await formOf(table, head, list, row, edits);
  const number = kind.by === "key" ? itemNumber(Number(item.get(["key"]) ?? 0), own) : subtitleOf(head.typeName, item.get) || `Row ${row.index}`;
  return { ...base, row: now, number, item, at: { list, step: row.step }, count: head.count, seen: seenAt(head) };
}

/** The row `base` as the old server's database has it: the same form, with the values the database keeps. A database
 *  that cannot be asked is said in the column, and no value is shown. */
async function readDb(table: ItemsOf, list: Step[], kind: Kind, level: number, col: Col, base: Loaded | undefined): Promise<Loaded[]> {
  if (!base) return [];
  const whole = { ...base, col, id: colId(col) };
  try {
    const rows = kind.levels ? await dbApi.values(table.tableId, [...list, base.index, ...LEVELS], null) : await dbApi.values(table.tableId, list, base.index);
    const held = rows[kind.levels ? level : 0] ?? [];
    const there = heldGet(held);
    const get: Get = Object.assign((path: Step[]) => there(path), { episode8: base.item.get.episode8, own: base.item.get.own });
    // A number is named as the client names it, where both hold the same one: the database names none.
    const nameOf = (path: Step[]) => (there(path) !== undefined && there(path) === base.item.get(path) ? base.item.nameOf(path) : undefined);
    return [{ ...whole, item: { groups: base.item.groups, get, nameOf, partial: true }, note: held.length ? undefined : "The database has no row for it, or keeps none of its values" }];
  } catch (e) {
    return [{ ...whole, item: { ...NOTHING, partial: true }, note: `Not read: ${errorMessage(e)}` }];
  }
}

const nameOf = (l: Loaded) => (l.row.name || l.row.label).trim();
/** A row of another client, or of the database, is named with it. */
const said = (l: Loaded) => colName(l.col, nameOf(l));
const foreign = (c: Col) => !!c.from || !!c.db;

export default function CompareItems({ table, list, keys, kind = ITEMS, draft, take, onTook, onOpen, openLabel = "Open in the record editor", onClose }: {
  table: TableOf;
  list: Step[];
  /** The rows' keys (compareKinds.ts `Kind.by`). One alone starts with the search for others. */
  keys: number[];
  /** What the rows are: items, when not said. */
  kind?: Kind;
  /** What is typed in the record editor and not applied yet, and its item. */
  draft?: { key: number; edits: FieldEdit[] };
  /** The table can be edited: its one change at a time. A value that differs can then be given to the first row. */
  take?: Run;
  /** A value was given to the first row: the record editor that opened this reads its row again. */
  onTook?: () => void;
  onOpen?: (index: number, key: number) => void;
  openLabel?: string;
  onClose: () => void;
}) {
  const [order, setOrder] = useState<Col[]>(() => keys.map((key) => ({ key })));
  const [loaded, setLoaded] = useState<ReadonlyMap<string, Loaded>>(new Map());
  const [error, setError] = useState<string | null>(null);
  const [gone, setGone] = useState<{ id: string; name: string }[]>([]); // not in its table now; one that comes back has its column again
  const [moved, setMoved] = useState<string[]>([]); // taken out: rows were added or removed, and its place may hold another row
  const [level, setLevel] = useState(0); // a skill's level, by its place in the skill
  const [onlyDiffers, setOnlyDiffers] = useState(true);
  const [adding, setAdding] = useState(keys.length < 2);
  const [elsewhereOpen, setElsewhereOpen] = useState(false); // the list of the other open clients is shown
  const [fetching, setFetching] = useState(false);
  const [giving, setGiving] = useState<string | null>(null); // the column whose values are shown to be given, several at once
  const archives = useApp((s) => s.archives);
  const others = useMemo(() => otherClients(archives, table.archiveId), [archives, table.archiveId]);
  // The other clients' tables this window opened, by archive: given back when it closes.
  const held = useRef(new Map<number, Held>());
  // The count of rows added to or removed from its list when each column was first read (compareKinds.ts `mayBeAnother`).
  const shapes = useRef(new Map<string, number>());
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
  const marked = useDbChoice((s) => s.marked); // the database's side was read again, or another database is chosen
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
      const all = await readAll(from, await readOwn(from.archiveId), list, kind, level, cols.map((c) => c.key), mine ? draft : undefined);
      return all.flatMap((l) => {
        const col = cols.find((c) => c.key === l.key);
        return col ? [{ ...l, col, id: colId(col) }] : [];
      });
    });
    const read = Promise.all(tables).then(async (all) => {
      const rows = all.flat();
      const beside = await Promise.all(order.filter((c) => c.db).map((c) => readDb(table, list, kind, level, c, rows.find((l) => l.id === colId({ key: c.key })))));
      return [...rows, ...beside.flat()];
    });
    read.then(
      (all) => {
        if (!live) return;
        const other = new Set(all.filter((l) => !l.col.db && mayBeAnother(kind, l.identity, shapes.current.get(l.id), l.shape)).map((l) => l.id));
        if (other.size > 0) {
          // Its place may hold another row now: the column goes, with the database's beside it, and is said.
          const out = (c: Col) => other.has(colId(c)) || (!!c.db && other.has(colId({ key: c.key })));
          setMoved(order.filter((c) => !c.db && out(c)).map((c) => (loaded.has(colId(c)) ? said(loaded.get(colId(c))!) : `Row ${c.key}`)));
          order.filter(out).forEach((c) => shapes.current.delete(colId(c)));
          return setOrder(order.filter((c) => !out(c)));
        }
        for (const l of all) if (!shapes.current.has(l.id)) shapes.current.set(l.id, l.shape);
        const now = new Map(all.map((l) => [l.id, l]));
        const name = (c: Col) => {
          const id = colId(c);
          if (loaded.has(id)) return said(loaded.get(id)!);
          return gone.find((g) => g.id === id)?.name ?? colName(c, kind.by === "key" ? itemNumber(c.key, ownOf(c.from?.table.archiveId ?? table.archiveId)) : `Row ${c.key}`);
        };
        setGone(order.filter((c) => !now.has(colId(c))).map((c) => ({ id: colId(c), name: name(c) })));
        setLoaded(now);
        setError(null);
      },
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the editor's draft cannot change under this window, and `loaded` and `gone` only name what is gone
  }, [table.tableId, order, revision, marked, level]);

  const items = useMemo(() => order.flatMap((c) => loaded.get(colId(c)) ?? []), [order, loaded]);
  const all = useMemo(() => compareRows(items.map((l) => l.item)), [items]);
  const partial = useMemo(() => items.map((l) => !!l.item.partial), [items]);
  const differ = all.filter((r) => r.differs).length;
  const shown = onlyDiffers && items.length > 1 ? all.filter((r) => r.differs) : all;
  const here = order.filter((c) => !gone.some((g) => g.id === colId(c)));
  const full = here.length >= MOST_COMPARED;
  const most = mostSaid(kind);
  const levels = Math.max(0, ...items.map((l) => l.levels ?? 0));
  const add = (key: number, name: string) => {
    if (here.some((c) => !foreign(c) && c.key === key)) return announce(`${name} is already here`);
    if (full) return announce(most);
    setMoved([]);
    setOrder([...here, { key }]); // what is gone is not waited for any more
    announce(`${name} added`);
  };
  // The first row of this table itself: what another client's or the database's is laid beside.
  const mine = items.find((l) => !foreign(l.col));
  /** This table's file in the open client `archiveId`, or why none is taken. */
  const entryIn = async (archiveId: number): Promise<{ entry: number } | { why: string }> => {
    if (kind.by === "key") return itemEntry((await api.archiveEntries(archiveId, { text: "Item.SData", offset: 0, limit: 200 })).rows);
    if (table.archiveId === 0) return { why: "this table is a file of its own, not one of a client" };
    const own = await api.archiveEntryDetail(table.archiveId, table.entry);
    return sameEntry((await api.archiveEntries(archiveId, { text: fileName(own.name), offset: 0, limit: 200 })).rows, own.name);
  };
  /** The first row as the open client `archiveId` holds it: a column of its own, read from that client's table. */
  const addFrom = async (archiveId: number, client: string) => {
    const first = mine;
    if (!first || fetching) return;
    if (full) return announce(most);
    setFetching(true);
    try {
      const found = await entryIn(archiveId);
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
      const head = kind.by === "key" ? await api.tableView(from.tableId, list, 0, 1, `key@${first.key}`, []) : await api.tableView(from.tableId, list, first.key, 1, "", []);
      const how = elsewhere(kind, first.identity, head.identity);
      if (typeof how !== "string") return toast("warn", `${client} is not compared: ${how.why}.`);
      if (head.typeName !== kind.type) return toast("warn", `${client} is not compared: its file holds other rows than this table's.`);
      if (!head.rows.some((r) => (how === "key" ? rowKey(head, r) : r.index) === first.key)) return toast("warn", `${client} has no ${kind.one} of ${first.number}.`);
      setOrder([...here, col]);
      setElsewhereOpen(false);
      setAdding(false); // the two are read side by side now: the search would leave them little room
      announce(`${nameOf(first)} of ${client} added`);
    } catch (e) {
      toast("error", `${client}: ${errorMessage(e)}`);
    } finally {
      setFetching(false);
    }
  };
  // The old server's database has a table beside this one (pairedTables.ts): its row can stand beside the first.
  const paired = table.archiveId !== 0 && !!table.schemaId && Object.hasOwn(PAIRED, table.schemaId);
  const hasDb = here.some((c) => c.db);
  const toggleDb = () => {
    if (hasDb) return setOrder(here.filter((c) => !c.db));
    if (!mine) return;
    if (full) return announce(most);
    setOrder([...here, { key: mine.key, db: true }]);
    announce(`${nameOf(mine)} as the database has it added`);
  };
  // Why no value can be given to the first row now, or null: it is this table's own, and the record editor holds
  // nothing typed for it that such a write would go under.
  const first = items[0];
  const noTake = !take || !first ? "none" : first.col.from ? `${said(first)} is another client's ${kind.one}: put ${a(kind.one)} of this table first` : first.col.db ? "The database's row is not changed here" : draft?.key === first.key && draft.edits.length > 0 ? "Apply or discard what is typed in the record editor first" : null;
  const takeFrom = (r: CompareRow, i: number) => {
    const other = items[i];
    if (!take || !first || !other || noTake) return;
    const got = takeValue(items.map((l) => l.item), r.id, i, kind.one);
    if ("why" in got) return toast("warn", `Nothing was changed: ${got.why}.`);
    const rowPath = [...first.at.list, first.at.step];
    const set = typedSet(table.tableId, { path: rowPath, rows: { list: first.at.list, count: first.count }, seen: first.seen }, got.label, undefined, (seen) => api.tableSetFields(table.tableId, rowPath, got.writes, seen));
    // A skill's value is one of its levels': said with the level.
    const whose = kind.levels ? `${nameOf(first)} (${first.number})` : nameOf(first);
    void take(set, `${got.label} of ${whose} is now as ${other.col.db ? "the database" : said(other)} has it. Undo takes it back.`).then((done) => done && onTook?.());
  };
  // Several values at once, of the column `giving`: shown first, and the ticked ones written as one change.
  const giver = giving ? items.findIndex((l) => l.id === giving) : -1;
  const plan = useMemo(() => (giver > 0 ? takeMany(items.map((l) => l.item), giver, kind.one) : null), [items, giver, kind.one]);
  const giveMany = (given: Given[]) => {
    const other = items[giver];
    if (!take || !first || !other || noTake || given.length === 0) return;
    const rowPath = [...first.at.list, first.at.step];
    const writes = given.flatMap((g) => g.writes);
    const label = given.length === 1 ? given[0]!.label : `${given.length} values`;
    const set = typedSet(table.tableId, { path: rowPath, rows: { list: first.at.list, count: first.count }, seen: first.seen }, label, undefined, (seen) => api.tableSetFields(table.tableId, rowPath, writes, seen));
    const whose = kind.levels ? `${nameOf(first)} (${first.number})` : nameOf(first);
    void take(set, `${label} of ${whose}: now as ${other.col.db ? "the database" : said(other)} has ${given.length === 1 ? "it" : "them"}. Undo takes ${given.length === 1 ? "it" : "them all"} back.`).then((done) => {
      if (!done) return;
      setGiving(null);
      onTook?.();
    });
  };
  const copy = () =>
    void navigator.clipboard.writeText(asText(items.map((l) => ({ name: said(l), number: l.number })), shown, kind.by === "key" ? "Type and ID" : "Which")).then(
      () => toast("ok", `Copied ${shown.length} rows`),
      (e: unknown) => toast("error", errorMessage(e)),
    );

  return (
    <Modal title={titleOf(kind)} onClose={onClose} width={Math.min(1240, window.innerWidth - 48)}>
      <div ref={box} tabIndex={-1} className="flex flex-col gap-3 outline-none">
        <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
          <Switch on={onlyDiffers} onChange={setOnlyDiffers}>Only differences</Switch>
          {kind.levels && levels > 0 && (
            <label className="flex items-center gap-1.5 text-xs text-text-1">
              Level, by its place
              <select className="h-7 rounded-sm border border-line-strong bg-bg-2 px-1.5 text-sm text-text-0" value={level} onChange={(e) => setLevel(Number(e.target.value))}>
                {Array.from({ length: Math.max(levels, level + 1) }, (_, i) => <option key={i} value={i}>{i + 1}</option>)}
              </select>
            </label>
          )}
          <p aria-live="polite" className="text-xs text-text-2">{items.length > 1 ? `${differ} of ${all.length} values differ` : `Add ${a(kind.one)} to compare with`}</p>
          <div className="ml-auto flex flex-wrap gap-2">
            <Button icon={Plus} aria-pressed={adding} disabled={full && !adding} title={full ? most : undefined} onClick={() => setAdding((on) => !on)}>{adding ? "Close the search" : `Add ${a(kind.one)}…`}</Button>
            <Button
              icon={Layers} aria-pressed={elsewhereOpen} disabled={!mine || others.length === 0 || (full && !elsewhereOpen)}
              title={others.length === 0 ? `Open another client first: its ${kind.one} of the same number is then laid beside this one` : full ? most : `The first ${kind.one} of this table here, as another open client holds it`}
              onClick={() => setElsewhereOpen((on) => !on)}
            >
              Same {kind.one} in another client…
            </Button>
            {paired && (
              <Button
                icon={Database} aria-pressed={hasDb} disabled={!hasDb && (!mine || full)}
                title={full && !hasDb ? most : `The first ${kind.one} of this table here, as the old server's database has it: the values the database keeps`}
                onClick={toggleDb}
              >
                As the database has it
              </Button>
            )}
            <Button disabled={shown.length === 0} title="Tab separated, for a spreadsheet: the rows shown here" onClick={copy}>Copy as text</Button>
          </div>
        </div>
        {gone.length > 0 && <p role="status" className="text-sm text-text-1">{gone.map((g) => g.name).join(", ")}: no longer in the table</p>}
        {moved.length > 0 && <p role="status" className="text-sm text-text-1">Rows were added to or removed from the table, so the place of {moved.join(", ")} may hold another row now: taken out of the comparison. Add what you want to compare again.</p>}
        {error && <p role="alert" className="text-sm text-err">{error}</p>}
        {plan && first && items[giver] && (
          <GiveMany key={giving} first={nameOf(first)} other={items[giver].col.db ? "the database" : said(items[giver])} can={plan.can} cannot={plan.cannot} why={noTake} onGive={giveMany} onCancel={() => setGiving(null)} />
        )}
        {elsewhereOpen && mine && (
          <section aria-label={`The same ${kind.one} in another client`} className="flex flex-wrap items-center gap-2 rounded-sm border border-line p-3">
            <p className="text-xs text-text-1">{nameOf(mine)} ({mine.number}) as it is in:</p>
            {others.map((o) => (
              <Button key={o.archiveId} disabled={fetching} onClick={() => void addFrom(o.archiveId, o.name)}>{o.name}</Button>
            ))}
          </section>
        )}
        {adding && (
          <section aria-label={`Add ${a(kind.one)}`} className="flex flex-col gap-2 rounded-sm border border-line p-3">
            {kind.by === "key" ? (
              <>
                <ItemList key={table.tableId} id="compare" label="Items to add" table={table} onAdd={(r) => add(r.key, r.name)} height="h-[min(300px,34vh)]" />
                <p className="text-2xs text-text-2">Double-click an item to add it, or choose it with the arrow keys and press Enter.</p>
              </>
            ) : (
              <RowList key={table.tableId} tableId={table.tableId} list={list} label={`${kind.many.charAt(0).toUpperCase()}${kind.many.slice(1)} to add`} many={kind.many} onAdd={add} />
            )}
          </section>
        )}
        {items.length > 0 && (
          <div role="region" aria-label={`The ${kind.many} beside each other`} tabIndex={0} className="max-h-[calc(85vh-150px)] overflow-auto rounded-sm border border-line outline-none focus-visible:border-gold">
            <table className="w-full table-fixed border-separate border-spacing-0 text-xs" style={{ minWidth: NAMES_WIDTH + items.length * ITEM_WIDTH }}>
              <thead>
                <tr>
                  <th scope="col" className="sticky top-0 left-0 z-[3] border-r border-b border-line bg-bg-1 px-2 py-2 text-left align-bottom font-normal text-text-2" style={{ width: NAMES_WIDTH }}>Value</th>
                  {items.map((l, i) => (
                    <th key={l.id} scope="col" className="sticky top-0 z-[2] border-b border-line bg-bg-1 px-2 py-2 text-left align-top font-normal">
                      <div className="flex items-start gap-2">
                        {/* The icon sheets shown are this table's client's: another client's row has no picture here. */}
                        {!foreign(l.col) && l.row.icon && <IconSprite cell={l.row.icon} size={32} label="" />}
                        <div className="min-w-0 flex-1">
                          <div className="font-semibold wrap-anywhere text-text-0">{nameOf(l)}</div>
                          <div className="text-text-2">{l.number}</div>
                          {l.col.from && <div className="font-medium text-info">In {l.col.from.client}</div>}
                          {l.col.db && <div className="font-medium text-info">In the database</div>}
                          {l.note && <div className="text-warn">{l.note}</div>}
                          {!foreign(l.col) && draft?.key === l.key && draft.edits.length > 0 && <div className="text-gold-strong">With what is not applied yet</div>}
                        </div>
                      </div>
                      <div className="mt-1 flex items-center">
                        {i === 0 ? <span className="px-1 text-text-2">The others are compared with this one</span> : !l.col.db && <IconButton icon={ChevronsLeft} label={`Put ${said(l)} first`} onClick={() => setOrder([l.col, ...order.filter((x) => colId(x) !== l.id)])} />}
                        <span className="ml-auto flex">
                          {take && i > 0 && <IconButton icon={ListChecks} label={`Give ${first ? nameOf(first) : "the first"} several values of ${said(l)}…`} onClick={() => setGiving(l.id)} />}
                          {onOpen && !l.col.from && !l.col.db && <IconButton icon={SquarePen} label={`${openLabel}: ${nameOf(l)}`} onClick={() => onOpen(l.index, l.key)} />}
                          <IconButton icon={X} label={`Remove ${said(l)} from here`} disabled={items.length < 2} onClick={() => setOrder(order.filter((x) => colId(x) !== l.id && !(x.db && !foreign(l.col) && x.key === l.key)))} />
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
                    <Row r={r} one={kind.one} partial={partial} icons={items.map((l) => (foreign(l.col) ? { ...l.row, icon: undefined } : l.row))} take={take && first ? { why: noTake, first: nameOf(first), run: (i) => takeFrom(r, i) } : undefined} />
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

/** `take`: a value that differs can be given to the first row, named `first`; `why`: why not now. `partial`: the columns
 *  that hold only some of the values. */
function Row({ r, one, partial, icons, take }: { r: CompareRow; one: string; partial: boolean[]; icons: RowView[]; take?: { why: string | null; first: string; run: (i: number) => void } }) {
  return (
    <tr>
      <th scope="row" title={r.hint} className="sticky left-0 z-[1] border-r border-b border-line bg-bg-0 px-2 py-1.5 text-left align-top font-normal text-text-1">
        <span className="flex gap-1.5">
          <span className="w-3 shrink-0 text-center font-semibold text-gold-strong" title={r.differs ? "They differ" : undefined}>{r.differs && <><span aria-hidden>≠</span><span className="sr-only">Differs: </span></>}</span>
          <span>{r.label}{r.unit && <span className="text-text-2"> ({r.unit})</span>}</span>
        </span>
      </th>
      {r.cells.map((c, i) => {
        const other = differsFromFirst(r, i, partial);
        return (
          <td key={i} data-selectable className={cx("border-b border-line px-2 py-1.5 align-top wrap-anywhere whitespace-pre-line", other ? "bg-gold/10 font-semibold text-text-0" : "text-text-1", !c && "text-text-3")}>
            <span className="flex items-start gap-1">
              <span className="min-w-0 flex-1"><Value c={c} control={r.control} row={icons[i]!} none={r.lacks?.[i] ? "the database keeps no such value" : `this ${one} has none`} /></span>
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

function Value({ c, control, row, none }: { c: CompareCell | null; control: CompareRow["control"]; row: RowView; none: string }) {
  if (!c) return <><span aria-hidden>–</span><span className="sr-only">{none}</span></>;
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
